//! Report interactivity on the Harbor & Pine sample: slicers and the page's
//! interactions, highlights, the matrix's subtotals, relative dates and cancelling a
//! superseded query.

use arrow_ipc::reader::StreamReader;
use charted_compiler::visual::{QueryFilter, VisualQuery};
use charted_core::api::{ExportFormat, ExportedFile, Running};
use charted_core::explain::{ExplainPoint, ExplainRequest, Explained, MeasureDraft, VariableKind};
use charted_core::{ApiError, App, DataRequest, Request};
use charted_model::*;
use std::collections::HashMap;

type Row = HashMap<String, String>;

fn rows(bytes: Vec<u8>) -> Vec<Row> {
    let reader = StreamReader::try_new(std::io::Cursor::new(bytes), None).unwrap();
    let mut out = Vec::new();
    for batch in reader {
        let batch = batch.unwrap();
        let schema = batch.schema();
        let fmts: Vec<_> = batch
            .columns()
            .iter()
            .map(|c| arrow_cast::display::ArrayFormatter::try_new(c, &Default::default()).unwrap())
            .collect();
        for r in 0..batch.num_rows() {
            out.push(
                schema
                    .fields()
                    .iter()
                    .zip(&fmts)
                    .map(|(f, x)| (f.name().clone(), x.value(r).to_string()))
                    .collect(),
            );
        }
    }
    out
}

fn num(r: &Row, k: &str) -> f64 {
    r.get(k)
        .unwrap_or_else(|| panic!("no column {k} in {r:?}"))
        .parse()
        .unwrap_or(f64::NAN)
}

struct Sample {
    app: App,
    page: Id,
    /// The roles the report is viewed as.
    viewing: Vec<Id>,
    _dir: tempfile::TempDir,
}

