//! The app theme is a per-user setting: changed through a request, carried in the state,
//! kept in the state folder and not in any project. And the sample opens on a designed
//! page that draws from the model's own measures.

use charted_core::api::{App, DataRequest, Request};

#[test]
fn the_app_theme_is_set_by_a_request_and_kept_per_user() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let mut app = App::new(state.clone());
    let s = app.handle(Request::State).unwrap();
    assert_eq!(s.app_theme, None, "no choice yet: the desktop's default");

    let s = app
        .handle(Request::SetAppTheme {
            theme: Some("Harbor".into()),
        })
        .unwrap();
    assert_eq!(s.app_theme.as_deref(), Some("harbor"));
    let before = s.revision;
    // An unknown theme is refused and changes nothing.
    let e = app
        .handle(Request::SetAppTheme {
            theme: Some("neon".into()),
        })
        .unwrap_err();
    assert!(e.message.contains("no app theme neon"), "{}", e.message);
    assert_eq!(app.app_theme(), Some("harbor"));

    // It is the user's, not a project's: a new App on the same state folder has it, and
    // a project opened meanwhile holds nothing of it.
    app.handle(Request::OpenSample {
        dir: Some(dir.path().join("p").display().to_string()),
    })
    .unwrap();
    assert_eq!(app.state().unwrap().app_theme.as_deref(), Some("harbor"));
    assert!(app.state().unwrap().revision > before);
    assert!(
        app.session().unwrap().project.model.report.theme.is_none(),
        "the sample's report follows the app theme"
    );
    drop(app);
    for entry in walk(&dir.path().join("p")) {
        if entry
            .extension()
            .is_some_and(|e| e == "json" || e == "yaml" || e == "charted")
        {
            let text = std::fs::read_to_string(&entry).unwrap_or_default();
            assert!(!text.contains("appTheme"), "{}", entry.display());
        }
    }
    let mut again = App::new(state.clone());
    assert_eq!(again.app_theme(), Some("harbor"));
    for (given, kept) in [
        ("system", Some("system")),
        ("omarchy", Some("omarchy")),
        ("default", None),
    ] {
        let s = again
            .handle(Request::SetAppTheme {
                theme: Some(given.into()),
            })
            .unwrap();
        assert_eq!(s.app_theme.as_deref(), kept);
        assert_eq!(App::new(state.clone()).app_theme(), kept);
    }
    let s = again.handle(Request::SetAppTheme { theme: None }).unwrap();
    assert_eq!(s.app_theme, None);
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != ".cache" && n != "data") {
                out.extend(walk(&p));
            }
        } else {
            out.push(p);
        }
    }
    out
}

#[test]
fn the_sample_opens_on_a_designed_page_and_is_the_same_every_time() {
    let dir = tempfile::tempdir().unwrap();
    let make = |name: &str| {
        let mut app = App::new(dir.path().join(format!("state-{name}")));
        app.handle(Request::OpenSample {
            dir: Some(dir.path().join(name).display().to_string()),
        })
        .unwrap();
        app
    };
    let app = make("a");
    let m = app.session().unwrap().project.model.clone();
    let names: Vec<&str> = m
        .report
        .pages
        .iter()
        .map(|p| p.settings.name.as_str())
        .collect();
    assert_eq!(names, [charted_core::sample::OVERVIEW, "Page 1"]);
    assert!(
        m.report.pages[1].visuals.is_empty(),
        "a blank page to build on"
    );
    let page = &m.report.pages[0];
    let count = |kind: &str| {
        page.visuals
            .iter()
            .filter(|v| v.visual_type == kind)
            .count()
    };
    assert_eq!(
        (
            count("card"),
            count("slicer"),
            count("textbox"),
            count("lineChart"),
            count("barChart"),
            count("donutChart"),
            count("table")
        ),
        // The headline numbers are tables of one row, which Power BI draws alike.
        (0, 3, 1, 1, 1, 1, 5)
    );
    // Laid out on the page: inside 24 px margins, nothing overlapping.
    let (w, h) = (page.settings.width as f64, page.settings.height as f64);
    for v in &page.visuals {
        let p = &v.position;
        assert!(
            p.x >= 24.0 && p.x + p.width <= w - 24.0 + 0.01,
            "{} is inside the margins",
            v.id
        );
        assert!(
            p.y >= 20.0 && p.y + p.height <= h - 20.0 + 0.01,
            "{} is on the page",
            v.id
        );
        for o in &page.visuals {
            let q = &o.position;
            let apart = p.x + p.width <= q.x + 0.01
                || q.x + q.width <= p.x + 0.01
                || p.y + p.height <= q.y + 0.01
                || q.y + q.height <= p.y + 0.01;
            assert!(o.id == v.id || apart, "{} and {} overlap", v.id, o.id);
        }
    }
    // Every field it shows is in the model, with a format.
    let sales = m.table_by_name("Sales").unwrap();
    for name in [
        "Gross Margin %",
        "Average Order Value",
        "Sales Last Year",
        "Sales Growth %",
        "Orders Growth %",
        "Gross Margin Change",
        "Order Value Growth %",
    ] {
        let measure = sales
            .measures
            .iter()
            .find(|x| x.name == name)
            .unwrap_or_else(|| panic!("{name}"));
        assert!(measure.format_string.is_some(), "{name} has a format");
    }
    // Every visual's query compiles and runs on the sample's data.
    for v in page.visuals.iter().filter(|v| !v.roles.is_empty()) {
        let bytes = app
            .data(DataRequest::ReportVisual {
                visual: v.id.clone(),
                totals: false,
                filters: vec![],
                highlight: vec![],
                tag: None,
                search: None,
                roles: vec![],
            })
            .unwrap_or_else(|e| panic!("{}: {}", v.id, e.message));
        assert!(!bytes.is_empty(), "{}", v.id);
    }
    // The same again, byte for byte.
    let other = make("b");
    assert_eq!(
        serde_json::to_string(&other.session().unwrap().project.model.report).unwrap(),
        serde_json::to_string(&m.report).unwrap()
    );
    assert_eq!(other.session().unwrap().project.model.tables, m.tables);
}
