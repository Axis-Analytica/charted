//! The native menu bar (macOS). The UI builds it from its command registry, with its
//! translations and what is enabled, and sends it whole (`set_menu`); this module draws
//! it with Tauri's menu types. A bar with the same items in the same places is changed
//! in place, so a label that follows the app ("Undo Move visual") doesn't rebuild the
//! menus or close one that is open. Choosing an item sends its id back to the UI
//! (`menu-command`), which runs the command, except the two the shell owns: Quit, which
//! goes through the quit guard, and Minimize.
//!
//! Only macOS draws it (`main.rs` gates the calls); the module compiles everywhere so
//! that every platform's build checks it.

use charted_core::shell::{
    self, MenuBar, MenuBarItem, MenuPatch, MenuRole, MenuUpdate, SystemItem,
};
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::menu::{
    AboutMetadata, CheckMenuItem, HELP_SUBMENU_ID, IsMenuItem, Menu, MenuItem, MenuItemKind,
    PredefinedMenuItem, Submenu, WINDOW_SUBMENU_ID,
};
use tauri::{AppHandle, Emitter, Manager, Wry};

/// An item that can be changed after it is drawn.
enum Handle {
    Item(MenuItem<Wry>),
    Check(CheckMenuItem<Wry>),
    Submenu(Submenu<Wry>),
    /// A system item, whose wording may follow the app ("Exit full screen").
    System(PredefinedMenuItem<Wry>),
}

#[derive(Default)]
struct Drawn {
    /// The bar on screen, as the UI sent it (`None` before its first, and after a
    /// failed update, so that the next one builds afresh).
    bar: Option<MenuBar>,
    items: HashMap<String, Handle>,
}

/// The menu bar on screen.
#[derive(Default)]
pub struct MenuState(Mutex<Drawn>);

/// Builds the menus of `bar`, and the items an update may change, by id.
fn build(app: &AppHandle, bar: &MenuBar) -> tauri::Result<(Menu<Wry>, HashMap<String, Handle>)> {
    let mut handles = HashMap::new();
    let menu = Menu::new(app)?;
    for item in &bar.menus {
        menu.append(&node(app, item, &mut handles)?)?;
    }
    Ok((menu, handles))
}

/// The menu bar shown until the UI sends its own.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn startup(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    build(app, &shell::startup_menu()).map(|(menu, _)| menu)
}

fn node(
    app: &AppHandle,
    item: &MenuBarItem,
    handles: &mut HashMap<String, Handle>,
) -> tauri::Result<MenuItemKind<Wry>> {
    Ok(match item {
        MenuBarItem::Separator => PredefinedMenuItem::separator(app)?.kind(),
        MenuBarItem::System { role, label } => {
            let label = label.as_deref().map(shell::menu_label);
            let item = system(app, *role, label.as_deref())?;
            handles.insert(shell::system_id(*role), Handle::System(item.clone()));
            item.kind()
        }
        MenuBarItem::Command {
            id,
            label,
            accelerator,
            enabled,
            checked,
        } => {
            let text = shell::menu_label(label);
            match checked {
                Some(checked) => {
                    let item = CheckMenuItem::with_id(
                        app,
                        id.as_str(),
                        text,
                        *enabled,
                        *checked,
                        accelerator.as_deref(),
                    )?;
                    handles.insert(id.clone(), Handle::Check(item.clone()));
                    item.kind()
                }
                None => {
                    let item = MenuItem::with_id(
                        app,
                        id.as_str(),
                        text,
                        *enabled,
                        accelerator.as_deref(),
                    )?;
                    handles.insert(id.clone(), Handle::Item(item.clone()));
                    item.kind()
                }
            }
        }
        MenuBarItem::Submenu {
            id,
            label,
            enabled,
            role,
            items,
        } => {
            // Tauri hands the menus with these two ids to macOS as the app's Window
            // and Help menus (the window list, the search box) when the bar is set.
            let native_id = match role {
                Some(MenuRole::Window) => WINDOW_SUBMENU_ID,
                Some(MenuRole::Help) => HELP_SUBMENU_ID,
                None => id.as_str(),
            };
            let submenu = Submenu::with_id(app, native_id, shell::menu_label(label), *enabled)?;
            for child in items {
                submenu.append(&node(app, child, handles)?)?;
            }
            handles.insert(id.clone(), Handle::Submenu(submenu.clone()));
            submenu.kind()
        }
    })
}

