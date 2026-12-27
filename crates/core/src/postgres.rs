//! PostgreSQL sources: the password (in the system's keyring), the read-only connection
//! (DuckDB's postgres extension), the tables a database has, how each column is read, and
//! what went wrong in words that say what to do.
//!
//! The password is in three places only: the keyring, DuckDB's secret for as long as the
//! project is open (in memory, and redacted when listed), and the request that saves it.
//! Every message from the server goes through `Connection::problem`, which takes it out.

use charted_compiler::steps::{self, Query, Source};
use charted_engine::{Database, sql};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use ts_rs::TS;

use crate::session::CoreError;

/// Seconds to wait for a server that doesn't answer. DuckDB's own default is to wait as
/// long as the system does, over a minute, with the app waiting for it.
const CONNECT_TIMEOUT: u32 = 10;

const KEYRING_SERVICE: &str = "charted";

/// Set to `memory`, passwords last as long as the process and the system's keyring is left
/// alone: for tests, and for a machine that has none.
const PASSWORDS_ENV: &str = "CHARTED_PASSWORDS";

type Passwords = Mutex<BTreeMap<String, String>>;

/// The passwords of this process, when they don't go to the keyring.
static MEMORY: OnceLock<Option<Passwords>> = OnceLock::new();

fn memory() -> Option<&'static Passwords> {
    MEMORY
        .get_or_init(|| {
            (std::env::var(PASSWORDS_ENV).as_deref() == Ok("memory")).then(Default::default)
        })
        .as_ref()
}

/// The same as the variable, for tests: call it before any password is asked for.
pub fn keep_passwords_in_memory() {
    let _ = MEMORY.set(Some(Default::default()));
}

/// What went wrong with a PostgreSQL source. The UI has a text for each, by `name`
/// (`postgresGuide.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PostgresTrouble")]
pub enum Trouble {
    /// The server said no to the password (or the user name).
    Password,
    /// No server of that name.
    Host,
    /// Nothing listens there.
    Refused,
    /// No answer in time.
    Timeout,
    /// The server has no such database.
    Database,
    /// The server's settings don't let this computer or user in (pg_hba.conf), which is
    /// also what it says when it wants an encrypted connection and got none.
    NotAllowed,
    /// The encrypted connection couldn't be made.
    Encryption,
    /// The server is starting, stopping, or has no connections left.
    Busy,
    /// The connection broke off while reading.
    Lost,
    /// The database has no such table or view.
    Table,
    /// The user may not read the table.
    Permission,
    Other,
}

/// A PostgreSQL source that couldn't be read.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "PostgresProblem")]
pub struct Problem {
    pub trouble: Trouble,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    /// `schema.table`, when it is about one.
    pub table: Option<String>,
    /// What the server or DuckDB said, without the password.
    pub said: String,
}

impl Problem {
    pub fn connection(&self) -> String {
        format!(
            "{}@{}:{}/{}",
            self.user, self.host, self.port, self.database
        )
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Problem {
            host,
            port,
            database,
            user,
            said,
            ..
        } = self;
        let table = self.table.as_deref().unwrap_or("the table");
        match self.trouble {
            Trouble::Password => write!(
                f,
                "{host} didn't accept the password for \"{user}\". Enter it again, and check the user name"
            ),
            Trouble::Host => write!(
                f,
                "there's no server called \"{host}\". Check the name, and that you're on the right network or VPN"
            ),
            Trouble::Refused => write!(
                f,
                "nothing answers at {host}, port {port}. Check the port, and that PostgreSQL is running there and accepts connections from other computers"
            ),
            Trouble::Timeout => write!(
                f,
                "{host} didn't answer within {CONNECT_TIMEOUT} seconds. Check the server name and port, and that you're on the right network or VPN"
            ),
            Trouble::Database => write!(
                f,
                "{host} has no database called \"{database}\". Check the name, capital letters included"
            ),
            Trouble::NotAllowed => write!(
                f,
                "{host} doesn't let \"{user}\" connect to \"{database}\" from this computer. Ask whoever runs the server to allow it (pg_hba.conf). It said: {said}"
            ),
            Trouble::Encryption => write!(
                f,
                "charted couldn't make an encrypted connection to {host}. It said: {said}"
            ),
            Trouble::Busy => write!(
                f,
                "{host} isn't taking connections right now. Try again in a moment. It said: {said}"
            ),
            Trouble::Lost => write!(
                f,
                "the connection to {host} broke off. The data already loaded is as it was. Try again"
            ),
            Trouble::Table => write!(
                f,
                "\"{database}\" on {host} has no table or view {table}, or \"{user}\" can't see it. It may have been renamed or removed"
            ),
            Trouble::Permission => write!(
                f,
                "\"{user}\" may not read {table}. Ask whoever runs the server for the right to read it (GRANT SELECT)"
            ),
            Trouble::Other => write!(f, "{host} couldn't be read: {said}"),
        }
    }
}

