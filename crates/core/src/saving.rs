//! How a save reaches the disk: all of it or none of it, waiting for the disk once.
//!
//! A project is many small files. Written one after the other, each safely, a save took a
//! flush or two per file, and a crash halfway left some files old and some new. So a save
//! first writes down what it is going to do:
//!
//! 1. The new files, in `.cache/saving`. A disk that is full says so here, before the
//!    project is touched.
//! 2. The journal, `.cache/save.journal`: the new contents of every file that changes, and
//!    a mark of the old. One flush. **From here on the save has happened**: whatever stops
//!    charted, the next open finishes it ([`recover`]). Before here, nothing has changed.
//! 3. The new files are renamed over the old, the manifest last.
//! 4. The files are flushed together and the journal is deleted ([`Pending::settle`]).
//!    Nobody has to wait for that.
//!
//! A file that can't be replaced in step 3 (another program has it open) undoes the step.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::atomic;
use crate::project::{CACHE_DIR, MANIFEST_EXT, MODEL_FILE, ProjectError};
use crate::reportfile::REPORT_DIR;

const JOURNAL: &str = "save.journal";
const NEW_FILES: &str = "saving";
/// A save that couldn't be finished because the project changed since, for a person.
const LEFT: &str = "interrupted-save.json";

/// What a save does to the disk, step by step, so that tests can stop it at each.
pub(crate) trait Disk: Send + Sync {
    /// Writes a file, with its folder. The disk may take its time over it.
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        atomic::retry(|| std::fs::write(path, bytes))
    }
    /// Copies a file over whatever is there.
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        self.remove(to)?;
        atomic::retry(|| std::fs::copy(from, to)).map(|_| ())
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        atomic::rename(from, to)
    }
    /// Deletes a file; one that is gone is fine.
    fn remove(&self, path: &Path) -> io::Result<()> {
        match atomic::retry(|| std::fs::remove_file(path)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir_all(path)
    }
    /// Waits until the disk has these files and the names in these folders.
    fn flush(&self, files: &[PathBuf], dirs: &[PathBuf]) -> io::Result<()> {
        atomic::flush(files, dirs)
    }
    /// Writes the journal and waits until the disk has it. A power cut before that may
    /// leave a part of it, which its mark tells; unless it is to be `whole`, for the sake of
    /// the one that is there.
    fn commit(&self, path: &Path, bytes: &[u8], whole: bool) -> io::Result<()> {
        match whole {
            true => atomic::write(path, bytes),
            false => atomic::write_marked(path, bytes),
        }
    }
}

pub(crate) struct Real;
impl Disk for Real {}

/// Paths in here are in the project's folder, with `/` between the parts.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Put {
    path: String,
    /// A mark of what the file held; none when there was no file.
    old: Option<u64>,
    new: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Journal {
    /// The manifest's, once this save is in place.
    generation: u64,
    /// The manifest last.
    files: Vec<Put>,
    /// Files that would be read again if they stayed, and what they held.
    remove: Vec<(String, u64)>,
    /// Files and folders of the report that nothing names any more.
    spare: Vec<String>,
}

