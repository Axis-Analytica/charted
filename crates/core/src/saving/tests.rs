//! Saves stopped at every step: by charted ending, by an error, and by a power cut that
//! loses any of what the disk hadn't been waited for.

use super::*;
use crate::project::Project;
use charted_compiler::steps::{Query, Source};
use charted_model::{Page, PageSettings, Visual};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A step a save took.
#[derive(Debug, Clone)]
enum Step {
    Write(PathBuf, Vec<u8>),
    Rename(PathBuf, PathBuf),
    Remove(PathBuf),
    RemoveDir(PathBuf),
    Flush(Vec<PathBuf>, Vec<PathBuf>),
    Commit(PathBuf, Vec<u8>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fault {
    /// Nothing works from this step on: charted has ended.
    Ended,
    /// This step alone fails, as on a full disk or for a file in use.
    Once(io::ErrorKind),
    /// This and everything after it fails.
    Always(io::ErrorKind),
}

/// The real disk, except that it never waits, notes every step, and fails from one on.
struct Watched {
    steps: Mutex<Vec<Step>>,
    count: AtomicUsize,
    fault: Option<(usize, Fault)>,
}

impl Watched {
    fn new(fault: Option<(usize, Fault)>) -> Self {
        Self {
            steps: Default::default(),
            count: Default::default(),
            fault,
        }
    }

    fn step(&self, step: Step, f: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        let n = self.count.fetch_add(1, Ordering::SeqCst);
        match self.fault {
            Some((at, Fault::Ended)) if n >= at => return Err(io::Error::other("ended")),
            Some((at, Fault::Once(k))) if n == at => return Err(k.into()),
            Some((at, Fault::Always(k))) if n >= at => return Err(k.into()),
            _ => {}
        }
        // One step at a time, so that the notes are in the order things happened.
        let mut steps = self.steps.lock().unwrap();
        f()?;
        steps.push(step);
        Ok(())
    }
}

impl Disk for Watched {
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.step(Step::Write(path.into(), bytes.into()), || {
            Real.write(path, bytes)
        })
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        let bytes = std::fs::read(from)?;
        self.step(Step::Write(to.into(), bytes), || Real.copy(from, to))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.step(Step::Rename(from.into(), to.into()), || {
            Real.rename(from, to)
        })
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        self.step(Step::Remove(path.into()), || Real.remove(path))
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        if !path.exists() {
            return Ok(());
        }
        self.step(Step::RemoveDir(path.into()), || Real.remove_dir(path))
    }
    fn flush(&self, files: &[PathBuf], dirs: &[PathBuf]) -> io::Result<()> {
        self.step(Step::Flush(files.into(), dirs.into()), || Ok(()))
    }
    fn commit(&self, path: &Path, bytes: &[u8], _: bool) -> io::Result<()> {
        self.step(Step::Commit(path.into(), bytes.into()), || {
            Real.write(path, bytes)
        })
    }
}

fn visual(id: &str, x: f64) -> Visual {
    let json = serde_json::json!({
        "id": id,
        "visualType": "card",
        "position": { "x": x, "y": 0.0, "width": 100.0, "height": 80.0, "z": 0 },
    });
    serde_json::from_value(json).unwrap()
}

fn page(id: &str, visuals: Vec<Visual>) -> Page {
    Page {
        id: id.into(),
        settings: PageSettings::named(id),
        visuals,
    }
}

fn query(table: &str, path: &str) -> Query {
    Query {
        id: table.into(),
        name: table.into(),
        table: table.into(),
        source: Source::Json { path: path.into() },
        steps: vec![],
        step_names: Default::default(),
        no_load: true,
        power_bi: None,
    }
}

/// A saved project, and the same with edits of every kind that a save writes.
fn edited(dir: &Path) -> (Project, Project) {
    let made = crate::project::create_empty(dir, "P").unwrap();
    let mut old = Project::open(&made).unwrap();
    old.model.report.pages = vec![
        page("one", vec![visual("a", 1.0), visual("b", 2.0)]),
        page("two", vec![visual("c", 3.0)]),
        page("three", vec![visual("d", 4.0)]),
    ];
    old.queries = vec![query("orders", "o.json"), query("people", "p.json")];
    old.save().unwrap();
    let old = Project::open(&made).unwrap();
    let mut new = old.clone();
    let pages = &mut new.model.report.pages;
    pages[0].visuals = vec![visual("a", 10.0), visual("new", 5.0)];
    pages[1].settings.name = "Renamed".into();
    pages.remove(2);
    pages.push(page("four", vec![visual("e", 6.0), visual("f", 7.0)]));
    new.queries = vec![query("orders", "other.json"), query("stores", "s.json")];
    new.model.description = Some("Edited".into());
    (old, new)
}

fn save(p: &Project, disk: &dyn Disk) -> Result<(), ProjectError> {
    let pending = p.plan_save()?.expect("something to save").carry_out(disk)?;
    let _ = pending.settle(disk);
    Ok(())
}

/// Every file under `dir`, by its path in it.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    files_but(dir, &[])
}

/// The same without files of these names: Windows lets nobody read a database that is open.
fn files_but(dir: &Path, not: &[&str]) -> BTreeMap<PathBuf, Vec<u8>> {
    fn add(d: &Path, dir: &Path, not: &[&str], out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            match e.path() {
                p if p.is_dir() => add(&p, dir, not, out),
                p if not.iter().any(|n| p.ends_with(n)) => {}
                p => {
                    let rel = p.strip_prefix(dir).unwrap().to_path_buf();
                    out.insert(rel, std::fs::read(&p).unwrap());
                }
            }
        }
    }
    let mut out = BTreeMap::new();
    add(dir, dir, not, &mut out);
    out
}

/// What git would see.
fn shared(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut f = files(dir);
    f.retain(|p, _| !p.starts_with(CACHE_DIR));
    f
}

/// Makes `dir` hold exactly these files.
fn set(dir: &Path, files: &BTreeMap<PathBuf, Vec<u8>>) {
    let _ = std::fs::remove_dir_all(dir);
    for (p, b) in files {
        let p = dir.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }
}

fn same(a: &Project, b: &Project) -> bool {
    a.model == b.model && a.queries == b.queries
}

