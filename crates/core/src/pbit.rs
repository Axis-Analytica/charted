//! **An experiment:** a project as one `.pbit` template, which Power BI Desktop opens with
//! rows to draw the report from at once, and a choice between those and the real source.
//! Power BI Desktop opened six of them in December 2026, with their sample rows. The real
//! source hasn't been tried there, so only the command line offers it.
//!
//! The model and the report go through the same code as a Power BI project
//! (`charted_tmdl::pbip`), with each table's query changed to one that holds its rows.

use charted_compiler::steps::{PowerBiParts, Query, Source, m_ident, m_string};
use charted_model::*;
use charted_tmdl::mquery::{REAL_SOURCE, SAMPLE_DATA, template_m};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

use crate::madeup::{Origin, is_made_up, origin};
use crate::session::{CoreError, Session};

/// Rows a template holds, about, in all of its tables.
pub const MAX_ROWS: u64 = 10_000;
/// Tables up to this many rows are whole, while they leave half of the room to others.
const WHOLE: u64 = 1_000;
/// The folder a template says the data files are in: this computer's own is nobody's
/// business who gets the file.
const FOLDER: &str = "C:\\Data\\";

/// What a template holds of a table.
#[derive(Debug, Clone, PartialEq)]
pub struct TableRows {
    pub table: String,
    pub kept: u64,
    pub all: u64,
    /// Whether all of the rows are made up (*Start from a schema*). Any others are real.
    pub made_up: bool,
    /// Whether the template can read the rows where they come from.
    pub source: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PbitOptions {
    /// Rows that aren't made up may go into the file. Without it, a project that has any
    /// gives no file: a template is made to be handed to others.
    pub real_rows: bool,
}

/// Whether every row a query gives comes from made-up ones. One real source among them, or
/// a table typed in, is enough for a no.
fn all_made_up(q: &Query, queries: &[Query]) -> bool {
    let read = q.sources_read(queries);
    read.iter().any(|s| is_made_up(s))
        && read
            .iter()
            .all(|s| is_made_up(s) || matches!(s, Source::Calendar { .. }))
}

/// Whether a query's own text has rows in it, which any export takes along.
fn has_rows(q: &Query) -> bool {
    match &q.source {
        Source::Table { rows, .. } => !rows.is_empty(),
        // As Power BI writes a typed-in table.
        Source::PowerQuery { m, partitions, .. } => (partitions.iter().map(|p| &p.m))
            .chain([m])
            .any(|m| m.contains("Binary.FromText")),
        _ => false,
    }
}

/// Real rows a template would hold: each table or query with how many.
fn real_rows(told: &[TableRows], session: &Session) -> Vec<String> {
    let p = &session.project;
    let mut out: Vec<String> = (told.iter())
        .filter(|t| !t.made_up && t.kept > 0)
        .map(|t| format!("{} ({} of {} rows)", t.table, t.kept, t.all))
        .collect();
    let named = |q: &Query| {
        let mut tables = p
            .model
            .tables
            .iter()
            .filter(|t| !q.no_load && t.source == q.table);
        tables.next().map_or(q.name.clone(), |t| t.name.clone())
    };
    for q in p.queries.iter().filter(|q| has_rows(q)) {
        let name = named(q);
        if !told.iter().any(|t| t.table == name) {
            out.push(format!("{name} (typed in)"));
        }
    }
    out
}

/// Which rows of each table, by its name in the database: a condition, or all.
fn sample(session: &Session, tables: &[&Table]) -> Result<BTreeMap<Id, (String, u64)>, CoreError> {
    let db = session.database();
    let model = &session.project.model;
    let ident = charted_engine::sql::ident;
    let mut all = BTreeMap::new();
    for t in tables {
        let n = db.query_u64(&format!("SELECT count(*) FROM {}", ident(&t.source)))?;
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
fn free(name: &str, session: &Session) -> String {
    let p = &session.project;
    let taken = |n: &str| {
        let mut names =
            (p.queries.iter().map(|q| &q.name)).chain(p.model.tables.iter().map(|t| &t.name));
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

/// Writes the template, and says what it holds of each table. Refuses, and writes
/// nothing, when it would hold real rows that [`PbitOptions::real_rows`] doesn't allow.
pub fn export(
    session: &Session,
    file: &Path,
    options: &PbitOptions,
) -> Result<Vec<TableRows>, CoreError> {
    let project = &session.project;
    let mut model = project.model.clone();
    let mut queries = project.queries.clone();
    let names = charted_tmdl::exported_names(&project.model, &project.queries);
    let named: Vec<Query> = (project.queries.iter())
        .map(|q| Query {
            name: (names.iter().find(|(_, id)| *id == q.id))
                .map_or(q.name.clone(), |(n, _)| n.to_string()),
            ..q.clone()
        })
        .collect();
    // Tables a query fills. A calendar needs no rows: its M makes them.
    let query_of = |t: &Table| {
        (named.iter()).find(|q| {
            !q.no_load && q.table == t.source && !matches!(q.source, Source::Calendar { .. })
        })
    };
    let filled: Vec<&Table> = (project.model.tables.iter())
        .filter(|t| t.calculated.is_none() && t.calculation_group.is_none())
        // The note of a template that was opened in charted is written anew.
        .filter(|t| t.id != crate::ids::stable_id("pbit/about"))
        .filter(|t| query_of(t).is_some() && t.columns.iter().any(|c| physical(c).is_some()))
        .collect();
    let rows = sample(session, &filled)?;
    let [data, server, database] = ["Data", "Server", "Database"].map(|n| free(n, session));
    let mut told = Vec::new();
    // Where made-up rows are read, the real source is the table they stand for, with the
    // query's own steps after it.
    let mut server_asked = false;
    let mut database_is: Vec<Option<String>> = Vec::new();
    let mut sourced = named.clone();
    for (q, own) in sourced.iter_mut().zip(&mut queries) {
        if is_made_up(&q.source) {
            server_asked = true;
            let mut tables = project.model.tables.iter();
            let t = tables.find(|t| !q.no_load && t.source == q.table);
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
    for t in &filled {
        let Some(q) = query_of(t) else { continue };
        let columns: Vec<(String, DataType)> = (t.columns.iter())
            .filter_map(|c| Some((physical(c)?.to_string(), c.data_type)))
            .collect();
        let (which, all) = &rows[&t.id];
        let ident = charted_engine::sql::ident;
        let texts: Vec<String> = (columns.iter())
            .map(|(c, _)| format!("CAST({} AS VARCHAR)", ident(c)))
            .collect();
        let filter = if which.is_empty() { "" } else { " WHERE " };
        let sql = format!(
            "SELECT [{}] AS r FROM {}{filter}{which} ORDER BY rowid",
            texts.join(", "),
            ident(&t.source)
        );
        let held: Vec<Vec<Option<String>>> = (session.database().json_rows(&sql, None)?.iter())
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter_map(|mut v| serde_json::from_value(v["r"].take()).ok())
            .collect();
        let made_up = all_made_up(q, &named);
        let real = match &q.source {
            // The database's table can have more columns than the schema named.
            s if is_made_up(s) && q.steps.is_empty() => {
                let list: Vec<String> = columns.iter().map(|(c, _)| m_string(c)).collect();
                let m = from_server(Some(t), q, &server, &database);
                Some(format!("Table.SelectColumns({m}, {{{}}})", list.join(", ")))
            }
            // Typed in: the rows are the source.
            Source::Table { .. } if q.steps.is_empty() => None,
            Source::PowerQuery { partitions, .. } if !partitions.is_empty() => continue,
            _ => {
                let q = sourced.iter().find(|x| x.id == q.id).unwrap_or(q);
                Some(charted_tmdl::m_query(q, Some(t), &sourced))
            }
        };
        told.push(TableRows {
            table: t.name.clone(),
            kept: held.len() as u64,
            all: *all,
            made_up,
            source: real.is_some(),
        });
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
    let real = real_rows(&told, session);
    if !real.is_empty() && !options.real_rows {
        return Err(CoreError::RealRows(real));
    }
    let choice = told.iter().any(|t| t.source);
    let mut about = "This report comes with the rows it was made with.".to_string();
    if choice {
        about = format!(
            "Choose {SAMPLE_DATA} to see the report at once. Choose {REAL_SOURCE} to load your own."
        );
        if !real.is_empty() {
            about.push_str(" The sample holds rows of real data.");
        }
        let list = format!("{{{}, {}}}", m_string(SAMPLE_DATA), m_string(REAL_SOURCE));
        let m = format!(
            "{} meta [IsParameterQuery=true, List={list}, DefaultValue={0}, Type=\"Text\", IsParameterQueryRequired=true]",
            m_string(SAMPLE_DATA)
        );
        queries.push(kept("data", &data, "", m, Some(&about)));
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
    if choice || thinned || made_up {
        let note = match (made_up, thinned) {
            (true, _) if real.is_empty() => "SAMPLE DATA: these figures are made up",
            (true, _) => "SAMPLE DATA: some made up, some a part of the real rows",
            (_, true) => "SAMPLE DATA: a part of the rows, so totals are too low",
            _ => "Data as it was when this file was made",
        };
        mark(
            &mut model,
            &mut queries,
            note,
            choice.then_some(&data),
            session,
        )?;
    }
    let files = charted_tmdl::pbip_in(
        &project.manifest.name,
        &model,
        &queries,
        FOLDER,
        None,
        &crate::shown::seen(session),
    );
    let mut schema =
        charted_tmdl::tmsl::database(&files, &project.manifest.name).map_err(CoreError::Invalid)?;
    unasked(&mut schema);
    let report = (files.iter())
        .filter_map(|f| {
            let (_, path) = f.0.split_once(".Report/")?;
            let inside = path.starts_with("definition/") || path.starts_with("StaticResources/");
            inside.then(|| (path, charted_tmdl::file_bytes(f)))
        })
        .collect();
    let template = charted_pbix::template::Template {
        schema: &schema,
        report,
        about: &about,
    };
    let io =
        |e: std::io::Error| CoreError::Invalid(format!("couldn't write {}: {e}", file.display()));
    let bytes =
        charted_pbix::template::write(std::io::Cursor::new(Vec::new()), &template).map_err(io)?;
    crate::atomic::write(file, &bytes.into_inner()).map_err(io)?;
    Ok(told)
}

/// Takes out the parameter for the folder of the data files when nothing reads one: Power
/// BI would ask for it on opening.
fn unasked(schema: &mut serde_json::Value) {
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

/// Puts a card on the first page that says whose rows the report shows.
fn mark(
    model: &mut Model,
    queries: &mut Vec<Query>,
    note: &str,
    data: Option<&String>,
    session: &Session,
) -> Result<(), CoreError> {
    if model.report.pages.is_empty() {
        return Ok(());
    }
    let id = |what: &str| crate::ids::stable_id(&format!("pbit/{what}"));
    let source = "charted_about_the_data";
    let (table, measure) = (id("about"), id("note"));
    // A template that was opened in charted has them from the last time.
    let had = model.tables.iter().position(|t| t.id == table);
    let name = match had.map(|i| model.tables.remove(i)) {
        Some(t) => {
            queries.retain(|q| q.table != t.source);
            t.name
        }
        None => free("About the data", session),
    };
    for p in &mut model.report.pages {
        let before = p.visuals.len();
        p.visuals.retain(|v| v.id != id("card"));
        if p.visuals.len() < before {
            p.settings.height = p.settings.height.saturating_sub(NOTE_HEIGHT);
        }
    }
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
        return Ok(());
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::spread;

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