/// One database, as one user.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Connection {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
}

impl Connection {
    pub fn of(source: &Source) -> Option<Self> {
        match source {
            Source::Postgres {
                host,
                port,
                database,
                user,
                ..
            } => Some(Self {
                host: host.clone(),
                port: *port,
                database: database.clone(),
                user: user.clone(),
            }),
            _ => None,
        }
    }

    fn alias(&self) -> String {
        steps::postgres_alias(&self.host, self.port, &self.database, &self.user)
    }

    fn name(&self) -> String {
        format!(
            "{}@{}:{}/{}",
            self.user, self.host, self.port, self.database
        )
    }

    fn keyring_user(&self) -> String {
        format!("postgresql://{}", self.name())
    }

    /// The password as kept, or `None` when there is none.
    fn password(&self) -> Result<Option<String>, CoreError> {
        let user = self.keyring_user();
        if let Some(m) = memory() {
            let kept = m.lock().unwrap_or_else(|p| p.into_inner());
            return Ok(kept.get(&user).cloned());
        }
        match keyring::Entry::new(KEYRING_SERVICE, &user).and_then(|e| e.get_password()) {
            Ok(p) => Ok(Some(p)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(CoreError::Invalid(format!(
                "couldn't read the password for {} from the keyring: {e}. Unlock the keyring and try again",
                self.name()
            ))),
        }
    }

    /// Keeps a password, in the system's keyring.
    pub fn set_password(&self, password: &str) -> Result<(), CoreError> {
        let user = self.keyring_user();
        if let Some(m) = memory() {
            m.lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(user, password.to_string());
            return Ok(());
        }
        keyring::Entry::new(KEYRING_SERVICE, &user)
            .and_then(|e| e.set_password(password))
            .map_err(|e| {
                CoreError::Invalid(format!("couldn't save the password in the keyring: {e}"))
            })
    }

    /// An error from the server or DuckDB, as what went wrong. The password is taken out
    /// of the text: nothing puts it there today, and nothing may.
    fn problem(&self, error: &str, table: Option<&str>) -> CoreError {
        let mut said = error.to_string();
        if let Ok(Some(p)) = self.password()
            && !p.is_empty()
        {
            said = said.replace(&p, "•••");
        }
        CoreError::Postgres(Box::new(Problem {
            trouble: trouble(error),
            host: self.host.clone(),
            port: self.port,
            database: self.database.clone(),
            user: self.user.clone(),
            table: table.map(String::from),
            said: shortened(&said),
        }))
    }

    fn attached(&self, db: &Database) -> bool {
        db.query_u64(&format!(
            "SELECT count(*) FROM duckdb_databases() WHERE database_name = {}",
            sql::string(&self.alias())
        ))
        .is_ok_and(|n| n > 0)
    }

    /// Lets go of the connection, so the next use makes a new one (another password).
    pub fn detach(&self, db: &Database) {
        if self.attached(db) {
            let _ = db.execute(&format!("DETACH {}", sql::ident(&self.alias())));
        }
        let _ = db.execute(&format!(
            "DROP SECRET IF EXISTS {}",
            sql::ident(&format!("{}_secret", self.alias()))
        ));
    }

    /// Connects, read only: the server itself refuses to write in these transactions, a
    /// function called by a view included.
    fn attach(&self, db: &Database) -> Result<(), CoreError> {
        if self.attached(db) {
            return Ok(());
        }
        let password = self
            .password()?
            .ok_or_else(|| CoreError::Password(self.name()))?;
        let alias = self.alias();
        let secret = format!("{alias}_secret");
        // Its error could quote the statement, so it is never shown.
        db.execute(&format!(
            "CREATE OR REPLACE TEMPORARY SECRET {} (TYPE postgres, HOST {}, PORT {}, DATABASE {}, USER {}, PASSWORD {})",
            sql::ident(&secret),
            sql::string(&self.host),
            self.port,
            sql::string(&self.database),
            sql::string(&self.user),
            sql::string(&password),
        ))
        .map_err(|_| CoreError::Invalid(format!("couldn't ready the connection to {}", self.host)))?;
        db.execute(&format!(
            "ATTACH 'connect_timeout={CONNECT_TIMEOUT} application_name=charted' AS {} (TYPE postgres, SECRET {}, READ_ONLY)",
            sql::ident(&alias),
            sql::ident(&secret)
        ))
        .map_err(|e| {
            let mut problem = self.problem(&e.to_string(), None);
            // A server that speaks another language: a refusal that names the user and not
            // the database is about the password.
            if let CoreError::Postgres(p) = &mut problem
                && p.trouble == Trouble::Other
                && p.said.contains(&self.user)
                && !p.said.contains(&self.database)
            {
                p.trouble = Trouble::Password;
            }
            problem
        })
    }

    /// Rows of a query the server runs itself, as JSON objects.
    fn ask(&self, db: &Database, query: &str) -> Result<Vec<serde_json::Value>, CoreError> {
        let rows = db
            .json_rows(
                &format!(
                    "SELECT * FROM postgres_query({}, {})",
                    sql::string(&self.alias()),
                    sql::string(query)
                ),
                None,
            )
            .map_err(|e| {
                // A connection that no longer works is made anew next time.
                self.detach(db);
                self.problem(&e.to_string(), None)
            })?;
        Ok(rows
            .iter()
            .filter_map(|r| serde_json::from_str(r).ok())
            .collect())
    }
}

/// The first line of what was said, which is the server's own message.
fn shortened(said: &str) -> String {
    let line = said.lines().next().unwrap_or("").trim();
    let line = line
        .rsplit_once("FATAL:")
        .or_else(|| line.rsplit_once("ERROR:"))
        .or_else(|| line.split_once(" failed: "))
        .map_or(line, |(_, m)| m)
        .trim();
    line.chars().take(300).collect()
}

/// What an error is about, going by the words libpq and the server use. The server's come
/// in its own language, so what isn't recognised is shown as it is.
fn trouble(error: &str) -> Trouble {
    let e = error.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| e.contains(w));
    if has(&[
        "password authentication failed",
        "no password supplied",
        "authentication failed for user",
    ]) {
        Trouble::Password
    } else if has(&["could not translate host name", "name or service not known"]) {
        Trouble::Host
    } else if has(&["no pg_hba.conf entry", "pg_hba.conf rejects"]) {
        Trouble::NotAllowed
    } else if has(&["connection refused"]) {
        Trouble::Refused
    } else if has(&["timeout expired", "timed out"]) {
        Trouble::Timeout
    } else if e.contains("database \"") && e.contains("does not exist") {
        Trouble::Database
    } else if has(&["permission denied"]) {
        Trouble::Permission
    } else if has(&[
        "too many connections",
        "too many clients",
        "remaining connection slots",
        "is starting up",
        "is shutting down",
        "in recovery mode",
    ]) {
        Trouble::Busy
    } else if has(&[
        "server closed the connection",
        "terminating connection",
        "connection reset",
        "no connection to the server",
        "broken pipe",
        "connection not open",
    ]) {
        Trouble::Lost
    } else if e.contains("relation \"") && e.contains("does not exist")
        || e.contains("table with name")
    {
        Trouble::Table
    } else if has(&["certificate", "ssl error", "ssl connection", "support ssl"]) {
        Trouble::Encryption
    } else {
        Trouble::Other
    }
}

