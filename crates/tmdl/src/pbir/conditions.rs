//! charted's filters, slicer choices and bookmark states as Power BI's query expressions,
//! in the shapes its own files have. What Power BI can't say the same way gives None: the
//! annotations keep it, and the export report tells of it (`check`).
use super::*;

/// Where a filter is. Power BI has Top N on visuals only.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum On {
    Visual,
    /// A page or the whole report.
    Page,
}

/// The tables a definition reads, each with the alias its expressions know it by.
#[derive(Default)]
struct From(Vec<(String, String)>);

impl From {
    fn alias(&mut self, entity: &str) -> String {
        if let Some((a, _)) = self.0.iter().find(|(_, e)| e == entity) {
            return a.clone();
        }
        let a = match self.0.len() {
            0 => "t".to_string(),
            n => format!("t{n}"),
        };
        self.0.push((a.clone(), entity.to_string()));
        a
    }

    /// An expression that names tables, with their aliases instead.
    fn sourced(&mut self, v: &Value) -> Value {
        match v {
            Value::Object(o) => {
                let entity = o.get("SourceRef").and_then(|s| s.get("Entity"));
                if let Some(e) = entity.and_then(Value::as_str) {
                    return json!({ "SourceRef": { "Source": self.alias(e) } });
                }
                let each = o.iter().map(|(k, v)| (k.clone(), self.sourced(v)));
                Value::Object(each.collect())
            }
            Value::Array(a) => a.iter().map(|v| self.sourced(v)).collect(),
            v => v.clone(),
        }
    }

    fn json(&self) -> Vec<Value> {
        let each = |(a, e): &(String, String)| json!({ "Name": a, "Entity": e, "Type": 0 });
        self.0.iter().map(each).collect()
    }
}

/// The field a filter is on: a column of its table, or a measure or a total.
fn left(model: &Model, p: &Projection, from: &mut From) -> Option<Value> {
    if let (FieldRef::Column { table, column }, None) = (&p.field, p.aggregation) {
        let t = model.table(table)?;
        let name = &t.column(column)?.name;
        let source = json!({ "SourceRef": { "Source": from.alias(&t.name) } });
        return Some(json!({ "Column": { "Expression": source, "Property": name } }));
    }
    Some(from.sourced(&field_expr(model, p)?.0))
}

fn literal(model: &Model, p: &Projection, v: &Option<String>) -> Value {
    let column = matches!(p.field, FieldRef::Column { .. }) && p.aggregation.is_none();
    match v {
        Some(n) if !column && n.trim().parse::<f64>().is_ok_and(f64::is_finite) => {
            json!({ "Literal": { "Value": format!("{}D", n.trim()) } })
        }
        v => literal_for(model, p, v),
    }
}

fn not(c: Value) -> Value {
    json!({ "Not": { "Expression": c } })
}

fn term(model: &Model, p: &Projection, c: &Condition, left: &Value) -> Option<Value> {
    let compare = |kind: u8, v: &Option<String>| json!({ "Comparison": { "ComparisonKind": kind, "Left": left, "Right": literal(model, p, v) } });
    let text = |how: &str| json!({ how: { "Left": left, "Right": literal(model, p, &c.value) } });
    if !matches!(c.op, FilterOp::IsBlank | FilterOp::IsNotBlank) {
        c.value.as_ref()?;
    }
    Some(match c.op {
        FilterOp::Equals => compare(0, &c.value),
        FilterOp::NotEquals => not(compare(0, &c.value)),
        FilterOp::Greater => compare(1, &c.value),
        FilterOp::GreaterOrEqual => compare(2, &c.value),
        FilterOp::Less => compare(3, &c.value),
        FilterOp::LessOrEqual => compare(4, &c.value),
        FilterOp::Between => {
            c.value2.as_ref()?;
            json!({ "And": { "Left": compare(2, &c.value), "Right": compare(4, &c.value2) } })
        }
        FilterOp::Contains => text("Contains"),
        FilterOp::NotContains => not(text("Contains")),
        FilterOp::StartsWith => text("StartsWith"),
        // Power BI's filters have no such condition.
        FilterOp::EndsWith => return None,
        FilterOp::IsBlank => compare(0, &None),
        FilterOp::IsNotBlank => not(compare(0, &None)),
    })
}

