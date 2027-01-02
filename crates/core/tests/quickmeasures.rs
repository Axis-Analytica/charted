//! The quick measures' DAX (as `ui/src/report/quickMeasures.ts` writes it) on the
//! Harbor & Pine sample, checked against the same numbers computed another way.

use arrow_ipc::reader::StreamReader;
use charted_compiler::visual::{QueryFilter, VisualQuery};
use charted_core::{App, DataRequest, Request};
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
    r[k].parse().unwrap_or(f64::NAN)
}

struct Sample {
    app: App,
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
        Self { app, _dir: dir }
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

    /// Adds a measure to Sales and returns it as a projection.
    fn measure(&mut self, name: &str, expression: &str) -> Projection {
        let table = self.model().table_by_name("Sales").unwrap().id.clone();
        let id = format!("m-{}", name.replace(' ', "-"));
        let measure: Measure = serde_json::from_value(serde_json::json!({
            "id": id, "name": name, "expression": expression,
        }))
        .unwrap();
        self.app
            .handle(Request::Commit {
                label: "test".into(),
                changes: vec![Change::AddMeasure {
                    table: table.clone(),
                    measure,
                    index: None,
                }],
            })
            .unwrap_or_else(|e| panic!("{name}: {}", e.message));
        Projection {
            field: FieldRef::Measure { table, measure: id },
            aggregation: None,
            display_name: None,
        }
    }

    fn by(&self, groups: Vec<Projection>, values: Vec<Projection>) -> Vec<Row> {
        self.ask(groups, values, Vec::new())
    }

    fn ask(
        &self,
        groups: Vec<Projection>,
        values: Vec<Projection>,
        filters: Vec<QueryFilter>,
    ) -> Vec<Row> {
        rows(
            self.app
                .data(DataRequest::Visual {
                    query: VisualQuery {
                        groups,
                        values,
                        filters,
                        ..Default::default()
                    },
                })
                .unwrap_or_else(|e| panic!("{}", e.message)),
        )
    }
}

