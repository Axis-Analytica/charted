//! Power BI Desktop's own files as charted projects, from files made in code (the ones
//! charted-pbix tests itself with).
#[path = "../../pbix/tests/common/mod.rs"]
mod common;

use charted_core::pbimport::import;
use charted_core::{App, DataRequest, Request};
use charted_tmdl::read::SkipCode;
use common::*;
use std::path::Path;

/// Every file under `dir`, as (path in it, bytes).
fn everything(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let name = p.strip_prefix(dir).unwrap().display().to_string();
                out.push((name, std::fs::read(&p).unwrap()));
            }
        }
    }
    out
}

#[test]
fn a_pbix_becomes_a_project() {
    let tmp = tempfile::tempdir().unwrap();
    let file = write(tmp.path(), "My shop.pbix", &pbix());
    let out = tmp.path().join("out");
    let (dir, report) = import(&file, &out).unwrap();
    assert_eq!(dir, out.join("My shop"));
    assert_eq!((report.tables, report.measures), (2, 1));
    assert_eq!(
        (report.relationships, report.pages, report.visuals),
        (1, 1, 1)
    );
    // That the file has no rows is the first thing said.
    let first = &report.skipped[0];
    assert_eq!(first.code, SkipCode::EmbeddedData, "{:?}", report.skipped);
    assert!(
        first.reason.contains("of its 2 tables have no rows"),
        "{}",
        first.reason
    );
    // The unpacked model is gone, and what the file says of its author with it.
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
    for (name, bytes) in everything(&dir) {
        let text = String::from_utf8_lossy(&bytes);
        for private in ["SomeAuthor", "hunter2", "never read"] {
            assert!(!text.contains(private), "{name} has {private}");
        }
    }

    // The project opens, and a second import keeps the first.
    let mut app = App::new(tmp.path().join("state"));
    app.handle(Request::OpenProject {
        path: dir.display().to_string(),
    })
    .unwrap();
    assert_eq!(import(&file, &out).unwrap().0, out.join("My shop 2"));
}

#[test]
fn a_template_becomes_a_project_without_talk_of_its_data() {
    let tmp = tempfile::tempdir().unwrap();
    let model = r#"{"model":{"tables":[{"name":"T","columns":[{"name":"A","dataType":"int64","sourceColumn":"A"}],"partitions":[]}]}}"#;
    let parts: &[(&str, &[u8])] = &[
        ("DataModelSchema", &wide(model)),
        ("Report/Layout", &wide(LAYOUT)),
    ];
    let file = write(tmp.path(), "T.PBIT", &zip_of(parts));
    let (_, report) = import(&file, &tmp.path().join("out")).unwrap();
    assert_eq!((report.tables, report.loaded), (1, 0));
    assert!(
        report
            .skipped
            .iter()
            .all(|s| s.code != SkipCode::EmbeddedData)
    );
    assert!(
        report.notes.iter().any(|n| n.contains("template")),
        "{:?}",
        report.notes
    );
}

#[test]
fn files_that_cannot_open_say_why_and_leave_the_open_project() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");
    let (dir, _) = import(&write(tmp.path(), "Open.pbix", &pbix()), &out).unwrap();
    let mut app = App::new(tmp.path().join("state"));
    app.handle(Request::OpenProject {
        path: dir.display().to_string(),
    })
    .unwrap();

    let mut encrypted = vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
    encrypted.resize(600, 0);
    let live = zip_of(&[("Report/Layout", &wide(LAYOUT))]);
    let mut multi = wide("This backup was created using multithreaded XPrs9.");
    multi.resize(500, 0);
    for (kind, bytes, says) in [
        ("protected", encrypted, "sensitivity label"),
        ("connected", live, "isn't in the file"),
        ("unsupported", pbix_with(&multi), "Save as"),
        ("unreadable", b"PK\x03\x04".to_vec(), "Save as"),
    ] {
        let file = write(tmp.path(), &format!("{kind}.pbix"), &bytes);
        let e = app
            .handle(Request::ImportPowerBi {
                path: file.display().to_string(),
                dir: Some(out.display().to_string()),
            })
            .unwrap_err();
        assert_eq!(e.code, "powerBiDesktopFile");
        assert_eq!(e.detail.as_deref(), Some(kind));
        assert!(e.message.contains(says), "{}", e.message);
    }
    let state = app.handle(Request::State).unwrap();
    assert_eq!(state.project.unwrap().name, "Open");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
}

