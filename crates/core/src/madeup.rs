//! Tables with made-up rows (*Start from a schema*): how a schema becomes tables, and how
//! anyone can tell them from real data afterwards.
//!
//! The rows are Parquet files in the project's `data/made-up` folder, read by ordinary
//! queries, so saving, bundling, Refresh and the query editor need nothing special. That
//! place is the mark: a table is made up as long as what its query reads is there
//! ([`tables`]), also through merges and references. Point the query at a real source and
//! the mark goes by itself; nothing has to be remembered to be taken off.
//!
//! Where the table is in the database it stands for is kept apart from that, on the
//! table (`charted.origin` in its extras, [`Origin`]), and stays when the source changes.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use charted_compiler::steps::{Query, Source};
use charted_engine::{Database, sql};
use charted_model::{
    Cardinality, Change, ColumnProperty, CrossFilter, DataType, Extras, Id, Model, Relationship,
    Summarize, Table,
};
use charted_samplegen::calendar::civil_from_days;
use charted_schema::SchemaTable;
use charted_schema::rows::{self, Cell, Rows};
pub use charted_schema::{Schema, SchemaRead};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::session::CoreError;

pub use charted_schema::MAX_TEXT;

/// The folder made-up rows are in, relative to the project.
pub const DIR: &str = "data/made-up";
/// Every project's rows come from this seed: the same schema gives the same report.
const SEED: u64 = 24;
/// The part of a table's extras that is charted's own, and the origin in it.
const CHARTED: &str = "charted";
const ORIGIN: &str = "origin";

/// Where a table is in the database its schema came from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "TableOrigin")]
pub struct Origin {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub database: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub schema: Option<String>,
    pub table: String,
}

/// A table whose rows are made up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MadeUpTable {
    /// The table's id.
    pub table: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub origin: Option<Origin>,
}

/// Whether a source is a file of made-up rows. A path that leads out of their folder again
/// (`data/made-up/../sales.parquet`) isn't: its rows would pass for made up, and go into a
/// template without a word.
pub(crate) fn is_made_up(source: &Source) -> bool {
    let Source::Parquet { path } = source else {
        return false;
    };
    let path = path.replace('\\', "/");
    path.starts_with(&format!("{DIR}/")) && !path.split('/').any(|p| p.trim() == "..")
}

#[test]
fn only_a_file_in_their_folder_holds_made_up_rows() {
    let made_up = |path: &str| is_made_up(&Source::Parquet { path: path.into() });
    assert!(made_up("data/made-up/sales-rows.parquet"));
    assert!(made_up(r"data\made-up\sales-rows.parquet"));
    assert!(!made_up("data/made-up/../../../secret.parquet"));
    assert!(!made_up(r"data\made-up\..\sales.parquet"));
    assert!(!made_up("data/sales.parquet"));
}

/// Where a table came from, if a schema said.
pub fn origin(t: &Table) -> Option<Origin> {
    serde_json::from_value(t.extras.get(CHARTED)?.get(ORIGIN)?.clone()).ok()
}

/// The tables with made-up rows, all or some of them.
pub fn tables(model: &Model, queries: &[Query]) -> Vec<MadeUpTable> {
    (model.tables.iter())
        .filter(|t| {
            (queries.iter())
                .find(|q| q.table == t.source)
                .is_some_and(|q| q.sources_read(queries).iter().any(|s| is_made_up(s)))
        })
        .map(|t| MadeUpTable {
            table: t.id.clone(),
            origin: origin(t),
        })
        .collect()
}

/// Reads a pasted schema, with the relationships that can't be active switched off.
pub fn read(text: &str) -> SchemaRead {
    let mut r = charted_schema::read(text);
    settle(&mut r.schema);
    r
}

