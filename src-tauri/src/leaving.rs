//! Closing the window and quitting go through one guard (`charted_core::shell::QuitGuard`)
//! so that nothing exits past unsaved changes: the Quit menu item and the UI's own quit
//! (`request`), the window's close button, Alt+F4 and the window manager (`on_close`),
//! and any other exit asked for in code (`on_exit`). When the guard says to ask, the UI
//! gets `close-requested` and shows Save / Don't save / Cancel; it then saves or discards
//! and asks to quit again, and that request goes through. Changes in Transform data that
//! were not applied are the UI's alone, so it tells the guard when it has any
//! (`unapplied`), and asks about those first.
//!
//! macOS can also end the app without any of those: Quit in the Dock menu, logging out,
//! restarting and shutting down call `terminate:`, which reaches neither `on_close` nor
//! `on_exit` (tao 0.37 has no `applicationShouldTerminate:`, and tells Tauri only once
//! the app is already terminating). The `terminate` module below adds that method to
//! tao's application delegate, so those go through the same guard and the same question.
//! No menu item of charted's calls `terminate:` (the system's Quit item is never built:
//! see `shell::SystemItem`), and unsaved changes are kept for recovery either way.

use crate::{Shared, lock};
use charted_core::shell::Leave;
use std::sync::TryLockError;
use tauri::{AppHandle, CloseRequestApi, Emitter, ExitRequestApi, Manager, Window};

/// Whether the project has unsaved changes, or `None` when a request holds the core, or a
/// save, an export or an import is under way (the event loop must not wait for them).
fn dirty_now(shared: &Shared) -> Option<bool> {
    let app = match shared.app.try_lock() {
        Ok(app) => app,
        Err(TryLockError::Poisoned(app)) => app.into_inner(),
        Err(TryLockError::WouldBlock) => return None,
    };
    app.working().is_none().then(|| app.is_dirty())
}

/// The core, once no save, export or import is under way. Call it off the event loop.
fn lock_idle(shared: &Shared) -> std::sync::MutexGuard<'_, charted_core::App> {
    loop {
        let mut app = lock(&shared.app);
        let Some(turn) = app.working() else {
            app.take_in_save();
            return app;
        };
        drop(app);
        turn.wait();
    }
}

fn ask(handle: &AppHandle) {
    let _ = handle.emit("close-requested", ());
}

/// Quit, if nothing is unsaved; otherwise have the UI ask. Waits for the request the
/// core is working on, so call it off the event loop.
pub fn request(handle: &AppHandle) {
    let shared = handle.state::<Shared>();
    let dirty = lock_idle(&shared).is_dirty();
    match shared.quit.request(dirty) {
        Leave::Go => handle.exit(0),
        Leave::Ask => ask(handle),
    }
}

/// Replaces the app and restarts it: runs `replace` and, when that worked, starts the new
/// version. `None` when there are unsaved or unapplied changes, and then nothing was done: the
/// UI asks about them first, as it does before quitting. The core is held for all of it,
/// so no change can arrive between the look at the project and the restart. On Windows
/// `replace` doesn't come back when it works: the setup program takes over.
pub fn restart<E>(
    handle: &AppHandle,
    replace: impl FnOnce() -> Result<(), E>,
) -> Option<Result<(), E>> {
    let shared = handle.state::<Shared>();
    let core = lock_idle(&shared);
    if shared.quit.would_lose(core.is_dirty()) {
        return None;
    }
    if let Err(e) = replace() {
        // Nothing is confirmed: the next quit still asks about changes made since.
        return Some(Err(e));
    }
    shared.quit.confirm();
    drop(core);
    handle.request_restart();
    Some(Ok(()))
}

/// `request`, from the event loop (a menu item).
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

