//! The sample gallery: every report opens with its data, every visual draws, what its
//! titles say is true, and Power BI would show nothing differently.
//!
//! `CHARTED_SHOW_GALLERY=1` prints what every visual gets.

use arrow_ipc::reader::StreamReader;
use charted_core::gallery::template::TemplateFit;
use charted_core::gallery::{self, HARBOR, SAMPLES};
use charted_core::interop::ExportNote;
use charted_core::{App, DataRequest, Request};
use charted_model::*;
use charted_schema::{Schema, SchemaRead};

fn ids() -> impl Iterator<Item = &'static str> {
    (SAMPLES.iter().map(|s| s.id)).chain([HARBOR])
}

fn open(dir: &std::path::Path, id: &str) -> App {
    let mut app = App::new(dir.join("state"));
    app.handle(Request::OpenFromGallery {
        sample: id.into(),
        dir: Some(dir.join("project").display().to_string()),
    })
    .unwrap();
    app
}

/// The rows a visual gets, as text, with its columns' names first.
fn rows(app: &App, page: &Page, v: &Visual) -> Vec<Vec<String>> {
    let bytes = app
        .data(DataRequest::ReportVisual {
            visual: v.id.clone(),
            filters: vec![],
            highlight: vec![],
            totals: false,
            tag: None,
            search: None,
            roles: vec![],
        })
        .unwrap_or_else(|e| panic!("{} on {}: {}", v.visual_type, page.settings.name, e.message));
    let reader = StreamReader::try_new(std::io::Cursor::new(bytes), None).unwrap();
    let schema = reader.schema();
    let names = schema.fields().iter().map(|f| f.name().clone());
    let mut out = vec![names.collect::<Vec<_>>()];
    for batch in reader {
        let batch = batch.unwrap();
        let cells: Vec<_> = (batch.columns().iter())
            .map(|c| arrow_cast::display::ArrayFormatter::try_new(c, &Default::default()).unwrap())
            .collect();
        for r in 0..batch.num_rows() {
            out.push(cells.iter().map(|f| f.value(r).to_string()).collect());
        }
    }
    out
}

#[test]
fn every_sample_opens_draws_and_goes_to_power_bi_whole() {
    let show = std::env::var_os("CHARTED_SHOW_GALLERY").is_some();
    for id in ids() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path(), id);
        let session = app.session().unwrap();
        let p = session.snapshot().unwrap();
        assert!(p.warnings.is_empty(), "{id}: {:?}", p.warnings);
        assert!(p.tables.iter().all(|t| t.rows > 0), "{id}");

        let model = &session.project.model;
        for (table, m) in model
            .tables
            .iter()
            .flat_map(|t| t.measures.iter().map(move |m| (t, m)))
        {
            let found = charted_dax::check_model_measure(model, m).1;
            assert!(
                found.is_empty(),
                "{id}: {}[{}]: {found:?}",
                table.name,
                m.name
            );
            assert!(m.description.is_some(), "{id}: [{}] says nothing", m.name);
        }
        let page = &model.report.pages[0];
        for v in page.visuals.iter().filter(|v| !v.roles.is_empty()) {
            let got = rows(&app, page, v);
            assert!(got.len() > 1, "{id}: a {} without rows", v.visual_type);
            if show {
                println!("== {id} {}", v.visual_type);
                for r in got.iter().take(30) {
                    println!("   {}", r.join(" | "));
                }
            }
        }

        assert!(notes(&app).is_empty(), "{id}: {:#?}", notes(&app));
    }
}