/// How many steps a whole save takes, and which of them is the journal.
fn steps_of(p: &Project, dir: &Path) -> (usize, usize) {
    let before = files(dir);
    let disk = Watched::new(None);
    save(p, &disk).unwrap();
    set(dir, &before);
    let steps = disk.steps.into_inner().unwrap();
    let journal = (steps.iter()).position(|s| matches!(s, Step::Commit(..)));
    (steps.len(), journal.unwrap())
}

#[test]
fn charted_ending_at_any_step_leaves_all_or_nothing_of_a_save() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = edited(tmp.path());
    let before = files(&old.dir);
    let (steps, journal) = steps_of(&new, &old.dir);
    assert!(steps > 20, "{steps}");
    for at in 0..steps {
        set(&old.dir, &before);
        let done = save(&new, &Watched::new(Some((at, Fault::Ended))));
        let found = Project::open(&old.dir).unwrap();
        assert!(found.warnings.is_empty(), "{:?}", found.warnings);
        if at <= journal {
            assert!(done.is_err() && same(&found, &old), "step {at}");
            assert_eq!(shared(&old.dir), shared_of(&before), "step {at}");
        } else {
            assert!(same(&found, &new), "step {at}");
            assert_eq!(found.manifest.generation, old.manifest.generation + 1);
            // Finished for good: nothing of the save is left, and a save has nothing to do.
            assert!(!is_pending(&old.dir));
            assert!(!old.dir.join(CACHE_DIR).join(NEW_FILES).exists());
            assert!(found.plan_save().unwrap().is_none());
            assert!(!old.dir.join("report/pages/three").exists());
        }
    }
}

fn shared_of(files: &BTreeMap<PathBuf, Vec<u8>>) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut f = files.clone();
    f.retain(|p, _| !p.starts_with(CACHE_DIR));
    f
}

#[test]
fn a_step_that_fails_leaves_the_project_as_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = edited(tmp.path());
    let before = files(&old.dir);
    let (steps, journal) = steps_of(&new, &old.dir);
    for at in 0..steps {
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::ResourceBusy] {
            set(&old.dir, &before);
            match save(&new, &Watched::new(Some((at, Fault::Once(kind))))) {
                Ok(()) => {
                    // Only what does no harm: leftovers, and the wait at the end.
                    assert!(at < 2 || at > journal, "step {at}");
                    assert!(same(&Project::read(&old.dir).unwrap(), &new), "step {at}");
                }
                Err(e) => {
                    let text = e.to_string();
                    assert!(matches!(e, ProjectError::NotSaved { .. }), "{at}: {text}");
                    assert!(text.contains("as they were"), "{text}");
                    let why = ["the disk is full", "another program has"];
                    assert!(why.iter().any(|w| text.contains(w)), "{text}");
                    assert_eq!(shared(&old.dir), shared_of(&before), "step {at}");
                    assert!(!is_pending(&old.dir), "step {at}");
                }
            }
            // The next save goes through.
            if new.plan_save().unwrap().is_some() {
                save(&new, &Watched::new(None)).unwrap();
            }
            assert!(same(&Project::open(&old.dir).unwrap(), &new), "step {at}");
        }
    }
}

/// A file that stays locked can't be put back either. The save isn't lost, and the files
/// are never taken for a whole project.
#[test]
fn a_disk_that_stays_broken_leaves_a_save_to_finish() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = edited(tmp.path());
    let before = files(&old.dir);
    let (steps, journal) = steps_of(&new, &old.dir);
    let mut unfinished = 0;
    for at in 0..steps {
        let fail = || Watched::new(Some((at, Fault::Always(io::ErrorKind::ResourceBusy))));
        set(&old.dir, &before);
        let done = save(&new, &fail());
        if let Err(e @ ProjectError::SaveUnfinished { .. }) = &done {
            unfinished += 1;
            assert!(e.to_string().contains("next opened"), "{e}");
        }
        assert!(at <= journal || is_pending(&old.dir), "step {at}");
        // Opened again.
        let found = Project::open(&old.dir).unwrap();
        let want = if at <= journal { &old } else { &new };
        assert!(same(&found, want), "step {at}");

        // Or saved again, with one more edit, and stopped at each step of that.
        let mut newer = new.clone();
        newer.model.report.pages[0].visuals[0].position.x = 99.0;
        for again in 0..steps + 3 {
            let full = Fault::Once(io::ErrorKind::StorageFull);
            for fault in [Fault::Ended, full] {
                set(&old.dir, &before);
                let _ = save(&new, &fail());
                let done = save(&newer, &Watched::new(Some((again, fault))));
                let found = Project::open(&old.dir).unwrap();
                let ok = [&old, &new, &newer].iter().any(|p| same(&found, p));
                assert!(ok, "steps {at}, {again}");
                assert!(done.is_err() || same(&found, &newer), "steps {at}, {again}");
            }
        }
    }
    assert!(unfinished > 5, "{unfinished}");
}

/// What a power cut makes of a file's contents.
type Torn = dyn Fn(&[u8]) -> Vec<u8>;

/// What the disk holds after a power cut: the steps in order, without the ones in `lost`,
/// and with the contents of the files in `torn` cut off.
fn after_power_cut(
    before: &BTreeMap<PathBuf, Vec<u8>>,
    dir: &Path,
    steps: &[Step],
    lost: &dyn Fn(usize) -> bool,
    torn: &Torn,
) -> BTreeMap<PathBuf, Vec<u8>> {
    // Which steps the disk was waited for: a later flush named the file, or its folder.
    let sure = |n: usize| {
        // Where the contents written in step `n` went.
        let mut path = match &steps[n] {
            Step::Write(p, _) | Step::Rename(_, p) | Step::Remove(p) | Step::RemoveDir(p) => {
                p.clone()
            }
            Step::Flush(..) | Step::Commit(..) => return true,
        };
        let is_contents = matches!(steps[n], Step::Write(..));
        steps[n + 1..].iter().any(|s| match s {
            Step::Rename(from, to) if is_contents && *from == path => {
                path = to.clone();
                false
            }
            Step::Flush(files, _) if is_contents => files.contains(&path),
            Step::Flush(_, dirs) => dirs.iter().any(|d| Some(d.as_path()) == path.parent()),
            _ => false,
        })
    };
    let rel = |p: &Path| p.strip_prefix(dir).unwrap().to_path_buf();
    let mut now = before.clone();
    for (n, s) in steps.iter().enumerate() {
        let gone = lost(n) && !sure(n);
        match s {
            Step::Write(p, b) => {
                now.insert(rel(p), if gone { torn(b) } else { b.clone() });
            }
            Step::Commit(p, b) => {
                now.insert(rel(p), b.clone());
            }
            _ if gone => {}
            Step::Rename(from, to) => {
                if let Some(b) = now.remove(&rel(from)) {
                    now.insert(rel(to), b);
                }
            }
            Step::Remove(p) => {
                now.remove(&rel(p));
            }
            Step::RemoveDir(p) => now.retain(|q, _| !q.starts_with(rel(p))),
            Step::Flush(..) => {}
        }
    }
    now
}

