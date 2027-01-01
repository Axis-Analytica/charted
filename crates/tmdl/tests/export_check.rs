//! Every visual and every setting charted offers, exported: each is either written in
//! Power BI's own terms, in words Microsoft's theme schema has, or named in the export
//! report. The settings come from the UI's registry (`catalog.json`), so one that nobody
//! handled fails here.
//!
//! charted's annotations are taken out first: Power BI ignores them.
use std::collections::{BTreeMap, BTreeSet};

use charted_model::*;
use charted_tmdl::catalog::{PropDef, VisualDef, catalog};
use charted_tmdl::pbir::{ExportLevel, ExportNote, check, read_pbir, report_files};
use serde_json::{Value, json};

mod schemas;

const PAGE: &str = "11111111-1111-4111-8111-111111111111";
const OTHER: &str = "22222222-2222-4222-8222-222222222222";
const VISUAL: &str = "33333333-3333-4333-8333-333333333333";
const GIF: &str = "data:image/gif;base64,R0lGODdhAQ==";

fn column(id: &str, name: &str, data_type: DataType) -> Column {
    serde_json::from_value(json!({
        "id": id, "name": name, "dataType": data_type,
        "kind": { "kind": "data", "sourceColumn": name },
    }))
    .unwrap()
}

fn base() -> Model {
    let mut m = Model::default();
    let mut t: Table = serde_json::from_value(json!({
        "id": "t", "name": "Sales", "source": "sales", "columns": [], "measures": [
            { "id": "m1", "name": "Revenue", "expression": "SUM(Sales[Amount])" },
            { "id": "m2", "name": "Cost", "expression": "SUM(Sales[Amount]) * 2" },
        ],
    }))
    .unwrap();
    t.columns = vec![
        column("day", "Day", DataType::Date),
        column("region", "Region", DataType::String),
        column("amount", "Amount", DataType::Double),
    ];
    m.tables.push(t);
    m
}

fn measure(id: &str) -> Projection {
    Projection {
        field: FieldRef::Measure {
            table: "t".into(),
            measure: id.into(),
        },
        aggregation: None,
        display_name: None,
    }
}

fn of(column: &str) -> Projection {
    Projection {
        field: FieldRef::Column {
            table: "t".into(),
            column: column.into(),
        },
        aggregation: None,
        display_name: None,
    }
}

/// A visual with a field in each role Power BI's has, but for a series: it takes the
/// place of lines over a measure's values.
fn visual(def: &VisualDef, objects: Value) -> Visual {
    let beside = objects.get("delta").or(objects.get("reference")).is_some();
    let roles = def.roles.iter().filter_map(|r| {
        let field = match (r.name.as_str(), r.kind.as_str()) {
            ("series" | "legend", _) if def.roles.len() > 2 => return None,
            ("delta" | "reference", _) if !beside => return None,
            // With coordinates a map has bubbles, whatever it is set to.
            ("latitude" | "longitude", _) => return None,
            ("delta" | "reference", _) => measure("m2"),
            ("category" | "trend", _) => of("day"),
            (_, "value") => measure("m1"),
            _ => of("region"),
        };
        Some((r.name.clone(), vec![field]))
    });
    Visual {
        id: VISUAL.into(),
        visual_type: def.ty.clone(),
        position: Position {
            x: 0.0,
            y: 0.0,
            width: 300.0,
            height: 200.0,
            z: 0,
        },
        roles: roles.collect(),
        filters: vec![],
        sort: None,
        objects: serde_json::from_value(objects).unwrap(),
        selection: None,
        drill: vec![],
        hidden: false,
    }
}

fn model(v: Visual) -> Model {
    let mut m = base();
    let page = |id: &str, name: &str, visuals| Page {
        id: id.into(),
        settings: PageSettings::named(name),
        visuals,
    };
    m.report.pages = vec![page(PAGE, "One", vec![v]), page(OTHER, "Two", vec![])];
    m
}

type Files = BTreeMap<String, String>;

/// An export as Power BI sees it: without charted's annotations.
fn files(m: &Model) -> Files {
    let mut out: Files = report_files(m).into_iter().collect();
    for text in out.values_mut() {
        if let Ok(mut v) = serde_json::from_str::<Value>(text)
            && v.get("annotations").is_some()
        {
            v.as_object_mut().unwrap().remove("annotations");
            *text = v.to_string();
        }
    }
    out
}

fn visual_of(files: &Files) -> Value {
    let (_, t) = files
        .iter()
        .find(|(p, _)| p.ends_with("visual.json"))
        .unwrap();
    serde_json::from_str(t).unwrap()
}

/// What has to be set for a setting to be seen at all.
fn with(ty: &str, object: &str, name: &str) -> Value {
    match (ty, object, name) {
        ("textbox", "text", _) => json!({ "text": { "content": "Some **text**" } }),
        ("image", "image", _) => json!({ "image": { "src": GIF } }),
        ("actionButton", "button", "fit") => json!({ "button": { "image": GIF } }),
        ("actionButton", "action", "bookmark") => json!({ "action": { "type": "bookmark" } }),
        ("actionButton", "action", "page") => json!({ "action": { "type": "pageNavigation" } }),
        ("actionButton", "action", "show" | "tooltip") => json!({ "action": { "type": "back" } }),
        ("waterfallChart", "categoryAxis", "gridlineColor" | "gridlineWidth" | "gridlineStyle") => {
            json!({ "categoryAxis": { "gridlines": true } })
        }
        (_, "analytics", "constantValue" | "labels") => {
            json!({ "analytics": { "constant": true } })
        }
        ("map", "dataLabels", _) => json!({ "dataLabels": { "show": true } }),
        ("card", "delta", _) => json!({ "delta": {} }),
        ("multiRowCard", "reference", _) => json!({ "reference": {} }),
        _ => json!({}),
    }
}

/// Values to try, the default among them.
fn values(name: &str, p: &PropDef) -> Vec<Value> {
    match p.ty.as_str() {
        "bool" => vec![json!(false), json!(true)],
        "select" => p.options.iter().map(|o| json!(o)).collect(),
        "color" => vec![json!(""), json!("#123456"), json!("#abcdef")],
        "font" => vec![json!(""), json!("Georgia")],
        "image" => vec![json!(""), json!(GIF)],
        "bookmark" => vec![json!(""), json!("b-1")],
        "page" => vec![json!(""), json!(OTHER)],
        "number" => {
            let (low, high) = (p.min.unwrap_or(0.0), p.max.unwrap_or(1000.0));
            // One below the most: a limit that is too low makes the two alike.
            let mut all = vec![low, high - 1.0, high, p.default.as_f64().unwrap()];
            all.sort_by(f64::total_cmp);
            all.dedup();
            all.into_iter().map(|n| json!(n)).collect()
        }
        "text" if matches!(name, "min" | "max" | "target" | "decimals") => {
            vec![json!(""), json!("2"), json!("7")]
        }
        "text" => vec![json!(""), json!("Some words")],
        t => panic!("a new kind of setting: {t}"),
    }
}

/// Settings whose values are alike because they mean the same.
fn same(ty: &str, object: &str, name: &str, v: &Value) -> bool {
    match (ty, object, name) {
        // What the button's kind does, which is nothing for the one tried here.
        ("actionButton", "action", "type") => *v == json!("auto") || *v == json!("none"),
        // None is the size of the values, which are of this size unless said.
        ("table" | "matrix", "headers" | "rowHeaders", "fontSize")
        | ("table" | "matrix", "totals" | "subtotals" | "columnTotals", "fontSize") => {
            *v == json!(0.0)
        }
        // charted rounds a rectangle by its size until told by how much.
        ("shape", "shape", "radius") => *v == json!(0.0),
        _ => false,
    }
}

/// Settings an import of Power BI's own files doesn't read (yet), so they don't come back
/// without charted's annotations.
fn not_read(ty: &str, object: &str, name: &str) -> bool {
    matches!(
        (ty, object, name),
        (_, "analytics", _)
            // Its colours are read as those of every other row.
            | ("table" | "matrix", "grid", "banded")
            // Read as corners without rounding, and as labels that are off.
            | ("actionButton", "button", "rounded")
            | ("pieChart" | "donutChart", "dataLabels", "content")
            // Read as marks in the text.
            | ("textbox", "text", "bold")
    )
}

fn merged(mut a: Value, b: Value) -> Value {
    for (o, props) in b.as_object().unwrap() {
        for (k, v) in props.as_object().unwrap() {
            a[o][k] = v.clone();
        }
        if props.as_object().unwrap().is_empty() && a.get(o).is_none() {
            a[o] = json!({});
        }
    }
    a
}

#[derive(Default)]
struct Count {
    carried: usize,
    partly: Vec<String>,
    named: Vec<String>,
}