/// The titles that state something: the data could be changed under them.
#[test]
fn what_the_titles_say_is_true() {
    let sample = |id: &str| {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path(), id);
        let page = app.session().unwrap().project.model.report.pages[0].clone();
        let data: Vec<Vec<Vec<String>>> = (page.visuals.iter())
            .map(|v| {
                let data = (!v.roles.is_empty()).then(|| rows(&app, &page, v));
                data.unwrap_or_default().into_iter().skip(1).collect()
            })
            .collect();
        (serde_json::to_string(&page).unwrap(), data)
    };
    let n = |s: &String| s.parse::<f64>().unwrap_or(f64::NAN);
    let percent = |s: &String| format!("{:.0}%", (n(s) * 100.0).abs());

    let (says, data) = sample("executive-summary");
    let [_, headline, months, lines, table] = &data[..] else {
        panic!("{} visuals", data.len())
    };
    let title = format!(
        "Revenue grew {} in 2025, but gross profit fell {}",
        percent(&headline[0][1]),
        percent(&headline[0][3])
    );
    assert!(says.contains(&title), "{title}");
    assert!(n(&headline[0][1]) > 0.0 && n(&headline[0][3]) < 0.0);
    assert!(says.contains("Profit has been below last year since June"));
    for (i, m) in months.iter().enumerate() {
        assert_eq!(n(&m[1]) < n(&m[2]), i >= 5, "{m:?}");
    }
    assert!(says.contains("Road bikes lost more than e-bikes gained"));
    let of = |name: &str| n(&lines.iter().find(|l| l[0] == name).unwrap()[1]);
    assert!(-of("Road bikes") > of("E-bikes") && of("E-bikes") > 0.0);
    assert!(says.contains("Road bikes sold as well as before, at a much lower margin"));
    let road = table.iter().find(|r| r[0] == "Road bikes").unwrap();
    assert!(n(&road[2]).abs() < 0.03 && n(&road[6]) < -5.0, "{road:?}");
    // The colours of the product lines, which are said one by one.
    for l in lines {
        let color = if n(&l[1]) < 0.0 { "#C94A3E" } else { "#248A5B" };
        assert!(
            says.contains(&format!("\"={}\":\"{color}\"", l[0])),
            "{l:?}"
        );
    }

    let (says, data) = sample("sales-target");
    assert!(says.contains("Ahead until May, behind ever since"));
    let months = &data[3];
    assert_eq!(months.len(), 9);
    for (i, m) in months.iter().enumerate() {
        assert_eq!(m[1].is_empty(), i >= 5, "{m:?}");
    }

    let (says, data) = sample("support-desk");
    assert!(says.contains("Billing stopped answering in time in October"));
    assert!(says.contains("Billing's queue has grown since; the others' have not"));
    let weeks = |visual: usize, team: &str, late: bool| -> Vec<f64> {
        (data[visual].iter())
            .filter(|r| r[1] == team && (r[0].as_str() >= "2025-10-20") == late)
            .map(|r| n(&r[2]))
            .collect()
    };
    let mean = |v: Vec<f64>| v.iter().sum::<f64>() / v.len() as f64;
    for team in ["Accounts", "Setup", "Integrations", "Bugs", "Billing"] {
        let billing = team == "Billing";
        assert_eq!(mean(weeks(3, team, true)) < 0.8, billing, "{team}");
        assert!(mean(weeks(3, team, false)) > 0.88, "{team}");
        let queue = mean(weeks(4, team, true)) / mean(weeks(4, team, false));
        assert_eq!(queue > 2.0, billing, "{team}: {queue}");
        assert!(billing || queue < 1.3, "{team}: {queue}");
    }
}

#[test]
fn the_gallery_screen_has_the_same_samples_and_sources() {
    let text = include_str!("../../../ui/src/gallery/samples.ts");
    let of = |key: &str| -> Vec<String> {
        let marker = format!("{key}: \"");
        (text.split(&marker).skip(1))
            .filter_map(|s| s.split('"').next().map(str::to_string))
            .collect()
    };
    let mut there = of("id");
    assert_eq!(there, ids().collect::<Vec<_>>());
    there = of("url");
    assert_eq!(there, gallery::SOURCES);
    assert!(!gallery::is_source_page("https://www.ibcs.com/"));
    let names: Vec<&str> = SAMPLES.iter().map(|s| s.name).collect();
    assert_eq!(of("company")[..4], names);
}