#[test]
fn a_power_cut_at_any_step_leaves_all_or_nothing_of_a_save() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = edited(tmp.path());
    let before = files(&old.dir);
    let disk = Watched::new(None);
    save(&new, &disk).unwrap();
    let steps = disk.steps.into_inner().unwrap();
    let journal = (steps.iter())
        .position(|s| matches!(s, Step::Commit(..)))
        .unwrap();
    // A few of the ways a file can come out of it.
    let torn: [&Torn; 3] = [&|_| Vec::new(), &|b| vec![0; b.len()], &|b| {
        b[..b.len() / 2].to_vec()
    }];
    let mut seen = std::collections::HashSet::new();
    let mut check = |n: usize, lost: &dyn Fn(usize) -> bool, torn: &Torn| {
        let now = after_power_cut(&before, &old.dir, &steps[..n], lost, torn);
        if !seen.insert((n > journal, format!("{now:?}"))) {
            return;
        }
        set(&old.dir, &now);
        let warning = recover(&old.dir, &Watched::new(None)).unwrap();
        assert_eq!(warning, None, "cut after {n} steps");
        let found = Project::read(&old.dir).unwrap();
        let want = if n > journal { &new } else { &old };
        assert!(same(&found, want), "cut after {n} steps");
    };
    let mut random = 1u64;
    for n in 0..=steps.len() {
        for torn in torn {
            check(n, &|_| false, torn);
            check(n, &|_| true, torn);
            for one in 0..n {
                check(n, &|i| i == one, torn);
                check(n, &|i| i != one, torn);
            }
            for _ in 0..20 {
                random = random
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let bits = random >> 13;
                check(n, &|i| bits >> (i % 50) & 1 == 1, torn);
            }
        }
    }
    assert!(seen.len() > 200, "{}", seen.len());
    // While the journal is being written: its name with a part of it, and the new files.
    let Step::Commit(path, bytes) = &steps[journal] else {
        unreachable!()
    };
    for torn in torn {
        let mut now = after_power_cut(&before, &old.dir, &steps[..journal], &|_| false, torn);
        now.insert(path.strip_prefix(&old.dir).unwrap().into(), torn(bytes));
        set(&old.dir, &now);
        assert!(same(&Project::open(&old.dir).unwrap(), &old));
    }
}

#[test]
fn finishing_a_save_can_itself_be_stopped() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = edited(tmp.path());
    let before = files(&old.dir);
    let (_, journal) = steps_of(&new, &old.dir);
    // Right after the journal: everything is left to do.
    let _ = save(&new, &Watched::new(Some((journal + 1, Fault::Ended))));
    let stopped = files(&old.dir);
    for at in 0.. {
        set(&old.dir, &stopped);
        let disk = Watched::new(Some((at, Fault::Ended)));
        let first = recover(&old.dir, &disk);
        assert!(same(&Project::open(&old.dir).unwrap(), &new), "step {at}");
        if first.is_ok() {
            assert!(at > 10, "{at}");
            break;
        }
        assert!(first.unwrap_err().to_string().contains("interrupted"));
    }
    // Where the disk can't be written to, the project doesn't open half saved.
    set(&old.dir, &stopped);
    let full = Watched::new(Some((0, Fault::Always(io::ErrorKind::StorageFull))));
    let e = recover(&old.dir, &full).unwrap_err().to_string();
    assert!(e.contains("the disk is full"), "{e}");
    let _ = before;
}

#[test]
fn files_changed_after_an_interrupted_save_are_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = edited(tmp.path());
    // All in place, but the journal is still there.
    let unsettled = |p: &Project| {
        let plan = p.plan_save().unwrap().unwrap();
        plan.carry_out(&Watched::new(None)).unwrap();
    };
    unsettled(&new);
    assert!(is_pending(&old.dir));
    // Say, another version was checked out from git.
    let file = old.dir.join("report/pages/two/page.json");
    let other = std::fs::read_to_string(&file)
        .unwrap()
        .replace("Renamed", "By hand");
    std::fs::write(&file, &other).unwrap();
    let found = Project::open(&old.dir).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), other);
    assert_eq!(found.warnings.len(), 1);
    assert!(found.warnings[0].contains(LEFT), "{}", found.warnings[0]);
    assert!(old.dir.join(CACHE_DIR).join(LEFT).exists());
    // Said once.
    assert!(Project::open(&old.dir).unwrap().warnings.is_empty());

    // A journal that a later save came after says nothing: that one was completed.
    unsettled(&new);
    let journal = old.dir.join(CACHE_DIR).join(JOURNAL);
    let kept = std::fs::read(&journal).unwrap();
    let mut p = Project::open(&old.dir).unwrap();
    for x in [20.0, 30.0] {
        p.model.report.pages[0].visuals[0].position.x = x;
        p.save().unwrap();
    }
    std::fs::write(&journal, kept).unwrap();
    let found = Project::open(&old.dir).unwrap();
    assert!(found.warnings.is_empty() && same(&found, &p));
    assert!(!journal.exists());
}

