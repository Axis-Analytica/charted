use charted_dax::format::{FormatValue, Formatter};
use duckdb::Connection;
use duckdb::arrow::array::{Array, BooleanArray, Float64Array, Int64Array, ListArray, StringArray};
use duckdb::arrow::datatypes::{DataType, Field};
use duckdb::arrow::record_batch::RecordBatch;
use duckdb::vscalar::{ArrowFunctionSignature, VArrowScalar};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

pub use duckdb::InterruptHandle;

use crate::arrow::{ArrowError, query_arrow_ipc};
use crate::sql;

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("{}", plain(&.0.to_string()))]
    Duck(#[from] duckdb::Error),
    #[error(transparent)]
    Arrow(#[from] ArrowError),
    #[error("could not create {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    /// An export that can't be written as asked (see `export`), in words for the user.
    #[error("{0}")]
    Export(String),
    #[error("cancelled")]
    Cancelled,
    #[error(transparent)]
    TooLong(#[from] TooLong),
}

/// The longest SQL that is run. DuckDB takes 200 to 400 times the memory of the text to
/// read it, outside its own memory limit, so a runaway statement could take the whole
/// computer down. This much is up to 3 GB.
const MAX_SQL: usize = 8_000_000;

/// `sql`, if it isn't too long to read (`MAX_SQL`). Whatever hands DuckDB SQL that was
/// built from a formula, a query or a table goes through this.
pub(crate) fn fits(sql: &str) -> Result<&str, TooLong> {
    match sql.len() {
        0..=MAX_SQL => Ok(sql),
        _ => Err(TooLong),
    }
}

#[derive(Debug, thiserror::Error)]
#[error(
    "this is too large to work out: it would take most of the computer's memory. Split it into smaller parts, or load the data from a file"
)]
pub struct TooLong;

#[derive(Debug, Clone, Default)]
pub struct DbOptions {
    /// DuckDB memory limit, e.g. "4GB". Defaults to a quarter of the computer's memory
    /// (`quarter_of_memory`); what needs more uses `temp_directory`.
    pub memory_limit: Option<String>,
    /// Where DuckDB may spill when a query exceeds the memory limit.
    pub temp_directory: Option<PathBuf>,
    pub threads: Option<usize>,
}

/// The limit for a quarter of the computer's memory, from DuckDB's default ("19.1 GiB"),
/// which is 80 % of it. At least 1 GiB.
fn quarter_of_memory(default: &str) -> Option<String> {
    let (n, unit) = default.trim().split_once(' ')?;
    let mib = match unit {
        "KiB" => 1.0 / 1024.0,
        "MiB" => 1.0,
        "GiB" => 1024.0,
        "TiB" => 1024.0 * 1024.0,
        _ => return None,
    };
    let all = n.parse::<f64>().ok()? * mib / 0.8;
    // A computer with hardly any keeps DuckDB's own.
    let limit = (all / 4.0).max(1024.0).min(all * 0.8);
    Some(format!("{limit:.0}MiB"))
}

/// A column as DuckDB describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnInfo {
    pub name: String,
    pub duckdb_type: String,
}

/// Runs `f` on `conn`, whose interrupt handle is handed to `register` first, so its queries
/// can be cancelled from another thread. `f` doesn't run, and the answer is `None`, when
/// `register` returns false.
///
/// DuckDB forgets an interrupt that arrives before the statement starts executing, so
/// whoever holds the handle must keep interrupting until this returns.
pub fn interruptible<T, E>(
    conn: &Connection,
    register: impl FnOnce(Arc<InterruptHandle>) -> bool,
    f: impl FnOnce(&Connection) -> Result<T, E>,
) -> Result<Option<T>, E> {
    if !register(conn.interrupt_handle()) {
        return Ok(None);
    }
    f(conn).map(Some)
}