/// The PostgreSQL tables a query reads, itself or through others.
#[derive(Debug, Clone, Default)]
pub struct Reads(Vec<(Connection, String)>);

impl Reads {
    pub fn of(queries: &[Query], query: &Query) -> Self {
        Self(
            (query.queries_read(queries).into_iter())
                .filter_map(|q| match &q.source {
                    Source::Postgres { schema, table, .. } => {
                        Some((Connection::of(&q.source)?, format!("{schema}.{table}")))
                    }
                    _ => None,
                })
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// An error from running the query, told as what went wrong with its PostgreSQL source
    /// when that is where it is from. A step's own mistake (a value that doesn't convert)
    /// keeps its message.
    pub fn explain(&self, error: CoreError) -> CoreError {
        let text = match &error {
            CoreError::Db(e) => e.to_string(),
            CoreError::Invalid(e) => e.clone(),
            _ => return error,
        };
        // The kinds DuckDB gives what comes from the connection. A value that doesn't convert
        // is another, and may hold any words.
        let theirs = ["IO Error:", "Invalid Error:", "Catalog Error:"];
        if !theirs.iter().any(|k| text.contains(k)) {
            return error;
        }
        // Of several tables, the one the server names.
        let named = |t: &str| {
            // `relation "public.t" does not exist`, `permission denied for table t`.
            let name = t.split_once('.').map_or(t, |(_, name)| name);
            text.contains(&format!("\"{t}\""))
                || text
                    .lines()
                    .any(|l| l.trim_end().ends_with(&format!(" {name}")))
        };
        let found = (self.0.iter()).find(|(_, t)| named(t)).or(self.0.first());
        match found {
            Some((c, table)) => c.problem(&text, Some(table)),
            None => error,
        }
    }
}

/// A table, view or the like that can be read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PostgresTable {
    pub schema: String,
    pub name: String,
    /// A view, a materialized view included.
    pub view: bool,
    /// Whether the user may read it.
    pub readable: bool,
}

/// The tables and views of a database, by schema and name; the server's own are left out,
/// and so are the parts of a partitioned table.
pub fn tables(db: &Database, c: &Connection) -> Result<Vec<PostgresTable>, CoreError> {
    c.attach(db)?;
    let rows = c.ask(
        db,
        "SELECT n.nspname::text AS schema, c.relname::text AS name, \
         c.relkind IN ('v', 'm') AS view, \
         has_schema_privilege(n.oid, 'USAGE') AND has_any_column_privilege(c.oid, 'SELECT') AS readable \
         FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
         WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f') AND NOT c.relispartition \
         AND n.nspname <> 'information_schema' AND n.nspname NOT LIKE 'pg\\_%' \
         ORDER BY 1, 2",
    )?;
    Ok(rows
        .into_iter()
        .filter_map(|r| serde_json::from_value(r).ok())
        .collect())
}

/// A column as the server has it.
#[derive(Debug, Deserialize)]
struct ServerColumn {
    /// Its type, or the type under it when that is a domain: `numeric(5,2)`.
    of: String,
    domain: bool,
}

/// How a column is read, when it isn't as it comes: as a type charted has.
fn read_as(name: &str, duckdb_type: &str, server: Option<&ServerColumn>, cents: usize) -> String {
    let e = sql::ident(name);
    let t = duckdb_type.to_ascii_uppercase();
    let cast = |ty: &str| format!("CAST({e} AS {ty}) AS {e}");
    if t.ends_with(']') || t.starts_with("STRUCT") || t.starts_with("MAP") {
        // JSON, which the query editor's Parse JSON steps take apart.
        return format!("CAST(to_json({e}) AS VARCHAR) AS {e}");
    }
    if t.starts_with("ENUM") || t == "UUID" || t == "INTERVAL" || t == "TIME WITH TIME ZONE" {
        return cast("VARCHAR");
    }
    let Some(s) = server.filter(|_| t == "VARCHAR") else {
        return e;
    };
    let of = s.of.as_str();
    if of == "money" {
        // Text in the server's own style ("$1,234.56", "1.234,56 kr."): its digits, with
        // the decimal point where that style has it.
        let digits = format!("CAST(regexp_replace({e}, '[^0-9]', '', 'g') AS DECIMAL(20, 0))");
        let unit = match cents {
            0 => "1".to_string(),
            n => format!("CAST(0.{}1 AS DECIMAL({n}, {n}))", "0".repeat(n - 1)),
        };
        return format!(
            "CAST(CASE WHEN {e} LIKE '%-%' OR {e} LIKE '%(%' THEN -1 ELSE 1 END * {digits} * {unit} AS DECIMAL(19, {})) AS {e}",
            cents.min(4)
        );
    }
    if !s.domain {
        return e;
    }
    match of {
        "smallint" | "integer" | "bigint" => cast("BIGINT"),
        "real" | "double precision" | "numeric" => cast("DOUBLE"),
        "boolean" => cast("BOOLEAN"),
        "date" => cast("DATE"),
        _ if of.starts_with("numeric(") => {
            let size: Vec<u32> = of["numeric(".len()..]
                .trim_end_matches(')')
                .split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect();
            match size[..] {
                [p, s] if p <= 38 && s <= p => cast(&format!("DECIMAL({p}, {s})")),
                _ => cast("DOUBLE"),
            }
        }
        _ if of.starts_with("timestamp") && of.ends_with("with time zone") => cast("TIMESTAMPTZ"),
        _ if of.starts_with("timestamp") => cast("TIMESTAMP"),
        _ if of.starts_with("time") && !of.ends_with("with time zone") => cast("TIME"),
        _ => e,
    }
}

/// The columns of a source's table as it is now, each read as a type charted has.
fn columns(db: &Database, c: &Connection, schema: &str, table: &str) -> Result<String, CoreError> {
    let shown = format!("{schema}.{table}");
    let missing = || {
        let said = format!("relation \"{shown}\" does not exist");
        c.problem(&said, Some(&shown))
    };
    let server = c.ask(
        db,
        &format!(
            "WITH RECURSIVE t AS (\
               SELECT a.attnum, a.atttypid AS oid, a.atttypmod AS size, false AS domain \
               FROM pg_catalog.pg_attribute a JOIN pg_catalog.pg_class c ON c.oid = a.attrelid \
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace \
               WHERE n.nspname = {} AND c.relname = {} AND a.attnum > 0 AND NOT a.attisdropped \
               UNION ALL \
               SELECT t.attnum, d.typbasetype, d.typtypmod, true \
               FROM t JOIN pg_catalog.pg_type d ON d.oid = t.oid WHERE d.typtype = 'd') \
             SELECT pg_catalog.format_type(t.oid, t.size) AS of, t.domain \
             FROM t JOIN pg_catalog.pg_type d ON d.oid = t.oid WHERE d.typtype <> 'd' ORDER BY t.attnum",
            literal(schema),
            literal(table)
        ),
    )?;
    if server.is_empty() {
        return Err(missing());
    }
    let server: Vec<ServerColumn> = server
        .into_iter()
        .filter_map(|r| serde_json::from_value(r).ok())
        .collect();
    let cents = if server.iter().any(|s| s.of == "money") {
        let one = c.ask(db, "SELECT 1::money::text AS one")?;
        let one = one
            .first()
            .and_then(|r| r["one"].as_str())
            .unwrap_or("1.00");
        one.chars().filter(char::is_ascii_digit).count() - 1
    } else {
        0
    };
    let read = db
        .describe(&format!(
            "SELECT * FROM {}.{}.{}",
            sql::ident(&c.alias()),
            sql::ident(schema),
            sql::ident(table)
        ))
        .map_err(|e| c.problem(&e.to_string(), Some(&shown)))?;
    // The two lists are in the same order; DuckDB renames columns that differ only in case.
    let same = server.len() == read.len();
    Ok(read
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let s = server.get(i).filter(|_| same);
            read_as(&r.name, &r.duckdb_type, s, cents)
        })
        .collect::<Vec<_>>()
        .join(", "))
}

