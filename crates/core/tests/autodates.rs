//! Power BI's automatic date tables, from the files Desktop writes: the hidden calendar
//! behind each date column, `Table[Date].[Month]` in formulas, and the date hierarchy in
//! visuals, slicers, filters and bookmarks, in both report formats and in Danish.

#[path = "../../pbix/tests/common/mod.rs"]
mod common;

use arrow_ipc::reader::StreamReader;
use charted_core::pbimport::import;
use charted_core::{App, DataRequest, Request};
use charted_model::*;
use charted_tmdl::read::SkipCode;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The words a language's Power BI Desktop uses.
struct Words {
    culture: &'static str,
    hierarchy: &'static str,
    year: &'static str,
    quarter_no: &'static str,
    quarter: &'static str,
    prefix: &'static str,
    month_no: &'static str,
    month: &'static str,
    day: &'static str,
    march: &'static str,
}

const ENGLISH: Words = Words {
    culture: "en-US",
    hierarchy: "Date Hierarchy",
    year: "Year",
    quarter_no: "QuarterNo",
    quarter: "Quarter",
    prefix: "Qtr ",
    month_no: "MonthNo",
    month: "Month",
    day: "Day",
    march: "March",
};

const DANISH: Words = Words {
    culture: "da-DK",
    hierarchy: "Datohierarki",
    year: "År",
    quarter_no: "KvartalNr",
    quarter: "Kvartal",
    prefix: "Kvt. ",
    month_no: "MånedNr",
    month: "Måned",
    day: "Dag",
    march: "marts",
};

const SOLD: &str = "LocalDateTable_11111111-1111-4111-8111-111111111111";
const STAMP: &str = "LocalDateTable_22222222-2222-4222-8222-222222222222";
const TEMPLATE: &str = "DateTableTemplate_33333333-3333-4333-8333-333333333333";

/// A hidden table as Desktop makes it.
fn date_table(w: &Words, name: &str, source: &str) -> Value {
    let col = |name: &str, category: &str, expression: &str, ty: &str, sort: Option<&str>| {
        let mut c = json!({
            "type": "calculated", "name": name, "dataType": ty, "expression": expression,
            "isHidden": true, "dataCategory": category, "summarizeBy": "none"
        });
        if let Some(s) = sort {
            c["sortByColumn"] = json!(s);
        }
        c
    };
    let mut t = json!({
        "name": name,
        "isHidden": true,
        "columns": [
            { "type": "calculatedTableColumn", "name": "Date", "dataType": "dateTime", "isHidden": true,
              "isNameInferred": true, "sourceColumn": "[Date]", "dataCategory": "PaddedDateTableDates", "summarizeBy": "none" },
            col(w.year, "Years", "YEAR([Date])", "int64", None),
            col(w.month_no, "MonthOfYear", "MONTH([Date])", "int64", None),
            col(w.month, "Months", "FORMAT([Date], \"MMMM\")", "string", Some(w.month_no)),
            col(w.quarter_no, "QuarterOfYear", &format!("INT(([{}] + 2) / 3)", w.month_no), "int64", None),
            col(w.quarter, "Quarters", &format!("\"{}\" & [{}]", w.prefix, w.quarter_no), "string", Some(w.quarter_no)),
            col(w.day, "DayOfMonth", "DAY([Date])", "int64", None)
        ],
        "partitions": [{ "name": name, "mode": "import", "source": { "type": "calculated", "expression": source } }],
        "hierarchies": [{ "name": w.hierarchy, "levels": [
            { "ordinal": 0, "name": w.year, "column": w.year },
            { "ordinal": 1, "name": w.quarter, "column": w.quarter },
            { "ordinal": 2, "name": w.month, "column": w.month },
            { "ordinal": 3, "name": w.day, "column": w.day }
        ] }],
        "annotations": [{ "name": "DefaultItem", "value": "DateHierarchy" }, null]
    });
    if name == TEMPLATE {
        t["isPrivate"] = json!(true);
        t["annotations"][1] = json!({ "name": "__PBI_TemplateDateTable", "value": "true" });
    } else {
        t["showAsVariationsOnly"] = json!(true);
        t["annotations"][1] = json!({ "name": "__PBI_LocalDateTable", "value": "true" });
    }
    t
}

