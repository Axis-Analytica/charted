//! Reports as Power BI writes them, in the older format (`report.json`, and `Layout` in
//! a .pbix) and in PBIR: filters, slicer choices, groups, themes and bookmarks. Both
//! formats say these in the same way, so both are read from the same made-up parts.
use std::collections::BTreeMap;

use charted_model::*;
use charted_tmdl::read::{SkipCode, Skipped};
use serde_json::{Value, json};

fn shop() -> Model {
    let bim = json!({ "model": { "tables": [{
        "name": "Sales",
        "columns": [
            { "name": "City", "dataType": "string", "sourceColumn": "City" },
            { "name": "Year", "dataType": "int64", "sourceColumn": "Year" },
            { "name": "Amount", "dataType": "double", "sourceColumn": "Amount" },
            { "name": "Sold", "dataType": "dateTime", "sourceColumn": "Sold" }
        ],
        "measures": [{ "name": "Total", "expression": "SUM ( Sales[Amount] )" }],
        "partitions": []
    }] } });
    charted_tmdl::read::from_bim(&bim.to_string(), "Shop")
        .unwrap()
        .model
}

fn entity() -> Value {
    json!({ "SourceRef": { "Entity": "Sales" } })
}

fn col(name: &str) -> Value {
    json!({ "Column": { "Expression": entity(), "Property": name } })
}

/// The column inside a filter's condition, where the table has an alias.
fn aliased(name: &str) -> Value {
    json!({ "Column": { "Expression": { "SourceRef": { "Source": "s" } }, "Property": name } })
}

fn lit(v: &str) -> Value {
    json!({ "Literal": { "Value": v } })
}

fn is(name: &str, values: &[&str]) -> Value {
    let values: Vec<Value> = values.iter().map(|v| json!([lit(v)])).collect();
    json!({ "In": { "Expressions": [aliased(name)], "Values": values } })
}

fn compare(name: &str, kind: u8, v: &str) -> Value {
    json!({ "Comparison": { "ComparisonKind": kind, "Left": aliased(name), "Right": lit(v) } })
}

fn not(c: Value) -> Value {
    json!({ "Not": { "Expression": c } })
}

fn def(c: Value) -> Value {
    json!({ "Version": 2, "From": [{ "Name": "s", "Entity": "Sales", "Type": 0 }], "Where": [{ "Condition": c }] })
}

fn filter(name: &str, field: &str, c: Option<Value>) -> Value {
    let mut f =
        json!({ "name": name, "expression": col(field), "type": "Categorical", "howCreated": 1 });
    if let Some(c) = c {
        f["filter"] = def(c);
    }
    f
}

fn text(v: &Value) -> Value {
    json!(v.to_string())
}

/// A container of the older format.
fn container(config: Value, filters: Value) -> Value {
    json!({ "x": 0, "y": 0, "z": 0, "width": 1, "height": 1, "config": text(&config), "filters": text(&filters) })
}

fn at(x: i32, y: i32, z: i32) -> Value {
    json!([{ "id": 0, "position": { "x": x, "y": y, "z": z, "width": 100, "height": 50 } }])
}

fn chart(name: &str) -> Value {
    json!({
        "name": name,
        "layouts": at(10, 20, 5),
        "singleVisual": {
            "visualType": "columnChart",
            "projections": { "Category": [{ "queryRef": "Sales.City" }], "Y": [{ "queryRef": "Sales.Total" }] },
            "columnProperties": { "Sales.Total": { "displayName": "Turnover" } },
            "prototypeQuery": {
                "From": [{ "Name": "s", "Entity": "Sales" }],
                "Select": [
                    { "Column": aliased("City")["Column"], "Name": "Sales.City" },
                    { "Measure": { "Expression": { "SourceRef": { "Source": "s" } }, "Property": "Total" }, "Name": "Sales.Total" }
                ],
                "OrderBy": [{ "Direction": 2, "Expression": { "Measure": { "Expression": { "SourceRef": { "Source": "s" } }, "Property": "Total" } } }]
            }
        }
    })
}

