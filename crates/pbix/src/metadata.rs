//! `metadata.sqlitedb`: what the model is and how its data is stored, as a SQLite
//! database.
//!
//! The database came with the file, so SQLite reads it from memory, locked down: nothing
//! can be written or attached, its schema is not trusted, only plain tables are read (a
//! view or a virtual table would run what the file says), and a statement that takes too
//! many steps is stopped.

use rusqlite::config::DbConfig;
use rusqlite::limits::Limit;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{Backup, Error, Limits};

/// SQLite's steps between two looks at the budget.
const TICK: u32 = 10_000;

/// Tables that are never read: a data source's record can hold a user name, a password or
/// a credential.
const PRIVATE: &str = "DataSource";

/// One value.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

/// One row, by column name.
#[derive(Debug, Clone)]
pub struct Row {
    names: Arc<HashMap<String, usize>>,
    cells: Vec<Cell>,
}

impl Row {
    /// A column's value. None when this file's table has no such column.
    pub fn get(&self, column: &str) -> Option<&Cell> {
        self.cells.get(*self.names.get(column)?)
    }

    pub fn int(&self, column: &str) -> Option<i64> {
        match self.get(column)? {
            Cell::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn text(&self, column: &str) -> Option<&str> {
        match self.get(column)? {
            Cell::Text(v) => Some(v),
            _ => None,
        }
    }
}

/// The metadata database.
pub struct Metadata {
    conn: Connection,
    tables: HashSet<String>,
    /// Steps left for the statement that is running.
    steps: Arc<AtomicU64>,
    limits: Limits,
}

impl std::fmt::Debug for Metadata {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Metadata({} tables)", self.tables.len())
    }
}

fn damaged(_: rusqlite::Error) -> Error {
    Error::Damaged("its model's metadata can't be read")
}

impl Metadata {
    pub(crate) fn open(backup: &Backup, name: &str, limits: &Limits) -> Result<Self, Error> {
        let size = backup.size(name).unwrap_or(0);
        if size > limits.max_metadata {
            return Err(Error::TooLarge("its model's metadata"));
        }
        let mut bytes = backup.range(name, 0, size)?;
        if !bytes.starts_with(b"SQLite format 3\0") || bytes.len() < 512 {
            return Err(Error::Damaged("its model's metadata isn't a database"));
        }
        // Bytes 18 and 19 say how the database was written. Write-ahead logging needs
        // files beside it, which one in memory can't have, and a backup holds none.
        for at in [18, 19] {
            if let Some(b) = bytes.get_mut(at).filter(|b| **b == 2) {
                *b = 1;
            }
        }
        Self::read(bytes, limits).map_err(|e| match e {
            Ok(e) => e,
            Err(e) => damaged(e),
        })
    }

