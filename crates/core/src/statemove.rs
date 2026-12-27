//! Windows: moves the user's settings out of the folder the program is installed in.
//!
//! Up to 1.7 they were in `%LOCALAPPDATA%\charted`, which is also where the setup program
//! puts charted.exe. They now have a folder of their own (`os::state_dir`).
//!
//! It happens once, all or nothing: the files are copied to a folder beside the new one,
//! which takes the new name only when every copy is there. Until then nothing old is
//! touched, and charted goes on with the old folder and tries again at the next start.
//! After it the old copies are deleted, by name, so the program's own files never are.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const FILES: &[&str] = &[
    "recent.json",
    "workspace.json",
    "settings.json",
    "updates.json",
    "network.json",
    "extensions.json",
    "agent.json",
];
const FONTS: &str = "fonts";
/// A folder for each project with an agent: `work`, where charted runs it, and `terminal`,
/// where one in a terminal starts and may have written something.
const AGENTS: &str = "agent-work";
/// Made again when needed: the control socket, copies of dropped files waiting for their
/// import, and the agent checks' folders.
const PASSING: &[&str] = &["run", "dropped", "agent-setup", "agent-test"];

fn is_ours(name: &str) -> bool {
    let crash = name.strip_prefix("seen-").unwrap_or(name);
    FILES.contains(&name) || (crash.starts_with("crash-") && crash.ends_with(".log"))
}

/// The folder to use for the user's settings: `new`, with what was in `old`, or `old` when
/// that couldn't be brought over this time.
pub fn settle(old: &Path, new: &Path) -> PathBuf {
    if new.exists() {
        return new.to_path_buf();
    }
    let files = match files_of(old) {
        Ok(files) if files.is_empty() && !old.join(AGENTS).is_dir() => return new.to_path_buf(),
        Ok(files) => files,
        // No old folder: nothing to bring.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return new.to_path_buf(),
        Err(_) => return old.to_path_buf(),
    };
    if let Err(e) = bring(old, new, &files) {
        // Another charted that started at the same moment may have been first.
        if new.exists() {
            return new.to_path_buf();
        }
        tracing::warn!("couldn't move the settings to {}: {e}", new.display());
        return old.to_path_buf();
    }
    // Half copies of a start that was cut short. Another charted that is copying now loses
    // its copy and finds the new folder instead.
    let part = format!(
        "{}.part-",
        new.file_name().unwrap_or_default().to_string_lossy()
    );
    for e in new
        .parent()
        .into_iter()
        .flat_map(std::fs::read_dir)
        .flatten()
        .flatten()
    {
        if e.file_name().to_string_lossy().starts_with(&part) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    // A leftover that can't be deleted does no harm: it isn't read again.
    for f in &files {
        let _ = std::fs::remove_file(old.join(f));
    }
    let _ = std::fs::remove_dir(old.join(FONTS));
    bring_terminals(old, new);
    for d in PASSING {
        let _ = std::fs::remove_dir_all(old.join(d));
    }
    // Goes only when it is empty: with the .msi the program is somewhere else.
    let _ = std::fs::remove_dir(old);
    new.to_path_buf()
}

/// What is the user's in `old`, relative to it.
fn files_of(old: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for e in std::fs::read_dir(old)? {
        let e = e?;
        if e.file_name().to_str().is_some_and(is_ours) && e.path().is_file() {
            files.push(PathBuf::from(e.file_name()));
        }
    }
    let fonts = old.join(FONTS);
    if fonts.is_dir() {
        for e in std::fs::read_dir(fonts)? {
            let e = e?;
            if e.path().is_file() {
                files.push(Path::new(FONTS).join(e.file_name()));
            }
        }
    }
    Ok(files)
}

fn bring(old: &Path, new: &Path, files: &[PathBuf]) -> io::Result<()> {
    let name = new.file_name().unwrap_or_default().to_string_lossy();
    let part = new.with_file_name(format!("{name}.part-{}", uuid::Uuid::new_v4()));
    let done = (|| {
        std::fs::create_dir_all(&part)?;
        for f in files {
            let bytes = patiently(|| std::fs::read(old.join(f)))?;
            crate::atomic::write(&part.join(f), &bytes)?;
        }
        patiently(|| std::fs::rename(&part, new))
    })();
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&part);
    }
    done
}