/// Each row of `from` (`(SELECT …) AS q`) as a JSON object.
pub fn json_rows(conn: &Connection, from: &str) -> Result<Vec<String>, DbError> {
    let mut stmt = conn.prepare(&format!("SELECT to_json(q)::VARCHAR FROM {}", fits(from)?))?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// `dax_general_number(DOUBLE) -> VARCHAR`. NULL stays NULL; every other value is
/// `charted_dax::format::general_number`.
struct GeneralNumber;

impl VArrowScalar for GeneralNumber {
    type State = ();

    fn invoke(
        _: &Self::State,
        input: RecordBatch,
    ) -> Result<Arc<dyn Array>, Box<dyn std::error::Error>> {
        let values = input
            .column(0)
            .as_any()
            .downcast_ref::<Float64Array>()
            .ok_or("dax_general_number expected DOUBLE")?;
        let out: StringArray = values
            .iter()
            .map(|v| v.map(charted_dax::format::general_number))
            .collect();
        Ok(Arc::new(out))
    }

    fn signatures() -> Vec<ArrowFunctionSignature> {
        vec![ArrowFunctionSignature::exact(
            vec![DataType::Float64],
            DataType::Utf8,
        )]
    }
}

/// DAX's serial day 0, 1899-12-30, in microseconds before the Unix epoch.
const SERIAL_EPOCH_MICROS: i64 = 25_569 * 86_400_000_000;

/// FORMAT for the SQL the compiler writes: `charted_dax::format`, the engine the
/// interpreter calls, so the two can't disagree. Each scalar takes the value, the
/// format string and the locale ('' for the default) and gives text. None is called
/// with a NULL value: the compiler writes blank's text itself, or asks
/// `dax_format_blank ( format, locale )`.
/// - `dax_format_number ( DOUBLE, … )`
/// - `dax_format_datetime ( BIGINT, … )`: microseconds since 1970, `epoch_us`
/// - `dax_format_bool ( BOOLEAN, … )`
fn format_rows<'a>(
    name: &str,
    input: &'a RecordBatch,
    value: impl Fn(usize) -> Option<FormatValue<'a>>,
) -> Result<Arc<dyn Array>, Box<dyn std::error::Error>> {
    let text = |i: usize| {
        input
            .column(i)
            .as_any()
            .downcast_ref::<StringArray>()
            .ok_or_else(|| format!("{name} expected VARCHAR"))
    };
    let n = input.num_columns();
    let (formats, locales) = (text(n - 2)?, text(n - 1)?);
    // The format is nearly always one literal for every row: read it once.
    let mut last: Option<(&str, &str, Formatter)> = None;
    let mut out = Vec::with_capacity(input.num_rows());
    for row in 0..input.num_rows() {
        let Some(v) = value(row) else {
            out.push(None);
            continue;
        };
        if formats.is_null(row) || locales.is_null(row) {
            out.push(None);
            continue;
        }
        let (f, l) = (formats.value(row), locales.value(row));
        if !matches!(&last, Some((lf, ll, _)) if *lf == f && *ll == l) {
            last = Some((f, l, Formatter::new(f, l)?));
        }
        let formatter = &last.as_ref().expect("set above").2;
        out.push(Some(formatter.format(v)?));
    }
    Ok(Arc::new(StringArray::from(out)))
}

struct FormatNumber;
struct FormatDateTime;
struct FormatBool;
struct FormatBlank;

fn format_signature(value: Option<DataType>) -> Vec<ArrowFunctionSignature> {
    let mut args: Vec<DataType> = value.into_iter().collect();
    args.extend([DataType::Utf8, DataType::Utf8]);
    vec![ArrowFunctionSignature::exact(args, DataType::Utf8)]
}

impl VArrowScalar for FormatNumber {
    type State = ();

    fn invoke(
        _: &Self::State,
        input: RecordBatch,
    ) -> Result<Arc<dyn Array>, Box<dyn std::error::Error>> {
        let values = input
            .column(0)
            .as_any()
            .downcast_ref::<Float64Array>()
            .ok_or("dax_format_number expected DOUBLE")?;
        format_rows("dax_format_number", &input, |i| {
            (!values.is_null(i)).then(|| FormatValue::Number(values.value(i)))
        })
    }

    fn signatures() -> Vec<ArrowFunctionSignature> {
        format_signature(Some(DataType::Float64))
    }
}

impl VArrowScalar for FormatDateTime {
    type State = ();

    fn invoke(
        _: &Self::State,
        input: RecordBatch,
    ) -> Result<Arc<dyn Array>, Box<dyn std::error::Error>> {
        let values = input
            .column(0)
            .as_any()
            .downcast_ref::<Int64Array>()
            .ok_or("dax_format_datetime expected BIGINT")?;
        format_rows("dax_format_datetime", &input, |i| {
            (!values.is_null(i))
                .then(|| FormatValue::DateTime(values.value(i) + SERIAL_EPOCH_MICROS))
        })
    }

