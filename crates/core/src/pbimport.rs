//! Imports from Power BI as a new charted project: a project (a `.pbip` and its semantic
//! model in TMDL, or a `model.bim`), or Power BI Desktop's own file (`.pbix`, or a
//! `.pbit` template). The model, its queries, the report, and the data from the queries'
//! files come across. What doesn't is listed in the import report.
//!
//! Both are read into a [`Content`] first, and one path makes the project from that.

use charted_compiler::steps::Source;
use charted_engine::Database;
use charted_model::{ColumnKind, Model};
use charted_tmdl::read::{Imported, SkipCode, Skipped};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use ts_rs::TS;

use crate::project::new_project;
use crate::session::CoreError;

/// What an import brought across, and what it didn't.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportReport {
    /// The Power BI file imported.
    pub source: String,
    pub tables: usize,
    pub measures: usize,
    pub relationships: usize,
    pub pages: usize,
    pub visuals: usize,
    /// Tables whose data loaded.
    pub loaded: usize,
    pub skipped: Vec<Skipped>,
    /// Things done along the way, e.g. a data file found next to the project.
    pub notes: Vec<String>,
}

fn invalid(m: impl Into<String>) -> CoreError {
    CoreError::Invalid(m.into())
}

/// The most one text file of a Power BI project may hold, the most all of them may
/// hold together, and how many are read.
const MAX_FILE: u64 = 128 << 20;
const MAX_TREE: u64 = 512 << 20;
const MAX_FILES: usize = 20_000;

/// A text file of a Power BI project: a regular file, no larger than `MAX_FILE`.
fn read_text(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Err(std::io::Error::other("it isn't a file"));
    }
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > MAX_FILE {
        return Err(std::io::Error::other("it's larger than 128 MB"));
    }
    Ok(text)
}

/// Most bytes of pictures read from one project.
const MAX_IMAGES: u64 = 64 << 20;

/// A picture among a report's resources, as the data URL a report keeps it as. None for a
/// file that isn't one charted draws, or is too large.
fn read_image(p: &Path, left: u64) -> Option<String> {
    use charted_tmdl::images::{MAX_IMAGE, data_url};
    use std::io::Read;
    let file = std::fs::File::open(p).ok()?;
    let limit = (MAX_IMAGE as u64).min(left);
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit)
        .then(|| data_url(&bytes))
        .flatten()
}

/// Every file under `root/sub`, by path relative to `root`: text files, and pictures as
/// data URLs. Links
/// that lead out of `root` aren't followed, nor is a folder read twice, and files too
/// large to read are listed in `skipped`.
fn read_tree(root: &Path, sub: &str, skipped: &mut Vec<Skipped>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(real_root) = root.canonicalize() else {
        return out;
    };
    let mut stack = vec![root.join(sub)];
    let mut seen = std::collections::HashSet::new();
    let mut total = 0;
    let mut images = MAX_IMAGES;
    while let Some(d) = stack.pop() {
        match d.canonicalize() {
            Ok(real) if real.starts_with(&real_root) && seen.insert(real.clone()) => {}
            _ => continue,
        }
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            let Ok(rel) = p.strip_prefix(root) else {
                continue;
            };
            let rel = rel.to_string_lossy().replace('\\', "/");
            let mut skip = |code: SkipCode, reason: String| {
                skipped.push(Skipped {
                    kind: "file".into(),
                    name: rel.clone(),
                    reason,
                    code,
                })
            };
            if e.file_type().is_ok_and(|t| t.is_symlink())
                && !p.canonicalize().is_ok_and(|r| r.starts_with(&real_root))
            {
                skip(
                    SkipCode::FileOutside,
                    "a link that leads out of the Power BI project; not followed".into(),
                );
            } else if p.is_dir() {
                stack.push(p);
            } else if out.len() >= MAX_FILES || total > MAX_TREE {
                skip(
                    SkipCode::TooManyFiles,
                    "the project has more files than charted reads".into(),
                );
            } else if charted_tmdl::images::is_image_name(&rel) {
                // One that isn't read is told of where a visual shows it.
                if let Some(url) = read_image(&p, images) {
                    images = images.saturating_sub(url.len() as u64);
                    out.insert(rel, url);
                }
            } else {
                match read_text(&p) {
                    Ok(text) => {
                        total += text.len() as u64;
                        out.insert(rel, text);
                    }
                    // Other binary files aren't read.
                    Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {}
                    Err(e) => skip(SkipCode::FileUnreadable, format!("not read: {e}")),
                }
            }
        }
    }
    out
}

