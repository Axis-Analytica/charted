//! Unsaved changes and the recovery file, which is written behind the edits.

use charted_core::Session;
use charted_model::Change;

fn rename(s: &mut Session, name: &str) {
    let mut settings = s.project.model.report.pages[0].settings.clone();
    settings.name = name.into();
    let page = s.project.model.report.pages[0].id.clone();
    s.commit("Rename page", vec![Change::SetPage { page, settings }])
        .unwrap();
}

#[test]
fn unsaved_edits_are_offered_again_and_saved_ones_are_not() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = charted_core::project::create_empty(tmp.path(), "Edits").unwrap();
    let file = dir.join(".cache/recovery.json");

    // Closed with changes, one right after the other: the last is kept.
    let mut s = Session::open(&dir).unwrap();
    for i in 0..10 {
        rename(&mut s, &format!("Name {i}"));
    }
    drop(s);
    let mut s = Session::open(&dir).unwrap();
    assert!(s.snapshot().unwrap().recovery.is_some());
    s.restore_recovery().unwrap();
    assert_eq!(s.project.model.report.pages[0].settings.name, "Name 9");

    // Saved right after an edit: a write still under way doesn't bring it back.
    rename(&mut s, "Kept");
    s.save().unwrap();
    assert!(!file.exists());
    drop(s);
    let mut s = Session::open(&dir).unwrap();
    assert!(s.snapshot().unwrap().recovery.is_none() && !file.exists());

    // Undone to what was saved: nothing to offer.
    rename(&mut s, "Undone");
    s.undo().unwrap();
    drop(s);
    assert!(!file.exists());

    // Given up.
    let mut s = Session::open(&dir).unwrap();
    rename(&mut s, "Given up");
    s.discard_changes();
    assert!(!file.exists());
    let s = Session::open(&dir).unwrap();
    assert_eq!(s.project.model.report.pages[0].settings.name, "Kept");
}

/// charted ends after a query was applied and before the project is saved: what opens again
/// has rows that go with its queries, the saved ones or the new ones.
#[test]
fn a_query_applied_and_never_saved_leaves_no_rows_of_its_own() {
    use charted_core::api::{App, Request};
    let tmp = tempfile::tempdir().unwrap();
    let mut app = App::new(tmp.path().join("state"));
    let made = app
        .handle(Request::OpenSample {
            dir: Some(tmp.path().join("p").display().to_string()),
        })
        .unwrap();
    let project = made.project.unwrap().path;
    let table = "SELECT count(*) AS n FROM store";
    let count = |a: &App| {
        let rows = a
            .session()
            .unwrap()
            .database()
            .json_rows(table, None)
            .unwrap();
        format!("{rows:?}")
    };
    app.handle(Request::Save).unwrap();
    let saved = count(&app);
    let mut queries = app.session().unwrap().project.queries.clone();
    let q = queries.iter_mut().find(|q| q.table == "store").unwrap();
    q.steps.push(
        serde_json::from_value(serde_json::json!({ "op": "keepTopRows", "count": 3 })).unwrap(),
    );
    let steps = q.steps.len();
    app.handle(Request::ApplyQueries {
        queries,
        base: None,
    })
    .unwrap();
    let applied = count(&app);
    assert_ne!(saved, applied);
    drop(app);
    let mut app = App::new(tmp.path().join("state"));
    app.handle(Request::OpenProject { path: project }).unwrap();
    let q = app
        .session()
        .unwrap()
        .project
        .queries
        .iter()
        .find(|q| q.table == "store")
        .unwrap()
        .clone();
    let now = count(&app);
    let goes_with = if q.steps.len() == steps {
        &applied
    } else {
        &saved
    };
    assert_eq!(&now, goes_with, "{} steps", q.steps.len());

    // The edit is offered again, with its rows, and once saved both stay.
    assert!(
        app.session()
            .unwrap()
            .snapshot()
            .unwrap()
            .recovery
            .is_some()
    );
    app.handle(Request::RestoreRecovery).unwrap();
    assert_eq!(count(&app), applied);
    app.handle(Request::Save).unwrap();
    let project = app.session().unwrap().project.dir.display().to_string();
    drop(app);
    assert!(
        !std::path::Path::new(&project)
            .join(".cache/ahead.json")
            .exists()
    );
    let mut app = App::new(tmp.path().join("state"));
    app.handle(Request::OpenProject { path: project }).unwrap();
    assert_eq!(count(&app), applied);
    assert!(
        app.session()
            .unwrap()
            .snapshot()
            .unwrap()
            .recovery
            .is_none()
    );
}

/// charted ended with work unsaved. The project opens again and something is changed before
/// anybody answers the offer: that work is still offered, whatever happens next.
#[test]
fn an_edit_before_the_answer_leaves_the_offer_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = charted_core::project::create_empty(tmp.path(), "Offer").unwrap();
    let name = |s: &Session| s.project.model.report.pages[0].settings.name.clone();
    let offered = |s: &Session| s.snapshot().unwrap().recovery.is_some();
    let saved = name(&Session::open(&dir).unwrap());

    let mut s = Session::open(&dir).unwrap();
    rename(&mut s, "A day's work");
    drop(s);
    let mut s = Session::open(&dir).unwrap();
    rename(&mut s, "A small edit");
    assert!(offered(&s));
    s.restore_recovery().unwrap();
    assert_eq!(name(&s), "A day's work");
    // The edit it replaced is an undo away.
    s.undo().unwrap();
    assert_eq!(name(&s), "A small edit");
    s.redo().unwrap();
    drop(s);

    // Ended again before an answer, with an edit: both are offered, the newer first.
    let mut s = Session::open(&dir).unwrap();
    rename(&mut s, "Another edit");
    drop(s);
    let mut s = Session::open(&dir).unwrap();
    s.restore_recovery().unwrap();
    assert_eq!(name(&s), "Another edit");
    assert!(offered(&s));
    s.restore_recovery().unwrap();
    assert_eq!(name(&s), "A day's work");
    assert!(!offered(&s));
    drop(s);

    // An edit undone again doesn't take the offer with it.
    let mut s = Session::open(&dir).unwrap();
    rename(&mut s, "Undone");
    s.undo().unwrap();
    drop(s);
    let mut s = Session::open(&dir).unwrap();
    assert!(offered(&s));
    // Giving up the offer gives up nothing else.
    rename(&mut s, "Since");
    s.discard_recovery();
    assert!(!offered(&s));
    drop(s);
    let mut s = Session::open(&dir).unwrap();
    s.restore_recovery().unwrap();
    assert_eq!(name(&s), "Since");
    assert!(!offered(&s));
    s.discard_changes();
    let s = Session::open(&dir).unwrap();
    assert!(!offered(&s));
    assert_eq!(name(&s), saved);
}
