//! The report as Power BI's enhanced report format (PBIR): a `definition/` folder with
//! the report, its pages and one file per visual, written to Microsoft's published
//! schemas (vendored in `schema/pbir`, checked in tests). Visuals carry their fields by
//! role, position, sort, title and basic filters, so Power BI shows the same report.
//!
//! What PBIR can't say the way charted does (advanced and Top N filters, slicer
//! choices, drill state, bookmarks' states, charted's formatting) travels in
//! annotations, so importing charted's own export brings the report back exactly.
//! Reports from Power BI are read from PBIR or from the older `report.json`; visual
//! types charted doesn't have are listed in the import report.

use charted_model::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

use crate::read::{SkipCode, Skipped};

pub const REPORT_SCHEMA: &str = "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/report/2.1.0/schema.json";
pub const PAGE_SCHEMA: &str = "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/page/2.0.0/schema.json";
pub const PAGES_SCHEMA: &str = "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/pagesMetadata/1.0.0/schema.json";
pub const VISUAL_SCHEMA: &str = "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/visualContainer/2.1.0/schema.json";
pub const VERSION_SCHEMA: &str = "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/versionMetadata/1.0.0/schema.json";
pub const BOOKMARK_SCHEMA: &str = "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/bookmark/1.4.0/schema.json";
pub const BOOKMARKS_SCHEMA: &str = "https://developer.microsoft.com/json-schemas/fabric/item/report/definition/bookmarksMetadata/1.0.0/schema.json";

/// The base theme of a report made in charted: Power BI's own of October 2024. Every Desktop
/// that reads this format has it, and it has none of the borders, padding and smooth lines
/// that came with Fluent 2 in 2026. Only its name is written, as in Microsoft's samples of
/// 2026: Power BI has the file.
const BASE_THEME: &str = "CY24SU10";
/// What reports with that base theme say in this format, a text until schema 3.
const THEME_VERSION: &str = "5.61";

mod changed;
mod check;
mod conditions;
mod drawn;
mod expansion;
mod fields;
mod format;
mod lines;
mod look;
mod maps;
mod parts;
mod seen;
mod text;

pub use check::{ExportLevel, ExportNote, ExportedVisual, check, texts};
use conditions::On;
use look::Look;
pub use seen::{Seen, Shown};
pub use text::plain_text;

/// (charted role, Power BI role) pairs.
type Roles = &'static [(&'static str, &'static str)];

/// charted visual types, their Power BI names and roles.
const TYPES: &[(&str, &str, Roles)] = &[
    ("card", "card", &[("values", "Values")]),
    ("columnChart", "clusteredColumnChart", CARTESIAN),
    ("barChart", "clusteredBarChart", CARTESIAN),
    ("stackedColumnChart", "columnChart", CARTESIAN),
    ("stackedBarChart", "barChart", CARTESIAN),
    ("lineChart", "lineChart", CARTESIAN),
    ("areaChart", "areaChart", CARTESIAN),
    ("stackedAreaChart", "stackedAreaChart", CARTESIAN),
    (
        "hundredPercentStackedAreaChart",
        "hundredPercentStackedAreaChart",
        CARTESIAN,
    ),
    (
        "pieChart",
        "pieChart",
        &[("legend", "Category"), ("values", "Y")],
    ),
    (
        "donutChart",
        "donutChart",
        &[("legend", "Category"), ("values", "Y")],
    ),
    (
        "scatterChart",
        "scatterChart",
        &[
            ("details", "Category"),
            ("legend", "Series"),
            ("x", "X"),
            ("y", "Y"),
            ("size", "Size"),
        ],
    ),
    ("table", "tableEx", &[("columns", "Values")]),
    (
        "matrix",
        "pivotTable",
        &[
            ("rows", "Rows"),
            ("columns", "Columns"),
            ("values", "Values"),
        ],
    ),
    ("slicer", "slicer", &[("field", "Values")]),
    ("textbox", "textbox", &[]),
    ("image", "image", &[]),
    ("shape", "shape", &[]),
    (
        "hundredPercentStackedColumnChart",
        "hundredPercentStackedColumnChart",
        CARTESIAN,
    ),
    (
        "hundredPercentStackedBarChart",
        "hundredPercentStackedBarChart",
        CARTESIAN,
    ),
    (
        "lineClusteredColumnComboChart",
        "lineClusteredColumnComboChart",
        COMBO,
    ),
    (
        "lineStackedColumnComboChart",
        "lineStackedColumnComboChart",
        COMBO,
    ),
    (
        "waterfallChart",
        "waterfallChart",
        &[
            ("category", "Category"),
            ("breakdown", "Breakdown"),
            ("values", "Y"),
        ],
    ),
    (
        "funnel",
        "funnel",
        &[("category", "Category"), ("values", "Y")],
    ),
    (
        "treemap",
        "treemap",
        &[
            ("group", "Group"),
            ("details", "Details"),
            ("values", "Values"),
        ],
    ),
    // The map Microsoft's samples of 2026 have. Coordinates go by the axes' letters.
    (
        "map",
        "azureMap",
        &[
            ("location", "Category"),
            ("latitude", "Y"),
            ("longitude", "X"),
            ("values", "Size"),
        ],
    ),
    (
        "gauge",
        "gauge",
        &[
            ("values", "Y"),
            ("minValue", "MinValue"),
            ("maxValue", "MaxValue"),
            ("targetValue", "TargetValue"),
        ],
    ),
    (
        "kpi",
        "kpi",
        &[
            ("indicator", "Indicator"),
            ("trend", "TrendLine"),
            ("goal", "Goal"),
        ],
    ),
    ("multiRowCard", "multiRowCard", &[("values", "Values")]),
    ("actionButton", "actionButton", &[]),
    ("pageNavigator", "pageNavigator", &[]),
];

/// The roles of 100% stacked charts (and, with `Rows`, small multiples).
const CARTESIAN: Roles = &[
    ("category", "Category"),
    ("series", "Series"),
    ("values", "Y"),
    ("smallMultiples", "Rows"),
];

/// Combo charts: column values (`Y`) and line values (`Y2`).
const COMBO: Roles = &[
    ("category", "Category"),
    ("series", "Series"),
    ("values", "Y"),
    ("lineValues", "Y2"),
];

/// Older or alternative Power BI names that map to the same charted visual.
const ALIASES: &[(&str, &str)] = &[
    ("cardVisual", "multiRowCard"),
    ("table", "table"),
    ("matrix", "matrix"),
    ("basicShape", "shape"),
    ("advancedSlicerVisual", "slicer"),
    ("listSlicer", "slicer"),
    ("map", "map"),
    ("filledMap", "map"),
    ("shapeMap", "map"),
];

/// A visual type's name in Power BI.
fn power_bi_type(ours: &str) -> &str {
    TYPES
        .iter()
        .find(|(t, _, _)| *t == ours)
        .map_or(ours, |(_, p, _)| p)
}

/// The fields a visual type takes, or none for text boxes, pictures, shapes and buttons.
fn roles_of(ours: &str) -> Roles {
    TYPES
        .iter()
        .find(|(t, _, _)| *t == ours)
        .map(|(_, _, r)| *r)
        .unwrap_or(&[])
}

fn table_name(model: &Model, id: &str) -> String {
    model.table(id).map(|t| t.name.clone()).unwrap_or_default()
}

/// A column of an automatic date table, as a part of the date column it is behind: a
/// level of its hierarchy, which is how Desktop has it in a visual, or the column by
/// itself.
fn date_part(model: &Model, table: &str, c: &Column, level: bool) -> Option<DatePart> {
    let (owner, date) = model.auto_date_owner(table)?;
    let source = json!({ "PropertyVariationSource": {
        "Expression": { "SourceRef": { "Entity": owner.name } },
        "Name": VARIATION,
        "Property": date.name,
    } });
    let h = model.table(table)?.hierarchies.first();
    let at = h.and_then(|h| Some((h, h.levels.iter().find(|l| l.column == c.id)?)));
    Some(match at.filter(|_| level) {
        Some((h, l)) => DatePart {
            expr: json!({ "HierarchyLevel": {
                "Expression": { "Hierarchy": { "Expression": source, "Hierarchy": h.name } },
                "Level": l.name,
            } }),
            query_ref: format!(
                "{}.{}.{VARIATION}.{}.{}",
                owner.name, date.name, h.name, l.name
            ),
            native: format!("{} {}", date.name, l.name),
        },
        None => DatePart {
            expr: json!({ "Column": { "Expression": source, "Property": c.name } }),
            query_ref: format!("{}.{}.{VARIATION}.{}", owner.name, date.name, c.name),
            native: format!("{} {}", date.name, c.name),
        },
    })
}