/// The export report.
fn notes(app: &App) -> Vec<ExportNote> {
    ask(app, DataRequest::ExportCheck { themed: true })
}

/// What the export report is about.
fn told(app: &App) -> Vec<String> {
    notes(app).into_iter().map(|n| n.what).collect()
}

fn ask<T: serde::de::DeserializeOwned>(app: &App, request: DataRequest) -> T {
    let bytes = app
        .data(request)
        .unwrap_or_else(|e| panic!("{}", e.message));
    serde_json::from_slice(&bytes).unwrap()
}

/// A sample's schema as the dialog gets it: as text, and read.
fn schema_of(app: &App, id: &str) -> Schema {
    let text: String = ask(app, DataRequest::TemplateSchema { sample: id.into() });
    let read: SchemaRead = ask(app, DataRequest::ReadSchema { text });
    assert!(read.messages.is_empty(), "{id}: {:?}", read.messages);
    read.schema
}

fn fits(app: &App, id: &str, schema: &Schema) -> TemplateFit {
    let request = DataRequest::CheckTemplate {
        sample: id.into(),
        schema: schema.clone(),
    };
    ask(app, request)
}

fn start(app: &mut App, dir: &std::path::Path, id: &str, schema: Schema) {
    app.handle(Request::StartFromSchema {
        name: format!("From {id}"),
        dir: Some(dir.display().to_string()),
        schema,
        template: Some(id.into()),
    })
    .unwrap_or_else(|e| panic!("{id}: {}", e.message));
}

#[test]
fn every_sample_is_a_template_whose_page_draws_on_made_up_rows() {
    let show = std::env::var_os("CHARTED_SHOW_GALLERY").is_some();
    for id in ids() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().join("state"));
        let schema = schema_of(&app, id);
        let fit = fits(&app, id, &schema);
        assert!(fit.visuals > 0 && fit.whole == fit.visuals, "{id}: {fit:?}");
        assert!(fit.missing.is_empty() && fit.measures.is_empty(), "{fit:?}");

        start(&mut app, dir.path(), id, schema);
        let session = app.session().unwrap();
        let p = session.snapshot().unwrap();
        assert!(p.warnings.is_empty(), "{id}: {:?}", p.warnings);
        assert_eq!(p.made_up.len(), p.model.tables.len(), "{id}");
        assert!(!p.dirty);
        let pages = &p.model.report.pages;
        assert_eq!(pages.len(), 1, "{id}: only the sample's page");
        for v in pages[0].visuals.iter().filter(|v| !v.roles.is_empty()) {
            let got = rows(&app, &pages[0], v);
            if show {
                println!("== {id} {}", v.visual_type);
                for r in got.iter().take(30) {
                    println!("   {}", r.join(" | "));
                }
            }
            let filled = got.iter().skip(1).flatten().any(|c| !c.is_empty());
            assert!(filled, "{id}: a {} without data", v.visual_type);
        }
        assert_eq!(told(&app), ["Tables with made-up rows"], "{id}");
        // Nothing it says is about the made-up company.
        let text = serde_json::to_string(&pages[0]).unwrap();
        for word in ["Sample data", "Billing", "Road bikes", "since"] {
            assert!(!text.contains(word), "{id}: {word}");
        }
    }
}

