//! A project as one `.pbit` template, which Power BI Desktop opens with rows to draw the
//! report from at once, and a choice between those and the real source. Power BI Desktop
//! opens them with their sample rows (seen on 2026-12-27). The real source hasn't been
//! tried there.
//!
//! The model and the report go through the same code as a Power BI project
//! (`charted_tmdl::pbip`), with each table's query changed to one that holds its rows.
//!
//! **A template is made to be handed to others**, so rows of the project's own go into it
//! only when a person has said so, table by table ([`TemplateRows::Real`]). What is written
//! is looked through once more before it is ([`rows_left`]).

use charted_compiler::steps::{PowerBiParts, Query, Source, is_absolute_path, m_ident, m_string};
use charted_engine::{Connection, Database, sql::ident};
use charted_model::*;
use charted_tmdl::mquery::{REAL_SOURCE, SAMPLE_DATA, template_m};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use ts_rs::TS;

use crate::madeup::{Origin, is_made_up, origin};
use crate::session::{CoreError, Session};

mod standins;

/// Rows a template holds, about, in all of its tables.
pub const MAX_ROWS: u64 = 10_000;
/// Tables up to this many rows are whole, while they leave half of the room to others.
const WHOLE: u64 = 1_000;
/// The folder a template says the data files are in: this computer's own is nobody's
/// business who gets the file.
const FOLDER: &str = "C:\\Data\\";

/// What a template holds of a table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "TemplateTable")]
pub struct TableRows {
    /// The table's id; a query's, for rows inside a query that loads no table.
    pub id: Id,
    pub table: String,
    #[ts(type = "number")]
    pub kept: u64,
    #[ts(type = "number")]
    pub all: u64,
    /// Whether all of the rows are made up. Any others are real.
    pub made_up: bool,
    /// Whether the template can read the rows where they come from.
    pub source: bool,
}

/// What stands for the rows of the project's own. Rows that were made up to begin with
/// (*Start from a schema*) go into a template whatever is chosen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum TemplateRows {
    /// Nobody has chosen: a project that has any gives no file.
    #[default]
    Ask,
    /// Rows made up from the names, types and relationships.
    MadeUp,
    /// None: those tables are empty until the real source is read.
    Empty,
    /// The real rows of the tables a person was shown and agreed to, by the ids in
    /// [`TemplateCheck::tables`]. Any other table with real rows stops the export.
    Real { agreed: Vec<Id> },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "TemplateOptions")]
pub struct PbitOptions {
    #[serde(default)]
    pub rows: TemplateRows,
    /// As `PbipOptions::theme`.
    #[serde(default)]
    #[ts(optional)]
    pub theme: Option<ReportTheme>,
}

/// Something Power BI asks whoever opens the template.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TemplateAsk {
    /// As Power BI shows it.
    pub name: String,
    pub what: AskKind,
    /// What is filled in already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub value: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AskKind {
    /// Sample data or the real source.
    Data,
    Server,
    Database,
    /// The folder the data files are in.
    Folder,
    /// A parameter of the project's own.
    Other,
}

/// Values picked on the pages, which are in the report whatever rows it comes with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TemplateValues {
    /// `Customer[Name]`
    pub field: String,
    pub values: Vec<String>,
}

/// What a template of a project would hold and ask, before there is one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TemplateCheck {
    pub tables: Vec<TableRows>,
    /// Why made-up rows can't take the place of real ones; none when they can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub no_made_up: Option<String>,
    pub asks: Vec<TemplateAsk>,
    /// Tables with real rows that have no other source than those (typed in): without
    /// them they stay empty on the real source.
    pub only_here: Vec<String>,
    /// Folders and servers the queries name, as they are in the file.
    pub places: Vec<String>,
    pub values: Vec<TemplateValues>,
}

/// What a template is made from, as it was at one moment. Making one takes a while, and
/// the project can change meanwhile: tables that hold made-up rows now could hold real
/// ones by the time they are read.
pub struct Work {
    name: String,
    dir: String,
    model: Model,
    queries: Vec<Query>,
    schema: crate::visualq::Schema,
    db: Database,
    pub(crate) conn: Connection,
}

impl Work {
    pub fn of(session: &Session) -> Result<Self, CoreError> {
        let p = &session.project;
        Ok(Self {
            name: p.manifest.name.clone(),
            dir: p.dir_str(),
            model: p.model.clone(),
            queries: p.queries.clone(),
            schema: session.schema().clone(),
            db: session.database().clone(),
            conn: session.database().pinned()?,
        })
    }
}

type Cancelled<'a> = &'a (dyn Fn() -> bool + Sync);

/// Whether every row a query gives comes from made-up ones. One real source among them, or
/// a table typed in, is enough for a no.
fn all_made_up(q: &Query, queries: &[Query]) -> bool {
    let read = q.sources_read(queries);
    read.iter().any(|s| is_made_up(s))
        && read
            .iter()
            .all(|s| is_made_up(s) || matches!(s, Source::Calendar { .. }))
}

/// Whether M has rows written into it: as Power BI writes a typed-in table, or a list of
/// values given to the functions that make a table of one. Rows that M builds in a way of
/// its own aren't seen.
fn has_rows_in_m(m: &str) -> bool {
    // charted's own way to write a typed-in table has a text for no rows too.
    let empty = charted_compiler::steps::table_m(&[], &[]);
    let empty = empty.split(" in type table [").next().unwrap_or(&empty);
    let m = &m.replace(empty, "");
    if m.contains("Binary.FromText") {
        return true;
    }
    let makers = [
        "#table",
        "Table.FromRows",
        "Table.FromRecords",
        "Table.FromColumns",
        "Table.FromList",
        "Table.FromValue",
    ];
    makers.iter().any(|f| {
        m.match_indices(f).any(|(i, _)| {
            let args = m[i + f.len()..].trim_start();
            let Some(args) = args.strip_prefix('(') else {
                return false;
            };
            // `#table` has its columns first.
            let rows = if *f == "#table" {
                after_comma(args)
            } else {
                args
            };
            let inside = rows.trim_start().strip_prefix('{').map(str::trim_start);
            inside.is_some_and(|r| !r.starts_with('}'))
        })
    })
}

