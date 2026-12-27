//! Formatting said for one field or one value: the colour of a series or a point, and a
//! table's columns: their width, text and conditional formatting.
//!
//! In Power BI such a setting is an entry of an object with a selector: `metadata` names a
//! field by its `queryRef`, `data` a value by comparing its column. charted keeps them in
//! an object of its own by key: a field's (`m:table:measure|`, as the UI's `cfKey` has it),
//! or `=` and the value.
use super::format::{ALIGN_CELLS, Kind, PLACES, UNITS};
use super::look::Look;
use super::*;
use std::collections::HashSet;

/// Most of these taken for one visual, and the longest value.
const MAX_KEYS: usize = 500;
const MAX_VALUE: usize = 500;

/// What was read: each setting with its place in charted's objects, and the entries it
/// came from (object, index, property).
#[derive(Default)]
pub(super) struct Found {
    pub settings: Vec<(Vec<String>, Value)>,
    from: HashSet<(String, usize, String)>,
}

impl Found {
    pub(super) fn has(&self, object: &str, entry: usize, name: &str) -> bool {
        self.from
            .contains(&(object.to_string(), entry, name.to_string()))
    }

    fn add(&mut self, path: Vec<String>, v: Value, from: (&str, usize, &str)) {
        if self.settings.len() < MAX_KEYS {
            self.settings.push((path, v));
            self.from
                .insert((from.0.to_string(), from.1, from.2.to_string()));
        }
    }

    pub(super) fn json(&self) -> Value {
        json!(self.settings)
    }
}

/// A field of the visual: its `queryRef`, Power BI's role, and charted's projection.
struct Field {
    reference: String,
    role: String,
    is: Projection,
}

fn fields(model: &Model, vis: &Value) -> Vec<Field> {
    let state = vis
        .pointer("/query/queryState")
        .and_then(Value::as_object)
        .into_iter()
        .flatten();
    let mut out = Vec::new();
    for (role, s) in state {
        let list = s.get("projections").and_then(Value::as_array);
        for p in list.into_iter().flatten() {
            let field = p.get("field");
            let is = field.and_then(|f| projection(model, f, &BTreeMap::new()));
            if let (Some(is), Some(r)) = (is, p.get("queryRef").and_then(Value::as_str)) {
                out.push(Field {
                    reference: r.to_string(),
                    role: role.clone(),
                    is,
                });
            }
        }
    }
    out
}

/// A field's key, as the UI's `cfKey` has it.
fn key_of(p: &Projection) -> String {
    let agg = json!(p.aggregation);
    let agg = agg.as_str().unwrap_or("");
    match &p.field {
        FieldRef::Column { table, column } => format!("c:{table}:{column}|{agg}"),
        FieldRef::Measure { table, measure } => format!("m:{table}:{measure}|{agg}"),
    }
}

/// The role whose values have a colour each, as charted draws them.
fn colored<'a>(ours: &str, all: &'a [Field]) -> Option<&'a str> {
    let has = |r: &'static str| all.iter().any(|f| f.role == r).then_some(r);
    match ours {
        "pieChart" | "donutChart" | "funnel" => has("Category"),
        "scatterChart" => has("Series"),
        "treemap" => has("Group"),
        _ => has("Series").or(has("Category")),
    }
}

/// Visuals with a colour by series or point.
fn has_points(ours: &str) -> bool {
    matches!(
        ours,
        "pieChart" | "donutChart" | "funnel" | "scatterChart" | "treemap"
    ) || (ours != "waterfallChart" && super::format::AXES.contains(&ours))
}

/// The field a selector is for, when it is for one and nothing else.
fn selected<'a>(entry: &Value, all: &'a [Field]) -> Option<&'a Field> {
    let s = entry.get("selector")?.as_object()?;
    let plain = s
        .iter()
        .all(|(k, v)| k == "metadata" || (k == "id" && v == "default"));
    let r = s.get("metadata").filter(|_| plain)?.as_str()?;
    all.iter().find(|f| f.reference == r)
}

