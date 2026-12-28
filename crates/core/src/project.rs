//! The on-disk project: a git-friendly folder.
//!
//! ```text
//! Sales/
//!   Sales.charted          manifest (JSON); the file you open
//!   model.ossie.yaml       semantic model (Apache Ossie)
//!   queries/<table>.json   how each table is loaded
//!   report/                pages and visuals (see reportfile.rs)
//!   data/                  source files (sample projects only)
//!   .gitignore             ignores .cache/
//!   .cache/data.duckdb     loaded rows (rebuildable), recovery file, lock
//! ```

use charted_compiler::steps::Query;
use charted_model::Model;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::saving;

pub const MANIFEST_EXT: &str = "charted";
/// Loaded data, recovery and the lock: rebuilt from the project, never shared.
pub const CACHE_DIR: &str = ".cache";
pub const MODEL_FILE: &str = "model.ossie.yaml";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path} is not a charted project (no .charted manifest found)")]
    NotAProject { path: PathBuf },
    #[error("{path} contains more than one .charted manifest; open one of them directly")]
    AmbiguousProject { path: PathBuf },
    #[error("{path}: {message}")]
    Invalid { path: PathBuf, message: String },
    #[error(
        "this project was saved by a newer charted (format {found}); update charted to open it"
    )]
    TooNew { found: u32 },
    #[error(
        "couldn't save: {why}. The files in the project's folder are as they were, and your changes are still here. Save again once that is solved."
    )]
    NotSaved {
        why: String,
        /// As an error code of the UI's, and the file it is about.
        code: &'static str,
        path: PathBuf,
    },
    #[error(
        "couldn't finish saving: {why}. Your changes are still here, and charted kept what it had to write. Save again once that is solved; otherwise charted finishes it when the project is next opened."
    )]
    SaveUnfinished { why: String },
    #[error(
        "the last save of this project was interrupted, and charted couldn't finish it: {why}. Open the project again once that is solved."
    )]
    NotRecovered { why: String },
    /// `code` and `path` as in `NotSaved`.
    #[error("couldn't export: {why}. {left}")]
    NotExported {
        why: String,
        left: String,
        code: &'static str,
        path: PathBuf,
    },
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> ProjectError + '_ {
    move |source| ProjectError::Io {
        path: path.to_path_buf(),
        source,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format: u32,
    pub name: String,
    /// Increases on every save; the recovery file records which save it extends.
    pub generation: u64,
    pub app_version: String,
    /// The tables whose rows still are what a `.pbix` held (see [`crate::stored`]), by
    /// their name in DuckDB.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub stored: crate::stored::StoredTables,
}

#[derive(Debug, Clone)]
pub struct Project {
    pub dir: PathBuf,
    pub manifest_path: PathBuf,
    pub manifest: Manifest,
    pub model: Model,
    pub queries: Vec<Query>,
    /// Problems found while reading the model, shown to the user.
    pub warnings: Vec<String>,
    /// The query and report files this project was read from or has written, by their path in
    /// the folder. A save deletes no others: they are somebody else's, or came later.
    pub(crate) known: BTreeSet<String>,
}

/// Whether macOS made this file for another one: on a disk that can't hold what it keeps
/// with a file (exFAT, a network share), it puts that in "._name" beside it.
pub(crate) fn is_companion(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.as_encoded_bytes().starts_with(b"._"))
}

/// Finds the manifest for a folder or manifest path.
pub fn locate(path: &Path) -> Result<PathBuf, ProjectError> {
    if path.is_file() {
        return if path.extension().is_some_and(|e| e == MANIFEST_EXT) {
            Ok(path.to_path_buf())
        } else {
            Err(ProjectError::NotAProject {
                path: path.to_path_buf(),
            })
        };
    }
    let mut found = Vec::new();
    for entry in std::fs::read_dir(path).map_err(io(path))? {
        let p = entry.map_err(io(path))?.path();
        let manifest = p.extension().is_some_and(|e| e == MANIFEST_EXT);
        if manifest && p.is_file() && !is_companion(&p) {
            found.push(p);
        }
    }
    match found.len() {
        0 => Err(ProjectError::NotAProject {
            path: path.to_path_buf(),
        }),
        1 => Ok(found.remove(0)),
        _ => Err(ProjectError::AmbiguousProject {
            path: path.to_path_buf(),
        }),
    }
}