#[test]
fn every_setting_is_carried_or_named() {
    let dictionary = dictionary();
    let mut wrong = Vec::new();
    let mut count = Count::default();
    for def in &catalog().visuals {
        let notes = check(&model(visual(def, json!({}))), vec![], true);
        assert!(notes.is_empty(), "a plain {}: {notes:?}", def.ty);
        for o in &def.objects {
            for p in &o.props {
                let at = format!("{} {}.{}", def.ty, o.name, p.name);
                let around = with(&def.ty, &o.name, &p.name);
                // What each value exports as → the value.
                let mut seen: BTreeMap<String, Value> = BTreeMap::new();
                let mut named = 0;
                let tried = values(&p.name, p);
                for v in &tried {
                    let set = json!({ (o.name.as_str()): { (p.name.as_str()): v } });
                    let m = model(visual(def, merged(around.clone(), set)));
                    let files = files(&m);
                    let out = visual_of(&files);
                    wrong.extend(unknown(&dictionary, &out).map(|e| format!("{at} = {v}: {e}")));
                    if !check(&m, vec![], true).is_empty() {
                        named += 1;
                        continue;
                    }
                    if same(&def.ty, &o.name, &p.name, v) {
                        continue;
                    }
                    let text = out["visual"].to_string();
                    if let Some(other) = seen.insert(text, v.clone()) {
                        wrong.push(format!(
                            "{at}: {other} and {v} export alike and nothing says so"
                        ));
                    }
                    // Read back from Power BI's own terms alone.
                    let empty = v.as_str().is_some_and(str::is_empty);
                    if !empty && !not_read(&def.ty, &o.name, &p.name) {
                        let mut skipped = vec![];
                        let r = read_pbir(&base(), &files, &mut skipped).unwrap();
                        let back = &r.pages[0].visuals[0].objects;
                        let back = back.get(&o.name).and_then(|x| x.get(&p.name));
                        let alike = match (back.and_then(Value::as_f64), v.as_f64()) {
                            (Some(a), Some(b)) => (a - b).abs() < 0.02,
                            _ => back == Some(v),
                        };
                        // What is as Power BI has it anyway needn't be said.
                        if !alike && *v != p.default {
                            wrong.push(format!("{at}: {v} comes back as {back:?}"));
                        }
                    }
                }
                match named {
                    0 => count.carried += 1,
                    n if n + 1 >= tried.len() => count.named.push(at),
                    _ => count.partly.push(at),
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
    let all = count.carried + count.partly.len() + count.named.len();
    println!("partly: {:#?}\nnamed: {:#?}", count.partly, count.named);
    let line = format!(
        "Of the {all} settings on {} types of visual, {} are carried, {} are carried but for some of their values, and {} are named in the export report.",
        catalog().visuals.len(),
        count.carried,
        count.partly.len(),
        count.named.len()
    );
    let docs = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/powerbi.md");
    let docs = std::fs::read_to_string(docs).unwrap();
    let docs = docs.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(docs.contains(&line), "docs/powerbi.md should say: {line}");
}

// --- Power BI's words -----------------------------------------------------------------

/// The objects and properties of each visual, from Microsoft's theme schema.
fn dictionary() -> Value {
    serde_json::from_str(include_str!("../schema/theme/visuals.json")).unwrap()
}

/// Properties the theme schema leaves out because no theme sets them. All are in files
/// Power BI wrote.
const IN_FILES: &[(&str, &str, &str)] = &[
    ("*", "general", "paragraphs"),
    ("*", "general", "filter"),
    ("*", "visualLink", "type"),
    // Of maps the schema has only what every visual has.
    ("azureMap", "filledMap", "show"),
    ("azureMap", "bubbleLayer", "show"),
    ("azureMap", "dataPoint", "fill"),
];

/// What a visual says that Power BI doesn't know, by Microsoft's theme schema.
fn unknown<'a>(dictionary: &'a Value, file: &'a Value) -> impl Iterator<Item = String> + 'a {
    let v = &file["visual"];
    let ty = v["visualType"].as_str().unwrap();
    let mut out = Vec::new();
    for (place, key) in [("objects", ty), ("visualContainerObjects", "*")] {
        for (object, entries) in v[place].as_object().into_iter().flatten() {
            for e in entries.as_array().unwrap() {
                for (name, x) in e["properties"].as_object().unwrap() {
                    let known = |t: &&str| IN_FILES.contains(&(*t, object.as_str(), name.as_str()));
                    if ["*", ty].iter().any(known) {
                        continue;
                    }
                    let get = |t: &str| dictionary[t][object].get(name);
                    let Some(kind) = get(key).or_else(|| get("*")) else {
                        out.push(format!("Power BI's {ty} has no {object}.{name}"));
                        continue;
                    };
                    if !fits(kind, x) {
                        out.push(format!("{ty} {object}.{name} is {kind}, not {x}"));
                    }
                }
            }
        }
    }
    out.into_iter()
}

fn fits(kind: &Value, x: &Value) -> bool {
    let literal = x["expr"]["Literal"]["Value"].as_str();
    let number = literal.and_then(|l| l.trim_end_matches(['D', 'L']).parse::<f64>().ok());
    let text = literal.and_then(|l| l.strip_prefix('\'')?.strip_suffix('\''));
    match kind {
        Value::Array(words) => {
            let is = |w: &Value| {
                let w = w.as_str().unwrap();
                text == Some(w) || (number.is_some() && number == w.parse().ok())
            };
            words.iter().any(is)
        }
        _ => match kind.as_str().unwrap() {
            "boolean" => matches!(literal, Some("true" | "false")),
            // The value of a line over a measure's values.
            "number" => number.is_some() || x["expr"].get("Aggregation").is_some(),
            "number/string" => number.is_some() || text.is_some(),
            "integer" => number.is_some_and(|n| n.fract() == 0.0),
            "string" => {
                // A field too: an image's picture from a measure.
                let other = ["ResourcePackageItem", "Measure", "Aggregation"];
                text.is_some() || other.iter().any(|k| x["expr"].get(k).is_some())
            }
            "fill" => x.pointer("/solid/color/expr").is_some(),
            "image" => x["image"]["url"]["expr"]
                .get("ResourcePackageItem")
                .is_some(),
            other => panic!("a new kind of property: {other}"),
        },
    }
}

// --- What isn't a setting of the registry ------------------------------------------------

fn def(ty: &str) -> &'static VisualDef {
    charted_tmdl::catalog::visual(ty).unwrap()
}

fn what(notes: &[ExportNote]) -> Vec<(&str, Vec<&str>)> {
    notes
        .iter()
        .map(|n| {
            (
                n.what.as_str(),
                n.names.iter().map(String::as_str).collect(),
            )
        })
        .collect()
}

fn property<'a>(file: &'a Value, object: &str, name: &str) -> Option<&'a str> {
    let entries = file["visual"]["objects"][object].as_array()?;
    let mut said = entries.iter().filter_map(|e| e["properties"].get(name));
    said.next()?["expr"]["Literal"]["Value"].as_str()
}

/// charted's sizes and switches are said where nothing is set, since Power BI's own
/// differ. A theme's are left to the theme.
#[test]
fn what_charted_draws_unsaid_is_said() {
    let card = visual_of(&files(&model(visual(def("card"), json!({})))));
    assert_eq!(property(&card, "labels", "fontSize"), Some("27D"));
    let line = visual_of(&files(&model(visual(def("lineChart"), json!({})))));
    assert_eq!(
        property(&line, "categoryAxis", "showAxisTitle"),
        Some("false")
    );
    assert_eq!(
        property(&line, "valueAxis", "gridlineStyle"),
        Some("'solid'")
    );
    // Transparent by nothing is how both have it.
    let background = &line["visual"]["visualContainerObjects"]["background"][0]["properties"];
    assert!(background.get("transparency").is_none(), "{background}");

    let mut m = model(visual(def("card"), json!({})));
    m.report.theme = Some(ReportTheme {
        name: "Mine".into(),
        json: json!({ "name": "Mine", "textClasses": { "callout": { "fontSize": 40 } } }),
    });
    assert_eq!(property(&visual_of(&files(&m)), "labels", "fontSize"), None);
}

/// A visual that came from Power BI goes back as it came: what it didn't say is as Power
/// BI has it.
#[test]
fn an_imported_visual_goes_back_as_it_came() {
    let mut v = visual(def("card"), json!({ "callout": { "color": "#123456" } }));
    v.id = "143a9f40e6397414f4d5".into();
    let mut m = model(v);
    m.report.pages[0].id = "ReportSection1".into();
    let files = files(&m);
    let v = visual_of(&files);
    let labels = &v["visual"]["objects"]["labels"][0]["properties"];
    assert_eq!(labels.as_object().unwrap().len(), 1, "{labels}");
    assert_eq!(v["visual"].get("visualContainerObjects"), None);
    // Nor is its theme changed.
    assert!(!theme_of(&files).to_string().contains("visualStyles"));
}

fn theme_of(files: &Files) -> Value {
    let report: Value = serde_json::from_str(&files["definition/report.json"]).unwrap();
    let name = report["themeCollection"]["customTheme"]["name"]
        .as_str()
        .unwrap();
    let path = format!("StaticResources/RegisteredResources/{name}");
    serde_json::from_str(&files[&path]).unwrap()
}

/// A report without a theme is exported in the app's, and one with a theme keeps it, with
/// the colours charted works out from it.
#[test]
fn the_theme_a_report_is_seen_in_goes_along() {
    let mut m = model(visual(def("card"), json!({})));
    let pine = theme_of(&files(&m));
    assert_eq!(pine["name"], json!("Pine"));
    let notes = check(&m, vec![], false);
    assert_eq!(what(&notes), [("The report's colors", vec!["Pine"])]);
    assert!(check(&m, vec![], true).is_empty());

    let app = ReportTheme {
        name: "Mine".into(),
        json: json!({ "name": "Mine", "background": "#101010", "foreground": "#eeeeee", "backgroundLight": "#202020" }),
    };
    let given = charted_tmdl::pbir::report_files_in(&m, Some(&app), &Default::default());
    let given: Files = given.into_iter().collect();
    let theme = theme_of(&given);
    let styles = &theme["visualStyles"];
    let color = |c: &str| json!({ "solid": { "color": c } });
    assert_eq!(styles["*"]["*"]["background"][0]["color"], color("#202020"));
    assert_eq!(
        styles["page"]["*"]["background"][0]["color"],
        color("#101010")
    );
    assert_eq!(
        styles["page"]["*"]["background"][0]["transparency"],
        json!(0)
    );
    // The report itself still has none.
    let back = read_pbir(&base(), &given, &mut vec![]).unwrap();
    assert_eq!(back.theme, None);

    m.report.theme = Some(app.clone());
    let back = read_pbir(
        &base(),
        &report_files(&m).into_iter().collect(),
        &mut vec![],
    );
    assert_eq!(back.unwrap().theme, Some(app));
}

fn condition(op: FilterOp, value: Option<&str>, value2: Option<&str>) -> Condition {
    Condition {
        op,
        value: value.map(Into::into),
        value2: value2.map(Into::into),
    }
}

fn filter(field: Projection, filter: FilterKind) -> ReportFilter {
    ReportFilter {
        id: "f1".into(),
        field,
        filter,
    }
}

/// Conditions filter in Power BI too, and those it doesn't have are named.
#[test]
fn filters_are_carried_or_named() {
    use FilterOp::*;
    let advanced = |conditions: Vec<Condition>, or| FilterKind::Advanced { conditions, or };
    let relative = |period| FilterKind::RelativeDate {
        period,
        count: 3,
        unit: DateUnit::Months,
    };
    let top = FilterKind::TopN {
        count: 5,
        bottom: false,
        by: measure("m1"),
    };
    // (field, filter, in what a visual has, in what a page has, whether it is read back)
    let all = [
        (
            of("region"),
            FilterKind::Basic {
                values: vec![Some("N".into()), None],
                exclude: true,
            },
            true,
            true,
            true,
        ),
        (
            of("amount"),
            advanced(
                vec![
                    condition(Greater, Some("5"), None),
                    condition(LessOrEqual, Some("9"), None),
                ],
                false,
            ),
            true,
            true,
            true,
        ),
        (
            of("amount"),
            advanced(vec![condition(Between, Some("5"), Some("9"))], false),
            true,
            true,
            false,
        ),
        (
            of("region"),
            advanced(
                vec![
                    condition(Contains, Some("a"), None),
                    condition(StartsWith, Some("b"), None),
                ],
                true,
            ),
            true,
            true,
            true,
        ),
        (
            of("region"),
            advanced(vec![condition(NotContains, Some("it's"), None)], false),
            true,
            true,
            true,
        ),
        (
            of("region"),
            advanced(vec![condition(IsNotBlank, None, None)], false),
            true,
            true,
            false,
        ),
        (
            measure("m1"),
            advanced(vec![condition(Greater, Some("5"), None)], false),
            true,
            true,
            false,
        ),
        (
            of("region"),
            advanced(vec![condition(EndsWith, Some("b"), None)], false),
            false,
            false,
            false,
        ),
        (of("region"), top, true, false, false),
        (of("day"), relative(RelativePeriod::Last), true, true, false),
        (
            of("day"),
            relative(RelativePeriod::This),
            false,
            false,
            false,
        ),
        (
            of("day"),
            relative(RelativePeriod::Next),
            false,
            false,
            false,
        ),
        (of("region"), FilterKind::All, true, true, true),
    ];
    for (field, kind, on_visual, on_page, read) in all {
        let f = filter(field, kind);
        let mut m = model(visual(def("card"), json!({})));
        m.report.pages[0].visuals[0].filters = vec![f.clone()];
        m.report.pages[0].settings.filters = vec![f.clone()];
        let files = files(&m);
        schemas::validate(files.iter().filter(|(p, _)| p.starts_with("definition/")));
        let page: Value =
            serde_json::from_str(&files[&format!("definition/pages/{PAGE}/page.json")]).unwrap();
        let v = visual_of(&files);
        for (at, carried) in [(&v, on_visual), (&page, on_page)] {
            let said = at["filterConfig"]["filters"][0].get("filter").is_some();
            assert_eq!(said, carried && f.is_active(), "{f:?}: {at}");
        }
        let notes = check(&m, vec![], true);
        let named: Vec<_> = notes.iter().map(|n| n.visual.is_some()).collect();
        let mut expected = Vec::new();
        expected.extend((!on_page).then_some(false));
        expected.extend((!on_visual).then_some(true));
        assert_eq!(named, expected, "{f:?}");
        if read {
            let r = read_pbir(&base(), &files, &mut vec![]).unwrap();
            assert_eq!(r.pages[0].settings.filters[0].filter, f.filter);
            assert_eq!(r.pages[0].visuals[0].filters[0].filter, f.filter);
        }
    }
}

/// The shape a file of Power BI's has for the most of something.
#[test]
fn a_top_n_filter_is_a_query_of_its_own() {
    let mut m = model(visual(def("table"), json!({})));
    let by = measure("m1");
    m.report.pages[0].visuals[0].filters = vec![filter(
        of("region"),
        FilterKind::TopN {
            count: 5,
            bottom: true,
            by,
        },
    )];
    let v = visual_of(&files(&m));
    let f = &v["filterConfig"]["filters"][0];
    assert_eq!(f["type"], json!("TopN"));
    let source = json!({ "SourceRef": { "Source": "t" } });
    let region = json!({ "Column": { "Expression": source, "Property": "Region" } });
    let query = json!({
        "Version": 2,
        "From": [{ "Name": "t", "Entity": "Sales", "Type": 0 }],
        "Select": [{ "Column": region["Column"], "Name": "field" }],
        "OrderBy": [{ "Direction": 1, "Expression": { "Measure": { "Expression": source, "Property": "Revenue" } } }],
        "Top": 5,
    });
    assert_eq!(
        f["filter"],
        json!({
            "Version": 2,
            "From": [
                { "Name": "subquery", "Expression": { "Subquery": { "Query": query } }, "Type": 2 },
                { "Name": "t", "Entity": "Sales", "Type": 0 },
            ],
            "Where": [{ "Condition": { "In": { "Expressions": [region], "Table": { "SourceRef": { "Source": "subquery" } } } } }],
        })
    );
}

/// A page whose slicer has a choice, whose chart shows a tooltip page and doesn't answer
/// to the slicer, and a bookmark of it all.
fn told() -> Model {
    let mut slicer = visual(def("slicer"), json!({}));
    slicer.selection = Some(FilterKind::Basic {
        values: vec![Some("North".into())],
        exclude: false,
    });
    let mut chart = visual(
        def("columnChart"),
        json!({ "tooltip": { "page": OTHER }, "analytics": { "average": true, "trend": true, "constant": true, "constantValue": 5 } }),
    );
    chart.id = "44444444-4444-4444-8444-444444444444".into();
    let state = |v: &Visual, selection, sort| VisualState {
        filters: vec![],
        selection,
        sort,
        drill: v.drill.clone(),
    };
    let sort = VisualSort {
        role: "values".into(),
        index: 0,
        descending: true,
    };
    let kept = [
        (
            slicer.id.clone(),
            state(&slicer, slicer.selection.clone(), None),
        ),
        (chart.id.clone(), state(&chart, None, Some(sort))),
    ];
    let mut m = model(slicer);
    m.report.pages[1].settings.tooltip = true;
    m.report.pages[0].settings.interactions = vec![Interaction {
        source: VISUAL.into(),
        target: chart.id.clone(),
        kind: InteractionKind::None,
    }];
    m.report.pages[0].visuals.push(chart);
    let page_filter = filter(
        of("region"),
        FilterKind::Basic {
            values: vec![Some("South".into())],
            exclude: false,
        },
    );
    m.report.bookmarks = vec![Bookmark {
        id: "b-1".into(),
        name: "North".into(),
        page: PAGE.into(),
        report_filters: vec![],
        page_filters: vec![page_filter],
        visuals: kept.into(),
    }];
    m
}

#[test]
fn choices_interactions_tooltips_and_bookmarks_are_carried() {
    let m = told();
    assert_eq!(what(&check(&m, vec![], true)), []);
    let files = files(&m);
    schemas::validate(files.iter().filter(|(p, _)| p.starts_with("definition/")));
    // Read back without charted's annotations.
    let back = read_pbir(&base(), &files, &mut vec![]).unwrap();
    let (was, is) = (&m.report.pages[0], &back.pages[0]);
    assert_eq!(is.visuals[0].selection, was.visuals[0].selection);
    assert_eq!(is.settings.interactions, was.settings.interactions);
    let (was, is) = (&m.report.bookmarks[0], &back.bookmarks[0]);
    assert_eq!(is.page_filters, was.page_filters);
    assert_eq!(is.visuals, was.visuals);

    let path = format!(
        "definition/pages/{PAGE}/visuals/{}/visual.json",
        back.pages[0].visuals[1].id
    );
    let chart: Value = serde_json::from_str(&files[&path]).unwrap();
    let tip = &chart["visual"]["visualContainerObjects"]["visualTooltip"][0]["properties"];
    assert_eq!(
        tip["section"]["expr"]["Literal"]["Value"],
        json!(format!("'{OTHER}'"))
    );
    let line = &chart["visual"]["objects"]["referenceLine"][0];
    assert_eq!(
        line["selector"],
        json!({ "metadata": "Sales.Revenue", "id": "1" })
    );
    assert_eq!(
        line["properties"]["value"]["expr"],
        json!({ "Aggregation": { "Expression": { "SelectRef": { "ExpressionName": "Sales.Revenue" } }, "Function": 1 } })
    );
    let dictionary = dictionary();
    assert_eq!(unknown(&dictionary, &chart).collect::<Vec<_>>(), [""; 0]);
}

/// Every filter of Power BI's own files says its type, also one that filters nothing, and a
/// page to drill through to says what it is.
#[test]
fn every_filter_has_a_type() {
    let relative = FilterKind::RelativeDate {
        period: RelativePeriod::This,
        count: 1,
        unit: DateUnit::Months,
    };
    for (field, kind, ty) in [
        (of("region"), FilterKind::All, "Categorical"),
        (measure("m1"), FilterKind::All, "Advanced"),
        (of("day"), relative, "RelativeDate"),
    ] {
        let mut m = model(visual(def("card"), json!({})));
        m.report.pages[0].visuals[0].filters = vec![filter(field, kind)];
        let v = visual_of(&files(&m));
        assert_eq!(v["filterConfig"]["filters"][0]["type"], json!(ty));
    }
    let mut m = model(visual(def("card"), json!({})));
    m.report.pages[0].settings.drillthrough = vec![of("region")];
    let files = files(&m);
    schemas::validate(files.iter().filter(|(p, _)| p.starts_with("definition/")));
    let page = &files[&format!("definition/pages/{PAGE}/page.json")];
    let page: Value = serde_json::from_str(page).unwrap();
    assert_eq!(page["type"], json!("Drillthrough"));
    assert_eq!(
        page["filterConfig"]["filters"][0]["type"],
        json!("Categorical")
    );
}

/// The newer header and tooltips of visuals are settings of the report. An empty one has none:
/// the answers recorded from Power BI hang on the files of such a report.
#[test]
fn a_report_with_visuals_says_its_settings() {
    let settings = |m: &Model| {
        let report: Value = serde_json::from_str(&files(m)["definition/report.json"]).unwrap();
        report.get("settings").cloned()
    };
    let some = settings(&model(visual(def("card"), json!({})))).unwrap();
    assert_eq!(some["useStylableVisualContainerHeader"], json!(true));
    assert_eq!(settings(&base()), None);
}

/// Power BI doesn't colour a line by a colour said for the whole chart, only by one said
/// for its measure.
#[test]
fn the_color_of_a_line_is_said_for_its_measure() {
    let red = json!({ "colors": { "fill": "#ff0000" } });
    let of_measure = |v: &Value| {
        let entries = v["visual"]["objects"]["dataPoint"].as_array().unwrap();
        let said = |e: &&Value| e["selector"] == json!({ "metadata": "Sales.Revenue" });
        let own: Vec<_> = entries.iter().filter(said).collect();
        assert!(own.len() < 2, "{own:?}");
        own.first()
            .map(|e| e["properties"]["fill"]["solid"]["color"]["expr"]["Literal"]["Value"].clone())
    };
    for ty in ["lineChart", "areaChart"] {
        let v = visual_of(&files(&model(visual(def(ty), red.clone()))));
        assert_eq!(of_measure(&v), Some(json!("'#ff0000'")), "{ty}");
    }
    let bars = visual_of(&files(&model(visual(def("columnChart"), red.clone()))));
    assert_eq!(of_measure(&bars), None);
    // A colour of its own goes first, and several lines have the theme's.
    let mut own = red.clone();
    own["pointColors"] = json!({ "m:t:m1|": "#00ff00" });
    let v = visual_of(&files(&model(visual(def("lineChart"), own))));
    assert_eq!(of_measure(&v), Some(json!("'#00ff00'")));
    let mut two = visual(def("lineChart"), red);
    two.roles.get_mut("values").unwrap().push(measure("m2"));
    let m = model(two);
    assert_eq!(of_measure(&visual_of(&files(&m))), None);
    // Nothing of it is left behind in charted's own report.
    let kept: Files = report_files(&m).into_iter().collect();
    let back = read_pbir(&base(), &kept, &mut vec![]).unwrap();
    assert_eq!(back.pages[0].visuals[0], m.report.pages[0].visuals[0]);
}

/// The constant line is on the axis of the values, which is the horizontal one of bars.
#[test]
fn a_constant_line_goes_along_on_bars_too() {
    for ty in ["columnChart", "barChart", "stackedBarChart"] {
        let line = json!({ "analytics": { "constant": true, "constantValue": 5 } });
        let m = model(visual(def(ty), line));
        assert_eq!(what(&check(&m, vec![], true)), [], "{ty}");
        let v = visual_of(&files(&m));
        let line = &v["visual"]["objects"]["y1AxisReferenceLine"][0];
        assert_eq!(line["selector"], json!({ "id": "1" }), "{ty}");
        assert_eq!(
            line["properties"]["value"]["expr"]["Literal"]["Value"],
            json!("5D")
        );
    }
}

/// Every gradient Power BI writes says what a blank is coloured as.
#[test]
fn a_gradient_says_what_blanks_are() {
    let rule = json!({ "mode": "gradient", "field": null, "min": { "kind": "lowest", "value": 0 }, "max": { "kind": "highest", "value": 0 }, "mid": null, "minColor": "#ffffff", "maxColor": "#ff0000", "rules": [] });
    let table = json!({ "conditionalFormatting": { "m:t:m1|": { "background": rule } } });
    let mut v = visual(def("table"), table);
    v.roles = [("columns".to_string(), vec![measure("m1")])].into();
    let v = visual_of(&files(&model(v)));
    let values = v["visual"]["objects"]["values"].as_array().unwrap();
    let fill = values.iter().find_map(|e| {
        e.pointer("/properties/backColor/solid/color/expr/FillRule/FillRule/linearGradient2")
    });
    assert_eq!(
        fill.unwrap()["nullColoringStrategy"],
        json!({ "strategy": { "Literal": { "Value": "'noColor'" } } })
    );
}

/// Power BI has a tooltip of its own on a button that goes somewhere.
#[test]
fn a_button_without_a_tooltip_has_none_there() {
    let button = |tooltip: &str, id: &str| {
        let action = json!({ "action": { "type": "back", "tooltip": tooltip } });
        let mut v = visual(def("actionButton"), action);
        v.id = id.into();
        let v = visual_of(&files(&model(v)));
        v["visual"]["visualContainerObjects"]["visualLink"][0]["properties"].clone()
    };
    let none = button("", VISUAL);
    assert_eq!(
        none["showDefaultTooltip"],
        json!({ "expr": { "Literal": { "Value": "false" } } })
    );
    assert_eq!(none["show"]["expr"]["Literal"]["Value"], json!("true"));
    let some = button("Go back", VISUAL);
    assert_eq!(some.get("showDefaultTooltip"), None);
    // One that came from Power BI goes back as it came.
    let theirs = button("", "143a9f40e6397414f4d5");
    assert_eq!(theirs.get("showDefaultTooltip"), None);
}

/// What the base theme says of visuals and charted draws otherwise is said against it.
#[test]
fn the_theme_answers_the_base_theme() {
    let files = files(&model(visual(def("lineChart"), json!({}))));
    let theme = theme_of(&files);
    let all = &theme["visualStyles"]["*"]["*"];
    assert_eq!(all["title"][0]["titleWrap"], json!(false));
    assert_eq!(all["legend"][0]["showTitle"], json!(false));
    assert_eq!(all["smallMultiplesLayout"][0]["gridLineShow"], json!(false));
    let page = json!({ "solid": { "color": theme["background"] } });
    assert_eq!(
        theme["visualStyles"]["page"]["*"]["outspace"][0]["color"],
        page
    );
    // In words Microsoft's schema has.
    let known = dictionary();
    for (object, entries) in all.as_object().unwrap() {
        for name in entries[0].as_object().unwrap().keys() {
            let has = |t: &str| known[t][object].get(name).is_some();
            assert!(has("*") || has("lineChart"), "{object}.{name}");
        }
    }
}

/// Every report of Power BI's names a base theme: one made here a plain one that every
/// Desktop reading this format has, one from Power BI its own, and one that came without
/// goes back without.
#[test]
fn a_report_names_a_base_theme() {
    let made = model(visual(def("card"), json!({})));
    let base_of = |m: &Model| {
        let files = files(m);
        schemas::validate(files.iter().filter(|(p, _)| p.starts_with("definition/")));
        let report: Value = serde_json::from_str(&files["definition/report.json"]).unwrap();
        let theme = report["themeCollection"].get("baseTheme").cloned();
        let shared = report["resourcePackages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == "SharedResources");
        (theme, shared.map(|p| p["items"].clone()), files)
    };
    let (theme, items, files) = base_of(&made);
    assert_eq!(
        theme.unwrap(),
        json!({ "name": "CY24SU10", "reportVersionAtImport": "5.61", "type": "SharedResources" })
    );
    assert_eq!(
        items.unwrap(),
        json!([{ "name": "CY24SU10", "path": "BaseThemes/CY24SU10.json", "type": "BaseTheme" }])
    );
    assert!(!files.keys().any(|p| p.contains("BaseThemes")));

    let mut theirs = made.clone();
    theirs.report.pages[0].id = "ReportSection1".into();
    assert_eq!(base_of(&theirs).0, None);
    theirs.report.base_theme = Some("Fluent2-CY26SU08".into());
    let (theme, _, files) = base_of(&theirs);
    assert_eq!(theme.unwrap()["name"], json!("Fluent2-CY26SU08"));
    // Read back from Power BI's own words, and from charted's.
    let kept: Files = report_files(&theirs).into_iter().collect();
    for files in [files, kept] {
        let back = read_pbir(&base(), &files, &mut vec![]).unwrap();
        assert_eq!(back.base_theme, theirs.report.base_theme);
    }
    // charted's own report has none of its own, and a name that isn't one is dropped.
    let kept: Files = report_files(&made).into_iter().collect();
    let back = read_pbir(&base(), &kept, &mut vec![]).unwrap();
    assert_eq!(back.base_theme, None);
    let mut odd = self::files(&theirs);
    let report = odd.get_mut("definition/report.json").unwrap();
    *report = report.replace("Fluent2-CY26SU08", "../../up");
    let back = read_pbir(&base(), &odd, &mut vec![]).unwrap();
    assert_eq!(back.base_theme, None);
}

/// Beside a dark page the filter pane would be white, and every other row of a table have
/// dark text.
#[test]
fn a_dark_theme_is_dark_all_over() {
    let styles = |background: &str| {
        let mut m = model(visual(def("card"), json!({})));
        m.report.theme = Some(ReportTheme {
            name: "Mine".into(),
            json: json!({ "name": "Mine", "background": background, "backgroundLight": "#202020", "foreground": "#eeeeee" }),
        });
        theme_of(&files(&m))["visualStyles"].clone()
    };
    let all = styles("#101010");
    let dark = &all["page"]["*"];
    let color = |c: &str| json!({ "solid": { "color": c } });
    let own = &dark["outspacePane"][0];
    assert_eq!(own["backgroundColor"], color("#202020"));
    assert_eq!(own["foregroundColor"], color("#eeeeee"));
    let cards = dark["filterCard"].as_array().unwrap();
    let states: Vec<_> = cards.iter().map(|c| c["$id"].as_str().unwrap()).collect();
    assert_eq!(states, ["Applied", "Available"]);
    for table in ["tableEx", "pivotTable"] {
        let values = &all[table]["*"]["values"][0];
        for row in ["fontColorPrimary", "fontColorSecondary"] {
            assert_eq!(values[row], color("#eeeeee"), "{table} {row}");
        }
    }
    assert_eq!(
        all["pivotTable"]["*"]["rowHeaders"][0]["fontColor"],
        color("#eeeeee")
    );
    // The base theme has colours of its own for each class of text, which are dark.
    let mut m = model(visual(def("card"), json!({})));
    m.report.theme = Some(ReportTheme {
        name: "Mine".into(),
        json: json!({ "name": "Mine", "background": "#101010", "foreground": "#eeeeee", "textClasses": { "title": { "fontSize": 20 }, "label": { "fontFace": "Georgia" } } }),
    });
    let text = theme_of(&files(&m))["textClasses"].clone();
    for class in ["callout", "title", "header", "label"] {
        assert_eq!(text[class]["color"], json!("#eeeeee"), "{class}");
        assert_eq!(text[class]["fontFace"], json!("Georgia"), "{class}");
    }
    assert_eq!(text["title"]["fontSize"], json!(20));
    let light = styles("#ffffff");
    assert_eq!(light["page"]["*"].get("outspacePane"), None);
}

/// Power BI scrolls text that a box is too low for, however wide it is. The heights are
/// those measured in the Power BI Service, with 5 pixels free above and below.
#[test]
fn text_higher_than_its_box_is_named() {
    let noted = |content: &str, points: f64, height: f64| {
        let text = json!({ "text": { "content": content, "fontSize": points / 0.75 } });
        let mut v = visual(def("textbox"), text);
        v.position.height = height;
        let notes = check(&model(v), vec![], true);
        let is = notes.iter().any(|n| n.what == "Text higher than its box");
        assert_eq!(notes.len(), usize::from(is), "{notes:?}");
        is
    };
    for (points, least) in [
        (8.0, 27.0),
        (10.0, 27.0),
        (12.0, 31.0),
        (14.0, 35.0),
        (18.0, 42.0),
        (24.0, 53.0),
    ] {
        assert!(!noted("Hpg", points, least), "{points}pt in {least}");
        assert!(noted("Hpg", points, least - 3.0), "{points}pt, 3 less");
    }
    assert!(noted("One\nTwo", 12.0, 31.0));
    assert!(noted("# Large", 12.0, 31.0));
    assert!(noted("One [large]{size=60} word", 12.0, 31.0));
}

/// Each thing Power BI has nothing for, and where the report says it is.
#[test]
fn what_is_left_is_named_with_its_place() {
    let mut m = told();
    let rule = json!({ "mode": "rules", "field": null, "min": null, "max": null, "mid": null, "rules": [{ "from": 0, "to": 50, "unit": "percent", "color": "#FF0000" }] });
    let mut table = visual(
        def("table"),
        json!({
            "title": { "text": "Best sellers", "fontFamily": "Fraunces" },
            "conditionalFormatting": { "c:t:region|": { "background": rule, "icons": rule } },
            "from": { "tomorrow": 1 },
        }),
    );
    table.id = "55555555-5555-4555-8555-555555555555".into();
    table.roles = [("columns".to_string(), vec![of("region")])].into();
    let mut tree = visual(def("treemap"), json!({ "tooltip": { "page": PAGE } }));
    tree.drill = vec![DrillStep::Into {
        keys: vec![Some("North".into())],
    }];
    m.report.pages[1].visuals = vec![table, tree];
    m.report.pages[0].visuals[0].selection = Some(FilterKind::RelativeDate {
        period: RelativePeriod::Next,
        count: 1,
        unit: DateUnit::Days,
    });
    let notes = check(&m, vec![], true);
    let at: Vec<_> = notes
        .iter()
        .map(|n| {
            let title = n.visual.as_ref().map(|v| v.title.as_str());
            (
                n.page.as_deref(),
                title,
                n.what.as_str(),
                n.names.join(", "),
            )
        })
        .collect();
    let two = Some("Two");
    let best = Some("Best sellers");
    let none = String::new;
    assert_eq!(
        at,
        [
            (
                Some("One"),
                Some("Region"),
                "What the slicer has chosen",
                none()
            ),
            (
                two,
                best,
                "A setting this version doesn't export",
                "from.tomorrow".into()
            ),
            (two, best, "A color rule", "Region".into()),
            (two, best, "Icons in cells", "Region".into()),
            (
                two,
                Some("Region"),
                "What the visual is drilled into",
                none()
            ),
            (two, Some("Region"), "The page shown as its tooltip", none()),
            (
                None,
                None,
                "Fonts Power BI doesn't come with",
                "Fraunces".into()
            ),
        ]
    );
    assert!(notes.iter().all(|n| n.level == ExportLevel::Different));
}

/// What makes Power BI refuse a whole model comes first.
#[test]
fn names_power_bi_refuses_are_told() {
    let mut m = base();
    assert!(check(&m, vec![], false).is_empty());
    m.tables[0].measures[0].name = "AMOUNT".into();
    m.tables[0].measures[1].name = "amount".into();
    let notes = check(&m, vec![], false);
    assert!(notes.iter().all(|n| n.level == ExportLevel::Refused));
    assert_eq!(
        what(&notes),
        [
            (
                "A measure with the name of a column",
                vec!["Sales[AMOUNT]", "Sales[amount]"]
            ),
            (
                "Measures with one name",
                vec!["Sales[AMOUNT]", "Sales[amount]"]
            ),
        ]
    );
}

/// Power BI opens the model, but the formula is an error there: every kind of formula is
/// looked at, and one that charted couldn't compute either.
#[test]
fn variables_power_bi_refuses_are_told() {
    let mut m = base();
    m.tables[0].measures[0].expression = "VAR total = 1 RETURN total".into();
    assert!(check(&m, vec![], false).is_empty());
    m.tables[0].measures[0].expression = "VAR top = 1 VAR beløb = 2 RETURN top + beløb".into();
    m.tables[0].measures[1].expression = "VAR all = 1 RETURN all".into();
    let mut calc = column("calc", "Calc", DataType::Double);
    calc.kind = ColumnKind::Calculated {
        expression: "VAR key = 1 RETURN key".into(),
        language: Default::default(),
    };
    m.tables[0].columns.push(calc);
    let role = serde_json::from_value(json!({
        "id": "r", "name": "North",
        "filters": [{ "table": m.tables[0].id, "expression": "VAR name = 1 RETURN name = 1" }],
    }));
    m.roles.push(role.unwrap());
    let notes = check(&m, vec![], false);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].what, "Variable names Power BI doesn't accept");
    assert_eq!(notes[0].level, ExportLevel::Different);
    let of = |i: usize| m.tables[0].measures[i].name.clone();
    assert_eq!(
        notes[0].names,
        [
            "Sales[Calc]: key".to_string(),
            format!("Sales[{}]: top", of(0)),
            format!("Sales[{}]: beløb", of(0)),
            format!("Sales[{}]: all", of(1)),
            "Sales (North): name".into(),
        ]
    );
}

