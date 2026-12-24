//! Which levels of a hierarchy are open: of a matrix's rows and columns and of a scatter
//! chart's points, from both of Power BI's formats and back to it. And measures whose
//! values are pictures.
use std::collections::BTreeMap;

use charted_model::*;
use charted_tmdl::read::{SkipCode, Skipped};
use serde_json::{Value, json};

fn shop() -> Model {
    let column = |n: &str, t: &str| json!({ "name": n, "dataType": t, "sourceColumn": n });
    let bim = json!({ "model": { "tables": [{
        "name": "Sales",
        "columns": [
            column("Region", "string"), column("Year", "int64"), column("Store", "string"),
            column("Amount", "double"),
            { "name": "Photo", "dataType": "string", "sourceColumn": "Photo", "dataCategory": "ImageUrl" },
        ],
        "measures": [
            { "name": "Total", "expression": "SUM ( Sales[Amount] )" },
            { "name": "Bar", "expression": "\"data:image/svg+xml;utf8,<svg/>\"", "dataCategory": "ImageUrl" },
        ],
        "partitions": []
    }] } });
    charted_tmdl::read::from_bim(&bim.to_string(), "Shop")
        .unwrap()
        .model
}

fn column(name: &str) -> Value {
    json!({ "Column": { "Expression": { "SourceRef": { "Entity": "Sales" } }, "Property": name } })
}

fn measure(name: &str) -> Value {
    json!({ "Measure": { "Expression": { "SourceRef": { "Entity": "Sales" } }, "Property": name } })
}

/// A field in a role, and whether its level is shown.
fn level(name: &str, active: bool) -> Value {
    json!({ "field": column(name), "queryRef": format!("Sales.{name}"), "active": active })
}

fn value(name: &str) -> Value {
    json!({ "field": measure(name), "queryRef": format!("Sales.{name}") })
}

fn literal(v: &str) -> Value {
    json!({ "Literal": { "Value": v } })
}

/// A level of `expansionStates`, told apart by its own column.
fn state(name: &str, collapsed: bool) -> Value {
    json!({ "queryRefs": [format!("Sales.{name}")], "isCollapsed": collapsed, "identityKeys": [column(name)], "isPinned": true })
}

fn visual(ty: &str, roles: &[(&str, Vec<Value>)], states: Option<Value>) -> Value {
    let roles: serde_json::Map<String, Value> = roles
        .iter()
        .map(|(r, ps)| (r.to_string(), json!({ "projections": ps })))
        .collect();
    let mut v = json!({ "visualType": ty, "query": { "queryState": roles } });
    if let Some(s) = states {
        v["expansionStates"] = s;
    }
    v
}

fn pbir(visual: &Value) -> (Visual, Vec<Skipped>) {
    let files = BTreeMap::from([
        ("definition/report.json".to_string(), "{}".to_string()),
        ("definition/pages/p/page.json".into(), "{}".into()),
        (
            "definition/pages/p/visuals/v/visual.json".into(),
            json!({ "name": "v", "position": {}, "visual": visual }).to_string(),
        ),
    ]);
    let mut skipped = Vec::new();
    let r = charted_tmdl::pbir::read_pbir(&shop(), &files, &mut skipped).unwrap();
    (r.pages[0].visuals[0].clone(), skipped)
}

/// The same visual as the older format has it.
fn legacy(visual: &Value) -> Visual {
    let mut select = Vec::new();
    let mut projections = serde_json::Map::new();
    for (role, ps) in visual["query"]["queryState"].as_object().unwrap() {
        let ps = ps["projections"].as_array().unwrap();
        for p in ps {
            let text = p["field"].to_string().replace("Entity", "Source");
            let mut field: Value = serde_json::from_str(&text).unwrap();
            field["Name"] = p["queryRef"].clone();
            select.push(field);
        }
        let ps: Vec<Value> = ps
            .iter()
            .map(|p| json!({ "queryRef": p["queryRef"], "active": p["active"] }))
            .collect();
        projections.insert(role.clone(), json!(ps));
    }
    let mut single = json!({
        "visualType": visual["visualType"],
        "projections": projections,
        "prototypeQuery": { "From": [{ "Name": "Sales", "Entity": "Sales" }], "Select": select },
    });
    if let Some(s) = visual.get("expansionStates") {
        single["expansionStates"] = s.clone();
    }
    let config =
        json!({ "name": "v", "layouts": [{ "id": 0, "position": {} }], "singleVisual": single });
    let report = json!({ "sections": [{ "name": "p", "config": "{}", "filters": "[]", "visualContainers": [
        { "config": config.to_string(), "filters": "[]" }
    ] }] });
    let r = charted_tmdl::pbir::read_legacy(
        &shop(),
        &report.to_string(),
        &BTreeMap::new(),
        &mut Vec::new(),
    );
    r.unwrap().pages[0].visuals[0].clone()
}