impl Sample {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().join("state"));
        app.handle(Request::OpenSample {
            dir: Some(dir.path().join("p").display().to_string()),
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
        Self {
            app,
            page,
            viewing: Vec::new(),
            _dir: dir,
        }
    }

    fn model(&self) -> &Model {
        &self.app.session().unwrap().project.model
    }

    fn col(&self, table: &str, column: &str) -> Projection {
        let t = self.model().table_by_name(table).unwrap();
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
        let (t, m) = self
            .model()
            .tables
            .iter()
            .find_map(|t| t.measures.iter().find(|x| x.name == name).map(|x| (t, x)))
            .unwrap();
        Projection {
            field: FieldRef::Measure {
                table: t.id.clone(),
                measure: m.id.clone(),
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
            .unwrap_or_else(|e| panic!("{}", e.message));
    }

    fn add(&mut self, id: &str, kind: &str, roles: Vec<(&str, Vec<Projection>)>) {
        let visual = Visual {
            id: id.into(),
            visual_type: kind.into(),
            position: Position {
                x: 0.0,
                y: 0.0,
                width: 300.0,
                height: 200.0,
                z: 0,
            },
            roles: roles.into_iter().map(|(r, p)| (r.to_string(), p)).collect(),
            filters: vec![],
            sort: None,
            objects: Default::default(),
            selection: None,
            drill: Vec::new(),
            hidden: false,
        };
        let page = self.page.clone();
        self.commit(vec![Change::AddVisual {
            page,
            visual,
            index: None,
        }]);
    }

    fn update(&mut self, id: &str, f: impl FnOnce(&mut Visual)) {
        let mut v = self.model().report.visual(id).unwrap().1.clone();
        f(&mut v);
        let page = self.page.clone();
        self.commit(vec![Change::UpdateVisual { page, visual: v }]);
    }

    fn data(&self, id: &str, filters: Vec<QueryFilter>, highlight: Vec<QueryFilter>) -> Vec<Row> {
        self.search(id, filters, highlight, None)
    }

    fn search(
        &self,
        id: &str,
        filters: Vec<QueryFilter>,
        highlight: Vec<QueryFilter>,
        search: Option<&str>,
    ) -> Vec<Row> {
        rows(
            self.app
                .data(DataRequest::ReportVisual {
                    visual: id.into(),
                    totals: false,
                    filters,
                    highlight,
                    tag: None,
                    search: search.map(String::from),
                    roles: self.viewing.clone(),
                })
                .unwrap_or_else(|e| panic!("{}", e.message)),
        )
    }

    /// Exports to CSV, Excel or Parquet by the file's ending, as the roles viewed.
    fn export(
        &self,
        id: &str,
        path: &std::path::Path,
        filters: Vec<QueryFilter>,
    ) -> Result<ExportedFile, ApiError> {
        self.export_highlighted(id, path, filters, vec![])
    }

    fn export_highlighted(
        &self,
        id: &str,
        path: &std::path::Path,
        filters: Vec<QueryFilter>,
        highlight: Vec<QueryFilter>,
    ) -> Result<ExportedFile, ApiError> {
        let out = self.app.data(DataRequest::ExportVisual {
            visual: id.into(),
            path: path.display().to_string(),
            format: match path.extension().and_then(|e| e.to_str()) {
                Some("csv") => ExportFormat::Csv,
                Some("xlsx") => ExportFormat::Excel,
                _ => ExportFormat::Parquet,
            },
            guard: true,
            filters,
            highlight,
            roles: self.viewing.clone(),
            // Tags count for the whole process, and tests run side by side.
            tag: format!("export {}", self._dir.path().display()),
        })?;
        Ok(serde_json::from_slice(&out).unwrap())
    }

    /// Any SQL on the project's database, as rows.
    fn sql(&self, q: &str) -> Vec<Row> {
        rows(self.app.session().unwrap().database().arrow(q).unwrap())
    }

    /// A table's total row.
    fn totals(&self, id: &str) -> Row {
        let r = rows(
            self.app
                .data(DataRequest::ReportVisual {
                    visual: id.into(),
                    totals: true,
                    filters: vec![],
                    highlight: vec![],
                    tag: None,
                    search: None,
                    roles: self.viewing.clone(),
                })
                .unwrap_or_else(|e| panic!("{}", e.message)),
        );
        r.into_iter().next().expect("a total row")
    }

    fn total(&self, filters: Vec<QueryFilter>) -> f64 {
        let r = rows(
            self.app
                .data(DataRequest::Visual {
                    query: VisualQuery {
                        values: vec![self.measure("Total Sales")],
                        filters,
                        ..Default::default()
                    },
                })
                .unwrap(),
        );
        num(&r[0], "v0")
    }
}

fn equals(field: Projection, value: &str) -> QueryFilter {
    QueryFilter {
        field,
        filter: FilterKind::Basic {
            values: vec![Some(value.into())],
            exclude: false,
        },
    }
}

#[test]
fn slicers_filter_the_page_unless_the_interaction_is_off() {
    let mut s = Sample::new();
    let year = s.col("Date", "Year");
    let category = s.col("Product", "Category");
    let sales = s.measure("Total Sales");
    s.add(
        "chart",
        "columnChart",
        vec![
            ("category", vec![category.clone()]),
            ("values", vec![sales.clone()]),
        ],
    );
    s.add("slicer", "slicer", vec![("field", vec![year.clone()])]);

    let slicer = s.data("slicer", vec![], vec![]);
    let years: Vec<&str> = slicer.iter().map(|r| r["key:field:0"].as_str()).collect();
    assert_eq!(years, ["2022", "2023", "2024", "2025"]);

    let all: f64 = s
        .data("chart", vec![], vec![])
        .iter()
        .map(|r| num(r, "values:0"))
        .sum();
    s.update("slicer", |v| {
        v.selection = Some(FilterKind::Basic {
            values: vec![Some("2024".into())],
            exclude: false,
        })
    });
    let chart = s.data("chart", vec![], vec![]);
    let sliced: f64 = chart.iter().map(|r| num(r, "values:0")).sum();
    let expected = s.total(vec![equals(year.clone(), "2024")]);
    assert!((sliced - expected).abs() < 0.01, "{sliced} vs {expected}");
    assert!(sliced < all);
    // Keys are the group values as filters compare them.
    assert!(chart.iter().all(|r| r["key:category:0"] == r["category:0"]));
    // The slicer still lists every year (it doesn't filter itself).
    assert_eq!(s.data("slicer", vec![], vec![]).len(), 4);

    let page = s.page.clone();
    let mut settings = s.model().report.page(&page).unwrap().settings.clone();
    settings.interactions.push(Interaction {
        source: "slicer".into(),
        target: "chart".into(),
        kind: InteractionKind::None,
    });
    s.commit(vec![Change::SetPage {
        page: page.clone(),
        settings,
    }]);
    let unsliced: f64 = s
        .data("chart", vec![], vec![])
        .iter()
        .map(|r| num(r, "values:0"))
        .sum();
    assert!((unsliced - all).abs() < 0.01);
    let p = s.model().report.page(&page).unwrap();
    assert_eq!(p.interaction("slicer", "chart"), InteractionKind::None);
    assert_eq!(p.interaction("chart", "slicer"), InteractionKind::Filter);

    // A range slicer reports its field's smallest and largest values, under the
    // other slicers.
    s.add(
        "range",
        "slicer",
        vec![("field", vec![s.col("Date", "Date")])],
    );
    s.update("range", |v| {
        v.objects
            .insert("slicer".into(), serde_json::json!({ "style": "between" }));
    });
    let r = s.data("range", vec![], vec![]);
    assert_eq!(r.len(), 1);
    assert!(r[0]["min"].starts_with("2024-01-01"), "{r:?}");
    assert!(r[0]["max"].starts_with("2024-12-31"), "{r:?}");
}

/// A page's own filter on a drill-through field holds until something is drilled to the
/// page, which then takes its place. Its other filters stay.
#[test]
fn what_is_drilled_to_replaces_the_pages_own_choice() {
    let mut s = Sample::new();
    let year = s.col("Date", "Year");
    let category = s.col("Product", "Category");
    let sales = s.measure("Total Sales");
    s.add("card", "card", vec![("values", vec![sales])]);
    let page = s.page.clone();
    let mut settings = s.model().report.page(&page).unwrap().settings.clone();
    let filter = |id: &str, f: QueryFilter| ReportFilter {
        id: id.into(),
        field: f.field,
        filter: f.filter,
    };
    settings.drillthrough = vec![year.clone()];
    settings.filters = vec![filter("y", equals(year.clone(), "2024"))];
    s.commit(vec![Change::SetPage {
        page: page.clone(),
        settings: settings.clone(),
    }]);
    let shown = |s: &Sample, extra| num(&s.data("card", extra, vec![])[0], "values:0");
    let close = |a: f64, b: f64| assert!((a - b).abs() < 0.01, "{a} vs {b}");
    let of = |y: &str| equals(year.clone(), y);
    close(shown(&s, vec![]), s.total(vec![of("2024")]));
    let other = s.total(vec![of("2023")]);
    assert!(other > 0.0);
    close(shown(&s, vec![of("2023")]), other);

    // A field that isn't a drill-through field narrows, as before.
    settings.drillthrough = vec![category];
    s.commit(vec![Change::SetPage { page, settings }]);
    let both = s.data("card", vec![of("2023")], vec![]);
    assert!(
        both.first()
            .is_none_or(|r| r["values:0"].parse::<f64>().unwrap_or(0.0) == 0.0)
    );
}

#[test]
fn a_slicer_search_finds_values_past_the_ones_listed() {
    let mut s = Sample::new();
    s.add(
        "slicer",
        "slicer",
        vec![("field", vec![s.col("Customer", "CustomerKey")])],
    );
    // 20,000 customers; the slicer lists 5,000 of them.
    let listed = s.data("slicer", vec![], vec![]);
    assert_eq!(listed.len(), 5000);
    let keys: Vec<&str> = listed.iter().map(|r| r["key:field:0"].as_str()).collect();
    // The search runs before the limit, so it finds one that isn't listed.
    let missing = (1..=20_000)
        .map(|k| k.to_string())
        .find(|k| !keys.contains(&k.as_str()))
        .unwrap();
    let found = s.search("slicer", vec![], vec![], Some(&format!(" {missing} ")));
    assert!(
        found.iter().any(|r| r["key:field:0"] == missing),
        "{missing} not in {found:?}"
    );
    assert!(found.iter().all(|r| r["key:field:0"].contains(&missing)));
    // Quotes are text, not SQL.
    assert!(
        s.search("slicer", vec![], vec![], Some("1' OR '1'='1"))
            .is_empty()
    );
}

#[test]
fn highlights_are_computed_alongside_the_full_values() {
    let mut s = Sample::new();
    let category = s.col("Product", "Category");
    let region = s.col("Store", "Region");
    let sales = s.measure("Total Sales");
    s.add(
        "chart",
        "columnChart",
        vec![
            ("category", vec![category.clone()]),
            ("values", vec![sales.clone()]),
        ],
    );

    // Highlighting by a region: every category keeps its full value and gains a part.
    let r = s.data(
        "chart",
        vec![],
        vec![equals(region.clone(), "North America")],
    );
    assert_eq!(r.len(), 6);
    let full: Vec<f64> = r.iter().map(|x| num(x, "values:0")).collect();
    assert!(
        full.windows(2).all(|w| w[0] >= w[1]),
        "order kept: {full:?}"
    );
    for x in &r {
        let part = num(x, "hl:values:0");
        assert!(part > 0.0 && part < num(x, "values:0"), "{x:?}");
    }
    let parts: f64 = r.iter().map(|x| num(x, "hl:values:0")).sum();
    let west = s.total(vec![equals(region.clone(), "North America")]);
    assert!((parts - west).abs() < 0.01);

    // Highlighting one of its own categories leaves the others blank.
    let first = r[0]["key:category:0"].clone();
    let r = s.data("chart", vec![], vec![equals(category.clone(), &first)]);
    for x in &r {
        if x["key:category:0"] == first {
            assert_eq!(x["hl:values:0"], x["values:0"]);
        } else {
            assert_eq!(x["hl:values:0"], "");
        }
    }
    // A filter instead keeps only the matching rows.
    let r = s.data("chart", vec![equals(category, &first)], vec![]);
    assert_eq!(r.len(), 1);
}

#[test]
fn matrix_returns_every_level_with_recomputed_subtotals() {
    let mut s = Sample::new();
    let category = s.col("Product", "Category");
    let subcategory = s.col("Product", "Subcategory");
    let year = s.col("Date", "Year");
    let sales = s.measure("Total Sales");
    s.add(
        "m",
        "matrix",
        vec![
            ("rows", vec![category.clone(), subcategory.clone()]),
            ("columns", vec![year.clone()]),
            ("values", vec![sales.clone()]),
        ],
    );
    let r = s.data("m", vec![], vec![]);
    let level = |a: &str, b: &str| -> Vec<&Row> {
        r.iter()
            .filter(|x| x["level:rows"] == a && x["level:columns"] == b)
            .collect()
    };
    let grand = level("0", "0");
    assert_eq!(grand.len(), 1);
    let total = s.total(vec![]);
    assert!((num(grand[0], "values:0") - total).abs() < 0.01);
    assert_eq!(level("0", "1").len(), 4, "a total per year");
    assert_eq!(level("1", "0").len(), 6, "a subtotal per category");
    let sum: f64 = level("1", "0").iter().map(|x| num(x, "values:0")).sum();
    assert!((sum - total).abs() < 0.01);
    let leaves = level("2", "1");
    assert!(leaves.len() > 20);
    assert!(
        leaves
            .iter()
            .all(|x| !x["rows:1"].is_empty() && !x["columns:0"].is_empty())
    );
    // Each level is in order: categories ascend.
    let cats: Vec<&str> = level("1", "0")
        .iter()
        .map(|x| x["rows:0"].as_str())
        .collect();
    let mut sorted = cats.clone();
    sorted.sort();
    assert_eq!(cats, sorted);
    let order: Vec<f64> = level("1", "0").iter().map(|x| num(x, "order")).collect();
    assert_eq!(order, (1..=6).map(f64::from).collect::<Vec<_>>());
}

#[test]
fn relative_dates_are_relative_to_today() {
    let s = Sample::new();
    let date = s.col("Date", "Date");
    let rel = |period, count, unit| QueryFilter {
        field: date.clone(),
        filter: FilterKind::RelativeDate {
            period,
            count,
            unit,
        },
    };
    let all = s.total(vec![]);
    // The sample covers 2022–2025.
    let decade = s.total(vec![rel(RelativePeriod::Last, 10, DateUnit::Years)]);
    assert!((decade - all).abs() < 0.01);
    let next = s.total(vec![rel(RelativePeriod::Next, 3, DateUnit::Months)]);
    assert!(next.is_nan(), "nothing in the future: {next}");

    // The ranges themselves, checked in DuckDB.
    let db = s.app.session().unwrap().database();
    let check = |period, count, unit, expect: &str| {
        let (lo, hi) = charted_compiler::visual::relative_range(period, count, unit);
        let got: Vec<String> = db
            .json_rows(
                &format!("SELECT ({hi}) - ({lo}) AS days, ({expect}) AS ok"),
                None,
            )
            .unwrap();
        assert!(
            got[0].contains("\"ok\":true"),
            "{period:?} {count} {unit:?}: {got:?}"
        );
    };
    check(
        RelativePeriod::Last,
        7,
        DateUnit::Days,
        &format!(
            "({}) - ({}) = 7",
            "CAST(current_date + 1 AS DATE)", "CAST(current_date - 6 AS DATE)"
        ),
    );
    check(
        RelativePeriod::This,
        1,
        DateUnit::Months,
        "day(CAST(date_trunc('month', current_date) AS DATE)) = 1",
    );
    check(RelativePeriod::Last, 1, DateUnit::Years, "TRUE");
}

#[test]
fn a_newer_tagged_query_cancels_the_running_one() {
    let s = Sample::new();
    let db = s.app.session().unwrap().database().clone();
    let running = Running::default();
    let slow = "SELECT count(*) FROM range(20000000000) AS a(x) WHERE x % 7 = 3";
    let first = {
        let (db, running) = (db.clone(), running.clone());
        std::thread::spawn(move || running.job(db, slow.into(), "v1").run())
    };
    std::thread::sleep(std::time::Duration::from_millis(400));
    let second = running.job(db, "SELECT 42 AS x".into(), "v1").run();
    assert!(second.is_ok());
    let first = first.join().unwrap();
    assert_eq!(first.err().map(|e| e.code), Some("cancelled".into()));
}

#[test]
fn themes_import_and_visual_data_exports_as_csv() {
    let mut s = Sample::new();
    let dir = tempfile::tempdir().unwrap();
    let theme = dir.path().join("tidal.json");
    std::fs::write(
        &theme,
        r##"{"name":"Tidal","dataColors":["#094782","#0B72D7"],"background":"#FFFFFF","foreground":"#252423"}"##,
    )
    .unwrap();
    s.app
        .handle(Request::ImportTheme {
            path: theme.display().to_string(),
        })
        .unwrap();
    assert_eq!(s.model().report.theme.as_ref().unwrap().name, "Tidal");
    s.app.handle(Request::Undo).unwrap();
    assert!(s.model().report.theme.is_none());
    std::fs::write(&theme, "{}").unwrap();
    assert!(
        s.app
            .handle(Request::ImportTheme {
                path: theme.display().to_string()
            })
            .is_err()
    );

    let category = s.col("Product", "Category");
    let sales = s.measure("Total Sales");
    s.add(
        "chart",
        "columnChart",
        vec![
            ("category", vec![category.clone()]),
            ("values", vec![sales]),
        ],
    );
    let csv = dir.path().join("out.csv");
    s.export("chart", &csv, vec![equals(category, "Camping")])
        .unwrap();
    let text = std::fs::read_to_string(&csv).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "Category,Total Sales");
    assert_eq!(lines.len(), 2);
    assert!(lines[1].starts_with("Camping,"));
}

#[test]
fn drilling_a_hierarchy_shows_one_level_filtered_to_its_members() {
    let mut s = Sample::new();
    let (year, quarter, month) = (
        s.col("Date", "Year"),
        s.col("Date", "Quarter"),
        s.col("Date", "MonthName"),
    );
    s.add(
        "drill",
        "columnChart",
        vec![
            (
                "category",
                vec![year.clone(), quarter.clone(), month.clone()],
            ),
            ("values", vec![s.measure("Total Sales")]),
        ],
    );
    let cats = |rows: &[Row], k: &str| rows.iter().map(|r| r[k].clone()).collect::<Vec<_>>();
    // The top level only.
    let top = s.data("drill", vec![], vec![]);
    assert_eq!(cats(&top, "category:0"), ["2022", "2023", "2024", "2025"]);
    assert!(!top[0].contains_key("category:1"));
    // Into 2024: its quarters, adding up to the year.
    s.update("drill", |v| {
        v.drill = vec![DrillStep::Into {
            keys: vec![Some("2024".into())],
        }]
    });
    let q = s.data("drill", vec![], vec![]);
    let mut quarters = cats(&q, "category:1");
    quarters.sort();
    assert_eq!(quarters, ["Q1", "Q2", "Q3", "Q4"]);
    let sum: f64 = q.iter().map(|r| num(r, "values:0")).sum();
    let y2024 = top.iter().find(|r| r["category:0"] == "2024").unwrap();
    assert!((sum - num(y2024, "values:0")).abs() < 0.01);
    // Next level for everything: quarters of every year (summed across years).
    s.update("drill", |v| v.drill = vec![DrillStep::Next]);
    assert_eq!(s.data("drill", vec![], vec![]).len(), 4);
    // Expand all down: year and quarter together.
    s.update("drill", |v| v.drill = vec![DrillStep::Expand]);
    let e = s.data("drill", vec![], vec![]);
    assert_eq!(e.len(), 16);
    assert!(e[0].contains_key("category:0") && e[0].contains_key("key:category:1"));
    // Then into "2025 Q3": its months.
    s.update("drill", |v| {
        v.drill.push(DrillStep::Into {
            keys: vec![Some("2025".into()), Some("Q3".into())],
        })
    });
    assert_eq!(
        cats(&s.data("drill", vec![], vec![]), "category:2"),
        ["July", "August", "September"]
    );
}

fn role(id: &str, filters: Vec<(&Id, &str)>) -> Role {
    Role {
        id: id.into(),
        name: id.into(),
        description: None,
        filters: filters
            .into_iter()
            .map(|(t, e)| RoleFilter {
                table: t.clone(),
                expression: e.into(),
            })
            .collect(),
        members: vec![],
        extras: Default::default(),
    }
}

/// View as: the roles' filters restrict every query a report visual makes (cards,
/// slicers, totals, filter cards, exports), and several roles combine as a union.
#[test]
fn viewing_as_roles_restricts_every_report_query() {
    let mut s = Sample::new();
    let region = s.col("Store", "Region");
    let category = s.col("Product", "Category");
    let sales = s.measure("Total Sales");
    let store = s.model().table_by_name("Store").unwrap().id.clone();
    let product = s.model().table_by_name("Product").unwrap().id.clone();
    s.commit(vec![
        Change::AddRole {
            role: role("north", vec![(&store, "Store[Region] = \"North America\"")]),
            index: None,
        },
        Change::AddRole {
            role: role("europe", vec![(&store, "[Region] = \"Europe\"")]),
            index: None,
        },
        Change::AddRole {
            role: role(
                "camping",
                vec![(&product, "Product[Category] = \"Camping\"")],
            ),
            index: None,
        },
    ]);
    s.add("card", "card", vec![("values", vec![sales.clone()])]);
    s.add("slicer", "slicer", vec![("field", vec![region.clone()])]);
    s.add(
        "table",
        "table",
        vec![("values", vec![category.clone(), sales.clone()])],
    );
    let card = |s: &Sample| num(&s.data("card", vec![], vec![])[0], "values:0");
    let everything = card(&s);
    let na = s.total(vec![equals(region.clone(), "North America")]);
    let eu = s.total(vec![equals(region.clone(), "Europe")]);
    assert!(na > 0.0 && na < everything);

    s.viewing = vec!["north".into()];
    assert!((card(&s) - na).abs() < 0.01);
    let listed: Vec<String> = s
        .data("slicer", vec![], vec![])
        .iter()
        .map(|r| r["key:field:0"].clone())
        .collect();
    assert_eq!(listed, vec!["North America".to_string()]);
    let rows: f64 = s
        .data("table", vec![], vec![])
        .iter()
        .map(|r| num(r, "values:1"))
        .sum();
    assert!((rows - na).abs() < 0.01);

    // The union of two roles on the same table.
    s.viewing = vec!["north".into(), "europe".into()];
    assert!((card(&s) - (na + eu)).abs() < 0.01);
    // A role that leaves Store unrestricted makes the union unrestricted there.
    s.viewing = vec!["north".into(), "camping".into()];
    assert!((card(&s) - everything).abs() < 0.01);
    s.viewing = vec![];
    assert!((card(&s) - everything).abs() < 0.01);

    // Filter cards list what the role sees.
    let values: serde_json::Value = serde_json::from_slice(
        &s.app
            .data(DataRequest::FieldValues {
                field: region.clone(),
                filters: vec![],
                search: None,
                limit: 100,
                roles: vec!["europe".into()],
            })
            .unwrap(),
    )
    .unwrap();
    assert_eq!(values["total"], 1, "{values}");

    // Exports too.
    let csv = s._dir.path().join("roles.csv");
    s.viewing = vec!["camping".into()];
    s.export("table", &csv, vec![]).unwrap();
    let text = std::fs::read_to_string(&csv).unwrap();
    assert_eq!(text.lines().count(), 2, "{text}");
    assert!(text.contains("Camping"));

    // A filter must be a row condition.
    let err = s
        .app
        .handle(Request::Commit {
            label: "test".into(),
            changes: vec![Change::AddRole {
                role: role("bad", vec![(&store, "SUM ( Sales[Quantity] ) > 0")]),
                index: None,
            }],
        })
        .unwrap_err();
    assert!(
        err.message.contains("condition on each row"),
        "{}",
        err.message
    );
}

/// Field parameters: a visual using the parameter's column shows the fields picked in
/// it by a slicer (all of them, in order, when nothing is picked), and the snapshot
/// carries the expanded roles the UI renders.
#[test]
fn field_parameters_show_the_fields_picked_in_their_slicer() {
    let mut s = Sample::new();
    let category = s.col("Product", "Category");
    s.commit(vec![Change::AddTable {
        table: Table {
            id: "metric".into(),
            name: "Metric".into(),
            description: None,
            source: String::new(),
            columns: vec![],
            measures: vec![],
            hierarchies: vec![],
            hidden: false,
            is_date_table: false,
            calculation_group: None,
            calculated: Some(CalculatedTable {
                expression: "{ ( \"Cost\", NAMEOF ( Sales[Total Cost] ), 1 ), ( \"Units\", NAMEOF ( [Units] ), 0 ) }".into(),
                language: ExpressionLanguage::Dax,
            }),
            extras: Default::default(),
        },
        index: None,
    }]);
    let label = s.col("Metric", "Value1");
    s.add(
        "chart",
        "columnChart",
        vec![
            ("category", vec![category.clone()]),
            ("values", vec![label.clone()]),
        ],
    );
    s.add("pick", "slicer", vec![("field", vec![label.clone()])]);

    // Nothing picked: both measures, in their order (Units first).
    let names = |s: &Sample| -> Vec<String> {
        let (page, v) = s.model().report.visual("chart").unwrap();
        charted_core::fieldparams::expand(s.model(), page, v).unwrap()["values"]
            .iter()
            .map(|p| charted_core::visualq::projection_name(s.model(), p))
            .collect()
    };
    assert_eq!(names(&s), ["Units", "Total Cost"]);
    let rows = s.data("chart", vec![], vec![]);
    assert!(rows.len() > 1);
    assert!(
        rows.iter()
            .all(|r| r.contains_key("values:0") && r.contains_key("values:1"))
    );

    // The slicer lists the labels; picking Cost leaves one value, the cost.
    let listed: Vec<String> = s
        .data("pick", vec![], vec![])
        .iter()
        .map(|r| r["key:field:0"].clone())
        .collect();
    assert_eq!(listed.len(), 2, "{listed:?}");
    s.update("pick", |v| {
        v.selection = Some(FilterKind::Basic {
            values: vec![Some("Cost".into())],
            exclude: false,
        })
    });
    assert_eq!(names(&s), ["Total Cost"]);
    let rows = s.data("chart", vec![], vec![]);
    assert!(rows.iter().all(|r| !r.contains_key("values:1")));
    let cost: f64 = rows.iter().map(|r| num(r, "values:0")).sum();
    assert!(cost > 0.0);

    // The snapshot has the expanded roles, for the chart but not the slicer.
    let snapshot = s.app.session().unwrap().snapshot().unwrap();
    assert_eq!(
        snapshot.expanded_roles.keys().collect::<Vec<_>>(),
        ["chart"]
    );
}

fn calculation_group(id: &str, name: &str, precedence: i32, items: &[(&str, &str)]) -> Change {
    Change::AddTable {
        table: Table {
            id: id.into(),
            name: name.into(),
            description: None,
            source: String::new(),
            columns: vec![],
            measures: vec![],
            hierarchies: vec![],
            hidden: false,
            is_date_table: false,
            calculation_group: Some(CalculationGroup {
                precedence,
                items: items
                    .iter()
                    .map(|(n, e)| CalculationItem {
                        name: n.to_string(),
                        expression: e.to_string(),
                        format_string: None,
                        description: None,
                    })
                    .collect(),
            }),
            calculated: None,
            extras: Default::default(),
        },
        index: None,
    }
}

/// Items that build on others of their group, as Microsoft's own time intelligence example
/// does: the year before, the change on it, and that as a share.
#[test]
fn calculation_items_can_use_the_groups_other_items() {
    let mut s = Sample::new();
    let py = "CALCULATE ( SELECTEDMEASURE (), SAMEPERIODLASTYEAR ( 'Date'[Date] ) )";
    let group = calculation_group(
        "time",
        "Time",
        0,
        &[
            ("Now", "SELECTEDMEASURE ()"),
            ("PY", py),
            (
                "YoY",
                "SELECTEDMEASURE () - CALCULATE ( SELECTEDMEASURE (), 'Time'[Name] = \"PY\" )",
            ),
            (
                "YoY %",
                "DIVIDE ( CALCULATE ( SELECTEDMEASURE (), Time[Name] = \"YoY\" ), CALCULATE ( SELECTEDMEASURE (), 'Time'[Name] = \"PY\", ALL ( Product ) ) )",
            ),
            (
                "Round",
                "CALCULATE ( SELECTEDMEASURE (), 'Time'[Name] = \"Round\" )",
            ),
            (
                "Odd",
                "CALCULATE ( SELECTEDMEASURE (), 'Time'[Name] IN { \"PY\", \"YoY\" } )",
            ),
        ],
    );
    s.commit(vec![group]);
    let (item, year, units) = (
        s.col("Time", "Name"),
        s.col("Date", "Year"),
        s.measure("Units"),
    );
    let one_of = |s: &mut Sample, names: &[&str]| {
        s.update("grid", |v| {
            v.filters = vec![ReportFilter {
                id: "f".into(),
                field: item.clone(),
                filter: FilterKind::Basic {
                    values: names.iter().map(|n| Some(n.to_string())).collect(),
                    exclude: false,
                },
            }]
        })
    };
    s.add(
        "grid",
        "table",
        vec![("values", vec![item.clone(), year, units])],
    );
    one_of(&mut s, &["Now", "PY", "YoY", "YoY %"]);
    let got: HashMap<(String, String), f64> = s
        .data("grid", vec![], vec![])
        .iter()
        .filter(|r| r.contains_key("values:2"))
        .map(|r| {
            (
                (r["key:values:0"].clone(), r["key:values:1"].clone()),
                num(r, "values:2"),
            )
        })
        .collect();
    let of = |item: &str, year: &str| got.get(&(item.to_string(), year.to_string())).copied();
    let mut years = 0;
    for ((name, year), now) in &got {
        let Some(py) = of("PY", year).filter(|_| name == "Now") else {
            continue;
        };
        years += 1;
        assert_eq!(of("YoY", year), Some(now - py), "{year}");
        let share = of("YoY %", year).unwrap();
        assert!((share - (now - py) / py).abs() < 1e-9, "{year}: {share}");
    }
    assert!(years > 0, "{got:?}");
    // One that goes round in a circle, or picks others in a way charted doesn't follow, is
    // an error rather than another item's value.
    for name in ["Round", "Odd"] {
        one_of(&mut s, &[name]);
        let asked = s.app.data(DataRequest::ReportVisual {
            visual: "grid".into(),
            totals: false,
            filters: vec![],
            highlight: vec![],
            tag: None,
            search: None,
            roles: vec![],
        });
        assert!(
            asked.as_ref().is_err_and(|e| e.message.contains(name)),
            "{name}: {asked:?}"
        );
    }
    let (unread, formats) = charted_core::calcgroups::limits(s.model());
    assert_eq!(unread, ["Time[Round]", "Time[Odd]"]);
    assert!(formats.is_empty());
}

#[test]
fn calculation_groups_apply_the_items_picked_to_a_visuals_measures() {
    let mut s = Sample::new();
    let category = s.col("Product", "Category");
    let units = s.measure("Units");
    s.commit(vec![
        calculation_group(
            "scale",
            "Scale",
            0,
            &[
                ("Current", "SELECTEDMEASURE ()"),
                ("Double", "SELECTEDMEASURE () * 2"),
                (
                    "Units x10",
                    "IF ( ISSELECTEDMEASURE ( [Units] ), SELECTEDMEASURE () * 10, SELECTEDMEASURE () )",
                ),
                (
                    "Footwear",
                    "CALCULATE ( SELECTEDMEASURE (), 'Product'[Category] = \"Footwear\" )",
                ),
                ("PY", "CALCULATE ( SELECTEDMEASURE (), SAMEPERIODLASTYEAR ( 'Date'[Date] ) )"),
            ],
        ),
        calculation_group("plus", "Plus", 10, &[("Plus one", "SELECTEDMEASURE () + 1")]),
    ]);
    let item = s.col("Scale", "Name");
    let plus = s.col("Plus", "Name");
    s.add(
        "chart",
        "columnChart",
        vec![
            ("category", vec![category.clone()]),
            ("values", vec![units.clone()]),
        ],
    );
    s.add("pick", "slicer", vec![("field", vec![item.clone()])]);
    let by_category = |s: &Sample| -> HashMap<String, f64> {
        s.data("chart", vec![], vec![])
            .iter()
            .map(|r| (r["key:category:0"].clone(), num(r, "values:0")))
            .collect()
    };
    let base = by_category(&s);
    assert!(base.len() > 1, "{base:?}");

    // The slicer lists the items in order; picking Double doubles every value.
    let listed: Vec<String> = s
        .data("pick", vec![], vec![])
        .iter()
        .map(|r| r["key:field:0"].clone())
        .collect();
    assert_eq!(listed, ["Current", "Double", "Units x10", "Footwear", "PY"]);
    let pick = |s: &mut Sample, id: &str, values: &[&str]| {
        let values = values.iter().map(|v| Some(v.to_string())).collect();
        s.update(id, |v| {
            v.selection = Some(FilterKind::Basic {
                values,
                exclude: false,
            })
        });
    };
    pick(&mut s, "pick", &["Double"]);
    let doubled = by_category(&s);
    for (k, v) in &base {
        assert_eq!(doubled[k], v * 2.0, "{k}");
    }
    pick(&mut s, "pick", &["Units x10"]);
    for (k, v) in by_category(&s) {
        assert_eq!(v, base[&k] * 10.0, "{k}");
    }
    pick(&mut s, "pick", &["Footwear"]);
    for (_, v) in by_category(&s) {
        assert_eq!(v, base["Footwear"]);
    }
    // Last year's units, by year: each year shows the year before's.
    let year = s.col("Date", "Year");
    s.add(
        "years",
        "columnChart",
        vec![
            ("category", vec![year.clone()]),
            ("values", vec![units.clone()]),
        ],
    );
    let by_year = |s: &Sample| -> std::collections::BTreeMap<i64, f64> {
        s.data("years", vec![], vec![])
            .iter()
            .map(|r| (r["key:category:0"].parse().unwrap(), num(r, "values:0")))
            .collect()
    };
    pick(&mut s, "pick", &["PY"]);
    let py = by_year(&s);
    s.update("pick", |v| v.selection = None);
    let now = by_year(&s);
    assert!(now.len() > 1, "{now:?}");
    for (y, v) in &now {
        if let Some(prev) = py.get(&(y + 1)) {
            assert_eq!(prev, v, "{y}");
        }
    }
    s.commit(vec![Change::RemoveVisual {
        page: s.page.clone(),
        visual: "years".into(),
    }]);
    // Two items picked and the column not on an axis: no item applies.
    pick(&mut s, "pick", &["Double", "Units x10"]);
    assert_eq!(by_category(&s), base);

    // With the higher precedence group also picked, its item applies outermost.
    pick(&mut s, "pick", &["Double"]);
    s.add("pick2", "slicer", vec![("field", vec![plus.clone()])]);
    pick(&mut s, "pick2", &["Plus one"]);
    for (k, v) in by_category(&s) {
        assert_eq!(v, base[&k] * 2.0 + 1.0, "{k}");
    }

    // On a table's rows, each row shows its item; the total row shows the measure.
    s.update("pick", |v| v.selection = None);
    s.update("pick2", |v| v.selection = None);
    s.add(
        "grid",
        "table",
        vec![(
            "values",
            vec![item.clone(), category.clone(), units.clone()],
        )],
    );
    let rows = s.data("grid", vec![], vec![]);
    let total: f64 = base.values().sum();
    for r in &rows {
        let k = &r["key:values:1"];
        let want = match r["key:values:0"].as_str() {
            "Double" => base[k] * 2.0,
            "Units x10" => base[k] * 10.0,
            "Footwear" => base["Footwear"],
            "PY" => continue,
            _ => base[k],
        };
        assert_eq!(num(r, "values:2"), want, "{r:?}");
    }
    assert!(rows.len() >= base.len() * 4, "{}", rows.len());
    assert_eq!(num(&s.totals("grid"), "values:2"), total);
}

/// An export holds every row of the visual's query, not only the ones drawn, in each
/// format, and leaves nothing beside the file.
#[test]
fn exports_hold_every_row_past_the_limit_for_drawing() {
    let mut s = Sample::new();
    let order = s.col("Sales", "OrderNumber");
    s.add(
        "orders",
        "table",
        vec![(
            "values",
            vec![
                order,
                s.col("Date", "Date"),
                s.measure("Units"),
                s.measure("Total Sales"),
            ],
        )],
    );
    let drawn = s.data("orders", vec![], vec![]).len();
    let source = s.model().table_by_name("Sales").unwrap().source.clone();
    let truth = &s.sql(&format!(
        "SELECT count(DISTINCT \"OrderNumber\") AS n, sum(\"Quantity\") AS units, round(sum(\"Amount\"), 2) AS sales FROM \"{source}\""
    ))[0];
    let all = num(truth, "n") as u64;
    assert!(drawn as u64 <= 5_000 && all > 50_000, "{drawn} of {all}");

    let dir = tempfile::tempdir().unwrap();
    for (name, read) in [("o.csv", "read_csv"), ("o.parquet", "read_parquet")] {
        let path = dir.path().join(name);
        let out = s.export("orders", &path, vec![]).unwrap();
        assert_eq!(out.rows, all);
        let r = &s.sql(&format!(
            "SELECT count(DISTINCT \"OrderNumber\") AS n, sum(\"Units\") AS units, round(sum(\"Total Sales\"), 2) AS sales, any_value(typeof(\"Date\")) AS t, any_value(typeof(\"Units\")) AS u FROM {read}('{}')",
            path.display()
        ))[0];
        assert_eq!(r["n"], truth["n"], "{name}");
        assert_eq!(num(r, "units"), num(truth, "units"), "{name}");
        assert!(
            (num(r, "sales") - num(truth, "sales")).abs() < 0.05,
            "{name}"
        );
        assert_eq!(r["t"], "DATE", "{name}");
    }
    let path = dir.path().join("o.xlsx");
    let out = s.export("orders", &path, vec![]).unwrap();
    assert_eq!((out.rows, out.sheets), (all, 1));
    use calamine::{DataType as _, Reader};
    let mut book: calamine::Xlsx<_> = calamine::open_workbook(&path).unwrap();
    let sheet = book.worksheet_range("Data").unwrap();
    assert_eq!(sheet.height() as u64, all + 1);
    let units: f64 = sheet.rows().skip(1).filter_map(|r| r[2].as_f64()).sum();
    assert_eq!(units, num(truth, "units"));
    assert!(sheet[(1, 1)].is_datetime(), "{:?}", sheet[(1, 1)]);
    let mut names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["o.csv", "o.parquet", "o.xlsx"]);
}