#[test]
fn a_journal_from_someone_else_reaches_nothing_outside_the_project() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = crate::project::create_empty(tmp.path(), "P").unwrap();
    let before = shared(&dir);
    let put = |path: &str| Put {
        path: path.into(),
        old: None,
        new: "{}".into(),
    };
    let evil = [
        "../escaped.json",
        "queries/../../escaped.json",
        "/tmp/escaped.json",
        "report/../../escaped.json",
        "data/orders.csv",
        ".git/hooks/pre-commit",
        ".cache/agent/settings.json",
        "queries/run.sh",
        "",
    ];
    for path in evil {
        for removes in [false, true] {
            let mut j = Journal {
                generation: 2,
                files: vec![put("P.charted")],
                remove: vec![],
                spare: vec![],
            };
            match removes {
                true => j.spare.push(path.into()),
                false => j.files.insert(0, put(path)),
            }
            std::fs::write(dir.join(CACHE_DIR).join(JOURNAL), j.to_bytes()).unwrap();
            Project::open(&dir).unwrap();
            assert_eq!(shared(&dir), before, "{path}");
            assert!(!is_pending(&dir));
        }
    }
    assert!(!tmp.path().join("escaped.json").exists());
}

#[test]
fn a_journal_that_was_cut_off_is_dropped() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = edited(tmp.path());
    let before = files(&old.dir);
    let journal = new.plan_save().unwrap().unwrap().journal.to_bytes();
    for n in [0, 1, 20, 40, journal.len() / 2, journal.len() - 1] {
        set(&old.dir, &before);
        std::fs::create_dir_all(old.dir.join(CACHE_DIR)).unwrap();
        std::fs::write(old.dir.join(CACHE_DIR).join(JOURNAL), &journal[..n]).unwrap();
        assert!(same(&Project::open(&old.dir).unwrap(), &old), "{n}");
        assert!(!is_pending(&old.dir));
    }
}

#[test]
fn a_save_of_nothing_new_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, _) = edited(tmp.path());
    let before = files(&old.dir);
    let mut p = old.clone();
    assert!(p.save().unwrap().is_empty());
    assert_eq!(files(&old.dir), before);
    assert_eq!(p.manifest.generation, old.manifest.generation);
    // The manifest alone changed.
    p.manifest.name = "Q".into();
    assert_eq!(p.save().unwrap(), std::slice::from_ref(&old.manifest_path));
    assert_eq!(Project::open(&old.dir).unwrap().manifest.name, "Q");
}

#[test]
fn a_large_save_waits_for_the_disk_a_few_times_at_most() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, mut p) = edited(tmp.path());
    let many = (0..300)
        .map(|i| visual(&format!("v{i}"), i as f64))
        .collect();
    p.model.report.pages.push(page("large", many));
    let disk = Watched::new(None);
    save(&p, &disk).unwrap();
    let steps = disk.steps.into_inner().unwrap();
    let waits = (steps.iter()).filter(|s| matches!(s, Step::Commit(..) | Step::Flush(..)));
    assert_eq!(waits.count(), 2);
    assert!(steps.len() > 600);
}

#[test]
fn a_read_only_file_is_named_and_nothing_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, mut new) = edited(tmp.path());
    let before = shared(&old.dir);
    let file = old.dir.join("report/pages/one/visuals/a.json");
    let set_read_only = |on: bool| {
        let mut p = std::fs::metadata(&file).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(on);
        std::fs::set_permissions(&file, p).unwrap();
    };
    set_read_only(true);
    let e = new.save().unwrap_err().to_string();
    assert!(e.contains("a.json") && e.contains("read-only"), "{e}");
    assert_eq!(shared(&old.dir), before);
    // One that doesn't change is no matter.
    let mut other = old.clone();
    other.model.report.pages[1].settings.name = "Other".into();
    other.save().unwrap();
    set_read_only(false);
    new.save().unwrap();
    assert!(same(&Project::open(&old.dir).unwrap(), &new));
}

/// A file locked in the Finder looks writable until it is replaced.
#[cfg(target_os = "macos")]
#[test]
fn a_file_the_system_holds_on_to_undoes_the_save() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, mut new) = edited(tmp.path());
    let before = shared(&old.dir);
    let file = old.dir.join("P.charted");
    let path = std::ffi::CString::new(file.to_str().unwrap()).unwrap();
    // SAFETY: a path that ends in a zero, and flags of the system's.
    let lock = |flags| assert_eq!(unsafe { libc::chflags(path.as_ptr(), flags) }, 0);
    lock(libc::UF_IMMUTABLE);
    let e = new.save().unwrap_err();
    assert_eq!(shared(&old.dir), before);
    assert!(matches!(e, ProjectError::NotSaved { .. }), "{e}");
    assert!(!is_pending(&old.dir));
    lock(0);
    new.save().unwrap();
    assert!(same(&Project::open(&old.dir).unwrap(), &new));
}

/// OneDrive, Dropbox and virus scanners open a file for a moment, and Windows then lets
/// nobody replace it.
#[cfg(windows)]
#[test]
fn a_file_that_is_locked_for_a_moment_is_waited_for() {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let (old, mut new) = edited(tmp.path());
    let file = old.dir.join("report/pages/one/visuals/a.json");
    let open = || {
        let mut o = std::fs::OpenOptions::new();
        o.read(true).share_mode(0).open(&file).unwrap()
    };
    let held = open();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        drop(held);
    });
    new.save().unwrap();
    release.join().unwrap();
    assert!(same(&Project::open(&old.dir).unwrap(), &new));
    // One that stays locked is named.
    let held = open();
    new.model.report.pages[0].visuals[0].position.x = 77.0;
    let e = new.save().unwrap_err().to_string();
    assert!(
        e.contains("a.json") && e.contains("another program has"),
        "{e}"
    );
    drop(held);
    new.save().unwrap();
}

/// On a disk where "Orders" and "orders" are one file, the query's file isn't taken for
/// one that is left over.
#[test]
fn a_query_renamed_in_its_capitals_keeps_its_file() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, _) = edited(tmp.path());
    let mut p = old.clone();
    p.queries[0].table = "Orders".into();
    p.save().unwrap();
    let found = Project::open(&old.dir).unwrap();
    let mut tables: Vec<&str> = found.queries.iter().map(|q| q.table.as_str()).collect();
    tables.sort();
    assert_eq!(tables, ["Orders", "people"]);
}

mod exports {
    use super::*;
    use crate::interop::{PbipOptions, export_to};

    fn export(p: &Project, to: &Path, disk: &dyn Disk) -> Result<PathBuf, ProjectError> {
        let options = PbipOptions {
            with_data: true,
            // The same text wherever the export is.
            source_folder: Some("C:\\data".into()),
            theme: None,
        };
        export_to(p, to, &options, &Default::default(), disk)
    }