/// The parts of a Power BI project: its name, the semantic model's folder or
/// `model.bim`, and the report folder (if any).
struct Parts {
    name: String,
    model: PathBuf,
    report: Option<PathBuf>,
    /// Where data files are looked for when their paths don't exist here.
    near: PathBuf,
}

fn locate(input: &Path) -> Result<Parts, CoreError> {
    let stem = |p: &Path| {
        p.file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
    };
    let ext = |p: &Path| {
        p.extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    // A model.bim on its own.
    if input.is_file() && ext(input) == "bim" {
        let dir = input.parent().unwrap_or(Path::new("."));
        let name = dir
            .file_name()
            .map(|n| stem(Path::new(n)))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Imported".into());
        let name = name.trim_end_matches(".SemanticModel").to_string();
        return Ok(Parts {
            name,
            model: input.to_path_buf(),
            report: None,
            near: dir.to_path_buf(),
        });
    }
    // A .pbip file, or a folder holding one.
    let pbip = if input.is_file() && ext(input) == "pbip" {
        input.to_path_buf()
    } else if input.is_dir() {
        std::fs::read_dir(input)
            .map_err(|e| invalid(format!("couldn't read {}: {e}", input.display())))?
            .flatten()
            .map(|e| e.path())
            .find(|p| ext(p) == "pbip")
            .ok_or_else(|| invalid(format!("{} has no .pbip file", input.display())))?
    } else {
        return Err(invalid(format!(
            "{} isn't a Power BI project (.pbip) or model (.bim)",
            input.display()
        )));
    };
    let dir = pbip.parent().unwrap_or(Path::new(".")).to_path_buf();
    let name = stem(&pbip);
    // The report the .pbip names, and the semantic model that report uses.
    let artifacts: serde_json::Value = read_text(&pbip)
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    // Power BI's paths between a project's parts are relative. An absolute one could
    // name anything on this computer, or a server.
    let relative = |p: &str| {
        if charted_compiler::steps::is_absolute_path(p) || Path::new(p).has_root() {
            Err(invalid(format!(
                "{} names a part of the project by an absolute path ({p}), which charted doesn't follow",
                pbip.display()
            )))
        } else {
            Ok(p.to_string())
        }
    };
    let report = artifacts
        .pointer("/artifacts/0/report/path")
        .and_then(|p| p.as_str())
        .map(relative)
        .transpose()?
        .map(|p| dir.join(p))
        .unwrap_or_else(|| dir.join(format!("{name}.Report")));
    let pbir: serde_json::Value = read_text(&report.join("definition.pbir"))
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    let model = pbir
        .pointer("/datasetReference/byPath/path")
        .and_then(|p| p.as_str())
        .map(relative)
        .transpose()?
        .map(|p| report.join(p))
        .unwrap_or_else(|| dir.join(format!("{name}.SemanticModel")));
    if !model.exists() {
        return Err(invalid(format!(
            "the semantic model of {} isn't there ({}); charted can't import a report connected to a published dataset",
            pbip.display(),
            model.display()
        )));
    }
    Ok(Parts {
        name,
        model,
        report: report.exists().then_some(report),
        near: dir,
    })
}

/// The file a source reads, for sources that read one.
fn source_path(s: &mut Source) -> Option<&mut String> {
    match s {
        Source::Csv { path, .. }
        | Source::Parquet { path }
        | Source::Json { path }
        | Source::Excel { path, .. }
        | Source::Folder { path, .. }
        | Source::Sqlite { path, .. } => Some(path),
        Source::Postgres { .. }
        | Source::Calendar { .. }
        | Source::Reference { .. }
        | Source::Table { .. }
        | Source::PowerQuery { .. } => None,
    }
}

/// A data file that isn't where the query says: the same file found under `near`,
/// trying the path's endings from the longest (`C:/Users/me/Contoso/data/a.csv` →
/// `near/Contoso/data/a.csv`, `near/data/a.csv`, `near/a.csv`).
fn find_near(path: &str, near: &Path) -> Option<PathBuf> {
    // Without ".." or a drive ("C:x"), so the search stays under `near`.
    let drive = |p: &str| p.as_bytes().get(1) == Some(&b':');
    let parts: Vec<&str> = path
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && !p.ends_with(':') && *p != ".." && !drive(p))
        .collect();
    (0..parts.len())
        .map(|i| near.join(parts[i..].join("/")))
        .find(|p| p.exists())
}