impl Project {
    /// Reads a project. A save that was interrupted is finished first, unless a charted that
    /// is running has the project open: then that is its own to finish.
    pub fn open(path: &Path) -> Result<Self, ProjectError> {
        let dir = folder(path);
        if saving::is_pending(dir)
            && crate::session::holder(&dir.join(CACHE_DIR)).is_none()
            && let Ok(_lock) = crate::session::Lock::acquire(&dir.join(CACHE_DIR))
        {
            let warning = saving::recover(dir, &saving::Real)?;
            let mut project = Self::read(path)?;
            project.warnings.extend(warning);
            return Ok(project);
        }
        Self::read(path)
    }

    /// Reads the files as they are.
    pub(crate) fn read(path: &Path) -> Result<Self, ProjectError> {
        let manifest_path = locate(path)?;
        let dir = manifest_path
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf();
        let text = std::fs::read_to_string(&manifest_path).map_err(io(&manifest_path))?;
        let manifest: Manifest =
            serde_json::from_str(&text).map_err(|e| ProjectError::Invalid {
                path: manifest_path.clone(),
                message: e.to_string(),
            })?;
        if manifest.format > FORMAT_VERSION {
            return Err(ProjectError::TooNew {
                found: manifest.format,
            });
        }
        let model_path = dir.join(MODEL_FILE);
        let model_text = std::fs::read_to_string(&model_path).map_err(io(&model_path))?;
        let (model, warnings) =
            charted_ossie::read_str(&model_text).map_err(|e| ProjectError::Invalid {
                path: model_path.clone(),
                message: e.to_string(),
            })?;
        let warnings = warnings
            .into_iter()
            .map(|w| format!("{}: {}", w.scope, w.message))
            .collect();
        let queries = read_queries(&dir)?;
        let mut model = model;
        model.report = crate::reportfile::read(&dir)?;
        let mut warnings: Vec<String> = warnings;
        for (page, id) in crate::reportfile::missing_visuals(&dir, &model.report) {
            warnings.push(format!(
                "{page}: a visual is left out, because its file is missing ({id}.json)"
            ));
        }
        let mut project = Self {
            dir,
            manifest_path,
            manifest,
            model,
            queries: queries.iter().map(|(_, q)| q.clone()).collect(),
            warnings,
            known: queries.into_iter().map(|(file, _)| file).collect(),
        };
        project.note_files()?;
        Ok(project)
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.dir.join(CACHE_DIR)
    }

    pub fn database_path(&self) -> PathBuf {
        self.cache_dir().join("data.duckdb")
    }

    pub fn dir_str(&self) -> String {
        self.dir.display().to_string()
    }

    /// Writes the project's files, all of them or none (see `saving.rs`), and bumps the
    /// generation. A file whose contents would not change is left alone, and so is the
    /// whole project when nothing changed. Returns the files it wrote.
    pub fn save(&mut self) -> Result<Vec<PathBuf>, ProjectError> {
        self.note_files()?;
        let Some(plan) = self.plan_save()? else {
            return Ok(Vec::new());
        };
        let (written, generation) = (plan.written(), plan.generation());
        let pending = plan.carry_out(&saving::Real)?;
        self.saved_as(generation);
        settle(&pending, &saving::Real);
        Ok(written)
    }

    /// Notes the files of the queries and the report as this project's own.
    pub(crate) fn note_files(&mut self) -> Result<(), ProjectError> {
        let report = crate::reportfile::files(&self.model.report)?;
        let files = self.query_files().into_iter().chain(report);
        let paths: Vec<String> = files.map(|(p, _)| p).collect();
        self.known.extend(paths);
        Ok(())
    }

    fn query_files(&self) -> Vec<(String, String)> {
        let mut files = Vec::new();
        let mut taken = std::collections::HashSet::new();
        for q in &self.queries {
            // The table's name comes from the project's files (or an import), so it
            // mustn't reach outside the folder or overwrite another query's file.
            let stem = query_file_stem(&q.table);
            let mut path = format!("queries/{stem}.json");
            let mut k = 2;
            while !taken.insert(path.clone()) {
                path = format!("queries/{stem}_{k}.json");
                k += 1;
            }
            let mut json = serde_json::to_string_pretty(q).expect("queries serialise");
            json.push('\n');
            files.push((path, json));
        }
        files
    }