/// Whoever exports made-up rows is told which tables have them, before anything else but
/// what stops the export.
#[test]
fn tables_with_made_up_rows_are_named() {
    let mut m = model(visual(
        def("card"),
        json!({ "label": { "position": "above" } }),
    ));
    m.tables[0].measures[1].name = "Day".into();
    let notes = check(&m, vec!["Sales".into(), "Store".into()], true);
    let levels: Vec<_> = notes.iter().map(|n| n.level).collect();
    use ExportLevel::{Data, Different, Refused};
    assert_eq!(levels, [Refused, Data, Different]);
    assert_eq!(notes[1].what, "Tables with made-up rows");
    assert_eq!(notes[1].names, ["Sales", "Store"]);
}

/// The app shows a report's sentences in its own language.
#[test]
fn every_sentence_is_translated() {
    for language in ["da", "ar"] {
        let path = format!("{}/../../i18n/{language}.json", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).unwrap();
        let words: BTreeMap<String, Value> = serde_json::from_str(&text).unwrap();
        let missing: BTreeSet<_> = charted_tmdl::pbir::texts()
            .into_iter()
            .filter(|t| !words.contains_key(*t))
            .collect();
        assert!(
            missing.is_empty(),
            "i18n/{language}.json lacks {missing:#?}"
        );
    }
}

