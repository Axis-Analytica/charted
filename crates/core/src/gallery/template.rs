//! A sample as a template: its measures, formats and page, on the tables of a schema that
//! somebody edited or brought along.
//!
//! Everything goes by name. What the schema has under the sample's names is found;
//! a measure stays when everything it reads is there; a visual stays in its place in any
//! case, with the fields that are left, so the page keeps its layout and shows what still
//! has to be filled. [`check`] says beforehand which that will be.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use charted_engine::sql;
use charted_model::*;
use charted_schema::Schema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

use super::For;
use super::draft::LATEST;
use crate::madeup;
use crate::session::{CoreError, Session};

/// What a template keeps of its sample on a schema.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TemplateFit {
    /// The visuals on its page that show data.
    pub visuals: usize,
    /// Those that keep every field, sorting and filter.
    pub whole: usize,
    /// The sample's columns that the schema doesn't have, as `Table[Column]`.
    pub missing: Vec<String>,
    /// The measures that are left out because they read one of those.
    pub measures: Vec<String>,
}

/// The sample's tables as `CREATE TABLE` statements, to start from and to edit.
pub fn schema_text(id: &str) -> Result<String, CoreError> {
    if let Some(idea) = super::ideas::idea(id) {
        return Ok(idea.schema_text());
    }
    let model = super::model(id, For::Template)?;
    let quoted = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
    let mut out = String::new();
    for t in &model.tables {
        let columns: Vec<String> = (t.columns.iter())
            .map(|c| {
                let ty = match c.data_type {
                    DataType::Int64 => "INTEGER",
                    DataType::Double | DataType::Decimal => "DECIMAL(12,2)",
                    DataType::Boolean => "BOOLEAN",
                    DataType::Date => "DATE",
                    DataType::DateTime | DataType::DateTimeTz => "TIMESTAMP",
                    _ => "VARCHAR(80)",
                };
                let key = if c.is_key { " PRIMARY KEY" } else { "" };
                let to = (model.relationships.iter())
                    .find(|r| r.from_table == t.id && r.from_column == c.id)
                    .and_then(|r| {
                        let to = model.table(&r.to_table)?;
                        Some((to, to.column(&r.to_column)?))
                    })
                    .map(|(t, c)| format!(" REFERENCES {} ({})", quoted(&t.name), quoted(&c.name)));
                format!("  {} {ty}{key}{}", quoted(&c.name), to.unwrap_or_default())
            })
            .collect();
        out.push_str(&format!(
            "CREATE TABLE {} (\n{}\n);\n",
            quoted(&t.name),
            columns.join(",\n")
        ));
    }
    Ok(out)
}

/// What the sample would keep on this schema.
pub fn check(id: &str, schema: &Schema) -> Result<TemplateFit, CoreError> {
    let sample = super::model(id, For::Template)?;
    let bare = crate::madeup::model(schema);
    Ok(fit(&sample, &bare).2)
}