fn variation(w: &Words, table: &str, relationship: &str) -> Value {
    json!([{ "name": "Variation", "relationship": relationship, "isDefault": true,
        "defaultHierarchy": { "table": table, "hierarchy": w.hierarchy } }])
}

fn calendar(column: &str) -> String {
    format!(
        "Calendar(Date(Year(MIN('Sales'[{column}])), 1, 1), Date(Year(MAX('Sales'[{column}])), 12, 31))"
    )
}

fn model(w: &Words, csv: &Path) -> Value {
    let measure = |n: &str, e: String| json!({ "name": n, "expression": e });
    let (year, month, month_no, day) = (w.year, w.month, w.month_no, w.day);
    let csv = csv.display().to_string().replace('\\', "/");
    let relationship = |name: &str, column: &str, to: &str| {
        json!({ "name": name, "fromTable": "Sales", "fromColumn": column, "toTable": to,
            "toColumn": "Date", "joinOnDateBehavior": "datePartOnly" })
    };
    json!({ "compatibilityLevel": 1550, "model": {
        "culture": w.culture,
        "tables": [
            {
                "name": "Sales",
                "columns": [
                    { "name": "Sold", "dataType": "dateTime", "sourceColumn": "Sold", "formatString": "Long Date",
                      "variations": variation(w, SOLD, "r-sold") },
                    { "name": "Stamp", "dataType": "dateTime", "sourceColumn": "Stamp", "formatString": "General Date",
                      "variations": variation(w, STAMP, "r-stamp") },
                    { "name": "Amount", "dataType": "int64", "sourceColumn": "Amount" },
                    { "type": "calculated", "name": "Sold month", "dataType": "int64",
                      "expression": format!("[Sold].[{month_no}]") },
                    { "type": "calculated", "name": "Stamp year", "dataType": "int64",
                      "expression": format!("Sales[Stamp].[{year}] + 0") }
                ],
                "measures": [
                    measure("Total", "SUM ( Sales[Amount] )".into()),
                    measure("March", format!("CALCULATE ( [Total], 'Sales'[Sold].[{month}] = \"{}\" )", w.march)),
                    measure("All months", format!("CALCULATE ( [Total], ALL ( Sales[Sold].[{month}] ) )")),
                    measure("YTD", "TOTALYTD ( [Total], Sales[Sold].[Date] )".into()),
                    measure("Last year", "CALCULATE ( [Total], SAMEPERIODLASTYEAR ( Sales[Sold].[Date] ) )".into()),
                    measure("In 2024", format!("COUNTROWS ( FILTER ( Sales, Sales[Sold].[{year}] = 2024 ) )")),
                    measure("Weighted", format!("SUMX ( Sales, Sales[Amount] * Sales[Sold].[{month_no}] )")),
                    measure("On the 20th", format!("CALCULATE ( [Total], Sales[Stamp].[{day}] = 20 )")),
                    measure("Days", "COUNTROWS ( VALUES ( Sales[Sold].[Date] ) )".into())
                ],
                "partitions": [{ "name": "Sales", "mode": "import", "source": { "type": "m", "expression":
                    format!("let Source = Csv.Document(File.Contents(\"{csv}\"), [Delimiter=\",\", Encoding=65001]), \
                        Promoted = Table.PromoteHeaders(Source, [PromoteAllScalars=true]), \
                        Typed = Table.TransformColumnTypes(Promoted, {{{{\"Sold\", type date}}, {{\"Stamp\", type datetime}}, {{\"Amount\", Int64.Type}}}}) in Typed") } }]
            },
            date_table(w, TEMPLATE, "Calendar(Date(2015,1,1), Date(2015,1,1))"),
            date_table(w, SOLD, &calendar("Sold")),
            date_table(w, STAMP, &calendar("Stamp"))
        ],
        "relationships": [relationship("r-sold", "Sold", SOLD), relationship("r-stamp", "Stamp", STAMP)],
        "annotations": [{ "name": "__PBI_TimeIntelligenceEnabled", "value": "1" }]
    } })
}

/// A level of a date column's hierarchy.
fn level(w: &Words, column: &str, level: &str) -> Value {
    json!({ "HierarchyLevel": {
        "Expression": { "Hierarchy": {
            "Expression": { "PropertyVariationSource": {
                "Expression": { "SourceRef": { "Entity": "Sales" } }, "Name": "Variation", "Property": column } },
            "Hierarchy": w.hierarchy } },
        "Level": level } })
}