// --- What a first look in Power BI Desktop showed (December 2026) ----------------------

fn literal<'a>(v: &'a Value, object: &str, name: &str) -> Option<&'a str> {
    let list = v["visual"]["objects"][object].as_array()?;
    let of = |e: &'a Value| {
        e["properties"]
            .get(name)?
            .pointer("/expr/Literal/Value")?
            .as_str()
    };
    list.iter().find_map(of)
}

/// The colour of a part of a table: a colour, or `theme` and a number.
fn back(v: &Value, object: &str, name: &str) -> Option<String> {
    let list = v["visual"]["objects"][object].as_array()?;
    list.iter()
        .filter(|e| e.get("selector").is_none())
        .find_map(|e| {
            let expr = e["properties"].get(name)?.pointer("/solid/color/expr")?;
            let own = expr.pointer("/Literal/Value").and_then(Value::as_str);
            let theme = expr
                .pointer("/ThemeDataColor/ColorId")
                .and_then(Value::as_u64);
            own.map(str::to_string)
                .or(theme.map(|n| format!("theme{n}")))
        })
}

fn widths(v: &Value) -> Vec<f64> {
    let list = v["visual"]["objects"]["columnWidth"].as_array();
    let width = |e: &Value| {
        let w = e["properties"]["value"]["expr"]["Literal"]["Value"].as_str()?;
        w.trim_end_matches('D').parse().ok()
    };
    list.into_iter().flatten().filter_map(width).collect()
}