fn slicer(name: &str, field: &str, choice: Option<Value>) -> Value {
    let query = format!("Sales.{field}");
    let mut v = json!({
        "name": name,
        "layouts": at(0, 0, 1),
        "singleVisual": {
            "visualType": "slicer",
            "projections": { "Values": [{ "queryRef": query }] },
            "prototypeQuery": {
                "From": [{ "Name": "s", "Entity": "Sales" }],
                "Select": [{ "Column": aliased(field)["Column"], "Name": query }]
            }
        }
    });
    if let Some(c) = choice {
        v["singleVisual"]["objects"] =
            json!({ "general": [{ "properties": { "filter": { "filter": def(c) } } }] });
    }
    v
}

fn section(name: &str, containers: Vec<Value>) -> Value {
    json!({ "name": name, "displayName": format!("Page {name}"), "width": 1280, "height": 720, "config": "{}", "filters": "[]", "visualContainers": containers })
}

fn read(report: &Value) -> (Report, Vec<Skipped>) {
    read_with(report, &BTreeMap::new())
}

fn read_with(report: &Value, files: &BTreeMap<String, String>) -> (Report, Vec<Skipped>) {
    let mut skipped = Vec::new();
    let r = charted_tmdl::pbir::read_legacy(&shop(), &report.to_string(), files, &mut skipped);
    (r.unwrap(), skipped)
}

fn one_page(containers: Vec<Value>) -> Value {
    json!({ "sections": [section("p1", containers)] })
}

fn basic(values: &[&str]) -> FilterKind {
    FilterKind::Basic {
        values: values.iter().map(|v| Some(v.to_string())).collect(),
        exclude: false,
    }
}

#[test]
fn a_visuals_filters_sort_and_names() {
    let filters = json!([filter("f1", "City", Some(is("City", &["'Aarhus'"])))]);
    let (r, skipped) = read(&one_page(vec![container(chart("v1"), filters)]));
    assert!(skipped.is_empty(), "{skipped:?}");
    let v = r.pages[0].visual("v1").unwrap();
    assert_eq!(v.filters.len(), 1);
    assert_eq!(v.filters[0].filter, basic(&["Aarhus"]));
    assert_eq!(
        v.roles["values"][0].display_name.as_deref(),
        Some("Turnover")
    );
    let sort = v.sort.as_ref().unwrap();
    assert_eq!((sort.role.as_str(), sort.descending), ("values", true));
}