/// What was read, as text: for agents and the command line.
pub fn describe(r: &SchemaRead) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for t in &r.schema.tables {
        let columns: Vec<String> = (t.columns.iter())
            .map(|c| {
                let key = if t.key.contains(&c.name) { " key" } else { "" };
                let guessed = if c.guessed { " (from its name)" } else { "" };
                format!("{} {:?}{key}{guessed}", c.name, c.data_type)
            })
            .collect();
        let _ = writeln!(out, "table {}: {}", t.name, columns.join(", "));
    }
    for x in &r.schema.relationships {
        let _ = writeln!(
            out,
            "relationship {}.{} -> {}.{}{}{}",
            x.from_table,
            x.from_column,
            x.to_table,
            x.to_column,
            if x.guessed {
                " (suggested by the names)"
            } else {
                ""
            },
            if x.active {
                ""
            } else {
                " (inactive: filters have another way)"
            },
        );
    }
    for m in &r.messages {
        let what = if m.problem { "problem" } else { "note" };
        let _ = match m.line {
            Some(l) => writeln!(out, "{what}, line {l}: {}", m.text),
            None => writeln!(out, "{what}: {}", m.text),
        };
    }
    out
}

/// A schema as it was corrected, and what is still wrong with it.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SchemaCheck {
    pub schema: Schema,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
}

pub fn check(mut schema: Schema) -> SchemaCheck {
    let error = schema.check().err();
    if error.is_none() {
        settle(&mut schema);
    }
    SchemaCheck { schema, error }
}

/// Switches off the relationships that would give filters two ways to one table (a second
/// date, a customer both on the order and on its lines), as Power BI wants it.
fn settle(schema: &mut Schema) {
    let mut m = Model {
        tables: (schema.tables.iter())
            .map(|t| bare_table(&t.name.to_ascii_lowercase()))
            .collect(),
        ..Default::default()
    };
    let relationships: Vec<Relationship> = (0..schema.relationships.len())
        .map(|i| {
            let r = &schema.relationships[i];
            let (from, to) = (
                r.from_table.to_ascii_lowercase(),
                r.to_table.to_ascii_lowercase(),
            );
            relationship(
                schema,
                i,
                (from, r.from_column.clone()),
                (to, r.to_column.clone()),
            )
        })
        .collect();
    m.relationships.clone_from(&relationships);
    for r in &mut m.relationships {
        r.active = true;
    }
    // Most schemas have none to switch off.
    if charted_compiler::graph::ambiguities(&m).is_empty() {
        for r in &mut schema.relationships {
            r.active = true;
        }
        return;
    }
    m.relationships.clear();
    for (i, mut r) in relationships.into_iter().enumerate() {
        r.active = true;
        m.relationships.push(r);
        let active = charted_compiler::graph::ambiguities(&m).is_empty();
        if !active {
            m.relationships.pop();
        }
        schema.relationships[i].active = active;
    }
}

/// The model a schema makes, without its rows: names, types and relationships.
pub(crate) fn model(schema: &Schema) -> Model {
    let tables = (schema.tables.iter())
        .map(|t| {
            let mut table = bare_table(&t.name);
            table.columns = (t.columns.iter())
                .map(|c| charted_model::Column {
                    id: c.name.clone(),
                    name: c.name.clone(),
                    data_type: c.data_type,
                    kind: charted_model::ColumnKind::Data {
                        source_column: c.name.clone(),
                    },
                    description: None,
                    format_string: None,
                    summarize_by: Summarize::Default,
                    data_category: None,
                    sort_by: None,
                    display_folder: None,
                    hidden: false,
                    is_key: false,
                    extras: Extras::default(),
                })
                .collect();
            table
        })
        .collect();
    let end = |table: &str, column: &str| {
        let t = schema.table(table);
        let c = t.and_then(|t| t.column(column));
        let table = t.map_or(table, |t| &t.name).to_string();
        (table, c.map_or(column, |c| &c.name).to_string())
    };
    let relationships = (schema.relationships.iter().enumerate())
        .map(|(i, r)| {
            let from = end(&r.from_table, &r.from_column);
            relationship(schema, i, from, end(&r.to_table, &r.to_column))
        })
        .collect();
    Model {
        tables,
        relationships,
        ..Default::default()
    }
}

