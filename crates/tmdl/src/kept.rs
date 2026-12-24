//! What charted keeps of a Power BI model without using it (partitions and shared
//! expressions it can't run, their properties, refresh policies, query groups, data
//! sources), written back as TMDL.
//!
//! M is untrusted text. It is written so that reading it gives the same text whatever is
//! in it: plain on indented lines when that is enough, between ``` lines when spaces or
//! blank lines at the ends would be lost otherwise.

use charted_compiler::steps::{PowerBiPartition, PowerBiParts, Query, Source};
use serde_json::Value;
use std::fmt::Write;

use crate::name;

/// Where a model or a table keeps what charted has no field for (keys of its `powerbi`
/// extras). The texts are TMDL.
pub const REFRESH_POLICY: &str = "refreshPolicyTmdl";
pub const QUERY_GROUPS: &str = "queryGroupsTmdl";
pub const DATA_SOURCES: &str = "dataSourcesTmdl";
pub const COMPATIBILITY: &str = "compatibilityLevel";
/// Properties of the model that decide how its partitions load.
pub const MODEL_PROPERTIES: &[&str] = &["defaultMode", "defaultDataView", "directLakeBehavior"];
/// The compatibility level charted's exports need.
pub const COMPATIBILITY_LEVEL: u64 = 1567;
/// The lineage tag of the parameter that names the folder charted's queries read.
pub const FOLDER_TAG: &str = "6f1d3c2a-8b8e-4f3c-9a51-50757263654f";