    /// Two states of a project with data files, and the exports of each.
    struct Fx {
        _tmp: tempfile::TempDir,
        to: PathBuf,
        old: Project,
        new: Project,
        old_files: BTreeMap<PathBuf, Vec<u8>>,
        new_files: BTreeMap<PathBuf, Vec<u8>>,
        /// What the newer leaves over the older: data of a query that is gone stays.
        over_files: BTreeMap<PathBuf, Vec<u8>>,
    }

    impl Fx {
        fn whole(&self, over: bool) -> &BTreeMap<PathBuf, Vec<u8>> {
            if over {
                &self.over_files
            } else {
                &self.new_files
            }
        }
    }

    fn fixture() -> Fx {
        let tmp = tempfile::tempdir().unwrap();
        let (old, mut new) = edited(tmp.path());
        for f in ["o.json", "p.json", "other.json", "s.json"] {
            std::fs::write(old.dir.join(f), format!("[{{\"of\": \"{f}\"}}]")).unwrap();
        }
        // An export leaves what only an earlier one had, so the newer has all of the old.
        new.model
            .report
            .pages
            .insert(2, old.model.report.pages[2].clone());
        new.model.report.pages[0].visuals.push(visual("b", 2.0));
        let to = tmp.path().join("export");
        let whole = |p: &Project| {
            let _ = std::fs::remove_dir_all(&to);
            export(p, &to, &Watched::new(None)).unwrap();
            files(&to)
        };
        let old_files = whole(&old);
        let new_files = whole(&new);
        let mut over_files = old_files.clone();
        over_files.extend(new_files.clone());
        let _ = std::fs::remove_dir_all(&to);
        Fx {
            _tmp: tmp,
            to,
            old,
            new,
            old_files,
            new_files,
            over_files,
        }
    }

    fn opens(files: &BTreeMap<PathBuf, Vec<u8>>) -> bool {
        files.keys().any(|p| {
            let p = p.to_string_lossy();
            p.ends_with(".pbip")
                || p.ends_with("definition.pbir")
                || p.ends_with("definition.pbism")
        })
    }

    /// What can be opened is whole: `files` has everything `whole` has.
    fn whole_but_for_openers(
        files: &BTreeMap<PathBuf, Vec<u8>>,
        whole: &BTreeMap<PathBuf, Vec<u8>>,
    ) -> bool {
        let opener = |p: &Path| opens(&BTreeMap::from([(p.to_path_buf(), vec![])]));
        (whole.iter())
            .filter(|(p, _)| !opener(p))
            .all(|(p, b)| files.get(p) == Some(b))
    }

    #[test]
    fn an_export_that_is_stopped_never_looks_whole() {
        let fx = fixture();
        assert!(opens(&fx.new_files));
        for over in [false, true] {
            for at in 0.. {
                let _ = std::fs::remove_dir_all(&fx.to);
                if over {
                    set(&fx.to, &fx.old_files);
                }
                let done = export(&fx.new, &fx.to, &Watched::new(Some((at, Fault::Ended))));
                let now = if fx.to.exists() {
                    files(&fx.to)
                } else {
                    Default::default()
                };
                // Taken away a file at a time, before anything else.
                let untouched = now.iter().all(|(p, b)| fx.old_files.get(p) == Some(b));
                assert!(
                    !opens(&now) || untouched || whole_but_for_openers(&now, fx.whole(over)),
                    "step {at}, over an earlier one: {over}"
                );
                if done.is_ok() {
                    assert!(now == *fx.whole(over) && at > 10);
                    break;
                }
            }
        }
    }

    #[test]
    fn a_power_cut_during_an_export_never_leaves_what_looks_whole() {
        let fx = fixture();
        for over in [false, true] {
            let before = if over {
                fx.old_files.clone()
            } else {
                Default::default()
            };
            let _ = std::fs::remove_dir_all(&fx.to);
            set(&fx.to, &before);
            let disk = Watched::new(None);
            export(&fx.new, &fx.to, &disk).unwrap();
            let steps = disk.steps.into_inner().unwrap();
            let zeros = |b: &[u8]| vec![0; b.len()];
            for n in 0..=steps.len() {
                let check = |lost: &dyn Fn(usize) -> bool| {
                    let now = after_power_cut(&before, &fx.to, &steps[..n], lost, &zeros);
                    // Until the earlier one has been taken away nothing else has begun.
                    let ok = !opens(&now)
                        || now.iter().all(|(p, b)| fx.old_files.get(p) == Some(b))
                        || whole_but_for_openers(&now, fx.whole(over));
                    assert!(ok, "cut after {n} of {} steps, over: {over}", steps.len());
                };
                check(&|_| false);
                check(&|_| true);
                for one in 0..n {
                    check(&|i| i == one);
                    check(&|i| i != one);
                }
            }
        }
    }

    #[test]
    fn an_export_that_fails_says_so_and_cleans_up_a_new_folder() {
        let fx = fixture();
        for at in 0.. {
            let _ = std::fs::remove_dir_all(&fx.to);
            let full = Watched::new(Some((at, Fault::Once(io::ErrorKind::StorageFull))));
            match export(&fx.new, &fx.to, &full) {
                Ok(_) => break,
                Err(e) => {
                    let e = e.to_string();
                    assert!(
                        e.contains("the disk is full") && e.contains("Nothing of it"),
                        "{e}"
                    );
                    assert!(!fx.to.exists(), "step {at}");
                }
            }
        }
        // Over an earlier one, with the user's own files in the folder.
        for at in 0.. {
            set(&fx.to, &fx.old_files);
            std::fs::write(fx.to.join("notes.txt"), "mine").unwrap();
            let full = Watched::new(Some((at, Fault::Once(io::ErrorKind::StorageFull))));
            let done = export(&fx.new, &fx.to, &full);
            assert_eq!(std::fs::read(fx.to.join("notes.txt")).unwrap(), b"mine");
            match done {
                Ok(_) => break,
                Err(e) => assert!(e.to_string().contains("isn't a complete export"), "{e}"),
            }
            // Again, once there is room.
            export(&fx.new, &fx.to, &Watched::new(None)).unwrap();
            std::fs::remove_file(fx.to.join("notes.txt")).unwrap();
            assert!(files(&fx.to) == fx.over_files, "step {at}");
        }
    }

