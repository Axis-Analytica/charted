//! `pbix-spike FILE…`: what can be read from a `.pbix` or `.pbit` without
//! Microsoft's engine, run through charted's own Power BI importers.
//!
//! A prototype for docs/pbix-spike.md. It reads; it never writes a `.pbix`.

mod abf;
mod container;
mod mashup;
mod tom;

use container::{Kind, Package};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dump = args.iter().any(|a| a == "--tmsl");
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if files.is_empty() {
        eprintln!("usage: pbix-spike [--tmsl] FILE.pbix|FILE.pbit …");
        std::process::exit(2);
    }
    for f in files {
        println!("== {f}");
        if let Err(e) = inspect(Path::new(f), dump) {
            println!("   failed: {e}");
        }
    }
}

fn inspect(path: &Path, dump: bool) -> Result<(), String> {
    let pkg = match Package::open(path)? {
        Ok(p) => p,
        Err(Kind::Protected) => {
            println!(
                "   protected: an OLE compound file, as a sensitivity label makes. Not readable."
            );
            return Ok(());
        }
        Err(_) => return Err("not a zip, so not a Power BI file".into()),
    };
    let kind = pkg.kind();
    println!(
        "   kind: {kind:?}, format version {}",
        pkg.utf16("Version").unwrap_or_default()
    );
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    // --- The model -----------------------------------------------------------------
    let mut m_text = None;
    if let Some(b) = pkg.parts.get("DataMashup") {
        let m = mashup::read(b)?;
        let names = mashup::query_names(&m.m);
        println!(
            "   DataMashup: {} bytes of M, {} queries{}",
            m.m.len(),
            names.len(),
            if m.bindings_are_dpapi {
                "; permission bindings are a DPAPI blob (not read)"
            } else {
                ""
            }
        );
        m_text = Some(m.m);
    }
    let tmsl: Option<Value> = match kind {
        Kind::Pbit => {
            let text = pkg.utf16("DataModelSchema").unwrap_or_default();
            Some(serde_json::from_str(&text).map_err(|e| format!("DataModelSchema: {e}"))?)
        }
        Kind::Pbix => {
            let backup = abf::read(&pkg.parts["DataModel"])?;
            let mut by_ext: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
            for f in &backup.files {
                let ext = f.path.rsplit('.').next().unwrap_or("");
                let e = by_ext.entry(ext).or_default();
                e.0 += 1;
                e.1 += f.size;
            }
            println!(
                "   DataModel: {} bytes, {}, {} bytes unpacked, {} files: {}",
                pkg.parts["DataModel"].len(),
                backup.compression,
                backup.data.len(),
                backup.files.len(),
                by_ext
                    .iter()
                    .map(|(k, (n, s))| format!("{n} .{k} ({s} B)"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let db = backup
                .file("metadata.sqlitedb")
                .ok_or("the backup has no metadata.sqlitedb (an older, XML-based model)")?;
            let tom = tom::Tom::open(db)?;
            let mut tmsl = tom.tmsl(&name);
            if let Some(m) = &m_text {
                adopt_mashup(&mut tmsl, m);
            }
            Some(tmsl)
        }
        _ => None,
    };
    let Some(tmsl) = tmsl else {
        println!("   no model inside: a report connected to a model elsewhere");
        return Ok(());
    };
    if dump {
        println!("{}", serde_json::to_string_pretty(&tmsl).unwrap());
    }
    let count = |k: &str| -> usize {
        tmsl["model"]["tables"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| t[k].as_array().map_or(0, Vec::len))
            .sum()
    };
    let partition_kinds = tmsl["model"]["tables"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|t| t["partitions"].as_array().into_iter().flatten())
        .fold(BTreeMap::<String, usize>::new(), |mut m, p| {
            let mode = p["mode"].as_str().unwrap_or("default");
            *m.entry(format!(
                "{}/{mode}",
                p["source"]["type"].as_str().unwrap_or("?")
            ))
            .or_default() += 1;
            m
        });
    println!(
        "   model as TMSL: {} tables, {} columns, {} measures, {} hierarchies, {} relationships, {} roles, {} shared expressions; partitions {partition_kinds:?}",
        tmsl["model"]["tables"].as_array().map_or(0, Vec::len),
        count("columns"),
        count("measures"),
        count("hierarchies"),
        tmsl["model"]["relationships"]
            .as_array()
            .map_or(0, Vec::len),
        tmsl["model"]["roles"].as_array().map_or(0, Vec::len),
        tmsl["model"]["expressions"].as_array().map_or(0, Vec::len),
    );

    // --- Through charted's importer --------------------------------------------------
    let imported = charted_tmdl::read::from_bim(&tmsl.to_string(), &name)?;
    let mut model = imported.model;
    let mut skipped = imported.skipped;
    let loadable = imported
        .queries
        .iter()
        .map(|q| format!("{:?}", q.source))
        .map(|s| s.split([' ', '{', '(']).next().unwrap_or("").to_string())
        .fold(BTreeMap::<String, usize>::new(), |mut m, k| {
            *m.entry(k).or_default() += 1;
            m
        });
    println!(
        "   charted model: {} tables, {} measures, {} relationships, {} roles; queries by source {loadable:?}",
        model.tables.len(),
        model.tables.iter().map(|t| t.measures.len()).sum::<usize>(),
        model.relationships.len(),
        model.roles.len(),
    );
    let model_skips = skipped.len();

    // --- The report ------------------------------------------------------------------
    let (report, format, total) = if let Some(files) = pkg.pbir_files() {
        let total = files.keys().filter(|k| k.ends_with("/visual.json")).count();
        (
            charted_tmdl::pbir::read_pbir(&model, &files, &mut skipped)?,
            "PBIR",
            total,
        )
    } else if let Some(layout) = pkg.utf16("Report/Layout") {
        let v: Value = serde_json::from_str(&layout).map_err(|e| format!("Report/Layout: {e}"))?;
        let total = v["sections"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| s["visualContainers"].as_array().map_or(0, Vec::len))
            .sum();
        (
            charted_tmdl::pbir::read_legacy(&model, &layout, &mut skipped)?,
            "legacy layout (UTF-16LE JSON)",
            total,
        )
    } else {
        return Err("no report inside".into());
    };
    model.report = report;
    let visuals: Vec<_> = model.report.pages.iter().flat_map(|p| &p.visuals).collect();
    let with_fields = visuals
        .iter()
        .filter(|v| v.roles.values().any(|r| !r.is_empty()))
        .count();
    let fields: usize = visuals
        .iter()
        .map(|v| v.roles.values().map(Vec::len).sum::<usize>())
        .sum();
    let types = visuals
        .iter()
        .fold(BTreeMap::<&str, usize>::new(), |mut m, v| {
            *m.entry(v.visual_type.as_str()).or_default() += 1;
            m
        });
    println!(
        "   report ({format}): {} pages, {} of {total} visuals imported, {with_fields} with fields ({fields} field bindings), {} report filters, {} page filters, theme {}",
        model.report.pages.len(),
        visuals.len(),
        model.report.filters.len(),
        model
            .report
            .pages
            .iter()
            .map(|p| p.settings.filters.len())
            .sum::<usize>(),
        if model.report.theme.is_some() {
            "yes"
        } else {
            "no"
        },
    );
    println!("   visual types: {types:?}");
    let mut reasons = BTreeMap::<String, usize>::new();
    for s in &skipped[model_skips..] {
        *reasons
            .entry(format!("{}: {}", s.kind, s.reason))
            .or_default() += 1;
    }
    let mut model_reasons = BTreeMap::<String, usize>::new();
    for s in &skipped[..model_skips] {
        *model_reasons
            .entry(format!("{}: {}", s.kind, s.reason))
            .or_default() += 1;
    }
    println!("   not imported from the model: {model_reasons:#?}");
    println!("   not imported from the report: {reasons:#?}");

    // --- The other parts -------------------------------------------------------------
    let custom: std::collections::BTreeSet<&str> = pkg
        .parts
        .keys()
        .filter_map(|k| k.strip_prefix("Report/CustomVisuals/")?.split('/').next())
        .collect();
    let resources = pkg
        .parts
        .keys()
        .filter(|k| k.contains("/StaticResources/"))
        .count();
    let bindings = pkg.parts.get("SecurityBindings");
    println!(
        "   other parts: {} custom visuals {custom:?}, {resources} static resources, SecurityBindings {}",
        custom.len(),
        match bindings {
            Some(b) if b.starts_with(&container::DPAPI) =>
                format!("{} bytes, a DPAPI blob (not read)", b.len()),
            Some(b) => format!("{} bytes, unknown", b.len()),
            None => "absent".into(),
        }
    );
    Ok(())
}

/// Older files keep the M in `DataMashup`, and the model's partitions only point at
/// it. Give each such table its query from the section document as an M partition.
fn adopt_mashup(tmsl: &mut Value, m: &str) {
    let names = mashup::query_names(m);
    let mut expressions = Vec::new();
    let bodies: BTreeMap<&str, &str> = names
        .iter()
        .zip(m.split("\nshared ").skip(1))
        .filter_map(|(n, chunk)| {
            let body = chunk.split_once('=')?.1.trim();
            Some((n.as_str(), body.strip_suffix(';').unwrap_or(body)))
        })
        .collect();
    let Some(tables) = tmsl["model"]["tables"].as_array_mut() else {
        return;
    };
    let mut used = Vec::new();
    for t in tables {
        let Some(name) = t["name"].as_str().map(str::to_string) else {
            continue;
        };
        let Some(body) = bodies.get(name.as_str()) else {
            continue;
        };
        for p in t["partitions"].as_array_mut().into_iter().flatten() {
            if p["source"]["type"] == "query" {
                p["source"] = serde_json::json!({ "type": "m", "expression": body });
                used.push(name.clone());
            }
        }
    }
    for (n, body) in &bodies {
        if !used.iter().any(|u| u == n) {
            expressions.push(serde_json::json!({ "name": n, "kind": "m", "expression": body }));
        }
    }
    if !expressions.is_empty() {
        let m = tmsl["model"].as_object_mut().unwrap();
        let e = m
            .entry("expressions")
            .or_insert_with(|| Value::Array(vec![]));
        e.as_array_mut().unwrap().extend(expressions);
    }
}