/// M's line breaks as TMDL has them. TMDL is read line by line, so it can't tell `\r\n`,
/// `\r` and `\n` apart.
pub fn lines_of(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Writes an expression after `… =`, on lines of its own indented by `indent`.
pub fn block(out: &mut String, text: &str, indent: usize) {
    let text = lines_of(text);
    let lines: Vec<&str> = text.split('\n').collect();
    let pad = "\t".repeat(indent);
    let edge =
        |l: Option<&&str>| l.is_none_or(|l| l.starts_with(char::is_whitespace) || l.is_empty());
    let fence = (lines.iter().any(|l| l.ends_with(char::is_whitespace))
        || edge(lines.first())
        || lines.last().is_none_or(|l| l.is_empty()))
        // A ``` line inside would end the fence; plain lines hold it.
        && !lines.iter().any(|l| l.trim() == "```")
        && !text.is_empty();
    out.push_str(if fence { " ```\n" } else { "\n" });
    for l in &lines {
        let _ = writeln!(out, "{pad}{l}");
    }
    if fence {
        let _ = writeln!(out, "{pad}```");
    }
}

/// Writes an expression after `… =`: on the same line when it is one line that can't be
/// taken for the start of a longer one.
pub fn expression(out: &mut String, text: &str, indent: usize) {
    let plain = !text.is_empty()
        && text.trim() == text
        && !text.contains(['\n', '\r'])
        && !text.ends_with('=')
        && !text.ends_with("```");
    if plain {
        let _ = writeln!(out, " {text}");
    } else {
        block(out, text, indent);
    }
}

/// `///` lines.
pub fn description(out: &mut String, text: Option<&str>, indent: usize) {
    for l in text.map(lines_of).iter().flat_map(|t| t.split('\n')) {
        let _ = writeln!(out, "{}/// {l}", "\t".repeat(indent));
    }
}

/// Property lines split into those that come before an object's expression and the
/// objects (annotations) that come after it, each with its own deeper lines.
fn split(properties: &str) -> (Vec<Vec<&str>>, Vec<Vec<&str>>) {
    let mut items: Vec<Vec<&str>> = Vec::new();
    for l in properties.split('\n').filter(|l| !l.is_empty()) {
        match items.last_mut() {
            Some(item) if l.starts_with(char::is_whitespace) => item.push(l),
            _ => items.push(vec![l]),
        }
    }
    items.into_iter().partition(|i| {
        !["annotation", "extendedProperty", "changedProperty"]
            .contains(&i[0].split_whitespace().next().unwrap_or_default())
    })
}

fn write_items(out: &mut String, items: &[Vec<&str>], indent: usize, spaced: bool) {
    for i in items {
        if spaced {
            out.push('\n');
        }
        for l in i {
            let _ = writeln!(out, "{}{l}", "\t".repeat(indent));
        }
    }
}

/// Property lines with `mode: import`.
pub fn import_mode(properties: &str) -> String {
    std::iter::once("mode: import")
        .chain(properties.lines().filter(|l| !l.starts_with("mode:")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The model's query groups: those it had, and any a query names that isn't among them
/// (a group that isn't declared would stop the project from opening).
pub fn query_groups(had: &str, queries: &[Query]) -> String {
    let mut out = String::new();
    if !had.is_empty() {
        // As Power BI writes them, with a line between.
        let spaced = had
            .replace("\n\tannotation ", "\n\n\tannotation ")
            .replace("\nqueryGroup ", "\n\nqueryGroup ");
        lines(&mut out, &spaced, 0);
        out.push('\n');
    }
    let mut known: Vec<String> = had
        .lines()
        .filter_map(|l| l.strip_prefix("queryGroup "))
        .map(|n| crate::read::take_name(n).0)
        .collect();
    for q in queries {
        let mut all: Vec<&str> = q.power_bi.iter().map(|p| p.properties.as_str()).collect();
        if let Source::PowerQuery { partitions, .. } = &q.source {
            all.extend(partitions.iter().map(|p| p.properties.as_str()));
        }
        for g in all.into_iter().flat_map(|p| names(p, "queryGroup")) {
            if !known.contains(&g) {
                let _ = writeln!(out, "queryGroup {}\n", name(&g));
                known.push(g);
            }
        }
    }
    out
}

/// Writes kept TMDL lines at `indent`.
pub fn lines(out: &mut String, text: &str, indent: usize) {
    for l in text.split('\n') {
        if l.is_empty() {
            out.push('\n');
        } else {
            let _ = writeln!(out, "{}{l}", "\t".repeat(indent));
        }
    }
}

/// What property lines name with `key: name` (a query group, a data source).
pub fn names<'a>(properties: &'a str, key: &'a str) -> impl Iterator<Item = String> + 'a {
    properties
        .lines()
        .filter_map(move |l| l.strip_prefix(key)?.strip_prefix(':'))
        .map(|n| crate::read::take_name(n).0)
}

/// Property lines without the annotation `annotation`.
pub fn without(properties: &str, annotation: &str) -> String {
    let (before, after) = split(properties);
    before
        .into_iter()
        .chain(after)
        .filter(|i| {
            i[0].strip_prefix("annotation")
                .is_none_or(|r| crate::read::take_name(r).0 != annotation)
        })
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
}

/// A table's M partition: its properties, `source` and annotations.
pub fn m_partition(out: &mut String, table: &str, m: &str, parts: Option<&PowerBiParts>) {
    let own = PowerBiParts {
        properties: "mode: import".into(),
        ..Default::default()
    };
    let parts = parts.unwrap_or(&own);
    partition(
        out,
        &PowerBiPartition {
            name: parts.name.clone().unwrap_or_else(|| table.to_string()),
            kind: "m".into(),
            m: m.to_string(),
            description: parts.description.clone(),
            properties: parts.properties.clone(),
        },
    );
}

/// A partition as it was: its properties, its M and its annotations.
pub fn partition(out: &mut String, p: &PowerBiPartition) {
    out.push('\n');
    description(out, p.description.as_deref(), 1);
    let _ = writeln!(out, "\tpartition {} = {}", name(&p.name), p.kind);
    let (before, after) = split(&p.properties);
    write_items(out, &before, 2, false);
    if p.kind.eq_ignore_ascii_case("m") {
        out.push_str("\t\tsource =");
        block(out, &p.m, 4);
    }
    write_items(out, &after, 2, true);
}

/// A shared expression: a staging query, a function or a parameter. `own` are charted's
/// annotations.
pub fn shared(
    out: &mut String,
    query: &str,
    m: &str,
    parts: Option<&PowerBiParts>,
    own: &[String],
) {
    let table = PowerBiParts {
        properties: "annotation PBI_ResultType = Table".into(),
        ..Default::default()
    };
    let parts = parts.unwrap_or(&table);
    out.push('\n');
    description(out, parts.description.as_deref(), 0);
    let _ = write!(out, "expression {} =", name(query));
    expression(out, m, 2);
    let (before, after) = split(&parts.properties);
    write_items(out, &before, 1, false);
    write_items(out, &after, 1, true);
    for a in own {
        let _ = writeln!(out, "\n\t{a}");
    }
}

// --- From model.bim ------------------------------------------------------------------

/// Text that TMSL may store as one string or as an array of lines.
fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) if !a.is_empty() && a.iter().all(Value::is_string) => Some(
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        _ => None,
    }
}

/// Properties that hold an expression, which TMDL writes after `=`.
const EXPRESSIONS: &[&str] = &[
    "expression",
    "query",
    "sourceExpression",
    "pollingExpression",
];
/// Properties that name another object.
const REFERENCES: &[&str] = &["queryGroup", "dataSource", "expressionSource"];
/// Properties that are JSON documents.
const DOCUMENTS: &[&str] = &["connectionDetails", "credential", "options"];

/// A TMSL object's properties (without those in `skip`) as TMDL lines from `indent`. What
/// has no TMDL form charted knows is named in `lost`.
pub fn from_json(o: &Value, skip: &[&str], indent: usize, lost: &mut Vec<String>) -> String {
    let mut out = String::new();
    let mut objects = String::new();
    let pad = "\t".repeat(indent);
    for (k, v) in o.as_object().into_iter().flatten() {
        if skip.contains(&k.as_str()) {
            continue;
        }
        match (k.as_str(), v) {
            (_, Value::Null) => {}
            ("annotations" | "extendedProperties", Value::Array(a)) => {
                let kw = if k == "annotations" {
                    "annotation"
                } else {
                    "extendedProperty"
                };
                for x in a {
                    let Some(n) = x.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    let value = match x.get("value") {
                        Some(v) => text(v)
                            .unwrap_or_else(|| serde_json::to_string_pretty(v).unwrap_or_default()),
                        None => String::new(),
                    };
                    let _ = write!(objects, "{pad}{kw} {} =", name(n));
                    expression(&mut objects, &value, indent + 2);
                }
            }
            (k, v) if EXPRESSIONS.contains(&k) && text(v).is_some() => {
                let _ = write!(out, "{pad}{k} =");
                block(&mut out, &text(v).unwrap_or_default(), indent + 2);
            }
            (k, v) if DOCUMENTS.contains(&k) => {
                let _ = write!(out, "{pad}{k} =");
                block(
                    &mut out,
                    &serde_json::to_string_pretty(v).unwrap_or_default(),
                    indent + 2,
                );
            }
            (k, Value::String(s)) => {
                let s = s.split(['\n', '\r']).collect::<Vec<_>>().join(" ");
                let s = if REFERENCES.contains(&k) { name(&s) } else { s };
                let _ = writeln!(out, "{pad}{k}: {s}");
            }
            (k, Value::Bool(true)) => {
                let _ = writeln!(out, "{pad}{k}");
            }
            (k, Value::Bool(_) | Value::Number(_)) => {
                let _ = writeln!(out, "{pad}{k}: {v}");
            }
            (k, Value::Object(_)) => {
                let _ = writeln!(out, "{pad}{k}");
                out.push_str(&from_json(v, &[], indent + 1, lost));
                out.push('\n');
            }
            (k, Value::Array(_)) => lost.push(k.to_string()),
        }
        while out.ends_with("\n\n") {
            out.pop();
        }
    }
    out.push_str(&objects);
    if indent == 0 {
        out.truncate(out.trim_end_matches('\n').len());
    }
    out
}

/// A TMSL partition.
pub fn partition_from_json(p: &Value, lost: &mut Vec<String>) -> PowerBiPartition {
    let source = p.get("source").cloned().unwrap_or_default();
    let kind = source
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("m")
        .to_string();
    // What the engine reports about a loaded partition isn't part of its definition.
    let mut properties = from_json(
        p,
        &[
            "name",
            "description",
            "source",
            "state",
            "modifiedTime",
            "refreshedTime",
        ],
        0,
        lost,
    );
    let m = kind.eq_ignore_ascii_case("m");
    if !m {
        let mut s = String::new();
        if kind.eq_ignore_ascii_case("calculated") {
            s.push_str("source =");
            block(
                &mut s,
                &source.get("expression").and_then(text).unwrap_or_default(),
                2,
            );
        } else {
            s.push_str("source\n");
            s.push_str(&from_json(&source, &["type"], 1, lost));
        }
        let at = properties
            .find("annotation ")
            .filter(|&i| i == 0 || properties[..i].ends_with('\n'))
            .unwrap_or(properties.len());
        if at > 0 && !properties[..at].ends_with('\n') {
            s.insert(0, '\n');
        }
        properties.insert_str(at, &s);
        properties.truncate(properties.trim_end_matches('\n').len());
    }
    PowerBiPartition {
        name: p
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        m: if m {
            source
                .get("expression")
                .or(source.get("query"))
                .and_then(text)
                .unwrap_or_default()
        } else {
            String::new()
        },
        kind,
        description: p.get("description").and_then(text),
        properties,
    }
}