#[test]
fn conditions_and_those_it_cannot_read() {
    let two = |k: &str, a: Value, b: Value| json!({ k: { "Left": a, "Right": b } });
    let contains = json!({ "Contains": { "Left": aliased("City"), "Right": lit("'a'") } });
    let term = |op, v: Option<&str>| Condition {
        op,
        value: v.map(str::to_string),
        value2: None,
    };
    let advanced = |conditions: Vec<Condition>, or| FilterKind::Advanced { conditions, or };
    let cases = [
        (
            not(is("City", &["'A'", "null"])),
            FilterKind::Basic {
                values: vec![Some("A".into()), None],
                exclude: true,
            },
        ),
        (compare("Year", 0, "2024L"), basic(&["2024"])),
        (
            two(
                "And",
                compare("Year", 2, "2020L"),
                compare("Year", 4, "2024L"),
            ),
            advanced(
                vec![
                    term(FilterOp::GreaterOrEqual, Some("2020")),
                    term(FilterOp::LessOrEqual, Some("2024")),
                ],
                false,
            ),
        ),
        (
            two("Or", not(contains.clone()), compare("City", 0, "null")),
            advanced(
                vec![
                    term(FilterOp::NotContains, Some("a")),
                    term(FilterOp::IsBlank, None),
                ],
                true,
            ),
        ),
        (
            contains,
            advanced(vec![term(FilterOp::Contains, Some("a"))], false),
        ),
    ];
    for (c, want) in cases {
        let f = json!([filter("f", "City", Some(c.clone()))]);
        let (r, skipped) = read(&one_page(vec![container(chart("v"), f)]));
        assert!(skipped.is_empty(), "{c}: {skipped:?}");
        assert_eq!(r.pages[0].visuals[0].filters[0].filter, want, "{c}");
    }
    // Top N of a query with conditions of its own, a relative date without its parts, dates
    // from another day than today, a whole day of a column with times, and a condition on
    // the column in a filter on its total.
    let relative = json!({ "Comparison": { "ComparisonKind": 2, "Left": aliased("Year"), "Right": { "DateSpan": {} } } });
    let mut picky = top_n(5, 2, col_of("s", "City"));
    picky["From"][0]["Expression"]["Subquery"]["Query"]["Where"] =
        json!([{ "Condition": is("City", &["'A'"]) }]);
    let mut total = filter("f", "Amount", Some(compare("Amount", 1, "5D")));
    total["expression"] = json!({ "Aggregation": { "Expression": col("Amount"), "Function": 0 } });
    let mut by_itself = filter("f", "City", None);
    by_itself["filter"] = top_n(5, 2, col_of("s", "City"));
    let mut narrowed = by_itself.clone();
    narrowed["filter"] = picky;
    for f in [
        by_itself,
        narrowed,
        filter("f", "Year", Some(relative)),
        filter("f", "Sold", Some(since(json!({ "Now": {} }), 7, 0))),
        filter("f", "Sold", Some(on_day(4, 0, 0))),
        total,
    ] {
        let (r, skipped) = read(&one_page(vec![container(chart("v"), json!([f]))]));
        assert_eq!(
            r.pages[0].visuals[0].filters[0].filter,
            FilterKind::All,
            "{f}"
        );
        assert_eq!(skipped.len(), 1, "{f}: {skipped:?}");
        assert_eq!(skipped[0].code, SkipCode::FilterCondition);
    }
    // One on a field that isn't there is told only when it filtered.
    for (c, lines) in [(None, 0), (Some(is("Gone", &["'x'"])), 1)] {
        let f = json!([filter("f", "Gone", c)]);
        let (r, skipped) = read(&one_page(vec![container(chart("v"), f)]));
        assert!(r.pages[0].visuals[0].filters.is_empty());
        assert_eq!(skipped.len(), lines);
    }
}

/// A field with the alias `a`.
fn col_of(a: &str, name: &str) -> Value {
    json!({ "Column": { "Expression": { "SourceRef": { "Source": a } }, "Property": name } })
}

/// The definition of a Top N filter on the city, as Power BI writes it.
fn top_n(n: u32, direction: u8, by: Value) -> Value {
    let query = json!({
        "Version": 2,
        "From": [{ "Name": "s", "Entity": "Sales", "Type": 0 }],
        "Select": [{ "Column": col_of("s", "City")["Column"], "Name": "field" }],
        "OrderBy": [{ "Direction": direction, "Expression": by }],
        "Top": n,
    });
    json!({
        "Version": 2,
        "From": [
            { "Name": "subquery", "Expression": { "Subquery": { "Query": query } }, "Type": 2 },
            { "Name": "s", "Entity": "Sales", "Type": 0 },
        ],
        "Where": [{ "Condition": { "In": {
            "Expressions": [aliased("City")],
            "Table": { "SourceRef": { "Source": "subquery" } },
        } } }],
    })
}

/// From so many units before a day until today.
fn since(from: Value, n: i32, unit: u8) -> Value {
    let add = |to: Value, n: i32, unit: u8| json!({ "DateAdd": { "Expression": to, "Amount": n, "TimeUnit": unit } });
    let day = |of: Value| json!({ "DateSpan": { "Expression": of, "TimeUnit": 0 } });
    json!({ "Between": {
        "Expression": aliased("Sold"),
        "LowerBound": day(add(from, -n, unit)),
        "UpperBound": day(json!({ "Now": {} })),
    } })
}