/// The one value a selector is for, of a field in `role`.
fn value<'a>(model: &Model, entry: &Value, role: &str, all: &'a [Field]) -> Option<String> {
    let s = entry.get("selector")?.as_object()?;
    let data = s.get("data").filter(|_| s.len() == 1)?.as_array()?;
    let [one] = data.as_slice() else { return None };
    let c = one.pointer("/scopeId/Comparison")?;
    if c.get("ComparisonKind").and_then(Value::as_u64) != Some(0) {
        return None;
    }
    let p = projection(model, c.get("Left")?, &BTreeMap::new())?;
    let of: &'a Field = all
        .iter()
        .find(|f| f.role == role && f.is.field == p.field)?;
    let text = literal_text(c.get("Right")?)??;
    (of.is.aggregation.is_none() && text.len() <= MAX_VALUE).then(|| format!("={text}"))
}

pub(super) const POINTS: &str = "pointColors";

/// Reads them.
pub(super) fn read(model: &Model, vis: &Value, ours: &str, look: &Look) -> Found {
    let mut found = Found::default();
    let all = fields(model, vis);
    let entries = |object: &str| {
        let list = vis.get("objects").and_then(|o| o.get(object));
        let list = list.and_then(Value::as_array).into_iter().flatten();
        list.enumerate()
    };
    if has_points(ours) {
        let role = colored(ours, &all);
        for (i, e) in entries("dataPoint") {
            let color = e.pointer("/properties/fill").and_then(|c| look.color(c));
            let key = selected(e, &all)
                .map(|f| key_of(&f.is))
                .or_else(|| value(model, e, role?, &all));
            if let (Some(c), Some(k)) = (color, key) {
                found.add(vec![POINTS.into(), k], json!(c), ("dataPoint", i, "fill"));
            }
        }
    }
    if is_table(ours) {
        for (object, theirs, name, kind) in COLUMNS {
            for (i, e) in entries(object) {
                let v = e.get("properties").and_then(|p| p.get(theirs));
                let v = v.and_then(|v| kind.read(v, look));
                if let (Some(v), Some(f)) = (v, selected(e, &all)) {
                    let path = vec![COLUMN.into(), key_of(&f.is), (*name).into()];
                    found.add(path, v, (object, i, theirs));
                }
            }
        }
        for (theirs, kind) in CELLS {
            for (i, e) in entries("values") {
                let color = e.pointer(&format!("/properties/{theirs}/solid/color/expr"));
                let (Some(x), Some(f)) = (color, of_cells(e, &all)) else {
                    continue;
                };
                if let Some(rule) = cell_rule(model, x, &f.is, look) {
                    let path = vec![RULES.into(), key_of(&f.is), (*kind).into()];
                    found.add(path, rule, ("values", i, theirs));
                }
            }
        }
        for (i, e) in entries("columnFormatting") {
            let bars = e.pointer("/properties/dataBars");
            if let (Some(b), Some(f)) = (bars, selected(e, &all))
                && let Some(rule) = read_bars(b, look)
            {
                let path = vec![RULES.into(), key_of(&f.is), "dataBars".into()];
                found.add(path, rule, ("columnFormatting", i, "dataBars"));
            }
        }
    }
    found
}

/// Most reference labels taken for one card.
const MAX_LABELS: usize = 40;

/// How the new card's reference labels look, when they all look the same.
const LABELS: &[(&str, &str, &str, Kind)] = &[
    (
        "referenceLabelValue",
        "valueDisplayUnits",
        "displayUnits",
        UNITS,
    ),
    (
        "referenceLabelValue",
        "valueFontSize",
        "fontSize",
        Kind::Size,
    ),
    (
        "referenceLabelValue",
        "valueFontColor",
        "color",
        Kind::Color,
    ),
    (
        "referenceLabelValue",
        "valueFontFamily",
        "fontFamily",
        Kind::Font,
    ),
];

