//! The rows a `.pbix` holds, as Power BI last loaded them.
//!
//! An import decodes each table into `data/<table>.parquet` ([`write`]) and the project's
//! manifest remembers which file a table's rows are in ([`Stored`]). Those rows stand
//! until something newer does: a query that loads from its source, or a calculated column
//! or table that charted computes again after an edit. The model and the queries are the
//! same as without them, so what is exported to Power BI is too.
//!
//! The file came from a stranger. Everything is read in batches against [`DataLimits`],
//! and a table's name never becomes a path as it is.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use charted_compiler::calc_column_name;
use charted_compiler::steps::{Query, Source};
use charted_engine::arrow_rs::array::{
    ArrayRef, BooleanArray, Decimal128Array, Float64Array, Int64Array, StringBuilder,
    TimestampMicrosecondArray,
};
use charted_engine::arrow_rs::buffer::NullBuffer;
use charted_engine::arrow_rs::datatypes::{DataType as ArrowType, Field, Schema, TimeUnit};
use charted_engine::arrow_rs::record_batch::RecordBatch;
use charted_engine::{Database, DbOptions, sql};
use charted_model::{ColumnKind as ModelKind, DataType, Model};
use charted_pbix::{Backup, Data, Metadata, Row};
use charted_tmdl::read::{SkipCode, Skipped};
use charted_vertipaq as vq;
use serde::{Deserialize, Serialize};

use crate::session::CoreError;

/// Where a table's rows as Power BI last loaded them are, in the project's manifest by
/// the table's name in DuckDB.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stored {
    /// A Parquet file, relative to the project folder.
    pub file: String,
    /// Its data columns.
    pub columns: Vec<(String, DataType)>,
    /// The calculated columns it holds too, under their names in DuckDB.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calculated: Vec<StoredDax>,
    /// Set for a calculated table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<StoredDax>,
}

/// The DAX that stored values are the result of.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredDax {
    /// The calculated column's or table's id.
    pub id: String,
    pub expression: String,
    /// What the values depended on when they were stored (`calcgraph::signatures`). While
    /// it is the same, they stand.
    pub basis: String,
}

pub type StoredTables = BTreeMap<String, Stored>;

/// What one file's data may take. Far more than a file Power BI Desktop can open needs.
#[derive(Debug, Clone)]
pub struct DataLimits {
    /// Rows, over all tables.
    pub max_rows: u64,
    /// Bytes of values once decoded, over all tables. A few bytes of a file can stand for
    /// billions of equal rows.
    pub max_values: u64,
    /// Bytes on disk, temporary files included.
    pub max_disk: u64,
    /// Bytes of one table's compressed files, which are in memory together.
    pub max_table_files: u64,
    /// Rows and bytes of text decoded at a time.
    pub batch_rows: usize,
    pub batch_text: usize,
}

impl Default for DataLimits {
    fn default() -> Self {
        Self {
            max_rows: 1_000_000_000,
            max_values: 64 << 30,
            max_disk: 32 << 30,
            max_table_files: 4 << 30,
            batch_rows: 65_536,
            batch_text: 32 << 20,
        }
    }
}

/// What [`write`] did.
#[derive(Debug, Default)]
pub struct Written {
    pub tables: StoredTables,
    /// Per table (by its name in DuckDB): its rows, and each column's nulls.
    pub counts: BTreeMap<String, (u64, Vec<(String, u64)>)>,
    pub skipped: Vec<Skipped>,
    /// The first and last time a table was refreshed, in seconds since 1970 (UTC).
    pub refreshed: Option<(i64, i64)>,
}

impl Written {
    /// Checks that a loaded table has every row and every null the file has: the types a
    /// table is loaded in must not turn a value into a blank.
    pub fn verify(&self, db: &Database, table: &str) -> Result<(), CoreError> {
        let Some((rows, columns)) = self.counts.get(table) else {
            return Ok(());
        };
        let mut counts = vec!["count(*) AS n".to_string()];
        for (i, (name, _)) in columns.iter().enumerate() {
            counts.push(format!("count({}) AS c{i}", sql::ident(name)));
        }
        let rows_of = db.json_rows(
            &format!("SELECT {} FROM {}", counts.join(", "), sql::ident(table)),
            None,
        )?;
        let got: serde_json::Value = (rows_of.first())
            .and_then(|r| serde_json::from_str(r).ok())
            .unwrap_or_default();
        let right = got["n"].as_u64() == Some(*rows)
            && columns
                .iter()
                .enumerate()
                .all(|(i, (_, nulls))| got[format!("c{i}")].as_u64() == Some(rows - nulls));
        if right {
            return Ok(());
        }
        Err(CoreError::Invalid(format!(
            "the rows of {table} changed while charted wrote them, so nothing was imported"
        )))
    }
}

fn too_large(what: &str) -> CoreError {
    CoreError::Invalid(format!(
        "the data in this file is too large for charted to import ({what})"
    ))
}

fn io(e: std::io::Error) -> CoreError {
    CoreError::Invalid(format!("couldn't write the file's data: {e}"))
}