/// What follows the first comma that isn't inside brackets or text.
fn after_comma(m: &str) -> &str {
    let (mut depth, mut text) = (0i32, false);
    for (i, c) in m.char_indices() {
        match c {
            '"' => text = !text,
            _ if text => {}
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => return &m[i + 1..],
            _ => {}
        }
        if depth < 0 {
            break;
        }
    }
    ""
}

/// Whether a query's own text has rows in it, which any export takes along. A table typed
/// in with nothing in it (one that is there for its measures) has none.
fn has_rows(q: &Query) -> bool {
    let blank = |v: &Option<String>| v.as_ref().is_none_or(|v| v.is_empty());
    match &q.source {
        Source::Table { rows, .. } => !rows.iter().flatten().all(blank),
        Source::PowerQuery { m, partitions, .. } => {
            has_rows_in_m(m)
                || (partitions.iter()).any(|p| has_rows_in_m(&p.m) || has_rows_in_m(&p.properties))
        }
        _ => false,
    }
}

/// Takes the rows out of a query's own text. Its columns stay, and what reads it finds an
/// empty table.
fn without_rows(q: &mut Query) {
    match &mut q.source {
        Source::Table { rows, .. } => rows.clear(),
        Source::PowerQuery {
            m,
            partitions,
            columns,
            snapshot,
        } => {
            *m = empty_table(columns);
            partitions.clear();
            *snapshot = None;
        }
        _ => {}
    }
}

fn empty_table(columns: &[(String, DataType)]) -> String {
    let types: Vec<String> = (columns.iter())
        .map(|(c, t)| format!("{} = {}", m_ident(c), column_type(*t)))
        .collect();
    format!("#table(type table [{}], {{}})", types.join(", "))
}

/// A column's type inside `type table [...]`, which is without the word `type`: with it
/// Power BI refused a whole file ("Token ',' expected").
fn column_type(t: DataType) -> String {
    let m = charted_compiler::steps::m_type(t);
    m.strip_prefix("type ").unwrap_or(m).to_string()
}

/// The table a query loads.
fn loads<'a>(model: &'a Model, q: &Query) -> Option<&'a Table> {
    (model.tables.iter()).find(|t| !q.no_load && t.source == q.table)
}

/// Real rows inside queries that aren't among `told`, by table or query.
fn inside_queries(work: &Work, told: &[TableRows]) -> Vec<TableRows> {
    let mut out: Vec<TableRows> = Vec::new();
    for q in work.queries.iter().filter(|q| has_rows(q)) {
        let t = loads(&work.model, q);
        let id = t.map_or(&q.id, |t| &t.id).clone();
        // The note of a template that was opened in charted has a row, about itself.
        if id == crate::ids::stable_id("pbit/about") || told.iter().any(|t| t.id == id) {
            continue;
        }
        let rows = match &q.source {
            Source::Table { rows, .. } => rows.len() as u64,
            // How many can't be told from its text.
            _ => 0,
        };
        out.push(TableRows {
            id,
            table: t.map_or(&q.name, |t| &t.name).clone(),
            kept: rows,
            all: rows,
            made_up: false,
            source: false,
        });
    }
    out
}

/// Rows in the finished model that nobody has agreed to: a last look at what is about to be
/// written, which doesn't trust what the code before it meant to do. `made_up` are the
/// tables whose sample is made up, and `agreed` those that may hold anything.
fn rows_left(
    schema: &Value,
    made_up: &BTreeSet<&String>,
    agreed: &BTreeSet<String>,
) -> Vec<String> {
    let all = |of: &Value| of.as_array().cloned().unwrap_or_default();
    let held = |name: &String, m: &str| {
        let own = (m.strip_prefix("let\n    SampleRows = ")).and_then(|m| m.split_once('\n'));
        match own {
            Some((sample, rest)) => {
                has_rows_in_m(rest) || has_rows_in_m(sample) && !made_up.contains(name)
            }
            None => has_rows_in_m(m),
        }
    };
    // charted's notes on a query have its text once more.
    let noted = |e: &Value| {
        let notes = all(&e["annotations"]);
        notes.iter().any(|a| has_rows_in_note(&lines(&a["value"])))
    };
    let mut out = BTreeSet::new();
    for t in all(&schema["model"]["tables"]) {
        let name = lines(&t["name"]);
        let parts = all(&t["partitions"]);
        let m = |p: &Value| lines(&p["source"]["expression"]);
        // A calculated table's is DAX.
        let mut parts = parts.iter().filter(|p| p["source"]["type"] != "calculated");
        if parts.any(|p| held(&name, &m(p)) || noted(p)) || noted(&t) {
            out.insert(name);
        }
    }
    for e in all(&schema["model"]["expressions"]) {
        if has_rows_in_m(&lines(&e["expression"])) || noted(&e) {
            out.insert(lines(&e["name"]));
        }
    }
    out.into_iter().filter(|n| !agreed.contains(n)).collect()
}

/// A text in TMSL, which is a list of its lines when it has more than one.
fn lines(text: &Value) -> String {
    match text {
        Value::Array(lines) => {
            let lines: Vec<&str> = lines.iter().filter_map(Value::as_str).collect();
            lines.join("\n")
        }
        t => t.as_str().unwrap_or_default().to_string(),
    }
}

/// Whether a note of charted's (`chartedQuery`) is of a query with rows.
fn has_rows_in_note(note: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(note) else {
        return false;
    };
    let source = v.get("source").unwrap_or(&v);
    serde_json::from_value::<Source>(source.clone()).is_ok_and(|source| {
        has_rows(&Query {
            source,
            ..kept("", "", "", String::new(), None)
        })
    })
}