#[test]
fn a_dropped_pbix_needs_no_open_project_and_leaves_no_copy() {
    use base64::Engine;
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    let mut app = App::new(state.clone());
    let bytes = pbix();
    let half = bytes.len() / 2;
    let mut path = None;
    for (offset, part, last) in [(0, &bytes[..half], false), (half, &bytes[half..], true)] {
        let answer = app
            .data(DataRequest::PutFile {
                name: "Shop.pbix".into(),
                upload: "u1".into(),
                offset: offset as u64,
                data: base64::engine::general_purpose::STANDARD.encode(part),
                last,
            })
            .unwrap();
        let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
        path = answer["path"].as_str().map(str::to_string);
    }
    let path = path.unwrap();
    assert!(Path::new(&path).exists());
    let answer = app
        .handle(Request::ImportPowerBi {
            path: path.clone(),
            dir: Some(tmp.path().join("out").display().to_string()),
        })
        .unwrap();
    let project = answer.project.unwrap();
    assert_eq!(project.name, "Shop");
    assert_eq!(project.import_report.unwrap().source, "Shop.pbix");
    assert!(!Path::new(&path).exists());
}

/// A picture in a file's resources ends up in the project, and nothing else of it does.
#[test]
fn a_pictures_bytes_come_with_the_report() {
    let gif = b"GIF87a picture";
    let url = "data:image/gif;base64,R0lGODdhIHBpY3R1cmU=";
    let object = r#"{"general":[{"properties":{"imageUrl":{"expr":{"ResourcePackageItem":{"PackageName":"RegisteredResources","PackageType":1,"ItemName":"logo.gif"}}}}}]}"#;
    let tmp = tempfile::tempdir().unwrap();
    // A template in the older format.
    let config = serde_json::json!({ "name": "i", "singleVisual": { "visualType": "image", "objects": serde_json::from_str::<serde_json::Value>(object).unwrap() } });
    let layout = serde_json::json!({
        "resourcePackages": [{ "resourcePackage": { "type": 1, "items": [{ "name": "logo.gif", "path": "logo123.gif" }] } }],
        "sections": [{ "name": "p", "visualContainers": [{ "config": config.to_string() }] }],
    });
    let model = r#"{"model":{"tables":[{"name":"A","columns":[{"name":"x","dataType":"string"}],"measures":[{"name":"M","expression":"1"}]}]}}"#;
    let parts: &[(&str, &[u8])] = &[
        ("Report/Layout", &wide(&layout.to_string())),
        (
            "Report/StaticResources/RegisteredResources/logo123.gif",
            gif,
        ),
        ("DataModelSchema", &wide(model)),
    ];
    let file = write(tmp.path(), "a.pbit", &zip_of(parts));
    // The same as a project in folders.
    let p = tmp.path().join("project");
    let put = |path: &str, bytes: &[u8]| {
        let path = p.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    put(
        "T.pbip",
        br#"{"artifacts":[{"report":{"path":"T.Report"}}]}"#,
    );
    put("T.SemanticModel/model.bim", model.as_bytes());
    put("T.Report/definition/report.json", br#"{"resourcePackages":[{"type":"RegisteredResources","items":[{"name":"logo.gif","path":"logo123.gif"}]}]}"#);
    put("T.Report/definition/pages/p/page.json", b"{}");
    put(
        "T.Report/definition/pages/p/visuals/i/visual.json",
        format!(r#"{{"name":"i","visual":{{"visualType":"image","objects":{object}}}}}"#)
            .as_bytes(),
    );
    put(
        "T.Report/StaticResources/RegisteredResources/logo123.gif",
        gif,
    );
    for input in [file, p] {
        let (dir, report) = import(&input, &tmp.path().join("out")).unwrap();
        assert!(
            report
                .skipped
                .iter()
                .all(|s| s.code != SkipCode::ImageNotRead),
            "{:?}",
            report.skipped
        );
        let found = everything(&dir)
            .iter()
            .any(|(_, b)| String::from_utf8_lossy(b).contains(url));
        assert!(found, "{}", input.display());
    }
}
