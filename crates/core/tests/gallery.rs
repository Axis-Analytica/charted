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