    fn signatures() -> Vec<ArrowFunctionSignature> {
        format_signature(Some(DataType::Int64))
    }
}

impl VArrowScalar for FormatBool {
    type State = ();

    fn invoke(
        _: &Self::State,
        input: RecordBatch,
    ) -> Result<Arc<dyn Array>, Box<dyn std::error::Error>> {
        let values = input
            .column(0)
            .as_any()
            .downcast_ref::<BooleanArray>()
            .ok_or("dax_format_bool expected BOOLEAN")?;
        format_rows("dax_format_bool", &input, |i| {
            (!values.is_null(i)).then(|| FormatValue::Bool(values.value(i)))
        })
    }

    fn signatures() -> Vec<ArrowFunctionSignature> {
        format_signature(Some(DataType::Boolean))
    }
}

impl VArrowScalar for FormatBlank {
    type State = ();

    fn invoke(
        _: &Self::State,
        input: RecordBatch,
    ) -> Result<Arc<dyn Array>, Box<dyn std::error::Error>> {
        format_rows("dax_format_blank", &input, |_| Some(FormatValue::Blank))
    }

    fn signatures() -> Vec<ArrowFunctionSignature> {
        format_signature(None)
    }
}

/// `dax_concat_sorted ( BIGINT[], VARCHAR[], VARCHAR )`: CONCATENATEX over one text column
/// with an order expression. For each row, the places its items have in that order
/// (equal for ties) and their texts, both in storage order, and the delimiter. The
/// interpreter calls the same sort, `charted_dax::ties`.
struct ConcatSorted;

impl VArrowScalar for ConcatSorted {
    type State = ();

    fn invoke(
        _: &Self::State,
        input: RecordBatch,
    ) -> Result<Arc<dyn Array>, Box<dyn std::error::Error>> {
        let list = |i: usize| {
            input
                .column(i)
                .as_any()
                .downcast_ref::<ListArray>()
                .ok_or("dax_concat_sorted expected a list")
        };
        let (places, texts) = (list(0)?, list(1)?);
        let delimiters = input
            .column(2)
            .as_any()
            .downcast_ref::<StringArray>()
            .ok_or("dax_concat_sorted expected VARCHAR")?;
        let mut out = Vec::with_capacity(input.num_rows());
        for row in 0..input.num_rows() {
            // No items at all: blank.
            if places.is_null(row) || texts.is_null(row) || delimiters.is_null(row) {
                out.push(None);
                continue;
            }
            let (places, texts) = (places.value(row), texts.value(row));
            let places = places
                .as_any()
                .downcast_ref::<Int64Array>()
                .ok_or("dax_concat_sorted expected BIGINT[]")?;
            let texts = texts
                .as_any()
                .downcast_ref::<StringArray>()
                .ok_or("dax_concat_sorted expected VARCHAR[]")?;
            if places.len() != texts.len() {
                return Err("dax_concat_sorted expected lists of one length".into());
            }
            let mut items: Vec<(i64, &str)> = (0..texts.len())
                .filter(|i| !texts.is_null(*i))
                .map(|i| (places.value(i), texts.value(i)))
                .collect();
            charted_dax::ties::sort_as_power_bi(&mut items, |a, b| a.0.cmp(&b.0));
            let texts: Vec<&str> = items.into_iter().map(|(_, t)| t).collect();
            out.push(Some(texts.join(delimiters.value(row))));
        }
        Ok(Arc::new(StringArray::from(out)))
    }

    fn signatures() -> Vec<ArrowFunctionSignature> {
        let list = |of| DataType::List(Arc::new(Field::new("item", of, true)));
        vec![ArrowFunctionSignature::exact(
            vec![list(DataType::Int64), list(DataType::Utf8), DataType::Utf8],
            DataType::Utf8,
        )]
    }
}

/// The project's analytical database. Cheap to clone; each clone shares the database.
#[derive(Clone)]
pub struct Database {
    open: Arc<Open>,
}

