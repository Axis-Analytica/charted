//! *Show SQL*: the SQL behind a visual or a measure, and the value of the measure and of
//! each of its variables, in the filter context of the visual or of one point of it.
//!
//! The values come from the visual's own query: the same groups, filters, slicers, drill
//! and roles, with the point's row read from the result. The point is never turned into a
//! filter, which would change what ALLSELECTED sees. A variable is evaluated as a measure
//! of its own that returns it (`charted_dax::vars`), added to a copy of the model.
//!
//! Nothing here changes the project.

use charted_compiler::visual::{Compiled, QueryFilter, ValueType, VisualQuery};
use charted_engine::{Connection, sql, text_rows};
use charted_model::{FieldRef, Id, Measure, Model, Position, Projection, Visual};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::session::CoreError;
use crate::visualq::{self, Schema, VisualSqlOptions};

/// How many of a visual's points are listed to choose from.
const POINTS: u32 = 200;
/// The most measures listed for a visual, with those they use.
const MEASURES: usize = 200;

/// A measure as it is being typed, not saved yet.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MeasureDraft {
    pub table: Id,
    /// The measure being edited, or none for a new one.
    pub measure: Option<Id>,
    pub expression: String,
}

/// One point of a visual: a row, a matrix' cell or subtotal, a bar. Its groups and their
/// values as text, as a selection has them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExplainPoint {
    pub fields: Vec<Projection>,
    pub keys: Vec<Option<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExplainRequest {
    /// The visual whose filter context counts; none for that of a card on `page`.
    #[serde(default)]
    pub visual: Option<Id>,
    #[serde(default)]
    pub page: Option<Id>,
    /// The value to explain; none for the draft's measure or the visual's first value.
    #[serde(default)]
    pub value: Option<Projection>,
    #[serde(default)]
    pub draft: Option<MeasureDraft>,
    /// None for the whole visual, without its groups (as its total).
    #[serde(default)]
    pub point: Option<ExplainPoint>,
    /// As for `DataRequest::ReportVisual`.
    #[serde(default)]
    pub filters: Vec<QueryFilter>,
    #[serde(default)]
    pub highlight: Vec<QueryFilter>,
    #[serde(default)]
    pub roles: Vec<Id>,
}