/// A comparison with the day (0) or the second (5) that 1 May 2024 at some hour is in.
fn on_day(kind: u8, hour: u8, unit: u8) -> Value {
    json!({ "Comparison": { "ComparisonKind": kind, "Left": aliased("Sold"), "Right": { "DateSpan": {
        "Expression": lit(&format!("datetime'2024-05-01T{hour:02}:00:00'")),
        "TimeUnit": unit,
    } } } })
}

#[test]
fn top_n_relative_dates_and_filters_on_values() {
    let of = |f: Value| {
        let (r, skipped) = read(&one_page(vec![container(chart("v"), json!([f]))]));
        assert!(skipped.is_empty(), "{f}: {skipped:?}");
        r.pages[0].visuals[0].filters[0].clone()
    };
    let total = json!({ "Measure": { "Expression": { "SourceRef": { "Source": "s" } }, "Property": "Total" } });
    let sum = json!({ "Aggregation": { "Expression": col_of("s", "Amount"), "Function": 0 } });
    for (by, direction) in [(total, 2), (sum, 1)] {
        let mut f = filter("f", "City", None);
        f["filter"] = top_n(5, direction, by);
        let FilterKind::TopN { count, bottom, by } = of(f).filter else {
            panic!("not a Top N");
        };
        assert_eq!((count, bottom), (5, direction == 1));
        assert_eq!(by.aggregation.is_some(), direction == 1);
    }
    // The last seven days, and two months, today included.
    let tomorrow =
        json!({ "DateAdd": { "Expression": { "Now": {} }, "Amount": 1, "TimeUnit": 0 } });
    for (n, unit, ours) in [(7, 0, DateUnit::Days), (2, 2, DateUnit::Months)] {
        let f = filter("f", "Sold", Some(since(tomorrow.clone(), n, unit)));
        assert_eq!(
            of(f).filter,
            FilterKind::RelativeDate {
                period: RelativePeriod::Last,
                count: n as u32,
                unit: ours,
            }
        );
    }
    // A date said as the second it is, and as its day where that is the same.
    for c in [on_day(4, 0, 5), on_day(2, 0, 0), on_day(3, 0, 0)] {
        let FilterKind::Advanced { conditions, .. } = of(filter("f", "Sold", Some(c))).filter
        else {
            panic!("not a comparison");
        };
        assert_eq!(conditions[0].value.as_deref(), Some("2024-05-01"));
    }
    // On a measure, and on a total: they stay on those.
    let on = |left: Value, field: Value, kind: u8, v: &str| {
        json!({ "name": "f", "expression": field, "type": "Advanced", "howCreated": 1,
            "filter": def(json!({ "Comparison": { "ComparisonKind": kind, "Left": left, "Right": lit(v) } })) })
    };
    let measure = json!({ "Measure": { "Expression": entity(), "Property": "Total" } });
    let f = of(on(measure.clone(), measure, 1, "0L"));
    assert!(matches!(f.field.field, FieldRef::Measure { .. }));
    let FilterKind::Advanced { conditions, .. } = &f.filter else {
        panic!("not a comparison");
    };
    assert_eq!(conditions[0].op, FilterOp::Greater);
    let sum = json!({ "Aggregation": { "Expression": col("Amount"), "Function": 0 } });
    let f = of(on(sum.clone(), sum, 0, "10D"));
    assert_eq!(f.field.aggregation, Some(Aggregation::Sum));
    assert!(matches!(f.filter, FilterKind::Advanced { .. }));
}

