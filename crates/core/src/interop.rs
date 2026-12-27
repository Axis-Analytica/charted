//! Exports (Power BI project, Apache Ossie) and imports (Ossie), with a readable diff
//! between two models so a round trip can be checked.

use charted_compiler::steps::Query;
use charted_model::{Model, Table};
pub use charted_tmdl::pbir::{ExportLevel, ExportNote};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ts_rs::TS;

use crate::atomic;
use crate::project::{Project, ProjectError};
use crate::saving::{Disk, Real};

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> ProjectError + '_ {
    move |source| ProjectError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Measures with a generated OSSIE_SQL_2026 translation next to their DAX.
pub fn generated_dialects(model: &Model) -> charted_ossie::GeneratedDialects {
    let mut generated = charted_ossie::GeneratedDialects::new();
    for m in model.tables.iter().flat_map(|t| &t.measures) {
        if let Some(sql) = charted_compiler::ossie::measure_sql(model, &m.id) {
            generated.insert(
                m.id.clone(),
                vec![(charted_ossie::OSSIE_SQL.to_string(), sql)],
            );
        }
    }
    generated
}

/// Writes a Power BI project (PBIP with TMDL) into `dir`; returns the .pbip path. `seen` is
/// what the data says of how the report is drawn ([`crate::shown::seen`]).
///
/// The files Power BI opens come last, once the disk has the others: an export that was
/// stopped, by a full disk or a power cut, has none and can't be taken for a whole one.
pub fn export_pbip(
    project: &Project,
    dir: &Path,
    options: &PbipOptions,
    seen: &charted_tmdl::pbir::Seen,
) -> Result<PathBuf, ProjectError> {
    export_to(project, dir, options, seen, &Real)
}

pub(crate) fn export_to(
    project: &Project,
    dir: &Path,
    options: &PbipOptions,
    seen: &charted_tmdl::pbir::Seen,
    disk: &dyn Disk,
) -> Result<PathBuf, ProjectError> {
    let name = &project.manifest.name;
    let folder = match (&options.source_folder, options.with_data) {
        (Some(f), _) if !f.trim().is_empty() => f.trim().to_string(),
        (_, true) => dir.display().to_string(),
        _ => project.dir_str(),
    };
    let data = match options.with_data {
        true => data_files(project, dir)?,
        false => Vec::new(),
    };
    let files = charted_tmdl::pbip_in(
        name,
        &project.model,
        &project.queries,
        &folder,
        options.theme.as_ref(),
        seen,
    );
    let there = dir.exists();
    let entries = || std::fs::read_dir(dir).into_iter().flatten().flatten();
    let fresh = entries().next().is_none();
    let written = write_export(dir, &files, &data, fresh, disk);
    if let Err((path, e)) = written {
        let left = if fresh {
            // All of it is ours.
            for e in entries() {
                let p = e.path();
                let _ = match p.is_dir() {
                    true => disk.remove_dir(&p),
                    false => disk.remove(&p),
                };
            }
            if !there && dir.exists() {
                let _ = disk.remove_dir(dir);
            }
            "Nothing of it was kept.".to_string()
        } else {
            format!(
                "What is in {} now isn't a complete export. Export again once that is solved.",
                dir.display()
            )
        };
        return Err(ProjectError::NotExported {
            why: format!(
                "{}. {}",
                atomic::explain(&path, &e),
                atomic::remedy(&path, &e)
            ),
            left,
            // What an earlier export's folder is now needs saying too.
            code: if fresh {
                atomic::trouble(&path, &e)
            } else {
                "project"
            },
            path,
        });
    }
    Ok(dir.join(format!("{}.pbip", charted_tmdl::project_file_name(name))))
}

/// What Power BI opens: the project, or its report or model alone.
fn is_opened(path: &str) -> bool {
    path.ends_with(".pbip")
        || path.ends_with("definition.pbir")
        || path.ends_with("definition.pbism")
}

fn same_contents(a: &Path, b: &Path) -> bool {
    use std::io::Read;
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    if size(a).is_none() || size(a) != size(b) {
        return false;
    }
    let (Ok(mut a), Ok(mut b)) = (std::fs::File::open(a), std::fs::File::open(b)) else {
        return false;
    };
    let mut of = [vec![0; 1 << 16], vec![0; 1 << 16]];
    loop {
        let [x, y] = &mut of;
        let Ok(n) = a.read(x) else { return false };
        if n == 0 {
            return true;
        }
        if b.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] {
            return false;
        }
    }
}

