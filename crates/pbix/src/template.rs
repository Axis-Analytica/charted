//! Writes a `.pbit` template: the report, and the model as TMSL without any data.
//!
//! The parts and their encodings follow two of Microsoft's sample files, a template of 2023
//! and a report of 2026 with the newer report format. That format inside a template wasn't
//! among them, but Power BI Desktop opened six of these in December 2026.
use std::io::{Seek, Write};

use serde_json::{Value, json};
use zip::write::SimpleFileOptions;

/// What goes into a template.
pub struct Template<'a> {
    /// The database as TMSL (`charted_tmdl::tmsl::database`).
    pub schema: &'a Value,
    /// The report's files by their path in its folder (`definition/report.json`).
    pub report: Vec<(&'a str, std::borrow::Cow<'a, [u8]>)>,
    /// What Power BI Desktop shows above the settings it asks for on opening.
    pub about: &'a str,
}

/// The parts Desktop reads as UTF-16, in the order its own files have them.
const WIDE: &[&str] = &[
    "Version",
    "DataModelSchema",
    "DiagramLayout",
    "Settings",
    "Metadata",
];

pub fn write<W: Write + Seek>(out: W, t: &Template) -> std::io::Result<W> {
    let mut zip = zip::ZipWriter::new(out);
    let how = SimpleFileOptions::default();
    let mut part = |name: &str, bytes: &[u8]| -> std::io::Result<()> {
        zip.start_file(name, how).map_err(std::io::Error::other)?;
        zip.write_all(bytes)
    };
    for name in WIDE {
        let text = match *name {
            "Version" => "1.32".to_string(),
            "DataModelSchema" => t.schema.to_string(),
            "DiagramLayout" => diagram(t.schema).to_string(),
            "Settings" => json!({ "Version": 2, "ReportSettings": {}, "QueriesSettings": {
                "TypeDetectionEnabled": true, "RelationshipImportEnabled": true, "Version": "2.87.563.0",
            } })
            .to_string(),
            _ => json!({ "Version": 5, "AutoCreatedRelationships": [], "CreatedFrom": "Desktop",
                "CreatedFromRelease": "2026.09", "FileDescription": t.about })
            .to_string(),
        };
        let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        part(name, &wide)?;
    }
    for (path, bytes) in &t.report {
        part(&format!("Report/{path}"), bytes)?;
    }
    part("[Content_Types].xml", content_types(&t.report).as_bytes())?;
    zip.finish().map_err(std::io::Error::other)
}

fn content_types(report: &[(&str, std::borrow::Cow<[u8]>)]) -> String {
    let mut out = String::from(
        r#"<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    );
    let endings: std::collections::BTreeSet<&str> = report
        .iter()
        .filter_map(|(p, _)| Some(p.rsplit_once('.')?.1))
        .filter(|e| e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .collect();
    for e in endings {
        out.push_str(&format!(r#"<Default Extension="{e}" ContentType=""/>"#));
    }
    for name in WIDE {
        let kind = match *name {
            "Settings" | "Metadata" => "application/json",
            _ => "",
        };
        out.push_str(&format!(
            r#"<Override PartName="/{name}" ContentType="{kind}"/>"#
        ));
    }
    out.push_str("</Types>");
    out
}

/// The model view: the tables in rows of four.
fn diagram(schema: &Value) -> Value {
    let tables = schema.pointer("/model/tables").and_then(Value::as_array);
    let nodes: Vec<Value> = tables
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, t)| {
            json!({
                "location": { "x": 280 * (i % 4), "y": 340 * (i / 4) }, "nodeIndex": t["name"],
                "nodeLineageTag": t["lineageTag"], "size": { "height": 300, "width": 234 }, "zIndex": i,
            })
        })
        .collect();
    json!({
        "version": "1.1.0",
        "diagrams": [{
            "ordinal": 0, "scrollPosition": { "x": 0, "y": 0 }, "nodes": nodes, "name": "All tables",
            "zoomValue": 100, "pinKeyFieldsToTop": false, "showExtraHeaderInfo": false,
            "hideKeyFieldsWhenCollapsed": false, "tablesLocked": false,
        }],
        "selectedDiagram": "All tables", "defaultDiagram": "All tables",
    })
}