/// A mark that tells contents apart (FNV-1a).
fn mark(bytes: &[u8]) -> u64 {
    (bytes.iter()).fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Journal {
    /// A line with a mark of the rest, which a file that was cut off doesn't match.
    fn to_bytes(&self) -> Vec<u8> {
        let text = serde_json::to_string(self).expect("journals serialise");
        format!("charted save {:016x}\n{text}\n", mark(text.as_bytes())).into_bytes()
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(bytes).ok()?;
        let (head, body) = text.split_once('\n')?;
        let body = body.strip_suffix('\n')?;
        let said = u64::from_str_radix(head.strip_prefix("charted save ")?, 16).ok()?;
        if said != mark(body.as_bytes()) {
            return None;
        }
        serde_json::from_str(body).ok()
    }

    /// Whether every path is one a save writes. The cache can have come with someone else's
    /// project, and mustn't reach any other file.
    fn is_plain(&self) -> bool {
        let plain = |p: &str| {
            !(p.contains('\0') || cfg!(windows) && p.contains(['\\', ':']))
                && !p.is_empty()
                && (Path::new(p).components()).all(|c| matches!(c, Component::Normal(_)))
        };
        let json = |p: &str| p.ends_with(".json");
        let in_folder = |p: &str| {
            let (dir, rest) = p.split_once('/').unwrap_or_default();
            dir == "queries" && !rest.contains('/') || dir == REPORT_DIR
        };
        let manifest = |p: &str| !p.contains('/') && p.ends_with(&format!(".{MANIFEST_EXT}"));
        let (last, rest) = match self.files.split_last() {
            Some((last, rest)) => (Some(last), rest),
            None => (None, &[][..]),
        };
        last.is_some_and(|f| plain(&f.path) && manifest(&f.path))
            && rest.iter().map(|f| f.path.as_str()).all(|p| {
                plain(p) && (p == MODEL_FILE || p == ".gitignore" || in_folder(p) && json(p))
            })
            && (self.remove.iter()).all(|(p, _)| plain(p) && in_folder(p) && json(p))
            && (self.spare.iter()).all(|p| plain(p) && p.starts_with("report/pages/"))
    }
}

fn at(dir: &Path, path: &str) -> PathBuf {
    let mut out = dir.to_path_buf();
    out.extend(path.split('/'));
    out
}

/// A folder of the project that is a link to somewhere outside it. Paths are plain by their
/// spelling, but what is written or deleted through such a link isn't the project's.
fn leads_out<'a>(dir: &Path, paths: impl Iterator<Item = &'a String>) -> Option<PathBuf> {
    let home = std::fs::canonicalize(dir).ok()?;
    let mut folders = std::collections::BTreeSet::new();
    for p in paths {
        let p = at(dir, p);
        let within = |d: &&Path| *d != dir && d.starts_with(dir);
        // Not the last part: a link itself is replaced or deleted, not what it leads to.
        folders.extend((p.ancestors().skip(1).take_while(within)).map(Path::to_path_buf));
    }
    folders.into_iter().find(|d| {
        let link = std::fs::symlink_metadata(d).is_ok_and(|m| m.file_type().is_symlink());
        link && !std::fs::canonicalize(d).is_ok_and(|to| to.starts_with(&home))
    })
}

fn leads_out_why(path: &Path) -> String {
    format!(
        "{} is a link to a place outside the project's folder",
        path.display()
    )
}

/// Deletes the files a save put aside, and nothing else: the folder came with the project,
/// which may be someone else's.
fn clear_new_files(dir: &Path, disk: &dyn Disk) {
    let folder = cache(dir).join(NEW_FILES);
    let link = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
    if link(&folder) {
        let _ = std::fs::remove_file(&folder).or_else(|_| std::fs::remove_dir(&folder));
    } else if !link(&cache(dir)) {
        let _ = disk.remove_dir(&folder);
    } else {
        // The user's own arrangement, perhaps: the data on another disk.
        for (name, is_dir) in listed(&folder) {
            if !is_dir && name.bytes().all(|b| b.is_ascii_digit()) {
                let _ = disk.remove(&folder.join(name));
            }
        }
    }
}

fn cache(dir: &Path) -> PathBuf {
    dir.join(CACHE_DIR)
}

/// What a project's files are to be.
pub(crate) struct Contents<'a> {
    /// Every file but the manifest.
    pub files: Vec<(String, String)>,
    /// The manifest's name, and its text for the save after `generation`.
    pub manifest: (String, String),
    pub generation: u64,
    /// Whether the manifest is to be written although no file changes.
    pub manifest_changed: bool,
    /// The files that are the project's to delete (`Project::known`).
    pub known: &'a std::collections::BTreeSet<String>,
}

/// A save, worked out: what changes on the disk.
pub(crate) struct Plan {
    dir: PathBuf,
    journal: Journal,
    /// What the files held, in the journal's order: `files`, then `remove`.
    old: Vec<Option<Vec<u8>>>,
}

