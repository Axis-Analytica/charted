//! Analytics lines of charts (constant, average, lowest, highest and trend), as Power BI
//! has them: an entry each, those over a measure's values with the measure in its selector.
use super::*;

/// What becomes of a chart's lines.
#[derive(Default)]
pub(super) struct Lines {
    /// Power BI's object, and its entry.
    pub entries: Vec<(&'static str, Value)>,
    /// charted's settings that Power BI has nothing for on this chart.
    pub lost: Vec<&'static str>,
}

/// Charts whose measures can have lines of their own in Power BI.
const OF_MEASURES: &[&str] = &["columnChart", "barChart", "lineChart", "areaChart"];
/// Bars lie down, and which axis Power BI's constant line is on then isn't known.
const LYING: &[&str] = &["barChart", "stackedBarChart"];

pub(super) fn lines(model: &Model, v: &Visual) -> Lines {
    let mut out = Lines::default();
    let Some(o) = v.objects.get("analytics") else {
        return out;
    };
    let on = |k: &str| o.get(k).and_then(Value::as_bool) == Some(true);
    let yes = |b: bool| json!({ "expr": { "Literal": { "Value": b.to_string() } } });
    let say = |s: &str| json!({ "expr": text_literal(s) });
    let ink = |id: usize| json!({ "solid": { "color": { "expr": { "ThemeDataColor": { "ColorId": id, "Percent": 0 } } } } });
    let labels = o.get("labels").and_then(Value::as_bool) != Some(false);
    let ty = v.visual_type.as_str();
    if on("constant") {
        if LYING.contains(&ty) {
            out.lost.push("constant");
        } else {
            let n = o
                .get("constantValue")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let p = json!({
                "show": yes(true), "displayName": say("Constant line 1"),
                "value": { "expr": { "Literal": { "Value": format!("{n}D") } } },
                "lineColor": ink(1), "style": say("dashed"), "dataLabelShow": yes(labels),
            });
            let e = json!({ "properties": p, "selector": { "id": "1" } });
            out.entries.push(("y1AxisReferenceLine", e));
        }
    }
    let split = v.roles.get("series").is_some_and(|r| !r.is_empty());
    let mut id = 0;
    for (ours, label, function) in [
        ("average", "Average", 1),
        ("min", "Min", 3),
        ("max", "Max", 4),
    ] {
        if !on(ours) {
            continue;
        }
        if split || !OF_MEASURES.contains(&ty) {
            out.lost.push(ours);
            continue;
        }
        for (i, p) in v.roles.get("values").into_iter().flatten().enumerate() {
            let Some((_, reference, _)) = field_expr(model, p) else {
                continue;
            };
            id += 1;
            let value = json!({ "expr": { "Aggregation": { "Expression": { "SelectRef": { "ExpressionName": reference } }, "Function": function } } });
            let p = json!({
                "show": yes(true), "displayName": say(&format!("{label} line {id}")), "value": value,
                "lineColor": ink(i + 2), "style": say("dashed"), "dataLabelShow": yes(labels),
            });
            let s = json!({ "metadata": reference, "id": id.to_string() });
            out.entries
                .push(("referenceLine", json!({ "properties": p, "selector": s })));
        }
    }
    if on("trend") {
        if ty == "lineStackedColumnComboChart" {
            out.lost.push("trends");
        } else if scaled(model, v) {
            let p = json!({ "show": yes(true), "displayName": say("Trend line 1") });
            out.entries.push(("trend", json!({ "properties": p })));
        } else {
            out.lost.push("trend");
        }
    }
    out
}

/// Whether a chart's axis is dates or numbers: Power BI draws a trend over nothing else.
fn scaled(model: &Model, v: &Visual) -> bool {
    let first = v.roles.get("category").and_then(|r| r.first());
    let Some(FieldRef::Column { table, column }) = first.map(|p| &p.field) else {
        return false;
    };
    let c = model.table(table).and_then(|t| t.column(column));
    c.is_some_and(|c| {
        c.data_type.is_temporal()
            || matches!(
                c.data_type,
                DataType::Int64 | DataType::Double | DataType::Decimal
            )
    })
}

/// Writes them into a visual's objects.
pub(super) fn write(model: &Model, v: &Visual, visual: &mut Value) {
    let found = lines(model, v).entries;
    if found.is_empty() {
        return;
    }
    if !visual["objects"].is_object() {
        visual["objects"] = json!({});
    }
    for (object, e) in found {
        let list = &mut visual["objects"][object];
        if !list.is_array() {
            *list = json!([]);
        }
        if let Some(l) = list.as_array_mut() {
            l.push(e);
        }
    }
}