#[test]
fn a_template_keeps_what_the_schema_has_and_says_what_it_lacks() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().join("state"));
    let id = "budget-variance";
    let mut schema = schema_of(&app, id);
    // No budget, so no variance either, and a table of one's own.
    schema.tables.retain(|t| t.name != "Budget");
    (schema.relationships).retain(|r| r.from_table != "Budget" && r.to_table != "Budget");
    let mut own = schema.tables[1].clone();
    own.name = "Project".into();
    schema.tables.push(own);
    let fit = fits(&app, id, &schema);
    assert_eq!(fit.missing.len(), 4, "{fit:?}");
    assert!(fit.missing.contains(&"Budget[Amount]".to_string()));
    assert!(fit.measures.contains(&"Over budget".to_string()));
    assert!(!fit.measures.contains(&"Actual".to_string()));
    assert_eq!((fit.whole, fit.visuals), (1, 5), "{fit:?}");

    start(&mut app, dir.path(), id, schema);
    let model = &app.session().unwrap().project.model;
    assert!(model.table_by_name("Project").is_some());
    let page = &model.report.pages[0];
    let sample = gallery::model(id, gallery::For::Template).unwrap();
    let (was, now) = (&sample.report.pages[0].visuals, &page.visuals);
    // The page has its layout, whatever is still to be filled.
    let places = |v: &[Visual]| {
        v.iter()
            .map(|v| (v.visual_type.clone(), v.position.x, v.position.y))
            .collect::<Vec<_>>()
    };
    assert_eq!(places(was), places(now));
    let matrix = now.iter().find(|v| v.visual_type == "matrix").unwrap();
    assert_eq!(matrix.roles["rows"].len(), 2);
    assert_eq!(matrix.roles["values"].len(), 1);
    assert!(matrix.sort.is_none());
    for v in now.iter().filter(|v| !v.roles.is_empty()) {
        rows(&app, page, v);
    }
    assert_eq!(told(&app), ["Tables with made-up rows"]);
}

#[test]
fn start_from_an_idea_has_the_same_models() {
    let text = include_str!("../../../ui/src/ideas/ideas.ts");
    let there: Vec<&str> = (text.split("{ id: \"").skip(1))
        .filter_map(|s| s.split('"').next())
        .collect();
    for id in &there {
        assert!(gallery::model(id, gallery::For::Template).is_ok(), "{id}");
    }
    for idea in gallery::ideas::IDEAS {
        assert!(there.contains(&idea.id), "{} can't be chosen", idea.id);
    }
}

/// The ready-made models of *Start from an idea*: nothing may be lost on the way from their
/// schema to the page, and every visual has something believable to show.
#[test]
fn every_ready_made_model_becomes_a_page_that_is_filled() {
    let show = std::env::var_os("CHARTED_SHOW_GALLERY").is_some();
    for idea in gallery::ideas::IDEAS {
        let id = idea.id;
        assert!(!ids().any(|x| x == id), "{id} is a sample's too");
        for today in [day(2026, 1, 5), day(2026, 7, 14)] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = App::new(dir.path().join("state"));
            let schema = schema_of(&app, id);
            let fit = fits(&app, id, &schema);
            assert_eq!((fit.visuals, fit.whole), (6, 6), "{id}: {fit:?}");
            assert!(fit.missing.is_empty() && fit.measures.is_empty(), "{fit:?}");

            charted_core::madeup::on_day(today, || start(&mut app, dir.path(), id, schema));
            let session = app.session().unwrap();
            let p = session.snapshot().unwrap();
            assert!(p.warnings.is_empty(), "{id}: {:?}", p.warnings);
            assert_eq!(p.made_up.len(), p.model.tables.len(), "{id}");
            assert!(!p.dirty, "{id}");
            assert_eq!(app.all_made_up(), Ok(()), "{id}");
            assert!(p.model.relationships.iter().all(|r| r.active), "{id}");
            assert_eq!(told(&app), ["Tables with made-up rows"], "{id}");

            let page = &p.model.report.pages[0];
            assert_eq!(p.model.report.pages.len(), 1, "{id}");
            let data: Vec<(String, Vec<Vec<String>>)> = (page.visuals.iter())
                .filter(|v| !v.roles.is_empty() && v.visual_type != "slicer")
                .map(|v| (v.visual_type.clone(), rows(&app, page, v)))
                .collect();
            if show {
                for (kind, rows) in &data {
                    println!("== {id} {kind}");
                    for r in rows.iter().take(14) {
                        println!("   {}", r.join(" | "));
                    }
                }
            }
            let n = |s: &String| s.parse::<f64>().unwrap_or(f64::NAN);
            let [headline, months, most, table, other] = &data[..] else {
                panic!("{id}: {} visuals with data", data.len())
            };
            assert!(
                headline.1[1].iter().all(|c| n(c).is_finite()),
                "{id}: {:?}",
                headline.1[1]
            );
            // Subscriptions start from none three years ago, and add up.
            let most_change = if id == "subscriptions" { 2.5 } else { 0.4 };
            assert!(
                n(&headline.1[1][1]).abs() < most_change,
                "{id}: {:?}",
                headline.1[1]
            );
            assert_eq!(months.1.len(), 13, "{id}: a whole year");
            assert!(
                months.1[1..]
                    .iter()
                    .all(|m| n(&m[1]) > 0.0 && n(&m[2]) > 0.0),
                "{id}: {:?}",
                months.1
            );
            for (kind, rows) in [most, other] {
                let v: Vec<f64> = rows[1..].iter().map(|r| n(&r[1])).collect();
                assert!((3..=12).contains(&v.len()), "{id}: {kind} of {}", v.len());
                assert!(rows[1..].iter().all(|r| !r[0].is_empty()), "{id}: {rows:?}");
                let high = v.iter().copied().fold(f64::MIN, f64::max);
                let low = v.iter().copied().fold(f64::MAX, f64::min);
                assert!(low > 0.0 && high > low, "{id}: {rows:?}");
            }
            assert!((3..=13).contains(&table.1.len()), "{id}: {:?}", table.1);
            // A measure that looks back over all dates is still that of its row.
            let parts: f64 = table.1[1..].iter().map(|r| n(&r[1])).sum();
            let all = n(&headline.1[1][0]);
            assert!((parts / all - 1.0).abs() < 0.001, "{id}: {parts} of {all}");
        }
    }
}