/// Which rows of each table, by its name in the database: a condition, or all.
fn sample(
    conn: &Connection,
    model: &Model,
    tables: &[&Table],
) -> Result<BTreeMap<Id, (String, u64)>, CoreError> {
    let mut all = BTreeMap::new();
    for t in tables {
        let n = count(conn, t, "")?;
        all.insert(t.id.clone(), n);
    }
    let whole = |c: &str| c.is_empty();
    let mut out: BTreeMap<Id, (String, u64)> = BTreeMap::new();
    let total: u64 = all.values().sum();
    let mut order: Vec<&&Table> = tables.iter().collect();
    order.sort_by_key(|t| (!t.is_date_table, all[&t.id]));
    let (mut room, mut large) = (MAX_ROWS, Vec::new());
    for t in order {
        let n = all[&t.id];
        // A date table with gaps breaks DAX's time intelligence.
        let fits = (n <= WHOLE || t.is_date_table) && MAX_ROWS - room + n <= MAX_ROWS / 2;
        if total <= MAX_ROWS || fits {
            out.insert(t.id.clone(), (String::new(), n));
            room = room.saturating_sub(n);
        } else {
            large.push(*t);
        }
    }
    let share = room / (large.len() as u64).max(1);
    // A table others look up goes after them: it keeps the rows they need, so that each
    // row that found its match still does.
    while !large.is_empty() {
        let waits = |t: &Table| {
            let mut from = model.relationships.iter().filter(|r| r.to_table == t.id);
            from.any(|r| r.from_table != t.id && large.iter().any(|x| x.id == r.from_table))
        };
        let next = large.iter().position(|t| !waits(t)).unwrap_or(0);
        let t = large.remove(next);
        let name = |table: &Table, id: &str| physical(table.column(id)?).map(ident);
        let needed: Vec<String> = (model.relationships.iter())
            .filter(|r| r.to_table == t.id && r.from_table != t.id)
            .filter_map(|r| {
                let from = tables.iter().find(|x| x.id == r.from_table)?;
                let (rows, _) = out.get(&from.id)?;
                let (key, own) = (name(from, &r.from_column)?, name(t, &r.to_column)?);
                let filter = if whole(rows) { "" } else { " WHERE " };
                Some(format!(
                    "{own} IN (SELECT {key} FROM {}{filter}{rows})",
                    ident(&from.source)
                ))
            })
            .collect();
        let rows = match needed.is_empty() {
            false => format!("({})", needed.join(" OR ")),
            true => spread(all[&t.id].div_ceil(share.max(1)).max(1)),
        };
        out.insert(t.id.clone(), (rows, all[&t.id]));
    }
    Ok(out)
}

/// How many rows of a table a condition keeps.
fn count(conn: &Connection, t: &Table, which: &str) -> Result<u64, CoreError> {
    let filter = if which.is_empty() { "" } else { " WHERE " };
    let sql = format!("SELECT count(*) FROM {}{filter}{which}", ident(&t.source));
    let n: i64 = (conn.query_row(&sql, [], |r| r.get(0)))
        .map_err(|e| CoreError::from(charted_engine::DbError::from(e)))?;
    Ok(n as u64)
}

/// One row in `of`, from the whole of the table. Not every so many: rows often repeat in a
/// pattern (a line for each product of each day), and a step that fits it leaves out whole
/// products. Multiples of the golden ratio fall evenly between 0 and 1 with no pattern.
fn spread(of: u64) -> String {
    const WHOLE: u64 = 1 << 32;
    format!(
        "(CAST(rowid AS HUGEINT) * 2654435769) % {WHOLE} < {}",
        WHOLE / of
    )
}

/// A column's name in the database, when a query gives it.
fn physical(c: &Column) -> Option<&str> {
    match &c.kind {
        ColumnKind::Data { source_column } => Some(source_column),
        ColumnKind::Calculated { .. } => None,
    }
}

/// The M that reads the table some made-up rows stand for, from a SQL Server.
fn from_server(t: Option<&Table>, q: &Query, server: &str, database: &str) -> String {
    let from = t.and_then(origin).unwrap_or_else(|| Origin {
        table: t.map_or(&q.name, |t| &t.name).clone(),
        ..Default::default()
    });
    format!(
        "Sql.Database({}, {}){{[Schema={}, Item={}]}}[Data]",
        m_ident(server),
        m_ident(database),
        m_string(from.schema.as_deref().unwrap_or("dbo")),
        m_string(&from.table)
    )
}

/// A name that no query and no table has.
fn free(name: &str, work: &Work) -> String {
    let taken = |n: &str| {
        let queries = work.queries.iter().map(|q| &q.name);
        let mut names = queries.chain(work.model.tables.iter().map(|t| &t.name));
        names.any(|x| x.eq_ignore_ascii_case(n))
    };
    let mut out = name.to_string();
    let mut k = 2;
    while taken(&out) {
        out = format!("{name} {k}");
        k += 1;
    }
    out
}

fn kept(id: &str, name: &str, table: &str, m: String, about: Option<&str>) -> Query {
    let text = "annotation PBI_NavigationStepName = Navigation\nannotation PBI_ResultType = Text";
    Query {
        id: crate::ids::stable_id(&format!("pbit/{id}")),
        name: name.into(),
        table: table.into(),
        source: Source::PowerQuery {
            m,
            snapshot: None,
            columns: vec![],
            partitions: vec![],
        },
        steps: vec![],
        step_names: Default::default(),
        no_load: table.is_empty(),
        power_bi: about.map(|a| PowerBiParts {
            name: None,
            description: Some(a.into()),
            properties: text.into(),
        }),
    }
}

/// A template before it is a file.
struct Built {
    told: Vec<TableRows>,
    only_here: Vec<String>,
    schema: Value,
    files: Vec<charted_tmdl::File>,
    about: String,
}

/// What stands for real rows while a template is made.
enum Stand {
    Real,
    MadeUp(Connection),
    Empty,
}

fn stop(cancelled: Cancelled) -> Result<(), CoreError> {
    match cancelled() {
        true => Err(charted_engine::DbError::Cancelled.into()),
        false => Ok(()),
    }
}

/// The tables whose rows a template holds. A calendar needs none: its M makes them.
fn filled(work: &Work) -> Vec<(&Table, &Query)> {
    (work.model.tables.iter())
        .filter(|t| t.calculated.is_none() && t.calculation_group.is_none())
        // The note of a template that was opened in charted is written anew.
        .filter(|t| t.id != crate::ids::stable_id("pbit/about"))
        .filter(|t| t.columns.iter().any(|c| physical(c).is_some()))
        .filter_map(|t| {
            let q = (work.queries.iter()).find(|q| {
                !q.no_load && q.table == t.source && !matches!(q.source, Source::Calendar { .. })
            })?;
            let parts = matches!(&q.source, Source::PowerQuery { partitions, .. } if !partitions.is_empty());
            (!parts).then_some((t, q))
        })
        .collect()
}

