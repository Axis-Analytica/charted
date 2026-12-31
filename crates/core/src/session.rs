//! An open project: model + undo history + loaded data, with crash recovery.

use charted_compiler::steps::{self, Query, Source};
use charted_engine::{Database, DbError, DbOptions, sql};
use charted_model::{Change, ChangeError, ColumnKind, ColumnProperty, History, Model};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use ts_rs::TS;

use crate::api::InFlight;
use crate::dataview::{self, SharedIndexes, View, ViewSpec};
use crate::postgres::Connection;
use crate::project::{Project, ProjectError};
use crate::saving::{Disk, Pending};

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error(transparent)]
    Change(#[from] ChangeError),
    #[error("{0}")]
    Db(#[from] DbError),
    #[error("{0}")]
    Invalid(String),
    #[error("this project is already open in another charted window (process {pid})")]
    Locked { pid: u32 },
    #[error("no project is open")]
    NoProject,
    /// A source needs a DuckDB extension that must be downloaded first (its name).
    #[error(
        "this source needs DuckDB's {0} extension, which charted downloads from extensions.duckdb.org once you agree"
    )]
    Consent(String),
    /// A database password isn't in the keyring (the connection, as user@host:port/db).
    #[error("enter the password for {0}")]
    Password(String),
    /// A PostgreSQL source that couldn't be read, and why.
    #[error("{0}")]
    Postgres(Box<crate::postgres::Problem>),
    /// A `.pbix` or `.pbit` that can't be opened: the message says why and what to do.
    #[error("{}", .0.message())]
    PowerBiDesktopFile(crate::pbix::DesktopFile),
    /// A template would hold rows that aren't made up, and nobody has said it may: the
    /// tables, with how many rows.
    #[error("this template would hold rows of your data, which anyone who gets the file can read: {}. Nothing was written", .0.join(", "))]
    RealRows(Vec<String>),
    /// A file that couldn't be written, with what to do about it.
    #[error("couldn't write {}: {}", .0.display(), crate::atomic::advice(.0, .1))]
    CantWrite(PathBuf, #[source] std::io::Error),
}