    #[test]
    fn exporting_again_writes_only_what_changed() {
        let fx = fixture();
        export(&fx.old, &fx.to, &Watched::new(None)).unwrap();
        let again = Watched::new(None);
        export(&fx.old, &fx.to, &again).unwrap();
        assert!(again.steps.into_inner().unwrap().is_empty());
        let mut p = fx.old.clone();
        p.model.report.pages[0].visuals[0].position.x = 50.0;
        let one = Watched::new(None);
        export(&p, &fx.to, &one).unwrap();
        let steps = one.steps.into_inner().unwrap();
        let writes = steps
            .iter()
            .filter(|s| matches!(s, Step::Write(..)))
            .count();
        // The visual, and the three files that are opened.
        assert_eq!(writes, 4);
        // Into the project's own folder: its data is there already, and stays.
        let data = std::fs::read(fx.old.dir.join("o.json")).unwrap();
        export(&fx.old, &fx.old.dir, &Watched::new(None)).unwrap();
        assert_eq!(std::fs::read(fx.old.dir.join("o.json")).unwrap(), data);
    }
}

/// The app while a save is on the disk.
mod meanwhile {
    use super::*;
    use crate::api::{App, Request, handle};
    use std::sync::{Arc, Condvar};
    use std::time::{Duration, Instant};

    /// A disk that stops at the journal, before or after it, until it is let go on.
    #[derive(Default)]
    struct Gate {
        waiting: Mutex<(bool, bool)>,
        changed: Condvar,
        after: bool,
    }

    impl Gate {
        fn stop(&self) {
            let mut w = self.waiting.lock().unwrap();
            w.0 = true;
            self.changed.notify_all();
            drop(self.changed.wait_while(w, |w| !w.1).unwrap());
        }
        /// Waits until a save has come to the gate.
        fn reached(&self) {
            let w = self.waiting.lock().unwrap();
            drop(self.changed.wait_while(w, |w| !w.0).unwrap());
        }
        fn open(&self) {
            self.waiting.lock().unwrap().1 = true;
            self.changed.notify_all();
        }
    }

    impl Disk for Gate {
        fn commit(&self, path: &Path, bytes: &[u8], whole: bool) -> io::Result<()> {
            if self.after {
                Real.commit(path, bytes, whole)?;
            }
            self.stop();
            if self.after {
                Ok(())
            } else {
                Real.commit(path, bytes, whole)
            }
        }
    }

    fn rename(to: &str, app: &Mutex<App>) -> Request {
        let app = app.lock().unwrap();
        let page = &app.session().unwrap().project.model.report.pages[0];
        Request::Commit {
            label: "Rename page".into(),
            changes: vec![charted_model::Change::SetPage {
                page: page.id.clone(),
                settings: PageSettings::named(to),
            }],
        }
    }

    fn name(p: &Project) -> &str {
        &p.model.report.pages[0].settings.name
    }

    /// An open project with an edit, whose saves go through `gate`.
    fn open(tmp: &Path, gate: &Arc<Gate>) -> (Arc<Mutex<App>>, PathBuf) {
        let mut app = App::new(tmp.join("state"));
        app.handle(Request::NewProject {
            name: "P".into(),
            dir: Some(tmp.display().to_string()),
        })
        .unwrap();
        app.session_mut().unwrap().save_to(gate.clone());
        let app = Arc::new(Mutex::new(app));
        handle(&app, rename("First", &app)).unwrap();
        (app, tmp.join("P"))
    }

    fn start(app: &Arc<Mutex<App>>, r: Request) -> std::thread::JoinHandle<Option<bool>> {
        let app = app.clone();
        std::thread::spawn(move || {
            let state = handle(&app, r).unwrap_or_else(|e| panic!("{}", e.message));
            state.project.map(|p| p.dirty)
        })
    }

    #[test]
    fn edits_go_on_during_a_save_and_count_as_unsaved() {
        let tmp = tempfile::tempdir().unwrap();
        let gate = Arc::new(Gate::default());
        let (app, dir) = open(tmp.path(), &gate);
        let save = start(&app, Request::Save);
        gate.reached();
        let since = Instant::now();
        let state = handle(&app, rename("Second", &app)).unwrap();
        assert!(state.project.unwrap().dirty);
        handle(&app, Request::State).unwrap();
        assert!(since.elapsed() < Duration::from_secs(5));
        assert!(app.lock().unwrap().working().is_some());
        // Another save waits for this one, and has the edit.
        let again = start(&app, Request::Save);
        std::thread::sleep(Duration::from_millis(50));
        assert!(!again.is_finished() && !save.is_finished());
        gate.open();
        // With the edit made meanwhile still to save, or saved by the second.
        save.join().unwrap();
        assert_eq!(again.join().unwrap(), Some(false));
        assert_eq!(name(&Project::open(&dir).unwrap()), "Second");
        let state = handle(&app, Request::State).unwrap();
        assert!(!state.project.unwrap().dirty);
    }