/// The field a filter is on, as Power BI gets it: a total stays one on a visual, where a
/// condition compares each of its groups' totals. Without a condition it is the column.
pub(super) fn filtered(f: &ReportFilter, on: On) -> Projection {
    let total = on == On::Visual && f.is_active();
    Projection {
        aggregation: f.field.aggregation.filter(|_| total),
        ..f.field.clone()
    }
}

/// A filter's type and definition. None when it says nothing, or nothing Power BI has.
pub(super) fn definition(
    model: &Model,
    p: &Projection,
    kind: &FilterKind,
    on: On,
) -> Option<(&'static str, Value)> {
    let mut from = From::default();
    let field = left(model, p, &mut from)?;
    let (ty, condition) = match kind {
        FilterKind::All => return None,
        FilterKind::Basic { values, exclude } => {
            if p.aggregation.is_some() || matches!(p.field, FieldRef::Measure { .. }) {
                return None;
            }
            let rows: Vec<Value> = values
                .iter()
                .map(|v| json!([literal(model, p, v)]))
                .collect();
            let c = json!({ "In": { "Expressions": [field], "Values": rows } });
            ("Categorical", if *exclude { not(c) } else { c })
        }
        FilterKind::Advanced { conditions, or } => {
            let terms: Option<Vec<Value>> = (conditions.iter())
                .map(|c| term(model, p, c, &field))
                .collect();
            let how = if *or { "Or" } else { "And" };
            let c = terms?
                .into_iter()
                .reduce(|a, b| json!({ how: { "Left": a, "Right": b } }))?;
            ("Advanced", c)
        }
        FilterKind::TopN { count, bottom, by } => {
            if on != On::Visual {
                return None;
            }
            let mut inner = From::default();
            let select = left(model, p, &mut inner)?;
            let order = inner.sourced(&field_expr(model, by)?.0);
            let query = json!({
                "Version": 2,
                "From": inner.json(),
                "Select": [{ (select.as_object()?.keys().next()?): select.as_object()?.values().next()?, "Name": "field" }],
                "OrderBy": [{ "Direction": if *bottom { 1 } else { 2 }, "Expression": order }],
                "Top": count,
            });
            let c = json!({ "In": { "Expressions": [field], "Table": { "SourceRef": { "Source": "subquery" } } } });
            let mut sources = vec![
                json!({ "Name": "subquery", "Expression": { "Subquery": { "Query": query } }, "Type": 2 }),
            ];
            sources.extend(from.json());
            let def = json!({ "Version": 2, "From": sources, "Where": [{ "Condition": c }] });
            return Some(("TopN", def));
        }
        FilterKind::RelativeDate {
            period,
            count,
            unit,
        } => {
            // Only this one is known from a file of Power BI's.
            if *period != RelativePeriod::Last {
                return None;
            }
            let unit = match unit {
                DateUnit::Days => 0,
                DateUnit::Weeks => 1,
                DateUnit::Months => 2,
                DateUnit::Years => 3,
            };
            let add = |to: Value, n: i64, unit: u8| json!({ "DateAdd": { "Expression": to, "Amount": n, "TimeUnit": unit } });
            let day = |of: Value| json!({ "DateSpan": { "Expression": of, "TimeUnit": 0 } });
            let tomorrow = add(json!({ "Now": {} }), 1, 0);
            let first = add(tomorrow, -i64::from((*count).max(1)), unit);
            let c = json!({ "Between": { "Expression": field, "LowerBound": day(first), "UpperBound": day(json!({ "Now": {} })) } });
            ("RelativeDate", c)
        }
    };
    let def = json!({ "Version": 2, "From": from.json(), "Where": [{ "Condition": condition }] });
    Some((ty, def))
}

/// The type of a filter that has nothing to say, or nothing Power BI has. Every filter in
/// its own files has one, the fields of a drill-through page's too.
pub(super) fn untold(kind: &FilterKind, p: &Projection) -> &'static str {
    let column = matches!(p.field, FieldRef::Column { .. }) && p.aggregation.is_none();
    match kind {
        FilterKind::RelativeDate { .. } => "RelativeDate",
        FilterKind::Advanced { .. } => "Advanced",
        _ if column => "Categorical",
        _ => "Advanced",
    }
}

/// The field a slicer slices by.
pub(super) fn sliced(v: &Visual) -> Option<&Projection> {
    v.roles.values().flatten().next()
}