fn total() -> Value {
    json!({ "Measure": { "Expression": { "SourceRef": { "Entity": "Sales" } }, "Property": "Total" } })
}

/// A filter as Desktop writes one on a level: its condition is on the hidden table.
fn filter(w: &Words, name: &str, column: &str, on: &str, key: &str, values: &[&str]) -> Value {
    let table = if column == "Sold" { SOLD } else { STAMP };
    let mut f =
        json!({ "name": name, "type": "Categorical", key: level(w, column, on), "howCreated": 1 });
    if key == "field" {
        f["howCreated"] = json!("User");
    }
    if !values.is_empty() {
        f["filter"] = chosen(table, on, values);
    }
    f
}

fn chosen(table: &str, column: &str, values: &[&str]) -> Value {
    let values: Vec<Value> = values
        .iter()
        .map(|v| json!([{ "Literal": { "Value": v } }]))
        .collect();
    json!({ "Version": 2, "From": [{ "Name": "l", "Entity": table, "Type": 0 }], "Where": [{ "Condition": { "In": {
        "Expressions": [{ "Column": { "Expression": { "SourceRef": { "Source": "l" } }, "Property": column } }],
        "Values": values } } }] })
}

struct Chart {
    name: &'static str,
    kind: &'static str,
    /// Role, its fields, and whether each level is shown.
    roles: Vec<(&'static str, Vec<(Value, bool)>)>,
    objects: Value,
}

fn charts(w: &Words) -> Vec<Chart> {
    let levels = |shown: [bool; 4]| -> Vec<(Value, bool)> {
        [w.year, w.quarter, w.month, w.day]
            .iter()
            .zip(shown)
            .map(|(l, s)| (level(w, "Sold", l), s))
            .collect()
    };
    vec![
        Chart {
            name: "months",
            kind: "columnChart",
            roles: vec![
                ("Category", vec![(level(w, "Sold", w.month), true)]),
                ("Y", vec![(total(), true)]),
            ],
            objects: json!({}),
        },
        Chart {
            name: "expanded",
            kind: "lineChart",
            roles: vec![
                ("Category", levels([true, true, false, false])),
                ("Y", vec![(total(), true)]),
            ],
            objects: json!({}),
        },
        Chart {
            name: "deeper",
            kind: "columnChart",
            roles: vec![
                ("Category", levels([false, false, true, false])),
                ("Y", vec![(total(), true)]),
            ],
            objects: json!({}),
        },
        Chart {
            name: "matrix",
            kind: "pivotTable",
            roles: vec![
                ("Rows", levels([true, false, false, false])),
                ("Values", vec![(total(), true)]),
            ],
            objects: json!({}),
        },
        Chart {
            name: "slicer",
            kind: "slicer",
            roles: vec![("Values", vec![(level(w, "Sold", w.year), true)])],
            objects: json!({ "general": [{ "properties": { "filter": { "filter": chosen(SOLD, w.year, &["2024L"]) } } }] }),
        },
    ]
}

/// The report in the older format: `report.json`, or a .pbix file's `Layout`.
fn layout(w: &Words, filtered: bool) -> Value {
    let text = |v: &Value| json!(v.to_string());
    let containers: Vec<Value> = charts(w)
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut select = Vec::new();
            let mut projections = serde_json::Map::new();
            for (role, fields) in &c.roles {
                let mut ps = Vec::new();
                for (k, (f, shown)) in fields.iter().enumerate() {
                    let name = format!("{role}.{k}");
                    // In a query the table goes by an alias.
                    let mut field: Value =
                        serde_json::from_str(&f.to_string().replace("\"Entity\":\"Sales\"", "\"Source\":\"s\"")).unwrap();
                    field["Name"] = json!(name);
                    select.push(field);
                    let mut p = json!({ "queryRef": name });
                    if *shown {
                        p["active"] = json!(true);
                    }
                    ps.push(p);
                }
                projections.insert(role.to_string(), json!(ps));
            }
            let config = json!({
                "name": c.name,
                "layouts": [{ "id": 0, "position": { "x": 0, "y": 0, "z": i, "width": 300, "height": 200 } }],
                "singleVisual": {
                    "visualType": c.kind,
                    "projections": projections,
                    "prototypeQuery": { "Version": 2, "From": [{ "Name": "s", "Entity": "Sales", "Type": 0 }], "Select": select },
                    "objects": c.objects
                }
            });
            json!({ "x": 0, "y": 0, "z": i, "width": 300, "height": 200, "config": text(&config), "filters": "[]" })
        })
        .collect();
    let march = format!("'{}'", w.march);
    let on = |values: &[&str], key| filter(w, "f", "Sold", w.month, key, values);
    let bookmark = json!({ "name": "b1", "displayName": "March", "explorationState": {
        "version": "1.3", "activeSection": "p1",
        "filters": { "byExpr": [on(&[&march], "expression")] },
        "sections": { "p1": { "visualContainers": {} } } } });
    let report: Vec<Value> = vec![on(&[], "expression")];
    let page: Vec<Value> = if filtered {
        vec![filter(w, "g", "Stamp", w.year, "expression", &["2023L"])]
    } else {
        vec![]
    };
    json!({
        "config": text(&json!({ "version": "5.61", "bookmarks": [bookmark] })),
        "filters": text(&json!(report)),
        "sections": [{ "name": "p1", "displayName": "Page 1", "ordinal": 0, "width": 1280, "height": 720,
            "config": "{}", "filters": text(&json!(page)), "visualContainers": containers }]
    })
}