struct DatePart {
    expr: Value,
    query_ref: String,
    native: String,
}

/// The name Desktop gives a date column's link to its automatic date table.
pub(crate) const VARIATION: &str = "Variation";

/// A field as a Power BI query expression, with its query reference.
fn field_expr(model: &Model, p: &Projection) -> Option<(Value, String, String)> {
    let source = |t: &str| json!({ "SourceRef": { "Entity": table_name(model, t) } });
    match &p.field {
        FieldRef::Column { table, column } => {
            let c = model.table(table)?.column(column)?;
            let plain = || {
                let tn = table_name(model, table);
                DatePart {
                    expr: json!({ "Column": { "Expression": source(table), "Property": c.name } }),
                    query_ref: format!("{tn}.{}", c.name),
                    native: c.name.clone(),
                }
            };
            let DatePart {
                expr: col,
                query_ref,
                native,
            } = date_part(model, table, c, p.aggregation.is_none()).unwrap_or_else(plain);
            match p.aggregation {
                None => Some((col, query_ref, native)),
                Some(a) => {
                    let (f, label) = match a {
                        Aggregation::Sum => (0, "Sum"),
                        Aggregation::Average => (1, "Avg"),
                        Aggregation::DistinctCount => (2, "Count"),
                        Aggregation::Min => (3, "Min"),
                        Aggregation::Max => (4, "Max"),
                        Aggregation::Count => (5, "CountNonNull"),
                    };
                    Some((
                        json!({ "Aggregation": { "Expression": col, "Function": f } }),
                        format!("{label}({query_ref})"),
                        format!(
                            "{} of {}",
                            label
                                .replace("CountNonNull", "Count")
                                .replace("Avg", "Average"),
                            native
                        ),
                    ))
                }
            }
        }
        FieldRef::Measure { table, measure } => {
            let t = model.table(table)?;
            let m = t.measures.iter().find(|m| m.id == *measure)?;
            Some((
                json!({ "Measure": { "Expression": source(table), "Property": m.name } }),
                format!("{}.{}", t.name, m.name),
                m.name.clone(),
            ))
        }
    }
}

/// A text literal in a query expression.
fn text_literal(s: &str) -> Value {
    json!({ "Literal": { "Value": format!("'{}'", s.replace('\'', "''")) } })
}

fn literal_for(model: &Model, p: &Projection, v: &Option<String>) -> Value {
    let Some(v) = v else {
        return json!({ "Literal": { "Value": "null" } });
    };
    let ty = match &p.field {
        FieldRef::Column { table, column } => model
            .table(table)
            .and_then(|t| t.column(column))
            .map(|c| c.data_type),
        _ => None,
    };
    match ty {
        Some(DataType::Int64) if v.parse::<i64>().is_ok() => {
            json!({ "Literal": { "Value": format!("{v}L") } })
        }
        Some(DataType::Double | DataType::Decimal) if v.parse::<f64>().is_ok() => {
            json!({ "Literal": { "Value": format!("{v}D") } })
        }
        Some(DataType::Boolean) => json!({ "Literal": { "Value": v.to_lowercase() } }),
        // A date/time's key keeps its time (`2024-01-02 03:04:05`).
        Some(DataType::DateTime) if v.len() > 10 => {
            json!({ "Literal": { "Value": format!("datetime'{}'", v.replacen(' ', "T", 1)) } })
        }
        Some(DataType::Date | DataType::DateTime) if v.get(..10).is_some() => {
            let day = v.get(..10).unwrap_or(v);
            json!({ "Literal": { "Value": format!("datetime'{day}T00:00:00'") } })
        }
        _ => text_literal(v),
    }
}

/// A filter as Power BI's filter container. One it can't say keeps its field only, and
/// filters nothing there; the annotations have it.
fn filter_container(model: &Model, f: &ReportFilter, how: Option<&str>, on: On) -> Option<Value> {
    let plain = conditions::filtered(f, on);
    let (field, _, _) = field_expr(model, &plain)?;
    let mut out = json!({ "name": short(&f.id), "field": field, "type": conditions::untold(&f.filter, &plain) });
    if let Some(h) = how {
        out["howCreated"] = json!(h);
    }
    // Nothing rather than a filter on each row, where Power BI has none on totals.
    let said = plain.aggregation == f.field.aggregation;
    if said && let Some((ty, def)) = conditions::definition(model, &plain, &f.filter, on) {
        out["type"] = json!(ty);
        out["filter"] = def;
    }
    Some(out)
}

/// PBIR names: letters, digits, `_` and `-` (charted's ids are UUIDs).
fn short(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect()
}

fn annotation(name: &str, value: &impl serde::Serialize) -> Value {
    json!({ "name": name, "value": serde_json::to_string(value).unwrap_or_default() })
}

/// The action types of a button, charted's and Power BI's (`visualLink.type`).
const ACTIONS: &[(&str, &str)] = &[
    ("back", "Back"),
    ("bookmark", "Bookmark"),
    ("pageNavigation", "PageNavigation"),
    ("drillthrough", "Drillthrough"),
];

/// A button's action as its `visualLink`, which names bookmarks and pages by their PBIR
/// names. Its icon and text are formatting (`format`).
fn button_json(v: &Visual, visual: &mut Value) {
    let get = |object: &str, name: &str| v.objects.get(object).and_then(|o| o.get(name));
    let text_of =
        |object: &str, name: &str| get(object, name).and_then(Value::as_str).unwrap_or("");
    let kind = get("button", "kind")
        .and_then(Value::as_str)
        .unwrap_or("blank");
    let show = get("action", "show")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let own = get("action", "type")
        .and_then(Value::as_str)
        .unwrap_or("auto");
    let ty = if own == "auto" { kind } else { own };
    let Some((_, theirs)) = ACTIONS.iter().find(|(o, _)| *o == ty) else {
        return;
    };
    let mut link = serde_json::Map::new();
    link.insert(
        "show".into(),
        json!({ "expr": { "Literal": { "Value": show.to_string() } } }),
    );
    link.insert("type".into(), json!({ "expr": text_literal(theirs) }));
    let target = |name: &str| short(text_of("action", name));
    match ty {
        "bookmark" if !target("bookmark").is_empty() => {
            link.insert(
                "bookmark".into(),
                json!({ "expr": text_literal(&target("bookmark")) }),
            );
        }
        "pageNavigation" if !target("page").is_empty() => {
            link.insert(
                "navigationSection".into(),
                json!({ "expr": text_literal(&target("page")) }),
            );
        }
        "drillthrough" if !target("page").is_empty() => {
            link.insert(
                "drillthroughSection".into(),
                json!({ "expr": text_literal(&target("page")) }),
            );
        }
        _ => {}
    }
    let tooltip = text_of("action", "tooltip");
    if !tooltip.is_empty() {
        link.insert("tooltip".into(), json!({ "expr": text_literal(tooltip) }));
    } else if drawn::made_here(&v.id) {
        // Or Power BI shows "Click here to follow", which charted doesn't. There is a
        // `suppressDefaultTooltip` too, and it does nothing.
        link.insert(
            "showDefaultTooltip".into(),
            json!({ "expr": { "Literal": { "Value": "false" } } }),
        );
    }
    if !visual["visualContainerObjects"].is_object() {
        visual["visualContainerObjects"] = json!({});
    }
    visual["visualContainerObjects"]["visualLink"] = json!([{ "properties": link }]);
}

/// The page a visual shows as its tooltip, when one is chosen.
fn tooltip_json(model: &Model, page: &Page, v: &Visual, visual: &mut Value) {
    let Some(chosen) = v.objects.get("tooltip").and_then(|t| t.get("page")) else {
        return;
    };
    let mut link = serde_json::Map::new();
    let mut say = |k: &str, s: &str| link.insert(k.into(), json!({ "expr": text_literal(s) }));
    match chosen.as_str() {
        Some("default") => say("type", "Default"),
        Some(id) => {
            let mut pages = model.report.pages.iter();
            if !pages.any(|p| p.id == id && p.settings.tooltip && p.id != page.id) {
                return;
            }
            say("type", "Canvas");
            say("section", &short(id))
        }
        None => return,
    };
    if !visual["visualContainerObjects"].is_object() {
        visual["visualContainerObjects"] = json!({});
    }
    visual["visualContainerObjects"]["visualTooltip"] = json!([{ "properties": link }]);
}

