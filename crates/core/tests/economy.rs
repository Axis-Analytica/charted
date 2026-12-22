//! Work the core must not do: a save rewrites only the files whose contents changed
//! (each write is a flush to disk and a rename), and a page's queries stop when nobody
//! waits for them any more. These guard the cost of working in a project as its report
//! grows; the sample's opening page has twelve visuals.

use charted_core::api::{App, DataRequest, Request};
use charted_model::Change;

fn sample() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().join("state"));
    app.handle(Request::OpenSample {
        dir: Some(dir.path().join("p").display().to_string()),
    })
    .unwrap();
    (dir, app)
}

fn names(files: &[std::path::PathBuf]) -> Vec<String> {
    let mut out: Vec<String> = files
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// Saves the project and returns the files it wrote.
fn save(app: &mut App) -> Vec<std::path::PathBuf> {
    app.session_mut().unwrap().project.save().unwrap()
}

#[test]
fn a_save_writes_only_what_changed() {
    let (_dir, mut app) = sample();
    // Nothing changed since the sample was made: only the manifest (its generation).
    let written = save(&mut app);
    assert_eq!(names(&written), ["Harbor & Pine.charted"]);

    // Renaming the blank page touches that page's file, not the overview's thirteen,
    // nor the model, nor the queries.
    let m = app.session().unwrap().project.model.clone();
    let page = m.report.pages.last().unwrap();
    let mut settings = page.settings.clone();
    settings.name = "Renamed".into();
    app.handle(Request::Commit {
        label: "Rename page".into(),
        changes: vec![Change::SetPage {
            page: page.id.clone(),
            settings,
        }],
    })
    .unwrap();
    let written = save(&mut app);
    assert_eq!(names(&written), ["Harbor & Pine.charted", "page.json"]);
    assert!(
        written
            .iter()
            .any(|p| p.ends_with(format!("{}/page.json", page.id)))
    );

    // A measure's format is in the model file only.
    let sales = m.table_by_name("Sales").unwrap();
    let mut measure = sales.measures[0].clone();
    measure.format_string = Some("#,0.0".into());
    app.handle(Request::Commit {
        label: "Format".into(),
        changes: vec![Change::UpdateMeasure {
            table: sales.id.clone(),
            measure,
        }],
    })
    .unwrap();
    let written = save(&mut app);
    assert_eq!(
        names(&written),
        ["Harbor & Pine.charted", "model.ossie.yaml"]
    );

    // One visual moved: its own file.
    let overview = &m.report.pages[0];
    let mut visual = overview.visuals[4].clone();
    visual.position.x += 1.0;
    let file = format!("{}.json", visual.id);
    app.handle(Request::Commit {
        label: "Move".into(),
        changes: vec![Change::UpdateVisual {
            page: overview.id.clone(),
            visual,
        }],
    })
    .unwrap();
    let written = save(&mut app);
    let mut expected = vec!["Harbor & Pine.charted".to_string(), file];
    expected.sort();
    assert_eq!(names(&written), expected);
    // And what is on disk is the whole project, as a fresh open reads it.
    let saved = app.session().unwrap().project.model.clone();
    let path = app.session().unwrap().project.manifest_path.clone();
    app.handle(Request::CloseProject).unwrap();
    app.handle(Request::OpenProject {
        path: path.display().to_string(),
    })
    .unwrap();
    assert_eq!(app.session().unwrap().project.model.report, saved.report);
}

fn visual_request(visual: &str) -> DataRequest {
    DataRequest::ReportVisual {
        visual: visual.into(),
        totals: false,
        filters: vec![],
        highlight: vec![],
        tag: Some(visual.into()),
        search: None,
        roles: vec![],
    }
}

#[test]
fn a_cancelled_query_does_not_run_and_later_ones_do() {
    let (_dir, app) = sample();
    let m = app.session().unwrap().project.model.clone();
    let overview = &m.report.pages[0];
    let with_data: Vec<&str> = overview
        .visuals
        .iter()
        .filter(|v| !v.roles.is_empty())
        .map(|v| v.id.as_str())
        .collect();
    let (left, kept) = (with_data[3], with_data[4]);

    // Asked for, then the page is left before the query starts.
    let abandoned = app.data_job(visual_request(left)).unwrap();
    let wanted = app.data_job(visual_request(kept)).unwrap();
    let done = app
        .data(DataRequest::Cancel {
            tags: vec![left.to_string(), format!("{left}:totals")],
        })
        .unwrap();
    assert!(done.is_empty());
    let e = abandoned.run().unwrap_err();
    assert_eq!(e.code, "cancelled", "{}", e.message);
    // Another visual's query is untouched, and the same visual asked for again runs.
    assert!(!wanted.run().unwrap().is_empty());
    assert!(!app.data(visual_request(left)).unwrap().is_empty());
    assert!(!app.running().has(left) && !app.running().has(kept));

    // Cancelling needs no project (the window may have closed it meanwhile).
    let empty = App::new(_dir.path().join("other-state"));
    empty
        .data(DataRequest::Cancel {
            tags: vec!["x".into()],
        })
        .unwrap();
}

#[test]
fn a_running_query_is_interrupted() {
    let (_dir, app) = sample();
    let db = app.session().unwrap().database().clone();
    let running = app.running().clone();
    // A query that would run for a long time, under a tag.
    let job = running.job(
        db,
        "SELECT count(*) FROM range(100000000000) t(i) WHERE i % 7 = 3".into(),
        "slow",
    );
    let worker = std::thread::spawn(move || job.run());
    let start = std::time::Instant::now();
    while !running.has("slow") && start.elapsed() < std::time::Duration::from_secs(20) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(running.has("slow"), "the query registered itself");
    app.data(DataRequest::Cancel {
        tags: vec!["slow".into()],
    })
    .unwrap();
    let e = worker.join().unwrap().unwrap_err();
    assert_eq!(e.code, "cancelled", "{}", e.message);
    assert!(!running.has("slow"));
}