fn with_columns(ty: &str, width: f64, columns: &[(&str, f64)]) -> Visual {
    let formats: serde_json::Map<String, Value> = (columns.iter())
        .map(|(c, w)| (format!("c:t:{c}|"), json!({ "width": w })))
        .collect();
    let mut v = visual(def(ty), json!({ "columnFormats": formats }));
    v.position.width = width;
    let none = json!({ "show": false, "border": false });
    v.objects.insert("background".into(), none);
    let role = if ty == "matrix" { "rows" } else { "columns" };
    v.roles = [(
        role.to_string(),
        columns.iter().map(|(c, _)| of(c)).collect(),
    )]
    .into();
    v
}

/// Power BI keeps 11 pixels round a table's columns and 10 for a bar beside its rows. Columns
/// wider than the rest had a bar under them that covered the only row.
#[test]
fn columns_with_widths_fit_their_visual() {
    let shown = |v: &Visual| widths(&visual_of(&files(&model(v.clone()))));
    let wide = with_columns("table", 300.0, &[("region", 150.0), ("day", 150.0)]);
    assert_eq!(shown(&wide), [139.0, 139.0]);
    // Enough room, and as much more as is meant to be scrolled to: as they are.
    let fits = with_columns("table", 300.0, &[("region", 100.0), ("day", 178.0)]);
    assert_eq!(shown(&fits), [178.0, 100.0]);
    let scrolls = with_columns("table", 300.0, &[("region", 400.0), ("day", 150.0)]);
    assert_eq!(shown(&scrolls), [150.0, 400.0]);
    // The fields of a matrix' rows are in one column: the first's width counts.
    let matrix = with_columns("matrix", 300.0, &[("region", 278.0), ("day", 278.0)]);
    assert_eq!(shown(&matrix), [278.0, 278.0]);
    let mut theirs = wide.clone();
    theirs.id = "143a9f40e6397414f4d5".into();
    assert_eq!(shown(&theirs), [150.0, 150.0]);
    // charted's own come back as they were, and one changed in Power BI as it is there.
    let m = model(wide);
    let mut kept: Files = report_files(&m).into_iter().collect();
    let back = read_pbir(&base(), &kept, &mut vec![]).unwrap();
    assert_eq!(back.pages[0].visuals, m.report.pages[0].visuals);
    let path = kept.keys().find(|p| p.ends_with("visual.json")).unwrap();
    let path = path.clone();
    let mut v: Value = serde_json::from_str(&kept[&path]).unwrap();
    v["visual"]["objects"]["columnWidth"][0]["properties"]["value"]["expr"]["Literal"]["Value"] =
        json!("90D");
    kept.insert(path, v.to_string());
    let back = read_pbir(&base(), &kept, &mut vec![]).unwrap();
    let formats = &back.pages[0].visuals[0].objects["columnFormats"];
    let of = |c: &str| formats[format!("c:t:{c}|")]["width"].as_f64();
    let mut now = [of("region"), of("day")];
    now.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(now, [Some(90.0), Some(150.0)]);
}