    fn read(bytes: Vec<u8>, limits: &Limits) -> Result<Self, Result<Error, rusqlite::Error>> {
        let sql = Err::<Error, rusqlite::Error>;
        let mut conn = Connection::open_in_memory_with_flags(
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(sql)?;
        for (option, on) in [
            (DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true),
            (DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false),
            (DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false),
            (DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false),
        ] {
            conn.set_db_config(option, on).map_err(sql)?;
        }
        for (limit, value) in [
            (Limit::SQLITE_LIMIT_LENGTH, 64 << 20),
            // A table's own CREATE statement counts too.
            (Limit::SQLITE_LIMIT_SQL_LENGTH, 256 << 10),
            (Limit::SQLITE_LIMIT_COLUMN, 1000),
            (Limit::SQLITE_LIMIT_EXPR_DEPTH, 50),
            (Limit::SQLITE_LIMIT_COMPOUND_SELECT, 4),
            (Limit::SQLITE_LIMIT_VDBE_OP, 100_000),
            (Limit::SQLITE_LIMIT_FUNCTION_ARG, 16),
            (Limit::SQLITE_LIMIT_ATTACHED, 0),
            (Limit::SQLITE_LIMIT_LIKE_PATTERN_LENGTH, 100),
            (Limit::SQLITE_LIMIT_VARIABLE_NUMBER, 16),
            (Limit::SQLITE_LIMIT_TRIGGER_DEPTH, 1),
            (Limit::SQLITE_LIMIT_WORKER_THREADS, 0),
        ] {
            conn.set_limit(limit, value).map_err(sql)?;
        }
        let steps = Arc::new(AtomicU64::new(limits.max_steps));
        let left = steps.clone();
        conn.progress_handler(
            TICK as i32,
            Some(move || {
                let now = left.load(Ordering::Relaxed);
                left.store(now.saturating_sub(TICK as u64), Ordering::Relaxed);
                now == 0
            }),
        )
        .map_err(sql)?;
        let size = bytes.len();
        conn.deserialize_read_exact("main", Cursor::new(bytes).take(size as u64), size, true)
            .map_err(sql)?;
        // mmap has nothing to map in memory, but says so if that ever changes.
        for pragma in ["cell_size_check=ON", "mmap_size=0", "query_only=ON"] {
            let mut st = conn.prepare(&format!("PRAGMA {pragma}")).map_err(sql)?;
            let mut rows = st.query([]).map_err(sql)?;
            while rows.next().map_err(sql)?.is_some() {}
        }
        let mut me = Self {
            conn,
            tables: HashSet::new(),
            steps,
            limits: limits.clone(),
        };
        me.tables = me.plain_tables().map_err(sql)?;
        Ok(me)
    }

    /// The tables that are only tables: both in the schema as stored (with pages of
    /// their own, which a virtual table hasn't) and as SQLite understood it.
    fn plain_tables(&self) -> rusqlite::Result<HashSet<String>> {
        let names = |sql: &str| -> rusqlite::Result<HashSet<String>> {
            self.steps.store(self.limits.max_steps, Ordering::Relaxed);
            let mut st = self.conn.prepare(sql)?;
            let names = st.query_map([], |r| r.get::<_, String>(0))?;
            names.take(100_000).collect()
        };
        let stored =
            names("SELECT name FROM main.sqlite_schema WHERE type = 'table' AND rootpage > 0")?;
        let understood =
            names("SELECT name FROM pragma_table_list WHERE schema = 'main' AND type = 'table'")?;
        Ok(stored
            .into_iter()
            .filter(|n| understood.contains(n) && n != PRIVATE)
            .collect())
    }

    /// Whether the database has this table and it may be read.
    pub fn has(&self, table: &str) -> bool {
        self.tables.contains(table)
    }

    /// Every row of a table. A table the file doesn't have (older files lack some) is
    /// empty.
    pub fn rows(&self, table: &str) -> Result<Vec<Row>, Error> {
        self.select(table, &[])
    }

    /// Every row of a table with only these columns (all of them when none are named).
    /// Columns this file's table doesn't have are left out.
    pub fn select(&self, table: &str, columns: &[&str]) -> Result<Vec<Row>, Error> {
        if !self.has(table) {
            return Ok(Vec::new());
        }
        self.steps.store(self.limits.max_steps, Ordering::Relaxed);
        let known: Vec<String> = {
            // Computed columns (`hidden` 2 and 3) would run an expression from the file.
            let mut st = self
                .conn
                .prepare("SELECT name FROM pragma_table_xinfo(?1) WHERE hidden = 0")
                .map_err(damaged)?;
            let names = st
                .query_map([table], |r| r.get::<_, String>(0))
                .map_err(damaged)?;
            names.collect::<Result<_, _>>().map_err(damaged)?
        };
        let known: Vec<String> = known
            .into_iter()
            .filter(|n| columns.is_empty() || columns.contains(&n.as_str()))
            .collect();
        if known.is_empty() {
            return Ok(Vec::new());
        }
        let quoted = |n: &str| format!("\"{}\"", n.replace('"', "\"\""));
        let list: Vec<String> = known.iter().map(|n| quoted(n)).collect();
        let sql = format!("SELECT {} FROM main.{}", list.join(", "), quoted(table));
        let names: Arc<HashMap<String, usize>> = Arc::new(
            known
                .iter()
                .enumerate()
                .map(|(i, n)| (n.clone(), i))
                .collect(),
        );
        self.steps.store(self.limits.max_steps, Ordering::Relaxed);
        let mut st = self.conn.prepare(&sql).map_err(damaged)?;
        let mut rows = st.query([]).map_err(damaged)?;
        let mut out = Vec::new();
        let mut held = 0usize;
        while let Some(r) = rows.next().map_err(damaged)? {
            let mut cells = Vec::with_capacity(known.len());
            for i in 0..known.len() {
                let cell = match r.get_ref(i).map_err(damaged)? {
                    ValueRef::Null => Cell::Null,
                    ValueRef::Integer(v) => Cell::Int(v),
                    ValueRef::Real(v) => Cell::Real(v),
                    ValueRef::Text(v) => {
                        held = held.saturating_add(v.len());
                        Cell::Text(String::from_utf8_lossy(v).into_owned())
                    }
                    ValueRef::Blob(v) => {
                        held = held.saturating_add(v.len());
                        Cell::Blob(v.to_vec())
                    }
                };
                cells.push(cell);
            }
            held = held.saturating_add(size_of::<Row>() + size_of::<Cell>() * cells.len());
            if out.len() >= self.limits.max_rows || held > self.limits.max_table {
                return Err(Error::TooLarge("its model's metadata"));
            }
            out.push(Row {
                names: names.clone(),
                cells,
            });
        }
        Ok(out)
    }
}