    /// What a save would do now; None when the folder has all of it.
    pub(crate) fn plan_save(&self) -> Result<Option<saving::Plan>, ProjectError> {
        // Each measure also gets SQL that tools without DAX can evaluate.
        let generated = crate::interop::generated_dialects(&self.model);
        let model = charted_ossie::write_string(&self.model, &generated);
        let mut files = vec![(MODEL_FILE.to_string(), model)];
        files.extend(self.query_files());
        files.extend(crate::reportfile::files(&self.model.report)?);

        let name = self.manifest_path.file_name().and_then(|n| n.to_str());
        let Some(name) = name else {
            return Err(ProjectError::Invalid {
                path: self.manifest_path.clone(),
                message: "the file's name isn't text charted can write".into(),
            });
        };
        let mut manifest = self.manifest.clone();
        // A newer charted alone is no change.
        let there = std::fs::read_to_string(&self.manifest_path).ok();
        let there = there.and_then(|t| serde_json::from_str::<Manifest>(&t).ok());
        let manifest_changed = there.is_none_or(|m| {
            manifest.app_version.clone_from(&m.app_version);
            m != manifest
        });
        manifest.generation += 1;
        manifest.app_version = env!("CARGO_PKG_VERSION").to_string();
        let mut json = serde_json::to_string_pretty(&manifest).expect("manifest serialises");
        json.push('\n');
        let contents = saving::Contents {
            files,
            manifest: (name.to_string(), json),
            generation: manifest.generation,
            manifest_changed,
            known: &self.known,
        };
        saving::plan(&self.dir, contents)
    }

    /// The project's folder now holds the save of this generation.
    pub(crate) fn saved_as(&mut self, generation: u64) {
        self.manifest.generation = generation;
        self.manifest.app_version = env!("CARGO_PKG_VERSION").to_string();
    }
}

/// Waits until the disk has the data files a new project came with, before the project is
/// saved: with its manifest it looks whole.
pub(crate) fn flush_data(dir: &Path) -> Result<(), ProjectError> {
    let data = dir.join("data");
    let entries = std::fs::read_dir(&data).into_iter().flatten().flatten();
    let files: Vec<PathBuf> = entries.map(|e| e.path()).filter(|p| p.is_file()).collect();
    if files.is_empty() {
        return Ok(());
    }
    crate::atomic::flush(&files, &[data.clone(), dir.to_path_buf()]).map_err(io(&data))
}

/// Waits until the disk has a save. When it can't be waited for, the save stays noted and
/// the next save or open sees to it.
pub(crate) fn settle(pending: &saving::Pending, disk: &dyn saving::Disk) {
    if let Err(e) = pending.settle(disk) {
        tracing::warn!("the save may not have reached the disk yet: {e}");
    }
}

/// The folder of the project that `path` (a folder or a manifest) names.
pub(crate) fn folder(path: &Path) -> &Path {
    match path.extension().is_some_and(|e| e == MANIFEST_EXT) && !path.is_dir() {
        true => path.parent().unwrap_or(Path::new(".")),
        false => path,
    }
}

fn query_file_stem(table: &str) -> String {
    let s: String = table
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    // A file system takes some 255 bytes of name.
    let s: String = s.trim_start_matches('.').chars().take(60).collect();
    if s.is_empty() { "query".into() } else { s }
}