/// A virus scanner can hold a file for a moment.
fn patiently<T>(f: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..5 {
        if let Ok(done) = f() {
            return Ok(done);
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    f()
}

/// The folders of agents in a terminal move as they are, whatever is in them. `work` is
/// left behind: the agent's conversations belong to its path, and the host starts a new
/// one where that folder isn't there.
fn bring_terminals(old: &Path, new: &Path) {
    let agents = old.join(AGENTS);
    for e in std::fs::read_dir(&agents).into_iter().flatten().flatten() {
        let from = e.path().join("terminal");
        let to = new.join(AGENTS).join(e.file_name());
        if from.is_dir() {
            let _ = std::fs::create_dir_all(&to);
            let _ = std::fs::rename(&from, to.join("terminal"));
        }
        let _ = std::fs::remove_dir_all(e.path().join("work"));
        let _ = std::fs::remove_dir(e.path());
    }
    let _ = std::fs::remove_dir(agents);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const PROGRAM: &[&str] = &[
        "charted.exe",
        "duckdb.dll",
        "uninstall.exe",
        "LICENSE",
        "installed-by.txt",
    ];

    fn put(dir: &Path, name: &str, text: &str) {
        let p = dir.join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    /// %LOCALAPPDATA%\charted as 1.7 leaves it: the program and the settings together.
    fn installed(tmp: &Path) -> (PathBuf, PathBuf) {
        let old = tmp.join("charted");
        for f in PROGRAM {
            put(&old, f, "program");
        }
        (
            old,
            tmp.join("io.github.axisanalytica.charted").join("state"),
        )
    }

    fn used(old: &Path) {
        for f in FILES {
            put(old, f, &format!("mine: {f}"));
        }
        put(old, "crash-100.log", "a crash");
        put(old, "seen-crash-90.log", "an older one");
        put(old, "fonts/Inter.ttf", "a font");
        put(old, "run/agent.sock", "");
        put(old, "dropped/1/Sales.pbix", "a copy");
        put(old, "agent-work/00ff/work/mcp.json", "a token");
        put(old, "agent-work/00ff/terminal/notes/plan.md", "my notes");
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut n: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        n.sort();
        n
    }

    fn program() -> Vec<String> {
        let mut p: Vec<String> = PROGRAM.iter().map(|f| f.to_string()).collect();
        p.sort();
        p
    }

    #[test]
    fn everything_of_the_users_moves_and_the_program_stays() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = installed(tmp.path());
        used(&old);
        assert_eq!(settle(&old, &new), new);
        for f in FILES {
            assert_eq!(
                fs::read_to_string(new.join(f)).unwrap(),
                format!("mine: {f}")
            );
        }
        for (f, text) in [
            ("crash-100.log", "a crash"),
            ("seen-crash-90.log", "an older one"),
            ("fonts/Inter.ttf", "a font"),
            ("agent-work/00ff/terminal/notes/plan.md", "my notes"),
        ] {
            assert_eq!(fs::read_to_string(new.join(f)).unwrap(), text, "{f}");
        }
        assert!(!new.join("agent-work/00ff/work").exists());
        assert_eq!(names(&old), program());
        assert_eq!(names(new.parent().unwrap()), ["state"]);

        // Once: what an older version writes later doesn't replace anything.
        put(&old, "recent.json", "from an older version");
        assert_eq!(settle(&old, &new), new);
        assert_eq!(
            fs::read_to_string(new.join("recent.json")).unwrap(),
            "mine: recent.json"
        );
        assert!(old.join("recent.json").exists());
    }

    #[test]
    fn a_first_start_has_nothing_to_bring() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = installed(tmp.path());
        assert_eq!(settle(&old, &new), new);
        assert_eq!(names(&old), program());
        // The .msi's program is elsewhere, so there is no old folder at all.
        assert_eq!(settle(&tmp.path().join("none"), &new), new);
    }

    #[test]
    fn the_old_folder_goes_when_it_held_only_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("charted");
        used(&old);
        let new = tmp.path().join("app/state");
        assert_eq!(settle(&old, &new), new);
        assert!(!old.exists() && new.join("recent.json").exists());
    }

    #[test]
    fn a_copy_that_fails_changes_nothing_and_is_tried_again() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = installed(tmp.path());
        used(&old);
        let before = names(&old);
        // The new folder can't be made: a file has its parent's name.
        let parent = new.parent().unwrap();
        fs::write(parent, "in the way").unwrap();
        assert_eq!(settle(&old, &new), old);
        assert_eq!(names(&old), before);
        assert_eq!(
            fs::read_to_string(old.join("settings.json")).unwrap(),
            "mine: settings.json"
        );
        fs::remove_file(parent).unwrap();
        assert_eq!(settle(&old, &new), new);
        assert!(new.join("settings.json").exists());
    }

    #[cfg(unix)]
    #[test]
    fn one_file_that_cant_be_read_keeps_them_all_in_place() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = installed(tmp.path());
        used(&old);
        let held = old.join("workspace.json");
        fs::set_permissions(&held, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&held).is_ok() {
            return; // Running as root.
        }
        assert_eq!(settle(&old, &new), old);
        assert!(!new.exists() && old.join("recent.json").exists());
        assert!(names(new.parent().unwrap()).is_empty());
        fs::set_permissions(&held, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(settle(&old, &new), new);
    }

    #[test]
    fn a_start_that_was_cut_short_is_done_again() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = installed(tmp.path());
        used(&old);
        // Half a copy, of a charted that was ended in the middle.
        put(new.parent().unwrap(), "state.part-1/recent.json", "ha");
        assert_eq!(settle(&old, &new), new);
        assert_eq!(
            fs::read_to_string(new.join("recent.json")).unwrap(),
            "mine: recent.json"
        );
        assert_eq!(names(new.parent().unwrap()), ["state"]);
    }

    #[test]
    fn two_that_start_together_lose_nothing() {
        for _ in 0..20 {
            let tmp = tempfile::tempdir().unwrap();
            let (old, new) = installed(tmp.path());
            used(&old);
            let used: Vec<PathBuf> = std::thread::scope(|s| {
                let starts: Vec<_> = (0..2).map(|_| s.spawn(|| settle(&old, &new))).collect();
                starts.into_iter().map(|t| t.join().unwrap()).collect()
            });
            assert!(used.contains(&new));
            for f in FILES {
                assert_eq!(
                    fs::read_to_string(new.join(f)).unwrap(),
                    format!("mine: {f}")
                );
            }
        }
    }
}