/// What a page shows is what such a company could have: this is what a template is judged
/// by before there is any real data in it.
fn is_believable(app: &App, id: &str, case: &str) {
    let session = app.session().unwrap();
    let page = &session.project.model.report.pages[0];
    let data: Vec<(String, Vec<Vec<String>>)> = (page.visuals.iter())
        .filter(|v| !v.roles.is_empty() && v.visual_type != "slicer")
        .map(|v| {
            let got = rows(app, page, v).into_iter().skip(1).collect();
            (v.visual_type.clone(), got)
        })
        .collect();
    let n = |s: &String| s.parse::<f64>().unwrap_or(f64::NAN);
    let within = |what: &str, value: &String, from: f64, to: f64| {
        let v = n(value);
        assert!(v >= from && v <= to, "{case}: {what} is {value:?}");
    };
    // The numbers a chart shows, whichever of its fields they are in.
    let shown = |rows: &[Vec<String>], from: usize, to: usize| -> Vec<f64> {
        (rows.iter())
            .filter_map(|r| r[from..to].iter().map(n).find(|v| !v.is_nan()))
            .collect()
    };
    let both_ways = |what: &str, v: &[f64]| {
        let up = v.iter().filter(|v| **v > 0.0).count();
        assert!(up > 0 && up < v.len(), "{case}: {what} go one way: {v:?}");
    };
    for (kind, rows) in &data {
        assert!(!rows.is_empty(), "{case}: an empty {kind}");
        if ["barChart", "donutChart", "waterfallChart"].contains(&kind.as_str()) {
            let v = shown(rows, 1, 2);
            assert!((3..=12).contains(&v.len()), "{case}: {kind} of {}", v.len());
            let (low, high) =
                (v.iter().copied()).fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
            assert!(high > low * 1.1, "{case}: a flat {kind}: {v:?}");
        }
        for cell in rows.iter().flatten() {
            let coded = cell.len() == 8 && cell.as_bytes()[3] == b'-' && !cell.contains(' ');
            assert!(!coded, "{case}: {cell} in a {kind}");
        }
    }
    let first = |i: usize| &data[i].1[0];
    match id {
        "executive-summary" => {
            let h = first(0);
            within("revenue's change", &h[1], -0.2, 0.25);
            within("profit's change", &h[3], -0.25, 0.3);
            within("the margin", &h[4], 0.2, 0.6);
            within("the margin's change", &h[5], -5.0, 5.0);
            assert_eq!(data[1].1.len(), 12, "{case}: whole years");
            for m in &data[1].1 {
                within("a month's profit", &m[1], n(&m[2]) * 0.4, n(&m[2]) * 2.2);
            }
            both_ways("the product lines", &shown(&data[2].1, 1, 2));
        }
        "sales-target" => {
            let h = first(0);
            within("the distance", &h[3], -0.15, 0.2);
            within("a month's need", &h[5], n(&h[4]) * 0.4, n(&h[4]) * 2.5);
            let months = shown(&data[1].1, 1, 3);
            if months.len() > 6 {
                both_ways("the months", &months);
            }
            for v in shown(&data[2].1, 1, 3) {
                assert!(v.abs() < 0.25, "{case}: a region at {v}");
            }
            let people = &data[3].1;
            assert!((8..=40).contains(&people.len()), "{case}");
            for p in people.iter().filter(|p| !p[0].is_empty()) {
                within("a person's distance", &p[5], -0.3, 0.4);
            }
        }
        "budget-variance" => {
            within("the variance", &first(0)[1], -0.1, 0.1);
            both_ways("the departments", &shown(&data[1].1, 1, 2));
            both_ways("the months", &shown(&data[2].1, 1, 3));
            // Every department: the rows of the first level.
            for d in data[3].1.iter().filter(|r| r[0] == "1") {
                within("a department's variance", d.last().unwrap(), -0.2, 0.25);
            }
        }
        "support-desk" => {
            let h = first(0);
            within("the share in time", &h[0], 0.8, 0.99);
            within("open tickets", &h[2], 10.0, 200.0);
            within("the old ones", &h[3], 1.0, n(&h[2]) / 2.0);
            within("a first reply", &h[5], 1.0, 24.0);
            let teams = &data[3].1;
            assert!((3..=8).contains(&teams.len()), "{case}");
            for t in teams {
                within("a team in time", &t[1], 0.7, 1.0);
            }
        }
        _ => {
            within("sales growth", &first(0)[1], -0.2, 0.25);
            within("orders growth", &first(1)[1], -0.2, 0.25);
            within("the margin", &first(2)[0], 0.2, 0.6);
            within("the margin's change", &first(2)[1], -5.0, 5.0);
            within("the order value's change", &first(3)[1], -0.2, 0.25);
            assert_eq!(data[4].1.len(), 12, "{case}: whole years");
        }
    }
}

