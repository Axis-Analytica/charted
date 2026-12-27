//! The query editor's view of a query at one of its steps: a preview of the rows, the
//! columns with their types, the SQL and M it compiles to, column profiles, and the
//! lookups a step needs when it is added (the header row, how many parts a split makes,
//! a column's values).

use charted_compiler::steps::{self, Query, Step};
use charted_engine::{Database, sql};
use charted_model::DataType;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::session::CoreError;
use crate::types::from_duckdb;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QueryColumn {
    pub name: String,
    pub data_type: DataType,
    pub duckdb_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QueryInfo {
    pub columns: Vec<QueryColumn>,
    /// The SQL up to the step, as DuckDB runs it.
    pub sql: String,
    /// The whole query as M (Power Query's language).
    pub m: String,
    /// Display names of the source and each step.
    pub step_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ValueCount {
    /// The value as text (`null` for blank).
    pub value: Option<String>,
    #[ts(type = "number")]
    pub count: u64,
}

/// Power Query's column quality and distribution, over the profiled rows.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ColumnProfile {
    pub name: String,
    #[ts(type = "number")]
    pub count: u64,
    /// Blank (null or empty text).
    #[ts(type = "number")]
    pub empty: u64,
    /// Values a type change couldn't convert (only for a type change step).
    #[ts(type = "number")]
    pub errors: u64,
    #[ts(type = "number")]
    pub distinct: u64,
    /// Values that occur exactly once.
    #[ts(type = "number")]
    pub unique: u64,
    pub min: Option<String>,
    pub max: Option<String>,
    /// The most frequent values, most frequent first.
    pub top: Vec<ValueCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QueryProfile {
    /// Rows profiled (the first 1,000, or all).
    #[ts(type = "number")]
    pub rows: u64,
    pub columns: Vec<ColumnProfile>,
}

/// A lookup made while adding a step.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum Analysis {
    /// The first row's values, as text (for Use First Row as Headers).
    FirstRow,
    /// The most parts any value splits into.
    SplitParts { column: String, delimiter: String },
    /// A column's distinct values, as text, in order.
    Distinct { column: String, limit: u32 },
    /// The narrowest type each text column's values all convert to (Power Query's
    /// automatic "Changed Type" after a text file's headers), over the first 1,000 rows.
    DetectTypes,
    /// What a column of structured text (JSON) holds: objects, lists or neither, and the
    /// objects' fields. Looks at the first 1,000 rows, or at every row with `all`.
    /// Answers with a `StructureInfo`.
    Structure {
        column: String,
        #[serde(default)]
        format: StructuredFormat,
        #[serde(default)]
        all: bool,
    },
}

/// A format of structured text a column can hold. Only JSON for now; the answer
/// (`StructureInfo`) is written so another format (XML) can give the same.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum StructuredFormat {
    #[default]
    Json,
}

/// What the values of a structured column are, blank rows aside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum StructureShape {
    /// Objects (with fields to expand into columns).
    Objects,
    /// Lists (with items to expand into rows).
    Arrays,
    /// Some rows hold objects and some lists.
    Mixed,
    /// Neither: plain values, or text that isn't in the format.
    None,
}

