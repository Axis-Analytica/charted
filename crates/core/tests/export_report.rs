//! The export report and the app's theme, through the API the app uses.
use charted_core::interop::{ExportLevel, ExportNote, PbipOptions};
use charted_core::{App, DataRequest, Request};
use charted_model::ReportTheme;
use serde_json::{Value, json};

fn notes(app: &App, themed: bool) -> Vec<ExportNote> {
    let bytes = app.data(DataRequest::ExportCheck { themed }).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn an_export_says_what_changes_and_is_seen_in_the_apps_theme() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().join("state"));
    app.handle(Request::OpenSample {
        dir: Some(dir.path().join("p").display().to_string()),
    })
    .unwrap();
    // The sample has no theme of its own: with the app's along there is nothing to say of it.
    let whole = |n: &ExportNote| n.page.is_none();
    assert!(!notes(&app, true).iter().any(whole));
    let without = notes(&app, false);
    let colors: Vec<_> = without.iter().filter(|n| whole(n)).collect();
    assert_eq!(colors.len(), 1, "{without:?}");
    assert_eq!(colors[0].what, "The report's colors");

    // A measure named as a column of its table, in any case, stops the whole model.
    let mut model = app.session().unwrap().project.model.clone();
    let sales = model.tables.iter_mut().find(|t| t.name == "Sales").unwrap();
    let column = sales.columns[0].name.to_uppercase();
    sales.measures[0].name = column.clone();
    let told = charted_core::interop::export_report(&model, &[], true);
    assert_eq!(told[0].level, ExportLevel::Refused);
    assert_eq!(told[0].names, [format!("Sales[{column}]")]);

    // The theme goes along, and the report still has none.
    let theme = ReportTheme {
        name: "Seen".into(),
        json: json!({ "name": "Seen", "background": "#101010", "dataColors": ["#ABCDEF"] }),
    };
    let out = dir.path().join("out");
    app.handle(Request::ExportPbip {
        dir: out.display().to_string(),
        options: Some(PbipOptions {
            theme: Some(theme),
            ..Default::default()
        }),
    })
    .unwrap();
    let report = std::fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().ends_with(".Report"))
        .unwrap();
    let seen = report.join("StaticResources/RegisteredResources/Seen.json");
    let seen: Value = serde_json::from_str(&std::fs::read_to_string(seen).unwrap()).unwrap();
    assert_eq!(seen["dataColors"], json!(["#ABCDEF"]));
    assert_eq!(app.session().unwrap().project.model.report.theme, None);
}