/// A Power BI button's action as charted's.
fn button_action(vis: &Value, objects: &mut serde_json::Map<String, Value>) {
    let lit = |p: &str| {
        vis.pointer(p)
            .and_then(|x| x.get("expr"))
            .and_then(literal_text)
            .flatten()
    };
    let link = "/visualContainerObjects/visualLink/0/properties";
    let Some(ty) = lit(&format!("{link}/type")) else {
        return;
    };
    let ours = ACTIONS
        .iter()
        .find(|(_, t)| t.eq_ignore_ascii_case(&ty))
        .map(|(o, _)| *o)
        .unwrap_or("none");
    let mut action = serde_json::Map::new();
    action.insert("type".into(), json!(ours));
    if lit(&format!("{link}/show")).as_deref() == Some("false") {
        action.insert("show".into(), json!(false));
    }
    for (theirs, name) in [
        ("bookmark", "bookmark"),
        ("navigationSection", "page"),
        ("drillthroughSection", "page"),
        ("tooltip", "tooltip"),
    ] {
        if let Some(x) = lit(&format!("{link}/{theirs}")) {
            action.insert(name.into(), json!(x));
        }
    }
    objects.insert("action".into(), Value::Object(action));
}

/// A slicer's sync group (`objects.syncGroup.groupName`).
fn sync_group(v: &Visual) -> Option<&str> {
    v.objects
        .get("syncGroup")?
        .get("groupName")?
        .as_str()
        .filter(|g| v.is_slicer() && !g.is_empty())
}

/// What [`fields`] wrote, in the record of what an export wrote.
const BY_FIELD: &str = "fields";

fn visual_json(
    model: &Model,
    page: &Page,
    v: &Visual,
    theme: &ReportTheme,
    shown: Option<&Shown>,
    pictures: &mut BTreeMap<String, String>,
) -> Value {
    let (pbi_type, roles) = TYPES
        .iter()
        .find(|(t, _, _)| *t == v.visual_type)
        .map(|(_, p, r)| (*p, *r))
        .unwrap_or((v.visual_type.as_str(), &[]));
    let mut query_state = serde_json::Map::new();
    let hier = drill_role(&v.visual_type).and_then(|r| Some((r, v.roles.get(r)?.len())));
    for (ours, theirs) in roles {
        let Some(ps) = v.roles.get(*ours).filter(|ps| !ps.is_empty()) else {
            continue;
        };
        let shown = match hier {
            Some((r, n)) if r == *ours && n > 1 => {
                let (start, depth, _) = v.drill_levels(n);
                Some(start..=depth)
            }
            _ => None,
        };
        let projections: Vec<Value> = ps
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let (field, query_ref, native) = field_expr(model, p)?;
                let mut x =
                    json!({ "field": field, "queryRef": query_ref, "nativeQueryRef": native });
                if let Some(d) = &p.display_name {
                    x["displayName"] = json!(d);
                }
                if let Some(s) = &shown {
                    x["active"] = json!(s.contains(&i));
                } else if let Some(on) = expansion::active(v, ours, i) {
                    x["active"] = json!(on);
                }
                Some(x)
            })
            .collect();
        // A filled map has its value among the tooltips, and the colour says it.
        let theirs = match maps::filled(v) && *ours == "values" {
            true => "Tooltips",
            false => theirs,
        };
        query_state.insert(theirs.into(), json!({ "projections": projections }));
    }
    let mut visual = json!({ "visualType": pbi_type });
    // A synced slicer's group (charted keeps one choice across the group's copies).
    if let Some(g) = sync_group(v) {
        visual["syncGroup"] =
            json!({ "groupName": g, "fieldChanges": true, "filterChanges": true });
    }
    if !roles.is_empty() {
        let mut query = json!({ "queryState": query_state });
        if let Some(s) = &v.sort
            && let Some(p) = v.roles.get(&s.role).and_then(|ps| ps.get(s.index))
            && let Some((field, _, _)) = field_expr(model, p)
        {
            query["sortDefinition"] = json!({ "sort": [{ "field": field, "direction": if s.descending { "Descending" } else { "Ascending" } }], "isDefaultSort": false });
        } else if let Some((field, _, _)) =
            seen::ranked(model, v).and_then(|p| field_expr(model, p))
        {
            query["sortDefinition"] = json!({ "sort": [{ "field": field, "direction": "Descending" }], "isDefaultSort": false });
        }
        visual["query"] = query;
        visual["drillFilterOtherVisuals"] = json!(true);
    }
    expansion::write(model, v, &mut visual);
    // Formatting in Power BI's own objects, and what was written of it, so that an import
    // can tell what someone changed in Power BI from what is charted's own.
    let mut written = format::write(v, page, theme, shown, &mut visual, pictures);
    let picture = v.roles.get("picture").and_then(|ps| ps.first());
    if let Some((expr, ..)) = picture.and_then(|p| field_expr(model, p)) {
        format::write_picture_field(&mut visual, &mut written, expr);
    }
    if v.visual_type == "map" {
        let value = v.roles.get("values").and_then(|ps| ps.first());
        let value = value.and_then(|p| field_expr(model, p)).map(|(e, ..)| e);
        maps::write(v, value, &mut visual);
    }
    fields::write(model, v, theme, &mut visual);
    let by_field = fields::read(model, &visual, &v.visual_type, &Look::default());
    written.insert(BY_FIELD.into(), by_field.json());
    if v.visual_type == "actionButton" {
        button_json(v, &mut visual);
    }
    lines::write(model, v, &mut visual);
    conditions::write_choice(model, v, &mut visual);
    tooltip_json(model, page, v, &mut visual);
    let mut out = json!({
        "$schema": VISUAL_SCHEMA,
        "name": short(&v.id),
        "position": { "x": v.position.x, "y": v.position.y, "z": v.position.z, "width": v.position.width, "height": v.position.height, "tabOrder": v.position.z },
        "visual": visual,
        "annotations": [annotation("chartedVisual", v), annotation("chartedFormat", &written)],
    });
    if v.hidden {
        out["isHidden"] = json!(true);
    }
    let filters: Vec<Value> = v
        .filters
        .iter()
        .filter_map(|f| filter_container(model, f, Some("User"), On::Visual))
        .collect();
    if !filters.is_empty() {
        out["filterConfig"] = json!({ "filters": filters });
    }
    out
}

/// The report's PBIR files, relative to the `<Name>.Report` folder.
pub fn report_files(model: &Model) -> Vec<(String, String)> {
    report_files_in(model, None, &Seen::new())
}