/// What restricts the visual restricts the file: filters, a slicer, the drill and a
/// highlight, which gets columns of its own.
#[test]
fn exports_follow_filters_slicers_drill_and_highlight() {
    let mut s = Sample::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.csv");
    let (year, quarter) = (s.col("Date", "Year"), s.col("Date", "Quarter"));
    let (category, region) = (s.col("Product", "Category"), s.col("Store", "Region"));
    s.add(
        "chart",
        "columnChart",
        vec![
            ("category", vec![year.clone(), quarter]),
            ("values", vec![s.measure("Total Sales")]),
        ],
    );
    s.add("slicer", "slicer", vec![("field", vec![region])]);
    s.update("slicer", |v| {
        v.selection = Some(FilterKind::Basic {
            values: vec![Some("Europe".into())],
            exclude: false,
        })
    });
    s.update("chart", |v| {
        v.drill = vec![DrillStep::Into {
            keys: vec![Some("2024".into())],
        }]
    });
    let filters = vec![equals(category.clone(), "Camping")];
    let highlight = vec![equals(s.col("Store", "Channel"), "Online")];
    let drawn = s.data("chart", filters.clone(), highlight.clone());
    assert_eq!(drawn.len(), 4);
    s.export_highlighted("chart", &path, filters, highlight)
        .unwrap();
    let file = s.sql(&format!("SELECT * FROM read_csv('{}')", path.display()));
    assert_eq!(file.len(), 4);
    for (a, b) in drawn.iter().zip(&file) {
        assert_eq!(a["category:1"], b["Quarter"]);
        assert!((num(a, "values:0") - num(b, "Total Sales")).abs() < 0.01);
        assert_eq!(
            a["hl:values:0"].is_empty(),
            b["Total Sales (highlighted)"].is_empty()
        );
        if !a["hl:values:0"].is_empty() {
            assert!((num(a, "hl:values:0") - num(b, "Total Sales (highlighted)")).abs() < 0.01);
        }
    }
}