fn day(year: i32, month: u32, day: u32) -> i64 {
    charted_samplegen::calendar::days_from_civil(year, month, day)
}

#[test]
fn a_template_shows_believable_numbers_whenever_it_is_used() {
    for id in ids() {
        for today in [
            day(2026, 1, 5),
            day(2026, 2, 2),
            day(2026, 7, 14),
            day(2026, 12, 26),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let mut app = App::new(dir.path().join("state"));
            let schema = schema_of(&app, id);
            charted_core::madeup::on_day(today, || start(&mut app, dir.path(), id, schema));
            is_believable(&app, id, &format!("{id} on day {today}"));
        }
    }
}

#[test]
fn a_template_shows_believable_numbers_on_tables_with_other_names() {
    for (id, renamed) in [
        (
            "executive-summary",
            [("Orders", "Transactions"), ("Shop", "Branch")],
        ),
        (
            "sales-target",
            [("Product group", "Brand"), ("Month", "Period")],
        ),
        (
            "budget-variance",
            [("Cost type", "Expense type"), ("Month", "Period")],
        ),
        (
            "support-desk",
            [("Channel", "Source"), ("Ticket", "Case number")],
        ),
        (
            HARBOR,
            [
                ("CustomerKey", "ClientKey"),
                ("ShipDateKey", "DeliveryDateKey"),
            ],
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().join("state"));
        let text: String = ask(&app, DataRequest::TemplateSchema { sample: id.into() });
        let calendar = text.find("CREATE TABLE \"Date\"").unwrap();
        let after = calendar + text[calendar..].find(";").unwrap();
        // The calendar keeps its names: the page asks for its months.
        let mut other = [&text[..calendar], &text[after + 1..]].concat();
        for (from, to) in renamed {
            assert!(other.contains(&format!("\"{from}\"")), "{id}: {from}");
            other = other.replace(&format!("\"{from}\""), &format!("\"{to}\""));
        }
        let text = format!("{}{other}", &text[calendar..=after]);
        let read: SchemaRead = ask(&app, DataRequest::ReadSchema { text });
        let today = day(2026, 10, 8);
        charted_core::madeup::on_day(today, || start(&mut app, dir.path(), id, read.schema));
        is_believable(&app, id, &format!("{id} renamed"));
    }
}