#[test]
fn fields_left_out_of_a_visual_are_named() {
    let mut v = chart("v");
    let single = &mut v["singleVisual"];
    single["projections"]["Tooltips"] = json!([{ "queryRef": "Sales.Year" }]);
    single["projections"]["Y"] = json!([{ "queryRef": "Sales.Gone" }, { "queryRef": "Share" }]);
    single["prototypeQuery"]["Select"] = json!([
        { "Column": col_of("s", "Year")["Column"], "Name": "Sales.Year" },
        { "Column": col_of("s", "City")["Column"], "Name": "Sales.City" },
        { "Measure": { "Expression": { "SourceRef": { "Source": "s" } }, "Property": "Gone" }, "Name": "Sales.Gone" },
        { "Arithmetic": { "Left": aliased("Amount"), "Right": { "ScopedEval": { "Expression": aliased("Amount"), "Scope": [] } }, "Operator": 3 }, "Name": "Share" },
    ]);
    let (_, skipped) = read(&one_page(vec![container(v, json!([]))]));
    let line = skipped.iter().find(|s| s.code == SkipCode::VisualFields);
    let why = &line.expect("a line").reason;
    assert!(why.contains("not in the model: [Gone]"), "{why}");
    assert!(why.contains("[Year] (Tooltips)"), "{why}");
    assert!(why.contains("percent of the total: [Amount]"), "{why}");
}

#[test]
fn slicers_keep_their_choice() {
    let range = json!({ "And": { "Left": compare("Year", 2, "2020L"), "Right": compare("Year", 4, "2024L") } });
    let (r, skipped) = read(&one_page(vec![
        container(
            slicer("a", "City", Some(is("City", &["'Aarhus'"]))),
            json!([]),
        ),
        container(slicer("b", "Year", Some(range)), json!([])),
        container(slicer("c", "City", None), json!([])),
    ]));
    assert!(skipped.is_empty(), "{skipped:?}");
    let v = |id| r.pages[0].visual(id).unwrap();
    assert_eq!(v("a").selection, Some(basic(&["Aarhus"])));
    assert!(matches!(
        v("b").selection,
        Some(FilterKind::Advanced { .. })
    ));
    assert_eq!(v("b").objects["slicer"]["style"], "between");
    assert_eq!(v("c").selection, None);
}

/// A group in a group, the outer one hidden, around one of two charts.
fn grouped() -> Vec<Value> {
    let group = |name: &str, layouts: Value, parent: Option<&str>, hidden: bool| {
        let mut c = json!({ "name": name, "layouts": layouts, "singleVisualGroup": { "displayName": name, "groupMode": 0, "isHidden": hidden } });
        if let Some(p) = parent {
            c["parentGroupName"] = json!(p);
        }
        container(c, json!([]))
    };
    let mut inside = chart("inside");
    inside["parentGroupName"] = json!("inner");
    vec![
        container(chart("top"), json!([])),
        container(inside, json!([])),
        group("inner", at(100, 200, 9), Some("outer"), false),
        group("outer", at(1000, 0, 1), None, true),
    ]
}

#[test]
fn groups_give_their_members_places_and_layers() {
    let (r, skipped) = read(&one_page(grouped()));
    assert!(skipped.is_empty(), "{skipped:?}");
    let page = &r.pages[0];
    assert_eq!(page.visuals.len(), 2);
    let v = page.visual("inside").unwrap();
    assert_eq!((v.position.x, v.position.y), (1110.0, 220.0));
    assert!(v.hidden);
    // The chart outside is over the outer group (5 over 1), whatever is in that.
    assert_eq!(page.visuals[1].id, "top");
    assert_eq!(page.visuals[1].position.z, 1);
    assert!(!page.visuals[1].hidden);
}

/// Power BI draws equal layers from the top of the page down, then from left to right.
#[test]
fn equal_layers_go_by_place() {
    let placed = |name: &str, x: i32, y: i32, z: i32| {
        let mut c = chart(name);
        c["layouts"] = at(x, y, z);
        container(c, json!([]))
    };
    let (r, _) = read(&one_page(vec![
        placed("over", 0, 0, 1),
        placed("right", 200, 100, 0),
        placed("left", 100, 100, 0),
        placed("panel", 48, 48, 0),
    ]));
    let order: Vec<_> = (r.pages[0].visuals.iter())
        .map(|v| (v.id.as_str(), v.position.z))
        .collect();
    assert_eq!(
        order,
        [("panel", 0), ("left", 1), ("right", 2), ("over", 3)]
    );
}