    #[test]
    fn a_save_leaves_later_edits_unsaved_and_recoverable() {
        for after in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let gate = Arc::new(Gate {
                after,
                ..Default::default()
            });
            let (app, dir) = open(tmp.path(), &gate);
            let save = start(&app, Request::Save);
            gate.reached();
            handle(&app, rename("Second", &app)).unwrap();
            // The recovery file is written behind the edit.
            let recovery = dir.join(".cache/recovery.json");
            let since = Instant::now();
            while !std::fs::read_to_string(&recovery).is_ok_and(|t| t.contains("Second")) {
                assert!(since.elapsed() < Duration::from_secs(20));
                std::thread::sleep(Duration::from_millis(5));
            }
            // As a power cut would leave it now: opened elsewhere, as this one is locked.
            let there = tmp.path().join("copy");
            let left = files_but(&dir, &["data.duckdb", "data.duckdb.wal"]);
            set(&there, &left);
            let mut s = crate::Session::open(&there).unwrap();
            assert_eq!(name(&s.project), if after { "First" } else { "Page 1" });
            assert!(s.snapshot().unwrap().recovery.is_some(), "after: {after}");
            s.restore_recovery().unwrap();
            assert_eq!(name(&s.project), "Second");
            drop(s);
            gate.open();
            assert_eq!(save.join().unwrap(), Some(true));
            assert_eq!(name(&Project::open(&dir).unwrap()), "First");
            // Closed without saving: offered again, on top of the save.
            handle(&app, Request::CloseProject).unwrap();
            let s = crate::Session::open(&dir).unwrap();
            assert!(s.snapshot().unwrap().recovery.is_some());
        }
    }

    #[test]
    fn closing_and_opening_wait_for_the_save() {
        let tmp = tempfile::tempdir().unwrap();
        let gate = Arc::new(Gate::default());
        let (app, dir) = open(tmp.path(), &gate);
        let save = start(&app, Request::Save);
        gate.reached();
        let close = start(&app, Request::CloseProject);
        std::thread::sleep(Duration::from_millis(100));
        assert!(!close.is_finished());
        assert!(app.lock().unwrap().session().is_some());
        // Nobody else gets the project before that.
        assert!(dir.join(".cache/lock").exists());
        gate.open();
        assert_eq!(save.join().unwrap(), Some(false));
        assert_eq!(close.join().unwrap(), None);
        assert!(!dir.join(".cache/lock").exists() && !is_pending(&dir));
        assert_eq!(name(&Project::open(&dir).unwrap()), "First");
    }

    /// A caller that has the app to itself, while a save of another thread's is under way.
    #[test]
    fn a_request_that_holds_the_app_waits_without_blocking_the_save() {
        let tmp = tempfile::tempdir().unwrap();
        let gate = Arc::new(Gate::default());
        let (app, dir) = open(tmp.path(), &gate);
        let save = start(&app, Request::Save);
        gate.reached();
        let opener = gate.clone();
        let mut held = app.lock().unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            opener.open();
        });
        let state = held.handle(Request::Save).unwrap();
        assert!(!state.project.unwrap().dirty);
        held.handle(Request::CloseProject).unwrap();
        drop(held);
        save.join().unwrap();
        assert_eq!(name(&Project::open(&dir).unwrap()), "First");
    }

    #[test]
    fn a_save_that_fails_keeps_the_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let (app, dir) = open(tmp.path(), &Default::default());
        let fail = |at, fault| {
            let disk = Arc::new(Watched::new(Some((at, fault))));
            app.lock().unwrap().session_mut().unwrap().save_to(disk);
            handle(&app, Request::Save).unwrap_err()
        };
        let full = Fault::Once(io::ErrorKind::StorageFull);
        let e = fail(1, full);
        assert!(e.message.contains("the disk is full"), "{}", e.message);
        let state = handle(&app, Request::State).unwrap();
        assert!(state.project.unwrap().dirty);
        // One that is left to finish, then an edit: the edit is on top of what is finished.
        let e = fail(4, Fault::Always(io::ErrorKind::ResourceBusy));
        assert!(e.message.contains("next opened"), "{}", e.message);
        handle(&app, rename("Later", &app)).unwrap();
        handle(&app, Request::CloseProject).unwrap();
        let s = crate::Session::open(&dir).unwrap();
        assert_eq!(name(&s.project), "First");
        assert!(s.snapshot().unwrap().recovery.is_some());
    }

    fn csv(tmp: &Path) -> Vec<Query> {
        let path = tmp.join("real.csv");
        std::fs::write(&path, "Name\nAgnete Real-Person\n").unwrap();
        let source = Source::Csv {
            path: path.display().to_string(),
            delimiter: None,
            header: true,
            encoding: None,
            decimal: None,
        };
        vec![Query {
            source,
            no_load: false,
            ..query("people", "")
        }]
    }

    /// Whether an agent may see the rows hangs on this. It must not say yes for a moment
    /// longer because a save, which has the made-up project, is still under way.
    #[test]
    fn real_rows_that_come_during_a_save_are_real_at_once() {
        let tmp = tempfile::tempdir().unwrap();
        let gate = Arc::new(Gate::default());
        let (app, dir) = open(tmp.path(), &gate);
        let schema = crate::madeup::read("People: Name text\nPets: Name text").schema;
        app.lock().unwrap().add_schema(&schema).unwrap();
        assert_eq!(app.lock().unwrap().all_made_up(), Ok(()));
        let save = start(&app, Request::Save);
        gate.reached();
        let before = app.lock().unwrap().revision();
        assert_eq!(app.lock().unwrap().all_made_up(), Ok(()));
        // As the agent's tools: nothing looked at from here to there may be given out.
        let queries = csv(tmp.path());
        let state = handle(&app, Request::ApplyQueries { queries }).unwrap();
        assert!(!state.project.unwrap().all_made_up);
        let real = |app: &Mutex<App>| {
            let app = app.lock().unwrap();
            assert!(app.all_made_up().is_err() && app.revision() > before);
        };
        real(&app);
        gate.open();
        // The save's answer has the project as it is now, not as it saved it.
        assert_eq!(save.join().unwrap(), Some(true));
        real(&app);
        assert_eq!(Project::open(&dir).unwrap().queries.len(), 2);
    }

    /// The window takes the newer of two answers, so each change has a number of its own.
    #[test]
    fn every_change_during_a_save_counts_the_revision_up() {
        let tmp = tempfile::tempdir().unwrap();
        let gate = Arc::new(Gate::default());
        let (app, _) = open(tmp.path(), &gate);
        let other = app.clone();
        let save = std::thread::spawn(move || {
            handle(&other, Request::Save).unwrap_or_else(|e| panic!("{}", e.message))
        });
        gate.reached();
        let mut last = app.lock().unwrap().revision();
        for i in 0..5 {
            let r = handle(&app, rename(&format!("Name {i}"), &app)).unwrap();
            assert!(r.revision > last);
            last = r.revision;
        }
        handle(&app, Request::Undo).unwrap();
        gate.open();
        let saved = save.join().unwrap();
        assert!(saved.revision > last + 1);
        assert!(saved.project.unwrap().dirty);
        assert_eq!(saved.revision, app.lock().unwrap().revision());
    }

    /// Projects are made up without the app's lock, so two can be at the same settings.
    #[test]
    fn what_is_made_up_side_by_side_is_all_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let app = Arc::new(Mutex::new(App::new(tmp.path().join("state"))));
        std::thread::scope(|s| {
            for i in 0..8 {
                let state = tmp.path().join("state");
                s.spawn(move || crate::invented::remember(&state, &[format!("print {i}")]));
            }
        });
        let schema = crate::madeup::read("People: Name text").schema;
        let r = Request::StartFromSchema {
            name: "Made".into(),
            dir: Some(tmp.path().display().to_string()),
            schema,
            template: None,
        };
        let state = handle(&app, r).unwrap_or_else(|e| panic!("{}", e.message));
        assert!(state.project.unwrap().all_made_up);
        let kept = std::fs::read_to_string(tmp.path().join("state/made-up.json")).unwrap();
        assert!(
            (0..8).all(|i| kept.contains(&format!("print {i}"))),
            "{kept}"
        );
    }
}

