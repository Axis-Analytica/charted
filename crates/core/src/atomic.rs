//! Writing files so that a crash or a power cut can't leave half of one, and asking the
//! disk as few times as that takes.
//!
//! Handing a file to the system is quick. Waiting until the disk really has it (a flush) is
//! not: a tenth of a second on a good day, and most of a second on an external disk. So a
//! single file costs one flush ([`write`]), and many files that belong together are written
//! first and flushed at once ([`flush`]). `saving.rs` builds a project's save on that.

use std::fs::{self, File};
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

static FLUSHES: AtomicU64 = AtomicU64::new(0);

/// How many times the disk was waited for so far, for tests and measurements.
pub fn flushes() -> u64 {
    FLUSHES.load(Ordering::Relaxed)
}

/// Waits until the disk has everything this file (or folder) holds, and on macOS
/// everything it was given before.
fn sync(f: &File) -> Result<()> {
    FLUSHES.fetch_add(1, Ordering::Relaxed);
    match f.sync_all() {
        Err(e) if is_unknown(&e) => give(f),
        r => r,
    }
}

/// Whether the file system (a network share, say) knows no such flush.
fn is_unknown(e: &Error) -> bool {
    #[cfg(unix)]
    let raw = [libc::ENOTSUP, libc::EINVAL, libc::ENOTTY];
    #[cfg(not(unix))]
    let raw: [i32; 0] = [];
    e.kind() == ErrorKind::Unsupported || e.raw_os_error().is_some_and(|e| raw.contains(&e))
}

/// Gives a file to the disk, which may keep it in its memory for a while (macOS; elsewhere
/// this is all there is). What a file system can't do, it can't be asked for.
#[cfg(unix)]
fn give(f: &File) -> Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: an open file's descriptor.
    if unsafe { libc::fsync(f.as_raw_fd()) } == 0 {
        return Ok(());
    }
    Some(Error::last_os_error())
        .filter(|e| !is_unknown(e))
        .map_or(Ok(()), Err)
}

#[cfg(not(unix))]
fn give(_: &File) -> Result<()> {
    Ok(())
}

/// Hands a file to the disk ahead of whatever comes next, without waiting for it.
#[cfg(target_os = "macos")]
fn sync_before_next(f: &File) -> Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: an open file's descriptor, and a command that takes no argument.
    if unsafe { libc::fcntl(f.as_raw_fd(), libc::F_BARRIERFSYNC) } == 0 {
        return Ok(());
    }
    // A file system without barriers.
    sync(f)
}

#[cfg(not(target_os = "macos"))]
fn sync_before_next(f: &File) -> Result<()> {
    sync(f)
}

/// Whether trying again soon may help: another program has the file open. Sync programs
/// (OneDrive, Dropbox, iCloud) and virus scanners do that for a moment after each change.
pub fn is_busy(e: &Error) -> bool {
    let kinds = [
        ErrorKind::ResourceBusy,
        ErrorKind::ExecutableFileBusy,
        // What macOS says of a file whose sync program is at it.
        ErrorKind::Deadlock,
        ErrorKind::WouldBlock,
        ErrorKind::Interrupted,
    ];
    if kinds.contains(&e.kind()) {
        return true;
    }
    // Windows: access denied (a read-only file was told apart before), a sharing violation,
    // a locked part, and a file that is mapped into memory.
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33 | 1224))
}

/// The waits between tries for a file that is in use: a bit over two seconds in all.
pub const WAITS: [Duration; 7] = [
    Duration::from_millis(20),
    Duration::from_millis(50),
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(600),
    Duration::from_millis(800),
];

/// Does `f` again for a short while when a file is in use.
pub fn retry<T>(mut f: impl FnMut() -> Result<T>) -> Result<T> {
    for wait in WAITS {
        match f() {
            Err(e) if is_busy(&e) => std::thread::sleep(wait),
            r => return r,
        }
    }
    f()
}

/// What kind of trouble kept `path` from being written, as an error code of the UI's.
pub fn trouble(path: &Path, e: &Error) -> &'static str {
    use ErrorKind::*;
    // Windows denies access to a file that another program has, and to a folder that isn't
    // the user's to write in.
    let denied = cfg!(windows) && e.raw_os_error() == Some(5) && !path.is_file();
    match e.kind() {
        _ if is_busy(e) && !denied => "fileInUse",
        StorageFull | QuotaExceeded | FileTooLarge => "diskFull",
        PermissionDenied | ReadOnlyFilesystem => "notAllowed",
        _ => "cantWrite",
    }
}

