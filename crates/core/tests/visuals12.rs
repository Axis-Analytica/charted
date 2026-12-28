//! v1.2 visual queries against the Harbor & Pine sample: combo charts' line values,
//! conditional formatting's hidden values, Top N filters on pages and the report, and
//! small multiples.

use arrow_ipc::reader::StreamReader;
use charted_compiler::visual::VisualQuery;
use charted_core::{App, DataRequest, Request};
use charted_model::*;
use std::collections::BTreeMap;

struct Sample {
    app: App,
    page: String,
    _dir: tempfile::TempDir,
}

fn sample() -> Sample {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().join("state"));
    app.handle(Request::OpenSample {
        dir: Some(dir.path().join("sample").display().to_string()),
    })
    .unwrap();
    let page = app
        .session()
        .unwrap()
        .project
        .model
        .report
        .pages
        .last()
        .unwrap()
        .id
        .clone();
    Sample {
        app,
        page,
        _dir: dir,
    }
}

impl Sample {
    fn model(&self) -> Model {
        self.app.session().unwrap().project.model.clone()
    }

    fn col(&self, table: &str, column: &str) -> Projection {
        let m = self.model();
        let t = m.table_by_name(table).unwrap();
        Projection {
            field: FieldRef::Column {
                table: t.id.clone(),
                column: t.column_by_name(column).unwrap().id.clone(),
            },
            aggregation: None,
            display_name: None,
        }
    }

    fn measure(&self, name: &str) -> Projection {
        let m = self.model();
        let (t, me) = m
            .tables
            .iter()
            .find_map(|t| t.measures.iter().find(|x| x.name == name).map(|x| (t, x)))
            .unwrap();
        Projection {
            field: FieldRef::Measure {
                table: t.id.clone(),
                measure: me.id.clone(),
            },
            aggregation: None,
            display_name: None,
        }
    }

    fn commit(&mut self, changes: Vec<Change>) {
        self.app
            .handle(Request::Commit {
                label: "test".into(),
                changes,
            })
            .unwrap();
    }

    fn add(
        &mut self,
        id: &str,
        ty: &str,
        roles: Vec<(&str, Vec<Projection>)>,
        objects: serde_json::Value,
    ) {
        let visual = Visual {
            id: id.into(),
            visual_type: ty.into(),
            position: Position {
                x: 0.0,
                y: 0.0,
                width: 400.0,
                height: 300.0,
                z: 0,
            },
            roles: roles
                .into_iter()
                .map(|(r, ps)| (r.to_string(), ps))
                .collect(),
            filters: vec![],
            sort: None,
            objects: serde_json::from_value(objects).unwrap(),
            selection: None,
            drill: vec![],
            hidden: false,
        };
        let page = self.page.clone();
        self.commit(vec![Change::AddVisual {
            page,
            visual,
            index: None,
        }]);
    }

    fn filter(&mut self, visual: &str, filter: ReportFilter) {
        let model = self.model();
        let (page, v) = model.report.visual(visual).unwrap();
        self.commit(vec![Change::UpdateVisual {
            page: page.id.clone(),
            visual: Visual {
                filters: vec![filter],
                ..v.clone()
            },
        }]);
    }

    /// The visual's rows as named text cells.
    fn rows(&self, visual: &str) -> Vec<BTreeMap<String, String>> {
        let bytes = self
            .app
            .data(DataRequest::ReportVisual {
                visual: visual.into(),
                totals: false,
                filters: vec![],
                highlight: vec![],
                tag: None,
                search: None,
                roles: vec![],
            })
            .unwrap_or_else(|e| panic!("{}", e.message));
        named(bytes)
    }

    fn query(&self, query: VisualQuery) -> Vec<BTreeMap<String, String>> {
        named(self.app.data(DataRequest::Visual { query }).unwrap())
    }
}

fn named(bytes: Vec<u8>) -> Vec<BTreeMap<String, String>> {
    let reader = StreamReader::try_new(std::io::Cursor::new(bytes), None).unwrap();
    let mut rows = Vec::new();
    for batch in reader {
        let batch = batch.unwrap();
        let names: Vec<String> = batch
            .schema()
            .fields()
            .iter()
            .map(|f| f.name().clone())
            .collect();
        let fmts: Vec<_> = batch
            .columns()
            .iter()
            .map(|c| arrow_cast::display::ArrayFormatter::try_new(c, &Default::default()).unwrap())
            .collect();
        for r in 0..batch.num_rows() {
            rows.push(
                names
                    .iter()
                    .zip(&fmts)
                    .map(|(n, f)| (n.clone(), f.value(r).to_string()))
                    .collect(),
            );
        }
    }
    rows
}

