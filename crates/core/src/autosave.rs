//! The recovery file, written behind the edits. It goes to disk with a flush, which takes a
//! tenth of a second on a good day and seconds on a busy or slow disk; an edit used to wait
//! for it with the whole app locked. Now the newest model waits its turn, and one that a
//! newer edit has replaced is never written.
//!
//! What reads or deletes the file goes through `settled` and `remove`, so a write that is
//! under way can't bring back what was just saved. Closing a project, and leaving charted
//! (`api::shutdown`), wait for the last write.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use crate::api::InFlight;

/// The contents, or None for no file.
type Make = Box<dyn FnOnce() -> Option<Vec<u8>> + Send>;

#[derive(Default)]
struct Turn {
    /// Makes the newest contents. Leaving charted waits for it as for a query.
    next: Option<(InFlight, Make)>,
    writing: bool,
    ended: bool,
}

#[derive(Default)]
struct Shared {
    turn: Mutex<Turn>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Turn> {
        self.turn.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn wait<'a>(&self, turn: MutexGuard<'a, Turn>) -> MutexGuard<'a, Turn> {
        self.changed.wait(turn).unwrap_or_else(|p| p.into_inner())
    }
}

type Write = dyn Fn(&Path, &[u8]) -> std::io::Result<()> + Send + Sync;

pub struct Autosave {
    path: PathBuf,
    shared: Arc<Shared>,
    /// Started by the first edit.
    writer: Option<std::thread::JoinHandle<()>>,
    write: Arc<Write>,
}

impl Autosave {
    pub fn new(path: PathBuf) -> Self {
        Self::with(path, Arc::new(crate::atomic::write))
    }

    fn with(path: PathBuf, write: Arc<Write>) -> Self {
        Self {
            path,
            shared: Default::default(),
            writer: None,
            write,
        }
    }

    /// Writes what `make` gives, soon, or deletes the file when that is None.
    pub fn write(&mut self, make: impl FnOnce() -> Option<Vec<u8>> + Send + 'static) {
        if self.writer.is_none() {
            let (shared, path, write) =
                (self.shared.clone(), self.path.clone(), self.write.clone());
            self.writer = std::thread::Builder::new()
                .name("charted-autosave".into())
                .spawn(move || run(&shared, &path, &*write))
                .ok();
        }
        if self.writer.is_none() {
            // No thread to spare: this edit waits.
            save(&self.path, make(), &*self.write);
            return;
        }
        self.shared.lock().next = Some((InFlight::new(), Box::new(make)));
        self.shared.changed.notify_all();
    }

    /// Waits until the file is what was last asked for.
    pub fn settled(&self) {
        let mut turn = self.shared.lock();
        while turn.next.is_some() || turn.writing {
            turn = self.shared.wait(turn);
        }
    }

    /// Deletes the file, and what was about to be written with it.
    pub fn remove(&self) {
        self.shared.lock().next = None;
        self.settled();
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Drop for Autosave {
    /// What was asked for is still written.
    fn drop(&mut self) {
        self.shared.lock().ended = true;
        self.shared.changed.notify_all();
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }
}

fn save(path: &Path, bytes: Option<Vec<u8>>, write: &Write) {
    let Some(bytes) = bytes else {
        let _ = std::fs::remove_file(path);
        return;
    };
    if let Err(e) = write(path, &bytes) {
        tracing::warn!("could not write recovery file {}: {e}", path.display());
    }
}

fn run(shared: &Shared, path: &Path, write: &Write) {
    let mut turn = shared.lock();
    loop {
        if let Some((in_flight, make)) = turn.next.take() {
            turn.writing = true;
            drop(turn);
            // A panic in here must not leave anybody waiting.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                save(path, make(), write)
            }));
            drop(in_flight);
            turn = shared.lock();
            turn.writing = false;
            shared.changed.notify_all();
        } else if turn.ended {
            return;
        } else {
            turn = shared.wait(turn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A disk that takes `ms` for each file, and what it was given.
    fn slow(path: PathBuf, ms: u64) -> (Autosave, Arc<Mutex<Vec<String>>>) {
        let given: Arc<Mutex<Vec<String>>> = Default::default();
        let log = given.clone();
        let write = move |p: &Path, bytes: &[u8]| {
            std::thread::sleep(Duration::from_millis(ms));
            log.lock()
                .unwrap()
                .push(String::from_utf8_lossy(bytes).into());
            crate::atomic::write(p, bytes)
        };
        (Autosave::with(path, Arc::new(write)), given)
    }

    #[test]
    fn edits_dont_wait_for_the_disk_and_the_newest_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let (mut a, given) = slow(path.clone(), 300);
        let start = Instant::now();
        for i in 0..20 {
            a.write(move || Some(format!("edit {i}").into_bytes()));
        }
        assert!(start.elapsed() < Duration::from_millis(250));
        a.settled();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "edit 19");
        // The first may have been under way; the ones between were never written.
        assert!(given.lock().unwrap().len() <= 2);
    }

    #[test]
    fn a_write_under_way_doesnt_bring_back_what_was_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let (mut a, _) = slow(path.clone(), 100);
        a.write(|| Some(b"one".to_vec()));
        std::thread::sleep(Duration::from_millis(30));
        a.write(|| Some(b"two".to_vec()));
        a.remove();
        assert!(!path.exists());
        drop(a);
        assert!(!path.exists());
    }

    #[test]
    fn closing_writes_the_last_edit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery.json");
        let (mut a, _) = slow(path.clone(), 100);
        a.write(|| Some(b"last".to_vec()));
        drop(a);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "last");
    }

    #[test]
    fn a_disk_that_fails_leaves_nobody_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = Autosave::with(
            dir.path().join("recovery.json"),
            Arc::new(|_: &Path, _: &[u8]| Err(std::io::Error::other("full"))),
        );
        a.write(|| Some(b"one".to_vec()));
        a.settled();
        a.write(|| panic!("a model that can't be written"));
        a.settled();
        a.remove();
    }
}