/// macOS: asking before `terminate:` ends the app (Quit in the Dock menu, logging out,
/// restarting, shutting down).
///
/// AppKit asks the application delegate `applicationShouldTerminate:` first, if it has
/// that method. tao's delegate (`TaoAppDelegateParent`) does not, and Tauri offers no
/// hook, so the method is added to the delegate's class once the app is running. It
/// answers from `QuitGuard::on_terminate`: go ahead when nothing is unsaved, when the
/// exit was confirmed, and on the request after one that was refused; otherwise refuse,
/// bring the window forward and have the UI ask. Refusing is also what cancels a log-out
/// ("charted cancelled logout"), as it does for any app with unsaved documents. If the
/// UI doesn't say within `HEARD_WITHIN` that it heard, the app quits by itself, so a
/// stuck page can't keep the Mac from logging out. When the user chooses to quit in the
/// dialog, the UI's own quit request (`request`) ends the app; a log-out that was
/// cancelled is not started again.
///
/// Not run on a Mac yet when this was written (it only type-checks from Linux): see
/// docs/demos/native-menu.md, step 5.3. If the method cannot be added, nothing changes:
/// those quits go ahead without asking, as before.
#[cfg(target_os = "macos")]
pub mod terminate {
    use super::{Shared, ask, dirty_now};
    use charted_core::shell::Terminate;
    use objc2::runtime::{AnyObject, Imp, Sel};
    use objc2::{class, msg_send, sel};
    use std::sync::OnceLock;
    use std::time::Duration;
    use tauri::{AppHandle, Manager};

    static APP: OnceLock<AppHandle> = OnceLock::new();

    /// `NSApplicationTerminateReply`.
    const CANCEL: usize = 0;
    const NOW: usize = 1;

    /// How long the UI has to say it heard the request before the app quits anyway.
    const HEARD_WITHIN: Duration = Duration::from_secs(5);

    /// Whether to refuse this request. Runs on the main thread inside AppKit, possibly
    /// under a file dialog's own event loop, so it only reads the guard here; everything
    /// that goes through Tauri is done from another thread.
    fn hold(handle: &AppHandle) -> bool {
        let shared = handle.state::<Shared>();
        let Terminate::Ask(ticket) = shared.quit.on_terminate(dirty_now(&shared)) else {
            return false;
        };
        let handle = handle.clone();
        std::thread::spawn(move || {
            // The question is drawn in the window, which may be minimized or behind
            // other apps when the Dock menu is used.
            if let Some(window) = handle.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
            ask(&handle);
            std::thread::sleep(HEARD_WITHIN);
            if handle.state::<Shared>().quit.unanswered(ticket) {
                handle.exit(0);
            }
        });
        true
    }

    extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: *mut AnyObject) -> usize {
        // A panic must not cross into AppKit, and must not keep the app open either.
        let held = std::panic::catch_unwind(|| APP.get().is_some_and(hold)).unwrap_or(false);
        if held { CANCEL } else { NOW }
    }

    /// Adds `applicationShouldTerminate:` to the application delegate. Call it once the
    /// app exists, on the main thread (Tauri's `setup`).
    pub fn install(handle: &AppHandle) {
        if objc2::MainThreadMarker::new().is_none() || APP.set(handle.clone()).is_err() {
            return;
        }
        // SAFETY: on the main thread, with AppKit loaded (the app is running). The
        // messages take no arguments and return objects, which are only null-checked
        // and passed on. The method's type encoding, "Q@:@", is an NSUInteger result
        // with the receiver, the selector and one object argument, which is
        // `should_terminate`'s signature on the 64-bit Macs charted is built for.
        // `class_addMethod` leaves a class alone that already has the method (a later
        // tao that brings its own).
        let added = unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let delegate: *mut AnyObject = if app.is_null() {
                std::ptr::null_mut()
            } else {
                msg_send![app, delegate]
            };
            if delegate.is_null() {
                false
            } else {
                let class = objc2::ffi::object_getClass(delegate);
                let imp = std::mem::transmute::<
                    extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize,
                    Imp,
                >(should_terminate);
                let added = objc2::ffi::class_addMethod(
                    class.cast_mut(),
                    sel!(applicationShouldTerminate:),
                    imp,
                    c"Q@:@".as_ptr(),
                )
                .as_bool();
                // Set the same delegate again, in case AppKit noted what the delegate
                // answers to when it was first set.
                let _: () = msg_send![app, setDelegate: delegate];
                added
            }
        };
        if !added {
            eprintln!(
                "charted: couldn't hook the system's quit; the Dock menu's Quit won't ask about unsaved changes"
            );
        }
    }
}