/// What is open, the same from both formats, without anything in the import report.
fn open(visual: &Value) -> Option<Value> {
    let (v, skipped) = pbir(visual);
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(legacy(visual).objects, v.objects);
    v.objects.get("expansion").cloned()
}

fn rows(active: [bool; 3]) -> (&'static str, Vec<Value>) {
    let names = ["Region", "Year", "Store"];
    let levels = names.iter().zip(active).map(|(n, a)| level(n, a));
    ("Rows", levels.collect())
}

#[test]
fn a_matrix_opens_as_far_as_power_bi_has_it() {
    let states = |c: [bool; 3]| json!([{ "roles": ["Rows"], "root": {}, "levels": [state("Region", c[0]), state("Year", c[1]), state("Store", c[2])] }]);
    let values = || ("Values", vec![value("Total")]);
    for (active, collapsed, want) in [
        // All levels shown, and nothing more said.
        ([true, true, true], None, Some([true, true, false])),
        ([true, true, false], None, Some([true, false, false])),
        ([true, false, false], None, None),
        // The states say it themselves.
        (
            [true, true, false],
            Some([false, true, true]),
            Some([true, false, false]),
        ),
        ([true, true, true], Some([true, true, true]), None),
    ] {
        let v = visual(
            "pivotTable",
            &[rows(active), values()],
            collapsed.map(states),
        );
        assert_eq!(
            open(&v),
            want.map(|w| json!({ "rows": w })),
            "{active:?} {collapsed:?}"
        );
    }
    // One row field, or none: nothing to open.
    let v = visual(
        "pivotTable",
        &[("Rows", vec![level("Region", true)]), values()],
        None,
    );
    assert_eq!(open(&v), None);
}

/// Members opened one by one, by their values from the top down.
fn opened() -> Value {
    let node = |v: &str, on: bool, children: Vec<Value>| json!({ "identityValues": [literal(v)], "isToggled": on, "children": children });
    let root = json!({ "children": [
        node("'North'", true, vec![node("2024L", true, vec![])]),
        node("null", false, vec![node("2023L", true, vec![])]),
    ] });
    visual(
        "pivotTable",
        &[rows([true, true, true]), ("Values", vec![value("Total")])],
        Some(
            json!([{ "roles": ["Rows"], "root": root, "levels": [state("Region", true), state("Year", true), state("Store", true)] }]),
        ),
    )
}

#[test]
fn rows_opened_one_by_one_are_open() {
    let want = json!({
        "rows": [false, false, false],
        "toggled": [["North"], ["North", "2024"], [null, "2023"]],
    });
    assert_eq!(open(&opened()), Some(want));
}

#[test]
fn rows_that_cannot_be_told_are_reported() {
    // The level is told apart by another column than the one shown.
    let mut v = opened();
    v["expansionStates"][0]["levels"][0]["identityKeys"] = json!([column("Year")]);
    let (read, skipped) = pbir(&v);
    assert_eq!(read.objects.get("expansion"), None);
    assert_eq!(
        skipped
            .iter()
            .map(|s| (s.code, s.reason.as_str()))
            .collect::<Vec<_>>(),
        [(
            SkipCode::VisualShownAs,
            "1 of its rows, opened or closed one by one, come in as the rest of their level"
        )]
    );
}

#[test]
fn hostile_expansion_states_do_no_harm() {
    let mut deep = json!({ "identityValues": [literal("'x'")], "isToggled": true });
    for _ in 0..40 {
        deep = json!({ "identityValues": [literal("'x'")], "isToggled": true, "children": [deep] });
    }
    for bad in [
        json!(5),
        json!([{ "roles": 1 }, { "roles": ["Rows"], "levels": {}, "root": [] }]),
        json!([{ "roles": ["Rows"], "levels": [{}], "root": { "children": [{}, 3, { "isToggled": true }] } }]),
        json!([{ "roles": ["Rows"], "levels": [state("Region", true), state("Year", true)], "root": { "children": [deep] } }]),
    ] {
        pbir(&visual(
            "pivotTable",
            &[rows([true, false, false])],
            Some(bad),
        ));
    }
}

/// Exports a report of one visual and returns it as Power BI would have it: without
/// charted's annotations.
fn exported(v: &Visual) -> Value {
    let mut m = shop();
    m.report.pages = vec![Page {
        id: "p".into(),
        settings: PageSettings::named("One"),
        visuals: vec![v.clone()],
    }];
    let files = charted_tmdl::pbir::report_files(&m);
    let (_, text) = files
        .iter()
        .find(|(p, _)| p.ends_with("/visual.json"))
        .unwrap();
    let mut out: Value = serde_json::from_str(text).unwrap();
    out["visual"].take()
}