/// What there is to import, read into memory.
struct Content {
    name: String,
    /// Where data files are looked for when their paths don't exist here.
    near: PathBuf,
    model: ModelText,
    report: ReportText,
    /// What couldn't be read.
    skipped: Vec<Skipped>,
    /// The tables' data as a `.pbix` holds it. Not read yet: only that it is there is
    /// told in the import report.
    data: Option<charted_pbix::Data>,
    /// A template, which never holds data.
    template: bool,
}

enum ModelText {
    /// The `definition` folder's files.
    Tmdl(BTreeMap<String, String>),
    /// A `model.bim`.
    Bim(String),
}

/// A report, with its folder's files by their path in it (pictures as data URLs).
enum ReportText {
    None,
    Pbir(BTreeMap<String, String>),
    /// The older format's one document.
    Legacy(String, BTreeMap<String, String>),
}

/// Reads a Power BI project.
fn read_project(input: &Path) -> Result<Content, CoreError> {
    let parts = locate(input)?;
    let mut skipped = Vec::new();
    let read = |path: &Path| {
        read_text(path).map_err(|e| invalid(format!("couldn't read {}: {e}", path.display())))
    };
    let model = if parts.model.is_file() {
        ModelText::Bim(read(&parts.model)?)
    } else if parts.model.join("definition").is_dir() {
        ModelText::Tmdl(read_tree(&parts.model.join("definition"), "", &mut skipped))
    } else if parts.model.join("model.bim").is_file() {
        ModelText::Bim(read(&parts.model.join("model.bim"))?)
    } else {
        return Err(invalid(format!(
            "{} has neither a definition folder nor a model.bim",
            parts.model.display()
        )));
    };
    // Only what a report is made of: the folder's name came from the project.
    let report = match &parts.report {
        Some(r) if r.join("definition/report.json").is_file() => {
            let mut files = read_tree(r, "definition", &mut skipped);
            files.extend(read_tree(r, "StaticResources", &mut skipped));
            ReportText::Pbir(files)
        }
        Some(r) if r.join("report.json").is_file() => ReportText::Legacy(
            read(&r.join("report.json"))?,
            read_tree(r, "StaticResources", &mut skipped),
        ),
        _ => ReportText::None,
    };
    Ok(Content {
        name: parts.name,
        near: parts.near,
        model,
        report,
        skipped,
        data: None,
        template: false,
    })
}

/// Reads a `.pbix` or `.pbit`. Its model is unpacked to a temporary file in `work_dir`,
/// which goes away with the content.
fn read_desktop_file(input: &Path, work_dir: &Path) -> Result<Content, CoreError> {
    let file = charted_pbix::open(input, work_dir, &Default::default())
        .map_err(|e| crate::pbix::refusal(input, e))?;
    // Pictures go with the report's other resources, as data URLs.
    let pictures = file
        .images
        .iter()
        .filter_map(|(k, b)| Some((k.clone(), charted_tmdl::images::data_url(b)?)));
    let mut report = match file.report {
        charted_pbix::Report::Pbir(files) => ReportText::Pbir(files),
        charted_pbix::Report::Layout { layout, files } => ReportText::Legacy(layout, files),
        charted_pbix::Report::None => ReportText::None,
    };
    if let ReportText::Pbir(files) | ReportText::Legacy(_, files) = &mut report {
        files.extend(pictures);
    }
    let model = file.model.ok_or(CoreError::PowerBiDesktopFile(
        crate::pbix::DesktopFile::Connected,
    ))?;
    let name = input.file_stem().map(|s| s.to_string_lossy().to_string());
    Ok(Content {
        name: name.unwrap_or_else(|| "Imported".into()),
        near: input.parent().unwrap_or(Path::new(".")).to_path_buf(),
        model: ModelText::Bim(model),
        report,
        skipped: Vec::new(),
        template: file.data.is_none(),
        data: file.data,
    })
}