/// A database that is open. It closes with the last [`Database`] or [`Conn`] on it.
struct Open {
    /// None only while it closes.
    conn: Option<std::sync::Mutex<Connection>>,
    /// Its file, as [`FILES`] knows it.
    file: Option<PathBuf>,
}

/// The database files open in this process. DuckDB must not have one open twice: each would
/// write its own state over the other's, and leave a file that can't be read, or that gives
/// wrong rows. A query still running when its project is closed keeps the file open, so the
/// project opened again joins it.
static FILES: std::sync::Mutex<BTreeMap<PathBuf, Weak<Open>>> =
    std::sync::Mutex::new(BTreeMap::new());
/// Told whenever a file has closed.
static CLOSED: std::sync::Condvar = std::sync::Condvar::new();

fn files() -> std::sync::MutexGuard<'static, BTreeMap<PathBuf, Weak<Open>>> {
    FILES.lock().unwrap_or_else(|p| p.into_inner())
}

impl Drop for Open {
    fn drop(&mut self) {
        // Closing writes what is left to write. Only then can the file be opened again.
        self.conn = None;
        if let Some(file) = &self.file {
            files().remove(file);
            CLOSED.notify_all();
        }
    }
}

/// A connection of its own to an open database, which stays open for as long as this lives.
pub struct Conn {
    /// First, so that it ends before the database can close.
    conn: Connection,
    _open: Arc<Open>,
}

impl std::ops::Deref for Conn {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.conn
    }
}

impl Database {
    /// Opens (or creates) a database file, or an in-memory database for `None`. A file this
    /// process has open already is the same database again, as it was set up then.
    pub fn open(path: Option<&Path>, options: &DbOptions) -> Result<Self, DbError> {
        let Some(path) = path else {
            let conn = Connection::open_in_memory()?;
            return Self::set_up(conn, None, options);
        };
        let dir = path.parent().unwrap_or(Path::new("."));
        let failed = |source| DbError::Io {
            path: dir.to_path_buf(),
            source,
        };
        std::fs::create_dir_all(dir).map_err(failed)?;
        // One name for the file, whichever way the path to it goes.
        let file = std::fs::canonicalize(dir)
            .map_err(failed)?
            .join(path.file_name().unwrap_or_default());
        let mut open = files();
        while let Some(there) = open.get(&file) {
            if let Some(there) = there.upgrade() {
                return Ok(Self { open: there });
            }
            // Its last user is gone and it is still closing.
            open = CLOSED.wait(open).unwrap_or_else(|p| p.into_inner());
        }
        // Nobody else can open it until this is done.
        let conn = Connection::open(path)?;
        let db = Self::set_up(conn, Some(file.clone()), options);
        match db {
            Ok(db) => {
                open.insert(file, Arc::downgrade(&db.open));
                Ok(db)
            }
            Err(e) => Err(e),
        }
    }

    fn set_up(
        conn: Connection,
        file: Option<PathBuf>,
        options: &DbOptions,
    ) -> Result<Self, DbError> {
        let mut setup = String::from(
            "SET autoinstall_known_extensions = false; SET autoload_known_extensions = false;",
        );
        if let Some(m) = &options.memory_limit {
            setup.push_str(&format!("SET memory_limit = {};", sql::string(m)));
        }
        if let Some(t) = &options.temp_directory {
            std::fs::create_dir_all(t).map_err(|source| DbError::Io {
                path: t.clone(),
                source,
            })?;
            setup.push_str(&format!(
                "SET temp_directory = {};",
                sql::string(&t.display().to_string())
            ));
        }
        if let Some(n) = options.threads {
            setup.push_str(&format!("SET threads = {n};"));
        }
        if options.memory_limit.is_none() {
            // DuckDB's own default is 80 % of the memory, which leaves too little for the
            // rest of the computer.
            let own: String =
                conn.query_row("SELECT current_setting('memory_limit')", [], |r| r.get(0))?;
            if let Some(limit) = quarter_of_memory(&own) {
                setup.push_str(&format!("SET memory_limit = {};", sql::string(&limit)));
            }
        }
        conn.execute_batch(&setup)?;
        // FORMAT "General Number" and `"" & number`. The compiler emits this name;
        // the body is the same function the interpreter calls.
        conn.register_scalar_function::<GeneralNumber>("dax_general_number")?;
        // FORMAT: see `format_rows`.
        conn.register_scalar_function::<FormatNumber>("dax_format_number")?;
        conn.register_scalar_function::<FormatDateTime>("dax_format_datetime")?;
        conn.register_scalar_function::<FormatBool>("dax_format_bool")?;
        conn.register_scalar_function::<FormatBlank>("dax_format_blank")?;
        conn.register_scalar_function::<ConcatSorted>("dax_concat_sorted")?;
        Ok(Self {
            open: Arc::new(Open {
                conn: Some(std::sync::Mutex::new(conn)),
                file,
            }),
        })
    }

