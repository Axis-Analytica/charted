//! A template's parts and their encodings, and that charted opens what it writes.
use std::borrow::Cow;
use std::io::{Cursor, Read};

use charted_pbix::template::{Template, write};
use charted_pbix::{Limits, Report, open};
use serde_json::{Value, json};

#[test]
fn a_template_has_the_parts_and_encodings_of_power_bis_own() {
    let schema = json!({ "name": "Shop", "compatibilityLevel": 1567, "model": { "tables": [
        { "name": "Sälg", "lineageTag": "t-1", "columns": [] },
        { "name": "Date", "lineageTag": "t-2", "columns": [] },
    ] } });
    let png: &[u8] = b"\x89PNG\r\n\x1a\n";
    let report = br#"{ "version": "2.0.0" }"#;
    let t = Template {
        schema: &schema,
        report: vec![
            ("definition/report.json", Cow::Borrowed(report.as_slice())),
            (
                "StaticResources/RegisteredResources/a.png",
                Cow::Borrowed(png),
            ),
        ],
        about: "Choose “Sample data”.",
    };
    let bytes = write(Cursor::new(Vec::new()), &t).unwrap().into_inner();
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut part = |name: &str| {
        let mut out = Vec::new();
        zip.by_name(name).unwrap().read_to_end(&mut out).unwrap();
        out
    };
    // UTF-16, little endian, without a byte order mark.
    let wide = |b: Vec<u8>| {
        let units: Vec<u16> = b
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16(&units).unwrap()
    };
    assert_eq!(wide(part("Version")), "1.32");
    let json = |text: String| serde_json::from_str::<Value>(&text).unwrap();
    assert_eq!(json(wide(part("DataModelSchema"))), schema);
    let about = json(wide(part("Metadata")));
    assert_eq!(about["FileDescription"], json!("Choose “Sample data”."));
    assert_eq!(json(wide(part("Settings")))["Version"], json!(2));
    let nodes = &json(wide(part("DiagramLayout")))["diagrams"][0]["nodes"];
    assert_eq!(nodes[1]["nodeLineageTag"], json!("t-2"));
    // The report as it is.
    assert_eq!(part("Report/definition/report.json"), report);
    assert_eq!(
        part("Report/StaticResources/RegisteredResources/a.png"),
        png
    );
    let types = String::from_utf8(part("[Content_Types].xml")).unwrap();
    for said in [
        r#"Default Extension="json""#,
        r#"Default Extension="png""#,
        r#"PartName="/DataModelSchema""#,
        r#"PartName="/Metadata" ContentType="application/json""#,
    ] {
        assert!(types.contains(said), "{said}: {types}");
    }

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Shop.pbit");
    std::fs::write(&file, &bytes).unwrap();
    let back = open(&file, dir.path(), &Limits::default()).unwrap();
    assert!(matches!(back.report, Report::Pbir(_)));
    assert_eq!(json(back.model.unwrap()), schema);
    assert!(back.data.is_none());
}