/// The same, for a report without a theme drawn in the app's `theme`, and with what its data
/// says of how it is drawn.
pub fn report_files_in(
    model: &Model,
    theme: Option<&ReportTheme>,
    seen: &Seen,
) -> Vec<(String, String)> {
    let r = &model.report;
    let theme = drawn::shown_theme(r.theme.as_ref(), theme);
    let mut files = Vec::new();
    let pretty = |v: &Value| {
        let mut s = serde_json::to_string_pretty(v).unwrap_or_default();
        s.push('\n');
        s
    };
    files.push((
        "definition/version.json".into(),
        pretty(&json!({ "$schema": VERSION_SCHEMA, "version": "2.0.0" })),
    ));
    let mut own = json!({ "filters": r.filters, "bookmarks": r.bookmarks, "theme": r.theme });
    // Said only when there is one: see the settings below.
    if let Some(base) = &r.base_theme {
        own["baseTheme"] = json!(base);
    }
    let mut report = json!({
        "$schema": REPORT_SCHEMA,
        "themeCollection": {},
        "annotations": [annotation("chartedReport", &own)],
    });
    let filters: Vec<Value> = r
        .filters
        .iter()
        .filter_map(|f| filter_container(model, f, Some("User"), On::Page))
        .collect();
    if !filters.is_empty() {
        report["filterConfig"] = json!({ "filters": filters });
    }
    // The theme, and the pages' pictures.
    let mut resources = Vec::new();
    let mut shared = None;
    // Nothing is drawn in a report without visuals.
    if r.theme.is_some() || r.pages.iter().any(|p| !p.visuals.is_empty()) {
        // As in the reports Power BI saves today: the newer header over a visual, and the
        // newer tooltips. Not in an empty report: the conformance model is one, and a change
        // to its files makes every recorded answer stale.
        report["settings"] = json!({
            "useStylableVisualContainerHeader": true,
            "defaultDrillFilterOtherVisuals": true,
            "useEnhancedTooltips": true,
        });
        let file = format!("{}.json", short(&theme.name.replace(' ', "_")));
        report["themeCollection"] = json!({ "customTheme": { "name": file, "reportVersionAtImport": THEME_VERSION, "type": "RegisteredResources" } });
        // Pages that came from Power BI without a base theme go back without one.
        let made_here = r.pages.iter().all(|p| drawn::made_here(&p.id));
        let base = r.base_theme.as_deref().or(made_here.then_some(BASE_THEME));
        if let Some(name) = base {
            report["themeCollection"]["baseTheme"] = json!({ "name": name, "reportVersionAtImport": THEME_VERSION, "type": "SharedResources" });
            shared = Some(
                json!({ "name": name, "path": format!("BaseThemes/{name}.json"), "type": "BaseTheme" }),
            );
        }
        resources.push(json!({ "name": file, "path": file, "type": "CustomTheme" }));
        files.push((
            format!("StaticResources/RegisteredResources/{file}"),
            // Pages that came from Power BI look as its defaults have them.
            pretty(&match made_here {
                true => drawn::themed(&theme),
                false => theme.json.clone(),
            }),
        ));
    }
    // report.json goes here, once the pages' pictures are known.
    let at = files.len();
    // A report has at least one page.
    let blank = Page {
        id: "Page1".into(),
        settings: PageSettings::named("Page 1"),
        visuals: Vec::new(),
    };
    let pages: Vec<&Page> = if r.pages.is_empty() {
        vec![&blank]
    } else {
        r.pages.iter().collect()
    };
    files.push((
        "definition/pages/pages.json".into(),
        pretty(&json!({ "$schema": PAGES_SCHEMA, "pageOrder": pages.iter().map(|p| short(&p.id)).collect::<Vec<_>>(), "activePageName": pages.first().map(|p| short(&p.id)).unwrap_or_default() })),
    ));
    let mut pictures = BTreeMap::new();
    for p in pages {
        let s = &p.settings;
        let mut page = json!({
            "$schema": PAGE_SCHEMA,
            "name": short(&p.id),
            "displayName": s.name,
            "displayOption": "FitToPage",
            "height": s.height,
            "width": s.width,
            "annotations": [annotation("chartedPage", s)],
        });
        let wrote = format::write_page(s, &mut page, &mut pictures);
        if !wrote.is_empty() {
            let wrote = annotation("chartedFormat", &wrote);
            if let Some(a) = page["annotations"].as_array_mut() {
                a.push(wrote);
            }
        }
        let known = |id: &str| p.visual(id).is_some();
        let interactions: Vec<Value> = (s.interactions.iter())
            .filter(|i| known(&i.source) && known(&i.target))
            .map(|i| {
                let how = match i.kind {
                    InteractionKind::Filter => "DataFilter",
                    InteractionKind::Highlight => "HighlightFilter",
                    InteractionKind::None => "NoFilter",
                };
                json!({ "source": short(&i.source), "target": short(&i.target), "type": how })
            })
            .collect();
        if !interactions.is_empty() {
            page["visualInteractions"] = json!(interactions);
        }
        if s.hidden {
            page["visibility"] = json!("HiddenInViewMode");
        }
        // A filter on a drill-through field is that field's own in Power BI.
        let of_drill = |f: &&ReportFilter| {
            f.is_active() && s.drillthrough.iter().any(|d| d.field == f.field.field)
        };
        let mut filters: Vec<Value> = s
            .filters
            .iter()
            .filter(|f| !of_drill(f))
            .filter_map(|f| filter_container(model, f, Some("User"), On::Page))
            .collect();
        if !s.drillthrough.is_empty() {
            let mut params = Vec::new();
            for (i, d) in s.drillthrough.iter().enumerate() {
                let f = ReportFilter {
                    id: format!("{}-drill{i}", short(&p.id)),
                    field: d.clone(),
                    filter: (s.filters.iter())
                        .find(|f| f.is_active() && f.field.field == d.field)
                        .map_or(FilterKind::All, |f| f.filter.clone()),
                };
                if let Some(c) = filter_container(model, &f, Some("Drillthrough"), On::Page) {
                    params.push(json!({ "name": format!("{}-param{i}", short(&p.id)), "boundFilter": f.id, "fieldExpr": c["field"].clone() }));
                    filters.push(c);
                }
            }
            page["type"] = json!("Drillthrough");
            page["pageBinding"] = json!({
                "name": format!("{}-binding", short(&p.id)),
                "type": "Drillthrough",
                "parameters": params,
                "acceptsFilterContext": if s.keep_all_filters { "Default" } else { "None" },
            });
        } else if s.tooltip {
            // A report-page tooltip, hidden in view mode as Power BI hides them.
            let mut params = Vec::new();
            for (i, d) in s.tooltip_fields.iter().enumerate() {
                let f = ReportFilter {
                    id: format!("{}-tip{i}", short(&p.id)),
                    field: d.clone(),
                    filter: FilterKind::All,
                };
                if let Some(c) = filter_container(model, &f, Some("Drillthrough"), On::Page) {
                    params.push(json!({ "name": format!("{}-param{i}", short(&p.id)), "boundFilter": f.id, "fieldExpr": c["field"].clone() }));
                    filters.push(c);
                }
            }
            page["type"] = json!("Tooltip");
            page["visibility"] = json!("HiddenInViewMode");
            page["pageBinding"] = json!({
                "name": format!("{}-binding", short(&p.id)),
                "type": "Tooltip",
                "parameters": params,
            });
        }
        if !filters.is_empty() {
            page["filterConfig"] = json!({ "filters": filters });
        }
        let dir = format!("definition/pages/{}", short(&p.id));
        files.push((format!("{dir}/page.json"), pretty(&page)));
        for v in &p.visuals {
            files.push((
                format!("{dir}/visuals/{}/visual.json", short(&v.id)),
                pretty(&visual_json(
                    model,
                    p,
                    v,
                    &theme,
                    seen.get(&v.id),
                    &mut pictures,
                )),
            ));
        }
    }
    for (name, src) in pictures {
        resources.push(json!({ "name": name, "path": name, "type": "Image" }));
        files.push((format!("StaticResources/RegisteredResources/{name}"), src));
    }
    let mut packages = Vec::new();
    if let Some(theme) = shared {
        packages.push(
            json!({ "name": "SharedResources", "type": "SharedResources", "items": [theme] }),
        );
    }
    if !resources.is_empty() {
        packages.push(json!({ "name": "RegisteredResources", "type": "RegisteredResources", "items": resources }));
    }
    if !packages.is_empty() {
        report["resourcePackages"] = json!(packages);
    }
    files.insert(at, ("definition/report.json".into(), pretty(&report)));
    if !r.bookmarks.is_empty() {
        files.push((
            "definition/bookmarks/bookmarks.json".into(),
            pretty(&json!({ "$schema": BOOKMARKS_SCHEMA, "items": r.bookmarks.iter().map(|b| json!({ "name": short(&b.id) })).collect::<Vec<_>>() })),
        ));
        for b in &r.bookmarks {
            files.push((
                format!("definition/bookmarks/{}.bookmark.json", short(&b.id)),
                pretty(&json!({ "$schema": BOOKMARK_SCHEMA, "name": short(&b.id), "displayName": b.name, "explorationState": conditions::bookmark_state(model, b) })),
            ));
        }
    }
    files
}

// --- Import -------------------------------------------------------------------------

/// Whether an expression is a column: by itself, or as a level of a hierarchy.
fn is_column(e: &Value) -> bool {
    e.get("Column").is_some() || e.get("HierarchyLevel").is_some()
}

/// The drill steps that show the levels Power BI marks as active: from the first of
/// them to the last. Which member it was drilled into isn't in the file.
fn drill_to(active: &[bool]) -> Vec<DrillStep> {
    let Some(first) = active.iter().position(|a| *a) else {
        return Vec::new();
    };
    let last = active.iter().rposition(|a| *a).unwrap_or(first);
    let mut steps = vec![DrillStep::Next; first];
    steps.resize(last, DrillStep::Expand);
    steps
}

/// Whether a visual works a field out from others, as *Show value as* and visual
/// calculations do, rather than showing one of the model's.
fn is_derived(field: &Value) -> bool {
    let plain = ["Column", "Measure", "Aggregation", "HierarchyLevel"];
    !plain.iter().any(|k| field.get(k).is_some())
}