/// The top 3 brands by a measure are three, also where another column of their table is
/// filtered: Power BI Desktop counts 3 of Camping's 8 brands (December 2026).
#[test]
fn the_top_brands_of_a_category_are_the_best_of_it() {
    let mut s = Sample::new();
    let (brand, category) = (s.col("Product", "Brand"), s.col("Product", "Category"));
    let total = s.measure("Sold", "SUM ( Sales[Amount] )");
    let top = "TOPN ( 3, VALUES ( Product[Brand] ), [Sold] )";
    let count = s.measure("Top Brands", &format!("COUNTROWS ( {top} )"));
    let brands = s.measure("Brands", "COUNTROWS ( VALUES ( Product[Brand] ) )");
    let sold = s.measure("Top Sold", &format!("SUMX ( {top}, [Sold] )"));
    let as_filter = s.measure("Top Kept", &format!("CALCULATE ( [Sold], {top} )"));
    let kept = s.measure(
        "Camping Top",
        &format!("CALCULATE ( COUNTROWS ( {top} ), Product[Category] = \"Camping\" )"),
    );
    let camping = QueryFilter {
        field: category.clone(),
        filter: FilterKind::Basic {
            values: vec![Some("Camping".into())],
            exclude: false,
        },
    };
    let values = vec![count, brands, sold, as_filter, kept];
    // A slicer on the category, and the category as a group.
    let sliced = s.ask(vec![], values.clone(), vec![camping.clone()]);
    let grouped = s.by(vec![category], values);
    let row = grouped.iter().find(|r| r["g0"] == "Camping").unwrap();
    let mut each: Vec<f64> = (s.ask(vec![brand], vec![total], vec![camping]).iter())
        .map(|r| num(r, "v0"))
        .collect();
    each.sort_by(|a, b| b.total_cmp(a));
    let best: f64 = each[..3].iter().sum();
    for r in [&sliced[0], row] {
        assert_eq!(num(r, "v0"), 3.0, "{r:?}");
        assert_eq!(num(r, "v1"), 8.0, "{r:?}");
        assert!(close(num(r, "v2"), best), "{r:?} vs {best}");
        assert!(close(num(r, "v3"), best), "{r:?} vs {best}");
        assert_eq!(num(r, "v4"), 3.0, "{r:?}");
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

#[test]
fn quick_measures_compute_what_they_say() {
    let mut s = Sample::new();
    let year = s.col("Date", "Year");
    let category = s.col("Product", "Category");
    let total = s.measure("Total", "SUM ( Sales[Amount] )");

    // Year over year.
    let yoy = s.measure(
        "YoY",
        "[Total] - CALCULATE ( [Total], SAMEPERIODLASTYEAR ( 'Date'[Date] ) )",
    );
    let yoy_pct = s.measure(
        "YoY %",
        "VAR prior = CALCULATE ( [Total], SAMEPERIODLASTYEAR ( 'Date'[Date] ) ) RETURN DIVIDE ( [Total] - prior, prior )",
    );
    let ytd = s.measure("YTD", "TOTALYTD ( [Total], 'Date'[Date] )");
    let r = s.by(vec![year.clone()], vec![total.clone(), yoy, yoy_pct, ytd]);
    let mut prev: Option<f64> = None;
    for row in &r {
        let t = num(row, "v0");
        match prev {
            Some(p) => {
                assert!(close(num(row, "v1"), t - p), "yoy {row:?}");
                assert!(close(num(row, "v2"), (t - p) / p), "yoy% {row:?}");
            }
            // The first year has no prior year: the change is the total, the
            // percentage blank.
            None => assert!(row["v2"].is_empty() || row["v2"] == "null", "{row:?}"),
        }
        // A whole year's YTD is the year's total.
        assert!(close(num(row, "v3"), t), "ytd {row:?}");
        prev = Some(t);
    }

    // A running total over dates, by year: each year adds its total.
    let running = s.measure(
        "Running",
        "CALCULATE ( [Total], FILTER ( ALLSELECTED ( 'Date'[Date] ), 'Date'[Date] <= MAX ( 'Date'[Date] ) ) )",
    );
    let r = s.by(vec![year.clone()], vec![total.clone(), running]);
    let mut acc = 0.0;
    for row in &r {
        acc += num(row, "v0");
        assert!(close(num(row, "v1"), acc), "running total {row:?}");
    }

    // Shares of the grand total add up to one.
    let share = s.measure(
        "Share",
        "DIVIDE ( [Total], CALCULATE ( [Total], ALLSELECTED ( Product[Category] ) ) )",
    );
    let r = s.by(vec![category.clone()], vec![share]);
    let sum: f64 = r.iter().map(|x| num(x, "v0")).sum();
    assert!(close(sum, 1.0), "{r:?}");

    // Per-category average, largest and smallest, with no grouping.
    let avg = s.measure(
        "Avg per category",
        "AVERAGEX ( VALUES ( Product[Category] ), [Total] )",
    );
    let max = s.measure(
        "Max per category",
        "MAXX ( VALUES ( Product[Category] ), [Total] )",
    );
    let min = s.measure(
        "Min per category",
        "MINX ( VALUES ( Product[Category] ), [Total] )",
    );
    let per = s.by(vec![category.clone()], vec![total.clone()]);
    let vals: Vec<f64> = per.iter().map(|x| num(x, "v0")).collect();
    let r = &s.by(vec![], vec![avg, max, min])[0];
    assert!(close(
        num(r, "v0"),
        vals.iter().sum::<f64>() / vals.len() as f64
    ));
    assert!(close(
        num(r, "v1"),
        vals.iter().cloned().fold(f64::MIN, f64::max)
    ));
    assert!(close(
        num(r, "v2"),
        vals.iter().cloned().fold(f64::MAX, f64::min)
    ));

    // Weighted average: price weighted by quantity.
    let weighted = s.measure(
        "Weighted price",
        "DIVIDE ( SUMX ( Sales, Sales[UnitPrice] * Sales[Quantity] ), SUM ( Sales[Quantity] ) )",
    );
    let revenue = s.measure(
        "Revenue",
        "SUMX ( Sales, Sales[UnitPrice] * Sales[Quantity] )",
    );
    let qty = s.measure("Qty", "SUM ( Sales[Quantity] )");
    let r = &s.by(vec![], vec![weighted, revenue, qty])[0];
    assert!(close(num(r, "v0"), num(r, "v1") / num(r, "v2")));

    // A filtered value.
    let first = per[0]["g0"].clone();
    let filtered = s.measure(
        "Filtered",
        &format!("CALCULATE ( [Total], Product[Category] = \"{first}\" )"),
    );
    let r = &s.by(vec![], vec![filtered])[0];
    assert!(close(num(r, "v0"), vals[0]), "{r:?} vs {first}");
}

/// The measures that draw pictures, as `ui/src/report/quickMeasures.ts` writes them
/// (`picture-measures.json`, which its own test keeps in step): each picture says what the
/// numbers say, and has only whole numbers in it, so that a computer whose decimals have a
/// comma makes the same one.
#[test]
fn quick_measures_that_draw_pictures() {
    let made: HashMap<String, String> =
        serde_json::from_str(include_str!("picture-measures.json")).unwrap();
    let mut s = Sample::new();
    let (category, month) = (s.col("Product", "Category"), s.col("Date", "YearMonth"));
    let total = s.measure("Total", "SUM ( Sales[Amount] )");
    let goal = s.measure(
        "Goal",
        "DIVIDE ( CALCULATE ( [Total], ALL ( Product[Category] ) ), 6 )",
    );
    let before = s.measure(
        "Before",
        "CALCULATE ( [Total], SAMEPERIODLASTYEAR ( 'Date'[Date] ) )",
    );
    let mut picture = |name: &str| {
        assert!(
            charted_dax::refused_names(&made[name]).is_empty(),
            "{name}: Power BI refuses a variable's name"
        );
        s.measure(name, &made[name])
    };
    let values = vec![
        picture("sparkline"),
        picture("progress"),
        picture("bullet"),
        picture("trend"),
        total.clone(),
        goal,
        before,
    ];
    let all = s.by(vec![category.clone()], values.clone());
    assert_eq!(all.len(), 6);
    let between = |s: &str, from: &str| -> String {
        let at = s.find(from).unwrap_or_else(|| panic!("no {from} in {s}")) + from.len();
        s[at..].split('\'').next().unwrap().to_string()
    };
    for r in &all {
        for v in ["v0", "v1", "v2", "v3"] {
            assert!(r[v].starts_with("data:image/svg+xml;utf8,<svg "), "{r:?}");
            assert!(r[v].ends_with("</svg>"), "{r:?}");
        }
        let share = num(r, "v4") / num(r, "v5");
        let wide = |v: &str, y: &str| between(&r[v], &format!("<rect y='{y}' width='"));
        // The track comes first, then what is filled.
        let filled = |v: &str, y: &str| {
            let second = r[v].rfind(&format!("<rect y='{y}'")).unwrap();
            between(&r[v][second..], "width='").parse::<f64>().unwrap()
        };
        assert_eq!(wide("v1", "70"), "1000");
        assert_eq!(filled("v1", "70"), (share.min(1.0) * 1000.0).floor());
        assert_eq!(filled("v2", "80"), (share * 800.0).min(1000.0).floor());
        let up = num(r, "v4") > num(r, "v6");
        assert_eq!(r["v3"].contains("M12 4"), up, "{r:?}");
        assert_eq!(r["v3"].contains("M12 20"), !up, "{r:?}");
    }

    // The line has a point for each month with sales, over time, and its highest and
    // lowest are those of the months.
    let only = QueryFilter {
        field: category,
        filter: FilterKind::Basic {
            values: vec![Some("Camping".into())],
            exclude: false,
        },
    };
    let months: Vec<f64> = (s.ask(vec![month], vec![total], vec![only]).iter())
        .filter(|r| !num(r, "v0").is_nan())
        .map(|r| num(r, "v0"))
        .collect();
    let camping = all.iter().find(|r| r["g0"] == "Camping").unwrap();
    let points: Vec<(i64, i64)> = between(&camping["v0"], "points='")
        .split(' ')
        .map(|p| {
            let (x, y) = p.split_once(',').unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect();
    assert_eq!(points.len(), months.len());
    assert!(points.windows(2).all(|w| w[0].0 < w[1].0), "{points:?}");
    assert_eq!((points[0].0, points[points.len() - 1].0), (30, 970));
    let (low, high) = (
        months.iter().cloned().fold(f64::MAX, f64::min),
        months.iter().cloned().fold(f64::MIN, f64::max),
    );
    for ((_, y), v) in points.iter().zip(&months) {
        let at = 210.0 - ((v - low) / (high - low) * 180.0).floor();
        assert!((*y as f64 - at).abs() <= 1.0, "{y} for {v}, not {at}");
    }

    // Nothing to show is no picture, rather than an empty one.
    let none = QueryFilter {
        field: s.col("Product", "Category"),
        filter: FilterKind::Basic {
            values: vec![Some("No such thing".into())],
            exclude: false,
        },
    };
    let r = &s.ask(vec![], values[..4].to_vec(), vec![none])[0];
    for v in ["v0", "v1", "v2", "v3"] {
        assert!(r[v].is_empty(), "{v}: {}", r[v]);
    }
}