#[test]
fn what_is_open_goes_to_power_bi_and_back() {
    let mut columns = opened();
    columns["query"]["queryState"]["Columns"] =
        json!({ "projections": [level("Year", true), level("Store", false)] });
    for v in [
        opened(),
        visual(
            "pivotTable",
            &[rows([true, true, false]), ("Values", vec![value("Total")])],
            None,
        ),
        columns,
    ] {
        let (first, _) = pbir(&v);
        let file = exported(&first);
        let (back, _) = pbir(&file);
        assert_eq!(back.objects, first.objects);
        assert!(first.objects.contains_key("expansion"));
    }
    let file = exported(&pbir(&opened()).0);
    let active: Vec<bool> = file["query"]["queryState"]["Rows"]["projections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["active"].as_bool().unwrap())
        .collect();
    assert_eq!(active, [true, true, true]);
    let year = &file["expansionStates"][0]["root"]["children"][0]["children"][0];
    assert_eq!(
        *year,
        json!({ "identityValues": [literal("2024L")], "isToggled": true })
    );
}

#[test]
fn column_levels_that_are_closed_stay_closed() {
    let of = |active: [bool; 2]| {
        let columns = vec![level("Year", active[0]), level("Store", active[1])];
        open(&visual(
            "pivotTable",
            &[
                ("Rows", vec![level("Region", true)]),
                ("Columns", columns),
                ("Values", vec![value("Total")]),
            ],
            None,
        ))
    };
    assert_eq!(of([true, false]), Some(json!({ "columns": 1 })));
    assert_eq!(of([true, true]), None);
}

/// One point for each region, not for each store in it.
#[test]
fn a_scatter_chart_shows_the_level_that_is_active() {
    let of = |region: bool, store: bool| {
        let v = visual(
            "scatterChart",
            &[
                (
                    "Category",
                    vec![level("Region", region), level("Store", store)],
                ),
                ("X", vec![value("Total")]),
                ("Y", vec![value("Total")]),
            ],
            None,
        );
        let (read, _) = pbir(&v);
        assert_eq!(legacy(&v).drill, read.drill);
        // And back.
        let file = exported(&read);
        assert_eq!(pbir(&file).0.drill, read.drill);
        read.drill_levels(2)
    };
    assert_eq!(of(true, false), (0, 0, vec![]));
    assert_eq!(of(false, true), (1, 1, vec![]));
    assert_eq!(of(true, true), (0, 1, vec![]));
}

#[test]
fn an_axis_keeps_its_type() {
    for (theirs, ours) in [("Scalar", "continuous"), ("Categorical", "categorical")] {
        let mut v = visual(
            "areaChart",
            &[
                ("Category", vec![level("Year", true)]),
                ("Y", vec![value("Total")]),
            ],
            None,
        );
        let kind = json!({ "expr": literal(&format!("'{theirs}'")) });
        v["objects"] = json!({ "categoryAxis": [{ "properties": { "axisType": kind } }] });
        let (read, skipped) = pbir(&v);
        assert!(skipped.is_empty(), "{skipped:?}");
        assert_eq!(read.objects["categoryAxis"]["type"], ours);
        let file = exported(&read);
        assert_eq!(
            file["objects"]["categoryAxis"][0]["properties"]["axisType"],
            kind
        );
    }
}

#[test]
fn a_measures_data_category_is_kept() {
    let m = shop();
    let of = |m: &Model| -> Vec<Option<String>> {
        let measures = m.tables[0].measures.iter();
        measures
            .map(|m| m.data_category().map(str::to_string))
            .collect()
    };
    assert_eq!(of(&m), [None, Some("ImageUrl".into())]);
    // To TMDL and back.
    let files = charted_tmdl::pbip("Shop", &m, &[], "");
    let table = files
        .iter()
        .find(|(p, _)| p.ends_with("tables/Sales.tmdl"))
        .unwrap();
    assert!(
        table.1.contains("\t\tdataCategory: ImageUrl\n"),
        "{}",
        table.1
    );
}

#[test]
fn pictures_from_the_data_are_reported_where_they_are_not_drawn() {
    let told = |ty: &str, role: &str, fields: Vec<Value>| -> Vec<(String, String)> {
        let (_, skipped) = pbir(&visual(ty, &[(role, fields)], None));
        let of = skipped.iter().filter(|s| s.code == SkipCode::DataPictures);
        of.map(|s| (s.name.clone(), s.reason.clone())).collect()
    };
    // A measure that makes the picture itself.
    assert_eq!(told("tableEx", "Values", vec![value("Bar")]), []);
    assert_eq!(
        told("tableEx", "Values", vec![level("Photo", true)]),
        [(
            "Sales[Photo]".to_string(),
            "a picture at a web address isn't fetched, so its address shows instead".to_string()
        )]
    );
    assert_eq!(
        told("card", "Values", vec![value("Bar")]),
        [(
            "Sales[Bar]".to_string(),
            "its pictures show as text in 1 visual that isn't a table or a matrix".to_string()
        )]
    );
}