#[test]
fn a_group_that_holds_itself_ends() {
    let mut own = json!({ "name": "g", "layouts": at(1, 1, 1), "singleVisualGroup": {}, "parentGroupName": "g" });
    let mut inside = chart("v");
    inside["parentGroupName"] = json!("g");
    let (r, _) = read(&one_page(vec![
        container(own.take(), json!([])),
        container(inside, json!([])),
    ]));
    assert_eq!(r.pages[0].visuals.len(), 1);
}

#[test]
fn pages_and_visuals_that_share_names() {
    let mut tooltip = section("tip", vec![container(chart("v"), json!([]))]);
    tooltip["config"] = json!("{\"type\":1,\"visibility\":1}");
    let mut drill = filter("d", "City", None);
    drill["howCreated"] = json!(5);
    tooltip["filters"] = text(&json!([drill]));
    let mut detail = section("detail", vec![container(chart("v"), json!([]))]);
    detail["filters"] = text(&json!([drill]));
    detail["ordinal"] = json!(0);
    tooltip["ordinal"] = json!(1);
    let (r, _) = read(&json!({ "sections": [tooltip, detail] }));
    assert_eq!(r.pages[0].id, "detail");
    assert_eq!(r.pages[0].settings.drillthrough.len(), 1);
    assert!(r.pages[0].settings.filters.is_empty());
    let tip = &r.pages[1].settings;
    assert!(tip.tooltip && tip.hidden);
    assert_eq!(tip.tooltip_fields.len(), 1);
    // One id each, so that an edit reaches the visual it is meant for.
    assert_eq!(r.pages[0].visuals[0].id, "v");
    assert_eq!(r.pages[1].visuals[0].id, "v-2");
}

/// A drill-through field with a value filters its page until something is drilled to it.
/// Exported, it is that one filter again.
#[test]
fn a_drill_through_fields_value_is_kept() {
    let value = json!({ "In": {
        "Expressions": [aliased("City")],
        "Values": [[{ "Literal": { "Value": "'Oslo'" } }]]
    } });
    let mut city = filter("d", "City", Some(value));
    city["howCreated"] = json!(5);
    let mut year = filter("y", "Year", None);
    year["howCreated"] = json!(5);
    let mut detail = section("detail", vec![]);
    detail["filters"] = text(&json!([city, year]));
    let (r, skipped) = read(&json!({ "sections": [detail] }));
    assert!(skipped.is_empty(), "{skipped:?}");
    let s = &r.pages[0].settings;
    assert_eq!(s.drillthrough.len(), 2);
    assert_eq!(s.filters.len(), 1);
    assert_eq!(s.filters[0].field.field, s.drillthrough[0].field);
    assert_eq!(s.filters[0].filter, basic(&["Oslo"]));

    let mut m = shop();
    m.report = r;
    let files = charted_tmdl::pbir::report_files(&m);
    let (_, page) = (files.iter())
        .find(|(p, _)| p.ends_with("detail/page.json"))
        .unwrap();
    let page: Value = serde_json::from_str(page).unwrap();
    let filters = page["filterConfig"]["filters"].as_array().unwrap();
    assert_eq!(filters.len(), 2, "{filters:?}");
    assert!(filters.iter().all(|f| f["howCreated"] == "Drillthrough"));
    assert!(filters[0].to_string().contains("'Oslo'"));
}