/// The queries, each with its file.
fn read_queries(dir: &Path) -> Result<Vec<(String, Query)>, ProjectError> {
    let qdir = dir.join("queries");
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(&qdir) else {
        return Ok(out);
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json") && !is_companion(p))
        .collect();
    paths.sort();
    for p in paths {
        let text = std::fs::read_to_string(&p).map_err(io(&p))?;
        let q: Query = serde_json::from_str(&text).map_err(|e| ProjectError::Invalid {
            path: p.clone(),
            message: e.to_string(),
        })?;
        let file = p.file_name().unwrap_or_default().to_string_lossy();
        out.push((format!("queries/{file}"), q));
    }
    Ok(out)
}

/// Creates an empty project called `name` under `parent`, or "name 2", "name 3"… when
/// a folder of that name is already there, and returns its folder.
pub fn create_unique(parent: &Path, name: &str) -> Result<PathBuf, crate::session::CoreError> {
    let name = name.trim();
    let mut free = name.to_string();
    let mut n = 2;
    while !name.is_empty() && parent.join(&free).exists() {
        free = format!("{name} {n}");
        n += 1;
    }
    create_empty(parent, &free)
}

/// Creates an empty project called `name` in a new folder `<parent>/<name>`, with one
/// blank page, and returns the folder.
pub fn create_empty(parent: &Path, name: &str) -> Result<PathBuf, crate::session::CoreError> {
    use crate::session::CoreError;
    let name = name.trim();
    if name.is_empty() {
        return Err(CoreError::Invalid("the project needs a name".into()));
    }
    if name.contains(['/', '\\']) || name.starts_with('.') || name.chars().any(char::is_control) {
        return Err(CoreError::Invalid(format!(
            "\"{name}\" can't be a folder name; leave out / and \\, and don't start with a dot"
        )));
    }
    let dir = parent.join(name);
    if dir.exists() {
        return Err(CoreError::Invalid(format!(
            "there's already a folder called \"{name}\" in {}; choose another name",
            parent.display()
        )));
    }
    std::fs::create_dir_all(&dir)
        .map_err(|e| CoreError::Invalid(format!("couldn't create {}: {e}", dir.display())))?;
    let model = Model {
        name: name.to_string(),
        report: charted_model::Report {
            pages: vec![charted_model::Page {
                id: uuid::Uuid::new_v4().to_string(),
                settings: charted_model::PageSettings::named("Page 1"),
                visuals: vec![],
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    let mut project = new_project(&dir, name, model, Vec::new());
    project.save()?;
    Ok(dir)
}

/// A new, empty project in `dir`.
pub fn new_project(dir: &Path, name: &str, model: Model, queries: Vec<Query>) -> Project {
    let file = format!("{}.{MANIFEST_EXT}", sanitize_file_name(name));
    Project {
        dir: dir.to_path_buf(),
        manifest_path: dir.join(file),
        manifest: Manifest {
            format: FORMAT_VERSION,
            name: name.to_string(),
            generation: 0,
            app_version: env!("CARGO_PKG_VERSION").into(),
            stored: Default::default(),
        },
        model,
        queries,
        warnings: Vec::new(),
        known: BTreeSet::new(),
    }
}

fn sanitize_file_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c == '/' || c == '\0' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_start_matches('.').to_string();
    if s.is_empty() { "project".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_started_from_a_file_takes_a_free_name() {
        let tmp = tempfile::tempdir().unwrap();
        let name = |d: PathBuf| d.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(name(create_unique(tmp.path(), "orders").unwrap()), "orders");
        assert_eq!(
            name(create_unique(tmp.path(), "orders").unwrap()),
            "orders 2"
        );
        assert_eq!(
            name(create_unique(tmp.path(), " orders ").unwrap()),
            "orders 3"
        );
        assert!(create_unique(tmp.path(), "  ").is_err());
        assert!(create_unique(tmp.path(), "a/b").is_err());
    }

    #[test]
    fn what_macos_puts_beside_files_on_an_exfat_disk_is_no_part_of_the_project() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = create_empty(tmp.path(), "P").unwrap();
        std::fs::create_dir_all(dir.join("queries")).unwrap();
        for f in ["._P.charted", "queries/._orders.json"] {
            std::fs::write(dir.join(f), [0, 5, 22, 7]).unwrap();
        }
        let mut p = Project::open(&dir).unwrap();
        assert!(p.queries.is_empty());
        assert!(p.save().unwrap().is_empty());
        assert!(dir.join("queries/._orders.json").exists());
    }

    #[test]
    fn a_table_name_cannot_write_outside_the_project() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = create_empty(tmp.path(), "P").unwrap();
        let mut p = Project::open(&dir).unwrap();
        let query = |table: &str| Query {
            id: table.into(),
            name: table.into(),
            table: table.into(),
            source: charted_compiler::steps::Source::Json {
                path: "x.json".into(),
            },
            steps: vec![],
            step_names: Default::default(),
            no_load: true,
            power_bi: None,
        };
        p.queries = vec![
            query("../../escaped"),
            query("..\\..\\escaped"),
            query("a/b"),
        ];
        p.save().unwrap();
        assert!(!tmp.path().join("escaped.json").exists());
        assert_eq!(Project::open(&dir).unwrap().queries.len(), 3);
    }
}