/// A text in the server's SQL, whatever its `standard_conforming_strings` says.
fn literal(s: &str) -> String {
    let quoted = s.replace('\\', "\\\\").replace('\'', "''");
    format!("E'{quoted}'")
}

/// Connects to every database the queries read, forgets what DuckDB remembered of their
/// tables, and returns how each table's columns are read (for `Ctx::sheets`).
///
/// DuckDB keeps a table's columns from its first use. After a change on the server it would
/// miss a new column, fail on a removed one, and read a column whose type changed as the
/// old type, which gives wrong values without an error.
pub fn prepare(db: &Database, queries: &[Query]) -> Result<BTreeMap<String, String>, CoreError> {
    let mut out = BTreeMap::new();
    let mut fresh = false;
    for q in queries {
        let Source::Postgres { schema, table, .. } = &q.source else {
            continue;
        };
        let Some(c) = Connection::of(&q.source) else {
            continue;
        };
        let key = steps::postgres_key(&q.source);
        if out.contains_key(&key) {
            continue;
        }
        c.attach(db)?;
        if !fresh {
            db.execute("CALL postgres_clear_cache()")?;
            fresh = true;
        }
        out.insert(key, columns(db, &c, schema, table)?);
    }
    Ok(out)
}

/// A query's SQL with dates that have no day (PostgreSQL's `infinity`) as blanks, when it
/// reads PostgreSQL: DAX and Power BI have no such dates. This goes around the finished
/// query, so that filters on dates still run on the server.
pub fn finite_dates(db: &Database, reads: &Reads, select: String) -> String {
    if reads.is_empty() {
        return select;
    }
    // A query that fails says why when it runs.
    let Ok(cols) = db.describe(&format!("({select})")) else {
        return select;
    };
    let dates: Vec<String> = cols
        .iter()
        .filter(|c| c.duckdb_type.starts_with("DATE") || c.duckdb_type.starts_with("TIMESTAMP"))
        .map(|c| {
            let e = sql::ident(&c.name);
            format!("CASE WHEN isfinite({e}) THEN {e} END AS {e}")
        })
        .collect();
    if dates.is_empty() {
        return select;
    }
    format!("SELECT * REPLACE ({}) FROM ({select})", dates.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_recognised() {
        for (said, want) in [
            (
                "connection to server at \"127.0.0.1\", port 5432 failed: FATAL:  password authentication failed for user \"ann\"",
                Trouble::Password,
            ),
            (
                "could not translate host name \"nope\" to address: nodename nor servname provided, or not known",
                Trouble::Host,
            ),
            (
                "port 5 failed: Connection refused\n\tIs the server running",
                Trouble::Refused,
            ),
            ("port 5 failed: timeout expired", Trouble::Timeout),
            ("FATAL:  database \"x\" does not exist", Trouble::Database),
            (
                "FATAL:  no pg_hba.conf entry for host \"::1\", user \"a\", database \"b\", no encryption",
                Trouble::NotAllowed,
            ),
            ("FATAL:  sorry, too many clients already", Trouble::Busy),
            ("FATAL:  the database system is starting up", Trouble::Busy),
            ("ERROR:  permission denied for table t", Trouble::Permission),
            (
                "ERROR:  relation \"public.t\" does not exist",
                Trouble::Table,
            ),
            ("server closed the connection unexpectedly", Trouble::Lost),
            ("SSL error: certificate verify failed", Trouble::Encryption),
            (
                "failed: server does not support SSL, but SSL was required",
                Trouble::Encryption,
            ),
            // Tried again without encryption, which the server didn't want: the password
            // is what to put right.
            (
                "FATAL:  password authentication failed for user \"a\"\nFATAL:  no pg_hba.conf entry for host, no encryption",
                Trouble::Password,
            ),
            (
                "ERROR:  relation \"public.certificate\" does not exist",
                Trouble::Table,
            ),
            ("ERROR:  division by zero", Trouble::Other),
        ] {
            assert_eq!(trouble(said), want, "{said}");
        }
    }

    #[test]
    fn every_problem_says_what_and_where() {
        let c = Connection {
            host: "db.example".into(),
            port: 5433,
            database: "shop".into(),
            user: "ann".into(),
        };
        let CoreError::Postgres(p) = c.problem(
            "IO Error: Unable to connect to Postgres at \"\": connection to server failed: FATAL:  something odd\nmore",
            None,
        ) else {
            panic!("not a PostgreSQL problem")
        };
        assert_eq!(p.said, "something odd");
        assert_eq!(p.to_string(), "db.example couldn't be read: something odd");
    }

    /// A step's own error keeps its message, whatever words its values hold.
    #[test]
    fn a_steps_error_is_not_the_servers() {
        let c = Connection {
            host: "h".into(),
            port: 1,
            database: "d".into(),
            user: "u".into(),
        };
        let reads = Reads(vec![(c.clone(), "public.a".into()), (c, "public.b".into())]);
        let step = "Conversion Error: Could not convert string 'connection refused' to INT32";
        let e = reads.explain(CoreError::Invalid(step.into()));
        assert_eq!(e.to_string(), step);
        let e = reads.explain(CoreError::Invalid(
            "Invalid Error: Failed to prepare COPY: ERROR:  permission denied for table b".into(),
        ));
        assert!(e.to_string().contains("may not read public.b"), "{e}");
    }

    #[test]
    fn columns_are_read_as_types_charted_has() {
        let server = |of: &str, domain| ServerColumn {
            of: of.into(),
            domain,
        };
        let read = |t: &str, s: Option<ServerColumn>| read_as("a\"b", t, s.as_ref(), 2);
        assert_eq!(read("INTEGER", None), "\"a\"\"b\"");
        assert_eq!(
            read("VARCHAR", Some(server("character varying(5)", false))),
            "\"a\"\"b\""
        );
        assert_eq!(
            read("ENUM('x', 'y')", None),
            "CAST(\"a\"\"b\" AS VARCHAR) AS \"a\"\"b\""
        );
        assert_eq!(
            read("VARCHAR", Some(server("numeric(5,2)", true))),
            "CAST(\"a\"\"b\" AS DECIMAL(5, 2)) AS \"a\"\"b\""
        );
        assert!(read("INTEGER[]", None).contains("to_json"));
    }

    /// Money comes as text in the server's style; the numbers are exact.
    #[test]
    fn money_is_a_number_in_any_style() {
        let db = Database::open(None, &Default::default()).unwrap();
        let money = ServerColumn {
            of: "money".into(),
            domain: false,
        };
        for (text, cents, want) in [
            ("$1,234.56", 2, "1234.56"),
            ("-$92,233,720,368,547,758.08", 2, "-92233720368547758.08"),
            ("($5.00)", 2, "-5.00"),
            ("1.234,56 kr.", 2, "1234.56"),
            ("￥1,234", 0, "1234"),
        ] {
            let e = read_as("m", "VARCHAR", Some(&money), cents);
            let got = db
                .query_text(&format!(
                    "SELECT CAST(m AS VARCHAR) FROM (SELECT {e} FROM (SELECT {} AS m))",
                    sql::string(text)
                ))
                .unwrap();
            assert_eq!(got.as_deref(), Some(want), "{text}");
        }
    }
}
