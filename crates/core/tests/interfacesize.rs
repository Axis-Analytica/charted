//! The size of charted's own interface is the user's: kept beside their other settings, and
//! in no project.

use charted_core::api::{App, Request};

#[test]
fn the_interface_size_is_kept_per_user() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let app = || App::new(dir.path().to_path_buf());
    let set = |app: &mut App, percent| app.handle(Request::SetInterfaceSize { percent }).unwrap();

    let mut first = app();
    let s = first.handle(Request::State).unwrap();
    assert_eq!(s.interface_size, 100);
    first
        .handle(Request::SetAppTheme {
            theme: Some("pine".into()),
        })
        .unwrap();
    let before = first.handle(Request::State).unwrap().revision;
    let s = set(&mut first, 125);
    assert_eq!(s.interface_size, 125);
    assert!(s.revision > before, "the window keeps the newer state");
    // Started again, it is as it was, and so is the theme.
    let mut again = app();
    let s = again.handle(Request::State).unwrap();
    assert_eq!(
        (s.interface_size, s.app_theme.as_deref()),
        (125, Some("pine"))
    );

    // Only the sizes there are.
    assert_eq!(set(&mut again, 0).interface_size, 80);
    assert_eq!(set(&mut again, 999).interface_size, 200);
    assert_eq!(set(&mut again, 127).interface_size, 125);
    // The usual size is no setting.
    set(&mut again, 100);
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains("interfaceSize")
    );

    std::fs::write(&file, r#"{ "interfaceSize": 9000, "appTheme": "pine" }"#).unwrap();
    assert_eq!(app().state().unwrap().interface_size, 200);
}

#[test]
fn a_size_that_cannot_be_kept_is_an_error_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    // A folder where the file should be.
    std::fs::create_dir_all(dir.path().join("settings.json").join("x")).unwrap();
    let mut app = App::new(dir.path().to_path_buf());
    assert!(
        app.handle(Request::SetInterfaceSize { percent: 150 })
            .is_err()
    );
    assert_eq!(app.state().unwrap().interface_size, 100);
}