type Failed = (PathBuf, std::io::Error);

fn write_export(
    dir: &Path,
    files: &[charted_tmdl::File],
    data: &[(PathBuf, PathBuf)],
    fresh: bool,
    disk: &dyn Disk,
) -> Result<(), Failed> {
    // What changes. An export over an earlier one leaves the rest alone.
    let changes = std::sync::Mutex::new((Vec::new(), Vec::new()));
    if !fresh {
        let lock = || changes.lock().unwrap_or_else(|p| p.into_inner());
        let _ = atomic::each(files, |f| {
            let there = std::fs::read(dir.join(&f.0)).ok();
            if there.as_deref() != Some(&*charted_tmdl::file_bytes(f)) {
                lock().0.push(f);
            }
            Ok::<(), ()>(())
        });
        let _ = atomic::each(data, |d| {
            if !same_contents(&d.0, &d.1) {
                lock().1.push(d);
            }
            Ok::<(), ()>(())
        });
    }
    let (texts, copies) = match fresh {
        true => (files.iter().collect(), data.iter().collect()),
        false => changes.into_inner().unwrap_or_else(|p| p.into_inner()),
    };
    if texts.is_empty() && copies.is_empty() {
        return Ok(());
    }
    let failed = |p: &Path| {
        let p = p.to_path_buf();
        move |e| (p, e)
    };
    let mut opened: Vec<PathBuf> = (files.iter())
        .filter(|f| is_opened(&f.0))
        .map(|f| dir.join(&f.0))
        .collect();
    opened.sort_by_key(|p| p.extension().is_some_and(|e| e == "pbip"));
    // Power BI could open the earlier export while it is half this one.
    let earlier: Vec<PathBuf> = opened.iter().filter(|p| p.exists()).cloned().collect();
    if !earlier.is_empty() {
        for p in earlier.iter().rev() {
            disk.remove(p).map_err(failed(p))?;
        }
        disk.flush(&[], &atomic::folders(&earlier))
            .map_err(failed(dir))?;
    }
    let later = |p: &Path| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        p.with_file_name(format!(".{name}.tmp"))
    };
    let texts: Vec<&charted_tmdl::File> = (texts.into_iter())
        .filter(|f| !is_opened(&f.0))
        .chain(files.iter().filter(|f| is_opened(&f.0)))
        .collect();
    let place = |f: &charted_tmdl::File| {
        let p = dir.join(&f.0);
        if is_opened(&f.0) { later(&p) } else { p }
    };
    let done = atomic::each(&texts, |f| {
        let p = place(f);
        disk.write(&p, &charted_tmdl::file_bytes(f))
            .map_err(failed(&p))
    })
    .and_then(|()| {
        atomic::each(&copies, |(from, to)| {
            disk.copy(from, to).map_err(failed(to))
        })
    })
    .and_then(|()| {
        let all: Vec<PathBuf> = (texts.iter().map(|f| place(f)))
            .chain(copies.iter().map(|(_, to)| to.clone()))
            .collect();
        disk.flush(&all, &folders_within(dir, &all))
            .map_err(failed(dir))
    })
    .and_then(|()| {
        for p in &opened {
            disk.rename(&later(p), p).map_err(failed(p))?;
        }
        disk.flush(&[], &atomic::folders(&opened))
            .map_err(failed(dir))
    });
    if done.is_err() {
        for p in &opened {
            let _ = disk.remove(&later(p));
        }
    }
    done
}

/// The folders the files are in, and those above them up to `dir`'s own.
fn folders_within(dir: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = (atomic::folders(files).iter())
        .flat_map(|d| d.ancestors().take_while(|d| d.starts_with(dir)))
        .map(Path::to_path_buf)
        .chain(dir.parent().map(Path::to_path_buf))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// How a Power BI project is exported.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PbipOptions {
    /// The folder Power BI reads the data files from (its `SourceFolder` parameter),
    /// such as where they'll be on a Windows computer. By default the export's folder
    /// when the data is copied, else the project's.
    #[serde(default)]
    pub source_folder: Option<String>,
    /// Copies the data files the queries read from the project folder into the
    /// export, so the export is complete on its own.
    #[serde(default)]
    pub with_data: bool,
    /// The theme the app draws a report without one in, so that Power BI shows it in the
    /// same colours. The report itself keeps none.
    #[serde(default)]
    #[ts(optional)]
    pub theme: Option<charted_model::ReportTheme>,
}