/// Decodes the rows of every table the model has into Parquet files in the project's
/// `data` folder. Column types in the model follow the stored values where the two
/// differ, so that loading loses nothing. A column that can't be read is left empty and
/// listed; anything else that goes wrong is an error, and the caller removes the project.
pub fn write(
    data: &Data,
    model: &mut Model,
    queries: &mut [Query],
    project_dir: &Path,
    limits: &DataLimits,
) -> Result<Written, CoreError> {
    let unreadable = |e: charted_pbix::Error| {
        CoreError::Invalid(format!("couldn't read the data in this file: {e}"))
    };
    let catalog = Catalog::read(&data.metadata).map_err(unreadable)?;
    let folder = project_dir.join("data");
    let cache = project_dir.join(crate::project::CACHE_DIR);
    for dir in [&folder, &cache] {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut out = Written {
        refreshed: refreshed(&data.metadata).map_err(unreadable)?,
        ..Default::default()
    };
    let mut writer = Writer {
        files: Files::of(&data.backup),
        limits,
        staging: cache.join("import.duckdb"),
        spill: cache.join("import-spill"),
        folder: folder.clone(),
        rows: 0,
        values: 0,
        disk: 0,
    };
    let mut names = FileNames::default();
    let result = model.tables.iter_mut().try_for_each(|t| {
        // A calculation group's rows are its items, which charted makes itself.
        let Some(columns) = catalog.tables.get(&t.name) else {
            return Ok(());
        };
        if t.calculation_group.is_some() {
            return Ok(());
        }
        let Some(shape) = catalog.shape(columns) else {
            return Ok(());
        };
        let mut wanted: Vec<Wanted> = Vec::new();
        for (at, c) in t.columns.iter().enumerate() {
            let name = match &c.kind {
                ModelKind::Data { source_column } => source_column.clone(),
                ModelKind::Calculated { .. } => calc_column_name(&c.id),
            };
            // Two model columns can show the same source column.
            if wanted
                .iter()
                .any(|w| w.name.to_lowercase() == name.to_lowercase())
            {
                continue;
            }
            let row = columns.iter().find(|r| r.name.as_deref() == Some(&c.name));
            wanted.push(Wanted { at, name, row });
        }
        if wanted.is_empty() {
            return Ok(());
        }
        let file = names.next(&t.name);
        let read = writer.table(&catalog, &shape, &wanted, &t.columns, &file)?;
        let mut stored = Stored {
            file: format!("data/{file}"),
            columns: Vec::new(),
            calculated: Vec::new(),
            table: t.calculated.as_ref().map(|c| StoredDax {
                id: t.id.clone(),
                expression: c.expression.clone(),
                basis: String::new(),
            }),
        };
        for (w, r) in wanted.iter().zip(&read.columns) {
            if let Some(why) = &r.failed {
                out.skipped.push(Skipped {
                    kind: "column".into(),
                    name: format!("{}[{}]", t.name, t.columns[w.at].name),
                    reason: format!("its values couldn't be read, so it is empty: {why}"),
                    code: SkipCode::ValuesNotRead,
                });
            }
            let column = &mut t.columns[w.at];
            match &column.kind {
                ModelKind::Data { .. } => stored.columns.push((w.name.clone(), r.data_type)),
                // Without stored values charted computes it, if it can.
                ModelKind::Calculated { .. } if r.failed.is_some() => continue,
                ModelKind::Calculated { expression, .. } => stored.calculated.push(StoredDax {
                    id: column.id.clone(),
                    expression: expression.clone(),
                    basis: String::new(),
                }),
            }
            column.data_type = r.data_type;
        }
        // Model columns that share a source column share its type.
        for c in &mut t.columns {
            if let ModelKind::Data { source_column } = &c.kind
                && let Some((_, ty)) = (stored.columns.iter())
                    .find(|(n, _)| n.to_lowercase() == source_column.to_lowercase())
            {
                c.data_type = *ty;
            }
        }
        for q in queries.iter_mut().filter(|q| q.table == t.source) {
            if let Source::PowerQuery {
                snapshot, columns, ..
            } = &mut q.source
            {
                *snapshot = Some(stored.file.clone());
                *columns = stored.columns.clone();
            }
        }
        let nulls = wanted.iter().zip(&read.columns);
        let nulls = nulls
            .filter(|(_, r)| r.failed.is_none())
            .map(|(w, r)| (w.name.clone(), r.nulls))
            .collect();
        out.counts.insert(t.source.clone(), (read.rows, nulls));
        out.tables.insert(t.source.clone(), stored);
        Ok(())
    });
    let _ = std::fs::remove_dir_all(&writer.spill);
    writer.clear();
    result.map(|()| out)
}

/// Loads a table's stored rows, replacing any it has. False when the file isn't there.
///
/// The table's comment, and that of each calculated column, then says which file the
/// values are from: anything that computes or loads them again replaces the table or
/// column, and the comment with it.
pub fn load(
    db: &Database,
    project_dir: &str,
    table: &str,
    stored: &Stored,
) -> Result<bool, CoreError> {
    if !crate::sources::has_snapshot(project_dir, &stored.file) {
        return Ok(false);
    }
    let path = charted_compiler::steps::resolve_path(project_dir, &stored.file);
    db.materialise(
        table,
        &format!("SELECT * FROM read_parquet({})", sql::string(&path)),
    )?;
    let (t, file) = (sql::ident(table), sql::string(&stored.file));
    let mut comments = format!("COMMENT ON TABLE {t} IS {file};");
    for c in &stored.calculated {
        let c = sql::ident(&calc_column_name(&c.id));
        comments.push_str(&format!("COMMENT ON COLUMN {t}.{c} IS {file};"));
    }
    db.execute(&comments)?;
    Ok(true)
}

/// Whether a table's rows are the stored ones.
pub fn holds(db: &Database, table: &str, stored: &Stored) -> Result<bool, CoreError> {
    Ok(db.query_u64(&format!(
        "SELECT count(*) FROM duckdb_tables() WHERE schema_name = 'main' AND table_name = {} AND comment = {}",
        sql::string(table),
        sql::string(&stored.file)
    ))? > 0)
}

/// Gives a calculated column its stored values again, unless it has them. False when the
/// table's rows aren't the stored ones, or the file is gone.
pub fn restore_column(
    db: &Database,
    project_dir: &str,
    table: &str,
    stored: &Stored,
    column: &str,
) -> Result<bool, CoreError> {
    if !holds(db, table, stored)? {
        return Ok(false);
    }
    let (t, c) = (sql::ident(table), sql::ident(column));
    let file = sql::string(&stored.file);
    let has = db.query_u64(&format!(
        "SELECT count(*) FROM duckdb_columns() WHERE schema_name = 'main' AND table_name = {} AND column_name = {} AND comment = {file}",
        sql::string(table),
        sql::string(column),
    ))?;
    if has > 0 {
        return Ok(true);
    }
    if !crate::sources::has_snapshot(project_dir, &stored.file) {
        return Ok(false);
    }
    let path = charted_compiler::steps::resolve_path(project_dir, &stored.file);
    let read = format!(
        "SELECT file_row_number AS rid, {c} AS v FROM read_parquet({}, file_row_number = true)",
        sql::string(&path)
    );
    let Some(ty) = db.describe(&read)?.pop().map(|c| c.duckdb_type) else {
        return Ok(false);
    };
    // The rows were loaded in the file's order and none is ever deleted, so a row's
    // number in the table is its number in the file.
    db.execute(&format!(
        "ALTER TABLE {t} DROP COLUMN IF EXISTS {c}; ALTER TABLE {t} ADD COLUMN {c} {ty}; \
         UPDATE {t} SET {c} = s.v FROM ({read}) AS s WHERE {t}.rowid = s.rid; \
         COMMENT ON COLUMN {t}.{c} IS {file};"
    ))?;
    Ok(true)
}

/// How long an import may spend comparing charted's results with the stored ones: for one
/// column or table, and in all.
const COMPARE_ONE: Duration = Duration::from_secs(15);
const COMPARE_ALL: Duration = Duration::from_secs(60);

/// Finishes an import, once the stored rows are loaded: notes what each stored calculated
/// column and table depends on, and lists those for which charted's own result is another
/// or which it can't compute. The stored values stay either way.
pub fn settle(db: &Database, model: &Model, stored: &mut StoredTables, skipped: &mut Vec<Skipped>) {
    use crate::calcgraph::{self, Item};
    let graph = calcgraph::build(model);
    let sigs = calcgraph::signatures(model, &graph, stored);
    for d in stored
        .values_mut()
        .flat_map(|s| s.calculated.iter_mut().chain(s.table.as_mut()))
    {
        d.basis = sigs.get(&d.id).cloned().unwrap_or_default();
    }
    let schema = crate::visualq::Schema::read(db, model);
    let start = Instant::now();
    let mut slow = Vec::new();
    for item in &graph.order {
        let Some(t) = model.table(item.table()) else {
            continue;
        };
        let Some(s) = stored.get(&t.source) else {
            continue;
        };
        let (kind, compare) = match item {
            Item::Table { .. } if s.table.is_some() => ("table", compare_table(model, &schema, t)),
            Item::Column { column, .. } if s.calculated.iter().any(|c| c.id == *column) => {
                ("column", compare_column(model, &schema, t, column))
            }
            _ => continue,
        };
        let name = calcgraph::item_name(model, item);
        let mut line = |code, reason| {
            skipped.push(Skipped {
                kind: kind.into(),
                name: name.clone(),
                reason,
                code,
            })
        };
        let left = COMPARE_ALL.saturating_sub(start.elapsed()).min(COMPARE_ONE);
        let result = match compare {
            Ok(_) if left.is_zero() => Ok(None),
            Ok(sql) => db
                .json_rows_within(&sql, left, &|| false)
                .map_err(|e| e.to_string()),
            Err(e) => Err(e),
        };
        match result {
            Err(e) => line(
                SkipCode::ColumnUnsupported,
                format!(
                    "charted can't compute it yet, so it keeps the values Power BI stored: {e}"
                ),
            ),
            Ok(None) => slow.push(name),
            Ok(Some(rows)) => {
                let row: serde_json::Value = (rows.first())
                    .and_then(|r| serde_json::from_str(r).ok())
                    .unwrap_or_default();
                let of = |n: &str| row[n].as_u64().unwrap_or(0);
                let (rows, own, other) = (of("n"), of("m"), of("d"));
                if other > 0 || rows != own {
                    let found = if rows == own {
                        format!("in {other} of {rows} rows")
                    } else {
                        format!("({own} rows, Power BI has {rows})")
                    };
                    line(
                        SkipCode::StoredDiffers,
                        format!(
                            "charted's own result differs {found}; it shows the values Power BI stored until it, or something it reads, is edited or refreshed"
                        ),
                    );
                }
            }
        }
    }
    if !slow.is_empty() {
        skipped.push(Skipped {
            kind: "column".into(),
            name: slow.join(", "),
            reason: "it shows the values Power BI stored; comparing them with charted's own result would have taken too long".into(),
            code: SkipCode::StoredDiffers,
        });
    }
}

/// Whether two values are the same, floating-point numbers up to rounding.
fn same(a: &str, b: &str, ty: DataType) -> String {
    let exact = format!("{a} IS NOT DISTINCT FROM {b}");
    match ty {
        DataType::Double => format!(
            "({exact} OR coalesce(abs({a} - {b}) <= 1e-9 * greatest(abs({a}), abs({b})), false))"
        ),
        _ => exact,
    }
}

fn compare_column(
    model: &Model,
    schema: &crate::visualq::Schema,
    t: &charted_model::Table,
    column: &str,
) -> Result<String, String> {
    let c = t.column(column).ok_or("its column is gone")?;
    let ModelKind::Calculated { expression, .. } = &c.kind else {
        return Err("it isn't a calculated column".into());
    };
    let (select, from) =
        charted_compiler::visual::calculated_column(model, schema, &t.id, expression)
            .map_err(|e| e.to_string())?;
    let own = charted_compiler::visual::store_as("s.v", from, c.data_type);
    let have = format!("t.{}", sql::ident(&calc_column_name(&c.id)));
    Ok(format!(
        "SELECT count(*) AS n, count(*) AS m, count(*) FILTER (WHERE NOT ({})) AS d FROM {} AS t LEFT JOIN ({select}) AS s ON t.rowid = s.rid",
        same(&have, &own, c.data_type),
        sql::ident(&t.source)
    ))
}

fn compare_table(
    model: &Model,
    schema: &crate::visualq::Schema,
    t: &charted_model::Table,
) -> Result<String, String> {
    let select = crate::session::table_select(model, schema, t)?;
    // Rows have no order to match them by, so numbers are compared as short text.
    let columns: Vec<String> = t
        .columns
        .iter()
        .filter_map(|c| match &c.kind {
            ModelKind::Data { source_column } => Some(match c.data_type {
                DataType::Double => format!("printf('%.9e', {})", sql::ident(source_column)),
                _ => sql::ident(source_column),
            }),
            _ => None,
        })
        .collect();
    let columns = columns.join(", ");
    let src = sql::ident(&t.source);
    Ok(format!(
        "WITH own AS ({select}) SELECT (SELECT count(*) FROM {src}) AS n, (SELECT count(*) FROM own) AS m, \
         (SELECT count(*) FROM (SELECT {columns} FROM {src} EXCEPT ALL SELECT {columns} FROM own)) AS d"
    ))
}

/// The queries as they are to be read while some tables have their stored rows: such a
/// query gives those rows, so that what reads it works without its source. Those in
/// `live` are read from their sources.
pub fn stand_in(
    project_dir: &str,
    queries: &[Query],
    stored: &StoredTables,
    live: impl Fn(&Query) -> bool,
) -> Vec<Query> {
    let mut out = queries.to_vec();
    for q in &mut out {
        if let Some(s) = stored.get(&q.table)
            && !q.no_load
            && !live(q)
            && crate::sources::has_snapshot(project_dir, &s.file)
        {
            q.steps.clear();
            q.source = Source::PowerQuery {
                m: String::new(),
                snapshot: Some(s.file.clone()),
                columns: s.columns.clone(),
                partitions: Vec::new(),
            };
        }
    }
    out
}

/// When tables were refreshed: the metadata counts 100-nanosecond steps from 1601, and
/// has a day in 1699 for never.
fn refreshed(meta: &Metadata) -> Result<Option<(i64, i64)>, charted_pbix::Error> {
    const TICKS: i64 = 10_000_000;
    const TO_1970: i64 = 11_644_473_600;
    let mut out: Option<(i64, i64)> = None;
    for p in meta.select("Partition", &["Type", "RefreshedTime"])? {
        // Calculated tables (2) are computed whenever Power BI opens the file.
        if p.int("Type") == Some(2) {
            continue;
        }
        let at = p.int("RefreshedTime").unwrap_or(0) / TICKS - TO_1970;
        // Power BI is from 2015; the year 9999 ends the calendar.
        if (1_262_304_000..253_402_300_800).contains(&at) {
            let (a, b) = out.unwrap_or((at, at));
            out = Some((a.min(at), b.max(at)));
        }
    }
    Ok(out)
}

/// File names for tables: what is safe of the table's name, no two the same on a system
/// that ignores case.
#[derive(Default)]
struct FileNames(HashSet<String>);

impl FileNames {
    fn next(&mut self, table: &str) -> String {
        let safe: String = table
            .chars()
            .take(40)
            .map(|c| {
                if c.is_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let safe = match safe.trim_matches(['_', '-']) {
            "" => "table",
            s => s,
        };
        // Windows takes these for devices, whatever comes after a dot.
        let device = |s: &str| {
            let s = s.to_ascii_lowercase();
            matches!(
                s.as_str(),
                "con" | "prn" | "aux" | "nul" | "conin" | "conout"
            ) || s.len() > 3
                && (s.starts_with("com") || s.starts_with("lpt"))
                && s.chars().count() == 4
        };
        let safe = if device(safe) {
            format!("table_{safe}")
        } else {
            safe.to_string()
        };
        let mut name = format!("{safe}.parquet");
        let mut k = 2;
        while !self.0.insert(name.to_lowercase()) {
            name = format!("{safe}_{k}.parquet");
            k += 1;
        }
        name
    }
}

/// What the metadata says of the stored columns: `charted_vertipaq`'s two queries, joined
/// here because only plain tables of the file's database are read.
struct Catalog {
    /// Each table's columns, by its name.
    tables: HashMap<String, Vec<vq::ColumnRow>>,
    /// A column's files, by its storage id, in the order they are read.
    partitions: HashMap<i64, Vec<vq::PartitionRow>>,
}

impl Catalog {
    fn read(meta: &Metadata) -> Result<Self, charted_pbix::Error> {
        let by_id = |table: &str, columns: &[&str]| {
            let rows = meta.select(table, columns)?;
            let rows = rows.into_iter();
            Ok::<_, charted_pbix::Error>(
                rows.filter_map(|r| Some((r.int("ID")?, r)))
                    .collect::<HashMap<i64, Row>>(),
            )
        };
        let files = by_id("StorageFile", &["ID", "FileName"])?;
        let file = |id: Option<i64>| Some(files.get(&id?)?.text("FileName")?.to_string());
        let model_tables = by_id("Table", &["ID", "Name", "SystemFlags"])?;
        let storages = by_id(
            "ColumnStorage",
            &[
                "ID",
                "DictionaryStorageID",
                "Statistics_DistinctStates",
                "Statistics_RowCount",
                "Statistics_HasNulls",
            ],
        )?;
        let dictionaries = by_id(
            "DictionaryStorage",
            &[
                "ID",
                "Type",
                "DataType",
                "BaseId",
                "Magnitude",
                "DictionaryFlags",
                "StorageFileID",
            ],
        )?;
        let mut tables: HashMap<String, Vec<vq::ColumnRow>> = HashMap::new();
        let columns = meta.select(
            "Column",
            &[
                "ID",
                "TableID",
                "ExplicitName",
                "InferredName",
                "Type",
                "ExplicitDataType",
                "InferredDataType",
                "ColumnStorageID",
            ],
        )?;
        for c in &columns {
            let (Some(id), Some(table_id)) = (c.int("ID"), c.int("TableID")) else {
                continue;
            };
            // The engine's own tables (hierarchies, relationship indexes) have the flag.
            let Some(t) = model_tables
                .get(&table_id)
                .filter(|t| t.int("SystemFlags").unwrap_or(0) & 1 == 0)
            else {
                continue;
            };
            let Some(table) = t.text("Name") else {
                continue;
            };
            let storage_id = c.int("ColumnStorageID");
            let storage = storage_id.and_then(|id| storages.get(&id));
            let dictionary = storage
                .and_then(|s| s.int("DictionaryStorageID"))
                .and_then(|id| dictionaries.get(&id));
            let of = |r: Option<&Row>, name: &str| r.and_then(|r| r.int(name));
            tables
                .entry(table.to_string())
                .or_default()
                .push(vq::ColumnRow {
                    table_id,
                    table: table.to_string(),
                    column_id: id,
                    name: c
                        .text("ExplicitName")
                        .or(c.text("InferredName"))
                        .map(str::to_string),
                    kind: c.int("Type").unwrap_or(0),
                    // 1 is "automatic".
                    data_type: match c.int("ExplicitDataType") {
                        Some(1) => c.int("InferredDataType"),
                        t => t,
                    },
                    storage_id: storage.and(storage_id),
                    encoding: of(dictionary, "Type"),
                    stored_type: of(dictionary, "DataType"),
                    base_id: of(dictionary, "BaseId"),
                    magnitude: dictionary.and_then(|d| match d.get("Magnitude")? {
                        charted_pbix::Cell::Real(v) => Some(*v),
                        charted_pbix::Cell::Int(v) => Some(*v as f64),
                        _ => None,
                    }),
                    dictionary_flags: of(dictionary, "DictionaryFlags"),
                    dictionary_file: file(of(dictionary, "StorageFileID")),
                    distinct: of(storage, "Statistics_DistinctStates"),
                    rows: of(storage, "Statistics_RowCount"),
                    has_nulls: of(storage, "Statistics_HasNulls").map(|n| n != 0),
                });
        }
        let parts = by_id(
            "PartitionStorage",
            &["ID", "StoragePosition", "SegmentMapStorageID"],
        )?;
        let maps = by_id("SegmentMapStorage", &["ID", "RecordCount"])?;
        let segments = by_id("SegmentStorage", &["ID", "StorageFileID"])?;
        let mut partitions: HashMap<i64, Vec<(Place, vq::PartitionRow)>> = HashMap::new();
        for c in meta.select(
            "ColumnPartitionStorage",
            &[
                "ColumnStorageID",
                "PartitionStorageID",
                "StorageFileID",
                "SegmentStorageID",
            ],
        )? {
            let (Some(storage_id), Some(part_id)) =
                (c.int("ColumnStorageID"), c.int("PartitionStorageID"))
            else {
                continue;
            };
            let Some(part) = parts.get(&part_id) else {
                continue;
            };
            let map = part.int("SegmentMapStorageID").and_then(|m| maps.get(&m));
            let segment = c.int("SegmentStorageID").and_then(|s| segments.get(&s));
            partitions.entry(storage_id).or_default().push((
                (part.int("StoragePosition"), part_id),
                vq::PartitionRow {
                    storage_id,
                    idf_file: file(c.int("StorageFileID")),
                    idfmeta_file: file(segment.and_then(|s| s.int("StorageFileID"))),
                    rows: map.and_then(|m| m.int("RecordCount")),
                },
            ));
        }
        let partitions = partitions
            .into_iter()
            .map(|(id, mut rows)| {
                rows.sort_by_key(|(place, _)| *place);
                (id, rows.into_iter().map(|(_, r)| r).collect())
            })
            .collect();
        Ok(Self { tables, partitions })
    }

    fn parts(&self, column: &vq::ColumnRow) -> &[vq::PartitionRow] {
        column
            .storage_id
            .and_then(|id| self.partitions.get(&id))
            .map_or(&[], Vec::as_slice)
    }

    /// The rows of each of a table's partitions, by the first column that says. None for a
    /// table the file stores nothing of (DirectQuery).
    fn shape(&self, columns: &[vq::ColumnRow]) -> Option<Vec<u64>> {
        columns.iter().find_map(|c| {
            let parts = self.parts(c);
            let rows: Option<Vec<u64>> =
                parts.iter().map(|p| u64::try_from(p.rows?).ok()).collect();
            rows.filter(|r| !r.is_empty())
        })
    }
}

/// The backup's files by the names the metadata has: without the folders they are in.
struct Files<'a> {
    backup: &'a Backup,
    /// None for a name that two files share.
    paths: HashMap<String, Option<String>>,
}

impl<'a> Files<'a> {
    fn of(backup: &'a Backup) -> Self {
        let mut paths = HashMap::new();
        for f in backup.files() {
            let name = f.name.rsplit(['\\', '/']).next().unwrap_or_default();
            paths
                .entry(name.to_string())
                .and_modify(|p| *p = None)
                .or_insert(Some(f.name));
        }
        Self { backup, paths }
    }

    fn path(&self, name: &str) -> Option<&str> {
        self.paths.get(name)?.as_deref()
    }

    fn size(&self, name: &str) -> Option<u64> {
        self.backup.size(self.path(name)?)
    }

    fn read(&self, name: &str) -> Result<Vec<u8>, charted_pbix::Error> {
        let path = self.path(name).ok_or(charted_pbix::Error::Damaged(
            "one of the model's files is missing",
        ))?;
        self.backup.file(path)
    }
}

/// A partition's place in its table.
type Place = (Option<i64>, i64);

/// A column to write: a model column and what the file says of it.
struct Wanted<'a> {
    /// Its place in the model's table.
    at: usize,
    /// Its name in the Parquet file.
    name: String,
    row: Option<&'a vq::ColumnRow>,
}

/// A column as written.
struct ColumnRead {
    data_type: DataType,
    nulls: u64,
    /// Why it was left empty.
    failed: Option<String>,
}

struct TableRead {
    rows: u64,
    columns: Vec<ColumnRead>,
}

struct Writer<'a> {
    files: Files<'a>,
    limits: &'a DataLimits,
    /// Rows gather in a temporary database first: DuckDB writes Parquet files only from
    /// what it can query.
    staging: PathBuf,
    spill: PathBuf,
    folder: PathBuf,
    rows: u64,
    values: u64,
    /// Bytes of finished files.
    disk: u64,
}