/// The same report in PBIR: (path in the report's folder, JSON).
fn pbir(w: &Words, filtered: bool) -> Vec<(String, Value)> {
    let mut out = vec![
        (
            "definition/report.json".to_string(),
            json!({
            "themeCollection": {},
            "filterConfig": { "filters": [filter(w, "f", "Sold", w.month, "field", &[])] } }),
        ),
        (
            "definition/pages/pages.json".into(),
            json!({ "pageOrder": ["p1"], "activePageName": "p1" }),
        ),
        (
            "definition/bookmarks/bookmarks.json".into(),
            json!({ "items": [{ "name": "b1" }] }),
        ),
        (
            "definition/bookmarks/b1.bookmark.json".into(),
            json!({
            "name": "b1", "displayName": "March", "explorationState": {
                "version": "1.3", "activeSection": "p1",
                "filters": { "byExpr": [filter(w, "f", "Sold", w.month, "expression", &[&format!("'{}'", w.march)])] },
                "sections": { "p1": { "visualContainers": {} } } } }),
        ),
    ];
    let mut page = json!({ "name": "p1", "displayName": "Page 1", "width": 1280, "height": 720 });
    if filtered {
        page["filterConfig"] =
            json!({ "filters": [filter(w, "g", "Stamp", w.year, "field", &["2023L"])] });
    }
    out.push(("definition/pages/p1/page.json".into(), page));
    for (i, c) in charts(w).into_iter().enumerate() {
        let state: serde_json::Map<String, Value> = c
            .roles
            .iter()
            .map(|(role, fields)| {
                let ps: Vec<Value> = fields
                    .iter()
                    .enumerate()
                    .map(|(k, (f, shown))| {
                        json!({ "field": f, "queryRef": format!("{role}.{k}"), "active": shown })
                    })
                    .collect();
                (role.to_string(), json!({ "projections": ps }))
            })
            .collect();
        out.push((
            format!("definition/pages/p1/visuals/{}/visual.json", c.name),
            json!({
                "name": c.name,
                "position": { "x": 0, "y": 0, "z": i, "width": 300, "height": 200 },
                "visual": { "visualType": c.kind, "query": { "queryState": state }, "objects": c.objects }
            }),
        ));
    }
    out
}

const CSV: &str = "Sold,Stamp,Amount
2023-03-05,2023-03-05 10:30:00,10
2023-06-20,2023-06-20 23:59:00,20
2024-03-09,2024-03-09 00:00:00,40
2024-11-30,2024-11-30 12:00:00,80
,,5
";

fn put(dir: &Path, path: &str, text: &str) {
    let to = dir.join(path);
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::write(to, text).unwrap();
}