/// The new card's reference labels: measures shown under a value. charted shares them out
/// evenly, so they come in only when each value has as many.
pub(super) fn reference_labels(
    model: &Model,
    vis: &Value,
    look: &Look,
    found: &mut Found,
) -> Vec<Projection> {
    let all = fields(model, vis);
    let values: Vec<&Field> = all.iter().filter(|f| f.role == "Data").collect();
    let entries = |object: &str| {
        let list = vis.pointer(&format!("/objects/{object}"));
        list.and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
    };
    let of_value = |e: &Value| {
        let r = e.pointer("/selector/metadata")?.as_str()?;
        values.iter().position(|f| f.reference == r)
    };
    if let [_] = values.as_slice() {
        // What is said for the only value is said for the card.
        for (i, e) in entries("value") {
            let units = e.pointer("/properties/labelDisplayUnits");
            let units = units.and_then(|v| UNITS.read(v, look));
            if let (Some(u), Some(0)) = (units, of_value(e)) {
                let path = vec!["callout".into(), "displayUnits".into()];
                found.add(path, u, ("value", i, "labelDisplayUnits"));
            }
        }
    }
    let mut labels: Vec<(usize, u64, usize, Projection)> = Vec::new();
    for (i, e) in entries("referenceLabel").take(MAX_LABELS) {
        let field = e.pointer("/properties/value/expr");
        let field = field.and_then(|x| projection(model, x, &BTreeMap::new()));
        let field = field
            .filter(|p| p.aggregation.is_some() || matches!(p.field, FieldRef::Measure { .. }));
        if let (Some(at), Some(p)) = (of_value(e), field) {
            let order = e.pointer("/selector/order").and_then(Value::as_u64);
            labels.push((at, order.unwrap_or(0), i, p));
        }
    }
    let each = |at: usize| labels.iter().filter(|l| l.0 == at).count();
    if labels.is_empty() || (1..values.len()).any(|at| each(at) != each(0)) {
        return Vec::new();
    }
    labels.sort_by_key(|(at, order, i, _)| (*at, *order, *i));
    for (_, _, i, _) in &labels {
        found
            .from
            .insert(("referenceLabel".into(), *i, "value".into()));
    }
    for (object, theirs, name, kind) in LABELS {
        let said: Vec<(usize, Value)> = entries(object)
            .filter(|(_, e)| of_value(e).is_some())
            .filter_map(|(i, e)| Some((i, kind.read(e.get("properties")?.get(theirs)?, look)?)))
            .collect();
        let Some((_, first)) = said.first() else {
            continue;
        };
        if said.len() >= labels.len() && said.iter().all(|(_, v)| v == first) {
            for (i, v) in &said {
                let path = vec!["reference".into(), (*name).into()];
                found.add(path, v.clone(), (object, *i, theirs));
            }
        }
    }
    labels.into_iter().map(|(_, _, _, p)| p).collect()
}

fn is_table(ours: &str) -> bool {
    matches!(ours, "table" | "matrix")
}

/// charted's objects for a table's columns, and for conditional formatting.
const COLUMN: &str = "columnFormats";
const RULES: &str = "conditionalFormatting";

/// Power BI's object and property for a column, and charted's setting.
const COLUMNS: &[(&str, &str, &str, Kind)] = &[
    ("columnWidth", "value", "width", Kind::Number(0.0, 2000.0)),
    ("columnFormatting", "alignment", "align", ALIGN_CELLS),
    (
        "columnFormatting",
        "labelDisplayUnits",
        "displayUnits",
        UNITS,
    ),
    ("columnFormatting", "labelPrecision", "decimals", PLACES),
    ("columnFormatting", "fontColor", "color", Kind::Color),
    ("columnFormatting", "backColor", "background", Kind::Color),
];

/// Power BI's colours of cells, and charted's kinds of conditional formatting.
const CELLS: &[(&str, &str)] = &[("backColor", "background"), ("fontColor", "fontColor")];

/// Most cases of one rule.
const MAX_CASES: usize = 50;