/// A table typed in without anything in it: there for its measures, mostly.
fn is_blank(q: &Query) -> bool {
    matches!(q.source, Source::Table { .. }) && q.steps.is_empty() && !has_rows(q)
}

/// Every table and query with rows, and how many of them a template would hold.
fn holds(work: &Work, cancelled: Cancelled) -> Result<Held, CoreError> {
    let conn = &work.conn;
    let tables = filled(work);
    let list: Vec<&Table> = tables.iter().map(|(t, _)| *t).collect();
    let rows = sample(conn, &work.model, &list)?;
    let mut told = Vec::new();
    for (t, q) in tables {
        stop(cancelled)?;
        let (which, all) = &rows[&t.id];
        if is_blank(q) {
            continue;
        }
        told.push(TableRows {
            id: t.id.clone(),
            table: t.name.clone(),
            kept: match which.is_empty() {
                true => *all,
                false => count(conn, t, which)?,
            },
            all: *all,
            made_up: is_so(work, t, q),
            source: !typed_in(q),
        });
    }
    told.extend(inside_queries(work, &told));
    Ok((told, rows.into_iter().map(|(t, r)| (t, r.0)).collect()))
}

/// Whether a table's rows are nowhere but in the project.
fn typed_in(q: &Query) -> bool {
    matches!(q.source, Source::Table { .. }) && q.steps.is_empty()
}

/// Whether a table's rows are the made-up ones its query says. The query alone doesn't
/// settle it: a table keeps the rows it was loaded with, also when the change of its query
/// was never saved. Rows that can't be compared count as real.
fn is_so(work: &Work, t: &Table, q: &Query) -> bool {
    if !all_made_up(q, &work.queries) {
        return false;
    }
    let sheets = Default::default();
    let Ok(made) = crate::sources::query_sql(&work.dir, &work.queries, &sheets, q, None) else {
        return false;
    };
    let columns: Vec<String> = t.columns.iter().filter_map(physical).map(ident).collect();
    let columns = columns.join(", ");
    let sql = format!(
        "SELECT (SELECT count(*) FROM (SELECT {columns} FROM {0} EXCEPT ALL SELECT {columns} FROM ({made})))",
        ident(&t.source)
    );
    matches!(work.conn.query_row(&sql, [], |r| r.get::<_, i64>(0)), Ok(0))
}

/// Which of the rows are the project's own.
fn real_ones<'a>(work: &Work, holds: &'a [TableRows]) -> Vec<&'a TableRows> {
    let counted: BTreeSet<&Id> = filled(work).iter().map(|(t, _)| &t.id).collect();
    (holds.iter())
        // How many are inside M isn't known.
        .filter(|t| !t.made_up && (t.kept > 0 || !counted.contains(&t.id)))
        .collect()
}

/// Whether the rows may go into a file.
fn allowed(work: &Work, holds: &[TableRows], rows: &TemplateRows) -> Result<(), CoreError> {
    let agreed: &[Id] = match rows {
        TemplateRows::MadeUp | TemplateRows::Empty => return Ok(()),
        TemplateRows::Real { agreed } => agreed,
        TemplateRows::Ask => &[],
    };
    let refused: Vec<String> = (real_ones(work, holds).iter())
        .filter(|t| !agreed.contains(&t.id))
        .map(|t| described(t))
        .collect();
    match refused.is_empty() {
        true => Ok(()),
        false => Err(CoreError::RealRows(refused)),
    }
}

/// The calendars that rows are made up beside, each with its last day since 1970: one that
/// M or DAX makes has its own days in Power BI, and rows outside of them would be of no day.
fn calendars<'a>(work: &'a Work, conn: &Connection, filled: &[&Table]) -> Vec<(&'a Table, i64)> {
    let mut out: Vec<(&Table, i64)> = Vec::new();
    for r in &work.model.relationships {
        let own = |t: &str| filled.iter().any(|f| f.id == t);
        let Some(t) = work.model.table(&r.to_table) else {
            continue;
        };
        if !own(&r.from_table) || own(&t.id) || out.iter().any(|(x, _)| x.id == t.id) {
            continue;
        }
        let dated = |c: &&Column| c.data_type.is_temporal() && c.data_type != DataType::Time;
        let to = t.column(&r.to_column).filter(dated);
        let day = to.or_else(|| t.columns.iter().filter(|_| t.is_date_table).find(dated));
        let Some(day) = day.and_then(physical) else {
            continue;
        };
        let sql = format!(
            "SELECT datediff('day', DATE '1970-01-01', max({})::DATE)::BIGINT FROM {}",
            ident(day),
            ident(&t.source)
        );
        if let Ok(Some(day)) = conn.query_row(&sql, [], |r| r.get::<_, Option<i64>>(0)) {
            out.push((t, day));
        }
    }
    out
}

type Held = (Vec<TableRows>, BTreeMap<Id, String>);

