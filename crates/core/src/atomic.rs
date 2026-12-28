//! Crash-safe file writes: write beside the target, flush to disk, then rename over it.
//! A crash mid-save leaves either the old file or the new one, never a torn mix.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let written = (|| {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        // Half a file on a full disk would keep it full.
        let _ = fs::remove_file(&tmp);
    }
    written?;
    // Persist the rename itself.
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// What kind of trouble kept `path` from being written, as an error code of the UI's.
pub fn trouble(path: &Path, e: &std::io::Error) -> &'static str {
    use std::io::ErrorKind::*;
    // Windows: 32 and 33 say that another program has the file; so does 5 when the file is
    // there already and its folder takes others.
    let held = cfg!(windows)
        && (matches!(e.raw_os_error(), Some(32 | 33))
            || e.raw_os_error() == Some(5) && path.is_file());
    match e.kind() {
        _ if held => "fileInUse",
        ResourceBusy | ExecutableFileBusy => "fileInUse",
        StorageFull | QuotaExceeded | FileTooLarge => "diskFull",
        PermissionDenied | ReadOnlyFilesystem => "notAllowed",
        _ => "cantWrite",
    }
}

/// The same for a person, with what to do.
pub fn advice(path: &Path, e: &std::io::Error) -> String {
    match trouble(path, e) {
        "fileInUse" => {
            "another program has the file open. Close it there, or save under another name".into()
        }
        "diskFull" => "the disk is full. Free some space, or save on another disk".into(),
        "notAllowed" => {
            "this computer doesn't let charted write there. Choose another folder".into()
        }
        _ => format!("{e}. Choose another folder"),
    }
}

/// As `write`, but leaves a file that already holds exactly `bytes` alone. Saving a
/// project then costs what changed, not what it holds: each write is a flush to disk and
/// a rename, which is slow on some systems (Windows most of all). True when it wrote.
pub fn write_changed(path: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    if fs::metadata(path).is_ok_and(|m| m.len() == bytes.len() as u64)
        && fs::read(path).is_ok_and(|old| old == bytes)
    {
        return Ok(false);
    }
    write(path, bytes)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_write_that_fails_leaves_nothing_and_says_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        // A folder has the name.
        let p = dir.path().join("a.pbit");
        std::fs::create_dir(&p).unwrap();
        std::fs::write(p.join("in"), b"x").unwrap();
        let e = super::write(&p, b"one").unwrap_err();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "{e}");
        assert!(super::advice(&p, &e).contains("another folder"));
        let full = std::io::Error::from(std::io::ErrorKind::StorageFull);
        assert_eq!(super::trouble(&p, &full), "diskFull");
        assert!(super::advice(&p, &full).contains("Free some space"));
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(super::trouble(&p, &denied), "notAllowed");
        #[cfg(windows)]
        assert_eq!(
            super::trouble(&p, &std::io::Error::from_raw_os_error(32)),
            "fileInUse"
        );
    }

    #[test]
    fn replaces_contents_and_leaves_no_temp_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.json");
        super::write(&p, b"one").unwrap();
        super::write(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