impl CoreError {
    /// A stable code the UI can switch on.
    pub fn code(&self) -> &'static str {
        match self {
            CoreError::Project(ProjectError::NotAProject { .. }) => "notAProject",
            CoreError::Project(ProjectError::TooNew { .. }) => "tooNew",
            CoreError::Project(
                ProjectError::NotSaved { code, .. } | ProjectError::NotExported { code, .. },
            ) => code,
            CoreError::Project(_) => "project",
            CoreError::Change(_) => "invalidChange",
            CoreError::Db(_) => "database",
            CoreError::Invalid(_) => "invalid",
            CoreError::Locked { .. } => "locked",
            CoreError::NoProject => "noProject",
            CoreError::Consent(_) => "consent",
            CoreError::Password(_) => "password",
            CoreError::Postgres(p) if p.trouble == crate::postgres::Trouble::Password => {
                "passwordRefused"
            }
            CoreError::Postgres(_) => "postgres",
            CoreError::PowerBiDesktopFile(_) => "powerBiDesktopFile",
            CoreError::RealRows(_) => "realRows",
            CoreError::CantWrite(path, e) => crate::atomic::trouble(path, e),
        }
    }

    /// Whether the whole server or connection is out of reach, not one table.
    fn is_away(&self) -> bool {
        use crate::postgres::Trouble;
        match self {
            CoreError::Consent(_) | CoreError::Password(_) => true,
            CoreError::Postgres(p) => !matches!(
                p.trouble,
                Trouble::Table | Trouble::Permission | Trouble::Other
            ),
            _ => false,
        }
    }

    /// What the error is about, when the UI needs it to offer a fix (the extension to
    /// download, the connection needing a password).
    pub fn detail(&self) -> Option<String> {
        match self {
            CoreError::Consent(x) | CoreError::Password(x) => Some(x.clone()),
            CoreError::Postgres(p) if p.trouble == crate::postgres::Trouble::Password => {
                Some(p.connection())
            }
            CoreError::Postgres(p) => serde_json::to_string(p).ok(),
            CoreError::PowerBiDesktopFile(kind) => Some(kind.name().into()),
            CoreError::CantWrite(path, _)
            | CoreError::Project(
                ProjectError::NotSaved { path, .. } | ProjectError::NotExported { path, .. },
            ) => Some(path.display().to_string()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TableStats {
    pub id: String,
    #[ts(type = "number")]
    pub rows: u64,
}

/// How a table is loaded, for display.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QuerySummary {
    pub id: String,
    pub name: String,
    /// The DuckDB table it loads (a model table's `source`).
    pub table: String,
    pub source_path: String,
    pub sql: String,
    pub definition: Query,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecoveryInfo {
    /// Unix time (seconds) of the unsaved state that can be restored.
    #[ts(type = "number")]
    pub saved_at: u64,
}

/// Everything the UI needs to render the open project.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectSnapshot {
    pub name: String,
    pub path: String,
    pub model: Model,
    pub dirty: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    /// The agent request the latest undo entry belongs to (see [`Session::commit_grouped`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub undo_group: Option<String>,
    pub tables: Vec<TableStats>,
    pub queries: Vec<QuerySummary>,
    pub warnings: Vec<String>,
    pub recovery: Option<RecoveryInfo>,
    /// What a Power BI import just brought across (shown once, until dismissed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_report: Option<crate::pbimport::ImportReport>,
    /// Why calculated tables and columns could not be computed, by table or column id.
    #[serde(default)]
    pub calc_errors: std::collections::BTreeMap<String, String>,
    /// The tables whose rows are made up (see [`crate::madeup`]).
    #[serde(default)]
    pub made_up: Vec<crate::madeup::MadeUpTable>,
    /// Everything in the project is rows charted made up on this computer, so an agent may
    /// see it unless the user turned that off (see [`crate::invented`]). For display: what
    /// an agent gets is checked anew each time.
    #[serde(default)]
    pub all_made_up: bool,
    /// Another number after each time rows were loaded: what a visual showed before may be
    /// out of date though the model is the same.
    #[serde(default)]
    #[ts(type = "number")]
    pub loaded: u64,
    /// The roles of visuals that use field parameters, with the fields picked in them
    /// (see [`crate::fieldparams`]), by visual id.
    #[serde(default)]
    pub expanded_roles: std::collections::BTreeMap<
        String,
        std::collections::BTreeMap<String, Vec<charted_model::Projection>>,
    >,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecoveryFile {
    generation: u64,
    /// The generation of the save that was under way when this was written. These edits came
    /// after what it saves, so they go on from that one just as well.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    saving: Option<u64>,
    saved_at: u64,
    model: Model,
    /// The queries, whose rows are loaded again with them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    queries: Option<Vec<Query>>,
}

/// The tables whose rows come from a query that isn't saved, each with the generation of
/// the last save that didn't have it. The rows are on the disk as soon as a query is
/// applied, and the query only with the next save.
type Ahead = std::collections::BTreeMap<String, u64>;

fn ahead_path(cache: &Path) -> PathBuf {
    cache.join("ahead.json")
}

fn read_ahead(cache: &Path) -> Ahead {
    let text = std::fs::read_to_string(ahead_path(cache)).ok();
    text.and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_ahead(cache: &Path, ahead: &Ahead) -> Result<(), CoreError> {
    let path = ahead_path(cache);
    let done = match ahead.is_empty() {
        true => match std::fs::remove_file(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        },
        false => crate::atomic::write(&path, &serde_json::to_vec(ahead).unwrap_or_default()),
    };
    Ok(done.map_err(|source| ProjectError::Io { path, source })?)
}

fn same_queries(a: &[Query], b: &[Query]) -> bool {
    a.len() == b.len() && a.iter().all(|q| b.contains(q))
}

/// Prevents two charted windows editing the same project.
pub(crate) struct Lock {
    path: PathBuf,
}

/// The running program that has the project with this cache open. It may be this one.
pub(crate) fn holder(cache: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(cache.join("lock")).ok()?;
    let pid = text.trim().parse::<u32>().ok()?;
    (pid == std::process::id() || crate::os::pid_alive(pid)).then_some(pid)
}

impl Lock {
    pub(crate) fn acquire(cache: &Path) -> Result<Self, CoreError> {
        if let Some(pid) = holder(cache).filter(|pid| *pid != std::process::id()) {
            return Err(CoreError::Locked { pid });
        }
        let path = cache.join("lock");
        // Nothing waits for the disk: after a power cut nobody has the project open.
        std::fs::create_dir_all(cache)
            .and_then(|()| std::fs::write(&path, std::process::id().to_string()))
            .map_err(|source| ProjectError::Io {
                path: path.clone(),
                source,
            })?;
        Ok(Self { path })
    }
}

/// A save, ready to run without the session: see [`Session::begin_save`].
pub(crate) struct SaveJob {
    project: Project,
    /// The library of fonts to copy the report's from.
    fonts: Option<PathBuf>,
    done: Arc<Mutex<Option<Saved>>>,
    held: crate::turn::Held,
    /// The project stays locked until its save is over.
    lock: Arc<Lock>,
    in_flight: InFlight,
    disk: Arc<dyn Disk>,
}

/// How a save ended: the generation it wrote, or none when it failed.
struct Saved(Option<u64>);

impl SaveJob {
    /// Writes the project. The session takes the outcome in at `end_save`.
    pub fn run(self) -> Result<(), CoreError> {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.write()));
        let (pending, result) = match result {
            Ok(Ok((generation, pending))) => {
                self.done(Some(generation));
                (pending, Ok(()))
            }
            failed => {
                self.done(None);
                let why = || CoreError::Invalid("couldn't save: something went wrong".into());
                (None, failed.unwrap_or_else(|_| Err(why())).map(|_| ()))
            }
        };
        let Some(pending) = pending else {
            return result;
        };
        // The save has happened, whatever comes: nobody waits for the rest of it but the
        // next save and closing.
        let Self {
            held,
            lock,
            in_flight,
            disk,
            ..
        } = self;
        let settle = move || {
            crate::project::settle(&pending, &*disk);
            drop((lock, in_flight));
            drop(held);
        };
        let thread = std::thread::Builder::new().name("charted-save".into());
        // With no thread to spare the journal stays, and the next save or open settles it.
        if let Err(e) = thread.spawn(settle) {
            tracing::warn!("the save is left to settle later: {e}");
        }
        result
    }

    fn write(&self) -> Result<(u64, Option<Pending>), CoreError> {
        if let Some(library) = &self.fonts {
            let report = serde_json::to_value(&self.project.model.report).unwrap_or_default();
            crate::fonts::bundle(library, &self.project.dir, &report)?;
        }
        let Some(plan) = self.project.plan_save()? else {
            return Ok((self.project.manifest.generation, None));
        };
        let generation = plan.generation();
        Ok((generation, Some(plan.carry_out(&*self.disk)?)))
    }

    fn done(&self, generation: Option<u64>) {
        *self.done.lock().unwrap_or_else(|p| p.into_inner()) = Some(Saved(generation));
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A number no load before had, in this project or another.
fn next_load() -> u64 {
    static LOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    LOADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Loads one query's rows into its table. Only for queries that read a file directly
/// (the sample); a session loads through `Session::load`.
pub fn load_query(db: &Database, query: &Query, project_dir: &str) -> Result<u64, CoreError> {
    let sheets = Default::default();
    let ctx = steps::Ctx {
        project_dir,
        queries: std::slice::from_ref(query),
        sheets: &sheets,
    };
    let select = steps::to_sql(query, &ctx).map_err(|e| CoreError::Invalid(e.to_string()))?;
    materialise(db, query, &select)
}

/// Creates a table's data with its columns and no rows, for a table whose query can't be
/// read yet, so the model and report still work.
pub(crate) fn create_empty(db: &Database, table: &charted_model::Table) -> Result<(), CoreError> {
    let mut cols: Vec<String> = table
        .columns
        .iter()
        .filter_map(|c| match &c.kind {
            ColumnKind::Data { source_column } => Some(format!(
                "{} {}",
                sql::ident(source_column),
                charted_compiler::sqltype(c.data_type).unwrap_or("VARCHAR")
            )),
            ColumnKind::Calculated { .. } => None,
        })
        .collect();
    if cols.is_empty() {
        cols.push(format!("{NO_COLUMNS} VARCHAR"));
    }
    Ok(db.execute(&format!(
        "CREATE OR REPLACE TABLE {} ({})",
        sql::ident(&table.source),
        cols.join(", ")
    ))?)
}

/// The comment on a table that stands in for one that couldn't be loaded when the project
/// was opened: the next opening tries again.
const UNLOADED: &str = "charted: not loaded";

fn is_unloaded(db: &Database, table: &str) -> bool {
    db.query_u64(&format!(
        "SELECT count(*) FROM duckdb_tables() WHERE database_name = current_database() AND table_name = {} AND comment = {}",
        sql::string(table),
        sql::string(UNLOADED)
    ))
    .is_ok_and(|n| n > 0)
}

/// The days an automatic date table can have, and the years between its first and last
/// day within which it has every day.
const MOST_DAYS: u64 = 200_000;
const MOST_YEARS: i64 = 400;

/// Power BI's automatic date table has every day from the column's first year to its
/// last. One stray 9999-12-31 makes that three million, so over a very long time only
/// the years that the column has dates in are there, each of them whole.
fn whole_years(
    model: &Model,
    select: &str,
    dates: &charted_model::Table,
    owner: &charted_model::Table,
    column: &charted_model::Column,
) -> String {
    let day = (model.relationships.iter())
        .find(|r| r.from_column == column.id && r.to_table == dates.id)
        .and_then(|r| dates.column(&r.to_column));
    let Some(ColumnKind::Data { source_column }) = day.map(|d| &d.kind) else {
        return select.to_string();
    };
    let d = sql::ident(source_column);
    let of = match &column.kind {
        ColumnKind::Data { source_column } => sql::ident(source_column),
        ColumnKind::Calculated { .. } => {
            sql::ident(&charted_compiler::calc_column_name(&column.id))
        }
    };
    format!(
        "WITH days AS MATERIALIZED ({select}) SELECT * FROM days WHERE \
         (SELECT year(max({d})) - year(min({d})) FROM days) <= {MOST_YEARS} \
         OR year({d}) IN (SELECT year({of}) FROM {} WHERE {of} IS NOT NULL)",
        sql::ident(&owner.source)
    )
}

/// The SQL of a calculated table: exactly its model columns and types.
pub(crate) fn table_select(
    model: &Model,
    schema: &crate::visualq::Schema,
    t: &charted_model::Table,
) -> Result<String, String> {
    let calc = t.calculated.as_ref().expect("calculated table");
    if calc.language != charted_model::ExpressionLanguage::Dax {
        return Err("only DAX calculated tables can be computed".into());
    }
    let (select, shape) =
        charted_compiler::visual::calculated_table(model, schema, &calc.expression)
            .map_err(|e| e.to_string())?;
    let data: Vec<(&str, charted_model::DataType)> = t
        .columns
        .iter()
        .filter_map(|c| match &c.kind {
            ColumnKind::Data { source_column } => Some((source_column.as_str(), c.data_type)),
            _ => None,
        })
        .collect();
    Ok(if data.is_empty() {
        select
    } else {
        let cols: Vec<String> = data
            .iter()
            .map(|(name, ty)| {
                let n = sql::ident(name);
                let has = shape.iter().find(|(s, _)| s == name);
                match (has, charted_compiler::sqltype(*ty)) {
                    (Some((_, from)), _) => {
                        let from = charted_compiler::visual::ValueType::of(*from);
                        let v = charted_compiler::visual::store_as(&format!("s.{n}"), from, *ty);
                        format!("{v} AS {n}")
                    }
                    (None, Some(st)) => format!("CAST(NULL AS {st}) AS {n}"),
                    (None, None) => format!("NULL AS {n}"),
                }
            })
            .collect();
        format!("SELECT {} FROM ({select}) AS s", cols.join(", "))
    })
}

/// The project's cached data. It can have come with someone else's project, so it may
/// only hold tables, which is all charted makes: a view or a macro in it could read any
/// file, or contact any server, when a table's name is queried. A cache with one is
/// thrown away and loaded again.
///
/// One that is damaged is loaded again too: it must not keep a project from opening. The
/// file is kept beside it, for whoever looks into it.
fn open_cache(project: &Project) -> Result<Database, CoreError> {
    let path = project.database_path();
    let db = match Database::open(Some(&path), &db_options(project)) {
        Err(e) if path.exists() && is_damage(&e.to_string()) => {
            tracing::warn!("the project's cached data can't be read ({e}); loading it again");
            crate::atomic::rename(&path, &path.with_extension("damaged"))
                .map_err(|e| CoreError::Invalid(e.to_string()))?;
            let _ = std::fs::remove_file(path.with_extension("duckdb.wal"));
            Database::open(Some(&path), &db_options(project))?
        }
        db => db?,
    };
    if only_tables(&db)? {
        return Ok(db);
    }
    tracing::warn!("the project's cached data holds more than tables; loading it again");
    drop(db);
    std::fs::remove_file(&path).map_err(|e| CoreError::Invalid(e.to_string()))?;
    let _ = std::fs::remove_file(path.with_extension("duckdb.wal"));
    let db = Database::open(Some(&path), &db_options(project))?;
    match only_tables(&db)? {
        true => Ok(db),
        // A query of the project as it was open before still has the old one.
        false => Err(CoreError::Invalid(
            "the project's cached data is still in use; open the project again".into(),
        )),
    }
}

fn only_tables(db: &Database) -> Result<bool, CoreError> {
    let strange = db.query_u64(
        "SELECT (SELECT count(*) FROM duckdb_views() WHERE NOT internal AND database_name = current_database()) \
         + (SELECT count(*) FROM duckdb_functions() WHERE NOT internal AND database_name = current_database())",
    )?;
    Ok(strange == 0)
}

/// Whether DuckDB says that a database file is broken, or of a version it can't read; not that
/// it is in use, or that the disk or its permissions are in the way.
fn is_damage(error: &str) -> bool {
    [
        "Serialization Error",
        "not a valid DuckDB database file",
        "checksum",
        "orrupt",
        "INTERNAL Error",
        "Could not read enough bytes",
        // The same on Windows.
        "Could not read all bytes",
        "replaying WAL",
        "database file with version number",
    ]
    .iter()
    .any(|said| error.contains(said))
}

/// DuckDB has no tables without columns; Power BI does, for measures. This column stands
/// for none, in a table without rows.
const NO_COLUMNS: &str = "__no_columns";

/// Loads what a query gives into a table, also when that is no columns at all.
pub(crate) fn fill(db: &Database, table: &str, select: &str) -> Result<u64, DbError> {
    match db.materialise(table, select) {
        Err(e) if e.to_string().contains("SELECT list is empty") => db.materialise(
            table,
            &format!("SELECT CAST(NULL AS VARCHAR) AS {NO_COLUMNS} WHERE false"),
        ),
        r => r,
    }
}

fn materialise(db: &Database, query: &Query, select: &str) -> Result<u64, CoreError> {
    fill(db, &query.table, select).map_err(|e| {
        CoreError::Invalid(format!(
            "could not load \"{}\" from {}: {e}",
            query.name,
            query.source.path()
        ))
    })
}

pub struct Session {
    /// First, so that it ends (writing what is left) before the project is unlocked.
    autosave: crate::autosave::Autosave,
    pub project: Project,
    history: History,
    db: Database,
    indexes: SharedIndexes,
    schema: crate::visualq::Schema,
    /// What each calculated column was last computed from (expression, type, relationships).
    calc_state: std::collections::HashMap<String, String>,
    /// Which load the rows are from ([`next_load`]).
    loaded: u64,
    /// The fingerprints of loaded tables since the last load, for display only.
    pub(crate) prints: std::sync::Mutex<std::collections::HashMap<String, String>>,
    /// Why calculated tables and columns could not be computed, by id.
    calc_errors: std::collections::BTreeMap<String, String>,
    /// Unsaved work found when the project opened that nobody has answered for, the newest
    /// first. Each has a file of its own, out of the way of this session's edits.
    offers: Vec<(PathBuf, RecoveryInfo)>,
    pub import_report: Option<crate::pbimport::ImportReport>,
    /// Extensions the user agreed to download (set by the `App`).
    pub consent: crate::sources::Consent,
    /// Each file source's stamp when it was last loaded, by query id.
    stamps: crate::sources::Stamps,
    network: crate::sources::Network,
    /// Queries of a database that couldn't be read when the project opened: their tables
    /// are empty until a refresh loads them.
    unloaded: std::collections::BTreeSet<String>,
    /// Cached CSV copies of the Excel sheets the queries read, and how the columns of
    /// PostgreSQL tables are read.
    sheets: std::collections::BTreeMap<String, String>,
    /// Taken by a save until the disk has it.
    turn: crate::turn::Turn,
    /// The generation of the save under way.
    saving: Option<u64>,
    /// How it ended, until `end_save` takes that in.
    saved: Arc<Mutex<Option<Saved>>>,
    disk: Arc<dyn Disk>,
    lock: Arc<Lock>,
}

/// Closing waits for the disk to have the last save.
impl Drop for Session {
    fn drop(&mut self) {
        self.turn.wait();
    }
}

impl Session {
    pub fn open(path: &Path) -> Result<Self, CoreError> {
        Self::open_with(path, crate::sources::Consent::default())
    }

    /// Opens a project, loading any table whose data isn't cached yet.
    pub fn open_with(path: &Path, consent: crate::sources::Consent) -> Result<Self, CoreError> {
        let dir = crate::project::folder(path);
        let mut lock = None;
        let mut warning = None;
        if crate::saving::is_pending(dir) {
            lock = Some(Lock::acquire(&dir.join(crate::project::CACHE_DIR))?);
            warning = crate::saving::recover(dir, &crate::saving::Real)?;
        }
        let mut project = Project::read(path)?;
        project.warnings.extend(warning);
        let lock = match lock {
            Some(l) => l,
            None => Lock::acquire(&project.cache_dir())?,
        };
        let db = open_cache(&project)?;
        dataview::attach(&db)?;
        // charted ended with a query applied and not saved: its rows don't go with the
        // query that is here. They are loaded again below, as for a table that is missing.
        for (table, saved) in read_ahead(&project.cache_dir()) {
            if project.manifest.generation <= saved {
                db.execute(&format!("DROP TABLE IF EXISTS {}", sql::ident(&table)))?;
            }
        }
        write_ahead(&project.cache_dir(), &Ahead::new())?;
        let network = crate::sources::Network::read(consent.state_dir.as_deref(), &project.dir);
        let mut stamps = crate::sources::read_stamps(&project.cache_dir());
        let dir = project.dir_str();
        // Rows that came with an import: loaded once, and no longer meant when a newer
        // load replaced them (a refresh that wasn't saved).
        let mut stored = std::mem::take(&mut project.manifest.stored);
        let mut lost: Vec<String> = Vec::new();
        stored.retain(|table, s| {
            let there = db.table_exists(table).unwrap_or(false);
            // Calculated tables see to theirs in `refresh_calculated`.
            if s.table.is_some() || there && crate::stored::holds(&db, table, s).unwrap_or(false) {
                return true;
            }
            if there {
                return false;
            }
            let loaded = crate::stored::load(&db, &dir, table, s).unwrap_or_else(|e| {
                tracing::warn!("could not load the stored rows of {table}: {e}");
                false
            });
            if !loaded {
                lost.push(table.clone());
            }
            loaded
        });
        for t in project
            .model
            .tables
            .iter()
            .filter(|t| lost.contains(&t.source))
        {
            project.warnings.push(format!(
                "{}: the rows that came from Power BI aren't in the project folder any more",
                t.name
            ));
        }
        project.manifest.stored = stored;
        let missing: Vec<String> = project
            .queries
            .iter()
            .filter(|q| {
                !q.no_load
                    && (!db.table_exists(&q.table).unwrap_or(false) || is_unloaded(&db, &q.table))
            })
            .map(|q| q.id.clone())
            .collect();
        // Sources loaded before charted kept stamps count as current.
        for q in &project.queries {
            if !stamps.contains_key(&q.id)
                && !project.manifest.stored.contains_key(&q.table)
                && !crate::sources::is_held(q, &network)
                && let Some(st) = crate::sources::full_stamp(&dir, &q.source)
            {
                stamps.insert(q.id.clone(), st);
            }
        }
        // A network path that came with an imported file isn't read by opening a project.
        let reading =
            crate::stored::stand_in(&dir, &project.queries, &project.manifest.stored, |_| false);
        let (held, known): (Vec<&Query>, Vec<&Query>) = reading
            .iter()
            .partition(|q| crate::sources::held_by(q, &reading, &network).is_some());
        for q in held.iter().filter(|q| missing.contains(&q.id)) {
            if let Some(t) = project.model.tables.iter().find(|t| t.source == q.table) {
                create_empty(&db, t)?;
            }
        }
        let missing: Vec<String> = missing
            .into_iter()
            .filter(|id| known.iter().any(|q| q.id == *id))
            .collect();
        let known: Vec<Query> = known.into_iter().cloned().collect();
        // A database can be out of reach, or need a password or a connector this computer
        // doesn't have yet. The project opens all the same, with those tables empty until
        // they are refreshed.
        let (databases, missing): (Vec<String>, Vec<String>) =
            missing.into_iter().partition(|id| {
                (known.iter().find(|q| q.id == *id))
                    .is_some_and(|q| !crate::postgres::Reads::of(&known, q).is_empty())
            });
        let mut away: std::collections::BTreeMap<Option<Connection>, String> = Default::default();
        let mut unloaded = std::collections::BTreeSet::new();
        for q in known.iter().filter(|q| databases.contains(&q.id)) {
            let read: Vec<Query> = q.queries_read(&known).into_iter().cloned().collect();
            // One that didn't answer isn't waited for again for each of its tables.
            let from = read.iter().find_map(|q| Connection::of(&q.source));
            let loaded = match away.get(&from) {
                Some(why) => Err(CoreError::Invalid(why.clone())),
                None => crate::sources::prepare(&db, &dir, &project.cache_dir(), &read, &consent)
                    .and_then(|sheets| {
                        let postgres = crate::postgres::Reads::of(&known, q);
                        let select = crate::sources::query_sql(&dir, &known, &sheets, q, None)?;
                        let select = crate::postgres::finite_dates(&db, &postgres, select);
                        materialise(&db, q, &select).map_err(|e| postgres.explain(e))
                    }),
            };
            let Err(e) = loaded else {
                if let Some(st) = crate::sources::full_stamp(&dir, &q.source) {
                    stamps.insert(q.id.clone(), st);
                }
                continue;
            };
            let Some(t) = project.model.tables.iter().find(|t| t.source == q.table) else {
                return Err(e);
            };
            tracing::warn!("{} has no rows: {e}", q.name);
            create_empty(&db, t)?;
            db.execute(&format!(
                "COMMENT ON TABLE {} IS {}",
                sql::ident(&t.source),
                sql::string(UNLOADED)
            ))?;
            unloaded.insert(q.id.clone());
            if e.is_away() {
                away.insert(from, e.to_string());
            }
        }
        let sheets = if missing.is_empty() {
            crate::sources::prepare_sheets(&dir, &project.cache_dir(), &known).unwrap_or_default()
        } else {
            let files: Vec<Query> = (known.iter())
                .filter(|q| crate::postgres::Reads::of(&known, q).is_empty())
                .cloned()
                .collect();
            let sheets =
                match crate::sources::prepare(&db, &dir, &project.cache_dir(), &files, &consent) {
                    // Not for want of a source whose stored rows are gone.
                    Err(_) if !lost.is_empty() => Default::default(),
                    r => r?,
                };
            for q in reading.iter().filter(|q| missing.contains(&q.id)) {
                let load = |queries: &[Query], q: &Query| {
                    let select = crate::sources::query_sql(&dir, queries, &sheets, q, None)?;
                    materialise(&db, q, &select)
                };
                if let Err(e) = load(&reading, q) {
                    // Data from Power BI that can't be read can't be loaded again either:
                    // the project still opens, with that table empty.
                    let kept = |q: &Query| Query {
                        source: without_snapshot(&q.source),
                        ..q.clone()
                    };
                    let table = project.model.tables.iter().find(|t| t.source == q.table);
                    if let Some(t) = table.filter(|t| lost.contains(&t.source)) {
                        create_empty(&db, t)?;
                        continue;
                    }
                    if !q.sources_read(&reading).iter().any(|s| s.is_kept()) {
                        return Err(e);
                    }
                    let all: Vec<Query> = reading.iter().map(kept).collect();
                    load(&all, &kept(q))?;
                }
                if let Some(st) = crate::sources::full_stamp(&dir, &q.source) {
                    stamps.insert(q.id.clone(), st);
                }
            }
            sheets
        };
        crate::sources::write_stamps(&project.cache_dir(), &stamps);
        let offers = recovery_offers(&project);
        let schema = crate::visualq::Schema::read(&db, &project.model);
        let mut session = Self {
            autosave: crate::autosave::Autosave::new(recovery_path(&project)),
            project,
            history: History::with_limit(500),
            db,
            indexes: SharedIndexes::default(),
            schema,
            calc_state: Default::default(),
            calc_errors: Default::default(),
            loaded: next_load(),
            prints: Default::default(),
            offers,
            import_report: None,
            consent,
            stamps,
            network,
            unloaded,
            sheets,
            turn: Default::default(),
            saving: None,
            saved: Default::default(),
            disk: Arc::new(crate::saving::Real),
            lock: Arc::new(lock),
        };
        session.refresh_calculated();
        Ok(session)
    }

    pub fn database(&self) -> &Database {
        &self.db
    }

    /// Whether a calculated table or column couldn't be worked out, or has old values.
    pub(crate) fn calc_error(&self, id: &str) -> bool {
        self.calc_errors.contains_key(id)
    }

    /// Column types of the loaded tables.
    pub fn schema(&self) -> &crate::visualq::Schema {
        &self.schema
    }

    pub fn snapshot(&self) -> Result<ProjectSnapshot, CoreError> {
        let mut tables = Vec::new();
        for t in &self.project.model.tables {
            let rows = if self.db.table_exists(&t.source)? {
                self.db
                    .query_u64(&format!("SELECT count(*) FROM {}", sql::ident(&t.source)))?
            } else {
                0
            };
            tables.push(TableStats {
                id: t.id.clone(),
                rows,
            });
        }
        Ok(ProjectSnapshot {
            name: self.project.manifest.name.clone(),
            path: self.project.manifest_path.display().to_string(),
            model: self.project.model.clone(),
            dirty: self.history.is_dirty(),
            undo_label: self.history.undo_label().map(str::to_string),
            redo_label: self.history.redo_label().map(str::to_string),
            // Only while the request's entries are the latest can it undo as one.
            undo_group: self
                .history
                .undo_group_id()
                .filter(|g| {
                    matches!(
                        self.history.group_status(g),
                        charted_model::GroupStatus::Latest(_)
                    )
                })
                .map(str::to_string),
            tables,
            queries: self
                .project
                .queries
                .iter()
                .map(|q| QuerySummary {
                    id: q.id.clone(),
                    name: q.name.clone(),
                    table: q.table.clone(),
                    source_path: q.source.path(),
                    sql: crate::sources::query_sql(
                        &self.project.dir_str(),
                        &self.project.queries,
                        &self.sheets,
                        q,
                        None,
                    )
                    .unwrap_or_else(|e| format!("-- {e}")),
                    definition: q.clone(),
                })
                .collect(),
            warnings: self.project.warnings.clone(),
            recovery: self.offers.first().map(|(_, info)| info.clone()),
            import_report: self.import_report.clone(),
            calc_errors: self.calc_errors.clone(),
            made_up: crate::madeup::tables(&self.project.model, &self.project.queries),
            all_made_up: false,
            loaded: self.loaded,
            expanded_roles: crate::fieldparams::expanded(&self.project.model),
        })
    }

    pub fn commit(&mut self, label: &str, changes: Vec<Change>) -> Result<(), CoreError> {
        self.commit_grouped(label, changes, None)
    }

    /// As `commit`, but commits in `group` (an agent request) join the latest entry while
    /// it is the group's, so the request undoes in one step.
    pub fn commit_grouped(
        &mut self,
        label: &str,
        changes: Vec<Change>,
        group: Option<&str>,
    ) -> Result<(), CoreError> {
        let changes = self.prepare(changes, true)?;
        self.check_against_data(&changes)?;
        self.check_model(&changes)?;
        self.check_kept_names(&changes, &self.project.queries)?;
        self.history
            .commit_grouped(&mut self.project.model, label, changes, group)?;
        self.refresh_calculated();
        self.write_recovery();
        Ok(())
    }

    /// Where an agent request's undo entries stand.
    pub fn group_status(&self, group: &str) -> charted_model::GroupStatus {
        self.history.group_status(group)
    }

    /// Undoes an agent request's entries when they are the latest; false when they aren't.
    pub fn undo_group(&mut self, group: &str) -> Result<bool, CoreError> {
        let done = self
            .history
            .undo_group(&mut self.project.model, group)?
            .is_some();
        if done {
            self.refresh_calculated();
            self.write_recovery();
        }
        Ok(done)
    }

    /// Commits changes charted made itself (they may set calculated tables' types).
    fn commit_internal(&mut self, label: &str, changes: Vec<Change>) -> Result<(), CoreError> {
        let changes = self.prepare(changes, false)?;
        self.commit_prepared(label, changes)
    }

    fn commit_prepared(&mut self, label: &str, changes: Vec<Change>) -> Result<(), CoreError> {
        self.check_against_data(&changes)?;
        self.check_model(&changes)?;
        self.history
            .commit(&mut self.project.model, label, changes)?;
        self.refresh_calculated();
        self.write_recovery();
        Ok(())
    }

    pub fn undo(&mut self) -> Result<(), CoreError> {
        self.history.undo(&mut self.project.model)?;
        self.refresh_calculated();
        self.write_recovery();
        Ok(())
    }

    pub fn redo(&mut self) -> Result<(), CoreError> {
        self.history.redo(&mut self.project.model)?;
        self.refresh_calculated();
        self.write_recovery();
        Ok(())
    }

    /// Fills in what the client cannot know: a new calculated column's type, a
    /// calculated table's storage and the columns its expression gives (re-synced when
    /// the expression changes). `from_client`: the change came from a user, who can't
    /// set the type of a calculated table's columns.
    fn prepare(&self, changes: Vec<Change>, from_client: bool) -> Result<Vec<Change>, CoreError> {
        let mut scratch = self.project.model.clone();
        let mut out = Vec::with_capacity(changes.len());
        for mut c in changes {
            let mut extra = Vec::new();
            match &mut c {
                Change::AddColumn { table, column, .. } => {
                    if let ColumnKind::Calculated { expression, .. } = &column.kind
                        && column.data_type == charted_model::DataType::Unknown
                    {
                        let (_, ty) = charted_compiler::visual::calculated_column(
                            &scratch,
                            &self.schema,
                            table,
                            expression,
                        )
                        .map_err(|e| CoreError::Invalid(e.to_string()))?;
                        column.data_type = charted_compiler::visual::value_type_to_data_type(ty);
                    }
                }
                Change::AddTable { table, .. }
                    if table.calculated.is_some() || table.calculation_group.is_some() =>
                {
                    if let Some(g) = &table.calculation_group {
                        table.calculated = Some(charted_model::CalculatedTable {
                            expression: charted_model::calculation_group_expression(g),
                            language: Default::default(),
                        });
                    }
                    table.source = charted_model::calculated_table_source(&table.id);
                    let has_data = table
                        .columns
                        .iter()
                        .any(|c| matches!(c.kind, ColumnKind::Data { .. }));
                    if !has_data {
                        let expression = &table.calculated.as_ref().expect("calculated").expression;
                        let (_, shape) = charted_compiler::visual::calculated_table(
                            &scratch,
                            &self.schema,
                            expression,
                        )
                        .map_err(|e| CoreError::Invalid(format!("{}: {e}", table.name)))?;
                        let calc: Vec<charted_model::Column> = std::mem::take(&mut table.columns);
                        for (name, ty) in &shape {
                            let mut col = new_column(name, *ty);
                            if calc.iter().any(|c| c.name.eq_ignore_ascii_case(name)) {
                                col.name = format!("{name} (data)");
                            }
                            table.columns.push(col);
                        }
                        // A calculation group's items are its Name column, in the order
                        // of its hidden Ordinal column (as Power BI names them).
                        if table.calculation_group.is_some()
                            && let [name, ordinal] = &mut table.columns[..]
                        {
                            name.name = "Name".into();
                            ordinal.name = "Ordinal".into();
                            ordinal.data_type = charted_model::DataType::Int64;
                            ordinal.hidden = true;
                            name.sort_by = Some(ordinal.id.clone());
                        }
                        table.columns.extend(calc);
                    }
                    // With the group itself in the model: an item can name another.
                    if let Some(g) = &table.calculation_group {
                        let mut with = scratch.clone();
                        with.tables.push(table.clone());
                        check_items(&with, g)?;
                    }
                }
                Change::SetCalculationGroup { group, .. } => {
                    check_items(&scratch, group)?;
                }
                Change::SetTableExpression { table, expression } => {
                    let t = scratch
                        .table(table)
                        .ok_or_else(|| ChangeError::UnknownTable { id: table.clone() })?;
                    let (_, shape) = charted_compiler::visual::calculated_table(
                        &scratch,
                        &self.schema,
                        expression,
                    )
                    .map_err(|e| CoreError::Invalid(format!("{}: {e}", t.name)))?;
                    sync_columns(&scratch, t, &shape, &mut extra);
                }
                Change::SetColumn {
                    table,
                    column,
                    property: ColumnProperty::DataType(_),
                } if from_client => {
                    if let Some(t) = scratch.table(table)
                        && t.calculated.is_some()
                        && t.column(column)
                            .is_some_and(|c| matches!(c.kind, ColumnKind::Data { .. }))
                    {
                        return Err(CoreError::Invalid(
                            "a calculated table's columns get their types from its expression"
                                .into(),
                        ));
                    }
                }
                _ => {}
            }
            charted_model::apply(&mut scratch, c.clone())?;
            for e in &extra {
                charted_model::apply(&mut scratch, e.clone())?;
            }
            out.push(c);
            out.extend(extra);
        }
        Ok(out)
    }

    /// Model rules that need the whole model: no new ambiguous filter paths, and
    /// calculated columns that compile.
    fn check_model(&self, changes: &[Change]) -> Result<(), CoreError> {
        let mut after = self.project.model.clone();
        charted_model::apply_all(&mut after, changes)?;
        let before = charted_compiler::graph::ambiguities(&self.project.model);
        if let Some((a, b)) = charted_compiler::graph::ambiguities(&after)
            .into_iter()
            .find(|x| !before.contains(x))
        {
            let name = |id: &str| after.table(id).map(|t| t.name.clone()).unwrap_or_default();
            return Err(CoreError::Invalid(format!(
                "this would give filters two active paths from '{}' to '{}'; make one of the relationships inactive or filter in a single direction",
                name(&b),
                name(&a)
            )));
        }
        // No new circular dependencies between calculated tables and columns.
        let graphed = changes.iter().any(|c| {
            matches!(
                c,
                Change::AddTable { .. }
                    | Change::SetTableExpression { .. }
                    | Change::AddColumn { .. }
                    | Change::AddMeasure { .. }
                    | Change::UpdateMeasure { .. }
                    | Change::SetColumn {
                        property: ColumnProperty::Expression(_),
                        ..
                    }
            )
        });
        if graphed {
            let before = crate::calcgraph::build(&self.project.model).cycles;
            let after_cycles = crate::calcgraph::build(&after).cycles;
            if let Some((_, members)) = after_cycles
                .iter()
                .find(|(id, _)| !before.contains_key(*id))
            {
                return Err(CoreError::Invalid(crate::calcgraph::cycle_message(members)));
            }
        }
        for c in changes {
            if let Change::AddRole { role, .. } | Change::UpdateRole { role } = c {
                // Filters as they were are kept (an imported one charted can't run).
                let before = self.project.model.role(&role.id);
                for f in role
                    .filters
                    .iter()
                    .filter(|f| before.is_none_or(|b| !b.filters.contains(f)))
                {
                    if let Some(d) =
                        crate::roles::check_filter(&after, &f.table, &f.expression).first()
                    {
                        let table = after.table(&f.table).map(|t| t.name.as_str());
                        return Err(CoreError::Invalid(format!(
                            "{}: the filter on '{}': {}",
                            role.name,
                            table.unwrap_or("?"),
                            d.message
                        )));
                    }
                }
                continue;
            }
            let (table, column) = match c {
                Change::AddColumn { table, column, .. } => (table, column.id.clone()),
                Change::SetColumn {
                    table,
                    column,
                    property: ColumnProperty::Expression(_),
                } => (table, column.clone()),
                _ => continue,
            };
            if let Some(col) = after.table(table).and_then(|t| t.column(&column))
                && let ColumnKind::Calculated { expression, .. } = &col.kind
            {
                charted_compiler::visual::calculated_column(
                    &after,
                    &self.schema,
                    table,
                    expression,
                )
                .map_err(|e| CoreError::Invalid(format!("{}: {e}", col.name)))?;
            }
        }
        Ok(())
    }

    /// M that charted keeps as it is names other queries, and Power BI knows a table's
    /// query by the table's name: a change can't take such a name away.
    fn check_kept_names(&self, changes: &[Change], queries: &[Query]) -> Result<(), CoreError> {
        let named = changes.iter().any(|c| {
            matches!(
                c,
                Change::RenameTable { .. } | Change::RemoveTable { .. } | Change::AddTable { .. }
            )
        });
        if !named || !queries.iter().any(|q| q.source.is_kept()) {
            return Ok(());
        }
        let mut after = self.project.model.clone();
        charted_model::apply_all(&mut after, changes)?;
        self.kept_names_stay(&after, queries)
    }

    fn kept_names_stay(&self, model: &Model, queries: &[Query]) -> Result<(), CoreError> {
        match charted_tmdl::broken_references(
            (&self.project.model, &self.project.queries),
            (model, queries),
        ) {
            None => Ok(()),
            Some((by, name)) => Err(CoreError::Invalid(format!(
                "\"{name}\" has to keep its name and stay in the project: the Power Query of \"{by}\" uses it by name, and charted gives that query back to Power BI as it was"
            ))),
        }
    }

    /// Computes calculated columns whose expression, type or relationships changed,
    /// storing their values in a column of the table's data.
    /// Gets the sources of a (draft) set of queries ready and returns the Excel sheets.
    fn prepare_sources(
        &self,
        queries: &[Query],
    ) -> Result<std::collections::BTreeMap<String, String>, CoreError> {
        crate::sources::prepare(
            &self.db,
            &self.project.dir_str(),
            &self.project.cache_dir(),
            queries,
            &self.consent,
        )
    }

    /// Whether a query of a (draft) set reads a file on the network that came with an
    /// import and still is as imported: neither located nor refreshed.
    /// Queries that only give stored rows are not among them.
    fn held<'a>(&self, query: &'a Query, queries: &'a [Query]) -> Option<&'a Query> {
        query.queries_read(queries).into_iter().find(|q| {
            let saved = self.project.queries.iter().find(|p| p.id == q.id);
            crate::sources::is_held(q, &self.network) && saved.is_some_and(|p| p.source == q.source)
        })
    }

    fn refuse_held(&self, query: &Query, queries: &[Query]) -> Result<(), CoreError> {
        match self.held(query, queries) {
            Some(q) => Err(CoreError::Invalid(format!(
                "{} reads {}, a network location that came with the imported file. charted hasn't opened it. Change the source to where the file is, or Refresh to read it there.",
                q.name,
                q.source.path()
            ))),
            None => Ok(()),
        }
    }

    /// A query (from a draft set) up to `upto` steps, ready for the query editor.
    pub fn prepared(
        &self,
        query: &Query,
        queries: &[Query],
        upto: usize,
    ) -> Result<crate::queryedit::Prepared, CoreError> {
        let mut all: Vec<Query> = queries.to_vec();
        if !all.iter().any(|q| q.id == query.id) {
            all.push(query.clone());
        }
        // Another query with stored rows gives those; this one shows what its source does.
        let all = crate::stored::stand_in(
            &self.project.dir_str(),
            &all,
            &self.project.manifest.stored,
            |q| q.id == query.id,
        );
        let read: Vec<Query> = query.queries_read(&all).into_iter().cloned().collect();
        self.refuse_held(query, &all)?;
        let sheets = self.prepare_sources(&read)?;
        let dir = self.project.dir_str();
        let sql = crate::sources::query_sql(&dir, &all, &sheets, query, Some(upto))?;
        let postgres = crate::postgres::Reads::of(&all, query);
        let sql = crate::postgres::finite_dates(&self.db, &postgres, sql);
        let type_change = crate::queryedit::type_change_before(query, upto, || {
            crate::sources::query_sql(&dir, &all, &sheets, query, Some(upto - 1))
        })?;
        Ok(crate::queryedit::Prepared {
            db: self.db.clone(),
            sql,
            type_change,
            postgres,
            decimal_comma: charted_compiler::steps::decimal_comma(&query.source, &sheets),
        })
    }

    /// The queries of a (draft) set, with those that are loaded giving their columns from
    /// the loaded table (and no rows) instead of their source: enough to work out the
    /// columns of a query, and nothing is read or contacted for it. A query that was
    /// changed starts from its loaded table where steps were only added at the end.
    pub fn columns_only(&self, queries: &[Query]) -> Result<Vec<Query>, CoreError> {
        let ours = &self.project.queries;
        let now = |q: &Query| ours.iter().find(|p| p.id == q.id);
        // Whether it still gives what was loaded, whatever it reads.
        let same = |q: &Query| {
            q.queries_read(queries)
                .into_iter()
                .skip(1)
                .all(|r| now(r).is_some_and(|p| p.source == r.source && p.steps == r.steps))
        };
        let mut out = Vec::with_capacity(queries.len());
        for q in queries {
            let loaded = now(q).filter(|p| {
                p.source == q.source
                    && q.steps.starts_with(&p.steps)
                    && !p.no_load
                    && !p.source.is_kept()
                    && !self.unloaded.contains(&p.id)
                    && !crate::sources::is_held(p, &self.network)
                    && same(p)
            });
            let columns = match loaded {
                Some(p) if self.db.table_exists(&p.table)? && !is_unloaded(&self.db, &p.table) => {
                    self.loaded_columns(&p.table)?
                }
                _ => vec![],
            };
            let mut q = q.clone();
            if let (Some(p), false) = (loaded, columns.is_empty()) {
                q.steps.drain(..p.steps.len());
                q.step_names = Default::default();
                q.source = Source::Table {
                    columns,
                    rows: vec![],
                };
            }
            out.push(q);
        }
        Ok(out)
    }

    /// The columns a query loaded into a table, without those the model calculates.
    fn loaded_columns(
        &self,
        table: &str,
    ) -> Result<Vec<(String, charted_model::DataType)>, CoreError> {
        let model = self.project.model.tables.iter().find(|t| t.source == table);
        let calculated: Vec<String> = (model.iter().flat_map(|t| &t.columns))
            .filter(|c| matches!(c.kind, ColumnKind::Calculated { .. }))
            .map(|c| charted_compiler::calc_column_name(&c.id))
            .collect();
        Ok((self.db.describe(&sql::ident(table))?.into_iter())
            .filter(|c| c.name != NO_COLUMNS && !calculated.contains(&c.name))
            .map(|c| (c.name, crate::types::from_duckdb(&c.duckdb_type)))
            .collect())
    }

    /// What can be read in a PostgreSQL database.
    pub fn postgres_tables(
        &self,
        c: &crate::postgres::Connection,
    ) -> Result<Vec<crate::postgres::PostgresTable>, CoreError> {
        crate::sources::load_extension(&self.db, "postgres", &self.consent)?;
        crate::postgres::tables(&self.db, c)
    }

    /// Each file source compared with when it was last loaded, and the databases that
    /// couldn't be read when the project opened.
    pub fn source_status(&self) -> Vec<crate::sources::SourceStatus> {
        let mut all = crate::sources::status(
            &self.project.dir_str(),
            &self.project.queries,
            &self.stamps,
            &self.network,
        );
        let unloaded = (self.project.queries.iter()).filter(|q| self.unloaded.contains(&q.id));
        all.extend(unloaded.map(|q| crate::sources::SourceStatus {
            query: q.id.clone(),
            name: q.name.clone(),
            path: q.source.path(),
            state: crate::sources::SourceState::Unloaded,
        }));
        all
    }

    /// Applies queries that were changed on a copy taken when they were `base`: what the
    /// project got since stays, and nothing is applied where both changed one query.
    pub fn apply_draft(&mut self, base: &[Query], draft: &[Query]) -> Result<(), CoreError> {
        let sources: Vec<String> = (self.project.model.tables.iter())
            .map(|t| t.source.clone())
            .collect();
        let queries = crate::reconcile::reconcile(base, draft, &self.project.queries, &sources)?;
        self.apply_queries(queries)
    }

    /// Replaces the project's queries (Close & Apply in the query editor): loads the
    /// queries that changed (and those reading them), then brings the model's tables
    /// and columns in line with the loaded data. The data can't be un-loaded, so the
    /// undo history is cleared.
    pub fn apply_queries(&mut self, queries: Vec<Query>) -> Result<(), CoreError> {
        let old = self.project.queries.clone();
        let mut ids: Vec<String> = queries
            .iter()
            .filter(|q| old.iter().find(|o| o.id == q.id) != Some(*q))
            .map(|q| q.id.clone())
            .collect();
        // A query with stored rows that didn't change gives those, wherever its file is.
        let reading = |live: &[String]| {
            let stored = &self.project.manifest.stored;
            crate::stored::stand_in(&self.project.dir_str(), &queries, stored, |q| {
                live.contains(&q.id)
            })
        };
        let read = reading(&ids);
        for q in read.iter().filter(|q| ids.contains(&q.id)) {
            self.refuse_held(q, &read)?;
        }
        // Queries that read a changed query (references, merges, appends) change with it,
        // once everything they read has been located.
        loop {
            let more: Vec<String> = queries
                .iter()
                .filter(|q| !ids.contains(&q.id))
                .filter(|q| q.references().iter().any(|r| ids.iter().any(|i| i == r)))
                .filter(|q| {
                    let live = [ids.as_slice(), std::slice::from_ref(&q.id)].concat();
                    self.held(q, &reading(&live)).is_none()
                })
                .map(|q| q.id.clone())
                .collect();
            if more.is_empty() {
                break;
            }
            ids.extend(more);
        }
        for q in &queries {
            for r in q.references() {
                if !queries.iter().any(|x| x.id == r)
                    && let Some(gone) = old.iter().find(|o| o.id == r)
                {
                    return Err(CoreError::Invalid(format!(
                        "\"{}\" can't be deleted: \"{}\" reads it",
                        gone.name, q.name
                    )));
                }
            }
        }
        let mut names = std::collections::HashSet::new();
        for q in &queries {
            if !names.insert(q.name.to_lowercase()) {
                return Err(CoreError::Invalid(format!(
                    "two queries are called \"{}\"",
                    q.name
                )));
            }
        }
        let removed: Vec<Query> = old
            .iter()
            .filter(|o| !queries.iter().any(|q| q.id == o.id))
            .cloned()
            .collect();
        let model = &self.project.model;
        for q in queries.iter().filter(|q| !q.steps.is_empty()) {
            let table = model.tables.iter().find(|t| t.source == q.table);
            let policy = q.source.is_kept()
                && table
                    .and_then(|t| t.extras.get("powerbi"))
                    .is_some_and(|p| p.get(charted_tmdl::kept::REFRESH_POLICY).is_some());
            let why = q.steps_refused().or(policy.then_some(
                "Power BI refreshes it in parts (incremental refresh), which charted keeps as it is, so steps can't be added to it",
            ));
            if let Some(why) = why {
                return Err(CoreError::Invalid(format!("\"{}\": {why}", q.name)));
            }
        }
        for q in queries.iter().filter(|q| !q.no_load) {
            if matches!(&q.source, Source::PowerQuery { snapshot: None, .. })
                && !model.tables.iter().any(|t| t.source == q.table)
            {
                return Err(CoreError::Invalid(format!(
                    "charted keeps the Power Query of \"{}\" but can't run it, so it can't load a table",
                    q.name
                )));
            }
        }
        // What the export's names will be: a renamed query renames its table.
        if queries.iter().any(|q| q.source.is_kept()) {
            let mut after = model.clone();
            after.tables.retain(|t| {
                !removed.iter().any(|q| q.table == t.source)
                    || queries.iter().any(|q| q.table == t.source)
            });
            for q in &queries {
                if let Some(o) = old.iter().find(|o| o.id == q.id)
                    && let Some(t) = after
                        .tables
                        .iter_mut()
                        .find(|t| t.source == q.table && t.name == o.name)
                {
                    t.name.clone_from(&q.name);
                }
            }
            self.kept_names_stay(&after, &queries)?;
        }
        self.load_into_model(&queries, &ids, &removed, "Apply query changes")
    }

    /// The date table wizard: a generated calendar query loaded as a table, marked as
    /// the date table, its month names sorted by month number, and related to the
    /// given date columns (the first per table active). Clears undo, as Apply does.
    pub fn create_date_table(
        &mut self,
        name: &str,
        start: &str,
        end: &str,
        fiscal_start: u32,
        relate: &[(charted_model::Id, charted_model::Id)],
    ) -> Result<(), CoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::Invalid("the date table needs a name".into()));
        }
        let model = &self.project.model;
        if model.table_by_name(name).is_some()
            || self
                .project
                .queries
                .iter()
                .any(|q| q.name.eq_ignore_ascii_case(name))
        {
            return Err(CoreError::Invalid(format!(
                "there's already a table called \"{name}\""
            )));
        }
        let base: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let mut source_table = base.clone();
        let mut k = 2;
        while self.project.queries.iter().any(|q| q.table == source_table)
            || model.tables.iter().any(|t| t.source == source_table)
        {
            source_table = format!("{base}_{k}");
            k += 1;
        }
        for (t, c) in relate {
            let col = model.table(t).and_then(|x| x.column(c)).ok_or_else(|| {
                CoreError::Invalid("a column to relate to the date table is missing".into())
            })?;
            if col.data_type != charted_model::DataType::Date {
                return Err(CoreError::Invalid(format!(
                    "[{}] isn't a date column (a date table relates to columns of type Date)",
                    col.name
                )));
            }
        }
        let q = Query {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_string(),
            table: source_table.clone(),
            source: Source::Calendar {
                start: start.to_string(),
                end: end.to_string(),
                fiscal_start,
            },
            steps: Vec::new(),
            step_names: Default::default(),
            no_load: false,
            power_bi: None,
        };
        let mut queries = self.project.queries.clone();
        queries.push(q.clone());
        self.load_into_model(&queries, std::slice::from_ref(&q.id), &[], "New date table")?;
        let model = &self.project.model;
        let table = model
            .tables
            .iter()
            .find(|t| t.source == source_table)
            .ok_or_else(|| CoreError::Invalid("the date table didn't load".into()))?;
        let col = |n: &str| table.column_by_name(n).map(|c| c.id.clone());
        let date = col("Date")
            .ok_or_else(|| CoreError::Invalid("the date table has no Date column".into()))?;
        let mut changes = vec![
            Change::SetDateTable {
                table: table.id.clone(),
                is_date_table: true,
            },
            Change::SetColumn {
                table: table.id.clone(),
                column: date.clone(),
                property: charted_model::ColumnProperty::IsKey(true),
            },
        ];
        for (shown, by) in [("MonthName", "MonthNumber"), ("Weekday", "WeekdayNumber")] {
            if let (Some(a), Some(b)) = (col(shown), col(by)) {
                changes.push(Change::SetColumn {
                    table: table.id.clone(),
                    column: a,
                    property: charted_model::ColumnProperty::SortBy(Some(b)),
                });
            }
        }
        let mut related: Vec<&charted_model::Id> = Vec::new();
        for (t, c) in relate {
            changes.push(Change::AddRelationship {
                relationship: charted_model::Relationship {
                    id: uuid::Uuid::new_v4().to_string(),
                    from_table: t.clone(),
                    from_column: c.clone(),
                    to_table: table.id.clone(),
                    to_column: date.clone(),
                    from_cardinality: charted_model::Cardinality::Many,
                    to_cardinality: charted_model::Cardinality::One,
                    cross_filter: charted_model::CrossFilter::Single,
                    active: !related.contains(&t),
                    extras: Default::default(),
                },
                index: None,
            });
            related.push(t);
        }
        self.commit("New date table", changes)?;
        self.history.forget();
        self.write_recovery();
        Ok(())
    }

    /// Adds a schema's tables with made-up rows, and its relationships (see
    /// [`crate::madeup`]). Clears undo, as Apply does. Gives the fingerprints of the rows, for
    /// [`crate::invented::remember`].
    pub fn add_schema(
        &mut self,
        schema: &charted_schema::Schema,
    ) -> Result<Vec<String>, CoreError> {
        let found = crate::madeup::check(schema.clone());
        if let Some(e) = found.error {
            return Err(CoreError::Invalid(e));
        }
        let schema = found.schema;
        let model = &self.project.model;
        for t in &schema.tables {
            if model.table_by_name(&t.name).is_some()
                || (self.project.queries.iter()).any(|q| q.name.eq_ignore_ascii_case(&t.name))
            {
                return Err(CoreError::Invalid(format!(
                    "there's already a table called \"{}\"",
                    t.name
                )));
            }
        }
        let (made, prints) = crate::madeup::write(&schema, &self.project.dir, &|name| {
            self.project.queries.iter().any(|q| q.table == name)
                || model.tables.iter().any(|t| t.source == name)
        })?;
        const LABEL: &str = "Start from a schema";
        let mut queries = self.project.queries.clone();
        queries.extend(made.iter().cloned());
        let ids: Vec<String> = made.iter().map(|q| q.id.clone()).collect();
        self.load_into_model(&queries, &ids, &[], LABEL)?;
        let model = &self.project.model;
        let tables: Vec<String> = (made.iter())
            .filter_map(|q| model.tables.iter().find(|t| t.source == q.table))
            .map(|t| t.id.clone())
            .collect();
        let changes = crate::madeup::changes(&schema, model, &tables);
        self.commit(LABEL, changes)?;
        self.history.forget();
        self.write_recovery();
        Ok(prints)
    }

    /// Loads every query again from its sources (Refresh).
    pub fn refresh(&mut self) -> Result<(), CoreError> {
        let queries = self.project.queries.clone();
        let ids = queries.iter().map(|q| q.id.clone()).collect::<Vec<_>>();
        self.load_into_model(&queries, &ids, &[], "Refresh")
    }

    fn load_into_model(
        &mut self,
        queries: &[Query],
        ids: &[String],
        removed: &[Query],
        label: &str,
    ) -> Result<(), CoreError> {
        let dir = self.project.dir_str();
        // A query charted can't run keeps the rows it has: they can't be loaded again.
        // Nor can those Power BI stored when the query's file isn't there.
        let mut ids = ids.to_vec();
        let mut kept: Vec<String> = Vec::new();
        for q in queries.iter().filter(|q| ids.contains(&q.id) && !q.no_load) {
            let sources = q.sources_read(queries);
            let lost = sources.iter().any(|s| crate::sources::lost_data(&dir, s));
            let none = matches!(&q.source, Source::PowerQuery { snapshot: None, .. });
            let stored = self.project.manifest.stored.contains_key(&q.table)
                && (sources.iter().all(|s| matches!(s, Source::Table { .. }))
                    || sources.iter().any(|s| {
                        s.is_kept() || s.is_file() && crate::sources::stamp(&dir, s).is_none()
                    }));
            if !(lost || none || stored) {
                continue;
            }
            let same = self.project.queries.iter().any(|o| {
                o.id == q.id && o.table == q.table && o.source == q.source && o.steps == q.steps
            });
            let loaded = self.db.table_exists(&q.table)?;
            if loaded && (same || none) {
                kept.push(q.id.clone());
            } else if lost {
                return Err(CoreError::Invalid(format!(
                    "\"{}\" uses data from Power BI that isn't in the project folder any more, and charted can't load it again",
                    q.name
                )));
            }
        }
        ids.retain(|id| !kept.contains(id));
        let ids = ids.as_slice();
        // Only what this load reads: another query's file may be gone, or on a network
        // nobody agreed to contact. A query that isn't loaded now and has stored rows
        // gives those.
        let reading = crate::stored::stand_in(&dir, queries, &self.project.manifest.stored, |q| {
            ids.contains(&q.id)
        });
        let mut read: Vec<Query> = Vec::new();
        for q in reading.iter().filter(|q| ids.contains(&q.id)) {
            for r in q.queries_read(&reading) {
                if !read.iter().any(|x| x.id == r.id) {
                    read.push(r.clone());
                }
            }
        }
        let mut sheets = self.sheets.clone();
        sheets.extend(self.prepare_sources(&read)?);
        // Load into staging tables first, so a failure leaves everything as it was.
        let mut staged = Vec::new();
        let result = (|| {
            for (i, q) in queries
                .iter()
                .filter(|q| ids.contains(&q.id) && !q.no_load)
                .enumerate()
            {
                let select = crate::sources::query_sql(&dir, &reading, &sheets, q, None)?;
                let postgres = crate::postgres::Reads::of(&reading, q);
                let select = crate::postgres::finite_dates(&self.db, &postgres, select);
                let tmp = format!("__staging_{i}");
                let mut loaded = fill(&self.db, &tmp, &select);
                // A value far down a CSV file that doesn't fit the type worked out from
                // its start: read the whole file for types, once.
                if let Err(e) = &loaded
                    && let Some(whole) =
                        crate::sources::whole_file_types(&sheets, q, &e.to_string())
                {
                    let select = crate::sources::query_sql(&dir, &reading, &whole, q, None)?;
                    loaded = fill(&self.db, &tmp, &select);
                }
                loaded.map_err(|e| {
                    if let e @ CoreError::Postgres(_) =
                        postgres.explain(CoreError::Invalid(e.to_string()))
                    {
                        return e;
                    }
                    let path = q.source.path();
                    CoreError::Invalid(if path.is_empty() {
                        format!("could not load \"{}\": {e}", q.name)
                    } else {
                        format!("could not load \"{}\" from {path}: {e}", q.name)
                    })
                })?;
                staged.push((tmp, q.table.clone()));
            }
            Ok::<(), CoreError>(())
        })();
        let gone: Vec<&Query> = removed
            .iter()
            .chain(queries.iter().filter(|q| q.no_load))
            .collect();
        // What the model becomes, tried on a copy: once the rows are replaced nothing may
        // be refused any more.
        let result = result.and_then(|()| {
            let changes = self.model_sync(queries, ids, &kept, &gone, &staged)?;
            let changes = self.prepare(changes, false)?;
            self.check_model(&changes)?;
            self.check_kept_names(&changes, queries)?;
            Ok(changes)
        });
        let changes = match result {
            Ok(changes) => changes,
            Err(e) => {
                self.drop_staged(&staged);
                return Err(e);
            }
        };
        // Said before the rows change: a query that isn't what the last save has.
        let made_from = |all: &[Query], table: &str| -> Vec<(Source, Vec<steps::Step>)> {
            let q = all.iter().find(|q| q.table == table);
            let read = q.map(|q| q.queries_read(all)).unwrap_or_default();
            (read
                .into_iter()
                .map(|q| (q.source.clone(), q.steps.clone())))
            .collect()
        };
        let mut ahead = read_ahead(&self.project.cache_dir());
        let saved = self.saving.unwrap_or(self.project.manifest.generation);
        for (_, table) in &staged {
            if made_from(queries, table) != made_from(&self.project.queries, table) {
                ahead.insert(table.clone(), saved);
            }
        }
        if let Err(e) = write_ahead(&self.project.cache_dir(), &ahead) {
            self.drop_staged(&staged);
            return Err(e);
        }
        // All of the tables or none.
        let mut swap = Vec::new();
        for (tmp, table) in &staged {
            let (tmp, t) = (sql::ident(tmp), sql::ident(table));
            swap.push(format!("DROP TABLE IF EXISTS {t}"));
            swap.push(format!("ALTER TABLE {tmp} RENAME TO {t}"));
        }
        for q in &gone {
            if !queries.iter().any(|x| x.table == q.table && !x.no_load) {
                swap.push(format!("DROP TABLE IF EXISTS {}", sql::ident(&q.table)));
            }
        }
        if let Err(e) = self.db.execute_together(&swap.join("; ")) {
            self.drop_staged(&staged);
            return Err(e.into());
        }
        // Newer rows took the place of the stored ones.
        self.project.manifest.stored.retain(|table, _| {
            !staged.iter().any(|(_, t)| t == table) && !gone.iter().any(|q| q.table == *table)
        });
        self.project.queries = queries.to_vec();
        self.sheets = sheets;
        self.network
            .allow(queries.iter().filter(|q| ids.contains(&q.id)));
        for q in queries.iter().filter(|q| ids.contains(&q.id)) {
            match crate::sources::full_stamp(&dir, &q.source) {
                Some(st) => self.stamps.insert(q.id.clone(), st),
                None => self.stamps.remove(&q.id),
            };
        }
        for q in removed {
            self.stamps.remove(&q.id);
        }
        self.unloaded.retain(|id| !ids.contains(id));
        crate::sources::write_stamps(&self.project.cache_dir(), &self.stamps);
        // The loaded tables are new: their views and calculated columns start again.
        dataview::start_again(&self.db, &mut self.indexes);
        self.calc_state.clear();
        self.loaded = next_load();
        self.prints
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        self.schema = crate::visualq::Schema::read(&self.db, &self.project.model);
        // Checked above, and types come from the rows, so they aren't asked again.
        self.history
            .commit(&mut self.project.model, label, changes)?;
        self.refresh_calculated();
        // Calculated tables reading the loaded tables may now have other columns. The rows
        // are in place: one that can't follow says so itself.
        for (table, sync) in self.calculated_table_sync() {
            if let Err(e) = self.commit_internal(label, sync) {
                self.calc_errors.insert(table, e.to_string());
            }
        }
        self.history.forget();
        self.write_recovery();
        Ok(())
    }

    fn drop_staged(&self, staged: &[(String, String)]) {
        for (tmp, _) in staged {
            let _ = self
                .db
                .execute(&format!("DROP TABLE IF EXISTS {}", sql::ident(tmp)));
        }
    }

    /// Changes bringing the model's tables in line with the loaded queries: new tables,
    /// added and removed columns, changed types, renamed queries; tables of removed
    /// queries go. Queries in `kept` weren't loaded, so their columns stay. `staged`: where
    /// the new rows of a table still are.
    fn model_sync(
        &self,
        queries: &[Query],
        ids: &[String],
        kept: &[String],
        gone: &[&Query],
        staged: &[(String, String)],
    ) -> Result<Vec<Change>, CoreError> {
        use charted_model::Table;
        let model = &self.project.model;
        let old = &self.project.queries;
        let mut changes = Vec::new();
        for q in gone {
            if queries.iter().any(|x| x.table == q.table && !x.no_load) {
                continue;
            }
            if let Some(t) = model.tables.iter().find(|t| t.source == q.table) {
                changes.push(Change::RemoveTable {
                    table: t.id.clone(),
                });
            }
        }
        let mut taken: Vec<String> = model.tables.iter().map(|t| t.name.to_lowercase()).collect();
        for q in queries
            .iter()
            .filter(|q| (ids.contains(&q.id) || kept.contains(&q.id)) && !q.no_load)
        {
            let at = staged.iter().find(|(_, t)| *t == q.table);
            let mut cols = self
                .db
                .describe(&sql::ident(at.map_or(&q.table, |(tmp, _)| tmp)))?;
            cols.retain(|c| c.name != NO_COLUMNS);
            match model.tables.iter().find(|t| t.source == q.table) {
                None => {
                    let mut name = q.name.clone();
                    let mut k = 2;
                    while taken.contains(&name.to_lowercase()) {
                        name = format!("{} {k}", q.name);
                        k += 1;
                    }
                    taken.push(name.to_lowercase());
                    changes.push(Change::AddTable {
                        table: Table {
                            id: uuid::Uuid::new_v4().to_string(),
                            name,
                            description: None,
                            source: q.table.clone(),
                            columns: cols
                                .iter()
                                .map(|c| {
                                    new_column(&c.name, crate::types::from_duckdb(&c.duckdb_type))
                                })
                                .collect(),
                            measures: vec![],
                            hidden: false,
                            hierarchies: Vec::new(),
                            is_date_table: false,
                            calculation_group: None,
                            calculated: None,
                            extras: Default::default(),
                        },
                        index: None,
                    });
                }
                Some(t) => {
                    // A renamed query renames its table.
                    if let Some(o) = old.iter().find(|o| o.id == q.id)
                        && o.name != q.name
                        && t.name == o.name
                        && !model
                            .tables
                            .iter()
                            .any(|x| x.id != t.id && x.name.eq_ignore_ascii_case(&q.name))
                    {
                        changes.push(Change::RenameTable {
                            table: t.id.clone(),
                            name: q.name.clone(),
                        });
                    }
                    if kept.contains(&q.id) {
                        continue;
                    }
                    let physical: Vec<(String, charted_model::DataType)> = cols
                        .iter()
                        .map(|c| (c.name.clone(), crate::types::from_duckdb(&c.duckdb_type)))
                        .collect();
                    sync_columns(model, t, &physical, &mut changes);
                }
            }
        }
        Ok(changes)
    }

    /// Changes giving each calculated table (by its id) the columns its expression now has.
    fn calculated_table_sync(&self) -> Vec<(String, Vec<Change>)> {
        let model = &self.project.model;
        let mut all = Vec::new();
        let stored = &self.project.manifest.stored;
        for t in model.tables.iter().filter(|t| t.calculated.is_some()) {
            // Stored rows have the columns they came with.
            if let Some(s) = stored.get(&t.source)
                && crate::stored::holds(&self.db, &t.source, s).unwrap_or(false)
            {
                continue;
            }
            let expression = &t.calculated.as_ref().expect("calculated").expression;
            if let Ok((_, shape)) =
                charted_compiler::visual::calculated_table(model, &self.schema, expression)
            {
                let mut changes = Vec::new();
                sync_columns(model, t, &shape, &mut changes);
                if !changes.is_empty() {
                    all.push((t.id.clone(), changes));
                }
            }
        }
        all
    }

    /// Computes the calculated tables and columns whose definition, or anything they
    /// read, changed: dependencies first (see [`crate::calcgraph`]). Each item's
    /// signature covers its expression, types, the relationships, the measures it uses
    /// and the signatures of what it reads, so an unchanged item is skipped. Errors
    /// (unsupported expressions, SQL errors, cycles) leave the table empty or the column
    /// blank and are kept in `calc_errors`.
    fn refresh_calculated(&mut self) {
        use crate::calcgraph::{self, Item};
        let model = self.project.model.clone();
        let graph = calcgraph::build(&model);
        let sigs = calcgraph::signatures(&model, &graph, &self.project.manifest.stored);
        let ids: std::collections::HashSet<&str> = graph.order.iter().map(|i| i.id()).collect();
        self.calc_state.retain(|k, _| ids.contains(k.as_str()));
        self.calc_errors.retain(|k, _| ids.contains(k.as_str()));
        self.drop_stale_calculated_tables(&model);
        let mut changed = false;
        for item in &graph.order {
            let id = item.id();
            let (Some(t), Some(sig)) = (model.table(item.table()), sigs.get(id).cloned()) else {
                continue;
            };
            if self.calc_state.get(id) == Some(&sig) {
                continue;
            }
            changed = true;
            // What Power BI stored stands until something it depends on changes.
            let stored = self.stored_dax(t, item);
            if stored.as_ref().is_some_and(|s| s.basis == sig) && self.restore_stored(t, item) {
                self.calc_errors.remove(id);
                self.calc_state.insert(id.to_string(), sig);
                self.schema = crate::visualq::Schema::read(&self.db, &model);
                continue;
            }
            let result = match (graph.cycles.get(id), item) {
                (Some(members), _) => Err(calcgraph::cycle_message(members)),
                (None, Item::Table { .. }) => self.compute_table(&model, t),
                (None, Item::Column { column, .. }) => self.compute_column(&model, t, column),
            };
            match result {
                Ok(()) => {
                    self.calc_errors.remove(id);
                }
                // Old values say more than none, as long as the expression is theirs.
                Err(e) if stored.is_some() && self.restore_stored(t, item) => {
                    self.calc_errors.insert(
                        id.to_string(),
                        format!("{e}. It still has the values Power BI stored"),
                    );
                }
                Err(e) => {
                    tracing::warn!(
                        "could not compute {}: {e}",
                        calcgraph::item_name(&model, item)
                    );
                    // Left empty, so what reads it still runs.
                    let empty = match item {
                        Item::Table { .. } => self.empty_table(t),
                        Item::Column { column, .. } => self.blank_column(t, column),
                    };
                    if let Err(e2) = empty {
                        tracing::warn!(
                            "could not empty {}: {e2}",
                            calcgraph::item_name(&model, item)
                        );
                    }
                    self.calc_errors.insert(id.to_string(), e);
                }
            }
            self.calc_state.insert(id.to_string(), sig);
            // Later items see this one.
            self.schema = crate::visualq::Schema::read(&self.db, &model);
        }
        // The Data view's counts and row orders were of the old rows.
        if changed {
            dataview::start_again(&self.db, &mut self.indexes);
        }
    }

    /// The stored values an import left for a calculated column or table, if they are the
    /// result of its expression as it is now.
    fn stored_dax(
        &self,
        t: &charted_model::Table,
        item: &crate::calcgraph::Item,
    ) -> Option<crate::stored::StoredDax> {
        use crate::calcgraph::Item;
        let stored = self.project.manifest.stored.get(&t.source)?;
        let (dax, expression) = match item {
            Item::Table { .. } => (
                stored.table.as_ref(),
                t.calculated.as_ref().map(|c| &c.expression),
            ),
            Item::Column { column, .. } => (
                stored.calculated.iter().find(|c| c.id == *column),
                t.column(column).and_then(|c| match &c.kind {
                    ColumnKind::Calculated { expression, .. } => Some(expression),
                    _ => None,
                }),
            ),
        };
        dax.filter(|d| Some(&d.expression) == expression).cloned()
    }

    /// Puts stored values (back) in place. False when they aren't there to put.
    fn restore_stored(&self, t: &charted_model::Table, item: &crate::calcgraph::Item) -> bool {
        use crate::calcgraph::Item;
        let Some(stored) = self.project.manifest.stored.get(&t.source) else {
            return false;
        };
        let dir = self.project.dir_str();
        let done = match item {
            Item::Table { .. } => crate::stored::holds(&self.db, &t.source, stored)
                .and_then(|has| Ok(has || crate::stored::load(&self.db, &dir, &t.source, stored)?)),
            Item::Column { column, .. } => crate::stored::restore_column(
                &self.db,
                &dir,
                &t.source,
                stored,
                &charted_compiler::calc_column_name(column),
            ),
        };
        done.unwrap_or_else(|e| {
            tracing::warn!("could not read the stored values of {}: {e}", t.name);
            false
        })
    }

    /// Materialises a calculated table with exactly its model columns and types.
    fn compute_table(&self, model: &Model, t: &charted_model::Table) -> Result<(), String> {
        let mut body = table_select(model, &self.schema, t)?;
        let owner = model.auto_date_owner(&t.id);
        if let Some((o, c)) = owner {
            body = whole_years(model, &body, t, o, c);
        }
        let name = sql::ident(&t.source);
        self.db
            .execute(&format!("CREATE OR REPLACE TABLE {name} AS {body}"))
            .map_err(|e| e.to_string())?;
        if owner.is_some() {
            let rows = self
                .db
                .query_u64(&format!("SELECT count(*) FROM {name}"))
                .map_err(|e| e.to_string())?;
            if rows > MOST_DAYS {
                return Err("the dates are in too many different years for a date table".into());
            }
        }
        Ok(())
    }

    /// An empty calculated table with its model columns.
    fn empty_table(&self, t: &charted_model::Table) -> Result<(), DbError> {
        let mut cols: Vec<String> = t
            .columns
            .iter()
            .filter_map(|c| match &c.kind {
                ColumnKind::Data { source_column } => Some(format!(
                    "{} {}",
                    sql::ident(source_column),
                    charted_compiler::sqltype(c.data_type).unwrap_or("VARCHAR")
                )),
                _ => None,
            })
            .collect();
        if cols.is_empty() {
            cols.push("\"__empty\" INTEGER".into());
        }
        self.db.execute(&format!(
            "CREATE OR REPLACE TABLE {} ({})",
            sql::ident(&t.source),
            cols.join(", ")
        ))
    }

    /// Stores a calculated column's values in a column of its table's data.
    fn compute_column(
        &self,
        model: &Model,
        t: &charted_model::Table,
        column: &str,
    ) -> Result<(), String> {
        let Some(c) = t.column(column) else {
            return Ok(());
        };
        let ColumnKind::Calculated { expression, .. } = &c.kind else {
            return Ok(());
        };
        let (select, from) =
            charted_compiler::visual::calculated_column(model, &self.schema, &t.id, expression)
                .map_err(|e| e.to_string())?;
        let col = sql::ident(&charted_compiler::calc_column_name(&c.id));
        let src = sql::ident(&t.source);
        let ty = charted_compiler::sqltype(c.data_type).unwrap_or("VARCHAR");
        let value = charted_compiler::visual::store_as("s.v", from, c.data_type);
        let script = format!(
            "ALTER TABLE {src} DROP COLUMN IF EXISTS {col}; ALTER TABLE {src} ADD COLUMN {col} {ty}; \
             UPDATE {src} SET {col} = {value} FROM ({select}) AS s WHERE {src}.rowid = s.rid;"
        );
        self.db.execute(&script).map_err(|e| e.to_string())
    }

    /// A calculated column with no values.
    fn blank_column(&self, t: &charted_model::Table, column: &str) -> Result<(), DbError> {
        let Some(c) = t.column(column) else {
            return Ok(());
        };
        let col = sql::ident(&charted_compiler::calc_column_name(&c.id));
        let src = sql::ident(&t.source);
        let ty = charted_compiler::sqltype(c.data_type).unwrap_or("VARCHAR");
        self.db.execute(&format!(
            "ALTER TABLE {src} DROP COLUMN IF EXISTS {col}; ALTER TABLE {src} ADD COLUMN {col} {ty};"
        ))
    }

    /// Drops the data of calculated tables that left the model (undo brings it back by
    /// computing the table again).
    fn drop_stale_calculated_tables(&self, model: &Model) {
        let Ok(rows) = self.db.json_rows(
            "SELECT table_name FROM information_schema.tables WHERE table_schema = 'main' AND starts_with(table_name, '__calc_table_')",
            None,
        ) else {
            return;
        };
        for row in rows {
            let Some(name) = serde_json::from_str::<serde_json::Value>(&row)
                .ok()
                .and_then(|v| v["table_name"].as_str().map(str::to_string))
            else {
                continue;
            };
            if !model.tables.iter().any(|t| t.source == name) {
                let _ = self
                    .db
                    .execute(&format!("DROP TABLE IF EXISTS {}", sql::ident(&name)));
            }
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.history.is_dirty()
    }

    pub fn save(&mut self) -> Result<(), CoreError> {
        let done = self.begin_save(None).run();
        self.end_save();
        self.autosave.settled();
        done
    }

    #[cfg(test)]
    pub(crate) fn save_to(&mut self, disk: Arc<dyn Disk>) {
        self.disk = disk;
    }

    /// The turn a save has until the disk has all of it.
    pub(crate) fn turn(&self) -> &crate::turn::Turn {
        &self.turn
    }

    /// Takes the project as it is now to be saved. The job runs without the session, which
    /// can be edited meanwhile, and `end_save` takes in how it went. Waits for an earlier
    /// save to be over.
    pub(crate) fn begin_save(&mut self, fonts: Option<PathBuf>) -> SaveJob {
        let held = self.turn.take();
        self.end_save();
        self.history.begin_save();
        self.saving = Some(self.project.manifest.generation + 1);
        // An id that can't be a file's name is told by the save itself.
        let _ = self.project.note_files();
        SaveJob {
            project: self.project.clone(),
            fonts,
            done: self.saved.clone(),
            held,
            lock: self.lock.clone(),
            in_flight: InFlight::new(),
            disk: self.disk.clone(),
        }
    }

    /// Takes in how the last save went, if that isn't done yet: what it wrote counts as
    /// saved, and edits made since are kept for recovery on top of it.
    pub(crate) fn end_save(&mut self) {
        let ended = self.saved.lock().unwrap_or_else(|p| p.into_inner()).take();
        let Some(Saved(generation)) = ended else {
            return;
        };
        self.history.end_save(generation.is_some());
        // One that failed can still be finished by the next open (`SaveUnfinished`), so
        // edits go on being kept on top of either.
        if let Some(generation) = generation {
            self.saving = None;
            self.project.saved_as(generation);
            let mut ahead = read_ahead(&self.project.cache_dir());
            ahead.retain(|_, saved| *saved >= generation);
            if let Err(e) = write_ahead(&self.project.cache_dir(), &ahead) {
                tracing::warn!("the tables that are saved now stay noted: {e}");
            }
            for (file, _) in self.offers.drain(..) {
                let _ = std::fs::remove_file(file);
            }
            self.write_recovery();
        }
    }

    /// Replaces the model with the autosaved one. The restore itself is undoable.
    pub fn restore_recovery(&mut self) -> Result<(), CoreError> {
        let r = (self.offers.first())
            .and_then(|(file, _)| read_recovery(file))
            .ok_or_else(|| CoreError::Invalid("there is nothing to restore".into()))?;
        if let Some(queries) = r.queries
            && !same_queries(&queries, &self.project.queries)
        {
            self.apply_queries(queries)?;
        }
        let changes = whole_model_changes(&self.project.model, &r.model);
        self.history
            .commit(&mut self.project.model, "Restore unsaved changes", changes)?;
        self.refresh_calculated();
        // On disk as this session's before the offer goes.
        self.write_recovery();
        self.autosave.settled();
        self.discard_recovery();
        Ok(())
    }

    /// Replaces the model with an Ossie document's model, as one undoable step.
    pub fn import_ossie(&mut self, file: &Path) -> Result<(), CoreError> {
        let (model, _) = crate::interop::import_diff(&self.project.model, file)?;
        self.kept_names_stay(&model, &self.project.queries)?;
        let changes = whole_model_changes(&self.project.model, &model);
        self.history.commit(
            &mut self.project.model,
            "Import Apache Ossie model",
            changes,
        )?;
        self.refresh_calculated();
        self.write_recovery();
        Ok(())
    }

    /// Gives up the unsaved work on offer (edits made since stay). Older work that was
    /// never answered for is offered next.
    pub fn discard_recovery(&mut self) {
        if !self.offers.is_empty() {
            let _ = std::fs::remove_file(self.offers.remove(0).0);
        }
    }

    /// Ends the session keeping only what was saved: the autosaved model goes, and so does
    /// the cached data of queries that differ from the saved ones (applied, never saved),
    /// which the next open loads again from the saved definitions.
    pub fn discard_changes(mut self) {
        self.autosave.remove();
        let Ok(saved) = Project::open(&self.project.manifest_path) else {
            return;
        };
        let queries = &self.project.queries;
        let mut stale: Vec<&Query> = queries
            .iter()
            .filter(|q| saved.queries.iter().find(|s| s.id == q.id) != Some(*q))
            .collect();
        // Queries reading a stale one were loaded from it.
        loop {
            let more: Vec<&Query> = queries
                .iter()
                .filter(|q| !stale.iter().any(|s| s.id == q.id))
                .filter(|q| {
                    q.references()
                        .iter()
                        .any(|r| stale.iter().any(|s| s.id == *r))
                })
                .collect();
            if more.is_empty() {
                break;
            }
            stale.extend(more);
        }
        for q in &stale {
            if let Err(e) = self
                .db
                .execute(&format!("DROP TABLE IF EXISTS {}", sql::ident(&q.table)))
            {
                tracing::warn!("could not drop the discarded data of {}: {e}", q.name);
            }
            self.stamps.remove(&q.id);
        }
        if !stale.is_empty() {
            crate::sources::write_stamps(&self.project.cache_dir(), &self.stamps);
        }
        let _ = write_ahead(&self.project.cache_dir(), &Ahead::new());
    }

    /// Resolves a Data view over a model table. The result runs its queries without
    /// borrowing the session, so callers can release their locks first.
    pub fn view(&self, spec: &ViewSpec) -> Result<View, CoreError> {
        let t = self
            .project
            .model
            .table(&spec.table)
            .ok_or_else(|| CoreError::Invalid(format!("unknown table {}", spec.table)))?;
        View::new(self.db.clone(), self.indexes.clone(), t, spec)
    }

    /// Changes that are valid for the model but not for the loaded data: a type the
    /// values don't convert to, or a sort-by column that isn't one value per value.
    fn check_against_data(&self, changes: &[Change]) -> Result<(), CoreError> {
        for c in changes {
            let Change::SetColumn {
                table,
                column,
                property,
            } = c
            else {
                continue;
            };
            let view = || {
                self.view(&ViewSpec {
                    table: table.clone(),
                    sort: Vec::new(),
                    filters: Vec::new(),
                })
            };
            match property {
                ColumnProperty::DataType(t) => view()?.check_type_change(column, *t)?,
                ColumnProperty::SortBy(Some(by)) => view()?.check_sort_by(column, by)?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Runs read-only SQL for the command line and agents.
    pub fn query_arrow(&self, sql_text: &str) -> Result<Vec<u8>, CoreError> {
        Ok(self.db.arrow(sql_text)?)
    }

    fn write_recovery(&mut self) {
        if !self.history.is_dirty() {
            self.autosave.write(|| None);
            return;
        }
        let file = RecoveryFile {
            generation: self.project.manifest.generation,
            saving: self.saving,
            saved_at: now(),
            model: self.project.model.clone(),
            queries: Some(self.project.queries.clone()),
        };
        self.autosave.write(move || serde_json::to_vec(&file).ok());
    }
}

fn db_options(project: &Project) -> DbOptions {
    DbOptions {
        temp_directory: Some(project.cache_dir().join("spill")),
        ..Default::default()
    }
}

fn recovery_path(project: &Project) -> PathBuf {
    project.cache_dir().join("recovery.json")
}

fn read_recovery(file: &Path) -> Option<RecoveryFile> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

/// The unsaved work of earlier sessions that goes with the project as it was last saved, the
/// newest first. What the last session left (`recovery.json`) gets a name of its own, as this
/// session writes there.
fn recovery_offers(project: &Project) -> Vec<(PathBuf, RecoveryInfo)> {
    let dir = project.cache_dir();
    let number = |p: &Path| -> Option<u64> {
        let name = p.file_name()?.to_str()?;
        name.strip_prefix("recovery-")?
            .strip_suffix(".json")?
            .parse()
            .ok()
    };
    let mut files: Vec<(u64, PathBuf)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let path = f.ok()?.path();
            Some((number(&path)?, path))
        })
        .collect();
    let info = |file: &Path| {
        let r = read_recovery(file)?;
        let now = project.manifest.generation;
        let follows = r.generation == now || r.saving == Some(now);
        let queries = (r.queries.as_ref()).is_some_and(|q| !same_queries(q, &project.queries));
        (follows && (r.model != project.model || queries)).then_some(RecoveryInfo {
            saved_at: r.saved_at,
        })
    };
    let last = recovery_path(project);
    if info(&last).is_some() {
        let n = files.iter().map(|(n, _)| n + 1).max().unwrap_or(1);
        let own = dir.join(format!("recovery-{n}.json"));
        match std::fs::rename(&last, &own) {
            Ok(()) => files.push((n, own)),
            Err(e) => {
                tracing::warn!("could not set the unsaved work aside: {e}");
                files.push((n, last));
            }
        }
    }
    files.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    (files.into_iter())
        .filter_map(|(_, file)| info(&file).map(|i| (file, i)))
        .collect()
}

/// Changes that turn `from` into `to` by replacing every table, relationship and page.
fn whole_model_changes(from: &Model, to: &Model) -> Vec<Change> {
    let mut changes: Vec<Change> = from
        .roles
        .iter()
        .map(|r| Change::RemoveRole { role: r.id.clone() })
        .collect();
    changes.extend(
        from.relationships
            .iter()
            .map(|r| Change::RemoveRelationship {
                relationship: r.id.clone(),
            }),
    );
    // Automatic date tables have gone with their relationship.
    let gone = |t: &&charted_model::Table| from.auto_date_owner(&t.id).is_some();
    changes.extend(
        (from.tables.iter().filter(|t| !gone(t))).map(|t| Change::RemoveTable {
            table: t.id.clone(),
        }),
    );
    changes.extend(to.tables.iter().map(|t| Change::AddTable {
        table: t.clone(),
        index: None,
    }));
    changes.extend(to.relationships.iter().map(|r| Change::AddRelationship {
        relationship: r.clone(),
        index: None,
    }));
    changes.extend(to.roles.iter().map(|r| Change::AddRole {
        role: r.clone(),
        index: None,
    }));
    changes.extend(
        from.report
            .pages
            .iter()
            .map(|p| Change::RemovePage { page: p.id.clone() }),
    );
    changes.extend(to.report.pages.iter().map(|p| Change::AddPage {
        page: p.clone(),
        index: None,
    }));
    changes.push(Change::SetReportFilters {
        filters: to.report.filters.clone(),
    });
    changes
}

/// A calculation group's items' expressions bind (with SELECTEDMEASURE () allowed).
fn check_items(model: &Model, g: &charted_model::CalculationGroup) -> Result<(), CoreError> {
    for it in &g.items {
        if let Some(d) = charted_dax::check_item(model, &it.expression).first() {
            return Err(CoreError::Invalid(format!("{}: {}", it.name, d.message)));
        }
    }
    Ok(())
}

/// A data column as charted adds it for a loaded or computed column.
fn new_column(name: &str, data_type: charted_model::DataType) -> charted_model::Column {
    use charted_model::Summarize;
    charted_model::Column {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.to_string(),
        data_type,
        kind: ColumnKind::Data {
            source_column: name.to_string(),
        },
        description: None,
        format_string: None,
        summarize_by: if name.ends_with("Key")
            || name.ends_with("ID")
            || name.ends_with("Id")
            || name == "Year"
        {
            Summarize::None
        } else {
            Summarize::Default
        },
        data_category: None,
        sort_by: None,
        display_folder: None,
        hidden: false,
        is_key: false,
        extras: Default::default(),
    }
}

/// A kept query's source without its data; others as they are.
fn without_snapshot(source: &Source) -> Source {
    let mut source = source.clone();
    if let Source::PowerQuery { snapshot, .. } = &mut source {
        *snapshot = None;
    }
    source
}

/// The name a new column gets in the model: the one it has in the data, unless that can't be
/// a field's name or a column, measure or hierarchy of the table has it (those that
/// `changes` add included).
fn free_field_name(t: &charted_model::Table, name: &str, changes: &[Change]) -> String {
    const MOST: usize = 100;
    let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>().trim().to_string();
    let plain = name.replace(char::is_control, " ");
    let mut plain = cut(plain.trim(), MOST);
    if plain.is_empty() {
        plain = "Column".into();
    }
    let taken = |n: &str| {
        t.has_field_named(n, None)
            || changes.iter().any(|c| {
                matches!(c, Change::AddColumn { table, column, .. }
                    if *table == t.id && column.name.eq_ignore_ascii_case(n))
            })
    };
    let ends = std::iter::once(String::new())
        .chain(std::iter::once(" (data)".into()))
        .chain((2..).map(|i| format!(" (data {i})")));
    ends.map(|end| cut(&plain, MOST - end.len()) + &end)
        .find(|n| !taken(n))
        .expect("one is free")
}

/// Changes bringing a table's data columns in line with `physical` (the loaded or
/// computed columns): missing ones go with what uses them, changed types follow and
/// new ones are added. Columns that keep their name keep their properties.
fn sync_columns(
    model: &Model,
    t: &charted_model::Table,
    physical: &[(String, charted_model::DataType)],
    changes: &mut Vec<Change>,
) {
    for c in &t.columns {
        let ColumnKind::Data { source_column } = &c.kind else {
            continue;
        };
        match physical.iter().find(|(n, _)| n == source_column) {
            None => {
                // What uses the column goes first.
                for r in model
                    .relationships
                    .iter()
                    .filter(|r| r.from_column == c.id || r.to_column == c.id)
                {
                    if !changes.iter().any(|x| matches!(x, Change::RemoveRelationship { relationship } if *relationship == r.id)) {
                        changes.push(Change::RemoveRelationship {
                            relationship: r.id.clone(),
                        });
                    }
                }
                for other in t
                    .columns
                    .iter()
                    .filter(|o| o.sort_by.as_deref() == Some(c.id.as_str()))
                {
                    changes.push(Change::SetColumn {
                        table: t.id.clone(),
                        column: other.id.clone(),
                        property: ColumnProperty::SortBy(None),
                    });
                }
                changes.push(Change::RemoveColumn {
                    table: t.id.clone(),
                    column: c.id.clone(),
                });
            }
            Some((_, ty))
                if *ty != c.data_type && c.data_type != charted_model::DataType::Unknown =>
            {
                changes.push(Change::SetColumn {
                    table: t.id.clone(),
                    column: c.id.clone(),
                    property: ColumnProperty::DataType(*ty),
                });
            }
            _ => {}
        }
    }
    for (name, ty) in physical {
        let known = t.columns.iter().any(
            |c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == name),
        );
        if !known && !name.starts_with("__calc_") {
            let mut col = new_column(name, *ty);
            col.name = free_field_name(t, name, changes);
            changes.push(Change::AddColumn {
                table: t.id.clone(),
                column: col,
                index: None,
            });
        }
    }
}