/// A table fills its visual here until a column has a width, and Power BI's stays as narrow as
/// its text unless told.
#[test]
fn a_table_without_widths_grows_to_fit() {
    let grows = |v: Visual| {
        let v = visual_of(&files(&model(v)));
        literal(&v, "columnHeaders", "columnAdjustment").map(str::to_string)
    };
    for ty in ["table", "matrix"] {
        let grow = Some("'growToFit'".to_string());
        assert_eq!(grows(visual(def(ty), json!({}))), grow, "{ty}");
        let sized = with_columns(ty, 300.0, &[("region", 100.0)]);
        assert_eq!(grows(sized), None, "{ty}");
        let mut theirs = visual(def(ty), json!({}));
        theirs.id = "143a9f40e6397414f4d5".into();
        assert_eq!(grows(theirs), None, "{ty}");
    }
    let fixed = visual(def("matrix"), json!({ "grid": { "columns": "fixed" } }));
    assert_eq!(grows(fixed), Some("'fixedWidth'".into()));
}

/// The cells of a table have no colour here, and always one in Power BI: that of what is
/// behind them.
#[test]
fn the_rows_of_a_table_have_the_colour_behind_them() {
    let none = json!({ "background": { "show": false } });
    let parts = |m: &Model| {
        let v = visual_of(&files(m));
        let names = [
            ("columnHeaders", "backColor"),
            ("values", "backColorPrimary"),
            ("values", "backColorSecondary"),
            ("total", "backColor"),
            ("rowHeaders", "backColor"),
        ];
        names.map(|(o, p)| back(&v, o, p))
    };
    let all = |c: &str, ty: &str| {
        let c = Some(c.to_string());
        let (total, rows) = match ty {
            "table" => (c.clone(), None),
            _ => (None, c.clone()),
        };
        [c.clone(), c.clone(), c, total, rows]
    };
    for ty in ["table", "matrix"] {
        // On a background of its own, the theme says it. Its name for the headers and the
        // totals of all tables was missing: they had the page's.
        let m = model(visual(def(ty), json!({})));
        assert_eq!(parts(&m), [None, None, None, None, None], "{ty}");
        let styles = theme_of(&files(&m))["visualStyles"].clone();
        let card = &styles["*"]["*"]["background"][0]["color"];
        let theirs = if ty == "table" {
            "tableEx"
        } else {
            "pivotTable"
        };
        assert_eq!(&styles[theirs]["*"]["values"][0]["backColorPrimary"], card);
        assert_eq!(&styles[theirs]["*"]["columnHeaders"][0]["backColor"], card);

        // On the page, in the theme's colour, whichever is picked later.
        let mut m = model(visual(def(ty), none.clone()));
        assert_eq!(parts(&m), all("theme0", ty), "{ty}");
        // On a page with a colour, and through a background of its own.
        m.report.pages[0].settings.background = Some(Backdrop {
            color: Some("#000000".into()),
            ..Default::default()
        });
        assert_eq!(parts(&m), all("'#000000'", ty), "{ty}");
        let half = json!({ "background": { "color": "#ffffff", "transparency": 50 } });
        m.report.pages[0].visuals[0].objects = serde_json::from_value(half).unwrap();
        assert_eq!(parts(&m), all("'#808080'", ty), "{ty}");
        m.report.pages[0].visuals[0].objects = serde_json::from_value(none.clone()).unwrap();

        // On a shape, when it is under all of it.
        let mut shape = visual(def("shape"), json!({ "shape": { "fill": "#abcdef" } }));
        shape.id = OTHER.into();
        m.report.pages[0].visuals.insert(0, shape);
        let table = |m: &Model| {
            let mut m = m.clone();
            // The one file looked at is the table's.
            let shape = m.report.pages[0].visuals.remove(0);
            let files: Files = {
                let mut both = m.clone();
                both.report.pages[0].visuals.insert(0, shape);
                files(&both)
            };
            let own = files
                .iter()
                .filter(|(p, _)| !p.contains(OTHER) || !p.ends_with("visual.json"));
            let v = visual_of(&own.map(|(p, t)| (p.clone(), t.clone())).collect());
            back(&v, "values", "backColorPrimary")
        };
        assert_eq!(table(&m), Some("'#abcdef'".into()), "{ty}");
        m.report.pages[0].visuals[0].position.height = 20.0;
        assert_eq!(table(&m), Some("'#000000'".into()), "{ty}");
    }
    // A colour of its own stays, for every row until told otherwise.
    let own = json!({ "background": { "show": false }, "cells": { "background": "#112233" } });
    let m = model(visual(def("table"), own));
    let got = parts(&m);
    assert_eq!(got[1], Some("'#112233'".into()));
    assert_eq!(got[2], Some("'#112233'".into()));
    // charted's own comes back without any of it.
    let kept: Files = report_files(&m).into_iter().collect();
    let back = read_pbir(&base(), &kept, &mut vec![]).unwrap();
    assert_eq!(back.pages[0].visuals, m.report.pages[0].visuals);
}