/// A Power BI project in `dir`, its model as `edit` leaves it.
fn project(dir: &Path, w: &Words, old: bool, edit: impl Fn(&mut Value)) -> PathBuf {
    put(dir, "sales.csv", CSV);
    let mut bim = model(w, &dir.join("sales.csv"));
    edit(&mut bim);
    put(
        dir,
        "Shop.pbip",
        r#"{"artifacts":[{"report":{"path":"Shop.Report"}}]}"#,
    );
    put(
        dir,
        "Shop.Report/definition.pbir",
        r#"{"version":"4.0","datasetReference":{"byPath":{"path":"../Shop.SemanticModel"}}}"#,
    );
    put(dir, "Shop.SemanticModel/model.bim", &bim.to_string());
    if old {
        put(
            dir,
            "Shop.Report/report.json",
            &layout(w, false).to_string(),
        );
    } else {
        for (path, v) in pbir(w, false) {
            put(dir, &format!("Shop.Report/{path}"), &v.to_string());
        }
    }
    dir.join("Shop.pbip")
}

fn open(tmp: &Path, dir: &Path) -> App {
    let mut app = App::new(tmp.join("state"));
    app.handle(Request::OpenProject {
        path: dir.display().to_string(),
    })
    .unwrap();
    app
}

fn rows(bytes: Vec<u8>) -> Vec<Vec<String>> {
    let reader = StreamReader::try_new(std::io::Cursor::new(bytes), None).unwrap();
    let mut out = Vec::new();
    for batch in reader {
        let batch = batch.unwrap();
        let shown: Vec<usize> = (0..batch.num_columns())
            .filter(|i| !batch.schema().field(*i).name().starts_with("key:"))
            .collect();
        for r in 0..batch.num_rows() {
            out.push(
                shown
                    .iter()
                    .map(|c| {
                        arrow_cast::display::ArrayFormatter::try_new(
                            batch.column(*c),
                            &Default::default(),
                        )
                        .unwrap()
                        .value(r)
                        .to_string()
                        .trim_end_matches(".0")
                        .to_string()
                    })
                    .collect(),
            );
        }
    }
    out
}

fn visual(app: &App, id: &str) -> Vec<Vec<String>> {
    rows(
        app.data(DataRequest::ReportVisual {
            visual: id.into(),
            totals: false,
            filters: vec![],
            highlight: vec![],
            tag: None,
            search: None,
            roles: vec![],
        })
        .unwrap_or_else(|e| panic!("{id}: {}", e.message)),
    )
}

fn measure(app: &App, name: &str) -> String {
    let m = &app.session().unwrap().project.model;
    let t = m.table_by_name("Sales").unwrap();
    let me = t.measures.iter().find(|m| m.name == name).unwrap();
    let query = serde_json::from_value(json!({
        "values": [{ "field": { "kind": "measure", "table": t.id, "measure": me.id } }]
    }))
    .unwrap();
    rows(
        app.data(DataRequest::Visual { query })
            .unwrap_or_else(|e| panic!("{name}: {}", e.message)),
    )[0][0]
        .clone()
}

fn text(rows: Vec<Vec<String>>) -> Vec<String> {
    rows.into_iter().map(|r| r.join(" ")).collect()
}

fn check_measures(app: &App) {
    for (name, value) in [
        ("Total", "155"),
        ("March", "50"),
        ("All months", "155"),
        // The hidden table runs to the end of 2024, so that is the year to date.
        ("YTD", "120"),
        ("In 2024", "2"),
        ("Weighted", "1150"),
        ("On the 20th", "20"),
        // Two whole years; a row without a date adds no blank member.
        ("Days", "731"),
    ] {
        assert_eq!(measure(app, name), value, "{name}");
    }
}

fn column(app: &App, name: &str) -> Vec<String> {
    let s = app.session().unwrap();
    let t = s.project.model.table_by_name("Sales").unwrap();
    let c = t.column_by_name(name).unwrap();
    let sql = format!(
        "SELECT \"__calc_{}\" AS v FROM \"{}\" ORDER BY \"Amount\"",
        c.id, t.source
    );
    s.database()
        .json_rows(&sql, None)
        .unwrap()
        .iter()
        .map(|r| serde_json::from_str::<Value>(r).unwrap()["v"].to_string())
        .collect()
}