/// A slicer's choice, as its object `general` has it.
pub(super) fn choice(model: &Model, v: &Visual, chosen: Option<&FilterKind>) -> Option<Value> {
    let kind = chosen.filter(|_| v.is_slicer())?;
    let (_, def) = definition(model, sliced(v)?, kind, On::Page)?;
    Some(json!({ "filter": def }))
}

/// Writes a slicer's choice into its objects.
pub(super) fn write_choice(model: &Model, v: &Visual, visual: &mut Value) {
    let Some(filter) = choice(model, v, v.selection.as_ref()) else {
        return;
    };
    add(visual, "general", "filter", filter);
    if let Some(FilterKind::RelativeDate { count, unit, .. }) = &v.selection {
        let unit = match unit {
            DateUnit::Days => "Days",
            DateUnit::Weeks => "Weeks",
            DateUnit::Months => "Months",
            DateUnit::Years => "Years",
        };
        let n = json!({ "expr": { "Literal": { "Value": format!("{}D", (*count).max(1)) } } });
        add(
            visual,
            "data",
            "relativeRange",
            json!({ "expr": text_literal("Last") }),
        );
        add(visual, "data", "relativeDuration", n);
        add(
            visual,
            "data",
            "relativePeriod",
            json!({ "expr": text_literal(unit) }),
        );
    }
}

/// Puts a property into an object's entry for the visual as it is.
fn add(visual: &mut Value, object: &str, name: &str, v: Value) {
    if !visual["objects"].is_object() {
        visual["objects"] = json!({});
    }
    let list = &mut visual["objects"][object];
    if !list.is_array() {
        *list = json!([]);
    }
    let Some(list) = list.as_array_mut() else {
        return;
    };
    let i = list.iter().position(|e| e.get("selector").is_none());
    let i = i.unwrap_or_else(|| {
        list.push(json!({ "properties": {} }));
        list.len() - 1
    });
    list[i]["properties"][name] = v;
}

/// The filters a bookmark holds, by name, as its state has them.
fn state(model: &Model, list: &[ReportFilter], on: On) -> Option<Value> {
    let mut by_name = serde_json::Map::new();
    for f in list {
        let plain = Projection {
            aggregation: None,
            ..f.field.clone()
        };
        let Some((expression, _, _)) = field_expr(model, &plain) else {
            continue;
        };
        let name = short(&f.id);
        let mut c = json!({ "name": name, "type": untold(&f.filter, &plain), "expression": expression, "howCreated": 1 });
        if let Some((ty, def)) = definition(model, &plain, &f.filter, on) {
            c["type"] = json!(ty);
            c["filter"] = def;
        }
        by_name.insert(name, c);
    }
    (!by_name.is_empty()).then(|| json!({ "byName": by_name }))
}

/// What a bookmark shows: its page with the filters, slicer choices and sorting it keeps.
pub(super) fn bookmark_state(model: &Model, b: &Bookmark) -> Value {
    let page = model.report.pages.iter().find(|p| p.id == b.page);
    let mut visuals = serde_json::Map::new();
    for v in page.into_iter().flat_map(|p| &p.visuals) {
        let Some(s) = b.visuals.get(&v.id) else {
            continue;
        };
        let mut single = json!({ "visualType": power_bi_type(&v.visual_type), "objects": {} });
        if let Some(filter) = choice(model, v, s.selection.as_ref()) {
            single["objects"] =
                json!({ "merge": { "general": [{ "properties": { "filter": filter } }] } });
        }
        if let Some((sort, field)) = s.sort.as_ref().and_then(|s| {
            let p = v.roles.get(&s.role)?.get(s.index)?;
            Some((s, field_expr(model, p)?.0))
        }) {
            single["orderBy"] =
                json!([{ "Direction": if sort.descending { 2 } else { 1 }, "Expression": field }]);
        }
        let mut c = json!({ "singleVisual": single });
        if let Some(f) = state(model, &s.filters, On::Visual) {
            c["filters"] = f;
        }
        visuals.insert(short(&v.id), c);
    }
    let mut section = json!({ "visualContainers": visuals });
    if let Some(f) = state(model, &b.page_filters, On::Page) {
        section["filters"] = f;
    }
    let mut out = json!({
        "version": "1.3",
        "activeSection": short(&b.page),
        "sections": { short(&b.page): section },
    });
    if let Some(f) = state(model, &b.report_filters, On::Page) {
        out["filters"] = f;
    }
    out
}