/// Creates a project called `name` under `parent`: the schema's tables with made-up rows,
/// and the sample's measures and page on them. Nothing stays behind when it can't be made.
pub fn create(
    parent: &Path,
    name: &str,
    id: &str,
    schema: &Schema,
    state_dir: &Path,
) -> Result<PathBuf, CoreError> {
    let sample = super::model(id, For::Template)?;
    let dir = crate::madeup::create(parent, name, schema, state_dir)?;
    let made = Session::open(&dir).and_then(|mut s| {
        let (changes, pages, _) = fit(&sample, &s.project.model);
        let blank: Vec<Id> = (s.project.model.report.pages.iter())
            .map(|p| p.id.clone())
            .collect();
        const LABEL: &str = "Use a sample as a template";
        s.commit(LABEL, changes)?;
        let pages: Vec<Page> = pages.into_iter().map(|p| chosen(&s, p)).collect();
        let pages = (pages.into_iter())
            .map(|page| Change::AddPage { page, index: None })
            .chain(blank.into_iter().map(|page| Change::RemovePage { page }));
        s.commit(LABEL, pages.collect())?;
        s.save()
    });
    if let Err(e) = made {
        // The folder is one we just made.
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(dir)
}

/// A page's filters and slicer choices with values the data has: the sample's year is
/// not a year of the made-up rows, and would leave the page empty. The latest that is over
/// is taken, as a whole year can't be compared with a part of one; [`LATEST`] is the latest.
fn chosen(s: &Session, mut page: Page) -> Page {
    let model = &s.project.model;
    let settle = |field: &Projection, kind: &mut FilterKind| {
        let FilterKind::Basic { values, exclude } = kind else {
            return;
        };
        let FieldRef::Column { table, column } = &field.field else {
            return;
        };
        let place = model
            .table(table)
            .and_then(|t| Some((t, t.column(column)?)));
        let latest = place.and_then(|(t, c)| {
            let (from, column) = (sql::ident(&t.source), sql::ident(&c.name));
            let known: Vec<String> = values.iter().flatten().map(|v| sql::string(v)).collect();
            let has = format!(
                "SELECT count(*) FROM {from} WHERE CAST({column} AS VARCHAR) IN ({})",
                known.join(", ")
            );
            // The sample's year can be one of the calendar's by chance, half over or without
            // a year before it.
            let year = t.is_date_table && c.name.eq_ignore_ascii_case("year");
            if known.is_empty() || !year && s.database().query_u64(&has).ok()? > 0 {
                return None;
            }
            let latest = |but: &str| {
                let sql = format!("SELECT CAST(max({column}) AS VARCHAR) FROM {from}{but}");
                s.database().query_text(&sql).ok().flatten()
            };
            let day = (t.columns.iter())
                .find(|c| t.is_date_table && c.data_type == DataType::Date)
                .filter(|_| !values.contains(&Some(LATEST.into())));
            let over = day.and_then(|day| {
                let (day, last) = (sql::ident(&day.name), sql::string(&madeup::last_day()));
                latest(&format!(
                    " WHERE {column} NOT IN (SELECT {column} FROM {from} WHERE {day} > {last} AND {column} IS NOT NULL)"
                ))
            });
            over.or_else(|| latest(""))
        });
        if let Some(v) = latest {
            *values = vec![Some(v)];
            *exclude = false;
        }
    };
    for f in &mut page.settings.filters {
        settle(&f.field, &mut f.filter);
    }
    for v in &mut page.visuals {
        let field = v.roles.get("field").and_then(|r| r.first()).cloned();
        if let (Some(field), Some(choice)) = (field, v.selection.as_mut()) {
            settle(&field, choice);
        }
        for f in &mut v.filters {
            settle(&f.field, &mut f.filter);
        }
    }
    page
}

/// Millions suit the sample's numbers; those of other tables can be of any size.
fn any_size(objects: &mut Map<String, Value>) {
    let mut fit = |of: &mut Value| {
        if let Value::Object(of) = of
            && of.remove("displayUnits").is_some()
        {
            of.remove("decimals");
        }
    };
    for (name, of) in objects.iter_mut() {
        match of {
            Value::Object(columns) if name == "columnFormats" => {
                columns.values_mut().for_each(&mut fit);
            }
            _ => fit(of),
        }
    }
}

/// Where the sample's tables and columns are in the other model: ids to ids.
struct Places<'a> {
    sample: &'a Model,
    tables: HashMap<Id, Id>,
    columns: HashMap<(Id, Id), Id>,
    /// Measures by the sample's id (which they keep), with their new home.
    measures: HashMap<Id, Id>,
}

impl Places<'_> {
    fn projection(&self, p: &Projection) -> Option<Projection> {
        let field = match &p.field {
            FieldRef::Column { table, column } => FieldRef::Column {
                table: self.tables.get(table)?.clone(),
                column: self.columns.get(&(table.clone(), column.clone()))?.clone(),
            },
            FieldRef::Measure { measure, .. } => FieldRef::Measure {
                table: self.measures.get(measure)?.clone(),
                measure: measure.clone(),
            },
        };
        Some(Projection { field, ..p.clone() })
    }

    fn filters(&self, list: &[ReportFilter]) -> Vec<ReportFilter> {
        let filter = |f: &ReportFilter| {
            let filter = match &f.filter {
                FilterKind::TopN { count, bottom, by } => FilterKind::TopN {
                    count: *count,
                    bottom: *bottom,
                    by: self.projection(by)?,
                },
                other => other.clone(),
            };
            Some(ReportFilter {
                id: f.id.clone(),
                field: self.projection(&f.field)?,
                filter,
            })
        };
        list.iter().filter_map(filter).collect()
    }

    /// The visual with the fields that are there, and whether that is all of them.
    fn visual(&self, v: &Visual) -> (Visual, bool) {
        let mut out = v.clone();
        let mut whole = true;
        let mut keys: HashMap<String, String> = HashMap::new();
        for (role, fields) in &v.roles {
            let kept: Vec<Projection> = (fields.iter())
                .filter_map(|p| {
                    let now = self.projection(p)?;
                    keys.insert(key(p), key(&now));
                    Some(now)
                })
                .collect();
            if kept.len() < fields.len() {
                whole = false;
                // What it was sorted by may be another field now.
                if v.sort.as_ref().is_some_and(|s| s.role == *role) {
                    out.sort = None;
                }
            }
            if kept.is_empty() {
                out.roles.remove(role);
            } else {
                out.roles.insert(role.clone(), kept);
            }
        }
        any_size(&mut out.objects);
        out.filters = self.filters(&v.filters);
        whole &= out.filters.len() == v.filters.len();
        // Colours, widths and rules are kept by field; those of a value (`=North`) stay.
        for object in ["columnFormats", "conditionalFormatting", "pointColors"] {
            if let Some(Value::Object(of)) = out.objects.get_mut(object) {
                let kept: Map<String, Value> = (std::mem::take(of).into_iter())
                    .filter_map(|(k, v)| match keys.get(&k) {
                        Some(now) => Some((now.clone(), v)),
                        None => k.starts_with('=').then_some((k, v)),
                    })
                    .collect();
                *of = kept;
            }
        }
        if out.roles.is_empty() {
            out.selection = None;
        }
        (out, whole)
    }
}