/// Makes the template's parts out of what the project [`holds`]. `Err(RealRows)` when they
/// would hold rows of its own that `options` don't allow.
fn build(
    work: &Work,
    (holds, which): Held,
    options: &PbitOptions,
    seen: &charted_tmdl::pbir::Seen,
    cancelled: Cancelled,
) -> Result<Built, CoreError> {
    let conn = &work.conn;
    allowed(work, &holds, &options.rows)?;
    let real = real_ones(work, &holds);
    let tables = filled(work);
    let list: Vec<&Table> = tables.iter().map(|(t, _)| *t).collect();
    let stand = match &options.rows {
        _ if real.is_empty() => Stand::Real,
        TemplateRows::MadeUp => {
            let made = {
                let ends = calendars(work, conn, &list);
                standins::make(&work.model, &list, &ends, cancelled)?
            };
            Stand::MadeUp(made.connection()?)
        }
        TemplateRows::Empty => Stand::Empty,
        TemplateRows::Ask | TemplateRows::Real { .. } => Stand::Real,
    };
    let instead = !matches!(stand, Stand::Real);
    let which: BTreeMap<Id, (String, u64)> = match &stand {
        Stand::MadeUp(made) => sample(made, &work.model, &list)?,
        _ => (which.into_iter())
            .map(|(t, w)| {
                let all = holds.iter().find(|h| h.id == t).map_or(0, |h| h.all);
                (t, (w, all))
            })
            .collect(),
    };

    let mut model = work.model.clone();
    let mut queries = work.queries.clone();
    let had = unmark(&mut model, &mut queries);
    let mut only_here: Vec<String> = Vec::new();
    if instead {
        for q in queries.iter_mut().filter(|q| has_rows(q)) {
            only_here.push(loads(&model, q).map_or(&q.name, |t| &t.name).clone());
            without_rows(q);
        }
    }
    let names = charted_tmdl::exported_names(&model, &queries);
    let named: Vec<Query> = (queries.iter())
        .map(|q| Query {
            name: (names.iter().find(|(_, id)| *id == q.id))
                .map_or(q.name.clone(), |(n, _)| n.to_string()),
            ..q.clone()
        })
        .collect();
    let [data, server, database] = ["Data", "Server", "Database"].map(|n| free(n, work));
    let mut told: Vec<TableRows> = Vec::new();
    // Where made-up rows are read, the real source is the table they stand for, with the
    // query's own steps after it.
    let mut server_asked = false;
    let mut database_is: Vec<Option<String>> = Vec::new();
    let mut sourced = named.clone();
    for (q, own) in sourced.iter_mut().zip(&mut queries) {
        if is_made_up(&q.source) {
            server_asked = true;
            let t = loads(&work.model, q);
            database_is.push(t.and_then(origin).and_then(|o| o.database));
            q.source = Source::PowerQuery {
                m: from_server(t, q, &server, &database),
                snapshot: None,
                columns: vec![],
                partitions: vec![],
            };
            // For those that load no table: they only feed others.
            own.source = q.source.clone();
        }
    }
    // Those whose rows are only in the project have to know whether there is a choice.
    let sources = |q: &Query| !typed_in(q) && !(instead && has_rows(q));
    let choice = tables.iter().any(|(_, q)| sources(q));
    for (t, was) in &tables {
        stop(cancelled)?;
        let Some(q) = named.iter().find(|q| q.id == was.id) else {
            continue;
        };
        let columns: Vec<(String, DataType)> = (t.columns.iter())
            .filter_map(|c| Some((physical(c)?.to_string(), c.data_type)))
            .collect();
        let made_up = holds.iter().any(|h| h.id == t.id && h.made_up);
        let held = match &stand {
            Stand::MadeUp(made) => read(made, t, &columns, &which[&t.id].0)?,
            Stand::Empty if !made_up => vec![],
            _ => read(conn, t, &columns, &which[&t.id].0)?,
        };
        let real = match &q.source {
            // The database's table can have more columns than the schema named.
            s if is_made_up(s) && q.steps.is_empty() => {
                let list: Vec<String> = columns.iter().map(|(c, _)| m_string(c)).collect();
                let m = from_server(Some(t), q, &server, &database);
                Some(format!("Table.SelectColumns({m}, {{{}}})", list.join(", ")))
            }
            // The rows are the source. Made-up ones never pass for it: it is empty then.
            _ if !sources(was) => {
                (instead && choice && !is_blank(was)).then(|| empty_table(&columns))
            }
            _ => {
                let q = sourced.iter().find(|x| x.id == q.id).unwrap_or(q);
                Some(charted_tmdl::m_query(q, Some(t), &sourced))
            }
        };
        if !is_blank(was) {
            let all = match &stand {
                Stand::Empty if !made_up => 0,
                _ => which[&t.id].1,
            };
            told.push(TableRows {
                id: t.id.clone(),
                table: t.name.clone(),
                kept: held.len() as u64,
                all,
                made_up: made_up || matches!(stand, Stand::MadeUp(_)),
                source: sources(was),
            });
        }
        let m = template_m(&columns, &held, real.as_deref(), &data);
        if let Some(q) = queries.iter_mut().find(|x| x.id == q.id) {
            q.source = Source::PowerQuery {
                m,
                snapshot: None,
                columns,
                partitions: vec![],
            };
            q.steps = vec![];
        }
    }
    if !instead {
        told.extend(inside_queries(work, &told));
    }
    let has_real = told.iter().any(|t| !t.made_up);
    let has_real = has_real && !instead;
    let some_rows = told.iter().any(|t| t.kept > 0);
    let left_out = matches!(stand, Stand::Empty);
    let mut about = "This report comes with the rows it was made with.".to_string();
    if choice {
        let chosen = if some_rows { SAMPLE_DATA } else { REAL_SOURCE };
        about = match some_rows {
            true => format!(
                "Choose {SAMPLE_DATA} to see the report at once. Choose {REAL_SOURCE} to load your own."
            ),
            false => {
                format!("This template comes without rows. Choose {REAL_SOURCE} to load your own.")
            }
        };
        if has_real {
            about.push_str(" The sample holds rows of real data.");
        }
        if left_out && some_rows {
            about.push_str(" Tables that had real rows are empty in the sample.");
        }
        let list = format!("{{{}, {}}}", m_string(SAMPLE_DATA), m_string(REAL_SOURCE));
        let m = format!(
            "{} meta [IsParameterQuery=true, List={list}, DefaultValue={0}, Type=\"Text\", IsParameterQueryRequired=true]",
            m_string(chosen)
        );
        queries.push(kept("data", &data, "", m, Some(&about)));
    } else if matches!(stand, Stand::MadeUp(_)) {
        about = "The rows of this report are made up.".into();
    } else if left_out {
        about = "This template comes without rows.".into();
    }
    if !only_here.is_empty() && choice {
        about.push_str(&format!(
            " Typed in, and not in this file: {}.",
            only_here.join(", ")
        ));
    }
    if server_asked {
        // The database, when the schema named one for all of its tables.
        database_is.dedup();
        let known = match database_is.as_slice() {
            [Some(d)] => m_string(d),
            _ => "null".into(),
        };
        for (name, what, value) in [
            (&server, "the SQL Server to read from", "null"),
            (&database, "the database on that server", &known),
        ] {
            let m = format!(
                "{value} meta [IsParameterQuery=true, IsParameterQueryRequired=false, Type=\"Text\"]"
            );
            let what = format!("Only for {REAL_SOURCE}: {what}.");
            queries.push(kept(what.as_str(), name, "", m, Some(&what)));
        }
    }
    let thinned = told.iter().any(|t| t.kept < t.all);
    let made_up = told.iter().any(|t| t.made_up);
    let agreed = match &options.rows {
        TemplateRows::Real { agreed } => agreed.as_slice(),
        _ => &[],
    };
    let mut agreed: BTreeSet<String> = (told.iter())
        .filter(|t| agreed.contains(&t.id))
        .map(|t| t.table.clone())
        .collect();
    if choice || thinned || made_up || left_out || had.is_some() {
        let note = match (made_up, thinned) {
            _ if left_out && !some_rows => NO_DATA,
            _ if left_out => SOME_EMPTY,
            (true, _) if !has_real => ALL_MADE_UP,
            (true, _) => SOME_MADE_UP,
            (_, true) => THINNED,
            _ => had.as_ref().and_then(|h| h.1).unwrap_or(AS_IT_WAS),
        };
        let chosen = choice.then_some(&data);
        agreed.extend(mark(&mut model, &mut queries, note, chosen, had, work)?);
    }
    stop(cancelled)?;
    let files = charted_tmdl::pbip_in(
        &work.name,
        &model,
        &queries,
        FOLDER,
        options.theme.as_ref(),
        seen,
    );
    let mut schema =
        charted_tmdl::tmsl::database(&files, &work.name).map_err(CoreError::Invalid)?;
    unasked(&mut schema);
    let made_up = told.iter().filter(|t| t.made_up).map(|t| &t.table);
    let left = rows_left(&schema, &made_up.collect(), &agreed);
    if !left.is_empty() {
        return Err(CoreError::RealRows(left));
    }
    Ok(Built {
        told,
        only_here,
        schema,
        files,
        about,
    })
}

