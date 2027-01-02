//! Maps. Power BI has four visuals for them, and charted one. The wells and settings are
//! those of the 51 maps in Microsoft's public `powerbi-desktop-samples`, but for the
//! coordinates, which no sample has: public projects put them in `X` and `Y`.

use charted_model::Visual;
use serde_json::{Value, json};

use super::format::{Objects, literal, property_of, set};
use super::look::Look;

/// Whether charted's map colours its places, rather than putting a bubble on each.
pub(super) fn filled(v: &Visual) -> bool {
    let show = v.objects.get("map").and_then(|m| m.get("show"));
    let placed = |r: &str| v.roles.get(r).is_some_and(|p| !p.is_empty());
    v.visual_type == "map"
        && show.and_then(Value::as_str) != Some("bubbles")
        && !(placed("latitude") && placed("longitude"))
}

/// Whether one of Power BI's maps does.
fn theirs_filled(vis: &Value, pbi: &str) -> bool {
    let on = |o: &str| {
        property_of(vis, o, "show")
            .and_then(literal)
            .is_some_and(|s| s.eq_ignore_ascii_case("true"))
    };
    match pbi {
        "filledMap" | "shapeMap" => true,
        "azureMap" => on("filledMap"),
        _ => false,
    }
}

/// The well of charted's map (as Power BI calls it) that one of theirs is. The value of a
/// filled map is in the tooltips, unless it has a size too.
pub(super) fn well<'a>(vis: &Value, pbi: &str, theirs: &'a str) -> &'a str {
    let sized = vis.pointer("/query/queryState/Size").is_some();
    match (pbi, theirs) {
        ("shapeMap", "Value") => "Size",
        ("filledMap" | "azureMap", "Tooltips") if theirs_filled(vis, pbi) && !sized => "Size",
        _ => theirs,
    }
}

/// How the places are shown, and the colours from the lowest value to the highest.
pub(super) fn read(vis: &Value, pbi: &str, look: &Look, objects: &mut Objects) {
    let filled = theirs_filled(vis, pbi);
    let show = if filled { "filled" } else { "bubbles" };
    set(objects, ("map", "show"), json!(show));
    if !filled {
        // One colour for all, unless a rule or the legend gives them theirs.
        let fill = property_of(vis, "dataPoint", "fill").and_then(|f| look.color(f));
        if let Some(hex) = fill {
            set(objects, ("fill", "high"), json!(hex));
        }
        return;
    }
    let entries = vis.pointer("/objects/dataPoint").and_then(Value::as_array);
    // The gradient in use, or the one that was chosen before rules were.
    let stops = entries.into_iter().flatten().find_map(|e| {
        let p = e.get("properties")?;
        let g = p
            .pointer("/fill/solid/color/expr/FillRule/FillRule")
            .or_else(|| p.get("fillRule"))?;
        g.get("linearGradient2")
            .or_else(|| g.get("linearGradient3"))
    });
    for (end, name) in [("min", "low"), ("max", "high")] {
        let color = stops.and_then(|s| s.get(end)?.get("color"));
        let hex = color.and_then(|c| look.color(c).or_else(|| look.color(&json!({ "expr": c }))));
        if let Some(hex) = hex {
            set(objects, ("fill", name), json!(hex));
        }
    }
}

/// Whether [`read`] brings a setting of a map in, for the import report.
pub(super) fn carried(vis: &Value, pbi: &str, entry: &Value, p: (&str, &str)) -> bool {
    match p {
        ("filledMap" | "bubbleLayer", "show") | ("dataPoint", "fillRule") => true,
        // From one colour to another on a filled map, and one colour on bubbles. A colour
        // in between, and those of single places or a legend, aren't.
        ("dataPoint", "fill") => match theirs_filled(vis, pbi) {
            true => entry
                .pointer("/properties/fill/solid/color/expr/FillRule/FillRule/linearGradient2")
                .is_some(),
            false => {
                let fixed = |e: &Value| e.get("Literal").or(e.get("ThemeDataColor")).is_some();
                let color = entry.pointer("/properties/fill/solid/color/expr");
                entry.get("selector").is_none() && color.is_some_and(fixed)
            }
        },
        _ => false,
    }
}

/// Which of the map's layers is on, and the colours of its places.
pub(super) fn write(v: &Visual, value: Option<Value>, visual: &mut Value) {
    let filled = filled(v);
    let on = |b: bool| json!([{ "properties": { "show": { "expr": { "Literal": { "Value": b.to_string() } } } } }]);
    if !visual["objects"].is_object() {
        visual["objects"] = json!({});
    }
    let objects = &mut visual["objects"];
    objects["filledMap"] = on(filled);
    objects["bubbleLayer"] = on(!filled);
    let own = |name: &str| {
        let c = v.objects.get("fill").and_then(|f| f.get(name));
        c.and_then(Value::as_str).and_then(super::look::hex)
    };
    let literal = |c: &str| json!({ "Literal": { "Value": format!("'{c}'") } });
    let (true, Some(input)) = (filled, value) else {
        if let Some(c) = own("high") {
            let fill = json!({ "solid": { "color": { "expr": literal(c) } } });
            objects["dataPoint"] = json!([{ "properties": { "fill": fill } }]);
        }
        return;
    };
    let color = |name: &str, theirs: &str| json!({ "color": literal(own(name).unwrap_or(theirs)) });
    // Without colours of its own, the theme's: Power BI's files say that by these names.
    let stops = json!({
        "min": color("low", "minColor"),
        "max": color("high", "maxColor"),
        "nullColoringStrategy": { "strategy": { "Literal": { "Value": "'noColor'" } } },
    });
    let rule = json!({ "FillRule": { "Input": input, "FillRule": { "linearGradient2": stops } } });
    objects["dataPoint"] = json!([{
        "properties": { "fill": { "solid": { "color": { "expr": rule } } } },
        "selector": { "data": [{ "dataViewWildcard": { "matchingOption": 1 } }] },
    }]);
}