/// The field whose cells an entry is for: every cell of a column, by a wildcard.
fn of_cells<'a>(entry: &Value, all: &'a [Field]) -> Option<&'a Field> {
    let s = entry.get("selector")?.as_object()?;
    let data = s.get("data")?.as_array()?;
    let every = matches!(data.as_slice(), [one] if one.get("dataViewWildcard").is_some());
    let r = s
        .get("metadata")
        .filter(|_| every && s.len() == 2)?
        .as_str()?;
    all.iter().find(|f| f.reference == r)
}

/// charted's rule, as `conditional.ts` has it.
fn rule(gradient: bool) -> Value {
    json!({
        "mode": if gradient { "gradient" } else { "rules" }, "field": null,
        "min": { "kind": "lowest", "value": 0 }, "max": { "kind": "highest", "value": 0 }, "mid": null,
        "minColor": "#F4F6FA", "midColor": "#F4F6FA", "maxColor": "#118DFF", "rules": [],
    })
}

/// A gradient or cases by number. None for what charted can't say the same way.
fn cell_rule(model: &Model, x: &Value, own: &Projection, look: &Look) -> Option<Value> {
    // The cell's own value, or another field's.
    let based = |e: &Value| -> Option<Value> {
        let p = projection(model, e, &BTreeMap::new())?;
        if p.field == own.field && p.aggregation == own.aggregation {
            return Some(Value::Null);
        }
        let summed = matches!(p.field, FieldRef::Measure { .. }) || p.aggregation.is_some();
        summed.then(|| json!(p))
    };
    if let Some(f) = x.get("FillRule") {
        let mut out = rule(true);
        out["field"] = based(f.get("Input")?)?;
        let g = f.get("FillRule")?;
        let three = g.get("linearGradient3");
        let g = three.or_else(|| g.get("linearGradient2"))?;
        for (at, color) in [
            ("min", "minColor"),
            ("mid", "midColor"),
            ("max", "maxColor"),
        ] {
            if at == "mid" && three.is_none() {
                continue;
            }
            let stop = g.get(at)?;
            let c = stop.get("color")?;
            let c = look
                .color(c)
                .or_else(|| look.color(&json!({ "expr": c })))?;
            out[color] = json!(c);
            match stop.get("value") {
                Some(v) => {
                    let n = number(v)?;
                    out[at] = json!({ "kind": "number", "value": n });
                }
                // charted has no word for the middle of the values.
                None if at == "mid" => return None,
                None => {}
            }
        }
        return Some(out);
    }
    let cases = x.pointer("/Conditional/Cases")?.as_array()?;
    if cases.is_empty() || cases.len() > MAX_CASES {
        return None;
    }
    let mut out = rule(false);
    let mut input: Option<Value> = None;
    let mut lines = Vec::new();
    for case in cases {
        let (mut from, mut to) = (None, None);
        let c = case.get("Condition")?;
        let both = c.get("And");
        let parts = match both {
            Some(a) => vec![a.get("Left")?, a.get("Right")?],
            None => vec![c],
        };
        for p in parts {
            let p = p.get("Comparison")?;
            let field = based(p.get("Left")?)?;
            if *input.get_or_insert_with(|| field.clone()) != field {
                return None;
            }
            let n = number(p.get("Right")?)?;
            match p.get("ComparisonKind")?.as_u64()? {
                0 => (from, to) = (Some(n), Some(above(n))),
                1 => from = Some(above(n)),
                2 => from = Some(n),
                3 => to = Some(n),
                4 => to = Some(above(n)),
                _ => return None,
            }
        }
        let v = case.get("Value")?;
        let color = look.color(&json!({ "solid": { "color": { "expr": v } } }))?;
        lines.push(json!({ "from": from, "to": to, "unit": "number", "color": color }));
    }
    out["field"] = input?;
    out["rules"] = json!(lines);
    Some(out)
}

fn number(v: &Value) -> Option<f64> {
    let expr = v.get("expr").unwrap_or(v);
    let n = literal_text(expr)??.trim().parse::<f64>().ok()?;
    n.is_finite().then_some(n)
}

/// Just above a number: charted's rules start at a number and end before one.
fn above(n: f64) -> f64 {
    n + n.abs().max(1.0) * 1e-9
}