/// What a field's values are, across the objects that have it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum StructureKind {
    Text,
    WholeNumber,
    Decimal,
    Boolean,
    Date,
    DateTime,
    /// A nested object (expandable again).
    Object,
    /// A nested list (expandable again).
    Array,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StructureField {
    pub key: String,
    pub kind: StructureKind,
    /// The column type that suits the kind (text for nested values).
    pub data_type: DataType,
    /// The first value found, as text (shortened).
    pub sample: Option<String>,
    /// Objects that have the field.
    #[ts(type = "number")]
    pub count: u64,
    /// `count` as a share (0 to 1) of the objects.
    pub share: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StructureInfo {
    pub format: StructuredFormat,
    /// Rows looked at.
    #[ts(type = "number")]
    pub rows: u64,
    /// Whether that was every row (otherwise the first 1,000).
    pub complete: bool,
    /// Rows with no value (null, empty text or a JSON null).
    #[ts(type = "number")]
    pub blank: u64,
    #[ts(type = "number")]
    pub objects: u64,
    #[ts(type = "number")]
    pub arrays: u64,
    /// Rows holding one plain value (a number, a quoted text, true or false).
    #[ts(type = "number")]
    pub scalars: u64,
    /// Rows whose text isn't in the format.
    #[ts(type = "number")]
    pub invalid: u64,
    pub shape: StructureShape,
    /// For lists: their items in all, and how many of those are objects.
    #[ts(type = "number")]
    pub items: u64,
    #[ts(type = "number")]
    pub item_objects: u64,
    /// The fields of the objects (for lists, of the items that are objects), in the
    /// order they were first seen.
    pub fields: Vec<StructureField>,
}

/// Rows a structure analysis looks at unless asked for all.
const STRUCTURE_SAMPLE: u64 = 1000;

/// The SQL of a query up to `upto` steps, in a draft set of queries.
pub struct Prepared {
    pub db: Database,
    pub sql: String,
    /// The step before, when the step at `upto` changes types (its errors are counted).
    pub type_change: Option<(String, Vec<String>)>,
    /// The query's numbers are written "1.234,5".
    pub decimal_comma: bool,
    /// The PostgreSQL tables it reads, to say what went wrong with them.
    pub postgres: crate::postgres::Reads,
}

pub fn info(p: &Prepared, query: &Query, queries: &[Query]) -> Result<QueryInfo, CoreError> {
    let cols = p.db.describe(&format!("({})", p.sql))?;
    Ok(QueryInfo {
        columns: cols
            .into_iter()
            .map(|c| QueryColumn {
                data_type: from_duckdb(&c.duckdb_type),
                name: c.name,
                duckdb_type: c.duckdb_type,
            })
            .collect(),
        sql: p.sql.clone(),
        m: steps::to_m(query, queries),
        step_names: query.step_display_names(),
    })
}

/// The first `limit` rows as Arrow, with types the UI decodes well (decimals and huge
/// integers as doubles, times of day as text).
pub fn preview(p: &Prepared, limit: u32) -> Result<Vec<u8>, CoreError> {
    let cols = p.db.describe(&format!("({})", p.sql))?;
    let select: Vec<String> = cols
        .iter()
        .map(|c| {
            let t = c.duckdb_type.to_ascii_uppercase();
            let e = sql::ident(&c.name);
            if t.starts_with("DECIMAL") || t == "HUGEINT" || t == "UHUGEINT" {
                format!("CAST({e} AS DOUBLE) AS {e}")
            } else if t.starts_with("STRUCT")
                || t.starts_with("MAP")
                || t.ends_with("[]")
                || t == "BLOB"
                || t.starts_with("TIME") && !t.starts_with("TIMESTAMP")
            {
                format!("CAST({e} AS VARCHAR) AS {e}")
            } else {
                e
            }
        })
        .collect();
    if select.is_empty() {
        return Ok(p.db.arrow("SELECT 1 WHERE FALSE")?);
    }
    Ok(p.db.arrow(&format!(
        "SELECT {} FROM ({}) AS q LIMIT {}",
        select.join(", "),
        p.sql,
        limit.clamp(1, 10_000)
    ))?)
}

fn rows(db: &Database, sql_text: &str) -> Result<Vec<serde_json::Map<String, Value>>, CoreError> {
    Ok(db
        .json_rows(sql_text, None)?
        .into_iter()
        .filter_map(|r| serde_json::from_str(&r).ok())
        .collect())
}

fn text(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

fn count(v: Option<&Value>) -> u64 {
    v.and_then(Value::as_u64).unwrap_or(0)
}

/// Profiles the first 1,000 rows (or every row) of each column.
pub fn profile(p: &Prepared, full: bool) -> Result<QueryProfile, CoreError> {
    let cols = p.db.describe(&format!("({})", p.sql))?;
    let limit = if full {
        String::new()
    } else {
        " LIMIT 1000".into()
    };
    let data = format!("SELECT * FROM ({}) AS q{limit}", p.sql);
    let n = p.db.query_u64(&format!("SELECT count(*) FROM ({data})"))?;
    let mut out = Vec::new();
    for c in cols.iter().take(80) {
        let e = sql::ident(&c.name);
        let stats = rows(
            &p.db,
            &format!(
                "SELECT count(*) FILTER (WHERE {e} IS NULL OR trim(CAST({e} AS VARCHAR)) = '') AS empty, count(DISTINCT {e}) AS distinct, CAST(min({e}) AS VARCHAR) AS min, CAST(max({e}) AS VARCHAR) AS max FROM ({data}) AS d"
            ),
        )?;
        let s = stats.first().cloned().unwrap_or_default();
        let unique = p.db.query_u64(&format!(
            "SELECT count(*) FROM (SELECT {e} FROM ({data}) AS d GROUP BY {e} HAVING count(*) = 1)"
        ))?;
        let top = rows(
            &p.db,
            &format!(
                "SELECT CAST({e} AS VARCHAR) AS v, count(*) AS n FROM ({data}) AS d GROUP BY 1 ORDER BY n DESC, v NULLS LAST LIMIT 12"
            ),
        )?
        .into_iter()
        .map(|r| ValueCount {
            value: text(r.get("v")),
            count: count(r.get("n")),
        })
        .collect();
        out.push(ColumnProfile {
            name: c.name.clone(),
            count: n,
            empty: count(s.get("empty")),
            errors: 0,
            distinct: count(s.get("distinct")),
            unique,
            min: text(s.get("min")),
            max: text(s.get("max")),
            top,
        });
    }
    // A type change's errors: values present before the step but blank after it. The
    // step keeps the rows in order, so they pair up by position.
    if let Some((before, changed)) = &p.type_change {
        for c in out.iter_mut().filter(|c| changed.contains(&c.name)) {
            let e = sql::ident(&c.name);
            c.errors = p.db.query_u64(&format!(
                "WITH a AS (SELECT {e} AS x, row_number() OVER () AS r FROM ({before}) AS q{limit}), b AS (SELECT {e} AS x, row_number() OVER () AS r FROM ({data}) AS q) SELECT count(*) FROM a JOIN b USING (r) WHERE a.x IS NOT NULL AND trim(CAST(a.x AS VARCHAR)) <> '' AND b.x IS NULL"
            ))?;
        }
    }
    Ok(QueryProfile {
        rows: n,
        columns: out,
    })
}

pub fn analyze(p: &Prepared, a: &Analysis) -> Result<Value, CoreError> {
    match a {
        Analysis::FirstRow => {
            let cols = p.db.describe(&format!("({})", p.sql))?;
            if cols.is_empty() {
                return Ok(Value::Array(vec![]));
            }
            let list: Vec<String> = cols
                .iter()
                .map(|c| format!("CAST({} AS VARCHAR)", sql::ident(&c.name)))
                .collect();
            let r = rows(
                &p.db,
                &format!(
                    "SELECT [{}] AS v FROM ({}) AS q LIMIT 1",
                    list.join(", "),
                    p.sql
                ),
            )?;
            Ok(r.first()
                .and_then(|r| r.get("v").cloned())
                .unwrap_or(Value::Array(vec![])))
        }
        Analysis::SplitParts { column, delimiter } => {
            let n = p.db.query_u64(&format!(
                "SELECT coalesce(max(len(string_split(CAST({} AS VARCHAR), {}))), 1) FROM ({}) AS q",
                sql::ident(column),
                sql::string(delimiter),
                p.sql
            ))?;
            Ok(Value::from(n))
        }
        Analysis::DetectTypes => {
            let cols = p.db.describe(&format!("({})", p.sql))?;
            let sample = format!("(SELECT * FROM ({}) AS q LIMIT 1000)", p.sql);
            let mut out = Vec::new();
            for c in cols {
                let e = sql::ident(&c.name);
                let mut ty = from_duckdb(&c.duckdb_type);
                if ty == DataType::String {
                    // Narrowest first; a type fits when every non-blank value converts.
                    for (cand, sql_ty) in [
                        (DataType::Boolean, "BOOLEAN"),
                        (DataType::Int64, "BIGINT"),
                        (DataType::Double, "DOUBLE"),
                        (DataType::Date, "DATE"),
                        (DataType::DateTime, "TIMESTAMP"),
                    ] {
                        // Numbers written "1.234,5" read that way (as Change type will).
                        let v = if p.decimal_comma
                            && matches!(cand, DataType::Int64 | DataType::Double)
                        {
                            charted_compiler::steps::comma_number_text(&e)
                        } else {
                            format!("trim({e})")
                        };
                        // DuckDB rounds "2.5" to a whole number; that's a decimal.
                        let fits = if cand == DataType::Int64 {
                            format!(
                                "TRY_CAST({v} AS BIGINT) IS NOT NULL AND TRY_CAST({v} AS DOUBLE) = TRY_CAST({v} AS BIGINT)"
                            )
                        } else {
                            format!("TRY_CAST({v} AS {sql_ty}) IS NOT NULL")
                        };
                        let bad = p.db.query_u64(&format!(
                            "SELECT count(*) FILTER (WHERE trim({e}) <> '' AND NOT ({fits})) + (count(*) FILTER (WHERE trim({e}) <> '') = 0)::INT FROM {sample}"
                        ))?;
                        if bad == 0 {
                            ty = cand;
                            break;
                        }
                    }
                }
                out.push(serde_json::json!([c.name, ty]));
            }
            Ok(Value::Array(out))
        }
        Analysis::Structure {
            column,
            format: StructuredFormat::Json,
            all,
        } => Ok(serde_json::to_value(json_structure(p, column, *all)?)
            .map_err(|e| CoreError::Invalid(e.to_string()))?),
        Analysis::Distinct { column, limit } => {
            let e = sql::ident(column);
            let r = rows(
                &p.db,
                &format!(
                    "SELECT DISTINCT CAST({e} AS VARCHAR) AS v FROM ({}) AS q WHERE {e} IS NOT NULL ORDER BY 1 LIMIT {}",
                    p.sql,
                    (*limit).clamp(1, 1000)
                ),
            )?;
            Ok(Value::Array(
                r.into_iter().filter_map(|r| r.get("v").cloned()).collect(),
            ))
        }
    }
}

/// What a column of JSON text holds (see `Analysis::Structure`). DuckDB does the reading:
/// each row's kind, then the fields of the objects one by one (`json_each`).
fn json_structure(p: &Prepared, column: &str, all: bool) -> Result<StructureInfo, CoreError> {
    let limit = if all {
        String::new()
    } else {
        format!(" LIMIT {STRUCTURE_SAMPLE}")
    };
    // Each row's JSON text, numbered in order, with its kind (null when not JSON: the
    // JSON functions fail on such text, so validity is checked first).
    let kinds = format!(
        "WITH d AS (SELECT j, row_number() OVER () AS r FROM (SELECT {} AS j FROM ({}) AS q{limit})), \
         k AS (SELECT r, j, CASE WHEN j IS NULL OR trim(j) = '' THEN 'NULL' ELSE CASE WHEN json_valid(j) THEN json_type(j) END END AS kind FROM d)",
        steps::json_text(column),
        p.sql
    );
    let mut info = StructureInfo {
        format: StructuredFormat::Json,
        rows: 0,
        complete: all,
        blank: 0,
        objects: 0,
        arrays: 0,
        scalars: 0,
        invalid: 0,
        shape: StructureShape::None,
        items: 0,
        item_objects: 0,
        fields: Vec::new(),
    };
    for r in rows(
        &p.db,
        &format!("{kinds} SELECT kind, count(*) AS n FROM k GROUP BY kind"),
    )? {
        let n = count(r.get("n"));
        info.rows += n;
        match r.get("kind").and_then(Value::as_str) {
            None => info.invalid += n,
            Some("NULL") => info.blank += n,
            Some("OBJECT") => info.objects += n,
            Some("ARRAY") => info.arrays += n,
            Some(_) => info.scalars += n,
        }
    }
    info.complete = all || info.rows < STRUCTURE_SAMPLE;
    info.shape = match (info.objects > 0, info.arrays > 0) {
        (true, false) => StructureShape::Objects,
        (false, true) => StructureShape::Arrays,
        (true, true) => StructureShape::Mixed,
        (false, false) => StructureShape::None,
    };
    // The objects whose fields are listed: the rows themselves, or the lists' items.
    // Each is (row, place in the row, JSON text).
    let objects = match info.shape {
        StructureShape::Objects => "SELECT r, 0 AS i, j FROM k WHERE kind = 'OBJECT'".to_string(),
        StructureShape::Arrays => {
            let items = "FROM k, json_each(CASE WHEN k.kind = 'ARRAY' THEN k.j ELSE '[]' END) AS e";
            let r = rows(
                &p.db,
                &format!(
                    "{kinds} SELECT count(*) AS n, count(*) FILTER (WHERE e.type = 'OBJECT') AS o {items}"
                ),
            )?;
            info.items = count(r.first().and_then(|r| r.get("n")));
            info.item_objects = count(r.first().and_then(|r| r.get("o")));
            format!(
                "SELECT k.r, e.id AS i, CAST(e.value AS VARCHAR) AS j {items} WHERE e.type = 'OBJECT'"
            )
        }
        _ => return Ok(info),
    };
    let total = match info.shape {
        StructureShape::Objects => info.objects,
        _ => info.item_objects,
    };
    // Per field: where it was first seen, how many objects have it, the JSON types of
    // its values, the first value, and whether its numbers and texts all read as whole
    // numbers, dates or dates with a time.
    let fields = rows(
        &p.db,
        &format!(
            "{kinds}, o AS ({objects}), \
             f AS (SELECT o.r, o.i, e.id AS n, e.key AS key, e.type AS type, json_extract_string(e.value, '$') AS v FROM o, json_each(o.j) AS e) \
             SELECT key, count(DISTINCT [r, i]) AS n, list(DISTINCT type) FILTER (WHERE type <> 'NULL') AS types, \
             left(arg_min(v, [r, i, n]) FILTER (WHERE type <> 'NULL'), 120) AS sample, \
             coalesce(bool_and(TRY_CAST(v AS BIGINT) IS NOT NULL) FILTER (WHERE type IN ('BIGINT', 'UBIGINT')), true) AS whole, \
             coalesce(bool_and(regexp_full_match(v, '\\d{{4}}-\\d{{2}}-\\d{{2}}') AND TRY_CAST(v AS DATE) IS NOT NULL) FILTER (WHERE type = 'VARCHAR'), false) AS dates, \
             coalesce(bool_and(regexp_matches(v, '^\\d{{4}}-\\d{{2}}-\\d{{2}}[T ]\\d{{2}}:\\d{{2}}') AND TRY_CAST(v AS TIMESTAMP) IS NOT NULL) FILTER (WHERE type = 'VARCHAR'), false) AS times \
             FROM f GROUP BY key ORDER BY min([r, i, n]) LIMIT 500"
        ),
    )?;
    for f in fields {
        let types: Vec<&str> = f
            .get("types")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let flag = |k: &str| f.get(k).and_then(Value::as_bool).unwrap_or(false);
        let only = |ok: &[&str]| !types.is_empty() && types.iter().all(|t| ok.contains(t));
        let kind = if only(&["BOOLEAN"]) {
            StructureKind::Boolean
        } else if only(&["BIGINT", "UBIGINT"]) && flag("whole") {
            StructureKind::WholeNumber
        } else if only(&["BIGINT", "UBIGINT", "DOUBLE"]) {
            StructureKind::Decimal
        } else if only(&["OBJECT"]) {
            StructureKind::Object
        } else if only(&["ARRAY"]) {
            StructureKind::Array
        } else if only(&["VARCHAR"]) && flag("dates") {
            StructureKind::Date
        } else if only(&["VARCHAR"]) && flag("times") {
            StructureKind::DateTime
        } else {
            StructureKind::Text
        };
        let n = count(f.get("n"));
        info.fields.push(StructureField {
            key: text(f.get("key")).unwrap_or_default(),
            kind,
            data_type: match kind {
                StructureKind::WholeNumber => DataType::Int64,
                StructureKind::Decimal => DataType::Double,
                StructureKind::Boolean => DataType::Boolean,
                StructureKind::Date => DataType::Date,
                StructureKind::DateTime => DataType::DateTime,
                StructureKind::Text | StructureKind::Object | StructureKind::Array => {
                    DataType::String
                }
            },
            sample: text(f.get("sample")),
            count: n,
            share: if total == 0 {
                0.0
            } else {
                n as f64 / total as f64
            },
        });
    }
    Ok(info)
}

/// When the step at `upto` changes types: the SQL before it and the columns it changes.
pub fn type_change_before(
    query: &Query,
    upto: usize,
    sql_before: impl FnOnce() -> Result<String, CoreError>,
) -> Result<Option<(String, Vec<String>)>, CoreError> {
    match upto.checked_sub(1).and_then(|i| query.steps.get(i)) {
        Some(Step::ChangeTypes { columns }) => Ok(Some((
            sql_before()?,
            columns.iter().map(|(c, _)| c.clone()).collect(),
        ))),
        _ => Ok(None),
    }
}