fn listed(dir: &Path) -> Vec<(String, bool)> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut out: Vec<(String, bool)> = entries
        .filter(|e| !crate::project::is_companion(&e.path()))
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path().is_dir())))
        .collect();
    out.sort();
    out
}

fn not_saved(path: &Path, e: &io::Error) -> ProjectError {
    ProjectError::NotSaved {
        why: atomic::explain(path, e),
        code: match atomic::trouble(path, e) {
            "diskFull" => "saveDiskFull",
            "fileInUse" => "saveFileInUse",
            "notAllowed" => "saveNotAllowed",
            _ => "project",
        },
        path: path.to_path_buf(),
    }
}

/// Compares what the project is to be with what is on the disk. None when they are the same.
pub(crate) fn plan(dir: &Path, contents: Contents) -> Result<Option<Plan>, ProjectError> {
    let own = ["queries/x", "report/pages/x"].map(String::from);
    let paths = own.iter().chain(contents.files.iter().map(|(p, _)| p));
    if let Some(path) = leads_out(dir, paths) {
        return Err(ProjectError::NotSaved {
            why: leads_out_why(&path),
            code: "project",
            path,
        });
    }
    let kept: std::collections::HashSet<&str> =
        contents.files.iter().map(|(p, _)| p.as_str()).collect();
    // The files of queries that are gone. They would be read, so they have to go.
    let queries = listed(&dir.join("queries"));
    // Where a file system doesn't tell some names apart (capitals, accents), the file of a
    // query can be listed under another name than the one it is opened by.
    let renamed: Vec<PathBuf> = (kept.iter())
        .filter_map(|p| Some((p, p.strip_prefix("queries/")?)))
        .filter(|(_, name)| !queries.iter().any(|(n, _)| n == name))
        .filter_map(|(p, _)| std::fs::canonicalize(at(dir, p)).ok())
        .collect();
    let gone: Vec<String> = (queries.iter())
        .filter(|(n, is_dir)| !is_dir && n.ends_with(".json"))
        .map(|(n, _)| format!("queries/{n}"))
        .filter(|p| !kept.contains(p.as_str()) && contents.known.contains(p))
        .filter(|p| !std::fs::canonicalize(at(dir, p)).is_ok_and(|p| renamed.contains(&p)))
        .collect();
    // What the report has no more: nothing names it, so it does no harm if it stays.
    let mut spare = Vec::new();
    for (page, is_dir) in listed(&dir.join(REPORT_DIR).join("pages")) {
        let path = format!("{REPORT_DIR}/pages/{page}");
        if !is_dir {
            continue;
        }
        let page = format!("{path}/page.json");
        if !kept.contains(page.as_str()) {
            if contents.known.contains(&page) {
                spare.push(path);
            }
            continue;
        }
        let visuals = format!("{path}/visuals");
        spare.extend(
            (listed(&at(dir, &visuals)).into_iter())
                .filter(|(n, is_dir)| !is_dir && n.ends_with(".json"))
                .map(|(n, _)| format!("{visuals}/{n}"))
                .filter(|p| !kept.contains(p.as_str()) && contents.known.contains(p)),
        );
    }

    let mut files = contents.files;
    if !dir.join(".gitignore").exists() {
        let text = "# Rebuildable caches written by charted\n.cache/\n";
        files.push((".gitignore".into(), text.into()));
    }
    files.push(contents.manifest);
    let manifest = files.len() - 1;
    let found: Vec<std::sync::OnceLock<Option<Vec<u8>>>> = (0..files.len() + gone.len())
        .map(|_| Default::default())
        .collect();
    let all: Vec<usize> = (0..found.len()).collect();
    atomic::each(&all, |i| {
        let path = match files.get(*i) {
            Some((p, _)) => at(dir, p),
            None => at(dir, &gone[*i - files.len()]),
        };
        let old = match atomic::retry(|| std::fs::read(&path)) {
            Ok(old) => Some(old),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(not_saved(&path, &e)),
        };
        let changes = (files.get(*i)).is_none_or(|(_, new)| old.as_deref() != Some(new.as_bytes()));
        if changes {
            atomic::check_writable(&path).map_err(|e| not_saved(&path, &e))?;
        }
        let _ = found[*i].set(old);
        Ok(())
    })?;
    let mut found: Vec<Option<Vec<u8>>> = (found.into_iter())
        .map(|o| o.into_inner().unwrap_or_default())
        .collect();
    let removed = found.split_off(files.len());

    let mut old = Vec::new();
    let mut puts = Vec::new();
    for (i, ((path, new), was)) in files.into_iter().zip(found).enumerate() {
        if i == manifest
            && puts.is_empty()
            && removed.is_empty()
            && spare.is_empty()
            && !contents.manifest_changed
        {
            return Ok(None);
        }
        // The manifest goes with every save: the journal is told apart by it.
        if i != manifest && was.as_deref() == Some(new.as_bytes()) {
            continue;
        }
        puts.push(Put {
            path,
            old: was.as_deref().map(mark),
            new,
        });
        old.push(was);
    }
    let remove = (gone.into_iter().zip(&removed))
        .map(|(p, was)| (p, mark(was.as_deref().unwrap_or_default())))
        .collect();
    old.extend(removed);
    Ok(Some(Plan {
        dir: dir.to_path_buf(),
        journal: Journal {
            generation: contents.generation,
            files: puts,
            remove,
            spare,
        },
        old,
    }))
}