fn cents(s: &str) -> String {
    s.parse::<f64>()
        .map(|x| format!("{:.2}", x))
        .unwrap_or_else(|_| s.to_string())
}

#[test]
fn combo_line_values_belong_to_the_category_not_the_legend() {
    let mut s = sample();
    let (year, channel) = (s.col("Date", "Year"), s.col("Store", "Channel"));
    let (sales, units) = (s.measure("Total Sales"), s.measure("Units"));
    s.add(
        "combo",
        "lineClusteredColumnComboChart",
        vec![
            ("category", vec![year.clone()]),
            ("series", vec![channel]),
            ("values", vec![sales]),
            ("lineValues", vec![units.clone()]),
        ],
        serde_json::json!({}),
    );
    let rows = s.rows("combo");
    assert!(rows.len() > 4, "{rows:?}");
    // Every legend value of a year has the year's units.
    let by_year: BTreeMap<String, String> = s
        .query(VisualQuery {
            groups: vec![year],
            values: vec![units],
            ..Default::default()
        })
        .into_iter()
        .map(|r| (r["g0"].clone(), cents(&r["v0"])))
        .collect();
    for r in &rows {
        assert_eq!(
            cents(&r["lineValues:0"]),
            by_year[&r["category:0"]],
            "{r:?}"
        );
        assert!(r.contains_key("series:0") && r.contains_key("key:series:0"));
    }
}

#[test]
fn area_charts_query_as_line_charts_do() {
    let mut s = sample();
    let roles = |s: &Sample| {
        vec![
            ("category", vec![s.col("Date", "Year")]),
            ("series", vec![s.col("Store", "Channel")]),
            ("values", vec![s.measure("Total Sales")]),
        ]
    };
    let r = roles(&s);
    s.add("line", "lineChart", r, serde_json::json!({}));
    let line = s.rows("line");
    assert!(line.len() > 4, "{line:?}");
    for ty in [
        "areaChart",
        "stackedAreaChart",
        "hundredPercentStackedAreaChart",
    ] {
        let r = roles(&s);
        s.add(ty, ty, r, serde_json::json!({}));
        assert_eq!(s.rows(ty), line, "{ty}");
    }
}

/// A scale of numbers or dates has only its own order, whatever the chart is sorted by, as
/// in Power BI: periods sorted by value ran backwards.
#[test]
fn a_line_over_numbers_goes_by_number_whatever_the_sort() {
    let mut s = sample();
    let by_value = |role: &str| VisualSort {
        role: role.into(),
        index: 0,
        descending: true,
    };
    let axis = |s: &mut Sample, id: &str, ty: &str, field: Projection, sort, kind: &str| {
        let values = s.measure("Total Sales");
        let roles = vec![("category", vec![field]), ("values", vec![values])];
        let objects = match kind {
            "" => serde_json::json!({}),
            k => serde_json::json!({ "categoryAxis": { "type": k } }),
        };
        s.add(id, ty, roles, objects);
        let (page, mut visual) = {
            let m = s.model();
            let (p, v) = m.report.visual(id).unwrap();
            (p.id.clone(), v.clone())
        };
        visual.sort = Some(sort);
        s.commit(vec![Change::UpdateVisual { page, visual }]);
        let rows = s.rows(id);
        rows.iter()
            .map(|r| r["category:0"].clone())
            .collect::<Vec<_>>()
    };
    let number = |v: &[String]| v.iter().map(|x| x.parse().unwrap()).collect::<Vec<i64>>();
    let month = s.col("Date", "MonthNumber");
    let in_order: Vec<i64> = (1..=12).collect();
    for ty in [
        "lineChart",
        "areaChart",
        "stackedAreaChart",
        "hundredPercentStackedAreaChart",
    ] {
        for kind in ["", "continuous"] {
            let id = format!("{ty}{kind}");
            let got = axis(&mut s, &id, ty, month.clone(), by_value("values"), kind);
            assert_eq!(number(&got), in_order, "{id}");
        }
        // Nor from the last to the first.
        let id = format!("{ty}-down");
        let got = axis(&mut s, &id, ty, month.clone(), by_value("category"), "");
        assert_eq!(number(&got), in_order, "{id}");
        // An axis of categories is sorted, and so are columns.
        let id = format!("{ty}-categories");
        let sorted = axis(
            &mut s,
            &id,
            ty,
            month.clone(),
            by_value("values"),
            "categorical",
        );
        assert_ne!(number(&sorted), in_order, "{id}");
        let id = format!("{ty}-columns");
        let columns = axis(
            &mut s,
            &id,
            "columnChart",
            month.clone(),
            by_value("values"),
            "",
        );
        assert_eq!(columns, sorted, "{id}");
    }
    // Names are categories, even where they have an order of their own.
    let names = s.col("Date", "MonthName");
    let sorted = axis(&mut s, "names", "lineChart", names, by_value("values"), "");
    assert_ne!(sorted[0], "January", "{sorted:?}");
}