/// What Power BI will show differently, leave out or refuse of a project, before it is
/// exported. `themed` says whether the app's theme goes along ([`PbipOptions::theme`]).
pub fn export_report(model: &Model, queries: &[Query], themed: bool) -> Vec<ExportNote> {
    let made_up = crate::madeup::tables(model, queries);
    let names = (made_up.iter())
        .filter_map(|t| Some(model.table(&t.table)?.name.clone()))
        .collect();
    charted_tmdl::pbir::check(model, names, themed)
}

/// The files the queries read from inside the project folder, with the same places under
/// `dir` to copy them to.
fn data_files(project: &Project, dir: &Path) -> Result<Vec<(PathBuf, PathBuf)>, ProjectError> {
    let mut out = Vec::new();
    for q in &project.queries {
        let path = q.source.path();
        if !q.source.is_file()
            || path.is_empty()
            || charted_compiler::steps::is_absolute_path(&path)
            // "../x" is outside the project, and would be copied outside the export.
            || Path::new(&path)
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        {
            continue;
        }
        let from = project.dir.join(&path);
        let to = dir.join(&path);
        if from.is_dir() {
            for e in std::fs::read_dir(&from).map_err(io(&from))?.flatten() {
                if e.path().is_file() {
                    out.push((e.path(), to.join(e.file_name())));
                }
            }
        } else if from.is_file() {
            out.push((from, to));
        }
    }
    // Two queries can read one file.
    out.sort();
    out.dedup();
    Ok(out)
}

/// Writes the model as a standalone Apache Ossie document.
pub fn export_ossie(model: &Model, file: &Path) -> Result<(), ProjectError> {
    let text = charted_ossie::write_string(model, &generated_dialects(model));
    atomic::write(file, text.as_bytes()).map_err(io(file))
}

/// Reads an Ossie document as a model, with any import warnings.
pub fn read_ossie(file: &Path) -> Result<(Model, Vec<String>), ProjectError> {
    let text = std::fs::read_to_string(file).map_err(io(file))?;
    let (model, warnings) = charted_ossie::read_str(&text).map_err(|e| ProjectError::Invalid {
        path: file.to_path_buf(),
        message: e.to_string(),
    })?;
    Ok((
        model,
        warnings
            .into_iter()
            .map(|w| format!("{}: {}", w.scope, w.message))
            .collect(),
    ))
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ModelDiff {
    /// One line per difference, e.g. "Sales: measure Margin % added".
    pub differences: Vec<String>,
    pub warnings: Vec<String>,
}

fn json<T: Serialize>(v: &T) -> serde_json::Value {
    serde_json::to_value(v).unwrap_or_default()
}

/// Property names that differ between two serialised objects.
fn changed_props(a: &serde_json::Value, b: &serde_json::Value, skip: &[&str]) -> Vec<String> {
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else {
        return if a == b { vec![] } else { vec!["value".into()] };
    };
    let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| !skip.contains(&k.as_str()) && a.get(*k) != b.get(*k))
        .cloned()
        .collect()
}