    /// A fresh connection to the same database, for running queries in parallel.
    pub fn connection(&self) -> Result<Conn, DbError> {
        Ok(Conn {
            conn: self.lock().try_clone()?,
            _open: self.open.clone(),
        })
    }

    /// A connection that goes on seeing the tables as they are now, however long it is
    /// used: what is loaded or changed afterwards isn't there for it.
    pub fn pinned(&self) -> Result<Conn, DbError> {
        let conn = self.connection()?;
        // The transaction begins with the first look, not with BEGIN.
        conn.execute_batch("BEGIN TRANSACTION; SELECT count(*) FROM duckdb_tables();")?;
        Ok(conn)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        let conn = self.open.conn.as_ref().expect("open until it is dropped");
        conn.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn execute(&self, sql: &str) -> Result<(), DbError> {
        Ok(self.lock().execute_batch(fits(sql)?)?)
    }

    /// Runs statements as one: all of them, or none when one fails.
    pub fn execute_together(&self, sql: &str) -> Result<(), DbError> {
        let conn = self.lock();
        let done = conn.execute_batch(fits(&format!("BEGIN TRANSACTION; {sql}; COMMIT"))?);
        if done.is_err() {
            let _ = conn.execute_batch("ROLLBACK");
        }
        Ok(done?)
    }

    pub fn arrow(&self, sql: &str) -> Result<Vec<u8>, DbError> {
        let conn = self.connection()?;
        Ok(query_arrow_ipc(&conn, sql)?)
    }

    /// Runs `sql` and returns each row as a JSON object (via DuckDB's `to_json`).
    pub fn json_rows(&self, sql: &str, limit: Option<u64>) -> Result<Vec<String>, DbError> {
        let limit = limit.map(|n| format!(" LIMIT {n}")).unwrap_or_default();
        json_rows(&*self.connection()?, &format!("({sql}) AS q{limit}"))
    }

    /// Like `json_rows`, or None if it takes longer than `limit` or is cancelled.
    pub fn json_rows_within(
        &self,
        sql: &str,
        limit: std::time::Duration,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Option<Vec<String>>, DbError> {
        let conn = self.connection()?;
        let handle = conn.interrupt_handle();
        let late = std::sync::atomic::AtomicBool::new(false);
        let (done, waiting) = std::sync::mpsc::channel::<()>();
        std::thread::scope(|s| {
            s.spawn(|| {
                let waiting = waiting;
                let start = std::time::Instant::now();
                let wait = std::time::Duration::from_millis(50);
                // Again and again: an interrupt before the statement starts is forgotten.
                while waiting.recv_timeout(wait.min(limit))
                    == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                {
                    if start.elapsed() >= limit || cancelled() {
                        late.store(true, std::sync::atomic::Ordering::Relaxed);
                        handle.interrupt();
                    }
                }
            });
            let result = json_rows(&conn, &format!("({sql}) AS q"));
            drop(done);
            match result {
                Err(_) if late.load(std::sync::atomic::Ordering::Relaxed) => Ok(None),
                r => r.map(Some),
            }
        })
    }

    /// Runs `sql` and returns the result as CSV text with a header row.
    pub fn csv(&self, sql: &str) -> Result<String, DbError> {
        let dir = std::env::temp_dir().join(format!("charted-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|source| DbError::Io {
            path: dir.clone(),
            source,
        })?;
        let file = dir.join("out.csv");
        self.execute(&format!(
            "COPY ({sql}) TO {} (FORMAT csv, HEADER true)",
            sql::string(&file.display().to_string())
        ))?;
        let text = std::fs::read_to_string(&file).map_err(|source| DbError::Io {
            path: file.clone(),
            source,
        })?;
        let _ = std::fs::remove_dir_all(&dir);
        Ok(text)
    }

    pub fn query_u64(&self, sql: &str) -> Result<u64, DbError> {
        Ok(self
            .lock()
            .query_row(fits(sql)?, [], |r| r.get::<_, i64>(0))? as u64)
    }

    /// The one value of a query, as text; `None` for NULL.
    pub fn query_text(&self, sql: &str) -> Result<Option<String>, DbError> {
        Ok(self.lock().query_row(fits(sql)?, [], |r| r.get(0))?)
    }

    pub fn table_exists(&self, table: &str) -> Result<bool, DbError> {
        let conn = self.lock();
        let n: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'main' AND table_name = ?",
            [table],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// Columns of a table or of any SELECT, in order.
    pub fn describe(&self, relation_sql: &str) -> Result<Vec<ColumnInfo>, DbError> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!("DESCRIBE {}", fits(relation_sql)?))?;
        let rows = stmt.query_map([], |r| {
            Ok(ColumnInfo {
                name: r.get(0)?,
                duckdb_type: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Materialises `select_sql` as table `table`, replacing any previous contents.
    pub fn materialise(&self, table: &str, select_sql: &str) -> Result<u64, DbError> {
        let t = sql::ident(table);
        self.execute(&format!("CREATE OR REPLACE TABLE {t} AS {select_sql}"))?;
        self.query_u64(&format!("SELECT count(*) FROM {t}"))
    }

    /// Adds batches to the end of a table, in order, until `next` has no more. The columns
    /// must be the table's, in its order. Rows go to the database as they come, so only a
    /// batch at a time is held.
    pub fn append<E: From<DbError>>(
        &self,
        table: &str,
        mut next: impl FnMut() -> Result<Option<RecordBatch>, E>,
    ) -> Result<(), E> {
        let conn = self.connection()?;
        let mut appender = conn.appender(table).map_err(DbError::from)?;
        while let Some(batch) = next()? {
            appender.append_record_batch(batch).map_err(DbError::from)?;
        }
        Ok(appender.flush().map_err(DbError::from)?)
    }

    pub fn interrupt_handle(&self) -> Arc<InterruptHandle> {
        self.lock().interrupt_handle()
    }
}

/// Runs `sql`, whose `columns` columns are all VARCHAR, and returns its rows.
pub fn text_rows(
    conn: &Connection,
    sql: &str,
    columns: usize,
) -> Result<Vec<Vec<Option<String>>>, DbError> {
    let mut stmt = conn.prepare(fits(sql)?)?;
    let rows = stmt.query_map([], |r| (0..columns).map(|i| r.get(i)).collect())?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duckdb_leaves_most_of_the_memory_to_others() {
        assert_eq!(quarter_of_memory("19.1 GiB").unwrap(), "6112MiB");
        assert_eq!(quarter_of_memory("3.2 GiB").unwrap(), "1024MiB");
        assert_eq!(quarter_of_memory("800.0 MiB").unwrap(), "800MiB");
        assert_eq!(quarter_of_memory("a lot"), None);
        let limit = |o: &DbOptions| {
            let db = Database::open(None, o).unwrap();
            db.query_text("SELECT current_setting('memory_limit')")
                .unwrap()
                .unwrap()
        };
        let own: String = Connection::open_in_memory()
            .unwrap()
            .query_row("SELECT current_setting('memory_limit')", [], |r| r.get(0))
            .unwrap();
        assert_ne!(limit(&DbOptions::default()), own);
        let asked = DbOptions {
            memory_limit: Some("1GiB".into()),
            ..Default::default()
        };
        assert_eq!(limit(&asked), "1.0 GiB");
    }

    /// Every way in refuses it before DuckDB sees it.
    #[test]
    fn sql_that_would_fill_the_memory_is_refused() {
        let db = Database::open(None, &DbOptions::default()).unwrap();
        let long = format!("SELECT 1 AS a -- {}", "x".repeat(MAX_SQL));
        let limit = std::time::Duration::from_secs(5);
        let conn = db.connection().unwrap();
        let refused = [
            db.execute(&long).err(),
            db.arrow(&long).err(),
            db.json_rows(&long, None).err(),
            db.json_rows_within(&long, limit, &|| false).err(),
            db.csv(&long).err(),
            db.query_u64(&long).err(),
            db.query_text(&long).err(),
            db.describe(&long).err(),
            db.materialise("t", &long).err(),
            text_rows(&conn, &long, 1).err(),
            // A chart's own path (`api::DataJob`).
            query_arrow_ipc(&conn, &long).err().map(DbError::from),
        ];
        for (i, e) in refused.iter().enumerate() {
            let said = e.as_ref().map(|e| e.to_string());
            assert_eq!(said, Some(TooLong.to_string()), "{i}");
        }
        assert!(db.execute(&long[..MAX_SQL]).is_ok());
    }

    #[test]
    fn materialises_and_describes() {
        let db = Database::open(None, &DbOptions::default()).unwrap();
        let rows = db
            .materialise(
                "my table",
                "SELECT range AS id, 'x' AS label FROM range(10)",
            )
            .unwrap();
        assert_eq!(rows, 10);
        assert!(db.table_exists("my table").unwrap());
        let cols = db.describe(&sql::ident("my table")).unwrap();
        assert_eq!(
            cols.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["id", "label"]
        );
        assert_eq!(cols[0].duckdb_type, "BIGINT");
    }

    /// FORMAT's scalars give what `charted_dax::format` gives, leave a NULL value to
    /// the caller, fail on a bad locale, and can be caught by TRY (IFERROR).
    #[test]
    fn format_scalars_call_the_shared_engine() {
        let db = Database::open(None, &DbOptions::default()).unwrap();
        let conn = db.connection().unwrap();
        let val = |sql: &str| -> Result<Option<String>, String> {
            conn.query_row(&format!("SELECT {sql}"), [], |r| r.get(0))
                .map_err(|e| e.to_string())
        };
        for (sql, want) in [
            (
                "dax_format_number(1234567.891, '#,0.00', '')",
                Some("1,234,567.89"),
            ),
            (
                "dax_format_number(1234567.891, '#,0.00', 'de-DE')",
                Some("1.234.567,89"),
            ),
            (
                "dax_format_number(45000, 'yyyy-mm-dd', '')",
                Some("2023-03-15"),
            ),
            (
                "dax_format_datetime(epoch_us(TIMESTAMP '2008-03-12 17:07:31'), 'General Date', '')",
                Some("3/12/2008 5:07:31 PM"),
            ),
            (
                "dax_format_datetime(epoch_us(CAST(DATE '1899-12-31' AS TIMESTAMP)), '0', '')",
                Some("1"),
            ),
            ("dax_format_bool(TRUE, 'Yes/No', '')", Some("Yes")),
            ("dax_format_blank('0;-0;0;\"none\"', '')", Some("")),
            ("dax_format_blank('0.00', '')", Some("")),
            ("dax_format_number(NULL, '0', '')", None),
        ] {
            assert_eq!(val(sql).unwrap().as_deref(), want, "{sql}");
        }
        // One formatter per run of equal formats: each row still gets its own.
        let rows: String = conn
            .query_row(
                "SELECT string_agg(dax_format_number(x, f, ''), ' ' ORDER BY x) \
                 FROM (VALUES (1.5, '0.00'), (2.5, '0.00'), (3.5, '0'), (4.5, '0.0%')) AS t(x, f)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, "1.50 2.50 4 450.0%");
        let err = val("dax_format_number(1, '0', 'xx-XX')").unwrap_err();
        assert!(err.contains("doesn't know the locale"), "{err}");
        assert!(val("dax_format_number(1e300, 'yyyy', '')").is_err());
        assert_eq!(
            val(
                "CAST(TRY(struct_pack(v := dax_format_number(1e300, 'yyyy', ''))) IS NULL AS VARCHAR)"
            ),
            Ok(Some("true".into()))
        );
    }

    #[test]
    fn extensions_never_autoload() {
        let db = Database::open(None, &DbOptions::default()).unwrap();
        let conn = db.connection().unwrap();
        let v: String = conn
            .query_row(
                "SELECT current_setting('autoinstall_known_extensions')::VARCHAR",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v, "false");
    }

    #[test]
    fn general_number_udf_matches_the_formatter() {
        let db = Database::open(None, &DbOptions::default()).unwrap();
        let conn = db.connection().unwrap();
        let cases = [
            "4010.0/27",
            "1409.0/22",
            "776.0/11",
            "1.0/3",
            "0.1+0.2",
            "100000000000000.5",
            "1e20/3",
            "1e-10/3",
            "-2.5",
            "0.0",
            "CAST(NULL AS DOUBLE)",
            "1.0/0",
            "-1.0/0",
            "0.0/0",
        ];
        for expr in cases {
            let sql: Option<String> = conn
                .query_row(
                    &format!("SELECT dax_general_number(CAST(({expr}) AS DOUBLE))"),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            let want = if expr.contains("NULL") {
                None
            } else {
                let x: f64 = conn
                    .query_row(&format!("SELECT CAST(({expr}) AS DOUBLE)"), [], |r| {
                        r.get(0)
                    })
                    .unwrap();
                Some(charted_dax::format::general_number(x))
            };
            assert_eq!(sql.as_deref(), want.as_deref(), "{expr}");
        }
    }

    #[test]
    fn concat_sorted_reads_many_lists_of_any_length() {
        let db = Database::open(None, &DbOptions::default()).unwrap();
        let one = |sql: &str| -> Option<String> {
            let conn = db.lock();
            conn.query_row(sql, [], |r| r.get(0)).unwrap()
        };
        assert_eq!(
            one("SELECT dax_concat_sorted([2, 1, 2], ['a', '', 'ü'], ' · ')").as_deref(),
            Some(" · a · ü")
        );
        assert_eq!(
            one("SELECT dax_concat_sorted(NULL::BIGINT[], NULL::VARCHAR[], ',')"),
            None
        );
        // More groups than one of DuckDB's vectors holds, of 0 to 9 items; and long ones.
        assert_eq!(
            one("SELECT CAST(count(*) FILTER (WHERE v = w) AS VARCHAR) FROM (\
                   SELECT dax_concat_sorted(list(-i ORDER BY i), list(CAST(i AS VARCHAR) ORDER BY i), ',') AS v, \
                          string_agg(CAST(i AS VARCHAR), ',' ORDER BY i DESC) AS w \
                   FROM (SELECT g, unnest(range(g % 10)) AS i FROM range(5000) t(g)) GROUP BY g)")
            .as_deref(),
            Some("4500")
        );
        assert_eq!(
            one("SELECT CAST(length(dax_concat_sorted(list(1), list('x'), '')) AS VARCHAR) FROM range(100000)")
                .as_deref(),
            Some("100000")
        );
    }
}

/// DuckDB's messages for the commonest source problems, in plain words; others as
/// they are.
pub fn plain(e: &str) -> String {
    let quoted = |after: &str| {
        let rest = &e[e.find(after)? + after.len()..];
        let q = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        rest[1..].split(q).next().map(String::from)
    };
    if let Some(f) = quoted("No files found that match the pattern ") {
        return format!("{f} doesn't exist (was it moved or renamed?)");
    }
    if let Some(f) = quoted("No magic bytes found at end of file ") {
        return format!("{f} isn't a Parquet file, or it is damaged");
    }
    if let Some(f) = quoted("Malformed JSON in file ") {
        let at = e
            .split(", at ")
            .nth(1)
            .map(|s| s.split(':').next().unwrap_or(s))
            .unwrap_or("");
        return format!("{f} isn't valid JSON ({at})");
    }
    e.to_string()
}

#[cfg(test)]
mod plain_tests {
    use super::plain;

    #[test]
    fn common_source_errors_read_plainly() {
        assert_eq!(
            plain(r#"IO Error: No files found that match the pattern "/d/a.csv""#),
            "/d/a.csv doesn't exist (was it moved or renamed?)"
        );
        assert_eq!(
            plain("Invalid Input Error: No magic bytes found at end of file '/d/b.parquet'"),
            "/d/b.parquet isn't a Parquet file, or it is damaged"
        );
        assert_eq!(
            plain(
                r#"Invalid Input Error: Malformed JSON in file "/d/c.json", at byte 2 in record/value 2: unexpected character."#
            ),
            "/d/c.json isn't valid JSON (byte 2 in record/value 2)"
        );
        assert_eq!(plain("Binder Error: x"), "Binder Error: x");
    }
}