#[test]
fn conditional_formatting_fields_are_hidden_values() {
    let mut s = sample();
    let (category, sales, units) = (
        s.col("Product", "Category"),
        s.measure("Total Sales"),
        s.measure("Units"),
    );
    let key = "m:sales:total|";
    s.add(
        "table",
        "table",
        vec![("columns", vec![category.clone(), sales])],
        serde_json::json!({ "conditionalFormatting": { key: { "icons": { "mode": "rules", "field": units, "rules": [] }, "background": { "mode": "gradient", "field": null } } } }),
    );
    let rows = s.rows("table");
    assert_eq!(rows.len(), 6);
    let by_cat: BTreeMap<String, String> = s
        .query(VisualQuery {
            groups: vec![category],
            values: vec![units],
            ..Default::default()
        })
        .into_iter()
        .map(|r| (r["g0"].clone(), cents(&r["v0"])))
        .collect();
    let hidden = format!("cf:{key}:icons");
    for r in &rows {
        assert_eq!(cents(&r[&hidden]), by_cat[&r["columns:0"]], "{r:?}");
        // A rule on the column's own values adds nothing.
        assert!(!r.contains_key(&format!("cf:{key}:background")));
    }
}

#[test]
fn top_n_filters_on_pages_and_the_report() {
    let mut s = sample();
    let (category, sales) = (s.col("Product", "Category"), s.measure("Total Sales"));
    s.add(
        "col",
        "columnChart",
        vec![
            ("category", vec![category.clone()]),
            ("values", vec![sales.clone()]),
        ],
        serde_json::json!({}),
    );
    let all: Vec<String> = s
        .rows("col")
        .iter()
        .map(|r| r["category:0"].clone())
        .collect();
    assert_eq!(all.len(), 6);
    let top = |count: u32, bottom: bool| ReportFilter {
        id: "f-top".into(),
        field: category.clone(),
        filter: FilterKind::TopN {
            count,
            bottom,
            by: sales.clone(),
        },
    };
    // Top 3 on the page: the three biggest, still ranked.
    let model = s.model();
    let mut settings = model.report.pages.last().unwrap().settings.clone();
    settings.filters = vec![top(3, false)];
    let page = s.page.clone();
    s.commit(vec![Change::SetPage { page, settings }]);
    let got: Vec<String> = s
        .rows("col")
        .iter()
        .map(|r| r["category:0"].clone())
        .collect();
    assert_eq!(got, all[..3]);
    // Bottom 2 on the report, with the page's Top 3 off.
    let model = s.model();
    let mut settings = model.report.pages.last().unwrap().settings.clone();
    settings.filters = vec![];
    let page = s.page.clone();
    s.commit(vec![
        Change::SetPage { page, settings },
        Change::SetReportFilters {
            filters: vec![top(2, true)],
        },
    ]);
    let got: Vec<String> = s
        .rows("col")
        .iter()
        .map(|r| r["category:0"].clone())
        .collect();
    assert_eq!(got, all[4..]);
}