impl Plan {
    pub fn generation(&self) -> u64 {
        self.journal.generation
    }

    /// The files it writes.
    pub fn written(&self) -> Vec<PathBuf> {
        (self.journal.files.iter())
            .map(|f| at(&self.dir, &f.path))
            .collect()
    }

    /// Steps 1 to 3. An error says whether the project is as it was.
    pub fn carry_out(self, disk: &dyn Disk) -> Result<Pending, ProjectError> {
        debug_assert!(self.journal.is_plain());
        let journal = cache(&self.dir).join(JOURNAL);
        let new_files = cache(&self.dir).join(NEW_FILES);
        // One that is still there belongs to a save that wasn't finished. This save goes on
        // from what is on the disk now, so the disk must have that first. That can be half of
        // the other save, so there is always a journal from here on, this one's or that.
        let unfinished = journal.exists();
        let give_up = |path: &Path, e: io::Error| {
            clear_new_files(&self.dir, disk);
            let e = not_saved(path, &e);
            if unfinished { unfinished_save(e) } else { e }
        };
        if unfinished
            && let Ok(bytes) = std::fs::read(&journal)
            && let Some(j) = Journal::parse(&bytes).filter(Journal::is_plain)
        {
            Pending::of(&self.dir, &j)
                .flush(disk)
                .map_err(|e| give_up(&self.dir, e))?;
        }
        clear_new_files(&self.dir, disk);
        let puts: Vec<(usize, &Put)> = self.journal.files.iter().enumerate().collect();
        let staged = |i: usize| new_files.join(i.to_string());
        atomic::each(&puts, |(i, f)| {
            disk.write(&staged(*i), f.new.as_bytes())
                .map_err(|e| (at(&self.dir, &f.path), e))
        })
        .map_err(|(p, e)| give_up(&p, e))?;
        if let Err(e) = disk.commit(&journal, &self.journal.to_bytes(), unfinished) {
            let e = give_up(&journal, e);
            // It may be there all the same.
            return Err(match unfinished || disk.remove(&journal).is_ok() {
                true => e,
                false => unfinished_save(e),
            });
        }

        let (manifest, rest) = puts.split_last().expect("a save writes the manifest");
        let place = |(i, f): &(usize, &Put)| {
            let to = at(&self.dir, &f.path);
            disk.rename(&staged(*i), &to).map_err(|e| (to, e))
        };
        let placed = atomic::each(rest, place)
            .and_then(|()| {
                atomic::each(&self.journal.remove, |(p, _)| {
                    let p = at(&self.dir, p);
                    disk.remove(&p).map_err(|e| (p, e))
                })
            })
            .and_then(|()| place(manifest));
        if let Err((path, e)) = placed {
            let e = not_saved(&path, &e);
            return Err(match !unfinished && self.undo(disk).is_ok() {
                true => e,
                false => unfinished_save(e),
            });
        }
        remove_spare(&self.dir, &self.journal, disk);
        clear_new_files(&self.dir, disk);
        Ok(Pending::of(&self.dir, &self.journal))
    }

