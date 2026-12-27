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
