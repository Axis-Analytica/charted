//! Closing the window and quitting go through one guard (`charted_core::shell::QuitGuard`)
//! so that nothing exits past unsaved changes: the Quit menu item and the UI's own quit
//! (`request`), the window's close button, Alt+F4 and the window manager (`on_close`),
//! and any other exit asked for in code (`on_exit`). When the guard says to ask, the UI
//! gets `close-requested` and shows Save / Don't save / Cancel; it then saves or discards
//! and asks to quit again, and that request goes through.
//!
//! macOS can also end the app without asking it: Quit in the Dock menu, and logging out,
//! call `terminate:`, and tao 0.37 has no `applicationShouldTerminate:` to stop that. No
//! menu item of charted's calls it (the system's Quit item is never built: see
//! `shell::SystemItem`), and unsaved changes are kept for recovery either way.

use crate::{Shared, lock};
use charted_core::shell::Leave;
use std::sync::TryLockError;
use tauri::{AppHandle, CloseRequestApi, Emitter, ExitRequestApi, Manager, Window};

/// Whether the project has unsaved changes, or `None` when a request holds the core
/// (the event loop must not wait for it).
fn dirty_now(shared: &Shared) -> Option<bool> {
    match shared.app.try_lock() {
        Ok(app) => Some(app.is_dirty()),
        Err(TryLockError::Poisoned(app)) => Some(app.into_inner().is_dirty()),
        Err(TryLockError::WouldBlock) => None,
    }
}

fn ask(handle: &AppHandle) {
    let _ = handle.emit("close-requested", ());
}

/// Quit, if nothing is unsaved; otherwise have the UI ask. Waits for the request the
/// core is working on, so call it off the event loop.
pub fn request(handle: &AppHandle) {
    let shared = handle.state::<Shared>();
    let dirty = lock(&shared.app).is_dirty();
    match shared.quit.request(dirty) {
        Leave::Go => handle.exit(0),
        Leave::Ask => ask(handle),
    }
}

/// The same, from the event loop (a menu item).
pub fn request_later(handle: &AppHandle) {
    let handle = handle.clone();
    std::thread::spawn(move || request(&handle));
}

/// The window was asked to close.
pub fn on_close(window: &Window, api: &CloseRequestApi) {
    let shared = window.state::<Shared>();
    if shared.quit.on_close(dirty_now(&shared)) == Leave::Ask {
        api.prevent_close();
        ask(window.app_handle());
    }
}

/// The event loop is about to exit: `code` is set for an exit asked for in code, and
/// `None` once the last window has closed.
pub fn on_exit(handle: &AppHandle, code: Option<i32>, api: &ExitRequestApi) {
    let shared = handle.state::<Shared>();
    if shared.quit.on_exit(code.is_some(), dirty_now(&shared)) == Leave::Ask {
        api.prevent_exit();
        ask(handle);
    }
}
