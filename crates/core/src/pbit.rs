//! **An experiment:** a project as one `.pbit` template, which Power BI Desktop opens with
//! rows to draw the report from at once, and a choice between those and the real source.
//! No Power BI Desktop has opened one of these yet, so only the command line offers it.
//!
//! The model and the report go through the same code as a Power BI project
//! (`charted_tmdl::pbip`), with each table's query changed to one that holds its rows.

use charted_compiler::steps::{PowerBiParts, Query, Source, m_ident, m_string, m_type};
use charted_model::*;
use charted_tmdl::mquery::{REAL_SOURCE, SAMPLE_DATA, template_m};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

use crate::session::{CoreError, Session};

/// Rows a template holds, about, in all of its tables.
pub const MAX_ROWS: u64 = 10_000;
/// Tables up to this many rows are whole, while they leave half of the room to others.
const WHOLE: u64 = 1_000;
/// Where *Start from a schema* keeps the rows it makes up.
const MADE_UP: &str = "data/made-up/";

/// What a template holds of a table.
#[derive(Debug, Clone, PartialEq)]
pub struct TableRows {
    pub table: String,
    pub kept: u64,
    pub all: u64,
    pub made_up: bool,
    /// Whether the template can read the real rows.
    pub real: bool,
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
            // Every so many rows, from the whole of the table.
            true => format!("rowid % {} = 0", all[&t.id].div_ceil(share.max(1)).max(1)),
        };
        out.insert(t.id.clone(), (rows, all[&t.id]));
    }
    Ok(out)
}

/// A column's name in the database, when a query gives it.
fn physical(c: &Column) -> Option<&str> {
    match &c.kind {
        ColumnKind::Data { source_column } => Some(source_column),
        ColumnKind::Calculated { .. } => None,
    }
}

/// Where the database that a schema came from has a table.
fn origin(t: &Table) -> (String, String) {
    let o = t.extras.get("charted").and_then(|c| c.get("origin"));
    let get = |k: &str| Some(o?.get(k)?.as_str()?.to_string());
    let schema = get("schema").unwrap_or_else(|| "dbo".into());
    (schema, get("table").unwrap_or_else(|| t.name.clone()))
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

/// Writes the template, and says what it holds of each table.
pub fn export(session: &Session, file: &Path) -> Result<Vec<TableRows>, CoreError> {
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
        .filter(|t| query_of(t).is_some() && t.columns.iter().any(|c| physical(c).is_some()))
        .collect();
    let rows = sample(session, &filled)?;
    let [data, server, database] = ["Data", "Server", "Database"].map(|n| free(n, session));
    let mut told = Vec::new();
    let mut from_server = false;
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
        let made_up = q.source.path().starts_with(MADE_UP);
        let real = match &q.source {
            _ if made_up => {
                from_server = true;
                let (schema, item) = origin(t);
                let list: Vec<String> = columns.iter().map(|(c, _)| m_string(c)).collect();
                Some(format!(
                    "Table.SelectColumns(Sql.Database({}, {}){{[Schema={}, Item={}]}}[Data], {{{}}})",
                    m_ident(&server),
                    m_ident(&database),
                    m_string(&schema),
                    m_string(&item),
                    list.join(", ")
                ))
            }
            // Typed in: the rows are the source.
            Source::Table { .. } if q.steps.is_empty() => None,
            Source::PowerQuery { partitions, .. } if !partitions.is_empty() => continue,
            _ => Some(charted_tmdl::m_query(q, Some(t), &named)),
        };
        told.push(TableRows {
            table: t.name.clone(),
            kept: held.len() as u64,
            all: *all,
            made_up,
            real: real.is_some(),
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
    let choice = told.iter().any(|t| t.real);
    let mut about = "This report comes with the rows it was made with.".to_string();
    if choice {
        about = format!(
            "Choose {SAMPLE_DATA} to see the report at once. Choose {REAL_SOURCE} to load your own."
        );
        let list = format!("{{{}, {}}}", m_string(SAMPLE_DATA), m_string(REAL_SOURCE));
        let m = format!(
            "{} meta [IsParameterQuery=true, List={list}, DefaultValue={0}, Type=\"Text\", IsParameterQueryRequired=true]",
            m_string(SAMPLE_DATA)
        );
        queries.push(kept("data", &data, "", m, Some(&about)));
    }
    if from_server {
        for (name, what) in [
            (&server, "the SQL Server to read from"),
            (&database, "the database on that server"),
        ] {
            let m =
                "null meta [IsParameterQuery=true, IsParameterQueryRequired=false, Type=\"Text\"]";
            let what = format!("Only for {REAL_SOURCE}: {what}.");
            queries.push(kept(what.as_str(), name, "", m.into(), Some(&what)));
        }
    }
    let thinned = told.iter().any(|t| t.kept < t.all);
    let made_up = told.iter().any(|t| t.made_up);
    if choice || thinned || made_up {
        let note = match (made_up, thinned) {
            (true, _) => "SAMPLE DATA: these figures are made up",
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
    let files = charted_tmdl::pbip(&project.manifest.name, &model, &queries, &project.dir_str());
    let schema =
        charted_tmdl::tmsl::database(&files, &project.manifest.name).map_err(CoreError::Invalid)?;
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
    let name = free("About the data", session);
    let source = "charted_about_the_data";
    let (table, measure) = (id("about"), id("note"));
    let chosen = data.map_or(m_string(SAMPLE_DATA), |d| m_ident(d));
    let m = format!(
        "let\n    Source = #table(type table [Data = {}], {{{{{chosen}}}}})\nin\n    Source",
        m_type(DataType::String)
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
    page.settings.height += 52;
    Ok(())
}