/// What a first look in Power BI Desktop showed otherwise than here: small charts in two rows,
/// "$0.3M" for "$300K", and tables wider than their visual with a bar over their numbers.
#[test]
fn an_export_says_what_the_data_makes_of_a_page() {
    use charted_core::interop::{PbipOptions, export_pbip};
    let literal = |v: &serde_json::Value, object: &str, name: &str| {
        let list = v["visual"]["objects"][object].as_array()?;
        let of = |e: &serde_json::Value| {
            Some(
                e["properties"][name]["expr"]["Literal"]["Value"]
                    .as_str()?
                    .to_string(),
            )
        };
        list.iter().find_map(of)
    };
    for id in ids() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path(), id);
        let session = app.session().unwrap();
        let seen = charted_core::shown::seen(session);
        let out = dir.path().join("out");
        export_pbip(&session.project, &out, &PbipOptions::default(), &seen).unwrap();
        let model = &session.project.model;
        for (p, v) in
            (model.report.pages.iter()).flat_map(|p| p.visuals.iter().map(move |v| (p, v)))
        {
            let name = std::fs::read_dir(&out).unwrap().flatten().find_map(|e| {
                let n = e.file_name().into_string().ok()?;
                n.ends_with(".Report").then_some(n)
            });
            let path = out.join(name.unwrap());
            let path = path.join(format!(
                "definition/pages/{}/visuals/{}/visual.json",
                p.id, v.id
            ));
            let file: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            if v.roles.contains_key("smallMultiples") {
                assert_eq!(seen[&v.id].panels, Some(5), "{id}");
                let grid = ["columnCount", "rowCount"];
                let grid = grid.map(|n| literal(&file, "smallMultiplesLayout", n));
                assert_eq!(grid, [Some("5L".into()), Some("1L".into())], "{id}");
            }
            // The numbers are those the visual draws.
            if v.visual_type.ends_with("Chart") {
                let drawn = rows(&app, p, v);
                let at = drawn[0].iter().position(|n| n == "values:0").unwrap();
                let numbers = drawn[1..].iter().filter_map(|r| r[at].parse::<f64>().ok());
                let most = numbers.map(f64::abs).fold(0.0, f64::max);
                let known = seen[&v.id].largest["values"][0];
                assert!((known - most).abs() <= most * 1e-9, "{id}: {known} {most}");
            }
            let widths = file["visual"]["objects"]["columnWidth"].as_array();
            let widths = widths.into_iter().flatten().filter_map(|e| {
                let w = e["properties"]["value"]["expr"]["Literal"]["Value"].as_str()?;
                w.trim_end_matches('D').parse::<f64>().ok()
            });
            let sum: f64 = widths.sum();
            if v.visual_type == "table" {
                assert_eq!(seen[&v.id].rows, Some(rows(&app, p, v).len() - 1), "{id}");
            }
            // The headline tables on cards: one row, in a round border.
            let tight = file["visual"]["visualContainerObjects"]
                .get("padding")
                .is_some();
            let card = sum > 0.0 && v.position.width == 299.0;
            assert_eq!(tight, card, "{id}");
            assert!(
                sum <= v.position.width - 22.0,
                "{id}: {sum} in {}",
                v.position.width
            );
        }
    }
}