fn diff_table(out: &mut Vec<String>, a: &Table, b: &Table) {
    let mut changed = changed_props(&json(a), &json(b), &["columns", "measures", "hierarchies"]);
    // A calculated table's definition reads as its expression.
    for p in changed.iter_mut().filter(|p| *p == "calculated") {
        *p = match (&a.calculated, &b.calculated) {
            (Some(_), Some(_)) => "expression".into(),
            _ => "calculated table".into(),
        };
    }
    if !changed.is_empty() {
        out.push(format!("{}: {} changed", a.name, changed.join(", ")));
    }
    for c in &a.columns {
        match b.column(&c.id) {
            None => out.push(format!("{}: column {} removed", a.name, c.name)),
            Some(o) => {
                let ch = changed_props(&json(c), &json(o), &[]);
                if !ch.is_empty() {
                    out.push(format!(
                        "{}: column {} — {} changed",
                        a.name,
                        c.name,
                        ch.join(", ")
                    ));
                }
            }
        }
    }
    for c in &b.columns {
        if a.column(&c.id).is_none() {
            out.push(format!("{}: column {} added", a.name, c.name));
        }
    }
    for m in &a.measures {
        match b.measures.iter().find(|x| x.id == m.id) {
            None => out.push(format!("{}: measure {} removed", a.name, m.name)),
            Some(o) => {
                let ch = changed_props(&json(m), &json(o), &[]);
                if !ch.is_empty() {
                    out.push(format!(
                        "{}: measure {} — {} changed",
                        a.name,
                        m.name,
                        ch.join(", ")
                    ));
                }
            }
        }
    }
    for m in &b.measures {
        if !a.measures.iter().any(|x| x.id == m.id) {
            out.push(format!("{}: measure {} added", a.name, m.name));
        }
    }
    for h in &a.hierarchies {
        match b.hierarchy(&h.id) {
            None => out.push(format!("{}: hierarchy {} removed", a.name, h.name)),
            Some(o) => {
                let ch = changed_props(&json(h), &json(o), &[]);
                if !ch.is_empty() {
                    out.push(format!(
                        "{}: hierarchy {} — {} changed",
                        a.name,
                        h.name,
                        ch.join(", ")
                    ));
                }
            }
        }
    }
    for h in &b.hierarchies {
        if a.hierarchy(&h.id).is_none() {
            out.push(format!("{}: hierarchy {} added", a.name, h.name));
        }
    }
}

/// Differences in the semantic model from `a` to `b` (the report is not compared).
pub fn diff(a: &Model, b: &Model) -> Vec<String> {
    let mut out = Vec::new();
    let top = changed_props(
        &json(a),
        &json(b),
        &["tables", "relationships", "roles", "report"],
    );
    if !top.is_empty() {
        out.push(format!("model: {} changed", top.join(", ")));
    }
    for t in &a.tables {
        match b.table(&t.id) {
            None => out.push(format!("table {} removed", t.name)),
            Some(o) => diff_table(&mut out, t, o),
        }
    }
    for t in &b.tables {
        if a.table(&t.id).is_none() {
            out.push(format!("table {} added", t.name));
        }
    }
    let rel_name = |m: &Model, r: &charted_model::Relationship| {
        let col = |t: &str, c: &str| {
            m.table(t)
                .map(|t| {
                    format!(
                        "{}[{}]",
                        t.name,
                        t.column(c).map(|c| c.name.as_str()).unwrap_or("?")
                    )
                })
                .unwrap_or_default()
        };
        format!(
            "{} → {}",
            col(&r.from_table, &r.from_column),
            col(&r.to_table, &r.to_column)
        )
    };
    for r in &a.relationships {
        match b.relationship(&r.id) {
            None => out.push(format!("relationship {} removed", rel_name(a, r))),
            Some(o) => {
                let ch = changed_props(&json(r), &json(o), &[]);
                if !ch.is_empty() {
                    out.push(format!(
                        "relationship {} — {} changed",
                        rel_name(a, r),
                        ch.join(", ")
                    ));
                }
            }
        }
    }
    for r in &b.relationships {
        if a.relationship(&r.id).is_none() {
            out.push(format!("relationship {} added", rel_name(b, r)));
        }
    }
    for r in &a.roles {
        match b.role(&r.id) {
            None => out.push(format!("role {} removed", r.name)),
            Some(o) => {
                let ch = changed_props(&json(r), &json(o), &[]);
                if !ch.is_empty() {
                    out.push(format!("role {} — {} changed", r.name, ch.join(", ")));
                }
            }
        }
    }
    for r in &b.roles {
        if a.role(&r.id).is_none() {
            out.push(format!("role {} added", r.name));
        }
    }
    out
}

/// What importing `file` into a project would change.
pub fn import_diff(current: &Model, file: &Path) -> Result<(Model, ModelDiff), ProjectError> {
    let (mut model, warnings) = read_ossie(file)?;
    // The report is not part of an Ossie document: keep the project's.
    model.report = current.report.clone();
    let differences = diff(current, &model);
    Ok((
        model,
        ModelDiff {
            differences,
            warnings,
        },
    ))
}