#[test]
fn formulas_read_the_date_hierarchy() {
    for w in [ENGLISH, DANISH] {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, report) = import(
            &project(tmp.path(), &w, false, |_| {}),
            &tmp.path().join("out"),
        )
        .unwrap();
        assert!(report.skipped.is_empty(), "{:#?}", report.skipped);
        // The hidden tables aren't the user's tables.
        assert_eq!(
            (report.tables, report.relationships, report.loaded),
            (1, 0, 1)
        );
        let app = open(tmp.path(), &dir);
        check_measures(&app);
        assert_eq!(column(&app, "Sold month"), ["null", "3", "6", "3", "11"]);
        assert_eq!(
            column(&app, "Stamp year"),
            ["0", "2023", "2023", "2024", "2024"]
        );
    }
}

#[test]
fn visuals_slicers_filters_and_bookmarks_use_the_date_hierarchy() {
    for (w, old) in [
        (ENGLISH, false),
        (ENGLISH, true),
        (DANISH, false),
        (DANISH, true),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, report) = import(
            &project(tmp.path(), &w, old, |_| {}),
            &tmp.path().join("out"),
        )
        .unwrap();
        assert!(report.skipped.is_empty(), "{:#?}", report.skipped);
        let mut app = open(tmp.path(), &dir);
        let q = w.prefix;
        // A row without a date is in no month: charted gives a blank key no blank member.
        // The slicer has 2024 chosen, and months are in the order of the year.
        let november = if w.culture == "da-DK" {
            "november"
        } else {
            "November"
        };
        let march = w.march;
        assert_eq!(
            text(visual(&app, "months")),
            [format!("{march} 40"), format!("{november} 80")]
        );
        assert_eq!(text(visual(&app, "slicer")), ["2023", "2024"]);
        let clear = |app: &mut App| {
            let m = app.session().unwrap().project.model.clone();
            let p = &m.report.pages[0];
            let mut v = p.visual("slicer").unwrap().clone();
            assert!(v.selection.is_some());
            v.selection = None;
            app.handle(Request::Commit {
                label: "Clear".into(),
                changes: vec![Change::UpdateVisual {
                    page: p.id.clone(),
                    visual: v,
                }],
            })
            .unwrap();
        };
        clear(&mut app);
        assert_eq!(
            text(visual(&app, "months")),
            [
                format!("{march} 50"),
                format!("{} 20", if w.culture == "da-DK" { "juni" } else { "June" }),
                format!("{november} 80")
            ]
        );
        // Expanded to quarters, and moved down to months without their year.
        assert_eq!(
            text(visual(&app, "expanded")),
            [
                format!("2023 {q}1 10"),
                format!("2023 {q}2 20"),
                format!("2024 {q}1 40"),
                format!("2024 {q}4 80")
            ]
        );
        assert_eq!(visual(&app, "deeper"), visual(&app, "months"));
        // Every level of the rows, of which the matrix opens with the years.
        let matrix = visual(&app, "matrix");
        assert_eq!(matrix.len(), 1 + 2 + 4 + 4 + 4);
        assert_eq!(matrix[1][3..], ["2023", "", "", "", "30"]);
        let day = [
            "2024".to_string(),
            format!("{q}1"),
            march.into(),
            "9".into(),
            "40".into(),
        ];
        assert!(matrix.iter().any(|r| r[3..] == day), "{matrix:?}");
        let m = app.session().unwrap().project.model.clone();
        // The bookmark's filter is on the month.
        let b = &m.report.bookmarks[0];
        assert_eq!(b.report_filters.len(), 1);
        assert_eq!(
            b.report_filters[0].filter,
            FilterKind::Basic {
                values: vec![Some(march.into())],
                exclude: false
            }
        );
        let FieldRef::Column { table, column } = &b.report_filters[0].field.field else {
            panic!()
        };
        assert_eq!(
            m.column_label(table, column).unwrap(),
            format!("Sales[Sold].[{}]", w.month)
        );
    }
}

#[test]
fn a_page_filter_on_a_level_filters() {
    for old in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let file = project(tmp.path(), &ENGLISH, old, |_| {});
        if old {
            put(
                tmp.path(),
                "Shop.Report/report.json",
                &layout(&ENGLISH, true).to_string(),
            );
        } else {
            for (path, v) in pbir(&ENGLISH, true) {
                put(tmp.path(), &format!("Shop.Report/{path}"), &v.to_string());
            }
        }
        let (dir, _) = import(&file, &tmp.path().join("out")).unwrap();
        let app = open(tmp.path(), &dir);
        // 2023 by the time stamp and 2024 by the slicer: nothing.
        assert!(visual(&app, "months").is_empty());
        // Which doesn't narrow the slicer: its years are another table's.
        assert_eq!(text(visual(&app, "slicer")), ["2023", "2024"]);
    }
}