fn read_bars(b: &Value, look: &Look) -> Option<Value> {
    let mut out = rule(true);
    for (theirs, ours) in [("positiveColor", "positive"), ("negativeColor", "negative")] {
        out[ours] = json!(look.color(b.get(theirs)?)?);
    }
    out["barOnly"] = json!(is_on(b.get("hideText")));
    // From right to left is no choice of charted's.
    (!is_on(b.get("reverseDirection"))).then_some(out)
}

fn is_on(v: Option<&Value>) -> bool {
    v.and_then(|v| Kind::Bool.read(v, &Look::default())) == Some(json!(true))
}

/// charted's rule as Power BI's colour of a cell.
fn write_rule(model: &Model, r: &Value, own: &Value) -> Option<Value> {
    let input = match r.get("field") {
        None | Some(Value::Null) => own.clone(),
        Some(f) => field_expr(model, &serde_json::from_value(f.clone()).ok()?)?.0,
    };
    let lit = |n: f64| json!({ "Literal": { "Value": format!("{n}D") } });
    let color = |c: Option<&Value>| Some(text_literal(super::look::hex(c?.as_str()?)?));
    let expr = if r["mode"] == "gradient" {
        let mut stops = json!({});
        for (at, c) in [
            ("min", "minColor"),
            ("mid", "midColor"),
            ("max", "maxColor"),
        ] {
            let b = &r[at];
            if b.is_null() {
                continue;
            }
            stops[at] = json!({ "color": color(r.get(c))? });
            if b["kind"] == "number" {
                stops[at]["value"] = lit(b["value"].as_f64()?);
            } else if at == "mid" {
                return None;
            }
        }
        let name = match stops.get("mid") {
            Some(_) => "linearGradient3",
            None => "linearGradient2",
        };
        // Said in every gradient of Power BI's own files. A blank cell has no colour here.
        stops["nullColoringStrategy"] =
            json!({ "strategy": { "Literal": { "Value": "'noColor'" } } });
        json!({ "FillRule": { "Input": input, "FillRule": { name: stops } } })
    } else {
        let mut cases = Vec::new();
        for l in r.get("rules")?.as_array()? {
            if l["unit"] != "number" {
                return None;
            }
            let is = |kind: u8, n: f64| json!({ "Comparison": { "ComparisonKind": kind, "Left": input, "Right": lit(n) } });
            let from = l["from"].as_f64().map(|n| is(2, n));
            let to = l["to"].as_f64().map(|n| is(3, n));
            let condition = match (from, to) {
                (Some(a), Some(b)) => json!({ "And": { "Left": a, "Right": b } }),
                (a, b) => a.or(b)?,
            };
            cases.push(json!({ "Condition": condition, "Value": color(l.get("color"))? }));
        }
        if cases.is_empty() {
            return None;
        }
        json!({ "Conditional": { "Cases": cases } })
    };
    Some(json!({ "solid": { "color": { "expr": expr } } }))
}

/// What of a table's or a matrix' width its columns can't have in Power BI: 11 pixels round
/// them, and 10 for the bar beside rows that don't all fit. Measured on screen; with a column
/// more than fits, a bar under the table covers its last row. A border takes more
/// ([`drawn::inset`]).
const BESIDE_COLUMNS: f64 = 22.0;
/// Columns this much wider than their visual are meant to be scrolled to, as here.
const SCROLLED: f64 = 1.1;

/// By how much the columns of a visual made here have to be narrower to fit. None when they
/// do, or when it can't be told: some have no width, or a matrix has columns by a field.
fn narrower(v: &Visual, theme: &ReportTheme, all: &[Field]) -> Option<f64> {
    let formats = v.objects.get(COLUMN)?;
    let matrix = v.visual_type == "matrix";
    if !drawn::made_here(&v.id) || (matrix && all.iter().any(|f| f.role == "Columns")) {
        return None;
    }
    // The rows' fields are in one column, the first's.
    let headers = all.iter().filter(|f| f.role == "Rows").take(1);
    let values = all.iter().filter(|f| f.role == "Values");
    let mut sum = 0.0;
    for f in headers.chain(values) {
        sum += formats.get(key_of(&f.is))?.get("width")?.as_f64()?;
    }
    let room = v.position.width - BESIDE_COLUMNS - 2.0 * drawn::inset(v, theme);
    (sum > room && room > 0.0 && sum <= v.position.width * SCROLLED).then_some(room / sum)
}