fn seen_as(v: Visual, shown: charted_tmdl::pbir::Shown) -> (Value, Model) {
    let m = model(v);
    let seen = [(VISUAL.to_string(), shown)].into();
    let kept = charted_tmdl::pbir::report_files_in(&m, None, &seen);
    let kept: Files = kept.into_iter().collect();
    schemas::validate(kept.iter().filter(|(p, _)| p.starts_with("definition/")));
    // Whatever the data said, charted's own report comes back.
    let back = read_pbir(&base(), &kept, &mut vec![]).unwrap();
    assert_eq!(back.pages[0].visuals, m.report.pages[0].visuals);
    let v = visual_of(&kept);
    let wrong: Vec<String> = unknown(&dictionary(), &v).collect();
    assert_eq!(wrong, [""; 0]);
    (v, m)
}

/// Small charts have as many columns and rows here as there are charts for: Power BI drew two
/// rows for five charts side by side.
#[test]
fn small_charts_have_the_rows_they_have_here() {
    let grid = |panels: usize, columns: Value| {
        let v = visual(def("lineChart"), json!({ "smallMultiples": columns }));
        let shown = charted_tmdl::pbir::Shown {
            panels: Some(panels),
            ..Default::default()
        };
        let (v, _) = seen_as(v, shown);
        let of = |n: &str| {
            literal(&v, "smallMultiplesLayout", n)
                .unwrap_or("")
                .to_string()
        };
        [of("columnCount"), of("rowCount")]
    };
    assert_eq!(grid(5, json!({ "columns": 5 })), ["5L", "1L"]);
    assert_eq!(grid(5, json!({})), ["3L", "2L"]);
    assert_eq!(grid(2, json!({})), ["2L", "1L"]);
    assert_eq!(grid(100, json!({ "columns": 6 })), ["6L", "6L"]);
    // Without the data nothing is said of the rows.
    let v = visual_of(&files(&model(visual(def("lineChart"), json!({})))));
    assert_eq!(literal(&v, "smallMultiplesLayout", "rowCount"), None);
}

/// Units and decimals left on automatic: said where Power BI's choice is another, and only
/// then.
#[test]
fn numbers_read_as_they_do_here() {
    let shown = |values: &[f64]| charted_tmdl::pbir::Shown {
        largest: [("values".to_string(), values.to_vec())].into(),
        ..Default::default()
    };
    let of = |ty: &str, objects: Value, values: &[f64], object: &str| {
        let mut v = visual(def(ty), objects);
        while v.roles["values"].len() < values.len() {
            v.roles.get_mut("values").unwrap().push(measure("m2"));
        }
        let (v, _) = seen_as(v, shown(values));
        let of = |n: &str| literal(&v, object, n).unwrap_or("").to_string();
        [of("labelDisplayUnits"), of("labelPrecision")]
    };
    // "$620.3K" for "$620K"; the unit follows the data in both.
    let card = |n: f64| of("card", json!({}), &[n], "labels");
    assert_eq!(card(620_347.0), ["0D", "1L"]);
    assert_eq!(card(8_316.0), ["0D", ""]);
    assert_eq!(card(0.378), ["0D", ""]);
    let set = json!({ "callout": { "displayUnits": "M", "decimals": "3" } });
    assert_eq!(of("card", set, &[620_347.0], "labels"), ["1000000D", "3L"]);

    let labels = json!({ "dataLabels": { "show": true } });
    let chart = |n: &[f64], o: &str| of("columnChart", labels.clone(), n, o);
    // Power BI goes over to millions at a tenth of one: "$0.3M" for "$300K".
    assert_eq!(chart(&[302_600.0], "labels"), ["1000D", "1L"]);
    assert_eq!(chart(&[302_600.0], "valueAxis"), ["1000D", ""]);
    assert_eq!(chart(&[48_000.0], "labels"), ["0D", "1L"]);
    assert_eq!(chart(&[48_000.0], "valueAxis"), ["0D", ""]);
    // The axis goes on to a hundred thousand.
    assert_eq!(chart(&[95_000.0], "valueAxis"), ["1000D", ""]);
    assert_eq!(chart(&[8_316.0], "labels"), ["1D", ""]);
    assert_eq!(chart(&[45.0], "labels"), ["0D", ""]);
    assert_eq!(chart(&[3e8], "labels"), ["1000000D", "1L"]);
    // One setting for two fields that need another each: left to Power BI.
    assert_eq!(chart(&[302_600.0, 0.4], "labels"), ["0D", ""]);
    assert_eq!(chart(&[302_600.0, 0.4], "valueAxis"), ["1000D", ""]);
    // Labels that aren't there aren't spoken of.
    assert_eq!(
        of("columnChart", json!({}), &[302_600.0], "labels"),
        ["0D", ""]
    );
}

/// Pies are ranked by value here and by name in Power BI, which gives the colours too.
#[test]
fn a_chart_without_an_order_is_ranked_as_here() {
    let sort = |ty: &str, by: &str, id: &str| {
        let mut v = visual(def(ty), json!({}));
        let role = if ty == "donutChart" {
            "legend"
        } else {
            "category"
        };
        v.roles.insert(role.into(), vec![of(by)]);
        v.id = id.into();
        let v = visual_of(&files(&model(v)));
        v["visual"]["query"].get("sortDefinition").cloned()
    };
    let by_value = sort("donutChart", "region", VISUAL).unwrap();
    assert_eq!(by_value["sort"][0]["direction"], json!("Descending"));
    assert_eq!(
        by_value["sort"][0]["field"]["Measure"]["Property"],
        json!("Revenue")
    );
    assert!(sort("columnChart", "region", VISUAL).is_some());
    // Dates and numbers keep their order, and so does what came from Power BI.
    assert_eq!(sort("columnChart", "day", VISUAL), None);
    assert_eq!(sort("lineChart", "region", VISUAL), None);
    assert_eq!(sort("donutChart", "region", "143a9f40e6397414f4d5"), None);
}

/// A visual's corners are as round as here, unless it says how round.
#[test]
fn corners_are_round() {
    let radius = |objects: Value| {
        let files = files(&model(visual(def("card"), objects)));
        let all = theme_of(&files)["visualStyles"]["*"]["*"]["border"][0]["radius"].clone();
        let own = visual_of(&files);
        let own = own["visual"]["visualContainerObjects"]["border"][0]["properties"].clone();
        (all, own["radius"]["expr"]["Literal"]["Value"].clone())
    };
    let theme = json!(12);
    assert_eq!(radius(json!({})), (theme.clone(), Value::Null));
    let zero = json!({ "background": { "radius": 0 } });
    assert_eq!(radius(zero), (theme.clone(), Value::Null));
    let own = json!({ "background": { "radius": 4 } });
    assert_eq!(radius(own), (theme, json!("4D")));
}