fn system(
    app: &AppHandle,
    role: SystemItem,
    label: Option<&str>,
) -> tauri::Result<PredefinedMenuItem<Wry>> {
    match role {
        SystemItem::About => {
            let info = app.package_info();
            let metadata = AboutMetadata {
                name: Some(info.name.clone()),
                version: Some(info.version.to_string()),
                copyright: app.config().bundle.copyright.clone(),
                ..Default::default()
            };
            PredefinedMenuItem::about(app, label, Some(metadata))
        }
        SystemItem::Services => PredefinedMenuItem::services(app, label),
        SystemItem::Hide => PredefinedMenuItem::hide(app, label),
        SystemItem::HideOthers => PredefinedMenuItem::hide_others(app, label),
        SystemItem::ShowAll => PredefinedMenuItem::show_all(app, label),
        SystemItem::Cut => PredefinedMenuItem::cut(app, label),
        SystemItem::Copy => PredefinedMenuItem::copy(app, label),
        SystemItem::Paste => PredefinedMenuItem::paste(app, label),
        SystemItem::SelectAll => PredefinedMenuItem::select_all(app, label),
        SystemItem::Fullscreen => PredefinedMenuItem::fullscreen(app, label),
        SystemItem::Zoom => PredefinedMenuItem::maximize(app, label),
        SystemItem::BringAllToFront => PredefinedMenuItem::bring_all_to_front(app, label),
    }
}

fn patch(items: &HashMap<String, Handle>, change: &MenuPatch) -> tauri::Result<()> {
    let Some(handle) = items.get(&change.id) else {
        return Ok(());
    };
    let label = change.label.as_deref().map(shell::menu_label);
    match handle {
        Handle::Item(item) => {
            if let Some(label) = &label {
                item.set_text(label)?;
            }
            if let Some(enabled) = change.enabled {
                item.set_enabled(enabled)?;
            }
            if let Some(accelerator) = &change.accelerator {
                item.set_accelerator(accelerator.as_deref())?;
            }
        }
        Handle::Check(item) => {
            if let Some(label) = &label {
                item.set_text(label)?;
            }
            if let Some(enabled) = change.enabled {
                item.set_enabled(enabled)?;
            }
            if let Some(accelerator) = &change.accelerator {
                item.set_accelerator(accelerator.as_deref())?;
            }
            if let Some(checked) = change.checked {
                item.set_checked(checked)?;
            }
        }
        Handle::System(item) => {
            if let Some(label) = &label {
                item.set_text(label)?;
            }
        }
        Handle::Submenu(menu) => {
            if let Some(label) = &label {
                menu.set_text(label)?;
            }
            if let Some(enabled) = change.enabled {
                menu.set_enabled(enabled)?;
            }
        }
    }
    Ok(())
}

/// Shows `bar`: nothing when it is the one on screen, a change in place when only
/// labels, states, accelerators or ticks differ, and a new bar otherwise.
pub fn show(app: &AppHandle, state: &MenuState, bar: MenuBar) -> Result<(), String> {
    if let Some(problem) = shell::menu_problem(&bar) {
        return Err(problem);
    }
    let mut drawn = state.0.lock().unwrap_or_else(|p| p.into_inner());
    let update = shell::menu_update(drawn.bar.as_ref(), &bar);
    let done = match update {
        MenuUpdate::Nothing => return Ok(()),
        MenuUpdate::Patch(changes) => changes.iter().try_for_each(|c| patch(&drawn.items, c)),
        MenuUpdate::Rebuild => build(app, &bar).and_then(|(menu, items)| {
            app.set_menu(menu)?;
            drawn.items = items;
            Ok(())
        }),
    };
    match done {
        Ok(()) => {
            drawn.bar = Some(bar);
            Ok(())
        }
        Err(e) => {
            // What is on screen is no longer known: build afresh next time.
            drawn.bar = None;
            Err(e.to_string())
        }
    }
}

/// A tick shows the app's state, not that its item was chosen. The toolkit flips a
/// check item itself on a click, so it is put back to what the UI last sent; if the
/// click changed the app, the UI's next bar moves the tick.
fn restore_tick(app: &AppHandle, id: &str) {
    let state = app.state::<MenuState>();
    let drawn = state.0.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(Handle::Check(item)) = drawn.items.get(id)
        && let Some(checked) = drawn
            .bar
            .as_ref()
            .and_then(|bar| shell::menu_checked(bar, id))
    {
        let _ = item.set_checked(checked);
    }
}

/// An item was chosen (or its accelerator pressed, when the page left the key alone).
pub fn on_event(app: &AppHandle, id: &str) {
    restore_tick(app, id);
    match id {
        shell::QUIT => crate::leaving::request_later(app),
        shell::MINIMIZE => {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.minimize();
            }
        }
        _ => {
            let _ = app.emit("menu-command", id);
        }
    }
}