/// A matrix is written as one flat table, rows before columns, down to the last level
/// and without subtotals. Two fields of one name are told apart.
#[test]
fn a_matrix_exports_flat_without_subtotals() {
    let mut s = Sample::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.csv");
    s.add(
        "matrix",
        "matrix",
        vec![
            (
                "rows",
                vec![s.col("Product", "Category"), s.col("Store", "City")],
            ),
            (
                "columns",
                vec![s.col("Customer", "City"), s.col("Date", "Year")],
            ),
            ("values", vec![s.measure("Units")]),
        ],
    );
    s.export("matrix", &path, vec![]).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        text.lines().next().unwrap(),
        "Category,City (Store),City (Customer),Year,Units"
    );
    let sum = &s.sql(&format!(
        "SELECT sum(\"Units\") AS u, count(*) AS n, count(DISTINCT (\"Category\", \"City (Store)\", \"City (Customer)\", \"Year\")) AS d FROM read_csv('{}')",
        path.display()
    ))[0];
    s.add("card", "card", vec![("values", vec![s.measure("Units")])]);
    let total = num(&s.data("card", vec![], vec![])[0], "values:0");
    assert_eq!(num(sum, "u"), total);
    assert_eq!(sum["n"], sum["d"]);
}

/// A role that is gone is refused, never ignored: the file would hold more than asked.
#[test]
fn exports_refuse_a_role_that_does_not_exist() {
    let mut s = Sample::new();
    s.add(
        "t",
        "table",
        vec![("values", vec![s.col("Product", "Category")])],
    );
    s.viewing = vec!["gone".into()];
    let path = s._dir.path().join("x.csv");
    let e = s.export("t", &path, vec![]).unwrap_err();
    assert!(e.message.contains("role"), "{}", e.message);
    assert!(!path.exists());
}