/// Imports the Power BI project or file at `input` as a new charted project in a new
/// folder under `parent`. Returns the project folder and the import report.
pub fn import(input: &Path, parent: &Path) -> Result<(PathBuf, ImportReport), CoreError> {
    import_for(input, parent, None)
}

/// `import`, remembering in charted's state folder which network locations the user chose
/// by opening a project there (`sources::Network`).
pub fn import_for(
    input: &Path,
    parent: &Path,
    state_dir: Option<&Path>,
) -> Result<(PathBuf, ImportReport), CoreError> {
    let input = &crate::os::canonicalize(input)
        .map_err(|e| invalid(format!("couldn't open {}: {e}", input.display())))?;
    let content = if crate::pbix::is_desktop_file(input) && input.is_file() {
        create_parent(parent)?;
        read_desktop_file(input, parent)?
    } else {
        read_project(input)?
    };
    import_content(input, content, parent, state_dir)
}

fn create_parent(parent: &Path) -> Result<(), CoreError> {
    std::fs::create_dir_all(parent)
        .map_err(|e| invalid(format!("couldn't create {}: {e}", parent.display())))
}

/// Makes the project. `input` is only what the report names as its source.
fn import_content(
    input: &Path,
    content: Content,
    parent: &Path,
    state_dir: Option<&Path>,
) -> Result<(PathBuf, ImportReport), CoreError> {
    let mut made = None;
    let result = make_project(input, content, parent, state_dir, &mut made);
    // No half project stays behind. The folder is only ever one this import made.
    if let (Err(_), Some(dir)) = (&result, &made) {
        let _ = std::fs::remove_dir_all(dir);
    }
    result
}