/// A value that can be explained: one the visual shows, or a measure those use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExplainValue {
    pub value: Projection,
    pub name: String,
    /// 0 for the visual's own, 1 for a measure one of them uses, and so on.
    pub depth: u32,
    pub hidden: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum VariableKind {
    /// `value` is its value; none for blank.
    Value,
    /// A table: `value` is how many rows it has.
    Table,
    /// Inside a function (`detail`) that computes it in other contexts, or once per row.
    Inside,
    /// It failed; `detail` says why.
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExplainedVariable {
    pub name: String,
    pub definition: String,
    pub kind: VariableKind,
    pub value: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Explained {
    /// The query the visual runs (none without a visual).
    pub visual_sql: Option<String>,
    /// The query that computes the value alone in the context chosen.
    pub value_sql: Option<String>,
    /// What was explained; none for a visual without values.
    pub value: Option<ExplainValue>,
    /// Its formula, for a measure.
    pub expression: Option<String>,
    /// The value itself, unformatted; none for blank.
    pub result: Option<String>,
    /// Why there is no result.
    pub error: Option<String>,
    pub variables: Vec<ExplainedVariable>,
    /// What can be explained instead.
    pub values: Vec<ExplainValue>,
    /// The visual's groups, and its first points to choose from.
    pub fields: Vec<Projection>,
    pub points: Vec<Vec<Option<String>>>,
    /// There are more points than listed.
    pub more_points: bool,
    /// A calculation item is applied to the value in this context. The variables are
    /// shown without it.
    pub calculation_item: bool,
}

/// A variable's formula ready to run, or what is already known of it.
struct Probe {
    /// Its place among `Plan::variables`.
    at: usize,
    ty: ValueType,
}

/// An explanation resolved against the model, runnable without the `App`.
pub struct Plan {
    known: Explained,
    /// The value's query with the point picked: one text column.
    value: Option<String>,
    probes: Vec<Probe>,
    /// The query that computes every variable: `v0…`, a column each.
    all: Option<(String, String)>,
    points: Option<String>,
}

pub fn plan(model: &Model, schema: &Schema, r: &ExplainRequest) -> Result<Plan, CoreError> {
    let security = crate::roles::strict_security(model, &r.roles)?;
    let mut scratch = model.clone();
    let mut wanted = r.value.clone();
    if let Some(d) = &r.draft {
        wanted = Some(put_draft(&mut scratch, d)?);
    }
    let visual = match &r.visual {
        Some(v) => v.clone(),
        None => put_card(&mut scratch, r.page.as_deref(), wanted.as_ref())?,
    };
    let model = &scratch;
    let (q, _) = visualq::report_visual_query(model, &visual, false, &r.filters)?;
    let base = VisualQuery {
        limit: None,
        keys: true,
        security: security.clone(),
        ..q
    };
    let (_, v) = model.report.visual(&visual).expect("found above");

    let mut known = Explained {
        visual_sql: None,
        value_sql: None,
        value: None,
        expression: None,
        result: None,
        error: None,
        variables: Vec::new(),
        values: explainable(model, &base.values),
        fields: base.groups.clone(),
        points: Vec::new(),
        more_points: false,
        calculation_item: false,
    };
    if r.visual.is_some() {
        known.visual_sql = Some(visualq::report_visual_sql(
            model,
            schema,
            &visual,
            &VisualSqlOptions {
                filters: &r.filters,
                highlight: &r.highlight,
                security: &security,
                ..Default::default()
            },
        )?);
    }

    let points = (!base.groups.is_empty() && !v.is_slicer())
        .then(|| {
            // One more than is listed says whether there are more.
            let mut q = VisualQuery {
                limit: Some(POINTS + 1),
                ..base.clone()
            };
            let applied = crate::calcgroups::apply(model, &mut q);
            let c = visualq::compile(applied.as_ref().unwrap_or(model), schema, &q)?;
            let keys: Vec<String> = (0..q.groups.len()).map(|i| format!("k{i}")).collect();
            Ok::<_, CoreError>(format!("SELECT {} FROM ({}) AS p", keys.join(", "), c.sql))
        })
        .transpose()?;

    // The context: the whole visual, or the groups of the point.
    let (groups, pick) = match &r.point {
        None => (Vec::new(), String::new()),
        Some(p) => {
            let in_visual = |f: &Projection| base.groups.iter().any(|g| g.field == f.field);
            if p.fields.is_empty()
                || p.fields.len() != p.keys.len()
                || !p.fields.iter().all(in_visual)
            {
                return Err(CoreError::Invalid(
                    "the point isn't one of this visual's any more".into(),
                ));
            }
            let is: Vec<String> = p
                .keys
                .iter()
                .enumerate()
                .map(|(i, k)| match k {
                    Some(k) => format!("k{i} = {}", sql::string(k)),
                    None => format!("k{i} IS NULL"),
                })
                .collect();
            let groups = p.fields.iter().map(|f| Projection {
                aggregation: None,
                ..f.clone()
            });
            (groups.collect(), format!(" WHERE {}", is.join(" AND ")))
        }
    };
    let context = VisualQuery {
        groups,
        values: Vec::new(),
        // A sort is of no use to one row, and may be by a value left out here.
        order: Vec::new(),
        ..base.clone()
    };

    let Some(value) = wanted.or_else(|| base.values.first().cloned()) else {
        return Ok(Plan {
            known,
            value: None,
            probes: Vec::new(),
            all: None,
            points,
        });
    };
    known.value = known
        .values
        .iter()
        .find(|x| x.value.field == value.field && x.value.aggregation == value.aggregation)
        .cloned()
        .or_else(|| Some(one(model, &value, 0)));

    let mut q = VisualQuery {
        values: vec![value.clone()],
        ..context.clone()
    };
    let applied = crate::calcgroups::apply(model, &mut q);
    known.calculation_item = applied.is_some();
    let c = visualq::compile(applied.as_ref().unwrap_or(model), schema, &q)?;
    let value_sql = format!(
        "SELECT {} FROM ({}) AS p{pick} LIMIT 1",
        as_text("v0", c.value_types[0]),
        c.sql
    );
    known.value_sql = Some(c.sql);

    let mut probes = Vec::new();
    let mut all = None;
    if let Some((table, m)) = measure_of(model, &value) {
        known.expression = Some(m.expression.clone());
        let compiled = compile_variables(
            model,
            schema,
            &context,
            &table,
            &m.expression,
            &mut known.variables,
            &mut probes,
        )?;
        all = compiled.map(|c| (c.sql, pick.clone()));
    }
    Ok(Plan {
        known,
        value: Some(value_sql),
        probes,
        all,
        points,
    })
}

/// Puts the measure being typed in the model, and says how a visual refers to it.
fn put_draft(model: &mut Model, d: &MeasureDraft) -> Result<Projection, CoreError> {
    let (_, problems) = charted_dax::check_measure(model, &d.expression, Some(&d.table));
    if let Some(p) = problems.first() {
        return Err(CoreError::Invalid(p.message.clone()));
    }
    let t = model
        .tables
        .iter_mut()
        .find(|t| t.id == d.table)
        .ok_or_else(|| CoreError::Invalid("the measure's table doesn't exist".into()))?;
    let id = match d.measure.as_ref().and_then(|m| t.measure_mut(m)) {
        Some(m) => {
            m.expression = d.expression.clone();
            m.id.clone()
        }
        None => {
            t.measures.push(measure("charted-draft", &d.expression));
            "charted-draft".into()
        }
    };
    Ok(refer(&d.table, &id))
}

fn measure(id: &str, expression: &str) -> Measure {
    Measure {
        id: id.into(),
        name: id.into(),
        expression: expression.into(),
        language: Default::default(),
        description: None,
        format_string: None,
        display_folder: None,
        hidden: false,
        extras: Default::default(),
    }
}

fn refer(table: &str, measure: &str) -> Projection {
    Projection {
        field: FieldRef::Measure {
            table: table.into(),
            measure: measure.into(),
        },
        aggregation: None,
        display_name: None,
    }
}

/// Puts a card with the value on the page: its context is the report's and the page's
/// filters and the page's slicers.
fn put_card(
    model: &mut Model,
    page: Option<&str>,
    value: Option<&Projection>,
) -> Result<Id, CoreError> {
    let value = value.ok_or_else(|| CoreError::Invalid("choose a measure".into()))?;
    let pages = &mut model.report.pages;
    let at = pages
        .iter()
        .position(|p| Some(p.id.as_str()) == page)
        .unwrap_or(0);
    let page = pages
        .get_mut(at)
        .ok_or_else(|| CoreError::Invalid("the report has no pages".into()))?;
    let id = "charted-explain";
    page.visuals.push(Visual {
        id: id.into(),
        visual_type: "card".into(),
        position: Position {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            z: 0,
        },
        roles: [("values".to_string(), vec![value.clone()])].into(),
        filters: Vec::new(),
        sort: None,
        objects: Default::default(),
        selection: None,
        drill: Vec::new(),
        hidden: true,
    });
    Ok(id.into())
}

fn measure_of(model: &Model, p: &Projection) -> Option<(Id, Measure)> {
    let FieldRef::Measure { table, measure } = &p.field else {
        return None;
    };
    let t = model.table(table)?;
    let m = t.measures.iter().find(|m| &m.id == measure)?;
    Some((t.id.clone(), m.clone()))
}

fn one(model: &Model, p: &Projection, depth: u32) -> ExplainValue {
    ExplainValue {
        value: p.clone(),
        name: visualq::projection_name(model, p),
        depth,
        hidden: measure_of(model, p).is_some_and(|(_, m)| m.hidden),
    }
}

/// The visual's values, each followed by the measures it uses, once.
fn explainable(model: &Model, values: &[Projection]) -> Vec<ExplainValue> {
    fn add(model: &Model, p: &Projection, depth: u32, out: &mut Vec<ExplainValue>) {
        let known =
            |x: &ExplainValue| x.value.field == p.field && x.value.aggregation == p.aggregation;
        if out.len() >= MEASURES || out.iter().any(known) {
            return;
        }
        out.push(one(model, p, depth));
        let Some((_, m)) = measure_of(model, p) else {
            return;
        };
        let mut used = Vec::new();
        if let (Some(b), _) = charted_dax::check_model_measure(model, &m) {
            charted_dax::bind::measure_refs(&b, &mut used);
        }
        for u in used {
            if let Some(t) = charted_dax::home_of(model, &u) {
                add(model, &refer(t, &u), depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    for p in values {
        add(model, p, 0, &mut out);
    }
    out
}

/// Compiles the measure's variables as values of one query in `context`, and notes in
/// `variables` what each one is.
fn compile_variables(
    model: &Model,
    schema: &Schema,
    context: &VisualQuery,
    table: &str,
    expression: &str,
    variables: &mut Vec<ExplainedVariable>,
    probes: &mut Vec<Probe>,
) -> Result<Option<Compiled>, CoreError> {
    let mut scratch = model.clone();
    let mut q = context.clone();
    for (at, v) in charted_dax::vars::variables(expression)
        .into_iter()
        .enumerate()
    {
        let mut x = ExplainedVariable {
            name: v.name.clone(),
            definition: v.definition,
            kind: VariableKind::Value,
            value: None,
            detail: None,
        };
        if let Some(f) = v.inside {
            x.kind = VariableKind::Inside;
            x.detail = Some(f);
            variables.push(x);
            continue;
        }
        let alone = format!("{}RETURN {}", v.scope, v.name);
        let rows = format!("{}RETURN COUNTROWS ( {} )", v.scope, v.name);
        let binds = |f: &str| {
            let (b, problems) = charted_dax::check_measure(model, f, Some(table));
            (b.is_some() && problems.is_empty(), problems)
        };
        // A table is told by its rows, one that could stand for a value too.
        let (formula, problems) = match binds(&rows) {
            (true, _) => {
                x.kind = VariableKind::Table;
                (rows, Vec::new())
            }
            (false, _) => {
                let (_, problems) = binds(&alone);
                (alone, problems)
            }
        };
        let id = format!("charted-variable-{at}");
        let fail = |x: &mut ExplainedVariable, message: String| {
            x.kind = VariableKind::Error;
            // The compiler knows the variable by its stand-in's name.
            x.detail = Some(message.replace(&format!("[{id}]"), &x.name));
        };
        if let Some(p) = problems.into_iter().next() {
            fail(&mut x, p.message);
        } else {
            if let Some(t) = scratch.tables.iter_mut().find(|t| t.id == table) {
                t.measures.push(measure(&id, &formula));
            }
            let value = refer(table, &id);
            // Alone first, so that one that can't be compiled doesn't fail the others.
            let single = VisualQuery {
                values: vec![value.clone()],
                ..context.clone()
            };
            match visualq::compile(&scratch, schema, &single) {
                Ok(c) => {
                    q.values.push(value);
                    probes.push(Probe {
                        at,
                        ty: c.value_types[0],
                    });
                }
                Err(e) => fail(&mut x, e.to_string()),
            }
        }
        variables.push(x);
    }
    if q.values.is_empty() {
        return Ok(None);
    }
    visualq::compile(&scratch, schema, &q).map(Some)
}

/// A value as text: numbers with up to 15 digits, as DAX writes them.
fn as_text(column: &str, ty: ValueType) -> String {
    match ty {
        ValueType::Number | ValueType::Integer => {
            format!("dax_general_number(CAST({column} AS DOUBLE))")
        }
        ValueType::Bool => format!("upper(CAST({column} AS VARCHAR))"),
        _ => format!("CAST({column} AS VARCHAR)"),
    }
}

impl Plan {
    pub fn run(
        self,
        conn: &Connection,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Explained, CoreError> {
        let mut out = self.known;
        // A failing value or variable is part of the answer; a cancel isn't.
        let ask =
            |sql: &str, columns: usize| -> Result<Result<Vec<Option<String>>, String>, CoreError> {
                match text_rows(conn, sql, columns) {
                    Ok(rows) => Ok(Ok(rows
                        .into_iter()
                        .next()
                        // No such row in the result: every value there is blank.
                        .unwrap_or_else(|| vec![None; columns]))),
                    Err(e) if cancelled() || e.to_string().contains("INTERRUPT") => Err(e.into()),
                    Err(e) => Ok(Err(e.to_string())),
                }
            };
        if let Some(sql) = &self.value {
            match ask(sql, 1)? {
                Ok(row) => out.result = row.into_iter().next().flatten(),
                Err(e) => out.error = Some(e),
            }
        }
        if let Some((sql, pick)) = &self.all {
            let column = |i: usize, p: &Probe| as_text(&format!("v{i}"), p.ty);
            let query = |list: String| format!("SELECT {list} FROM ({sql}) AS p{pick} LIMIT 1");
            let list: Vec<String> = self
                .probes
                .iter()
                .enumerate()
                .map(|(i, p)| column(i, p))
                .collect();
            let set = |all: &mut [ExplainedVariable], p: &Probe, value: Option<String>| {
                let x = &mut all[p.at];
                x.value = match x.kind {
                    // COUNTROWS of no rows is blank.
                    VariableKind::Table => Some(value.unwrap_or_else(|| "0".into())),
                    _ => value,
                };
            };
            match ask(&query(list.join(", ")), list.len())? {
                Ok(row) => {
                    for (p, v) in self.probes.iter().zip(row) {
                        set(&mut out.variables, p, v);
                    }
                }
                // One of them fails: find which, one at a time.
                Err(_) => {
                    for (i, p) in self.probes.iter().enumerate() {
                        match ask(&query(column(i, p)), 1)? {
                            Ok(row) => set(&mut out.variables, p, row.into_iter().next().flatten()),
                            Err(e) => {
                                let x = &mut out.variables[p.at];
                                x.kind = VariableKind::Error;
                                x.detail = Some(e);
                            }
                        }
                    }
                }
            }
        }
        if let Some(sql) = &self.points {
            // The visual shows its own error; there are then no points to choose.
            match text_rows(conn, sql, out.fields.len()) {
                Ok(rows) => out.points = rows,
                Err(e) if cancelled() || e.to_string().contains("INTERRUPT") => {
                    return Err(e.into());
                }
                Err(_) => {}
            }
            out.more_points = out.points.len() > POINTS as usize;
            out.points.truncate(POINTS as usize);
        }
        Ok(out)
    }
}