fn described(t: &TableRows) -> String {
    match (t.source, t.all) {
        (_, 0) => format!("{} (rows inside its Power Query)", t.table),
        (false, _) => format!("{} (typed in)", t.table),
        _ => format!("{} ({} of {} rows)", t.table, t.kept, t.all),
    }
}

/// A table's rows, each value as text.
fn read(
    conn: &Connection,
    t: &Table,
    columns: &[(String, DataType)],
    which: &str,
) -> Result<Vec<Vec<Option<String>>>, CoreError> {
    let texts: Vec<String> = (columns.iter())
        .map(|(c, _)| format!("CAST({} AS VARCHAR)", ident(c)))
        .collect();
    let filter = if which.is_empty() { "" } else { " WHERE " };
    let sql = format!(
        "(SELECT [{}] AS r FROM {}{filter}{which} ORDER BY rowid) AS q",
        texts.join(", "),
        ident(&t.source)
    );
    Ok((charted_engine::json_rows(conn, &sql)?.iter())
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|mut v| serde_json::from_value(v["r"].take()).ok())
        .collect())
}

/// What a template would hold and ask. Writes nothing.
pub fn check(work: &Work, cancelled: Cancelled) -> Result<TemplateCheck, CoreError> {
    let held = holds(work, cancelled)?;
    let tables = held.0.clone();
    // The same steps as the export's, so that what Power BI will ask is what is said here.
    let options = PbitOptions {
        rows: TemplateRows::Empty,
        theme: None,
    };
    let built = build(work, held, &options, &Default::default(), cancelled)?;
    let list: Vec<&Table> = filled(work).into_iter().map(|(t, _)| t).collect();
    let field = |(t, c): &(Id, Id)| {
        let t = work.model.table(t)?;
        Some(format!("{}[{}]", t.name, t.column(c)?.name))
    };
    Ok(TemplateCheck {
        tables,
        no_made_up: standins::fits(&work.model, &list).err(),
        asks: asks(&built.schema),
        only_here: built.only_here,
        places: places(work),
        values: (standins::chosen_values(&work.model).iter())
            .filter_map(|(at, values)| {
                Some(TemplateValues {
                    field: field(at)?,
                    values: values.iter().cloned().collect(),
                })
            })
            .collect(),
    })
}

/// The parameters of a finished model, as Power BI asks for them on opening.
fn asks(schema: &Value) -> Vec<TemplateAsk> {
    let all = schema["model"]["expressions"].as_array();
    let mut out: Vec<TemplateAsk> = (all.into_iter().flatten())
        .filter_map(|e| {
            let m = lines(&e["expression"]);
            let (value, meta) = m.split_once(" meta [")?;
            if !meta.contains("IsParameterQuery=true") {
                return None;
            }
            let about = e["description"].to_string();
            let what = if e["lineageTag"] == json!(charted_tmdl::kept::FOLDER_TAG) {
                AskKind::Folder
            } else if meta.contains(&format!("List={{{}, ", m_string(SAMPLE_DATA))) {
                AskKind::Data
            } else if about.contains("the SQL Server to read from") {
                AskKind::Server
            } else if about.contains("the database on that server") {
                AskKind::Database
            } else {
                AskKind::Other
            };
            let text = value.trim().strip_prefix('"');
            let text = text.and_then(|t| t.strip_suffix('"'));
            Some(TemplateAsk {
                name: e["name"].as_str()?.into(),
                what,
                value: text.map(|t| t.replace("\"\"", "\"")),
            })
        })
        .collect();
    out.sort_by_key(|a| match a.what {
        AskKind::Data => 0,
        AskKind::Server => 1,
        AskKind::Database => 2,
        AskKind::Folder => 3,
        AskKind::Other => 4,
    });
    out
}

/// The places queries name in full, which the file then says too: folders of this
/// computer, web addresses and database servers. Those relative to the project aren't named.
fn places(work: &Work) -> Vec<String> {
    let mut out = BTreeSet::new();
    for q in &work.queries {
        let path = q.source.path();
        let named = match &q.source {
            Source::PowerQuery { .. } => false,
            Source::Postgres { .. } => true,
            s if s.is_web() => true,
            _ => is_absolute_path(&path),
        };
        if named && !is_made_up(&q.source) {
            out.insert(path);
        }
    }
    out.into_iter().collect()
}