fn make_project(
    input: &Path,
    mut content: Content,
    parent: &Path,
    state_dir: Option<&Path>,
    made: &mut Option<PathBuf>,
) -> Result<(PathBuf, ImportReport), CoreError> {
    let Imported {
        mut model,
        mut queries,
        mut skipped,
        parameters,
    } = match &content.model {
        ModelText::Bim(text) => {
            charted_tmdl::read::from_bim(text, &content.name).map_err(invalid)?
        }
        ModelText::Tmdl(files) => charted_tmdl::read::from_tmdl(files, &content.name),
    };
    skipped.append(&mut content.skipped);
    if model.tables.is_empty() {
        return Err(invalid(
            "the Power BI model has no tables charted can import",
        ));
    }
    model.report = match &content.report {
        ReportText::Pbir(files) => charted_tmdl::pbir::read_pbir(&model, files, &mut skipped),
        ReportText::Legacy(text, files) => {
            charted_tmdl::pbir::read_legacy(&model, text, files, &mut skipped)
        }
        ReportText::None => Ok(Default::default()),
    }
    .map_err(invalid)?;
    if model.report.pages.is_empty() {
        model.report.pages.push(charted_model::Page {
            id: crate::ids::stable_id(&format!("{}/page", content.name)),
            settings: charted_model::PageSettings::named("Page 1"),
            visuals: Vec::new(),
        });
    }
    // Files: relative paths of charted's own queries are relative to the folder the
    // export named (`SourceFolder`); anything missing is looked for next to the project.
    let mut notes = Vec::new();
    let folder = parameters.get("SourceFolder").cloned();
    // Files found next to the project, which the user opened, wherever that is.
    let mut found_near = Vec::new();
    for q in &mut queries {
        let Some(path) = source_path(&mut q.source) else {
            continue;
        };
        if charted_compiler::steps::is_url(path) {
            continue;
        }
        let absolute = charted_compiler::steps::is_absolute_path(path);
        if !absolute && let Some(f) = &folder {
            *path = format!("{}/{}", f.trim_end_matches(['/', '\\']), path);
        }
        // Whoever made the file chose its paths. Even asking whether one on the network
        // exists contacts the server it names (and Windows signs in to it), so those are
        // only looked for by name next to the project.
        let network = charted_compiler::steps::is_network_path(path);
        if network || !Path::new(path.as_str()).exists() {
            match find_near(path, &content.near) {
                Some(found) => {
                    found_near.push(q.id.clone());
                    notes.push(format!(
                        "{}: read from {} (the project named {})",
                        q.name,
                        found.display(),
                        path
                    ));
                    *path = found.display().to_string();
                }
                None if network => skipped.push(Skipped {
                    kind: "data".into(),
                    name: q.name.clone(),
                    reason: format!(
                        "{path} is on a network, and charted doesn't contact places an imported file names; locate it in Transform data, or Refresh to read it there"
                    ),
                    code: SkipCode::DataNotFound,
                }),
                None => skipped.push(Skipped {
                    kind: "data".into(),
                    name: q.name.clone(),
                    reason: format!(
                        "{path} wasn't found; locate it in Transform data, then refresh"
                    ),
                    code: SkipCode::DataNotFound,
                }),
            }
        }
    }
    // A new folder for the project.
    create_parent(parent)?;
    let mut dir = parent.join(&content.name);
    let mut k = 2;
    while dir.exists() {
        dir = parent.join(format!("{} {k}", content.name));
        k += 1;
    }
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| content.name.clone());
    std::fs::create_dir(&dir)
        .map_err(|e| invalid(format!("couldn't create {}: {e}", dir.display())))?;
    *made = Some(dir.clone());
    // The rows the file holds.
    let mut written = match &content.data {
        Some(data) => {
            crate::stored::write(data, &mut model, &mut queries, &dir, &Default::default())?
        }
        None => Default::default(),
    };
    skipped.append(&mut written.skipped);
    let mut direct: Vec<&str> = Vec::new();
    for q in queries
        .iter()
        .filter(|q| written.tables.contains_key(&q.table))
    {
        let none = written.counts.get(&q.table).is_some_and(|c| c.0 == 0);
        if none && reads_directly(q) {
            direct.push(&q.name);
        }
        for s in skipped.iter_mut().filter(|s| s.name == q.name) {
            s.reason = match s.code {
                SkipCode::QueryKept | SkipCode::PartitionsKept => s.reason.replace(
                    charted_tmdl::read::NO_DATA,
                    if none {
                        "and the file has no rows of the table"
                    } else {
                        "so the table keeps the rows the file holds"
                    },
                ),
                SkipCode::DataNotFound => {
                    let what = if charted_compiler::steps::is_network_path(&q.source.path()) {
                        "is on a network, and charted doesn't contact places an imported file names"
                    } else {
                        "wasn't found"
                    };
                    format!(
                        "{} {what}; the table has the rows the file holds until you locate it in Transform data",
                        q.source.path()
                    )
                }
                _ => continue,
            };
        }
    }
    if !direct.is_empty() {
        skipped.insert(
            0,
            Skipped {
                kind: "data".into(),
                name: direct.join(", "),
                reason: "Power BI asks the database for these rows each time they are shown (DirectQuery), so the file has none: the tables are empty here, and so are the visuals that use them".into(),
                code: SkipCode::EmbeddedData,
            },
        );
    }
    let mut project = new_project(&dir, &name, model, queries);
    // The data.
    let db = Database::open(Some(&project.database_path()), &Default::default())?;
    let dir_str = project.dir_str();
    // Files found next to what the user opened are the user's choice, so that only the rest
    // is held.
    let mut network = crate::sources::Network::read(state_dir, &dir);
    network.allow((project.queries.iter()).filter(|q| found_near.contains(&q.id)));
    let stamps: crate::sources::Stamps = project
        .queries
        .iter()
        .filter(|q| found_near.contains(&q.id))
        .filter_map(|q| {
            let stamp = crate::sources::full_stamp(&dir_str, &q.source)?;
            Some((q.id.clone(), stamp))
        })
        .collect();
    let known: Vec<_> = project
        .queries
        .iter()
        .filter(|q| !crate::sources::is_held(q, &network))
        .cloned()
        .collect();
    let sheets =
        crate::sources::prepare_sheets(&dir_str, &project.cache_dir(), &known).unwrap_or_default();
    let mut have: Vec<String> = Vec::new();
    for (table, stored) in &written.tables {
        if !crate::stored::load(&db, &dir_str, table, stored)? {
            return Err(invalid(
                "the file's data didn't stay where charted wrote it",
            ));
        }
        written.verify(&db, table)?;
        have.push(table.clone());
    }
    // What starts from a table with stored rows starts from those.
    let reading = crate::stored::stand_in(&dir_str, &project.queries, &written.tables, |_| false);
    for q in reading.iter().filter(|q| !q.no_load) {
        if have.contains(&q.table) {
            continue;
        }
        // Kept without data: on the report already.
        if matches!(&q.source, Source::PowerQuery { snapshot: None, .. }) {
            continue;
        }
        // Nothing is downloaded without asking: files on the web load on the first
        // Refresh, which asks before getting DuckDB's web reader.
        // A query starting from such a query waits for it too.
        if let Some(web) = q.sources_read(&reading).into_iter().find(|s| s.is_web()) {
            skipped.push(Skipped {
                kind: "data".into(),
                name: q.name.clone(),
                reason: format!(
                    "it reads {} from the web; Refresh to load it (charted asks before downloading)",
                    web.path()
                ),
                code: SkipCode::DataFromWeb,
            });
            continue;
        }
        if let Some(held) = crate::sources::held_by(q, &reading, &network) {
            // The query whose file it is has its line already.
            if held.id != q.id {
                skipped.push(Skipped {
                    kind: "data".into(),
                    name: q.name.clone(),
                    reason: format!("it reads {}, whose data isn't loaded", held.name),
                    code: SkipCode::DataLoadFailed,
                });
            }
            continue;
        }
        let result =
            crate::sources::query_sql(&dir_str, &reading, &sheets, q, None).and_then(|s| {
                crate::session::fill(&db, &q.table, &s).map_err(|e| invalid(e.to_string()))
            });
        match result {
            Ok(_) => have.push(q.table.clone()),
            Err(e) if !skipped.iter().any(|s| s.kind == "data" && s.name == q.name) => skipped
                .push(Skipped {
                    kind: "data".into(),
                    name: q.name.clone(),
                    reason: format!("its data didn't load: {e}"),
                    code: SkipCode::DataLoadFailed,
                }),
            Err(_) => {}
        }
    }
    // Tables without data are created empty, so the model and report still work.
    let mut empty = 0;
    for t in &project.model.tables {
        if have.contains(&t.source) {
            continue;
        }
        let holds = |c: &charted_model::Column| matches!(c.kind, ColumnKind::Data { .. });
        // A calculation group's rows are its items, which aren't in the file's data.
        let made_here = t.is_auto_date() || t.calculation_group.is_some();
        empty += (!made_here && t.columns.iter().any(holds)) as usize;
        crate::session::create_empty(&db, t)?;
    }
    if !written.tables.is_empty() {
        crate::stored::settle(&db, &project.model, &mut written.tables, &mut skipped);
    }
    drop(db);
    if !stamps.is_empty() {
        crate::sources::write_stamps(&project.cache_dir(), &stamps);
    }
    if empty > 0 && content.data.is_some() {
        skipped.insert(
            0,
            Skipped {
                kind: "data".into(),
                name: content.name.clone(),
                reason: format!(
                    "{empty} of its {} tables have no rows in the file",
                    project
                        .model
                        .tables
                        .iter()
                        .filter(|t| !t.is_auto_date())
                        .count()
                ),
                code: SkipCode::EmbeddedData,
            },
        );
    } else if empty > 0 && content.template {
        notes.push(format!(
            "A template holds no data: {empty} of its {} tables are empty until their queries load.",
            project.model.tables.iter().filter(|t| !t.is_auto_date()).count()
        ));
    }
    if !written.tables.is_empty() {
        if !project.model.roles.is_empty() {
            notes.insert(0, "Every row the file holds is in this project, whatever its security roles say: a role only limits what View as shows.".into());
        }
        notes.insert(0, as_of(written.refreshed));
    }
    // Power BI's automatic date tables are part of their column, not of the count.
    let shown = |t: &&charted_model::Table| !t.is_auto_date();
    let tables = project.model.tables.iter().filter(shown).count();
    let loaded = (project.model.tables.iter().filter(shown))
        .filter(|t| have.contains(&t.source))
        .count();
    // DAX charted can't evaluate yet.
    check_dax(&project.model, &written.tables, &mut skipped);
    let (unread, formats) = crate::calcgroups::limits(&project.model);
    for (items, code, reason) in [
        (
            unread,
            SkipCode::MeasureUnsupported,
            "imported, but charted can't evaluate it yet: it uses the group's other items in a way charted doesn't follow",
        ),
        (
            formats,
            SkipCode::DynamicFormat,
            "a calculation item's own format shows only when it is the one item picked for a visual; beside other items its values have the measure's format",
        ),
    ] {
        if !items.is_empty() {
            skipped.push(Skipped {
                kind: "measure".into(),
                name: items.join(", "),
                reason: reason.into(),
                code,
            });
        }
    }
    project.manifest.stored = written.tables;
    crate::project::flush_data(&dir)?;
    project.save()?;
    let m = &project.model;
    let report = ImportReport {
        source: input.display().to_string(),
        tables,
        measures: m.tables.iter().map(|t| t.measures.len()).sum(),
        relationships: (m.relationships.iter())
            .filter(|r| !m.is_auto_date(&r.to_table))
            .count(),
        pages: m.report.pages.len(),
        visuals: m.report.pages.iter().map(|p| p.visuals.len()).sum(),
        loaded,
        skipped,
        notes,
    };
    Ok((dir, report))
}