/// The key a field's formatting is kept under (the UI's `cfKey`). The samples' fields
/// have no aggregation of their own.
fn key(p: &Projection) -> String {
    match &p.field {
        FieldRef::Column { table, column } => format!("c:{table}:{column}|"),
        FieldRef::Measure { table, measure } => format!("m:{table}:{measure}|"),
    }
}

/// What puts the sample on the other model: changes to its tables, the pages, and what
/// fitted.
fn fit(sample: &Model, on: &Model) -> (Vec<Change>, Vec<Page>, TemplateFit) {
    let mut changes = Vec::new();
    let mut found = TemplateFit::default();
    let mut places = Places {
        sample,
        tables: HashMap::new(),
        columns: HashMap::new(),
        measures: HashMap::new(),
    };
    // The model as it will be, to try the measures on.
    let mut next = on.clone();
    for t in &sample.tables {
        let there = on.table_by_name(&t.name);
        if let Some(there) = there {
            places.tables.insert(t.id.clone(), there.id.clone());
        }
        for c in &t.columns {
            let column = there.and_then(|x| {
                x.columns
                    .iter()
                    .find(|x| x.name.eq_ignore_ascii_case(&c.name))
            });
            match column {
                Some(x) => {
                    let place = (t.id.clone(), c.id.clone());
                    places.columns.insert(place, x.id.clone());
                }
                None => found.missing.push(format!("{}[{}]", t.name, c.name)),
            }
        }
    }
    for t in &sample.tables {
        let Some(table) = places.tables.get(&t.id) else {
            continue;
        };
        if t.is_date_table
            && let Some(now) = next.table_mut(table)
            && now.columns.iter().any(|c| c.data_type == DataType::Date)
        {
            now.is_date_table = true;
            changes.push(Change::SetDateTable {
                table: table.clone(),
                is_date_table: true,
            });
        }
        for c in &t.columns {
            let Some(column) = places.columns.get(&(t.id.clone(), c.id.clone())) else {
                continue;
            };
            let type_now = on.table(table).and_then(|t| t.column(column));
            let same = type_now.is_some_and(|x| {
                x.data_type == c.data_type || x.data_type.is_numeric() && c.data_type.is_numeric()
            });
            if !same {
                continue;
            }
            let sort = (c.sort_by.as_ref())
                .and_then(|by| places.columns.get(&(t.id.clone(), by.clone())).cloned());
            for property in [
                ColumnProperty::Description(c.description.clone()),
                ColumnProperty::FormatString(c.format_string.clone()),
                ColumnProperty::SummarizeBy(c.summarize_by),
                ColumnProperty::Hidden(c.hidden),
                ColumnProperty::SortBy(sort),
            ] {
                changes.push(Change::SetColumn {
                    table: table.clone(),
                    column: column.clone(),
                    property,
                });
            }
        }
    }
    // A measure can read another, so they are all put in first; then those that don't work
    // go, until the rest do.
    for t in &places.sample.tables {
        let home = places
            .tables
            .get(&t.id)
            .or(on.tables.first().map(|t| &t.id));
        let Some(home) = home.and_then(|id| next.table_mut(id)) else {
            continue;
        };
        for m in &t.measures {
            let taken = |c: &Column| c.name.eq_ignore_ascii_case(&m.name);
            if home.columns.iter().any(taken) {
                continue;
            }
            home.measures.push(m.clone());
        }
    }
    loop {
        let wrong: Vec<Id> = (next.tables.iter().flat_map(|t| &t.measures))
            .filter(|m| !charted_dax::check_model_measure(&next, m).1.is_empty())
            .map(|m| m.id.clone())
            .collect();
        if wrong.is_empty() {
            break;
        }
        for t in &mut next.tables {
            t.measures.retain(|m| !wrong.contains(&m.id));
        }
    }
    for t in &next.tables {
        for m in &t.measures {
            places.measures.insert(m.id.clone(), t.id.clone());
            changes.push(Change::AddMeasure {
                table: t.id.clone(),
                measure: m.clone(),
                index: None,
            });
        }
    }
    let all = sample.tables.iter().flat_map(|t| &t.measures);
    found.measures = all
        .filter(|m| !places.measures.contains_key(&m.id))
        .map(|m| m.name.clone())
        .collect();
    let mut pages = Vec::new();
    for p in sample.report.pages.iter().filter(|p| !p.visuals.is_empty()) {
        let mut page = p.clone();
        page.settings.filters = places.filters(&p.settings.filters);
        page.visuals = (p.visuals.iter())
            .map(|v| {
                let (now, whole) = places.visual(v);
                if !v.roles.is_empty() {
                    found.visuals += 1;
                    found.whole += usize::from(whole);
                }
                now
            })
            .collect();
        pages.push(page);
    }
    (changes, pages, found)
}