fn write_columns(
    model: &Model,
    v: &Visual,
    theme: &ReportTheme,
    visual: &mut Value,
    all: &[Field],
) {
    let of = |name: &str| v.objects.get(name).and_then(Value::as_object);
    let by = narrower(v, theme, all);
    for (k, o) in of(COLUMN).into_iter().flatten() {
        let Some(s) = named(all, k) else { continue };
        for object in ["columnWidth", "columnFormatting"] {
            let mut p = serde_json::Map::new();
            for (_, theirs, ours, kind) in COLUMNS.iter().filter(|c| c.0 == object) {
                let own = o.get(*ours);
                let fitted = match (own.and_then(Value::as_f64), by) {
                    (Some(w), Some(by)) if *ours == "width" => Some(json!((w * by).floor())),
                    _ => None,
                };
                if let Some(x) = fitted.as_ref().or(own).and_then(|x| kind.write(x)) {
                    p.insert((*theirs).into(), x);
                }
            }
            if !p.is_empty() {
                push(visual, object, Value::Object(p), s.clone());
            }
        }
    }
    for (k, o) in of(RULES).into_iter().flatten() {
        let Some(f) = all.iter().find(|f| key_of(&f.is) == *k) else {
            continue;
        };
        let Some((own, _, _)) = field_expr(model, &f.is) else {
            continue;
        };
        for (theirs, ours) in CELLS {
            if let Some(x) = o.get(*ours).and_then(|r| write_rule(model, r, &own)) {
                let every = json!([{ "dataViewWildcard": { "matchingOption": 1 } }]);
                let s = json!({ "data": every, "metadata": f.reference });
                push(visual, "values", json!({ *theirs: x }), s);
            }
        }
        if let Some(r) = o.get("dataBars") {
            let color = |name: &str| Kind::Color.write(r.get(name)?);
            if let (Some(up), Some(down)) = (color("positive"), color("negative")) {
                let lit = |b: bool| Kind::Bool.write(&json!(b));
                let bars = json!({
                    "positiveColor": up, "negativeColor": down, "axisColor": Kind::Color.write(&json!("#FFFFFF")),
                    "reverseDirection": lit(false), "hideText": lit(r["barOnly"] == true),
                });
                let s = json!({ "metadata": f.reference });
                push(visual, "columnFormatting", json!({ "dataBars": bars }), s);
            }
        }
    }
}

/// The conditional formatting that isn't written: the field's name, and the kind.
pub(super) fn unwritten(model: &Model, v: &Visual) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let rules = v.objects.get(RULES).and_then(Value::as_object);
    for (key, kinds) in rules
        .into_iter()
        .flatten()
        .filter(|_| is_table(&v.visual_type))
    {
        // Of a field that was taken out, nothing shows here either.
        let mut fields = v.projections().map(|(_, p)| p);
        let Some((own, _, name)) =
            (fields.find(|p| key_of(p) == *key)).and_then(|p| field_expr(model, p))
        else {
            continue;
        };
        for (kind, r) in kinds.as_object().into_iter().flatten() {
            let color = |k: &str| r.get(k).and_then(|c| Kind::Color.write(c)).is_some();
            let written = match kind.as_str() {
                "background" | "fontColor" => write_rule(model, r, &own).is_some(),
                "dataBars" => color("positive") && color("negative"),
                _ => false,
            };
            if !written && !r.is_null() {
                out.push((name.clone(), kind.clone()));
            }
        }
    }
    out
}