/// Writes the template, and says what it holds of each table. Refuses, and writes
/// nothing, when it would hold real rows that [`PbitOptions::rows`] doesn't allow.
pub fn export(
    session: &Session,
    file: &Path,
    options: &PbitOptions,
) -> Result<Vec<TableRows>, CoreError> {
    run(&Work::of(session)?, file, options, &|| false)
}

/// [`export`], as a job that can be cancelled. Nothing is left behind when it is.
pub fn run(
    work: &Work,
    file: &Path,
    options: &PbitOptions,
    cancelled: Cancelled,
) -> Result<Vec<TableRows>, CoreError> {
    let held = holds(work, cancelled)?;
    // Before what takes a while; `build` asks again.
    allowed(work, &held.0, &options.rows)?;
    let seen = crate::shown::seen_in(&work.model, &work.schema, &work.db, cancelled);
    let built = build(work, held, options, &seen, cancelled)?;
    let report = (built.files.iter())
        .filter_map(|f| {
            let (_, path) = f.0.split_once(".Report/")?;
            let inside = path.starts_with("definition/") || path.starts_with("StaticResources/");
            inside.then(|| (path, charted_tmdl::file_bytes(f)))
        })
        .collect();
    let template = charted_pbix::template::Template {
        schema: &built.schema,
        report,
        about: &built.about,
    };
    let failed = |e| CoreError::CantWrite(file.to_path_buf(), e);
    let bytes = charted_pbix::template::write(std::io::Cursor::new(Vec::new()), &template)
        .map_err(failed)?;
    stop(cancelled)?;
    crate::atomic::write(file, &bytes.into_inner()).map_err(failed)?;
    Ok(built.told)
}

/// Takes out the parameter for the folder of the data files when nothing reads one: Power
/// BI would ask for it on opening.
fn unasked(schema: &mut Value) {
    let tag = json!(charted_tmdl::kept::FOLDER_TAG);
    let all = schema
        .pointer("/model/expressions")
        .and_then(|e| e.as_array());
    let Some(folder) = all.into_iter().flatten().find(|e| e["lineageTag"] == tag) else {
        return;
    };
    let name = m_ident(folder["name"].as_str().unwrap_or_default());
    // In JSON, as the texts to look through are.
    let name = json!(name).to_string();
    let name = name.trim_matches('"');
    let mut rest = schema["model"].clone();
    if let Some(e) = rest["expressions"].as_array_mut() {
        e.retain(|e| e["lineageTag"] != tag);
    }
    let read = [&rest["tables"], &rest["expressions"]];
    if !read.iter().any(|v| v.to_string().contains(name)) {
        schema["model"]["expressions"] = rest["expressions"].take();
    }
}

/// What the card adds to the page's height.
const NOTE_HEIGHT: u32 = 52;

/// What the card on the first page says of the rows.
const NO_DATA: &str = "NO DATA: this file came without rows";
const SOME_EMPTY: &str = "SAMPLE DATA: made up, and some tables are empty";
const ALL_MADE_UP: &str = "SAMPLE DATA: these figures are made up";
const SOME_MADE_UP: &str = "SAMPLE DATA: some made up, some a part of the real rows";
const THINNED: &str = "SAMPLE DATA: a part of the rows, so totals are too low";
const AS_IT_WAS: &str = "Data as it was when this file was made";
const NOTES: &[&str] = &[
    NO_DATA,
    SOME_EMPTY,
    ALL_MADE_UP,
    SOME_MADE_UP,
    THINNED,
    AS_IT_WAS,
];

/// Takes out the note that a template opened in charted has from the last time, whatever
/// else has been put there since. Gives its table's name, and what it said.
fn unmark(model: &mut Model, queries: &mut Vec<Query>) -> Option<(String, Option<&'static str>)> {
    let id = |what: &str| crate::ids::stable_id(&format!("pbit/{what}"));
    for p in &mut model.report.pages {
        let before = p.visuals.len();
        p.visuals.retain(|v| v.id != id("card"));
        if p.visuals.len() < before {
            p.settings.height = p.settings.height.saturating_sub(NOTE_HEIGHT);
        }
    }
    let at = model.tables.iter().position(|t| t.id == id("about"))?;
    let t = model.tables.remove(at);
    queries.retain(|q| q.no_load || q.table != t.source);
    let said = |n: &&&str| t.measures.iter().any(|m| m.expression.contains(**n));
    Some((t.name, NOTES.iter().find(said).copied()))
}