/// Cancelling, and closing the project, stop an export that is running, leave no file
/// and answer "cancelled".
#[test]
fn exports_can_be_cancelled_and_end_with_the_project() {
    let mut s = Sample::new();
    s.add(
        "slow",
        "table",
        vec![(
            "values",
            vec![
                s.col("Sales", "OrderNumber"),
                s.col("Sales", "LineNumber"),
                s.col("Product", "Product"),
                s.col("Customer", "Customer"),
                s.col("Date", "Date"),
                s.measure("Orders"),
            ],
        )],
    );
    let dir = tempfile::tempdir().unwrap();
    for closing in [false, true] {
        let path = dir.path().join("slow.xlsx");
        let job = s
            .app
            .data_job(DataRequest::ExportVisual {
                visual: "slow".into(),
                path: path.display().to_string(),
                format: ExportFormat::Excel,
                guard: true,
                filters: vec![],
                highlight: vec![],
                roles: vec![],
                tag: "export slow".into(),
            })
            .unwrap();
        let running = std::thread::spawn(move || job.run());
        std::thread::sleep(std::time::Duration::from_millis(300));
        if closing {
            s.app.handle(Request::CloseProject).unwrap();
        } else {
            s.app
                .data(DataRequest::Cancel {
                    tags: vec!["export slow".into()],
                })
                .unwrap();
        }
        let e = running.join().unwrap().unwrap_err();
        assert_eq!(e.code, "cancelled", "{}", e.message);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}

fn explain(s: &Sample, what: ExplainRequest) -> Result<Explained, ApiError> {
    let out = s.app.data(DataRequest::Explain {
        what: ExplainRequest {
            roles: s.viewing.clone(),
            ..what
        },
        tag: format!("explain {}", s._dir.path().display()),
    })?;
    Ok(serde_json::from_slice(&out).unwrap())
}

fn value(e: &Explained, name: &str) -> Option<String> {
    let v = e.variables.iter().find(|v| v.name == name).unwrap();
    assert!(
        matches!(v.kind, VariableKind::Value | VariableKind::Table),
        "{v:?}"
    );
    v.value.clone()
}

const SHARE: &str = "VAR Mine = [Total Sales]
VAR Selected = CALCULATE ( [Total Sales], ALLSELECTED ( Product[Category] ) )
VAR Members = VALUES ( Product[Category] )
VAR Label = \"about \" & ROUND ( Mine / 1000, 0 )
VAR Rows = SUMX ( Members, VAR One = [Total Sales] RETURN One )
RETURN DIVIDE ( Mine, Selected )";

fn share(s: &mut Sample) -> Projection {
    let table = s.model().table_by_name("Sales").unwrap().id.clone();
    s.commit(vec![Change::AddMeasure {
        table: table.clone(),
        measure: Measure {
            id: "share".into(),
            name: "Share".into(),
            expression: SHARE.into(),
            language: ExpressionLanguage::Dax,
            description: None,
            format_string: None,
            display_folder: None,
            hidden: true,
            extras: Default::default(),
        },
        index: None,
    }]);
    s.measure("Share")
}

/// The variables have the values of the point chosen, from the visual's own query: the
/// other points still count for ALLSELECTED.
#[test]
fn explain_gives_each_variable_in_a_points_context() {
    let mut s = Sample::new();
    let share = share(&mut s);
    let (category, region) = (s.col("Product", "Category"), s.col("Store", "Region"));
    s.add(
        "m",
        "matrix",
        vec![
            ("rows", vec![category.clone(), region.clone()]),
            ("values", vec![share.clone(), s.measure("Total Sales")]),
        ],
    );
    let before = serde_json::to_string(s.model()).unwrap();
    // (The grand total's row has no category.)
    let mut names: Vec<String> = s
        .data("m", vec![], vec![])
        .iter()
        .map(|r| r["rows:0"].clone())
        .filter(|c| !c.is_empty())
        .collect();
    names.dedup();
    let name = names[0].clone();
    let other = names.iter().find(|c| **c != name).unwrap().clone();
    let filters = vec![QueryFilter {
        field: category.clone(),
        filter: FilterKind::Basic {
            values: vec![Some(name.clone()), Some(other.clone())],
            exclude: false,
        },
    }];
    let ask = |s: &Sample, point: Option<ExplainPoint>| {
        explain(
            s,
            ExplainRequest {
                visual: Some("m".into()),
                point,
                filters: filters.clone(),
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("{}", e.message))
    };
    let n = |v: Option<String>| -> f64 { v.unwrap().parse().unwrap() };
    let one = s.total(vec![equals(category.clone(), &name)]);
    let two = one + s.total(vec![equals(category.clone(), &other)]);
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.01, "{a} is not {b}");

    // A subtotal: the category alone.
    let e = ask(
        &s,
        Some(ExplainPoint {
            fields: vec![category.clone()],
            keys: vec![Some(name.clone())],
        }),
    );
    near(n(value(&e, "Mine")), one);
    near(n(value(&e, "Selected")), two);
    near(n(value(&e, "Rows")), one);
    assert_eq!(value(&e, "Members").as_deref(), Some("1"));
    assert_eq!(
        value(&e, "Label").unwrap(),
        format!("about {}", (one / 1000.0).round())
    );
    near(n(e.result.clone()), one / two);
    let inner = e.variables.iter().find(|v| v.name == "One").unwrap();
    assert_eq!(inner.kind, VariableKind::Inside);
    assert_eq!(inner.detail.as_deref(), Some("SUMX"));

    // A cell on the last level.
    let cell = ask(
        &s,
        Some(ExplainPoint {
            fields: vec![category.clone(), region.clone()],
            keys: vec![Some(name.clone()), Some("Europe".into())],
        }),
    );
    near(
        n(value(&cell, "Mine")),
        s.total(vec![
            equals(category.clone(), &name),
            equals(region.clone(), "Europe"),
        ]),
    );

    // The whole visual.
    let all = ask(&s, None);
    near(n(value(&all, "Mine")), two);
    assert_eq!(value(&all, "Members").as_deref(), Some("2"));
    near(n(all.result.clone()), 1.0);

    // The measures behind it, a hidden one marked; the points to choose from; the SQL.
    let listed: Vec<(&str, u32, bool)> = all
        .values
        .iter()
        .map(|v| (v.name.as_str(), v.depth, v.hidden))
        .collect();
    assert_eq!(listed, [("Share", 0, true), ("Total Sales", 1, false)]);
    assert!(all.points.len() > 2 && !all.more_points);
    assert!(all.visual_sql.unwrap().contains("SELECT"));
    assert!(all.value_sql.unwrap().contains("SELECT"));
    // A point with nothing in it is blank, not an error.
    let none = ask(
        &s,
        Some(ExplainPoint {
            fields: vec![category],
            keys: vec![Some("no such".into())],
        }),
    );
    assert_eq!(none.result, None);
    assert_eq!(none.error, None);
    assert_eq!(before, serde_json::to_string(s.model()).unwrap());
}

/// Viewed as a role, the values are the role's, and a role that is gone is refused.
#[test]
fn explain_is_restricted_by_roles() {
    let mut s = Sample::new();
    let share = share(&mut s);
    let region = s.col("Store", "Region");
    let store = s.model().table_by_name("Store").unwrap().id.clone();
    s.commit(vec![Change::AddRole {
        role: role("north", vec![(&store, "Store[Region] = \"North America\"")]),
        index: None,
    }]);
    s.add("t", "table", vec![("values", vec![region.clone(), share])]);
    let ask = |s: &Sample| {
        explain(
            s,
            ExplainRequest {
                visual: Some("t".into()),
                ..Default::default()
            },
        )
    };
    s.viewing = vec!["north".into()];
    let e = ask(&s).unwrap();
    let mine: f64 = value(&e, "Mine").unwrap().parse().unwrap();
    s.viewing = vec![];
    let na = s.total(vec![equals(region, "North America")]);
    assert!((mine - na).abs() < 0.01);
    assert_eq!(e.points, [[Some("North America".to_string())]]);
    s.viewing = vec!["gone".into()];
    assert!(ask(&s).is_err());
}

/// A measure being typed is explained as it stands, on a page when there's no visual;
/// one that fails says why without hiding the others.
#[test]
fn explain_takes_a_draft_and_names_the_variable_that_fails() {
    let s = Sample::new();
    let table = s.model().table_by_name("Sales").unwrap().id.clone();
    let ask = |expression: &str| {
        explain(
            &s,
            ExplainRequest {
                page: Some(s.page.clone()),
                draft: Some(MeasureDraft {
                    table: table.clone(),
                    measure: None,
                    expression: expression.into(),
                }),
                ..Default::default()
            },
        )
    };
    let e = ask("VAR a = 2 VAR bad = ERROR ( \"boom\" ) VAR c = a + 1 VAR yes = c > 2 VAR d = DATE ( 2024, 2, 29 ) VAR nothing = BLANK () RETURN c").unwrap();
    assert_eq!(e.result.as_deref(), Some("3"));
    assert_eq!(value(&e, "a").as_deref(), Some("2"));
    assert_eq!(value(&e, "c").as_deref(), Some("3"));
    assert_eq!(value(&e, "yes").as_deref(), Some("TRUE"));
    assert!(value(&e, "d").unwrap().starts_with("2024-02-29"));
    assert_eq!(value(&e, "nothing"), None);
    let bad = e.variables.iter().find(|v| v.name == "bad").unwrap();
    assert_eq!(bad.kind, VariableKind::Error);
    assert!(bad.detail.as_ref().unwrap().contains("boom"), "{bad:?}");
    assert!(e.visual_sql.is_none() && e.value_sql.is_some());
    assert!(ask("VAR a = [No such] RETURN a").is_err());
}

/// `n` variables, each worked out from the one before, as an agent wrote for an epidemic.
fn chain(n: usize) -> String {
    let steps: String = (1..=n)
        .map(|i| format!("VAR v{i} = 1 - EXP ( - v0 * v{} )\n", i - 1))
        .collect();
    format!("VAR v0 = [Total Sales] / 1000000\n{steps}RETURN v{n}")
}

/// The SQL of a variable used to be written wherever it was used, so a chain of them doubled
/// with each. An epidemic an agent modelled this way came to hundreds of megabytes of SQL, and
/// reading it took all the memory the computer had. The values are worked out here as well.
#[test]
fn a_long_chain_of_variables_is_worked_out_in_little_sql() {
    let s = Sample::new();
    let table = s.model().table_by_name("Sales").unwrap().id.clone();
    let ask = |expression: String| {
        let e = explain(
            &s,
            ExplainRequest {
                page: Some(s.page.clone()),
                draft: Some(MeasureDraft {
                    table: table.clone(),
                    measure: None,
                    expression,
                }),
                ..Default::default()
            },
        )
        .unwrap();
        let sql = e.value_sql.unwrap().len();
        (e.result.unwrap().parse::<f64>().unwrap(), sql)
    };
    let (start, _) = ask("[Total Sales] / 1000000".into());
    let want = |n: usize| (0..n).fold(start, |v, _| 1.0 - (-start * v).exp());
    for n in [3, 14, 40] {
        let (got, sql) = ask(chain(n));
        let want = want(n);
        assert!((got - want).abs() < 1e-9, "{n}: {got}, not {want}");
        assert!(sql < 200_000, "{n}: {sql} characters of SQL");
    }
    // What the agent built on it: the most new cases of any day, each value used many times.
    let day = format!(
        "VAR K = 1000000 * ( {} ) VAR Rate = 0.3 VAR X = IF ( K > 0, EXP ( - Rate * ( 60 - LN ( K / 50 ) / Rate ) ), 0 ) \
         RETURN IF ( K > 0, K * Rate * X / ( ( 1 + X ) * ( 1 + X ) ), 0 )",
        chain(14)
    );
    let k = 1e6 * want(14);
    let x = (-0.3 * (60.0 - (k / 50.0).ln() / 0.3)).exp();
    let want = k * 0.3 * x / ((1.0 + x) * (1.0 + x));
    let (got, sql) = ask(day);
    assert!((got - want).abs() < 1e-6 * want, "{got}, not {want}");
    assert!(sql < 200_000, "{sql} characters of SQL");
    // Beside each value of a visual, and once per row of an iterator.
    let (got, sql) = ask(format!(
        "SUMX ( VALUES ( Product[Category] ), {} )",
        chain(14)
    ));
    assert!(got > 0.0 && got < 100.0 && sql < 400_000, "{got}, {sql}");
}

/// A long value that fails is an error only where the formula uses it.
#[test]
fn a_long_value_that_fails_is_an_error_only_where_it_is_used() {
    let s = Sample::new();
    let table = s.model().table_by_name("Sales").unwrap().id.clone();
    let ask = |test: &str| {
        let bad = format!("( {} ) + ERROR ( \"boom\" )", chain(14));
        explain(
            &s,
            ExplainRequest {
                page: Some(s.page.clone()),
                draft: Some(MeasureDraft {
                    table: table.clone(),
                    measure: None,
                    expression: format!("IF ( {test}, {bad}, 7 )"),
                }),
                ..Default::default()
            },
        )
    };
    assert_eq!(ask("1 > 2").unwrap().result.as_deref(), Some("7"));
    let used = ask("1 < 2");
    assert!(used.is_err() || used.unwrap().result.is_none());
}

/// An error is caught wherever it is in the formula. DuckDB drops an expression with no type
/// of its own from inside a sum or a division, and the error was one.
#[test]
fn an_error_inside_arithmetic_is_caught() {
    let s = Sample::new();
    let table = s.model().table_by_name("Sales").unwrap().id.clone();
    let mut wrong = Vec::new();
    for part in [
        "ERROR ( \"x\" )",
        "1 + ERROR ( \"x\" )",
        "[Total Sales] + ERROR ( \"x\" )",
        "[Total Sales] - ERROR ( \"x\" )",
        "[Total Sales] * ERROR ( \"x\" )",
        "[Total Sales] / ERROR ( \"x\" )",
        "[Total Sales] ^ ERROR ( \"x\" )",
        "ERROR ( \"x\" ) & \"a\"",
        "IF ( [Total Sales] > ERROR ( \"x\" ), 1, 2 )",
        "IF ( [Total Sales] > 0 && ERROR ( \"x\" ), 1, 2 )",
        "BLANK () / VALUE ( \"none\" )",
    ] {
        let e = explain(
            &s,
            ExplainRequest {
                page: Some(s.page.clone()),
                draft: Some(MeasureDraft {
                    table: table.clone(),
                    measure: None,
                    expression: format!("IF ( ISERROR ( {part} ), 5, 6 )"),
                }),
                ..Default::default()
            },
        );
        match e {
            Ok(e) if e.result.as_deref() == Some("5") => {}
            Ok(e) => wrong.push(format!("{part}: {:?}", e.result)),
            Err(e) => wrong.push(format!("{part}: {}", e.message)),
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