#[test]
fn an_export_has_the_date_tables_as_power_bi_wrote_them() {
    for w in [ENGLISH, DANISH] {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, _) = import(
            &project(tmp.path(), &w, false, |_| {}),
            &tmp.path().join("out"),
        )
        .unwrap();
        let mut app = open(tmp.path(), &dir);
        let before = app.session().unwrap().project.model.clone();
        let export = tmp.path().join("export");
        app.handle(Request::ExportPbip {
            dir: export.display().to_string(),
            options: None,
        })
        .unwrap();
        let read = |p: &str| std::fs::read_to_string(export.join(p)).unwrap();
        let def = "Shop.SemanticModel/definition";
        let model = read(&format!("{def}/model.tmdl"));
        assert!(
            model.contains("annotation __PBI_TimeIntelligenceEnabled = 1"),
            "{model}"
        );
        assert_eq!(model.matches("ref table DateTableTemplate_").count(), 0);
        assert_eq!(model.matches("ref table 'DateTableTemplate_").count(), 1);
        let hidden = read(&format!("{def}/tables/{SOLD}.tmdl"));
        for line in [
            "\tshowAsVariationsOnly",
            "\tisHidden",
            "\t\tdataCategory: PaddedDateTableDates",
            "\tannotation __PBI_LocalDateTable = true",
        ] {
            assert!(hidden.contains(line), "{line} in\n{hidden}");
        }
        let sales = read(&format!("{def}/tables/Sales.tmdl"));
        assert!(sales.contains("\t\tvariation Variation"), "{sales}");
        assert!(
            sales.contains(&format!("\t\t\tdefaultHierarchy: '{SOLD}'.")),
            "{sales}"
        );
        let relationships = read(&format!("{def}/relationships.tmdl"));
        assert_eq!(
            relationships
                .matches("joinOnDateBehavior: datePartOnly")
                .count(),
            2
        );
        let months = read("Shop.Report/definition/pages/p1/visuals/months/visual.json");
        assert!(months.contains("PropertyVariationSource"), "{months}");

        // Without charted's own notes in the report it reads the same.
        fn plain(dir: &Path) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    plain(&p);
                } else if p.extension().is_some_and(|x| x == "json") {
                    let mut v: Value =
                        serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
                    if let Some(o) = v.as_object_mut() {
                        o.remove("annotations");
                    }
                    std::fs::write(&p, v.to_string()).unwrap();
                }
            }
        }
        let fields = |m: &Model| -> Vec<(String, _, Vec<DrillStep>)> {
            m.report.pages[0]
                .visuals
                .iter()
                .map(|v| (v.id.clone(), v.roles.clone(), v.drill.clone()))
                .collect()
        };
        for strip in [false, true] {
            if strip {
                plain(&export.join("Shop.Report"));
            }
            let (back, report) = import(
                &export.join("Shop.pbip"),
                &tmp.path().join(format!("back{strip}")),
            )
            .unwrap();
            assert!(report.skipped.is_empty(), "{:#?}", report.skipped);
            let app = open(tmp.path(), &back);
            let now = &app.session().unwrap().project.model;
            assert_eq!(now.tables, before.tables);
            assert_eq!(now.relationships, before.relationships);
            assert_eq!(fields(now), fields(&before));
            check_measures(&app);
        }
    }
}