/// A column that passed its checks, being read.
struct Column<'a> {
    row: &'a vq::ColumnRow,
    decoder: vq::ColumnDecoder,
    natural: DataType,
    nulls: u64,
    /// For dates and times: whether any has a time of day, and whether any has another day
    /// than the one Power BI gives a time alone.
    has_time: bool,
    has_day: bool,
}

/// One partition of a column, being read.
struct Live<'a> {
    reader: vq::PartitionReader<'a>,
    batch: Option<vq::Batch>,
    at: usize,
}

const DAY: i64 = 86_400_000_000;
/// 1899-12-30, in days since 1970.
const NO_DAY: i64 = -25_569;

impl Writer<'_> {
    fn clear(&self) {
        let _ = std::fs::remove_file(&self.staging);
        let _ = std::fs::remove_file(wal(&self.staging));
    }

    fn table(
        &mut self,
        catalog: &Catalog,
        shape: &[u64],
        wanted: &[Wanted],
        model: &[charted_model::Column],
        file: &str,
    ) -> Result<TableRead, CoreError> {
        let rows = shape
            .iter()
            .try_fold(0u64, |a, b| a.checked_add(*b))
            .ok_or_else(|| too_large("its rows"))?;
        self.rows = self.rows.saturating_add(rows);
        if self.rows > self.limits.max_rows {
            return Err(too_large(&format!(
                "more than {} rows",
                self.limits.max_rows
            )));
        }
        let size = |f: &Option<String>| {
            let size = f.as_deref().and_then(|f| self.files.size(f));
            size.unwrap_or(0)
        };
        let files: u64 = wanted
            .iter()
            .filter_map(|w| w.row)
            .map(|r| {
                let parts = catalog.parts(r).iter();
                parts.map(|p| size(&p.idf_file)).sum::<u64>() + size(&r.dictionary_file)
            })
            .sum();
        if files > self.limits.max_table_files {
            return Err(too_large("one of its tables"));
        }
        let mut failed: Vec<Option<String>> = Vec::new();
        let mut columns: Vec<Option<Column>> = Vec::new();
        for w in wanted {
            match self.column(catalog, shape, w.row)? {
                Ok(c) => {
                    columns.push(Some(c));
                    failed.push(None);
                }
                Err(why) => {
                    columns.push(None);
                    failed.push(Some(why));
                }
            }
        }
        // Staged under made-up names, in types that hold any stored value.
        let db = Database::open(
            Some(&self.staging),
            &DbOptions {
                memory_limit: Some("1GB".into()),
                temp_directory: Some(self.spill.clone()),
                threads: None,
            },
        )?;
        let types: Vec<&str> = columns
            .iter()
            .map(|c| match c {
                Some(c) => charted_compiler::steps::duckdb_type(c.natural),
                None => "BOOLEAN",
            })
            .collect();
        let list: Vec<String> = types
            .iter()
            .enumerate()
            .map(|(i, t)| format!("c{i} {t}"))
            .collect();
        db.execute(&format!(
            "CREATE OR REPLACE TABLE staged ({})",
            list.join(", ")
        ))?;
        for (n, rows) in shape.iter().enumerate() {
            self.partition(&db, catalog, n, *rows, &mut columns, &mut failed)?;
        }
        let mut read = Vec::new();
        let mut select = Vec::new();
        for (i, w) in wanted.iter().enumerate() {
            let told = model[w.at].data_type;
            let (value, r) = match (&columns[i], failed[i].take()) {
                (Some(c), None) => {
                    let data_type = c.lossless(told);
                    let value = match data_type {
                        DataType::Date => format!("CAST(c{i} AS DATE)"),
                        DataType::Time => format!("CAST(c{i} AS TIME)"),
                        _ => format!("c{i}"),
                    };
                    let nulls = c.nulls;
                    (
                        value,
                        ColumnRead {
                            data_type,
                            nulls,
                            failed: None,
                        },
                    )
                }
                (_, why) => {
                    let data_type = match told {
                        DataType::Unknown => DataType::String,
                        t => t,
                    };
                    (
                        format!(
                            "CAST(NULL AS {})",
                            charted_compiler::steps::duckdb_type(data_type)
                        ),
                        ColumnRead {
                            data_type,
                            nulls: rows,
                            failed: Some(why.unwrap_or_default()),
                        },
                    )
                }
            };
            select.push(format!("{value} AS {}", sql::ident(&w.name)));
            read.push(r);
        }
        let path = self.folder.join(file);
        db.execute(&format!(
            "COPY (SELECT {} FROM staged) TO {} (FORMAT parquet, COMPRESSION zstd)",
            select.join(", "),
            sql::string(&path.display().to_string())
        ))?;
        self.disk += std::fs::metadata(&path).map_err(io)?.len();
        self.check_disk()?;
        db.execute("DROP TABLE staged")?;
        Ok(TableRead {
            rows,
            columns: read,
        })
    }

    /// Gets a column ready and checks all of it against what the engine recorded. The
    /// inner error says why it can't be read.
    fn column<'r>(
        &self,
        catalog: &Catalog,
        shape: &[u64],
        row: Option<&'r vq::ColumnRow>,
    ) -> Result<Result<Column<'r>, String>, CoreError> {
        let Some(row) = row else {
            return Ok(Err("the file holds no data for it".into()));
        };
        let checked = (|| {
            let spec = row.spec()?;
            let dictionary = (row.dictionary_file.as_deref())
                .map(|f| self.files.read(f))
                .transpose()?;
            let decoder =
                vq::ColumnDecoder::new(&spec, dictionary.as_deref(), &vq::Limits::default())?;
            let parts = catalog.parts(row);
            if parts.len() != shape.len() {
                return Err(vq::Error::Corrupt("it has other partitions than its table").into());
            }
            let mut tally = vq::Tally::new();
            for (p, rows) in parts.iter().zip(shape) {
                let (idf, meta) = self.files(p)?;
                decoder
                    .partition(&idf, &meta, Some(*rows))?
                    .tally(&mut tally)?;
            }
            row.check(&tally)?;
            Ok::<_, Unread>(Column {
                row,
                decoder,
                natural: match spec.data_type {
                    vq::DataType::Int64 => DataType::Int64,
                    vq::DataType::Double => DataType::Double,
                    vq::DataType::Decimal => DataType::Decimal,
                    vq::DataType::DateTime => DataType::DateTime,
                    vq::DataType::Boolean => DataType::Boolean,
                    _ => DataType::String,
                },
                nulls: 0,
                has_time: false,
                has_day: false,
            })
        })();
        match checked {
            Ok(c) => Ok(Ok(c)),
            Err(Unread::Column(why)) => Ok(Err(why)),
            Err(Unread::All(e)) => Err(e),
        }
    }

    fn files(&self, p: &vq::PartitionRow) -> Result<(Vec<u8>, Vec<u8>), Unread> {
        let Some(idf) = &p.idf_file else {
            return Err(Unread::Column("the file holds no data for it".into()));
        };
        let mut ids = self.files.read(idf)?;
        let meta = match &p.idfmeta_file {
            Some(meta) => self.files.read(meta)?,
            // Newer files have both in one (`.idfx`).
            None => {
                let at = vq::split_idfx(&ids)?.0.len();
                ids.split_off(at)
            }
        };
        Ok((ids, meta))
    }

    /// Stages the rows of one partition, the columns side by side. A column that fails on
    /// the way is null from there on, and is emptied when the table is written.
    fn partition(
        &mut self,
        db: &Database,
        catalog: &Catalog,
        n: usize,
        rows: u64,
        columns: &mut [Option<Column>],
        failed: &mut [Option<String>],
    ) -> Result<(), CoreError> {
        let mut files = Vec::new();
        for (c, failed) in columns.iter().zip(failed.iter_mut()) {
            let part = (c.as_ref())
                .filter(|_| failed.is_none())
                .and_then(|c| catalog.parts(c.row).get(n));
            files.push(match part.map(|p| self.files(p)) {
                None => None,
                Some(Ok(f)) => Some(f),
                Some(Err(Unread::Column(why))) => {
                    *failed = Some(why);
                    None
                }
                Some(Err(Unread::All(e))) => return Err(e),
            });
        }
        // What is found out about a column goes back to it once the readers are done.
        let mut seen: Vec<(u64, bool, bool)> = vec![(0, false, false); columns.len()];
        let mut live: Vec<Option<Live>> = Vec::new();
        for ((c, f), failed) in columns.iter().zip(&files).zip(failed.iter_mut()) {
            let reader = match (c, f) {
                (Some(c), Some((idf, meta))) => c.decoder.partition(idf, meta, Some(rows)),
                _ => {
                    live.push(None);
                    continue;
                }
            };
            live.push(match reader {
                Ok(reader) => Some(Live {
                    reader,
                    batch: None,
                    at: 0,
                }),
                Err(e) => {
                    *failed = Some(e.to_string());
                    None
                }
            });
        }
        let fields: Vec<Field> = columns
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let ty = c.as_ref().map_or(DataType::Boolean, |c| c.natural);
                Field::new(format!("c{i}"), arrow_type(ty), true)
            })
            .collect();
        let schema = Arc::new(Schema::new(fields));
        let mut left = rows;
        let mut turns = 0u32;
        let limits = self.limits;
        db.append("staged", || {
            if left == 0 {
                return Ok::<_, CoreError>(None);
            }
            let mut n =
                usize::try_from(left).map_or(limits.batch_rows, |l| l.min(limits.batch_rows));
            for (slot, failed) in live.iter_mut().zip(failed.iter_mut()) {
                let Some(l) = slot else { continue };
                if l.batch.as_ref().is_none_or(|b| l.at >= b.len()) {
                    l.at = 0;
                    l.batch = match l.reader.next_batch(limits.batch_rows) {
                        Ok(Some(b)) if !b.is_empty() => Some(b),
                        end => {
                            *failed = Some(match end {
                                Err(e) => e.to_string(),
                                _ => "it has fewer rows than its table".into(),
                            });
                            *slot = None;
                            continue;
                        }
                    };
                }
                n = n.min(l.batch.as_ref().map_or(0, |b| b.len() - l.at));
            }
            // Long text makes the batch shorter.
            for (l, c) in live.iter().zip(columns.iter()) {
                if let (Some(l), Some(c)) = (l, c)
                    && let Some(text) = c.decoder.text()
                    && let Some(vq::Batch {
                        values: vq::Values::Text(codes),
                        ..
                    }) = &l.batch
                {
                    let mut bytes = 0;
                    let fit = codes[l.at..l.at + n]
                        .iter()
                        .take_while(|code| {
                            bytes += text.get(**code).map_or(0, str::len);
                            bytes <= limits.batch_text
                        })
                        .count();
                    n = n.min(fit.max(1));
                }
            }
            let mut arrays: Vec<ArrayRef> = Vec::with_capacity(columns.len());
            for ((l, c), seen) in live.iter_mut().zip(columns.iter()).zip(&mut seen) {
                let ty = c.as_ref().map_or(DataType::Boolean, |c| c.natural);
                let (array, bytes) = match (l, c) {
                    (Some(l), Some(c)) => {
                        let batch = l.batch.as_ref().expect("filled above");
                        let made = array(batch, l.at, n, c.decoder.text(), seen);
                        l.at += n;
                        made
                    }
                    _ => (
                        charted_engine::arrow_rs::array::new_null_array(&arrow_type(ty), n),
                        n as u64,
                    ),
                };
                self.values = self.values.saturating_add(bytes);
                arrays.push(array);
            }
            if self.values > limits.max_values {
                return Err(too_large(&format!(
                    "more than {} GB of values",
                    limits.max_values >> 30
                )));
            }
            turns += 1;
            if turns.is_multiple_of(32) {
                self.check_disk()?;
            }
            left -= n as u64;
            RecordBatch::try_new(schema.clone(), arrays)
                .map(Some)
                .map_err(|e| CoreError::Invalid(format!("couldn't arrange the file's data: {e}")))
        })?;
        drop(live);
        for (c, (nulls, time, day)) in columns.iter_mut().zip(seen) {
            if let Some(c) = c {
                c.nulls += nulls;
                c.has_time |= time;
                c.has_day |= day;
            }
        }
        self.check_disk()
    }

    fn check_disk(&self) -> Result<(), CoreError> {
        let len = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
        let spilled = std::fs::read_dir(&self.spill)
            .map(|d| d.flatten().map(|e| len(&e.path())).sum())
            .unwrap_or(0);
        let used = self.disk + len(&self.staging) + len(&wal(&self.staging)) + spilled;
        if used > self.limits.max_disk {
            return Err(too_large(&format!(
                "it needs more than {} GB on disk",
                self.limits.max_disk >> 30
            )));
        }
        Ok(())
    }
}