/// What went wrong with a file, for someone to read: the same words for a save, an export
/// and a template.
pub fn explain(path: &Path, e: &Error) -> String {
    say(path, e, &path.display().to_string())
}

fn say(path: &Path, e: &Error, file: &str) -> String {
    match trouble(path, e) {
        "fileInUse" => {
            format!("another program has {file} open, such as OneDrive, Dropbox or a virus scanner")
        }
        "diskFull" => "the disk is full".into(),
        "notAllowed" => format!("{file} is read-only, or charted may not write there"),
        _ => format!("{file}: {e}"),
    }
}

/// What to do about it, for something that can go elsewhere.
pub fn remedy(path: &Path, e: &Error) -> &'static str {
    match trouble(path, e) {
        "fileInUse" => "Close it there, or save under another name",
        "diskFull" => "Free some space, or save on another disk",
        _ => "Choose another folder",
    }
}

/// Both, where the file has been named already.
pub fn advice(path: &Path, e: &Error) -> String {
    let what = match trouble(path, e) {
        "cantWrite" => e.to_string(),
        _ => say(path, e, "the file"),
    };
    format!("{what}. {}", remedy(path, e))
}

/// Says so of a file that is there and may not be changed. (Unix would let it be replaced.)
pub fn check_writable(path: &Path) -> Result<()> {
    match fs::metadata(path) {
        Ok(m) if m.permissions().readonly() => Err(Error::new(
            ErrorKind::PermissionDenied,
            "the file is read-only",
        )),
        _ => Ok(()),
    }
}

fn beside(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Two threads can be at the same file.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{name}.{}-{n}.tmp", std::process::id()))
}

/// Writes one file: beside the target, then renamed over it, so that a crash leaves the old
/// contents or the new. On return the disk has it.
pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    put(path, bytes, sync_before_next)
}

/// As [`write`], for a file that says itself whether it is whole: a power cut may leave a
/// part of it under its name. That saves waiting for the disk once more, where it can.
pub fn write_marked(path: &Path, bytes: &[u8]) -> Result<()> {
    put(
        path,
        bytes,
        if cfg!(target_os = "macos") {
            give
        } else {
            sync
        },
    )
}