/// Whether Power BI reads the table from its source each time (DirectQuery, or Direct
/// Lake), rather than from rows in the file.
fn reads_directly(q: &charted_compiler::steps::Query) -> bool {
    let direct = |properties: &str| {
        let mode = properties.lines().find_map(|l| l.strip_prefix("mode:"));
        mode.is_some_and(|m| m.trim().to_lowercase().starts_with("direct"))
    };
    match &q.source {
        Source::PowerQuery { partitions, .. } if !partitions.is_empty() => {
            partitions.iter().any(|p| direct(&p.properties))
        }
        _ => q.power_bi.as_ref().is_some_and(|p| direct(&p.properties)),
    }
}

/// How old the data is, for the top of the report.
fn as_of(refreshed: Option<(i64, i64)>) -> String {
    let day = |t: i64| {
        // Days since 1970 to a date (Howard Hinnant's civil_from_days).
        let z = t.div_euclid(86_400) + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let (d, m) = (doy - (153 * mp + 2) / 5 + 1, (mp + 2) % 12 + 1);
        let y = yoe + era * 400 + i64::from(m <= 2);
        format!("{y:04}-{m:02}-{d:02}")
    };
    let when = match refreshed {
        None => "its last refresh in Power BI (the file doesn't say when)".to_string(),
        Some((a, b)) if day(a) == day(b) => format!("its last refresh in Power BI, on {}", day(b)),
        Some((a, b)) => format!(
            "its last refresh in Power BI, on {} (some tables since {})",
            day(b),
            day(a)
        ),
    };
    format!(
        "The data is what the file held as of {when}. It changes only when you refresh a table whose source charted can read."
    )
}