/// A report whose index isn't there (a folder half synchronised) isn't an empty report:
/// the next save must not delete its pages.
#[test]
fn a_missing_report_index_never_costs_the_pages() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, _) = edited(tmp.path());
    let index = old.dir.join("report/report.json");
    let text = std::fs::read(&index).unwrap();
    let pages = |f: BTreeMap<PathBuf, Vec<u8>>| {
        let of = |p: &PathBuf| p.starts_with("report/pages");
        f.into_iter()
            .filter(|(p, _)| of(p))
            .collect::<BTreeMap<_, _>>()
    };
    let before = pages(shared(&old.dir));
    assert!(!before.is_empty());
    std::fs::remove_file(&index).unwrap();
    let opened = Project::open(&old.dir);
    std::fs::write(&index, &text).unwrap();
    // Refusing to open it, or to save it, is fine too.
    if let Ok(mut p) = opened {
        p.model.description = Some("Edited".into());
        let _ = p.save();
    }
    assert_eq!(pages(shared(&old.dir)), before);
}

/// Folders of the project that are links lead a recovery nowhere else.
#[cfg(unix)]
#[test]
fn a_recovery_follows_no_link_out_of_the_project() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = crate::project::create_empty(tmp.path(), "P").unwrap();
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(outside.join("P1")).unwrap();
    std::fs::write(outside.join("P1/keep.txt"), "mine").unwrap();
    std::fs::write(outside.join("page.json"), "mine").unwrap();
    std::fs::create_dir_all(dir.join("report")).unwrap();
    let _ = std::fs::remove_dir_all(dir.join("report/pages"));
    std::os::unix::fs::symlink(&outside, dir.join("report/pages")).unwrap();
    let before = files(&outside);
    let manifest = std::fs::read_to_string(dir.join("P.charted")).unwrap();
    let put = |path: &str, new: &str| Put {
        path: path.into(),
        old: None,
        new: new.into(),
    };
    let j = Journal {
        generation: 1,
        files: vec![
            put("report/pages/new.json", "{}"),
            put("P.charted", &manifest),
        ],
        remove: vec![("report/pages/page.json".into(), mark(b"mine"))],
        spare: vec!["report/pages/P1".into()],
    };
    std::fs::create_dir_all(dir.join(CACHE_DIR)).unwrap();
    std::fs::write(dir.join(CACHE_DIR).join(JOURNAL), j.to_bytes()).unwrap();
    let _ = Project::open(&dir);
    assert_eq!(files(&outside), before);
}

/// The same for a file that comes back later: the queries' folder, and a visual's file.
#[test]
fn files_that_were_missing_when_the_project_opened_are_not_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, _) = edited(tmp.path());
    for path in ["queries/orders.json", "report/pages/one/visuals/a.json"] {
        let file = old.dir.join(path);
        let text = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        let mut p = Project::open(&old.dir).unwrap();
        std::fs::write(&file, &text).unwrap();
        p.model.description = Some(format!("Without {path}"));
        p.save().unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), text, "{path}");
    }
    let warned = Project::open(&old.dir).unwrap();
    assert!(warned.queries.iter().any(|q| q.table == "orders"));
}

/// A visual whose file is missing is named when the project opens.
#[test]
fn a_missing_visual_is_named() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, _) = edited(tmp.path());
    std::fs::remove_file(old.dir.join("report/pages/one/visuals/a.json")).unwrap();
    let p = Project::open(&old.dir).unwrap();
    assert!(
        p.warnings.iter().any(|w| w.contains("a.json")),
        "{:?}",
        p.warnings
    );
}

/// A project with no report yet still opens.
#[test]
fn a_project_without_a_report_opens() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = crate::project::create_empty(tmp.path(), "P").unwrap();
    std::fs::remove_dir_all(dir.join("report")).unwrap();
    assert!(Project::open(&dir).unwrap().model.report.pages.is_empty());
}

/// An ordinary save doesn't write through a link that leaves the project either, and a
/// project that is itself reached through one saves as ever.
#[cfg(unix)]
#[test]
fn a_save_follows_no_link_out_of_the_project() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, mut new) = edited(tmp.path());
    let outside = tmp.path().join("outside");
    std::fs::rename(old.dir.join("report/pages"), &outside).unwrap();
    std::os::unix::fs::symlink(&outside, old.dir.join("report/pages")).unwrap();
    let before = files(&outside);
    let e = new.save().unwrap_err().to_string();
    assert!(e.contains("outside the project"), "{e}");
    assert_eq!(files(&outside), before);

    std::fs::remove_file(old.dir.join("report/pages")).unwrap();
    std::fs::rename(&outside, old.dir.join("report/pages")).unwrap();
    let link = tmp.path().join("link");
    std::os::unix::fs::symlink(&old.dir, &link).unwrap();
    let mut p = Project::open(&link).unwrap();
    p.model.description = Some("Through a link".into());
    p.save().unwrap();
    assert!(same(&Project::open(&old.dir).unwrap(), &p));
}

/// The files a save puts aside are the only ones cleared, whatever folder is in their place.
#[cfg(unix)]
#[test]
fn clearing_up_follows_no_link() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = edited(tmp.path());
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("keep.txt"), "mine").unwrap();
    std::fs::create_dir_all(cache(&old.dir)).unwrap();
    std::os::unix::fs::symlink(&outside, cache(&old.dir).join(NEW_FILES)).unwrap();
    let journal = new.plan_save().unwrap().unwrap().journal.to_bytes();
    std::fs::write(cache(&old.dir).join(JOURNAL), journal).unwrap();
    assert!(same(&Project::open(&old.dir).unwrap(), &new));
    assert_eq!(files(&outside).len(), 1);
}