fn put(path: &Path, bytes: &[u8], first: fn(&File) -> Result<()>) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = beside(path);
    let written = (|| {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        // The contents before the new name, so that the name doesn't lead to half a file.
        first(&f)?;
        drop(f);
        retry(|| fs::rename(&tmp, path))
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    sync_dir(dir, path)
}

/// Waits until the disk has the names in `dir`, `path`'s among them.
#[cfg(unix)]
fn sync_dir(dir: &Path, path: &Path) -> Result<()> {
    if File::open(dir).and_then(|d| sync(&d)).is_ok() {
        return Ok(());
    }
    // A file system that has no such thing for folders.
    File::open(path).and_then(|f| sync(&f))
}

/// Windows has no flush for a folder. NTFS keeps names in its own log, in order.
#[cfg(not(unix))]
fn sync_dir(_: &Path, _: &Path) -> Result<()> {
    Ok(())
}

/// Moves a file over another. To another disk (a `.cache` that is a link) it is copied.
pub fn rename(from: &Path, to: &Path) -> Result<()> {
    match retry(|| fs::rename(from, to)) {
        Err(e) if e.kind() == ErrorKind::CrossesDevices => {
            let tmp = beside(to);
            let moved = fs::copy(from, &tmp).and_then(|_| retry(|| fs::rename(&tmp, to)));
            let _ = fs::remove_file(if moved.is_ok() { from } else { &tmp });
            moved
        }
        r => r,
    }
}

/// How many files are worked on at once. A disk that is asked for several things together
/// does them faster than one by one, and a virus scanner looks at several at once.
const AT_ONCE: usize = 8;

/// Does `f` for every item, several at a time and in no order. Stops at the first error.
pub fn each<'a, T: Sync, E: Send>(
    items: &'a [T],
    f: impl Fn(&'a T) -> std::result::Result<(), E> + Sync,
) -> std::result::Result<(), E> {
    let threads = AT_ONCE.min(items.len().div_ceil(4));
    if threads < 2 {
        return items.iter().try_for_each(f);
    }
    let next = AtomicUsize::new(0);
    let failed = std::sync::Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(e) = f(item) {
                        next.store(items.len(), Ordering::Relaxed);
                        *failed.lock().unwrap_or_else(|p| p.into_inner()) = Some(e);
                    }
                }
            });
        }
    });
    match failed.into_inner().unwrap_or_else(|p| p.into_inner()) {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Waits until the disk has these files and the names in these folders. One that is gone
/// is passed over.
pub fn flush(files: &[PathBuf], dirs: &[PathBuf]) -> Result<()> {
    let there = |r: Result<()>| match r {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        r => r,
    };
    #[cfg(target_os = "macos")]
    {
        // The files are given to the disk, and then one flush has it write down all of it.
        each(files, |p| there(File::open(p).and_then(|f| give(&f))))?;
        each(dirs, |p| there(File::open(p).and_then(|f| give(&f))))?;
        for any in dirs.iter().chain(files) {
            match File::open(any) {
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                f => return f.and_then(|f| sync(&f)),
            }
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        // Windows flushes only what is open for writing.
        each(files, |p| {
            there(retry(|| {
                fs::OpenOptions::new()
                    .write(cfg!(windows))
                    .read(true)
                    .open(p)
                    .and_then(|f| sync(&f))
            }))
        })?;
        #[cfg(unix)]
        each(dirs, |p| there(File::open(p).and_then(|f| sync(&f))))?;
        #[cfg(not(unix))]
        let _ = dirs;
        Ok(())
    }
}

/// The folders the files are in, each once.
pub fn folders<'a>(files: impl IntoIterator<Item = &'a PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = (files.into_iter())
        .filter_map(|p| p.parent().map(Path::to_path_buf))
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_that_fails_leaves_nothing_and_says_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        // A folder has the name.
        let p = dir.path().join("a.pbit");
        std::fs::create_dir(&p).unwrap();
        std::fs::write(p.join("in"), b"x").unwrap();
        let e = write(&p, b"one").unwrap_err();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "{e}");
        assert!(advice(&p, &e).contains("another folder"));
        let full = std::io::Error::from(std::io::ErrorKind::StorageFull);
        assert_eq!(trouble(&p, &full), "diskFull");
        assert!(advice(&p, &full).contains("Free some space"));
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(trouble(&p, &denied), "notAllowed");
        #[cfg(windows)]
        assert_eq!(
            trouble(&p, &std::io::Error::from_raw_os_error(32)),
            "fileInUse"
        );
    }

    #[test]
    fn replaces_contents_and_leaves_no_temp_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.json");
        write(&p, b"one").unwrap();
        write(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        // A file that can't be put in place leaves nothing either.
        let folder = dir.path().join("b.json");
        fs::create_dir_all(folder.join("in the way")).unwrap();
        assert!(write(&folder, b"three").is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_file_in_use_is_tried_again_and_then_named() {
        let mut tries = 0;
        let done = retry(|| {
            tries += 1;
            if tries < 4 {
                Err(Error::from(ErrorKind::ResourceBusy))
            } else {
                Ok(tries)
            }
        });
        assert_eq!(done.unwrap(), 4);
        // What waiting doesn't help is said at once.
        let mut tries = 0;
        let full = retry(|| -> Result<()> {
            tries += 1;
            Err(Error::from(ErrorKind::StorageFull))
        });
        assert_eq!(tries, 1);
        let say = |e: &Error| explain(Path::new("page.json"), e);
        assert_eq!(say(&full.unwrap_err()), "the disk is full");
        assert!(say(&Error::from(ErrorKind::ResourceBusy)).contains("OneDrive"));
        // The same words in a template's message.
        let busy = advice(Path::new("a.pbit"), &Error::from(ErrorKind::ResourceBusy));
        assert!(busy.contains("another program has the file open"), "{busy}");
    }

    #[test]
    fn many_at_once_does_every_item_and_gives_the_error() {
        let items: Vec<usize> = (0..500).collect();
        let sum = AtomicUsize::new(0);
        each(&items, |n| {
            sum.fetch_add(*n, Ordering::Relaxed);
            Ok::<(), ()>(())
        })
        .unwrap();
        assert_eq!(sum.into_inner(), 499 * 500 / 2);
        assert_eq!(
            each(&items, |n| if *n == 77 { Err(77) } else { Ok(()) }),
            Err(77)
        );
    }

    #[test]
    fn a_flush_takes_folders_and_passes_over_what_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a");
        fs::write(&p, "a").unwrap();
        flush(&[p, dir.path().join("gone")], &[dir.path().to_path_buf()]).unwrap();
        flush(&[], &[]).unwrap();
    }
}