#[test]
fn small_multiples_group_by_their_field() {
    let mut s = sample();
    let (category, region, sales) = (
        s.col("Product", "Category"),
        s.col("Store", "Region"),
        s.measure("Total Sales"),
    );
    s.add(
        "multi",
        "columnChart",
        vec![
            ("category", vec![category.clone()]),
            ("values", vec![sales.clone()]),
            ("smallMultiples", vec![region.clone()]),
        ],
        serde_json::json!({}),
    );
    let rows = s.rows("multi");
    let regions: std::collections::BTreeSet<&String> =
        rows.iter().map(|r| &r["smallMultiples:0"]).collect();
    assert!(regions.len() > 1, "{regions:?}");
    let expected = s
        .query(VisualQuery {
            groups: vec![category, region],
            values: vec![sales],
            ..Default::default()
        })
        .len();
    assert_eq!(rows.len(), expected);
    assert!(rows[0].contains_key("key:smallMultiples:0"));
}

/// A filter on a value decides which of the visual's rows are shown, and its totals and
/// subtotals add up those rows, not the ones whose own total would pass.
#[test]
fn a_value_filters_totals_add_up_the_rows_it_keeps() {
    let mut s = sample();
    let (category, region, sales) = (
        s.col("Product", "Category"),
        s.col("Store", "Region"),
        s.measure("Total Sales"),
    );
    s.add(
        "m",
        "matrix",
        vec![
            ("rows", vec![category.clone(), region.clone()]),
            ("values", vec![sales.clone()]),
        ],
        serde_json::json!({}),
    );
    s.add(
        "t",
        "table",
        vec![(
            "values",
            vec![category.clone(), region.clone(), sales.clone()],
        )],
        serde_json::json!({}),
    );
    let leaves = |s: &Sample| -> Vec<(String, String, f64)> {
        let deep = |r: &&BTreeMap<String, String>| r["level:rows"] == "2";
        let all = s.rows("m");
        let rows = all.iter().filter(deep);
        rows.map(|r| {
            (
                r["rows:0"].clone(),
                r["rows:1"].clone(),
                r["values:0"].parse().unwrap(),
            )
        })
        .collect()
    };
    let before = leaves(&s);
    let mut sorted: Vec<f64> = before.iter().map(|r| r.2).collect();
    sorted.sort_by(f64::total_cmp);
    let cut = sorted[sorted.len() / 2];
    let kept: Vec<_> = before.iter().filter(|r| r.2 > cut).cloned().collect();
    assert!(!kept.is_empty() && kept.len() < before.len());
    let filter = ReportFilter {
        id: "f-value".into(),
        field: sales.clone(),
        filter: FilterKind::Advanced {
            conditions: vec![Condition {
                op: FilterOp::Greater,
                value: Some(cut.to_string()),
                value2: None,
            }],
            or: false,
        },
    };
    for id in ["m", "t"] {
        s.filter(id, filter.clone());
    }
    assert_eq!(leaves(&s), kept);
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    for r in s.rows("m").iter().filter(|r| r["level:rows"] != "2") {
        let of = |x: &&(String, String, f64)| r["level:rows"] == "0" || x.0 == r["rows:0"];
        let want: f64 = kept.iter().filter(of).map(|x| x.2).sum();
        assert!(
            near(r["values:0"].parse().unwrap(), want),
            "{r:?}, not {want}"
        );
    }
    let bytes = s
        .app
        .data(DataRequest::ReportVisual {
            visual: "t".into(),
            totals: true,
            filters: vec![],
            highlight: vec![],
            tag: None,
            search: None,
            roles: vec![],
        })
        .unwrap();
    let total: f64 = named(bytes)[0]["values:2"].parse().unwrap();
    assert!(near(total, kept.iter().map(|x| x.2).sum()), "{total}");
}

/// As TOPN: all that tie for the last place are in.
#[test]
fn top_n_keeps_those_that_tie_for_the_last_place() {
    let mut s = sample();
    let category = s.col("Product", "Category");
    let mut one = category.clone();
    one.aggregation = Some(Aggregation::DistinctCount);
    s.add(
        "col",
        "columnChart",
        vec![
            ("category", vec![category.clone()]),
            ("values", vec![one.clone()]),
        ],
        serde_json::json!({}),
    );
    let filter = FilterKind::TopN {
        count: 2,
        bottom: false,
        by: one,
    };
    s.filter(
        "col",
        ReportFilter {
            id: "f-top".into(),
            field: category,
            filter,
        },
    );
    assert_eq!(s.rows("col").len(), 6);
}