fn bare_table(id: &str) -> Table {
    Table {
        id: id.into(),
        name: id.into(),
        description: None,
        source: String::new(),
        columns: Vec::new(),
        measures: Vec::new(),
        hierarchies: Vec::new(),
        hidden: false,
        is_date_table: false,
        calculated: None,
        calculation_group: None,
        extras: Default::default(),
    }
}

/// The schema's `i`th relationship between the given (table, column) ids.
fn relationship(schema: &Schema, i: usize, from: (Id, Id), to: (Id, Id)) -> Relationship {
    let r = &schema.relationships[i];
    let one = schema.table(&r.from_table).is_some_and(|t| {
        let key = t
            .single_key()
            .is_some_and(|k| k.name.eq_ignore_ascii_case(&r.from_column));
        key || t.column(&r.from_column).is_some_and(|c| c.unique)
    });
    Relationship {
        id: uuid::Uuid::new_v4().to_string(),
        from_table: from.0,
        from_column: from.1,
        to_table: to.0,
        to_column: to.1,
        from_cardinality: if one {
            Cardinality::One
        } else {
            Cardinality::Many
        },
        to_cardinality: Cardinality::One,
        // One to one filters both ways in Power BI, whatever is asked for.
        cross_filter: if one {
            CrossFilter::Both
        } else {
            CrossFilter::Single
        },
        active: r.active,
        extras: Default::default(),
    }
}

