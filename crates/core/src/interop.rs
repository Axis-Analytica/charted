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
///
/// Over an earlier export, what only that one had goes ([`leftovers`]).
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
    let mut files = charted_tmdl::pbip_in(
        name,
        &project.model,
        &project.queries,
        &folder,
        options.theme.as_ref(),
        seen,
    );
    let earlier = earlier_record(dir);
    let stale = leftovers(project, dir, &files, &data, &earlier)?;
    files.push(record(dir, &files, &data, &earlier)?);
    let there = dir.exists();
    let entries = || std::fs::read_dir(dir).into_iter().flatten().flatten();
    let fresh = entries().next().is_none();
    let written = write_export(dir, &files, &data, &stale, fresh, disk);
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

/// What an export writes down of itself in its folder, so that the next one there can tell
/// its files from anybody else's: where each is, and a mark of what was in it.
const RECORD: &str = ".charted-export.json";

#[derive(Default, Serialize, Deserialize)]
struct Record {
    files: std::collections::BTreeMap<String, String>,
}

/// A mark that changes with the contents (FNV-1a, and how long they are).
fn mark(from: &mut dyn std::io::Read) -> std::io::Result<String> {
    let (mut hash, mut len) = (0xcbf2_9ce4_8422_2325_u64, 0);
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(format!("{hash:016x}-{len}"));
        }
        len += n as u64;
        for b in &buf[..n] {
            hash = (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

fn mark_of(path: &Path) -> std::io::Result<String> {
    mark(&mut std::fs::File::open(path)?)
}

/// A file's place in the export as the record has it, on every system.
fn place_in(dir: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(dir).unwrap_or(path);
    let parts: Vec<_> = (rel.components())
        .map(|c| c.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}

fn earlier_record(dir: &Path) -> Record {
    std::fs::read(dir.join(RECORD))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// The record of this export. Data that was there before, with the same in it, isn't a copy
/// charted made: it can be the original (the project's own folder, or the one its data came
/// from), and a later export must not take it away.
fn record(
    dir: &Path,
    files: &[charted_tmdl::File],
    data: &[(PathBuf, PathBuf)],
    earlier: &Record,
) -> Result<charted_tmdl::File, ProjectError> {
    let mut r = Record::default();
    for f in files {
        let mark = mark(&mut &*charted_tmdl::file_bytes(f)).map_err(io(Path::new(&f.0)))?;
        r.files.insert(f.0.clone(), mark);
    }
    for (from, to) in data {
        let place = place_in(dir, to);
        if earlier.files.contains_key(&place) || !same_contents(from, to) {
            r.files.insert(place, mark_of(from).map_err(io(from))?);
        }
    }
    let text = serde_json::to_string_pretty(&r).expect("a record serialises");
    Ok((RECORD.into(), text))
}

/// What an earlier export left in `dir` that this one doesn't have. Left there, a visual that
/// was deleted would come back, since Power BI and charted read every file of a report, and
/// data would go along that was to be left out. Only what an export wrote, as it wrote it, is
/// taken away. Where anything else would be read or shared with this export, it is refused.
fn leftovers(
    project: &Project,
    dir: &Path,
    files: &[charted_tmdl::File],
    data: &[(PathBuf, PathBuf)],
    earlier: &Record,
) -> Result<Vec<PathBuf>, ProjectError> {
    // As file systems that ignore case see it: a file renamed in its capitals is the same.
    let key = |place: &str| place.to_lowercase();
    let ours: std::collections::HashSet<String> = (files.iter().map(|f| key(&f.0)))
        .chain(data.iter().map(|(_, to)| key(&place_in(dir, to))))
        .collect();
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    let own = real(dir).is_some() && real(dir) == real(&project.dir);
    let mut stale = Vec::new();
    let mut others = Vec::new();
    for (place, was) in &earlier.files {
        let inside =
            (Path::new(place).components()).all(|c| matches!(c, std::path::Component::Normal(_)));
        let path = dir.join(place);
        if !inside || ours.contains(&key(place)) || !path.is_file() || linked(dir, &path) {
            continue;
        }
        // The folder the project is in: nothing in it but the export's own folders goes.
        let first = place.split('/').next().unwrap_or_default();
        if own && !(first.ends_with(".Report") || first.ends_with(".SemanticModel")) {
            continue;
        }
        match mark_of(&path) {
            Ok(now) if now == *was => stale.push(path),
            _ => others.push(place.clone()),
        }
    }
    // What Power BI would read with this export: all of the report's and the model's files.
    let name = charted_tmdl::project_file_name(&project.manifest.name);
    let mut folders: Vec<PathBuf> = ["Report", "SemanticModel"]
        .map(|kind| dir.join(format!("{name}.{kind}")).join("definition"))
        .into();
    while let Some(d) = folders.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let (path, kind) = (e.path(), e.file_type());
            let place = place_in(dir, &path);
            if kind.as_ref().is_ok_and(|k| k.is_dir()) {
                folders.push(path);
            } else if !ours.contains(&key(&place)) && !stale.contains(&path) && !hidden(&path) {
                others.push(place);
            }
        }
    }
    // Data the project reads that no record has as a copy: of an export from before there
    // were records, or somebody's own.
    let copies = if own {
        vec![]
    } else {
        data_files(project, dir)?
    };
    for (_, to) in copies {
        let place = place_in(dir, &to);
        if !ours.contains(&key(&place)) && !stale.contains(&to) && to.is_file() {
            others.push(place);
        }
    }
    others.sort();
    others.dedup();
    let Some(first) = others.first() else {
        return Ok(stale);
    };
    Err(ProjectError::NotExported {
        why: format!(
            "{} has files of another export that this one doesn't have, and charted can't tell \
             that nobody changed them: {first}{}",
            dir.display(),
            match others.len() {
                1 => String::new(),
                n => format!(" and {} more", n - 1),
            }
        ),
        left: "Export to a new folder, or delete the earlier export first. Nothing was changed."
            .into(),
        code: "project",
        path: dir.to_path_buf(),
    })
}

/// Files the system puts in folders (`.DS_Store`), which nothing reads.
fn hidden(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with('.') || name.eq_ignore_ascii_case("desktop.ini")
}

/// Whether the way to a file in the export goes over a link, to somewhere else.
fn linked(dir: &Path, path: &Path) -> bool {
    (path.ancestors())
        .take_while(|p| *p != dir)
        .any(Path::is_symlink)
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
    stale: &[PathBuf],
    fresh: bool,
    disk: &dyn Disk,
) -> Result<(), Failed> {
    // What changes. An export over an earlier one leaves the rest as it is.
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
    if texts.is_empty() && copies.is_empty() && stale.is_empty() {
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
    if !stale.is_empty() {
        for p in stale {
            disk.remove(p).map_err(failed(p))?;
        }
        disk.flush(&[], &atomic::folders(stale))
            .map_err(failed(dir))?;
        // Power BI takes a visual's folder for a visual. Only an empty one can go.
        for p in stale {
            for d in (p.ancestors().skip(1)).take_while(|d| *d != dir && d.starts_with(dir)) {
                if std::fs::remove_dir(d).is_err() {
                    break;
                }
            }
        }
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