/// Writes them into a visual that has its query.
pub(super) fn write(model: &Model, v: &Visual, theme: &ReportTheme, visual: &mut Value) {
    let all = fields(model, visual);
    if is_table(&v.visual_type) {
        write_columns(model, v, theme, visual, &all);
    }
    color_of_line(v, visual, &all);
    if has_points(&v.visual_type)
        && let Some(points) = v.objects.get(POINTS).and_then(Value::as_object)
    {
        let role = colored(&v.visual_type, &all);
        let scope = all.iter().find(|f| Some(f.role.as_str()) == role);
        for (k, c) in points {
            let Some(c) = c.as_str().and_then(super::look::hex) else {
                continue;
            };
            let selector = match k.strip_prefix('=') {
                Some(x) => scope.and_then(|f| {
                    let (left, _, _) = field_expr(model, &f.is)?;
                    let right = literal_for(model, &f.is, &Some(x.to_string()));
                    let is = json!({ "Comparison": { "ComparisonKind": 0, "Left": left, "Right": right } });
                    Some(json!({ "data": [{ "scopeId": is }] }))
                }),
                None => named(&all, k),
            };
            if let Some(s) = selector {
                let fill = json!({ "solid": { "color": { "expr": text_literal(c) } } });
                push(visual, "dataPoint", json!({ "fill": fill }), s);
            }
        }
    }
}

/// The colour of a chart's only line, said for its measure. Power BI doesn't colour a line
/// by a colour said for the whole chart, though it does columns.
fn color_of_line(v: &Visual, visual: &mut Value, all: &[Field]) {
    if !super::format::LINES_ONLY.contains(&v.visual_type.as_str())
        || all.iter().any(|f| f.role == "Series")
    {
        return;
    }
    let mut values = all.iter().filter(|f| f.role == "Y");
    let (Some(f), None) = (values.next(), values.next()) else {
        return;
    };
    let colors = v.objects.get("colors").and_then(|c| c.get("fill"));
    let own = v.objects.get(POINTS).and_then(|p| p.get(key_of(&f.is)));
    if let (Some(fill), None) = (colors.and_then(|c| Kind::Color.write(c)), own) {
        let s = json!({ "metadata": f.reference });
        push(visual, "dataPoint", json!({ "fill": fill }), s);
    }
}

fn named(all: &[Field], key: &str) -> Option<Value> {
    let f = all.iter().find(|f| key_of(&f.is) == key)?;
    Some(json!({ "metadata": f.reference }))
}

fn push(visual: &mut Value, object: &str, properties: Value, selector: Value) {
    if !visual["objects"].is_object() {
        visual["objects"] = json!({});
    }
    let o = &mut visual["objects"][object];
    if !o.is_array() {
        *o = json!([]);
    }
    if let Some(list) = o.as_array_mut() {
        list.push(json!({ "properties": properties, "selector": selector }));
    }
}

/// Puts what was read into charted's objects.
pub(super) fn put(objects: &mut serde_json::Map<String, Value>, found: &Found) {
    for (path, v) in &found.settings {
        set(objects, path, Some(v));
    }
}

/// Takes changes made in Power BI since charted `wrote` them.
pub(super) fn merge(
    objects: &mut serde_json::Map<String, Value>,
    wrote: Option<&Value>,
    now: &Found,
) {
    let before: Vec<(Vec<String>, Value)> = wrote
        .and_then(|w| serde_json::from_value(w.clone()).ok())
        .unwrap_or_default();
    for (path, _) in &before {
        if !now.settings.iter().any(|(p, _)| p == path) {
            set(objects, path, None);
        }
    }
    for s in now.settings.iter().filter(|s| !before.contains(s)) {
        set(objects, &s.0, Some(&s.1));
    }
}

fn set(objects: &mut serde_json::Map<String, Value>, path: &[String], v: Option<&Value>) {
    match (path, v) {
        ([], _) => {}
        ([last], Some(v)) => {
            objects.insert(last.clone(), v.clone());
        }
        ([last], None) => {
            objects.remove(last);
        }
        ([first, rest @ ..], v) => {
            let o = objects.entry(first.clone()).or_insert_with(|| json!({}));
            if let Some(o) = o.as_object_mut() {
                set(o, rest, v);
                if o.is_empty() {
                    objects.remove(first);
                }
            }
        }
    }
}