#[test]
fn a_missing_or_odd_date_table_is_on_the_import_report() {
    let table = |m: &mut Value, name: &str, f: &dyn Fn(&mut Value)| {
        let t = m
            .pointer_mut("/model/tables")
            .unwrap()
            .as_array_mut()
            .unwrap();
        f(t.iter_mut().find(|t| t["name"] == name).unwrap());
    };
    type Edit<'a> = Box<dyn Fn(&mut Value) + 'a>;
    let edits: Vec<(&str, Edit)> = vec![
        (
            "gone",
            Box::new(|m| {
                let t = m
                    .pointer_mut("/model/tables")
                    .unwrap()
                    .as_array_mut()
                    .unwrap();
                t.retain(|t| t["name"] != SOLD);
            }),
        ),
        (
            "not calculated",
            Box::new(|m| {
                table(m, SOLD, &|t| {
                    t["partitions"][0]["source"] =
                        json!({ "type": "m", "expression": "#table({}, {})" })
                })
            }),
        ),
        (
            "not a calendar",
            Box::new(|m| {
                table(m, SOLD, &|t| {
                    t["partitions"][0]["source"]["expression"] =
                        json!("GENERATESERIES ( 1, 1000000000000 )")
                })
            }),
        ),
        (
            "related to nothing",
            Box::new(|m| {
                let r = m
                    .pointer_mut("/model/relationships")
                    .unwrap()
                    .as_array_mut()
                    .unwrap();
                r.retain(|r| r["name"] != "r-sold");
            }),
        ),
    ];
    for (what, edit) in edits {
        let tmp = tempfile::tempdir().unwrap();
        let file = project(tmp.path(), &ENGLISH, true, edit);
        let (dir, report) =
            import(&file, &tmp.path().join("out")).unwrap_or_else(|e| panic!("{what}: {e}"));
        let line = report
            .skipped
            .iter()
            .find(|s| s.code == SkipCode::AutoDateTable)
            .unwrap_or_else(|| panic!("{what}: {:#?}", report.skipped));
        assert!(line.name.contains("Sold"), "{what}: {line:?}");
        let app = open(tmp.path(), &dir);
        // The other column's still works.
        assert_eq!(measure(&app, "On the 20th"), "20", "{what}");
        assert_eq!(measure(&app, "Total"), "155", "{what}");
    }
}

#[test]
fn a_date_far_away_doesnt_make_millions_of_rows() {
    let tmp = tempfile::tempdir().unwrap();
    let file = project(tmp.path(), &ENGLISH, true, |_| {});
    put(
        tmp.path(),
        "sales.csv",
        &format!("{CSV}0001-01-01,2024-01-01 00:00:00,1\n9999-12-31,2024-01-01 00:00:00,2\n"),
    );
    let (dir, _) = import(&file, &tmp.path().join("out")).unwrap();
    let app = open(tmp.path(), &dir);
    let s = app.session().unwrap();
    let t = s.project.model.table_by_name(SOLD).unwrap();
    let n = s
        .database()
        .json_rows(&format!("SELECT count(*) AS n FROM \"{}\"", t.source), None)
        .unwrap();
    // The years there are dates in, each whole: 2023, 2024 and 9999. DATE ( 1, 1, 1 ) is in
    // 1901, so Power BI's calendar doesn't reach back to the year 1.
    assert_eq!(n, [r#"{"n":1096}"#]);
    assert_eq!(measure(&app, "March"), "50");
    assert_eq!(measure(&app, "In 2024"), "2");
}

/// A template holds the model and the report, and no rows.
#[test]
fn a_template_brings_its_date_tables_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let csv = tmp.path().join("sales.csv");
    let schema = model(&DANISH, &csv).to_string();
    let file = common::write(
        tmp.path(),
        "Shop.pbit",
        &common::zip_of(&[
            ("DataModelSchema", &common::wide(&schema)),
            (
                "Report/Layout",
                &common::wide(&layout(&DANISH, false).to_string()),
            ),
        ]),
    );
    let (dir, report) = import(&file, &tmp.path().join("empty")).unwrap();
    let odd: Vec<_> = (report.skipped.iter())
        .filter(|s| s.code != SkipCode::DataNotFound)
        .collect();
    assert!(odd.is_empty(), "{odd:#?}");
    assert_eq!(report.tables, 1);
    let app = open(tmp.path(), &dir);
    let snap = app.session().unwrap().snapshot().unwrap();
    // Nothing is wrong with a calendar that has no dates to be of yet.
    assert!(snap.calc_errors.is_empty(), "{:?}", snap.calc_errors);
    assert!(visual(&app, "months").is_empty());

    // With its data the dates are there.
    put(tmp.path(), "sales.csv", CSV);
    let (dir, _) = import(&file, &tmp.path().join("full")).unwrap();
    check_measures(&open(tmp.path(), &dir));
}