fn check_dax(model: &Model, stored: &crate::stored::StoredTables, skipped: &mut Vec<Skipped>) {
    for t in &model.tables {
        for m in &t.measures {
            let (_, diags) = charted_dax::check_model_measure(model, m);
            if let Some(d) = diags.first() {
                skipped.push(Skipped {
                    kind: "measure".into(),
                    name: format!("{}[{}]", t.name, m.name),
                    reason: format!("imported, but charted can't evaluate it yet: {}", d.message),
                    code: SkipCode::MeasureUnsupported,
                });
            }
        }
        // Those with stored values were compared already (`stored::settle`).
        let has_values = |id: &str| {
            let s = stored.get(&t.source);
            s.is_some_and(|s| s.calculated.iter().any(|c| c.id == id))
        };
        for c in t.columns.iter().filter(|c| !has_values(&c.id)) {
            if let ColumnKind::Calculated { expression, .. } = &c.kind {
                let (_, diags) = charted_dax::check_in(model, expression, Some(&t.id));
                if let Some(d) = diags.first() {
                    skipped.push(Skipped {
                        kind: "column".into(),
                        name: format!("{}[{}]", t.name, c.name),
                        reason: format!(
                            "imported, but charted can't compute it yet: {}",
                            d.message
                        ),
                        code: SkipCode::ColumnUnsupported,
                    });
                }
            }
        }
    }
    for r in &model.roles {
        for f in &r.filters {
            if let Some(d) = crate::roles::check_filter(model, &f.table, &f.expression).first() {
                skipped.push(Skipped {
                    kind: "role".into(),
                    name: format!(
                        "{}: {}",
                        r.name,
                        model
                            .table(&f.table)
                            .map(|t| t.name.as_str())
                            .unwrap_or("?")
                    ),
                    reason: format!(
                        "imported, but View as can't apply this filter: {}",
                        d.message
                    ),
                    code: SkipCode::RoleUnsupported,
                });
            }
        }
    }
}