/// Creates a project called `name` under `parent` with the schema's tables, and gives its
/// folder. Nothing stays behind when it can't be made. The user's settings (`state_dir`) keep
/// which rows were made up here.
pub fn create(
    parent: &Path,
    name: &str,
    schema: &Schema,
    state_dir: &Path,
) -> Result<PathBuf, CoreError> {
    schema.check().map_err(CoreError::Invalid)?;
    let dir = crate::project::create_empty(parent, name)?;
    let made = crate::Session::open(&dir).and_then(|mut s| {
        let prints = s.add_schema(schema)?;
        s.save()?;
        crate::invented::remember(state_dir, &prints);
        Ok(())
    });
    if let Err(e) = made {
        // The folder is one we just made.
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(dir)
}

thread_local! {
    static DAY: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
}

/// For tests: does `f` as if today were this day (days since 1970-01-01).
#[doc(hidden)]
pub fn on_day<T>(day: i64, f: impl FnOnce() -> T) -> T {
    let was = DAY.replace(Some(day));
    let out = f();
    DAY.set(was);
    out
}

fn today() -> i64 {
    DAY.get()
        .unwrap_or_else(|| (crate::session::now() / 86_400) as i64)
}

/// Made-up rows for each table of `schema`, as if today were no later than `end`.
pub(crate) fn rows(schema: &Schema, end: Option<i64>) -> Vec<Rows> {
    let today = today();
    rows::make(schema, SEED, end.map_or(today, |e| e.min(today)))
}

/// The last day that rows made up now have, as text.
pub(crate) fn last_day() -> String {
    let (y, m, d) = civil_from_days(rows::last_day(today()));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Makes up the rows of `schema` and writes them into the project's folder. Gives the
/// queries that load them, in the schema's order, and the fingerprints of their rows
/// ([`crate::invented`]).
pub(crate) fn write(
    schema: &Schema,
    project_dir: &Path,
    taken: &dyn Fn(&str) -> bool,
) -> Result<(Vec<Query>, Vec<String>), CoreError> {
    let made = rows::make(schema, SEED, today());
    let dir = project_dir.join(DIR);
    let failed =
        |e: std::io::Error| CoreError::Invalid(format!("couldn't write the made-up rows: {e}"));
    std::fs::create_dir_all(&dir).map_err(failed)?;
    let db = Database::open(None, &Default::default())?;
    let mut queries: Vec<Query> = Vec::new();
    let mut files: Vec<PathBuf> = Vec::new();
    let mut prints: Vec<String> = Vec::new();
    let mut names: HashSet<String> = HashSet::new();
    let written = (|| {
        for (t, rows) in schema.tables.iter().zip(&made) {
            // A name from the text never becomes a path as it is.
            let slug: String = (t.name.chars().take(50))
                .map(|c| {
                    if c.is_ascii_alphanumeric() {
                        c.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            let slug = if slug.trim_matches('_').is_empty() {
                "table".into()
            } else {
                slug
            };
            let mut stem = slug.clone();
            let mut k = 2;
            // The number also keeps clear of the names Windows has for itself (con, nul).
            let file = |stem: &str| dir.join(format!("{stem}-rows.parquet"));
            while !names.insert(stem.clone()) || taken(&stem) || file(&stem).exists() {
                stem = format!("{slug}_{k}");
                k += 1;
            }
            files.push(file(&stem));
            write_table(&db, t, rows, &file(&stem))?;
            prints.push(crate::invented::fingerprint(&db, "rows", &[])?);
            queries.push(Query {
                id: uuid::Uuid::new_v4().to_string(),
                name: t.name.clone(),
                table: stem.clone(),
                source: Source::Parquet {
                    path: format!("{DIR}/{stem}-rows.parquet"),
                },
                steps: Vec::new(),
                step_names: Default::default(),
                no_load: false,
                power_bi: None,
            });
        }
        Ok::<(), CoreError>(())
    })();
    if let Err(e) = written {
        // Half a schema is no use to anyone.
        for f in files {
            let _ = std::fs::remove_file(f);
        }
        return Err(e);
    }
    Ok((queries, prints))
}

fn write_table(db: &Database, t: &SchemaTable, rows: &Rows, file: &Path) -> Result<(), CoreError> {
    let columns = t.columns.iter().map(|c| (c.name.as_str(), c.data_type));
    fill(db, "rows", columns, rows)?;
    db.execute(&format!(
        "COPY rows TO {} (FORMAT parquet, COMPRESSION zstd)",
        sql::string(&file.display().to_string())
    ))?;
    Ok(())
}

/// A table of `db` with made-up rows.
pub(crate) fn fill<'a>(
    db: &Database,
    table: &str,
    columns: impl Iterator<Item = (&'a str, DataType)>,
    rows: &Rows,
) -> Result<(), CoreError> {
    let columns: Vec<String> = columns
        .map(|(name, data_type)| {
            let ty = charted_compiler::sqltype(data_type).unwrap_or("VARCHAR");
            format!("{} {ty}", sql::ident(name))
        })
        .collect();
    let table = sql::ident(table);
    db.execute(&format!(
        "CREATE OR REPLACE TABLE {table} ({})",
        columns.join(", ")
    ))?;
    let every: Vec<usize> = (0..rows.count).collect();
    for some in every.chunks(500) {
        let values: Vec<String> = (some.iter())
            .map(|i| {
                let row: Vec<String> = rows.columns.iter().map(|c| literal(&c[*i])).collect();
                format!("({})", row.join(", "))
            })
            .collect();
        db.execute(&format!("INSERT INTO {table} VALUES {}", values.join(", ")))?;
    }
    Ok(())
}

fn literal(c: &Cell) -> String {
    let day = |d: i64| {
        let (y, m, d) = civil_from_days(d);
        format!("{y:04}-{m:02}-{d:02}")
    };
    let clock = |s: i64| format!("{:02}:{:02}:{:02}", s / 3_600, s / 60 % 60, s % 60);
    match c {
        Cell::Null => "NULL".into(),
        Cell::Int(n) => n.to_string(),
        Cell::Num(n) => n.to_string(),
        Cell::Bool(b) => b.to_string(),
        Cell::Text(t) => sql::string(t),
        Cell::Day(d) => sql::string(&day(*d)),
        // In UTC, whatever the computer's own time zone.
        Cell::Moment(s) => sql::string(&format!(
            "{} {}+00",
            day(s.div_euclid(86_400)),
            clock(s.rem_euclid(86_400))
        )),
        Cell::Clock(s) => sql::string(&clock(*s)),
    }
}

/// What a schema says about its tables once they are loaded: where they came from, keys,
/// formats, the calendar and the relationships. `ids` are the loaded tables, in order.
pub(crate) fn changes(schema: &Schema, model: &Model, ids: &[Id]) -> Vec<Change> {
    let mut out = Vec::new();
    let find = |name: &str| {
        let i = (schema.tables.iter()).position(|t| t.name.eq_ignore_ascii_case(name))?;
        model.table(ids.get(i)?)
    };
    for t in &schema.tables {
        let Some(loaded) = find(&t.name) else {
            continue;
        };
        let table = loaded.id.clone();
        let from = Origin {
            database: t.database.clone(),
            schema: t.schema.clone(),
            table: t.source_name.clone().unwrap_or_else(|| t.name.clone()),
        };
        let mut extras: Extras = loaded.extras.clone();
        extras.insert(CHARTED.into(), serde_json::json!({ ORIGIN: from }));
        out.push(Change::SetTableExtras {
            table: table.clone(),
            extras,
        });
        let calendar = rows::is_date_table(schema, t);
        if calendar && t.columns.iter().any(|c| c.data_type == DataType::Date) {
            out.push(Change::SetDateTable {
                table: table.clone(),
                is_date_table: true,
            });
        }
        for c in &t.columns {
            let Some(column) = loaded.column_by_name(&c.name) else {
                continue;
            };
            let mut set = |property| {
                out.push(Change::SetColumn {
                    table: table.clone(),
                    column: column.id.clone(),
                    property,
                });
            };
            if t.single_key().is_some_and(|k| k.name == c.name) {
                set(ColumnProperty::IsKey(true));
            }
            let related = schema.relationships.iter().any(|r| {
                r.from_table.eq_ignore_ascii_case(&t.name)
                    && r.from_column.eq_ignore_ascii_case(&c.name)
            });
            let said = charted_schema::meaning(&c.name);
            if c.data_type.is_numeric() {
                if related || calendar || said.is_label || t.key.contains(&c.name) {
                    set(ColumnProperty::SummarizeBy(Summarize::None));
                } else if said.is_share {
                    set(ColumnProperty::SummarizeBy(Summarize::Average));
                    if c.data_type != DataType::Int64 {
                        set(ColumnProperty::FormatString(Some("0.0%".into())));
                    }
                } else if c.data_type != DataType::Int64 {
                    set(ColumnProperty::FormatString(Some("#,0.00".into())));
                }
            }
            if c.data_type == DataType::String
                && let Some(category) = said.category
            {
                set(ColumnProperty::DataCategory(Some(category.into())));
            }
        }
        if calendar {
            // Month names in the order of the year, days in that of the week.
            for part in ["month", "weekday"] {
                let of = |text: bool| {
                    let c = t.columns.iter().find(|c| {
                        (c.data_type == DataType::String) == text
                            && charted_schema::meaning(&c.name).calendar == Some(part)
                            && (text || c.data_type == DataType::Int64)
                    });
                    loaded.column_by_name(&c?.name).map(|c| c.id.clone())
                };
                if let (Some(column), Some(by)) = (of(true), of(false)) {
                    out.push(Change::SetColumn {
                        table: table.clone(),
                        column,
                        property: ColumnProperty::SortBy(Some(by)),
                    });
                }
            }
        }
    }
    for (i, r) in schema.relationships.iter().enumerate() {
        let side = |table: &str, column: &str| {
            let t = find(table)?;
            Some((t.id.clone(), t.column_by_name(column)?.id.clone()))
        };
        if let (Some(from), Some(to)) = (
            side(&r.from_table, &r.from_column),
            side(&r.to_table, &r.to_column),
        ) {
            out.push(Change::AddRelationship {
                relationship: relationship(schema, i, from, to),
                index: None,
            });
        }
    }
    out
}