/// Puts a card on the first page that says whose rows the report shows. Gives the name of
/// the table it reads.
fn mark(
    model: &mut Model,
    queries: &mut Vec<Query>,
    note: &str,
    data: Option<&String>,
    had: Option<(String, Option<&'static str>)>,
    work: &Work,
) -> Result<Option<String>, CoreError> {
    if model.report.pages.is_empty() {
        return Ok(None);
    }
    let id = |what: &str| crate::ids::stable_id(&format!("pbit/{what}"));
    let source = "charted_about_the_data";
    let (table, measure) = (id("about"), id("note"));
    let name = had.map_or_else(|| free("About the data", work), |h| h.0);
    let chosen = data.map_or(m_string(SAMPLE_DATA), |d| m_ident(d));
    // A column in `type table [...]` has `text`, not `type text`: Power BI refused the whole
    // file for it ("Token ',' expected").
    let m = format!(
        "let\n    Source = #table(type table [Data = text], {{{{{chosen}}}}})\nin\n    Source"
    );
    queries.push(kept("about", &name, source, m, None));
    let quoted = name.replace('\'', "''");
    let made = json!({
        "id": table, "name": name, "source": source, "hidden": true,
        "columns": [{
            "id": id("about/data"), "name": "Data", "dataType": DataType::String, "hidden": true,
            "summarizeBy": Summarize::None, "kind": { "kind": "data", "sourceColumn": "Data" },
        }],
        "measures": [{
            "id": measure, "name": "Data note",
            "expression": format!("IF ( SELECTEDVALUE ( '{quoted}'[Data] ) = \"{REAL_SOURCE}\", \"Real data\", \"{note}\" )"),
        }],
    });
    let made: Table = serde_json::from_value(made)
        .map_err(|e| CoreError::Invalid(format!("couldn't add {name}: {e}")))?;
    let Some(page) = model.report.pages.first_mut() else {
        return Ok(None);
    };
    model.tables.push(made);
    let z = page.visuals.iter().map(|v| v.position.z).max().unwrap_or(0) + 1000;
    page.visuals.push(Visual {
        id: id("card"),
        visual_type: "card".into(),
        position: Position {
            x: 16.0,
            y: f64::from(page.settings.height),
            width: f64::from(page.settings.width) - 32.0,
            height: 44.0,
            z,
        },
        roles: [(
            "values".to_string(),
            vec![Projection {
                field: FieldRef::Measure { table, measure },
                aggregation: None,
                display_name: None,
            }],
        )]
        .into(),
        filters: vec![],
        sort: None,
        objects: serde_json::from_value(json!({
            "callout": { "fontSize": 16 }, "label": { "show": false }, "title": { "show": false },
        }))
        .unwrap_or_default(),
        selection: None,
        drill: vec![],
        hidden: false,
    });
    page.settings.height += NOTE_HEIGHT;
    Ok(Some(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_written_into_m_are_seen() {
        for m in [
            "let Source = Table.FromRows(Json.Document(Binary.Decompress(Binary.FromText(\"i45W\")))) in Source",
            "#table(type table [Name = text, Day = date], {{\"Ann\", #date(2024, 1, 2)}})",
            "#table({\"A, B\", \"C\"}, { {1, 2} })",
            "Table.FromRecords( {[Name = \"Ann\"]})",
            "Table.FromColumns({{\"Ann\"}, {1}})",
            "Table.FromRows(\n    {{1, 2}}, {\"A\", \"B\"})",
            "Table.FromList({\"Ann\"})",
        ] {
            assert!(has_rows_in_m(m), "{m}");
        }
        for m in [
            "Table.FromList(Source, Splitter.SplitByNothing(), type table [Date = date])",
            "Table.FromRecords(Json.Document(File.Contents(\"a.json\")))",
            "#table(type table [Name = text], {})",
            "#table({\"A\", \"B\"}, rows)",
            "Table.TransformColumnTypes(Source, {{\"A\", type text}})",
            "Sql.Database(Server, Database){[Schema=\"dbo\", Item=\"T\"]}[Data]",
        ] {
            assert!(!has_rows_in_m(m), "{m}");
        }
    }

    /// The last look finds rows wherever they are in the finished model.
    #[test]
    fn nothing_with_rows_gets_past_the_last_look() {
        let columns = [("Name".to_string(), DataType::String)];
        let ann = [vec![Some("Ann".to_string())]];
        let typed = charted_compiler::steps::table_m(&columns, &ann);
        let query = |rows: Vec<Vec<Option<String>>>| {
            let source = Source::Table {
                columns: columns.to_vec(),
                rows,
            };
            serde_json::to_string(&Query {
                source,
                ..kept("", "q", "q", String::new(), None)
            })
            .unwrap()
        };
        let model = |m: &str, note: &str, shared: &str| {
            let lines: Vec<&str> = m.split('\n').collect();
            json!({ "model": {
                "tables": [{ "name": "People", "annotations": [{ "name": "chartedQuery", "value": note }],
                    "partitions": [{ "name": "p", "source": { "type": "m", "expression": lines } }] }],
                "expressions": [{ "name": "Shared", "expression": shared }],
            } })
        };
        let look = |v: &Value, made_up: bool, agreed: &[&str]| {
            let people = "People".to_string();
            let made: BTreeSet<&String> = made_up.then_some(&people).into_iter().collect();
            rows_left(v, &made, &agreed.iter().map(|a| a.to_string()).collect())
        };
        let own = |rows: &[Vec<Option<String>>], real: &str| {
            template_m(&columns, rows, Some(real), "Data")
        };
        let clean = "Sql.Database(Server, Database)";
        // The sample of a table that isn't known to be made up; and of one that is.
        assert_eq!(
            look(&model(&own(&ann, clean), "", ""), false, &[]),
            ["People"]
        );
        assert!(look(&model(&own(&ann, clean), "", ""), true, &[]).is_empty());
        assert!(look(&model(&own(&ann, clean), "", ""), false, &["People"]).is_empty());
        assert!(look(&model(&own(&[], clean), "", ""), false, &[]).is_empty());
        // Real rows behind a made-up or an empty sample.
        assert_eq!(
            look(&model(&own(&ann, &typed), "", ""), true, &[]),
            ["People"]
        );
        assert_eq!(
            look(&model(&own(&[], &typed), "", ""), false, &[]),
            ["People"]
        );
        // In a query of its own, and in charted's note on one.
        assert_eq!(look(&model(&typed, "", ""), true, &[]), ["People"]);
        assert_eq!(look(&model(clean, "", &typed), true, &[]), ["Shared"]);
        assert_eq!(
            look(&model(clean, &query(ann.to_vec()), ""), true, &[]),
            ["People"]
        );
        assert!(look(&model(clean, &query(vec![]), ""), true, &[]).is_empty());
    }

    #[test]
    fn a_sample_keeps_every_kind_of_row_however_the_rows_repeat() {
        let db = charted_engine::Database::open(None, &Default::default()).unwrap();
        for (period, of) in [(6, 6), (7, 14), (12, 9), (30, 30), (6, 1)] {
            let from = format!(
                "(SELECT i AS rowid, i % {period} AS kind FROM range(30000) r(i)) WHERE {}",
                spread(of)
            );
            let n = db
                .query_u64(&format!("SELECT count(*) FROM {from}"))
                .unwrap();
            let share = 30_000 / of;
            assert!(n.abs_diff(share) <= share / 20 + 1, "{period}, {of}: {n}");
            let least = db
                .query_u64(&format!(
                    "SELECT min(n) FROM (SELECT count(*) AS n FROM {from} GROUP BY kind)"
                ))
                .unwrap();
            let kinds = db
                .query_u64(&format!("SELECT count(DISTINCT kind) FROM {from}"))
                .unwrap();
            assert_eq!(kinds, period, "{period}, {of}");
            assert!(least >= share / period / 2, "{period}, {of}: {least}");
        }
    }
}