#[test]
fn themes_of_ones_own_and_from_the_gallery() {
    let files: BTreeMap<String, String> = [
        (
            "StaticResources/RegisteredResources/Mine123.json",
            "\u{feff}{\"name\":\"Mine\",\"dataColors\":[\"#123456\"]}",
        ),
        (
            "StaticResources/SharedResources/BuiltInThemes/Night.json",
            "{\"dataColors\":[]}",
        ),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let report = |name: &str, kind: u8| {
        let config = json!({ "themeCollection": { "baseTheme": { "name": "Base", "type": 2 }, "customTheme": { "name": name, "type": kind } } });
        json!({
            "config": text(&config),
            "resourcePackages": [
                { "resourcePackage": { "name": "SharedResources", "type": 2, "items": [{ "type": 201, "name": "Night", "path": "BuiltInThemes/Night.json" }] } },
                { "resourcePackage": { "name": "RegisteredResources", "type": 1, "items": [{ "type": 201, "name": "Mine123.json", "path": "Mine123.json" }] } }
            ],
            "sections": []
        })
    };
    let theme = |name, kind| read_with(&report(name, kind), &files).0.theme;
    let mine = theme("Mine123.json", 1).unwrap();
    assert_eq!(
        (mine.name.as_str(), &mine.json["dataColors"][0]),
        ("Mine", &json!("#123456"))
    );
    assert_eq!(theme("Night", 2).unwrap().name, "Night");
    // A theme that isn't in the file, over a base theme that isn't either: Power BI's own
    // colours, which the report was drawn in.
    let gone = theme("Gone", 1).unwrap();
    assert_eq!(
        (gone.name.as_str(), &gone.json["dataColors"][0]),
        ("Power BI", &json!("#118DFF"))
    );
}

/// Two bookmarks in a group and one that leaves data alone.
fn saved() -> Value {
    let with = |name: &str, options: Value| {
        json!({
            "name": name, "displayName": format!("Show {name}"), "options": options,
            "explorationState": {
                "activeSection": "p1",
                "filters": { "byExpr": [filter("x", "Year", Some(is("Year", &["2024L"])))] },
                "sections": { "p1": {
                    "filters": { "byExpr": [filter("y", "City", None)] },
                    "visualContainers": {
                        "s": { "singleVisual": { "visualType": "slicer", "objects": { "merge": { "general": [{ "properties": { "filter": { "filter": def(is("City", &["'Aarhus'"])) } } }] } } } },
                        "v": {
                            "filters": { "byExpr": [filter("z", "City", Some(is("City", &["'Vejle'"])))] },
                            "singleVisual": { "orderBy": [{ "Direction": 1, "Expression": col("City") }], "display": { "mode": "hidden" } }
                        },
                        "gone": {}
                    }
                } }
            }
        })
    };
    json!([
        { "name": "group", "displayName": "Group", "children": [
            with("all", json!({})),
            with("some", json!({ "applyOnlyToTargetVisuals": true, "targetVisualNames": ["s"] }))
        ] },
        with("view", json!({ "suppressData": true, "suppressDisplay": true })),
        { "name": "lost", "displayName": "Lost", "explorationState": { "activeSection": "nowhere" } }
    ])
}

fn check_bookmarks(r: &Report, skipped: &[Skipped]) {
    let names: Vec<_> = r.bookmarks.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Show all", "Show some", "Show view"]);
    let all = &r.bookmarks[0];
    assert_eq!((all.id.as_str(), all.page.as_str()), ("all", "p1"));
    assert_eq!(all.report_filters[0].filter, basic(&["2024"]));
    // The page's own filter, which this bookmark has without a choice.
    assert_eq!(all.page_filters.len(), 1);
    assert_eq!(all.page_filters[0].filter, FilterKind::All);
    assert_eq!(all.visuals.len(), 2);
    assert_eq!(all.visuals["s"].selection, Some(basic(&["Aarhus"])));
    assert_eq!(all.visuals["v"].filters[0].filter, basic(&["Vejle"]));
    let sort = all.visuals["v"].sort.as_ref().unwrap();
    assert_eq!((sort.role.as_str(), sort.descending), ("category", false));
    let some: Vec<_> = r.bookmarks[1].visuals.keys().collect();
    assert_eq!(some, ["s"]);
    let view = &r.bookmarks[2];
    assert!(view.visuals.is_empty() && view.report_filters.is_empty());
    assert_eq!(view.page_filters, r.pages[0].settings.filters);
    let lines: Vec<_> = skipped.iter().map(|s| (s.code, s.name.as_str())).collect();
    assert_eq!(
        lines,
        [
            (SkipCode::BookmarkParts, "Lost"),
            (SkipCode::BookmarkParts, "Show all, Show some")
        ]
    );
}

#[test]
fn bookmarks_in_the_older_format() {
    let mut page = section(
        "p1",
        vec![
            container(slicer("s", "City", None), json!([])),
            container(chart("v"), json!([])),
        ],
    );
    page["filters"] = text(&json!([filter(
        "p",
        "City",
        Some(is("City", &["'Odense'"]))
    )]));
    let config = json!({ "bookmarks": saved() });
    let (r, skipped) = read(&json!({ "config": text(&config), "sections": [page] }));
    check_bookmarks(&r, &skipped);
}

#[test]
fn groups_and_bookmarks_in_pbir() {
    let place = |x: i32, z: i32| json!({ "x": x, "y": 0, "z": z, "width": 100, "height": 50 });
    let field = |f: Value| json!({ "projections": [{ "field": f, "queryRef": "q" }] });
    let total = json!({ "Measure": { "Expression": entity(), "Property": "Total" } });
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    let mut put = |path: &str, v: Value| {
        files.insert(format!("definition/{path}"), v.to_string());
    };
    put("report.json", json!({}));
    put(
        "pages/p1/page.json",
        json!({ "name": "p1", "displayName": "One", "filterConfig": { "filters": [filter("p", "City", Some(is("City", &["'Odense'"])))] } }),
    );
    put(
        "pages/p1/visuals/g/visual.json",
        json!({ "name": "g", "position": place(500, 0), "visualGroup": { "displayName": "G", "groupMode": "ScaleMode" } }),
    );
    put(
        "pages/p1/visuals/s/visual.json",
        json!({ "name": "s", "position": place(5, 7), "parentGroupName": "g", "visual": { "visualType": "slicer", "query": { "queryState": { "Values": field(col("City")) } } } }),
    );
    put(
        "pages/p1/visuals/v/visual.json",
        json!({ "name": "v", "position": place(0, 3), "visual": { "visualType": "columnChart", "query": { "queryState": { "Category": field(col("City")), "Y": field(total) } } } }),
    );
    let mut items = Vec::new();
    for b in saved().as_array().unwrap() {
        match b.get("children").and_then(Value::as_array) {
            Some(c) => {
                let names: Vec<_> = c.iter().map(|b| b["name"].clone()).collect();
                items.push(json!({ "name": b["name"], "displayName": "Group", "children": names }));
                for b in c {
                    put(
                        &format!("bookmarks/{}.bookmark.json", b["name"].as_str().unwrap()),
                        b.clone(),
                    );
                }
            }
            None => {
                items.push(json!({ "name": b["name"] }));
                put(
                    &format!("bookmarks/{}.bookmark.json", b["name"].as_str().unwrap()),
                    b.clone(),
                );
            }
        }
    }
    put("bookmarks/bookmarks.json", json!({ "items": items }));
    let mut skipped = Vec::new();
    let r = charted_tmdl::pbir::read_pbir(&shop(), &files, &mut skipped).unwrap();
    let ids: Vec<_> = r.pages[0].visuals.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, ["s", "v"]);
    assert_eq!(r.pages[0].visual("s").unwrap().position.x, 505.0);
    check_bookmarks(&r, &skipped);
}

#[test]
fn reports_that_make_no_sense() {
    for r in [
        json!({}),
        json!([]),
        json!({ "sections": 1, "config": 2, "filters": "{" }),
        json!({ "sections": [1, {}, { "visualContainers": [null, { "config": "x" }] }] }),
        json!({ "config": text(&json!({ "bookmarks": [1, {}, { "children": [[]] }], "themeCollection": { "customTheme": 5 } })) }),
    ] {
        read(&r);
    }
}