    /// Puts back what the files held, and then forgets the save.
    fn undo(&self, disk: &dyn Disk) -> io::Result<()> {
        // First, for the room they take.
        let new_files = cache(&self.dir).join(NEW_FILES);
        clear_new_files(&self.dir, disk);
        let paths = (self.journal.files.iter().map(|f| &f.path))
            .chain(self.journal.remove.iter().map(|(p, _)| p));
        let all: Vec<_> = paths.zip(&self.old).enumerate().collect();
        atomic::each(&all, |(i, (path, old))| {
            let path = at(&self.dir, path);
            let now = std::fs::read(&path).ok();
            match old {
                _ if now == **old => Ok(()),
                Some(old) => {
                    let staged = new_files.join(i.to_string());
                    disk.write(&staged, old)?;
                    disk.rename(&staged, &path)
                }
                None => disk.remove(&path),
            }
        })?;
        clear_new_files(&self.dir, disk);
        Pending::of(&self.dir, &self.journal).settle(disk)
    }
}

fn unfinished_save(e: ProjectError) -> ProjectError {
    match e {
        ProjectError::NotSaved { why, .. } => ProjectError::SaveUnfinished { why },
        e => e,
    }
}

fn remove_spare(dir: &Path, journal: &Journal, disk: &dyn Disk) {
    for p in &journal.spare {
        let p = at(dir, p);
        let done = match p.is_dir() {
            true => disk.remove_dir(&p),
            false => disk.remove(&p),
        };
        if let Err(e) = done {
            tracing::warn!("could not delete {}: {e}", p.display());
        }
    }
}

/// A save whose files are in place and may not have reached the disk. Its journal is there
/// until they have.
pub(crate) struct Pending {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
    journal: PathBuf,
}

impl Pending {
    fn of(dir: &Path, journal: &Journal) -> Self {
        let files: Vec<PathBuf> = journal.files.iter().map(|f| at(dir, &f.path)).collect();
        let gone = (journal.remove.iter().map(|(p, _)| p)).chain(&journal.spare);
        let gone: Vec<PathBuf> = gone.map(|p| at(dir, p)).collect();
        // A new page's folder has its name in the folder above, and so on.
        let mut dirs = atomic::folders(files.iter().chain(&gone));
        for i in 0..dirs.len() {
            let above = dirs[i]
                .ancestors()
                .skip(1)
                .take_while(|d| d.starts_with(dir));
            let above: Vec<PathBuf> = above.map(Path::to_path_buf).collect();
            dirs.extend(above);
        }
        dirs.sort();
        dirs.dedup();
        Self {
            files,
            dirs,
            journal: cache(dir).join(JOURNAL),
        }
    }

    fn flush(&self, disk: &dyn Disk) -> io::Result<()> {
        disk.flush(&self.files, &self.dirs)
    }

    /// Step 4. When it fails the journal stays, and the next save or open does it again.
    pub fn settle(&self, disk: &dyn Disk) -> io::Result<()> {
        self.flush(disk)?;
        disk.remove(&self.journal)
    }
}

/// Whether a save of this project was stopped before it was done, or hasn't settled.
pub(crate) fn is_pending(dir: &Path) -> bool {
    cache(dir).join(JOURNAL).exists()
}