/// A field left out of a visual, for the import report: its name, and the well it was in
/// when that says why (tooltips).
fn field_label(model: &Model, p: &Projection, well: &str) -> String {
    let name = match &p.field {
        FieldRef::Column { table, column } => (model.table(table))
            .and_then(|t| t.column(column))
            .map(|c| c.name.as_str()),
        FieldRef::Measure { table, measure } => (model.table(table))
            .and_then(|t| t.measures.iter().find(|m| m.id == *measure))
            .map(|m| m.name.as_str()),
    };
    format!("[{}] ({well})", name.unwrap_or("?"))
}

/// A Power BI field expression as a charted projection.
fn projection(
    model: &Model,
    field: &Value,
    aliases: &BTreeMap<String, String>,
) -> Option<Projection> {
    let entity = |e: &Value| -> Option<String> {
        let s = e.get("SourceRef")?;
        s.get("Entity")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                s.get("Source")
                    .and_then(Value::as_str)
                    .and_then(|a| aliases.get(a).cloned())
            })
    };
    // The table of an expression: a model table, or the automatic date table behind one
    // of its columns.
    let table = |e: &Value| -> Option<&Table> {
        let Some(v) = e.get("PropertyVariationSource") else {
            return model.table_by_name(&entity(e)?);
        };
        let t = model.table_by_name(&entity(v.get("Expression")?)?)?;
        let c = t.column_by_name(v.get("Property")?.as_str()?)?;
        model.auto_date_table(&c.id).map(|(t, _)| t)
    };
    let column = |f: &Value| -> Option<(Id, Id)> {
        if let Some(l) = f.get("HierarchyLevel") {
            let of = l.get("Expression")?.get("Hierarchy")?;
            let t = table(of.get("Expression")?)?;
            let name = of.get("Hierarchy")?.as_str()?;
            let level = l.get("Level")?.as_str()?;
            let h = t.hierarchies.iter().find(|h| h.name == name)?;
            let l = h.levels.iter().find(|l| l.name == level)?;
            return Some((t.id.clone(), l.column.clone()));
        }
        let c = f.get("Column")?;
        let t = table(c.get("Expression")?)?;
        let col = t.column_by_name(c.get("Property")?.as_str()?)?;
        Some((t.id.clone(), col.id.clone()))
    };
    if is_column(field) {
        let (table, column) = column(field)?;
        return Some(Projection {
            field: FieldRef::Column { table, column },
            aggregation: None,
            display_name: None,
        });
    }
    if let Some(m) = field.get("Measure") {
        let t = model.table_by_name(&entity(m.get("Expression")?)?)?;
        let name = m.get("Property")?.as_str()?;
        let me = t.measures.iter().find(|x| x.name == name)?;
        return Some(Projection {
            field: FieldRef::Measure {
                table: t.id.clone(),
                measure: me.id.clone(),
            },
            aggregation: None,
            display_name: None,
        });
    }
    if let Some(a) = field.get("Aggregation") {
        let (table, column) = column(a.get("Expression")?)?;
        let aggregation = match a.get("Function")?.as_u64()? {
            0 => Aggregation::Sum,
            1 => Aggregation::Average,
            2 => Aggregation::DistinctCount,
            3 => Aggregation::Min,
            4 => Aggregation::Max,
            _ => Aggregation::Count,
        };
        return Some(Projection {
            field: FieldRef::Column { table, column },
            aggregation: Some(aggregation),
            display_name: None,
        });
    }
    None
}

/// A literal's value as charted's filter text.
fn literal_text(v: &Value) -> Option<Option<String>> {
    let s = v.get("Literal")?.get("Value")?.as_str()?;
    if s == "null" {
        return Some(None);
    }
    if let Some(t) = s.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
        return Some(Some(t.replace("''", "'")));
    }
    // A time other than midnight is kept, as DuckDB writes a TIMESTAMP.
    if let Some(d) = s.strip_prefix("datetime'") {
        let d = d.trim_end_matches('\'').replacen('T', " ", 1);
        return Some(Some(match d.split_once(' ') {
            Some((day, time)) => {
                let (hms, frac) = time.split_once('.').unwrap_or((time, ""));
                let frac = frac.trim_end_matches('0');
                match (hms, frac) {
                    ("00:00:00", "") => day.to_string(),
                    (_, "") => format!("{day} {hms}"),
                    _ => format!("{day} {hms}.{frac}"),
                }
            }
            None => d,
        }));
    }
    Some(Some(s.trim_end_matches(['L', 'D', 'M']).to_string()))
}

fn charted_type(pbi: &str) -> Option<&'static str> {
    TYPES
        .iter()
        .find(|(_, p, _)| *p == pbi)
        .map(|(c, _, _)| *c)
        .or_else(|| ALIASES.iter().find(|(p, _)| *p == pbi).map(|(_, c)| *c))
}

fn annotation_of<T: serde::de::DeserializeOwned>(v: &Value, name: &str) -> Option<T> {
    v.get("annotations")?
        .as_array()?
        .iter()
        .find(|a| a.get("name").and_then(Value::as_str) == Some(name))
        .and_then(|a| serde_json::from_str(a.get("value")?.as_str()?).ok())
}

/// A sort by one of a visual's own fields.
fn visual_sort(
    model: &Model,
    roles: &BTreeMap<String, Vec<Projection>>,
    field: &Value,
    descending: bool,
) -> Option<VisualSort> {
    let p = projection(model, field, &BTreeMap::new())?;
    let (role, index) = roles.iter().find_map(|(r, ps)| {
        ps.iter()
            .position(|x| x.field == p.field && x.aggregation == p.aggregation)
            .map(|i| (r.clone(), i))
    })?;
    Some(VisualSort {
        role,
        index,
        descending,
    })
}

/// What a report's visuals are read with, and what is counted over all of them.
struct Reading<'a> {
    look: Look,
    packages: Option<&'a Value>,
    files: &'a BTreeMap<String, String>,
    notes: format::Notes,
    /// Visuals shown as another type: Power BI's type and charted's → how many.
    shown_as: BTreeMap<(&'static str, &'static str), usize>,
    /// Fields whose values are pictures → how many visuals show them as text, and whether a
    /// table or a matrix may have an address where a picture belongs.
    data_pictures: BTreeMap<String, (usize, bool)>,
    /// How much more picture data the report may take in: one picture can be on many
    /// visuals, and each keeps its own copy.
    pictures: usize,
}

/// Most picture data (as text) in all of a report's visuals.
const MAX_PICTURES: usize = 96 << 20;

impl<'a> Reading<'a> {
    fn new(
        config: &Value,
        packages: Option<&'a Value>,
        files: &'a BTreeMap<String, String>,
    ) -> Reading<'a> {
        Reading {
            look: Look::new(config, packages, files),
            packages,
            files,
            notes: Default::default(),
            shown_as: Default::default(),
            data_pictures: Default::default(),
            pictures: MAX_PICTURES,
        }
    }

    /// The picture an image visual shows as a data URL, from the file's own resources.
    /// Err says why there is none.
    fn picture(&mut self, vis: &Value) -> Result<Option<String>, String> {
        self.data_url(format::picture(vis))
    }

    fn data_url(&mut self, at: Option<format::Picture>) -> Result<Option<String>, String> {
        const NOT_READ: &str = "its picture isn't in the file as one charted draws (PNG, JPEG, GIF, WebP or SVG, up to 5 MB)";
        let url = match at {
            None => return Ok(None),
            Some(format::Picture::Field) => {
                return Err("its picture comes from a field that isn't in the model".into());
            }
            Some(format::Picture::Resource(name, shared)) => {
                parts::resource(name, shared, self.packages, self.files)
                    .and_then(|u| crate::images::checked_data_url(u))
            }
            Some(format::Picture::Address(a)) if a.trim_start().starts_with("data:") => {
                crate::images::checked_data_url(&a)
            }
            Some(format::Picture::Address(a)) => {
                let a: String = a.chars().filter(|c| !c.is_control()).take(200).collect();
                return Err(format!(
                    "its picture is at an address, which an import doesn't open: {a}"
                ));
            }
        };
        let url = url.ok_or(NOT_READ)?;
        if url.len() > self.pictures {
            return Err("the report has more picture data than charted takes in".into());
        }
        self.pictures -= url.len();
        Ok(Some(url))
    }

    /// Reads a page's background and wallpaper into its settings.
    fn page(&mut self, page: &Value, s: &mut PageSettings) {
        let look = std::mem::take(&mut self.look);
        let lost = format::read_page(page, &look, s, |at| self.data_url(at).ok().flatten());
        self.look = look;
        self.notes.page(lost);
    }

    /// Counts the fields of a visual that hold pictures. charted draws those of tables and
    /// matrices, and an image's own, when the value holds the picture itself, as measures that write SVG do.
    fn pictures_from_data(
        &mut self,
        model: &Model,
        ours: &str,
        roles: &BTreeMap<String, Vec<Projection>>,
    ) {
        let drawn = matches!(ours, "table" | "matrix" | "image");
        let fields = roles.values().flatten();
        let found: std::collections::BTreeSet<(String, bool)> = fields
            .filter_map(|p| picture_field(model, &p.field))
            .collect();
        for (name, itself) in found {
            let n = self.data_pictures.entry(name).or_default();
            n.0 += usize::from(!drawn);
            n.1 |= drawn && !itself;
        }
    }

    /// Lists what was counted.
    fn report(self, skipped: &mut Vec<Skipped>) {
        for ((theirs, ours), n) in self.shown_as {
            skipped.push(Skipped {
                kind: "visual".into(),
                name: theirs.into(),
                reason: match n {
                    1 => format!("1 of them comes in as a {ours}"),
                    n => format!("{n} of them come in as {ours}s"),
                },
                code: SkipCode::VisualShownAs,
            });
        }
        for (name, (text, address)) in self.data_pictures {
            let mut say = |reason: String| {
                skipped.push(Skipped {
                    kind: "field".into(),
                    name: name.clone(),
                    reason,
                    code: SkipCode::DataPictures,
                });
            };
            if text > 0 {
                let on = match text {
                    1 => "1 visual that isn't a table or a matrix".to_string(),
                    n => format!("{n} visuals that aren't tables or matrices"),
                };
                say(format!("its pictures show as text in {on}"));
            }
            if address {
                say(
                    "a picture at a web address isn't fetched, so its address shows instead".into(),
                );
            }
        }
        self.notes.report(skipped);
    }
}

