//! What the desktop shell decides without a window toolkit: the native menu bar as data
//! (the UI builds it from its command registry and sends it whole; the shell draws it and
//! works out the smallest update), and whether a close or an exit may go ahead or must
//! ask about unsaved changes first. It lives here, not in `src-tauri`, so it is tested
//! on machines that cannot build the app.

use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use ts_rs::TS;

/// The native menu bar (macOS): its top-level menus, in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MenuBar {
    pub menus: Vec<MenuBarItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum MenuBarItem {
    /// One of the app's commands: choosing it sends `id` back to the UI.
    Command {
        id: String,
        label: String,
        /// As the menu toolkit reads it, e.g. `CmdOrCtrl+Shift+Z`.
        #[serde(default)]
        accelerator: Option<String>,
        enabled: bool,
        /// Present on items that show a tick.
        #[serde(default)]
        checked: Option<bool>,
    },
    /// An item the system implements (Hide, Copy, Enter Full Screen…).
    System {
        role: SystemItem,
        /// The system's own wording when omitted.
        #[serde(default)]
        label: Option<String>,
    },
    Separator,
    Submenu {
        id: String,
        label: String,
        enabled: bool,
        /// The system adds to these two menus itself (window list, search box).
        #[serde(default)]
        role: Option<MenuRole>,
        items: Vec<MenuBarItem>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SystemItem {
    About,
    Services,
    Hide,
    HideOthers,
    ShowAll,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Fullscreen,
    /// The window's Zoom (the green button's maximise).
    Zoom,
    BringAllToFront,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MenuRole {
    Window,
    Help,
}

/// A change to one item of a menu bar that is already drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuPatch {
    pub id: String,
    pub label: Option<String>,
    pub enabled: Option<bool>,
    /// `Some(None)` removes the accelerator.
    pub accelerator: Option<Option<String>>,
    pub checked: Option<bool>,
}

/// How to get from the menu bar on screen to a new one.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuUpdate {
    /// Nothing differs.
    Nothing,
    /// The same items in the same places: change these in place (no flicker, and an
    /// open menu stays open).
    Patch(Vec<MenuPatch>),
    /// Items came, went or moved: build the bar again.
    Rebuild,
}

/// The id a system item is patched under (it has none of its own): one per role, which
/// `menu_problem` keeps unique in a bar.
pub fn system_id(role: SystemItem) -> String {
    format!("system:{role:?}")
}

/// The update that turns `old` into `new`. Labels, enabled states, accelerators and
/// ticks are patched, and so is a system item's wording when it had one and gets
/// another ("Enter full screen" to "Exit full screen"); anything else (an item added or
/// removed, a system item taking or giving up the system's own wording, an item gaining
/// or losing its tick box) needs a rebuild.
pub fn menu_update(old: Option<&MenuBar>, new: &MenuBar) -> MenuUpdate {
    let Some(old) = old else {
        return MenuUpdate::Rebuild;
    };
    let mut patches = Vec::new();
    if !diff(&old.menus, &new.menus, &mut patches) {
        return MenuUpdate::Rebuild;
    }
    if patches.is_empty() {
        MenuUpdate::Nothing
    } else {
        MenuUpdate::Patch(patches)
    }
}

fn diff(old: &[MenuBarItem], new: &[MenuBarItem], out: &mut Vec<MenuPatch>) -> bool {
    if old.len() != new.len() {
        return false;
    }
    for (a, b) in old.iter().zip(new) {
        match (a, b) {
            (MenuBarItem::Separator, MenuBarItem::Separator) => {}
            (
                MenuBarItem::System { role, label },
                MenuBarItem::System {
                    role: role2,
                    label: label2,
                },
            ) => {
                if role != role2 {
                    return false;
                }
                match (label, label2) {
                    _ if label == label2 => {}
                    (Some(_), Some(new)) => out.push(MenuPatch {
                        id: system_id(*role2),
                        label: Some(new.clone()),
                        enabled: None,
                        accelerator: None,
                        checked: None,
                    }),
                    _ => return false,
                }
            }
            (
                MenuBarItem::Command {
                    id,
                    label,
                    accelerator,
                    enabled,
                    checked,
                },
                MenuBarItem::Command {
                    id: id2,
                    label: label2,
                    accelerator: accelerator2,
                    enabled: enabled2,
                    checked: checked2,
                },
            ) => {
                if id != id2 || checked.is_some() != checked2.is_some() {
                    return false;
                }
                let patch = MenuPatch {
                    id: id2.clone(),
                    label: (label != label2).then(|| label2.clone()),
                    enabled: (enabled != enabled2).then_some(*enabled2),
                    accelerator: (accelerator != accelerator2).then(|| accelerator2.clone()),
                    checked: (checked != checked2).then_some(checked2.unwrap_or(false)),
                };
                if patch.label.is_some()
                    || patch.enabled.is_some()
                    || patch.accelerator.is_some()
                    || patch.checked.is_some()
                {
                    out.push(patch);
                }
            }
            (
                MenuBarItem::Submenu {
                    id,
                    label,
                    enabled,
                    role,
                    items,
                },
                MenuBarItem::Submenu {
                    id: id2,
                    label: label2,
                    enabled: enabled2,
                    role: role2,
                    items: items2,
                },
            ) => {
                if id != id2 || role != role2 {
                    return false;
                }
                if label != label2 || enabled != enabled2 {
                    out.push(MenuPatch {
                        id: id2.clone(),
                        label: (label != label2).then(|| label2.clone()),
                        enabled: (enabled != enabled2).then_some(*enabled2),
                        accelerator: None,
                        checked: None,
                    });
                }
                if !diff(items, items2, out) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

/// Why a menu bar from the UI can't be drawn, if it can't: every top-level entry must be
/// a menu, ids must be unique and not empty, and a system item may appear once (an
/// update finds items by id, and a system item by its role).
pub fn menu_problem(bar: &MenuBar) -> Option<String> {
    fn walk(items: &[MenuBarItem], seen: &mut Vec<String>) -> Option<String> {
        for item in items {
            let (id, children) = match item {
                MenuBarItem::Command { id, .. } => (id.clone(), None),
                MenuBarItem::Submenu { id, items, .. } => (id.clone(), Some(items)),
                MenuBarItem::System { role, .. } => (system_id(*role), None),
                MenuBarItem::Separator => continue,
            };
            if id.is_empty() {
                return Some("a menu item has no id".into());
            }
            if seen.contains(&id) {
                return Some(format!("two menu items share the id {id}"));
            }
            seen.push(id);
            if let Some(children) = children
                && let Some(problem) = walk(children, seen)
            {
                return Some(problem);
            }
        }
        None
    }
    if bar
        .menus
        .iter()
        .any(|m| !matches!(m, MenuBarItem::Submenu { .. }))
    {
        return Some("the menu bar may only hold menus".into());
    }
    walk(&bar.menus, &mut Vec::new())
}

/// Whether the item `id` of `bar` is ticked (`None` when it has no tick box). The menu
/// toolkit flips a tick itself when its item is chosen; a tick here shows the app's
/// state, so the shell puts it back to this until the UI sends a new bar.
pub fn menu_checked(bar: &MenuBar, id: &str) -> Option<bool> {
    fn walk(items: &[MenuBarItem], id: &str) -> Option<bool> {
        items.iter().find_map(|item| match item {
            MenuBarItem::Command {
                id: item_id,
                checked,
                ..
            } if item_id == id => *checked,
            MenuBarItem::Submenu { items, .. } => walk(items, id),
            _ => None,
        })
    }
    walk(&bar.menus, id)
}

/// A label as the menu toolkit wants it: it reads `&` as "the next letter is the
/// mnemonic", so a real ampersand (the project "Harbor & Pine" under Open Recent) is
/// doubled.
pub fn menu_label(text: &str) -> String {
    text.replace('&', "&&")
}

/// The menu bar before the UI has sent its own: enough that the app can be hidden and
/// quit, and that text fields have Cut, Copy and Paste. Its Quit is the app's own item,
/// not the system's, so that even this first menu cannot exit behind the UI's back.
pub fn startup_menu() -> MenuBar {
    let system = |role| MenuBarItem::System { role, label: None };
    let command = |id: &str, label: &str, accelerator: Option<&str>| MenuBarItem::Command {
        id: id.into(),
        label: label.into(),
        accelerator: accelerator.map(Into::into),
        enabled: true,
        checked: None,
    };
    let menu = |id: &str, label: &str, role, items| MenuBarItem::Submenu {
        id: id.into(),
        label: label.into(),
        enabled: true,
        role,
        items,
    };
    MenuBar {
        menus: vec![
            menu(
                "menu:app",
                "charted",
                None,
                vec![
                    system(SystemItem::About),
                    MenuBarItem::Separator,
                    system(SystemItem::Hide),
                    system(SystemItem::HideOthers),
                    system(SystemItem::ShowAll),
                    MenuBarItem::Separator,
                    command(QUIT, "Quit charted", Some("CmdOrCtrl+Q")),
                ],
            ),
            menu(
                "menu:edit",
                "Edit",
                None,
                vec![
                    system(SystemItem::Cut),
                    system(SystemItem::Copy),
                    system(SystemItem::Paste),
                    system(SystemItem::SelectAll),
                ],
            ),
            menu(
                "menu:window",
                "Window",
                Some(MenuRole::Window),
                vec![
                    command(MINIMIZE, "Minimize", None),
                    system(SystemItem::Zoom),
                ],
            ),
        ],
    }
}

/// Menu commands the shell carries out itself. Every other id goes to the UI.
pub const QUIT: &str = "quit";
pub const MINIMIZE: &str = "window-minimize";

/// What to do when the window is asked to close or the app to exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    /// Let it happen.
    Go,
    /// Stop it and have the UI ask what to do with the unsaved changes.
    Ask,
}

/// What to answer when macOS asks the app to terminate (`QuitGuard::on_terminate`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminate {
    /// Let it happen.
    Go,
    /// Refuse it and have the UI ask about the unsaved changes. The number names this
    /// request, for `QuitGuard::unanswered`.
    Ask(u64),
}

/// A request to terminate that was refused so that the UI could ask.
#[derive(Debug)]
struct Held {
    ticket: u64,
    /// The UI said it got the request (`QuitGuard::asked`).
    heard: bool,
}

/// The one place that decides whether charted may go away. The UI never exits the app
/// itself: it asks (`request`), and the shell lets the exit through only when the
/// project has nothing unsaved or an exit was confirmed for a headless run. Changes in
/// Transform data that were not applied count too: only the UI has those, so it says
/// when there are any (`set_unapplied`).
#[derive(Debug, Default)]
pub struct QuitGuard {
    confirmed: AtomicBool,
    /// The UI has changes in Transform data that the core knows nothing of.
    unapplied: AtomicBool,
    /// The terminate request the UI is asking about, if any.
    held: Mutex<Option<Held>>,
    tickets: AtomicU64,
}

impl QuitGuard {
    /// An exit that must not be asked about (the command line's export and screenshot
    /// runs, which have no user to answer).
    pub fn confirm(&self) {
        self.confirmed.store(true, Ordering::SeqCst);
    }

    pub fn is_confirmed(&self) -> bool {
        self.confirmed.load(Ordering::SeqCst)
    }

    /// The UI says whether it has changes in Transform data that were not applied and
    /// that the user has not said to leave behind.
    pub fn set_unapplied(&self, unapplied: bool) {
        self.unapplied.store(unapplied, Ordering::SeqCst);
    }

    /// Whether anything would be lost: `dirty` is what the core says of the project.
    pub fn would_lose(&self, dirty: bool) -> bool {
        dirty || self.unapplied.load(Ordering::SeqCst)
    }

    /// Whether the app may go without a question: an exit was confirmed, or the core is
    /// known to have nothing unsaved and the UI nothing unapplied.
    fn may_go(&self, dirty: Option<bool>) -> bool {
        self.is_confirmed() || dirty.is_some_and(|dirty| !self.would_lose(dirty))
    }

    /// The UI (or the Quit menu item) asks to quit. `dirty` is read from the core under
    /// its lock, after any request still running has finished. When it may go, the exit
    /// that follows is confirmed.
    pub fn request(&self, dirty: bool) -> Leave {
        if !self.may_go(Some(dirty)) {
            return Leave::Ask;
        }
        self.confirm();
        Leave::Go
    }

    /// The window's close button, Alt+F4, the window manager. `dirty` is `None` when
    /// the core is busy with a request and can't say without blocking the event loop:
    /// then the UI is asked, and its own quit request waits for the answer.
    pub fn on_close(&self, dirty: Option<bool>) -> Leave {
        if self.may_go(dirty) {
            Leave::Go
        } else {
            Leave::Ask
        }
    }

    /// The event loop is about to exit. `requested` is true for an exit asked for in
    /// code (`AppHandle::exit`) and false once the last window has gone. With no window
    /// left there is nobody to ask, and its close was already let through, so that exit
    /// always goes ahead; an exit from code is stopped unless it was confirmed or
    /// nothing is unsaved.
    pub fn on_exit(&self, requested: bool, dirty: Option<bool>) -> Leave {
        if !requested || self.may_go(dirty) {
            Leave::Go
        } else {
            Leave::Ask
        }
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Option<Held>> {
        self.held.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// macOS asks the app to terminate: Quit in the Dock menu, logging out, restarting,
    /// shutting down. Nothing unsaved (or an exit already confirmed): it goes ahead.
    /// Otherwise the first request is refused so that the UI can ask, and the app must
    /// never become one that cannot be quit, so the next request goes through whatever
    /// the UI is doing, unless the user answered the question with Cancel in between
    /// (`kept`). The shell also lets the app go when the UI never hears the request
    /// (`unanswered`). Changes that go unsaved this way stay in the recovery file.
    pub fn on_terminate(&self, dirty: Option<bool>) -> Terminate {
        if self.may_go(dirty) {
            return Terminate::Go;
        }
        let mut held = self.held();
        if held.take().is_some() {
            return Terminate::Go;
        }
        let ticket = self.tickets.fetch_add(1, Ordering::SeqCst) + 1;
        *held = Some(Held {
            ticket,
            heard: false,
        });
        Terminate::Ask(ticket)
    }

    /// The UI heard that it should ask (it says so before it does anything else).
    pub fn asked(&self) {
        if let Some(held) = self.held().as_mut() {
            held.heard = true;
        }
    }

    /// The user answered the question with Cancel: the app stays, and the next request
    /// to terminate asks again.
    pub fn kept(&self) {
        *self.held() = None;
    }

    /// Called a short while after `on_terminate` answered `Ask(ticket)`: whether the UI
    /// still hasn't heard that request (it hangs, or failed to start). The app should
    /// then quit, and the exit is confirmed for it.
    pub fn unanswered(&self, ticket: u64) -> bool {
        let silent = matches!(&*self.held(), Some(h) if h.ticket == ticket && !h.heard);
        if silent {
            self.confirm();
        }
        silent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(id: &str, label: &str, enabled: bool) -> MenuBarItem {
        MenuBarItem::Command {
            id: id.into(),
            label: label.into(),
            accelerator: None,
            enabled,
            checked: None,
        }
    }

    fn menu(id: &str, label: &str, items: Vec<MenuBarItem>) -> MenuBarItem {
        MenuBarItem::Submenu {
            id: id.into(),
            label: label.into(),
            enabled: true,
            role: None,
            items,
        }
    }

    fn bar(items: Vec<MenuBarItem>) -> MenuBar {
        MenuBar {
            menus: vec![menu("menu:file", "File", items)],
        }
    }

    #[test]
    fn the_first_menu_is_built_and_an_equal_one_changes_nothing() {
        let a = bar(vec![command("save", "Save", false)]);
        assert_eq!(menu_update(None, &a), MenuUpdate::Rebuild);
        assert_eq!(menu_update(Some(&a), &a.clone()), MenuUpdate::Nothing);
    }

    #[test]
    fn labels_states_accelerators_and_ticks_are_patched_in_place() {
        let old = bar(vec![
            command("undo", "Undo", false),
            MenuBarItem::Separator,
            MenuBarItem::Command {
                id: "p:standard".into(),
                label: "Standard".into(),
                accelerator: Some("CmdOrCtrl+1".into()),
                enabled: true,
                checked: Some(true),
            },
            menu(
                "menu:recent",
                "Open Recent",
                vec![command("recent:0", "Sales", true)],
            ),
        ]);
        let new = bar(vec![
            command("undo", "Undo Move visual", true),
            MenuBarItem::Separator,
            MenuBarItem::Command {
                id: "p:standard".into(),
                label: "Standard".into(),
                accelerator: None,
                enabled: true,
                checked: Some(false),
            },
            menu(
                "menu:recent",
                "Zuletzt geöffnet",
                vec![command("recent:0", "Sales", true)],
            ),
        ]);
        let MenuUpdate::Patch(patches) = menu_update(Some(&old), &new) else {
            panic!("expected a patch");
        };
        assert_eq!(
            patches,
            vec![
                MenuPatch {
                    id: "undo".into(),
                    label: Some("Undo Move visual".into()),
                    enabled: Some(true),
                    accelerator: None,
                    checked: None,
                },
                MenuPatch {
                    id: "p:standard".into(),
                    label: None,
                    enabled: None,
                    accelerator: Some(None),
                    checked: Some(false),
                },
                MenuPatch {
                    id: "menu:recent".into(),
                    label: Some("Zuletzt geöffnet".into()),
                    enabled: None,
                    accelerator: None,
                    checked: None,
                },
            ]
        );
    }

    #[test]
    fn a_change_of_shape_rebuilds() {
        let old = bar(vec![
            command("save", "Save", true),
            command("close", "Close", true),
        ]);
        // An item fewer, another id in the same place, a tick box gained, a system
        // item reworded, a submenu's contents grown.
        let fewer = bar(vec![command("save", "Save", true)]);
        let other = bar(vec![
            command("save", "Save", true),
            command("quit", "Close", true),
        ]);
        let ticked = bar(vec![
            command("save", "Save", true),
            MenuBarItem::Command {
                id: "close".into(),
                label: "Close".into(),
                accelerator: None,
                enabled: true,
                checked: Some(false),
            },
        ]);
        for new in [&fewer, &other, &ticked] {
            assert_eq!(menu_update(Some(&old), new), MenuUpdate::Rebuild);
        }
        let system = |label: Option<&str>| {
            bar(vec![MenuBarItem::System {
                role: SystemItem::Copy,
                label: label.map(Into::into),
            }])
        };
        assert_eq!(
            menu_update(Some(&system(None)), &system(Some("Kopiér"))),
            MenuUpdate::Rebuild
        );
        assert_eq!(
            menu_update(Some(&system(Some("Kopiér"))), &system(None)),
            MenuUpdate::Rebuild
        );
        assert_eq!(
            menu_update(Some(&system(None)), &system(None)),
            MenuUpdate::Nothing
        );
        let paste = bar(vec![MenuBarItem::System {
            role: SystemItem::Paste,
            label: Some("Kopiér".into()),
        }]);
        assert_eq!(
            menu_update(Some(&system(Some("Kopiér"))), &paste),
            MenuUpdate::Rebuild
        );
        let recent = |n: usize| {
            bar(vec![menu(
                "menu:recent",
                "Open Recent",
                (0..n)
                    .map(|i| command(&format!("recent:{i}"), "x", true))
                    .collect(),
            )])
        };
        assert_eq!(
            menu_update(Some(&recent(1)), &recent(2)),
            MenuUpdate::Rebuild
        );
    }

    #[test]
    fn a_system_item_is_reworded_in_place() {
        let fullscreen = |label: &str| {
            bar(vec![
                command("palette", "Command palette", true),
                MenuBarItem::System {
                    role: SystemItem::Fullscreen,
                    label: Some(label.into()),
                },
            ])
        };
        assert_eq!(
            menu_update(
                Some(&fullscreen("Enter full screen")),
                &fullscreen("Exit full screen")
            ),
            MenuUpdate::Patch(vec![MenuPatch {
                id: system_id(SystemItem::Fullscreen),
                label: Some("Exit full screen".into()),
                enabled: None,
                accelerator: None,
                checked: None,
            }])
        );
        // The patch finds the item by its role, so a role may appear once.
        let twice = bar(vec![
            MenuBarItem::System {
                role: SystemItem::Copy,
                label: None,
            },
            MenuBarItem::System {
                role: SystemItem::Copy,
                label: Some("Copy".into()),
            },
        ]);
        assert_eq!(
            menu_problem(&twice).as_deref(),
            Some("two menu items share the id system:Copy")
        );
        // No command can take a system item's id by accident: the bar is refused.
        let clash = bar(vec![
            command("system:Copy", "Copy", true),
            MenuBarItem::System {
                role: SystemItem::Copy,
                label: None,
            },
        ]);
        assert!(menu_problem(&clash).is_some());
    }

    #[test]
    fn a_menu_bar_is_checked_before_it_is_drawn() {
        assert_eq!(menu_problem(&startup_menu()), None);
        let loose = MenuBar {
            menus: vec![command("save", "Save", true)],
        };
        assert!(menu_problem(&loose).is_some());
        let twice = bar(vec![
            command("save", "Save", true),
            command("save", "Save", true),
        ]);
        assert_eq!(
            menu_problem(&twice).as_deref(),
            Some("two menu items share the id save")
        );
        let unnamed = bar(vec![command("", "Save", true)]);
        assert!(menu_problem(&unnamed).is_some());
    }

    #[test]
    fn the_startup_menu_has_no_system_quit() {
        // Nothing in the model can name the system's Quit or Close Window: both would
        // exit without the unsaved-changes question.
        let text = serde_json::to_string(&startup_menu()).unwrap();
        assert!(text.contains(r#""id":"quit""#));
        for role in ["quit", "closeWindow"] {
            let item = format!(r#"{{"kind":"system","role":"{role}"}}"#);
            assert!(serde_json::from_str::<MenuBarItem>(&item).is_err());
        }
    }

    #[test]
    fn the_ui_s_json_is_read() {
        let bar: MenuBar = serde_json::from_str(
            r#"{"menus":[{"kind":"submenu","id":"menu:help","label":"Help","enabled":true,"role":"help","items":[
                {"kind":"command","id":"help","label":"Keyboard Shortcuts","enabled":true},
                {"kind":"separator"},
                {"kind":"system","role":"hideOthers"},
                {"kind":"command","id":"p:x","label":"Standard","accelerator":"CmdOrCtrl+1","enabled":true,"checked":true}
            ]}]}"#,
        )
        .unwrap();
        let MenuBarItem::Submenu { role, items, .. } = &bar.menus[0] else {
            panic!("expected a menu");
        };
        assert_eq!(*role, Some(MenuRole::Help));
        assert_eq!(items.len(), 4);
        assert_eq!(
            items[2],
            MenuBarItem::System {
                role: SystemItem::HideOthers,
                label: None
            }
        );
    }

    #[test]
    fn a_tick_is_read_back_from_the_bar() {
        let ticked = |id: &str, checked| MenuBarItem::Command {
            id: id.into(),
            label: id.into(),
            accelerator: None,
            enabled: true,
            checked,
        };
        let bar = bar(vec![
            ticked("report-view", Some(true)),
            menu("menu:panes", "Panes", vec![ticked("pane", Some(false))]),
            ticked("save", None),
        ]);
        assert_eq!(menu_checked(&bar, "report-view"), Some(true));
        assert_eq!(menu_checked(&bar, "pane"), Some(false));
        assert_eq!(menu_checked(&bar, "save"), None);
        assert_eq!(menu_checked(&bar, "nothing"), None);
    }

    #[test]
    fn ampersands_in_labels_are_kept() {
        assert_eq!(menu_label("Harbor & Pine"), "Harbor && Pine");
        assert_eq!(menu_label("Save"), "Save");
    }

    #[test]
    fn a_quit_request_goes_through_only_when_nothing_is_unsaved() {
        let guard = QuitGuard::default();
        assert_eq!(guard.request(true), Leave::Ask);
        assert!(!guard.is_confirmed());
        // Still stopped at the event loop if something exits behind the guard.
        assert_eq!(guard.on_exit(true, Some(true)), Leave::Ask);
        assert_eq!(guard.on_exit(true, None), Leave::Ask);
        // Saved or discarded: the request now confirms the exit that follows.
        assert_eq!(guard.request(false), Leave::Go);
        assert!(guard.is_confirmed());
        assert_eq!(guard.on_exit(true, Some(true)), Leave::Go);
    }

    #[test]
    fn unapplied_changes_in_transform_data_stop_every_way_out() {
        let guard = QuitGuard::default();
        guard.set_unapplied(true);
        // The core has nothing unsaved, and knows nothing of these.
        assert_eq!(guard.on_close(Some(false)), Leave::Ask);
        assert_eq!(guard.request(false), Leave::Ask);
        assert_eq!(guard.on_exit(true, Some(false)), Leave::Ask);
        assert!(matches!(guard.on_terminate(Some(false)), Terminate::Ask(_)));
        assert!(guard.would_lose(false));
        assert!(!guard.is_confirmed());
        // With no window left there is still nobody to ask.
        assert_eq!(guard.on_exit(false, Some(false)), Leave::Go);
        // Applied, or left behind on purpose: only the project's own changes count.
        guard.set_unapplied(false);
        assert!(!guard.would_lose(false));
        assert_eq!(guard.on_close(Some(true)), Leave::Ask);
        assert_eq!(guard.on_close(Some(false)), Leave::Go);
        assert_eq!(guard.request(false), Leave::Go);
    }

    #[test]
    fn closing_the_window_asks_unless_the_project_is_known_to_be_clean() {
        let guard = QuitGuard::default();
        assert_eq!(guard.on_close(Some(false)), Leave::Go);
        assert_eq!(guard.on_close(Some(true)), Leave::Ask);
        assert_eq!(guard.on_close(None), Leave::Ask);
        guard.confirm();
        assert_eq!(guard.on_close(Some(true)), Leave::Go);
    }

    #[test]
    fn an_exit_with_no_window_left_is_never_stopped() {
        let guard = QuitGuard::default();
        // Nobody could answer the question, and the app would stay running unseen.
        assert_eq!(guard.on_exit(false, Some(true)), Leave::Go);
        assert_eq!(guard.on_exit(false, None), Leave::Go);
        assert_eq!(guard.on_exit(true, Some(false)), Leave::Go);
    }

    #[test]
    fn a_headless_run_exits_without_being_asked() {
        let guard = QuitGuard::default();
        guard.confirm();
        assert_eq!(guard.on_exit(true, None), Leave::Go);
        assert_eq!(guard.request(true), Leave::Go);
        assert_eq!(guard.on_terminate(Some(true)), Terminate::Go);
    }

    #[test]
    fn terminating_asks_once_about_unsaved_changes() {
        let guard = QuitGuard::default();
        // Nothing unsaved: Dock > Quit and logging out go ahead at once.
        assert_eq!(guard.on_terminate(Some(false)), Terminate::Go);
        // Unsaved changes, or a core too busy to say: refused, and the UI asks.
        let Terminate::Ask(first) = guard.on_terminate(Some(true)) else {
            panic!("expected the question");
        };
        guard.asked();
        // The UI heard it, so the wait for it ends without quitting.
        assert!(!guard.unanswered(first));
        assert!(!guard.is_confirmed());
        // Cancel: the app stays, and the next request asks again, under a new number.
        guard.kept();
        let Terminate::Ask(second) = guard.on_terminate(None) else {
            panic!("expected the question again");
        };
        assert_ne!(first, second);
        // Saved (or discarded) and quit through the UI: confirmed from then on.
        assert_eq!(guard.request(false), Leave::Go);
        assert_eq!(guard.on_terminate(Some(true)), Terminate::Go);
    }

    #[test]
    fn terminating_is_never_refused_twice_in_a_row() {
        let guard = QuitGuard::default();
        assert!(matches!(guard.on_terminate(Some(true)), Terminate::Ask(_)));
        guard.asked();
        // The question is on screen (or the UI is stuck): asking again quits.
        assert_eq!(guard.on_terminate(Some(true)), Terminate::Go);
        // That request used the refusal up: a later one starts over.
        assert!(matches!(guard.on_terminate(Some(true)), Terminate::Ask(_)));
    }

    #[test]
    fn a_ui_that_never_hears_the_request_does_not_keep_the_app_open() {
        let guard = QuitGuard::default();
        let Terminate::Ask(ticket) = guard.on_terminate(Some(true)) else {
            panic!("expected the question");
        };
        // Another request's wait doesn't end this one.
        assert!(!guard.unanswered(ticket + 1));
        assert!(!guard.is_confirmed());
        assert!(guard.unanswered(ticket));
        // The exit the shell then asks for is let through.
        assert!(guard.is_confirmed());
        assert_eq!(guard.on_exit(true, Some(true)), Leave::Go);

        // A wait that outlives its request (answered with Cancel, then asked anew)
        // doesn't quit for the new one.
        let guard = QuitGuard::default();
        let Terminate::Ask(old) = guard.on_terminate(Some(true)) else {
            panic!("expected the question");
        };
        guard.asked();
        guard.kept();
        assert!(matches!(guard.on_terminate(Some(true)), Terminate::Ask(_)));
        assert!(!guard.unanswered(old));
        assert!(!guard.is_confirmed());
    }
}