fn wal(db: &Path) -> PathBuf {
    let mut p = db.as_os_str().to_owned();
    p.push(".wal");
    p.into()
}

/// Why a column wasn't read, or why nothing more can be.
enum Unread {
    Column(String),
    All(CoreError),
}

impl From<vq::Error> for Unread {
    fn from(e: vq::Error) -> Self {
        Self::Column(e.to_string())
    }
}

impl From<charted_pbix::Error> for Unread {
    fn from(e: charted_pbix::Error) -> Self {
        match e {
            charted_pbix::Error::Io(e) => Self::All(io(e)),
            e => Self::Column(e.to_string()),
        }
    }
}

impl Column<'_> {
    /// The type to load as: the model's, unless that would lose part of a value.
    fn lossless(&self, told: DataType) -> DataType {
        match (self.natural, told) {
            (DataType::DateTime, DataType::Date) if !self.has_time => DataType::Date,
            (DataType::DateTime, DataType::Time) if !self.has_day => DataType::Time,
            (natural, _) => natural,
        }
    }
}

fn arrow_type(t: DataType) -> ArrowType {
    match t {
        DataType::Int64 => ArrowType::Int64,
        DataType::Double => ArrowType::Float64,
        DataType::Decimal => ArrowType::Decimal128(19, 4),
        DataType::DateTime => ArrowType::Timestamp(TimeUnit::Microsecond, None),
        DataType::Boolean => ArrowType::Boolean,
        _ => ArrowType::Utf8,
    }
}

