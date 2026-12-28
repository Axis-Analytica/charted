//! One piece of work on the disk at a time, without the app's lock. A save, an export or an
//! import takes the turn and lets the app go on; what has to come after it (the next save,
//! closing the project, quitting) waits for the turn, and only that.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};

#[derive(Default)]
struct State {
    taken: Mutex<bool>,
    changed: Condvar,
}

#[derive(Clone, Default)]
pub struct Turn(Arc<State>);

/// The turn, until it is dropped.
pub struct Held(Turn);

impl Turn {
    fn lock(&self) -> MutexGuard<'_, bool> {
        self.0.taken.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn free(&self) -> MutexGuard<'_, bool> {
        let taken = self.lock();
        (self.0.changed.wait_while(taken, |taken| *taken)).unwrap_or_else(|p| p.into_inner())
    }

    /// Takes the turn once it is free.
    pub fn take(&self) -> Held {
        *self.free() = true;
        Held(self.clone())
    }

    pub fn is_taken(&self) -> bool {
        *self.lock()
    }

    /// Waits until nobody has it.
    pub fn wait(&self) {
        drop(self.free());
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        *self.0.lock() = false;
        self.0.0.changed.notify_all();
    }
}