/// Inside a round border Power BI keeps its content further from the sides. Four headline tables
/// of 299 by 92 had two scroll bars for it; narrower columns and no padding above and below took
/// them away.
#[test]
fn a_round_border_leaves_a_table_less_room() {
    let headline = |background: Value, height: f64| {
        let mut v = with_columns("table", 299.0, &[("region", 154.0), ("day", 126.0)]);
        v.position.height = height;
        for (name, o) in [
            ("background", background),
            ("grid", json!({ "fontSize": 26, "rowLines": false })),
            ("headers", json!({ "fontSize": 13 })),
            ("title", json!({ "show": false })),
            ("totals", json!({ "show": false })),
        ] {
            v.objects.insert(name.into(), o);
        }
        v
    };
    let look = |v: Visual, rows: usize| {
        let shown = charted_tmdl::pbir::Shown {
            rows: Some(rows),
            ..Default::default()
        };
        let (v, _) = seen_as(v, shown);
        let padding = v["visual"]["visualContainerObjects"].get("padding");
        let padding = padding.map(|p| p[0]["properties"].clone());
        (widths(&v).iter().sum::<f64>(), padding)
    };
    let none = json!({ "expr": { "Literal": { "Value": "0D" } } });
    let none = Some(json!({ "top": none, "bottom": none }));
    let round = json!({ "border": true });
    let (sum, padding) = look(headline(round.clone(), 92.0), 1);
    assert!((263.0..=267.0).contains(&sum), "{sum}");
    assert_eq!(padding, none);
    // Room enough, or never enough: the padding stays.
    assert_eq!(look(headline(round.clone(), 110.0), 1).1, None);
    assert_eq!(look(headline(round, 92.0), 20).1, None);
    // Without a border there is more.
    let plain = json!({ "border": false });
    let (sum, padding) = look(headline(plain, 92.0), 1);
    assert!((275.0..=277.0).contains(&sum), "{sum}");
    assert_eq!(padding, None);
    // The sides keep theirs, and so does a visual from Power BI.
    let mut theirs = headline(json!({ "border": true }), 92.0);
    theirs.id = "143a9f40e6397414f4d5".into();
    let v = visual_of(&files(&model(theirs)));
    assert_eq!(v["visual"]["visualContainerObjects"].get("padding"), None);
}

/// The padding an export adds is no setting of anyone's: importing it again neither brings it in
/// nor tells of it.
#[test]
fn padding_of_an_export_does_not_come_back() {
    let mut v = visual(
        def("table"),
        json!({ "grid": { "fontSize": 26 }, "title": { "show": false }, "totals": { "show": false } }),
    );
    v.position.height = 108.0;
    let m = model(v);
    let kept: Files = report_files(&m).into_iter().collect();
    let v = visual_of(&kept);
    assert!(
        v["visual"]["visualContainerObjects"]
            .get("padding")
            .is_some()
    );
    let mut skipped = vec![];
    let back = read_pbir(&base(), &kept, &mut skipped).unwrap();
    assert_eq!(back.pages[0].visuals, m.report.pages[0].visuals);
    assert!(skipped.is_empty(), "{skipped:?}");
}

/// A filter on a sum goes to Power BI as one on the sum. Where Power BI has none on sums (a
/// page), or none of that kind, the report names it and nothing else is filtered.
#[test]
fn a_filter_on_a_sum_is_not_one_on_each_row() {
    let sum = Projection {
        aggregation: Some(Aggregation::Sum),
        ..of("amount")
    };
    let over = FilterKind::Advanced {
        conditions: vec![condition(FilterOp::Greater, Some("100"), None)],
        or: false,
    };
    let basic = FilterKind::Basic {
        values: vec![Some("100".into())],
        exclude: false,
    };
    let sent = |file: Value| file.pointer("/filterConfig/filters/0").cloned().unwrap();
    let named = |m: &Model| {
        what(&check(m, vec![], false))
            .iter()
            .any(|(_, items)| items.contains(&"Sales[Amount]"))
    };
    let mut m = model(visual(def("table"), json!({})));
    m.report.pages[0].visuals[0].filters = vec![filter(sum.clone(), over.clone())];
    let f = sent(visual_of(&files(&m)));
    let left = f.pointer("/filter/Where/0/Condition/Comparison/Left/Aggregation/Function");
    assert_eq!(left, Some(&json!(0)), "{f}");
    assert!(
        f.pointer("/field/Aggregation").is_some() && !named(&m),
        "{f}"
    );
    let back = read_pbir(&base(), &files(&m), &mut vec![]).unwrap();
    assert_eq!(
        back.pages[0].visuals[0].filters[0].field.aggregation,
        sum.aggregation
    );
    assert_eq!(back.pages[0].visuals[0].filters[0].filter, over);

    m.report.pages[0].visuals[0].filters = vec![filter(sum.clone(), basic)];
    let f = sent(visual_of(&files(&m)));
    assert!(f.get("filter").is_none() && named(&m), "{f}");

    m.report.pages[0].visuals[0].filters = vec![];
    m.report.pages[0].settings.filters = vec![filter(sum, over)];
    let page = files(&m);
    let page = page
        .iter()
        .find(|(p, _)| p.ends_with("page.json") && p.contains(PAGE))
        .unwrap();
    let f = sent(serde_json::from_str(page.1).unwrap());
    assert!(f.get("filter").is_none() && named(&m), "{f}");
}

/// What was changed in Power BI after charted's export is what comes back.
#[test]
fn a_filter_changed_in_power_bi_is_the_one_that_comes_back() {
    let basic = |v: &str| FilterKind::Basic {
        values: vec![Some(v.into())],
        exclude: false,
    };
    let mut m = model(visual(def("table"), json!({})));
    m.report.filters = vec![filter(of("region"), basic("East"))];
    m.report.pages[0].settings.filters = vec![filter(of("region"), basic("East"))];
    m.report.pages[0].visuals[0].filters = vec![filter(of("region"), basic("East"))];
    let edited: Files = report_files(&m)
        .into_iter()
        .map(|(p, text)| {
            let Ok(mut v) = serde_json::from_str::<Value>(&text) else {
                return (p, text);
            };
            if let Some(f) = v.get_mut("filterConfig") {
                *f = serde_json::from_str(&f.to_string().replace("'East'", "'West'")).unwrap();
            }
            (p, v.to_string())
        })
        .collect();
    let back = read_pbir(&base(), &edited, &mut vec![]).unwrap();
    let page = &back.pages[0];
    let found = [
        ("report", &back.filters),
        ("page", &page.settings.filters),
        ("visual", &page.visuals[0].filters),
    ];
    let wrong: Vec<_> = found
        .iter()
        .filter(|(_, f)| f.first().map(|f| &f.filter) != Some(&basic("West")))
        .map(|(w, f)| format!("{w}: {f:?}"))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The rest of what Power BI can change of a page and a visual, and an export nobody
/// touched, which comes back exactly.
#[test]
fn what_was_changed_in_power_bi_comes_back_and_the_rest_stays() {
    let mut m = model(visual(def("table"), json!({ "title": { "text": "Mine" } })));
    let two = vec![of("region"), measure("m1")];
    (m.report.pages[0].visuals[0].roles).insert("columns".into(), two);
    let ends = filter(
        of("region"),
        FilterKind::Advanced {
            conditions: vec![condition(FilterOp::EndsWith, Some("h"), None)],
            or: false,
        },
    );
    m.report.pages[0].visuals[0].filters = vec![ends.clone()];
    let sent: Files = report_files(&m).into_iter().collect();
    let read = |f: &Files| read_pbir(&base(), f, &mut vec![]).unwrap();
    assert_eq!(read(&sent).pages, m.report.pages);

    let edit = |suffix: &str, f: &dyn Fn(&mut Value)| -> Files {
        let one = |(p, t): (&String, &String)| {
            let mut v: Value = serde_json::from_str(t).unwrap_or_default();
            if !(p.ends_with(suffix) && (suffix == "visual.json" || p.contains(PAGE))) {
                return (p.clone(), t.clone());
            }
            f(&mut v);
            (p.clone(), v.to_string())
        };
        sent.iter().map(one).collect()
    };
    let moved = read(&edit("visual.json", &|v| {
        v["position"]["x"] = json!(77.0);
        v["isHidden"] = json!(true);
    }));
    let v = &moved.pages[0].visuals[0];
    assert!(v.position.x == 77.0 && v.hidden);
    // What Power BI can't say isn't taken for deleted.
    assert_eq!(v.filters, vec![ends]);
    assert_eq!(v.roles, m.report.pages[0].visuals[0].roles);
    assert_eq!(v.objects["title"]["text"], "Mine");

    let fewer = read(&edit("visual.json", &|v| {
        let list = v.pointer_mut("/visual/query/queryState/Values/projections");
        list.unwrap().as_array_mut().unwrap().truncate(1);
    }));
    let had = &m.report.pages[0].visuals[0].roles["columns"];
    let has = &fewer.pages[0].visuals[0].roles["columns"];
    assert_eq!(has[..], had[..1]);

    let named = read(&edit("page.json", &|p| p["displayName"] = json!("Theirs")));
    assert_eq!(named.pages[0].settings.name, "Theirs");
    assert_eq!(named.pages[0].visuals, m.report.pages[0].visuals);

    // A kind of visual charted doesn't have is left out, and the report says so.
    let mut skipped = vec![];
    let other = edit("visual.json", &|v| {
        v["visual"]["visualType"] = json!("decompositionTreeVisual")
    });
    let r = read_pbir(&base(), &other, &mut skipped).unwrap();
    assert!(r.pages[0].visuals.is_empty() && !skipped.is_empty());
}