/// `n` rows of a batch from `at` as an Arrow array, and about how many bytes they are.
/// Adds the nulls, times and days it sees to `seen`.
fn array(
    batch: &vq::Batch,
    at: usize,
    n: usize,
    text: Option<&vq::TextDictionary>,
    seen: &mut (u64, bool, bool),
) -> (ArrayRef, u64) {
    let valid = batch.valid.as_ref().map(|v| &v[at..at + n]);
    let nulls = valid.map(|v| NullBuffer::from(v.to_vec()));
    seen.0 += nulls.as_ref().map_or(0, |v| v.null_count() as u64);
    let is_valid = |i: usize| valid.is_none_or(|v| v[i]);
    let eight = 8 * n as u64;
    match &batch.values {
        vq::Values::Int64(v) => (
            Arc::new(Int64Array::new(v[at..at + n].to_vec().into(), nulls)),
            eight,
        ),
        vq::Values::Double(v) => (
            Arc::new(Float64Array::new(v[at..at + n].to_vec().into(), nulls)),
            eight,
        ),
        vq::Values::Decimal(v) => {
            let v: Vec<i128> = v[at..at + n].iter().map(|v| i128::from(*v)).collect();
            let a = Decimal128Array::new(v.into(), nulls);
            (
                Arc::new(a.with_data_type(ArrowType::Decimal128(19, 4))),
                eight,
            )
        }
        vq::Values::Timestamp(v) => {
            let v = &v[at..at + n];
            for (_, v) in v.iter().enumerate().filter(|(i, _)| is_valid(*i)) {
                seen.1 |= v.rem_euclid(DAY) != 0;
                seen.2 |= v.div_euclid(DAY) != NO_DAY;
            }
            (
                Arc::new(TimestampMicrosecondArray::new(v.to_vec().into(), nulls)),
                eight,
            )
        }
        vq::Values::Boolean(v) => (
            Arc::new(BooleanArray::new(v[at..at + n].to_vec().into(), nulls)),
            n as u64,
        ),
        vq::Values::Text(codes) => {
            let codes = &codes[at..at + n];
            let mut out = StringBuilder::new();
            let mut bytes = 4 * n as u64;
            for (i, code) in codes.iter().enumerate() {
                let value = text.filter(|_| is_valid(i)).and_then(|t| t.get(*code));
                bytes += value.map_or(0, str::len) as u64;
                out.append_option(value);
            }
            (Arc::new(out.finish()), bytes)
        }
    }
}