/// A field whose values are pictures (its data category is an image's address): its name,
/// and whether the pictures are in the values themselves, as far as its formula says.
fn picture_field(model: &Model, f: &FieldRef) -> Option<(String, bool)> {
    let (name, category, itself) = match f {
        FieldRef::Column { table, column } => {
            let t = model.table(table)?;
            let c = t.column(column)?;
            let name = format!("{}[{}]", t.name, c.name);
            (name, c.data_category.as_deref(), false)
        }
        FieldRef::Measure { table, measure } => {
            let t = model.table(table)?;
            let m = t.measures.iter().find(|m| m.id == *measure)?;
            let itself = m.expression.to_ascii_lowercase().contains("data:image/");
            (format!("{}[{}]", t.name, m.name), m.data_category(), itself)
        }
    };
    (category? == "ImageUrl").then_some((name, itself))
}

/// Visual types that come in as another one, as the import report names both.
const SHOWN_AS: &[(&str, &str, &str)] = &[
    ("cardVisual", "New card", "multi-row card"),
    ("advancedSlicerVisual", "Button slicer", "slicer"),
    ("listSlicer", "List slicer", "slicer"),
    ("azureMap", "Azure map", "map without streets"),
    ("map", "Map", "map without streets"),
    ("filledMap", "Filled map", "map without streets"),
    ("shapeMap", "Shape map", "map"),
];