/// Finishes a save that was stopped. Call it with the project's lock held. Gives a warning
/// when the project's files have changed since, and then leaves them alone.
pub(crate) fn recover(dir: &Path, disk: &dyn Disk) -> Result<Option<String>, ProjectError> {
    let path = cache(dir).join(JOURNAL);
    clear_new_files(dir, disk);
    let bytes = match atomic::retry(|| std::fs::read(&path)) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(ProjectError::Io { path, source }),
    };
    let failed = |p: &Path, e: io::Error| ProjectError::NotRecovered {
        why: atomic::explain(p, &e),
    };
    let Some(journal) = Journal::parse(&bytes).filter(Journal::is_plain) else {
        // Cut off, so that save never got to the project's files.
        tracing::warn!("{} is damaged and was deleted", path.display());
        disk.remove(&path).map_err(|e| failed(&path, e))?;
        return Ok(None);
    };
    let paths = (journal.files.iter().map(|f| &f.path))
        .chain(journal.remove.iter().map(|(p, _)| p))
        .chain(&journal.spare);
    if let Some(p) = leads_out(dir, paths) {
        return Err(ProjectError::NotRecovered {
            why: leads_out_why(&p),
        });
    }
    let mut missing: Vec<&Put> = Vec::new();
    let mut changed_since = false;
    for f in &journal.files {
        let to = at(dir, &f.path);
        let now = match atomic::retry(|| std::fs::read(&to)) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(failed(&to, e)),
        };
        let Some(now) = now else {
            missing.push(f);
            continue;
        };
        if now == f.new.as_bytes() {
            continue;
        }
        let part = f.new.as_bytes().starts_with(&now);
        if Some(mark(&now)) != f.old && !part && !is_cut_off(&to, &now) {
            changed_since = true;
        }
        missing.push(f);
    }
    let removed = |(p, was): &(String, u64)| match std::fs::read(at(dir, p)) {
        Ok(now) => mark(&now) == *was,
        Err(_) => true,
    };
    changed_since |= !journal.remove.iter().all(removed);
    if changed_since {
        // A later save than this one was completed: this one is history.
        let now = at(dir, &journal.files[journal.files.len() - 1].path);
        let generation = std::fs::read(&now).ok().and_then(|b| {
            let m: serde_json::Value = serde_json::from_slice(&b).ok()?;
            m.get("generation")?.as_u64()
        });
        if generation.is_some_and(|g| g > journal.generation) {
            disk.remove(&path).map_err(|e| failed(&path, e))?;
            return Ok(None);
        }
        let left = cache(dir).join(LEFT);
        disk.rename(&path, &left).map_err(|e| failed(&path, e))?;
        return Ok(Some(format!(
            "The last save of this project was interrupted, and its files have changed since, \
             so charted left them as they are. What that save would have written is in {}.",
            left.display()
        )));
    }
    let new_files = cache(dir).join(NEW_FILES);
    for (i, f) in missing.iter().enumerate() {
        let to = at(dir, &f.path);
        let staged = new_files.join(i.to_string());
        disk.write(&staged, f.new.as_bytes())
            .and_then(|()| disk.rename(&staged, &to))
            .map_err(|e| failed(&to, e))?;
    }
    for (p, _) in &journal.remove {
        let p = at(dir, p);
        disk.remove(&p).map_err(|e| failed(&p, e))?;
    }
    remove_spare(dir, &journal, disk);
    clear_new_files(dir, disk);
    Pending::of(dir, &journal)
        .settle(disk)
        .map_err(|e| failed(dir, e))?;
    if !missing.is_empty() {
        tracing::info!("finished an interrupted save of {}", dir.display());
    }
    Ok(None)
}

/// Whether these aren't contents anybody wrote, but what a power cut leaves of a new file:
/// nothing, zeros, or a part.
fn is_cut_off(path: &Path, bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return true;
    };
    if text.trim().is_empty() || text.contains('\0') {
        return true;
    }
    let ends = |e: &str| path.extension().is_some_and(|x| x == e);
    if ends("json") || ends(MANIFEST_EXT) {
        return serde_json::from_str::<serde_json::Value>(text).is_err();
    }
    ends("yaml") && charted_ossie::read_str(text).is_err()
}

#[cfg(test)]
mod tests;
