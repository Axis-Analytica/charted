//! The folder for new projects: what the app does with it from one start to the next.

use charted_core::api::{App, DataJob, DataRequest, Request};
use charted_core::projectsdir::usual;

fn new(name: &str) -> Request {
    Request::NewProject {
        name: name.into(),
        dir: None,
    }
}

#[test]
fn projects_go_to_the_chosen_folder_and_older_ones_stay() {
    let tmp = tempfile::tempdir().unwrap();
    // Nothing may land in the home folder of whoever runs this.
    // SAFETY: the only test in this file, so no other thread reads the environment.
    unsafe { std::env::set_var("XDG_DOCUMENTS_DIR", tmp.path().join("docs")) };
    let state = tmp.path().join("state");
    let mine = tmp.path().join("mine");
    std::fs::create_dir_all(&mine).unwrap();
    let docs = tmp.path().join("docs").join("charted");
    assert_eq!(usual(), docs);

    let mut app = App::new(state.clone());
    let s = app.handle(new("One")).unwrap();
    assert_eq!(s.projects_folder.path, docs.display().to_string());
    assert!(docs.join("One").is_dir());

    let s = app
        .handle(Request::SetProjectsDir {
            dir: Some(mine.display().to_string()),
        })
        .unwrap();
    assert_eq!(s.projects_folder.path, mine.display().to_string());
    assert_eq!(s.projects_folder.usual, docs.display().to_string());
    drop(app);

    // Kept for the next start, and for the ways in that ask for no folder.
    let mut app = App::new(state.clone());
    let s = app
        .handle(Request::StartProject { name: "Two".into() })
        .unwrap();
    assert!(mine.join("Two").is_dir());
    assert!(docs.join("One").is_dir());
    let recent: Vec<_> = s
        .recent
        .iter()
        .map(|r| (r.name.as_str(), r.exists))
        .collect();
    assert_eq!(recent, [("Two", true), ("One", true)]);
    assert_eq!(charted_core::projectsdir::dir(&state), mine);

    // A folder that isn't there is refused.
    let gone = Request::SetProjectsDir {
        dir: Some(tmp.path().join("gone").display().to_string()),
    };
    assert!(app.handle(gone).is_err());
    let s = app.handle(Request::SetProjectsDir { dir: None }).unwrap();
    assert_eq!(s.projects_folder.path, docs.display().to_string());

    // Asked with no project open.
    app.handle(Request::CloseProject).unwrap();
    let path = mine.display().to_string();
    let Ok(DataJob::Ready(json)) = app.data_job(DataRequest::FolderSync { path }) else {
        panic!("no answer");
    };
    assert_eq!(json, b"null");
}