/// A visual from its PBIR (or older `config`) description.
fn import_visual(
    model: &Model,
    v: &Value,
    page: &str,
    reading: &mut Reading,
    skipped: &mut Vec<Skipped>,
) -> Option<Visual> {
    if let Some(mut own) = annotation_of::<Visual>(v, "chartedVisual") {
        // An export from before formatting was written natively says nothing of it.
        if let (Some(Value::Object(wrote)), Some(vis)) =
            (annotation_of::<Value>(v, "chartedFormat"), v.get("visual"))
        {
            let look = std::mem::take(&mut reading.look);
            format::merge(&mut own, &wrote, vis, &look, |at| {
                reading.data_url(at).ok().flatten()
            });
            let now = fields::read(model, vis, &own.visual_type, &look);
            fields::merge(&mut own.objects, wrote.get(BY_FIELD), &now);
            reading.look = look;
        }
        return Some(own);
    }
    let name = v
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("visual")
        .to_string();
    let pos = v.get("position").cloned().unwrap_or_default();
    let num = |k: &str| pos.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let vis = v.get("visual")?;
    let pbi_type = vis.get("visualType").and_then(Value::as_str).unwrap_or("");
    let Some(ours) = charted_type(pbi_type) else {
        skipped.push(Skipped {
            kind: "visual".into(),
            name: format!("{page}: {pbi_type}"),
            reason: "charted has no visual of this type".into(),
            code: SkipCode::VisualType,
        });
        return None;
    };
    let roles_map = roles_of(ours);
    if let Some((_, theirs, as_)) = SHOWN_AS.iter().find(|(t, _, _)| *t == pbi_type) {
        *reading.shown_as.entry((theirs, as_)).or_default() += 1;
    }
    let mut roles: BTreeMap<String, Vec<Projection>> = BTreeMap::new();
    // Fields that don't come along: without a place here, not in the model, and worked out
    // by the visual itself.
    let (mut no_place, mut missing, mut derived) = (Vec::new(), Vec::new(), Vec::new());
    let mut active: Vec<bool> = Vec::new();
    // A matrix's levels: which of them are open.
    let mut levels: [Vec<expansion::Level>; 2] = Default::default();
    if let Some(state) = vis
        .get("query")
        .and_then(|q| q.get("queryState"))
        .and_then(Value::as_object)
    {
        for (theirs, st) in state {
            // The new card ("cardVisual") calls its values "Data".
            let theirs = match theirs.as_str() {
                "Data" => "Values",
                other if ours == "map" => maps::well(vis, pbi_type, other),
                other => other,
            };
            let ours_role = roles_map
                .iter()
                .find(|(_, t)| *t == theirs)
                .map(|(o, _)| *o);
            for p in st
                .get("projections")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                match (
                    ours_role,
                    p.get("field")
                        .and_then(|f| projection(model, f, &BTreeMap::new())),
                ) {
                    (Some(r), Some(mut proj)) => {
                        proj.display_name = p
                            .get("displayName")
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        let on = p.get("active").and_then(Value::as_bool) == Some(true);
                        if drill_role(ours) == Some(r) {
                            active.push(on);
                        }
                        if ours == "matrix"
                            && let Some(i) = ["rows", "columns"].iter().position(|x| *x == r)
                        {
                            let name = p.get("queryRef").and_then(Value::as_str);
                            levels[i].push(expansion::Level {
                                query_ref: name.unwrap_or_default().into(),
                                active: on,
                            });
                        }
                        roles.entry(r.into()).or_default().push(proj);
                    }
                    (None, Some(proj)) => no_place.push(field_label(model, &proj, theirs)),
                    (_, None) => {
                        let field = p.get("field");
                        let name = field.and_then(parts::property);
                        let name = name.map_or_else(|| "?".into(), |n| format!("[{n}]"));
                        if field.is_some_and(is_derived) {
                            derived.push(name);
                        } else {
                            missing.push(name);
                        }
                    }
                }
            }
        }
    }
    if !(no_place.is_empty() && missing.is_empty() && derived.is_empty()) {
        let mut why = Vec::new();
        if !derived.is_empty() {
            why.push(format!(
                "worked out by the visual itself, such as a percent of the total: {}",
                derived.join(", ")
            ));
        }
        if !missing.is_empty() {
            why.push(format!("not in the model: {}", missing.join(", ")));
        }
        if !no_place.is_empty() {
            why.push(format!(
                "without a place in charted's {ours}: {}",
                no_place.join(", ")
            ));
        }
        skipped.push(Skipped {
            kind: "field".into(),
            name: format!("{page}: {pbi_type} {name}"),
            reason: format!("some of its fields are left out; {}", why.join("; ")),
            code: SkipCode::VisualFields,
        });
    }
    // A picture from the data is a setting of an image in Power BI, not one of its fields.
    if ours == "image"
        && let Some(p) =
            format::picture_field(vis).and_then(|f| projection(model, f, &BTreeMap::new()))
    {
        roles.insert("picture".into(), vec![p]);
    }
    reading.pictures_from_data(model, ours, &roles);
    let mut objects = serde_json::Map::new();
    format::read(vis, ours, &reading.look, &mut objects);
    let look = std::mem::take(&mut reading.look);
    let lost = format::read_fills(vis, ours, &look, &mut objects, |at| {
        reading.data_url(at).ok().flatten()
    });
    reading.look = look;
    reading.notes.fills(lost);
    format::defaults(vis, pbi_type, ours, &reading.look, &mut objects);
    if ours == "map" {
        maps::read(vis, pbi_type, &reading.look, &mut objects);
    }
    let mut by_field = fields::read(model, vis, ours, &reading.look);
    if pbi_type == "cardVisual" {
        let labels = fields::reference_labels(model, vis, &reading.look, &mut by_field);
        if !labels.is_empty() {
            roles.insert("reference".into(), labels);
        }
    }
    fields::put(&mut objects, &by_field);
    reading
        .notes
        .visual(vis, pbi_type, ours, &by_field, &reading.look);
    if ours == "actionButton" {
        button_action(vis, &mut objects);
    }
    if ours == "textbox" {
        // Laid out for a font this computer may not have.
        format::set(&mut objects, ("text", "fit"), json!(true));
    }
    if ours == "image" && !roles.contains_key("picture") {
        match reading.picture(vis) {
            Ok(None) => {}
            Ok(Some(src)) => format::set(&mut objects, ("image", "src"), json!(src)),
            Err(reason) => skipped.push(Skipped {
                kind: "visual".into(),
                name: format!("{page}: image"),
                reason,
                code: SkipCode::ImageNotRead,
            }),
        }
    }
    if ours == "matrix" {
        let fields = roles.get("rows").map_or(&[][..], Vec::as_slice);
        let open = expansion::read(model, vis, &levels[0], &levels[1], fields);
        if let Some(o) = open.object {
            objects.insert(expansion::EXPANSION.into(), o);
        }
        if open.lost > 0 {
            skipped.push(Skipped {
                kind: "visual".into(),
                name: format!("{page}: {ours}"),
                reason: format!(
                    "{} of its rows, opened or closed one by one, come in as the rest of their level",
                    open.lost
                ),
                code: SkipCode::VisualShownAs,
            });
        }
    }
    if ours == "slicer"
        && let Some(g) = vis.pointer("/syncGroup/groupName").and_then(Value::as_str)
    {
        objects.insert("syncGroup".into(), json!({ "groupName": g }));
    }
    let sort = vis.pointer("/query/sortDefinition/sort/0").and_then(|s| {
        let descending = s.get("direction").and_then(Value::as_str) == Some("Descending");
        visual_sort(model, &roles, s.get("field")?, descending)
    });
    let at = format!("{page}: {ours}");
    let filters = parts::plain_filters(
        model,
        v.pointer("/filterConfig/filters"),
        &name,
        &at,
        skipped,
    );
    let mut selection = None;
    if ours == "slicer" {
        let field = roles.values().flatten().next().map(|p| &p.field);
        let of = match field {
            Some(FieldRef::Column { table, column }) => {
                model.table(table).and_then(|t| t.column(column))
            }
            _ => None,
        };
        if roles.values().flatten().count() > 1
            && let Some(first) = of
        {
            skipped.push(Skipped {
                kind: "visual".into(),
                name: at.clone(),
                reason: format!(
                    "charted's slicer shows one field, so this one has only [{}]",
                    first.name
                ),
                code: SkipCode::VisualShownAs,
            });
        }
        match parts::slicer_choice(model, vis.get("objects"), roles.values().flatten().next()) {
            Ok(choice) => selection = choice,
            Err(()) => skipped.push(Skipped {
                kind: "filter".into(),
                name: at,
                reason: "charted doesn't read what this slicer had chosen, so it starts empty"
                    .into(),
                code: SkipCode::FilterCondition,
            }),
        }
        // From one value to another: charted's list slicer has no such choice.
        if matches!(selection, Some(FilterKind::Advanced { .. })) {
            objects.insert("slicer".into(), json!({ "style": "between" }));
        }
    }
    // A shape a pixel or two high is a line that divides the page.
    let least = if matches!(ours, "shape" | "image") {
        1.0
    } else {
        20.0
    };
    Some(Visual {
        id: name,
        visual_type: ours.into(),
        position: Position {
            x: num("x"),
            y: num("y"),
            width: num("width").max(least),
            height: num("height").max(least),
            // The layer order; files without one have only a tab order.
            z: pos
                .get("z")
                .or_else(|| pos.get("tabOrder"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as i32,
        },
        roles,
        filters,
        sort,
        objects,
        selection,
        drill: drill_to(&active),
        hidden: v.get("isHidden").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// What selecting in one visual of a page does to another, by their names.
fn interactions(page: &Value, visuals: &[Visual]) -> Vec<Interaction> {
    let list = page.get("visualInteractions").and_then(Value::as_array);
    let one = |i: &Value| {
        let of = |k: &str| {
            let name = i.get(k)?.as_str()?;
            visuals.iter().find(|v| v.id == name).map(|v| v.id.clone())
        };
        Some(Interaction {
            source: of("source")?,
            target: of("target")?,
            kind: match i.get("type")?.as_str()? {
                "DataFilter" => InteractionKind::Filter,
                "HighlightFilter" => InteractionKind::Highlight,
                "NoFilter" => InteractionKind::None,
                _ => return None,
            },
        })
    };
    list.into_iter().flatten().filter_map(one).collect()
}

/// Reads a PBIR report (files relative to the `<Name>.Report` folder; pictures among them
/// as data URLs, `images::data_url`).
///
/// One charted exported comes back as it was, with what was changed in Power BI since.
pub fn read_pbir(
    model: &Model,
    files: &BTreeMap<String, String>,
    skipped: &mut Vec<Skipped>,
) -> Result<Report, String> {
    let (mut out, ids) = read_files(model, files, skipped)?;
    changed::put_in(model, files, &mut out, &ids, skipped);
    Ok(out)
}

fn read_files(
    model: &Model,
    files: &BTreeMap<String, String>,
    skipped: &mut Vec<Skipped>,
) -> Result<(Report, parts::Ids), String> {
    let json = |p: &str| -> Option<Value> {
        serde_json::from_str(files.get(p)?.trim_start_matches('\u{feff}')).ok()
    };
    let report =
        json("definition/report.json").ok_or("the report has no definition/report.json")?;
    let own: Option<Value> = annotation_of(&report, "chartedReport");
    let mut reading = Reading::new(&report, report.get("resourcePackages"), files);
    let mut out = Report::default();
    match &own {
        Some(o) => {
            out.filters = serde_json::from_value(o["filters"].clone()).unwrap_or_default();
            out.bookmarks = serde_json::from_value(o["bookmarks"].clone()).unwrap_or_default();
            out.theme = serde_json::from_value(o["theme"].clone()).unwrap_or_default();
            out.base_theme = o["baseTheme"].as_str().and_then(look::theme_name);
        }
        None => {
            out.filters = parts::plain_filters(
                model,
                report.pointer("/filterConfig/filters"),
                "report",
                "All pages",
                skipped,
            );
            out.theme = Some(reading.look.report_theme());
            out.base_theme = reading.look.base_theme();
        }
    }
    let mut ids = parts::Ids::default();
    let order: Vec<String> = json("definition/pages/pages.json")
        .and_then(|p| p.get("pageOrder").cloned())
        .and_then(|o| serde_json::from_value(o).ok())
        .unwrap_or_else(|| {
            let mut names: Vec<String> = files
                .keys()
                .filter_map(|k| {
                    k.strip_prefix("definition/pages/")?
                        .strip_suffix("/page.json")
                        .map(str::to_string)
                })
                .collect();
            names.sort();
            names
        });
    for name in order {
        let Some(p) = json(&format!("definition/pages/{name}/page.json")) else {
            continue;
        };
        let noted = annotation_of::<PageSettings>(&p, "chartedPage");
        let theirs = noted.is_none();
        let mut settings = match noted {
            Some(mut s) => {
                if let Some(Value::Object(wrote)) = annotation_of::<Value>(&p, "chartedFormat") {
                    let look = std::mem::take(&mut reading.look);
                    format::merge_page(&mut s, &wrote, &p, &look, |at| {
                        reading.data_url(at).ok().flatten()
                    });
                    reading.look = look;
                }
                s
            }
            None => {
                let mut s = PageSettings::named(
                    p.get("displayName")
                        .and_then(Value::as_str)
                        .unwrap_or(&name),
                );
                s.width = p.get("width").and_then(Value::as_u64).unwrap_or(1280) as u32;
                s.height = p.get("height").and_then(Value::as_u64).unwrap_or(720) as u32;
                let tooltip = p.get("type").and_then(Value::as_str) == Some("Tooltip")
                    || p.pointer("/pageBinding/type").and_then(Value::as_str) == Some("Tooltip");
                s.tooltip = tooltip;
                parts::page_filters(
                    model,
                    p.pointer("/filterConfig/filters"),
                    &name,
                    &mut s,
                    skipped,
                );
                if p.pointer("/pageBinding/acceptsFilterContext")
                    .and_then(Value::as_str)
                    == Some("None")
                {
                    s.keep_all_filters = false;
                }
                s.hidden = p.get("visibility").and_then(Value::as_str) == Some("HiddenInViewMode");
                reading.page(&p, &mut s);
                s
            }
        };
        let prefix = format!("definition/pages/{name}/visuals/");
        let visuals = files
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .filter(|(k, _)| k.ends_with("/visual.json"))
            .filter_map(|(_, t)| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
            .collect();
        let visuals = parts::page_visuals(
            model,
            &name,
            &settings.name,
            visuals,
            &mut ids,
            &mut reading,
            skipped,
        );
        if theirs {
            settings.interactions = interactions(&p, &visuals);
        }
        out.pages.push(Page {
            id: name,
            settings,
            visuals,
        });
    }
    if own.is_none() {
        // The list has names, in groups or not; each bookmark is a file of its own.
        let list = json("definition/bookmarks/bookmarks.json");
        let list = parts::flatten_names(list.as_ref().and_then(|l| l.get("items")));
        let list: Vec<Value> = list
            .iter()
            .filter_map(|n| json(&format!("definition/bookmarks/{n}.bookmark.json")))
            .collect();
        parts::bookmarks(model, &list, &ids, &mut out, skipped);
    }
    reading.report(skipped);
    Ok((out, ids))
}

/// Reads an older report (`report.json`, or a `.pbix` file's `Layout`: sections and
/// visual containers whose `config` is JSON in a string). `files` are the report
/// folder's resources by their path in it: themes, and pictures as data URLs.
pub fn read_legacy(
    model: &Model,
    text: &str,
    files: &BTreeMap<String, String>,
    skipped: &mut Vec<Skipped>,
) -> Result<Report, String> {
    let r: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("report.json isn't valid JSON: {e}"))?;
    let parse = |v: Option<&Value>| -> Value {
        v.and_then(Value::as_str)
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default()
    };
    let mut config = parse(r.get("config"));
    // Before theme collections the report itself named its theme.
    if let (Some(c), Some(theme)) = (config.as_object_mut(), r.get("theme")) {
        c.entry("theme").or_insert_with(|| theme.clone());
    }
    let mut reading = Reading::new(&config, r.get("resourcePackages"), files);
    let mut out = Report {
        filters: parts::plain_filters(
            model,
            Some(&parse(r.get("filters"))),
            "report",
            "All pages",
            skipped,
        ),
        theme: Some(reading.look.report_theme()),
        base_theme: reading.look.base_theme(),
        ..Default::default()
    };
    let mut ids = parts::Ids::default();
    let mut sections: Vec<(usize, &Value)> = r
        .get("sections")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .collect();
    sections.sort_by_key(|(i, s)| {
        s.get("ordinal")
            .and_then(Value::as_u64)
            .unwrap_or(*i as u64)
    });
    for (i, s) in sections {
        let name = s
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("page{i}"));
        let mut settings = PageSettings::named(
            s.get("displayName")
                .and_then(Value::as_str)
                .unwrap_or(&name),
        );
        let config = parse(s.get("config"));
        let number = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64);
        settings.width = s.get("width").and_then(Value::as_f64).unwrap_or(1280.0) as u32;
        settings.height = s.get("height").and_then(Value::as_f64).unwrap_or(720.0) as u32;
        settings.hidden =
            number(s, "visibility") == Some(1) || number(&config, "visibility") == Some(1);
        settings.tooltip = number(&config, "type") == Some(1);
        reading.page(&config, &mut settings);
        parts::page_filters(
            model,
            Some(&parse(s.get("filters"))),
            &name,
            &mut settings,
            skipped,
        );
        let visuals = s
            .get("visualContainers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(i, c)| legacy_visual(i, c, &parse(c.get("config")), parse(c.get("filters"))))
            .collect();
        let visuals = parts::page_visuals(
            model,
            &name,
            &settings.name,
            visuals,
            &mut ids,
            &mut reading,
            skipped,
        );
        out.pages.push(Page {
            id: name,
            settings,
            visuals,
        });
    }
    let list = parts::flatten(config.get("bookmarks"));
    parts::bookmarks(model, &list, &ids, &mut out, skipped);
    reading.report(skipped);
    Ok(out)
}

/// An older report's visual container in PBIR's shape. `config` and `filters` are its
/// parts of that name, parsed.
fn legacy_visual(i: usize, c: &Value, config: &Value, filters: Value) -> Value {
    let name = config
        .get("name")
        .cloned()
        .unwrap_or_else(|| json!(format!("visual{i}")));
    let position = config
        .pointer("/layouts/0/position")
        .cloned()
        .unwrap_or_else(|| {
            json!({ "x": c.get("x"), "y": c.get("y"), "z": c.get("z"), "width": c.get("width"), "height": c.get("height") })
        });
    let mut out = json!({
        "name": name,
        "position": position,
        "parentGroupName": config.get("parentGroupName"),
        "filterConfig": { "filters": filters },
    });
    if let Some(g) = config.get("singleVisualGroup").filter(|g| g.is_object()) {
        out["visualGroup"] =
            json!({ "displayName": g.get("displayName"), "objects": g.get("objects") });
        out["isHidden"] = json!(g.get("isHidden").and_then(Value::as_bool) == Some(true));
        return out;
    }
    let single = config.get("singleVisual").cloned().unwrap_or_default();
    // The prototype query names each field (`queryRef`) and its table alias.
    let proto = single.get("prototypeQuery").cloned().unwrap_or_default();
    let aliases = parts::query_aliases(&proto);
    let list = |k: &str| proto.get(k).and_then(Value::as_array).into_iter().flatten();
    let mut select: BTreeMap<&str, Value> = BTreeMap::new();
    for sel in list("Select") {
        if let Some(n) = sel.get("Name").and_then(Value::as_str) {
            // Resolve aliases to entities, as PBIR writes them.
            select.insert(n, resolve_aliases(sel, &aliases));
        }
    }
    let mut query_state = serde_json::Map::new();
    for (role, ps) in single
        .get("projections")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let projections: Vec<Value> = ps
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let q = p.get("queryRef")?.as_str()?;
                let mut field = select.get(q)?.clone();
                if let Some(o) = field.as_object_mut() {
                    o.remove("Name");
                    o.remove("NativeReferenceName");
                }
                let shown = single
                    .get("columnProperties")
                    .and_then(|c| c.get(q)?.get("displayName"));
                Some(json!({ "field": field, "queryRef": q, "displayName": shown, "active": p.get("active") }))
            })
            .collect();
        query_state.insert(role.clone(), json!({ "projections": projections }));
    }
    let sort: Vec<Value> = list("OrderBy")
        .filter_map(|o| {
            let down = o.get("Direction").and_then(Value::as_u64) == Some(2);
            Some(json!({
                "field": resolve_aliases(o.get("Expression")?, &aliases),
                "direction": if down { "Descending" } else { "Ascending" },
            }))
        })
        .collect();
    let part = |k: &str| single.get(k).cloned().unwrap_or_default();
    out["visual"] = json!({
        "visualType": single.get("visualType").cloned().unwrap_or(json!("")),
        "query": { "queryState": query_state, "sortDefinition": { "sort": sort } },
        "objects": part("objects"),
        "visualContainerObjects": part("vcObjects"),
        "syncGroup": part("syncGroup"),
        "expansionStates": part("expansionStates"),
    });
    out["isHidden"] =
        json!(single.pointer("/display/mode").and_then(Value::as_str) == Some("hidden"));
    out
}

/// `SourceRef: {Source: alias}` → `SourceRef: {Entity: table}`, everywhere in `v`.
fn resolve_aliases(v: &Value, aliases: &BTreeMap<String, String>) -> Value {
    match v {
        Value::Object(o) => {
            if let Some(s) = o
                .get("SourceRef")
                .and_then(|s| s.get("Source"))
                .and_then(Value::as_str)
                && let Some(e) = aliases.get(s)
            {
                let mut o = o.clone();
                o.insert("SourceRef".into(), json!({ "Entity": e }));
                return Value::Object(o);
            }
            Value::Object(
                o.iter()
                    .map(|(k, x)| (k.clone(), resolve_aliases(x, aliases)))
                    .collect(),
            )
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| resolve_aliases(x, aliases)).collect()),
        _ => v.clone(),
    }
}
