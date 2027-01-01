// Prevents an extra console window on Windows release builds; harmless elsewhere.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod leaving;
mod menu;
mod pdf;
mod pick;
mod screenshot;
mod updates;

use charted_agent::host::{AgentRequest, AgentStatus, Host, Push};
use charted_core::env::EnvSnapshot;
use charted_core::env::watch::{self, EnvPaths};
use charted_core::{ApiError, App, AppState, DataRequest, Request};
use clap::Parser;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::ipc::Response;
use tauri::{Emitter, Manager, RunEvent, WindowEvent};

struct Shared {
    app: Arc<Mutex<App>>,
    /// The in-app agent (started once the window exists, as it pushes to it).
    agent: Mutex<Option<Arc<Host>>>,
    initial: Mutex<Option<String>>,
    env: EnvPaths,
    /// Decides whether a close or an exit may go ahead (`leaving.rs`).
    quit: charted_core::shell::QuitGuard,
    /// Whether the window was in full screen when last looked at (`fullscreen-changed`).
    fullscreen: std::sync::atomic::AtomicBool,
    /// A screenshot or PDF run: a picture of charted at its usual size.
    alone: bool,
}

fn lock(app: &Arc<Mutex<App>>) -> std::sync::MutexGuard<'_, App> {
    app.lock().unwrap_or_else(|p| p.into_inner())
}

/// Runs work that may touch DuckDB or the disk off the UI thread.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| ApiError {
            code: "internal".into(),
            message: e.to_string(),
            detail: None,
        })?
}

#[tauri::command]
async fn rpc(state: tauri::State<'_, Shared>, request: Request) -> Result<AppState, ApiError> {
    let app = state.app.clone();
    // The core is free for other requests while this one works on the disk.
    blocking(move || charted_core::api::handle(&app, request)).await
}

#[tauri::command]
async fn data(state: tauri::State<'_, Shared>, request: DataRequest) -> Result<Response, ApiError> {
    let app = state.app.clone();
    blocking(move || {
        // Resolve under the lock, query without it, so pages load in parallel.
        let job = lock(&app).data_job(request)?;
        job.run().map(Response::new)
    })
    .await
}

#[tauri::command]
async fn agent(
    state: tauri::State<'_, Shared>,
    request: AgentRequest,
) -> Result<AgentStatus, ApiError> {
    let host = state
        .agent
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let Some(host) = host else {
        return Err(ApiError {
            code: "agent".into(),
            message: "the agent couldn't start".into(),
            detail: None,
        });
    };
    blocking(move || host.handle(request).map_err(charted_agent::host::api_error)).await
}

#[tauri::command]
fn env(state: tauri::State<'_, Shared>) -> EnvSnapshot {
    EnvSnapshot::read(&state.env)
}

#[tauri::command]
fn initial_path(state: tauri::State<'_, Shared>) -> Option<String> {
    state
        .initial
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
}

#[tauri::command]
async fn pick(
    app: tauri::AppHandle,
    options: pick::PickOptions,
) -> Result<Option<String>, ApiError> {
    pick::pick(app, options).await.map_err(|message| ApiError {
        code: "portal".into(),
        message,
        detail: None,
    })
}

/// Opens one of the few pages the app may open in the browser: a new GitHub issue for
/// charted (a crash report the user reads and sends themselves), its discussions, its
/// guide (the README), the agents' own install pages (AI setup), and the writing on
/// report design that the sample gallery names. No other page can be opened.
#[tauri::command]
fn open_issue(url: String) -> Result<(), ApiError> {
    if !charted_core::crash::is_project_page(&url)
        && !charted_agent::provider::is_vendor_page(&url)
        && !charted_core::gallery::is_source_page(&url)
    {
        return Err(ApiError {
            code: "invalid".into(),
            message: "only charted's GitHub pages, the agents' install pages and the sources the sample gallery names can be opened"
                .into(),
            detail: None,
        });
    }
    open_url(&url).map_err(|e| ApiError {
        code: "invalid".into(),
        message: format!("couldn't open the browser: {e}"),
        detail: None,
    })
}

#[cfg(target_os = "linux")]
fn open_url(url: &str) -> Result<(), String> {
    std::process::Command::new("xdg-open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "linux"))]
fn open_url(url: &str) -> Result<(), String> {
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// Quits when nothing is unsaved; otherwise the UI is told to ask (`close-requested`)
/// and calls this again once the changes are saved or given up. `force` quits without
/// asking: the UI's error screen cannot show the question (the changes stay in the
/// project's recovery file).
#[tauri::command]
async fn quit(
    handle: tauri::AppHandle,
    state: tauri::State<'_, Shared>,
    force: Option<bool>,
) -> Result<(), ApiError> {
    if force == Some(true) {
        state.quit.confirm();
    }
    blocking(move || {
        leaving::request(&handle);
        Ok(())
    })
    .await
}

/// The UI's side of a quit that macOS asked for and the shell refused
/// (`leaving::terminate`): `heard` when the request reached it, before it asks, and
/// not `heard` when the user answered Cancel, so that the next request asks again.
#[tauri::command]
fn quit_question(state: tauri::State<'_, Shared>, heard: bool) {
    if heard {
        state.quit.asked();
    } else {
        state.quit.kept();
    }
}

/// The UI has changes in Transform data that were not applied (or no longer has): the
/// core knows nothing of them, and closing or quitting would lose them.
#[tauri::command]
fn unapplied(state: tauri::State<'_, Shared>, on: bool) {
    state.quit.set_unapplied(on);
}

/// Whether the window is in full screen. Changes arrive as `fullscreen-changed`.
#[tauri::command]
fn is_fullscreen(window: tauri::Window) -> bool {
    window.is_fullscreen().unwrap_or(false)
}

/// How large the window's contents are drawn, in percent: the web view's own zoom.
fn draw_at(window: &tauri::WebviewWindow, percent: u16) -> Result<(), String> {
    let alone = window.state::<Shared>().alone;
    let percent = if alone {
        charted_core::interfacesize::USUAL
    } else {
        charted_core::interfacesize::nearest(percent)
    };
    (window.set_zoom(f64::from(percent) / 100.0)).map_err(|e| e.to_string())
}

/// The UI's size changed, or a report is about to be printed (which is done at 100%).
#[tauri::command]
fn draw_interface(window: tauri::WebviewWindow, percent: u16) -> Result<(), String> {
    draw_at(&window, percent)
}

/// The window changed size, which is also how entering and leaving full screen shows
/// (by the menu item, the green button or the system's shortcut): tells the UI when
/// that state changed, so the View menu can say "Exit full screen".
fn on_resize(window: &tauri::Window) {
    use std::sync::atomic::Ordering;
    let full = window.is_fullscreen().unwrap_or(false);
    if window
        .state::<Shared>()
        .fullscreen
        .swap(full, Ordering::SeqCst)
        != full
    {
        let _ = window.emit("fullscreen-changed", full);
    }
}

/// The native menu bar, as the UI built it from its commands (macOS; a no-op elsewhere,
/// where the menus are in the window).
#[tauri::command]
fn set_menu(
    handle: tauri::AppHandle,
    state: tauri::State<'_, menu::MenuState>,
    bar: charted_core::shell::MenuBar,
) -> Result<(), ApiError> {
    if !cfg!(target_os = "macos") {
        return Ok(());
    }
    menu::show(&handle, &state, bar).map_err(|message| ApiError {
        code: "menu".into(),
        message,
        detail: None,
    })
}

/// Spike command used by the WebKitGTK performance page (`?spike`).
#[tauri::command]
async fn spike_arrow(rows: u64) -> Result<Response, String> {
    // The WebKitGTK performance spike (docs/perf.md); not part of release builds.
    if !cfg!(debug_assertions) {
        return Err("not available in release builds".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let conn = duckdb::Connection::open_in_memory().map_err(|e| e.to_string())?;
        let sql = format!(
            "SELECT range AS id, DATE '2022-01-01' + CAST(range / 700 AS INTEGER) AS order_date, \
             (range % 40)::INTEGER AS store, 'Product ' || (range % 800) AS product, \
             (1 + range % 5)::INTEGER AS quantity, (10 + (range * 7919) % 300)::DOUBLE AS amount \
             FROM range({rows})"
        );
        charted_engine::query_arrow_ipc(&conn, &sql)
            .map(Response::new)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn state_dir() -> PathBuf {
    charted_core::os::state_dir()
}

fn gui(path: Option<PathBuf>, screenshot: Option<PathBuf>, export_pdf: Option<PathBuf>) {
    // The Wayland app id and X11 class come from the program name; it must match the
    // .desktop file so Hyprland and the launcher associate the window with charted.
    #[cfg(target_os = "linux")]
    glib::set_prgname(Some("charted"));
    #[cfg(target_os = "macos")]
    login_path();
    let initial = path.map(|p| {
        charted_core::os::canonicalize(&p)
            .unwrap_or(p)
            .display()
            .to_string()
    });
    charted_core::crash::install_hook(state_dir());
    let app = Arc::new(Mutex::new(App::new(state_dir())));
    // A screenshot or PDF run is a command, not somebody at work: it asks nothing.
    let alone = screenshot.is_some() || export_pdf.is_some();
    let shared = Shared {
        app,
        agent: Mutex::new(None),
        initial: Mutex::new(initial),
        env: EnvPaths::from_env(),
        quit: Default::default(),
        fullscreen: Default::default(),
        alone,
    };
    // A screenshot or PDF run has nobody to answer "save changes?": its exit is final.
    if alone {
        shared.quit.confirm();
    }

    let builder = tauri::Builder::default().plugin(tauri_plugin_updater::Builder::new().build());
    // Linux uses the desktop portal and xdg-open instead.
    #[cfg(not(target_os = "linux"))]
    let builder = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());
    // The window opens where and as large as it was left. Screenshots and PDF export
    // keep the configured size.
    let builder = if screenshot.is_none() && export_pdf.is_none() {
        use tauri_plugin_window_state::StateFlags;
        builder.plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(
                    StateFlags::SIZE
                        | StateFlags::POSITION
                        | StateFlags::MAXIMIZED
                        | StateFlags::FULLSCREEN,
                )
                .build(),
        )
    } else {
        builder
    };
    // macOS: charted's own menu bar from the start, so that Tauri's default one (whose
    // Quit exits without asking) is never shown. The UI replaces it with the full one.
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu::startup);
    builder
        .manage(shared)
        .manage(menu::MenuState::default())
        .on_menu_event(|handle, event| menu::on_event(handle, event.id().as_ref()))
        .invoke_handler(tauri::generate_handler![
            rpc,
            data,
            agent,
            env,
            initial_path,
            pick,
            quit,
            quit_question,
            unapplied,
            is_fullscreen,
            draw_interface,
            set_menu,
            open_issue,
            spike_arrow,
            pdf::print_pdf,
            pdf::print_dialog,
            pdf::exit_with,
            updates::updates
        ])
        .setup(move |tauri_app| {
            #[cfg(target_os = "macos")]
            leaving::terminate::install(tauri_app.handle());
            let handle = tauri_app.handle().clone();
            let paths = EnvPaths::from_env();
            let watch_paths = paths.clone();
            let watcher = watch::spawn(watch_paths, move |_change| {
                let _ = handle.emit("env-changed", EnvSnapshot::read(&paths));
            });
            // Keep the watcher alive for the app's lifetime.
            tauri_app.manage(watcher);
            let handle = tauri_app.handle().clone();
            let app = tauri_app.state::<Shared>().app.clone();
            // Before the UI draws, so that it doesn't change size in front of the user.
            let size = lock(&app).interface_size();
            if let Some(window) = tauri_app.get_webview_window("main")
                && let Err(e) = draw_at(&window, size)
            {
                eprintln!("charted: couldn't set the size of the interface: {e}");
            }
            match Host::start(app, move |push| {
                let _ = match push {
                    Push::State(s) => handle.emit("state-changed", s),
                    Push::Agent(a) => handle.emit("agent-event", a),
                };
            }) {
                Ok(host) => {
                    *tauri_app
                        .state::<Shared>()
                        .agent
                        .lock()
                        .unwrap_or_else(|p| p.into_inner()) = Some(host)
                }
                Err(e) => eprintln!("charted: the agent's socket couldn't start: {e}"),
            }
            tauri_app.manage(updates::start(tauri_app.handle(), alone));
            if let Some(file) = screenshot.clone() {
                screenshot::schedule(tauri_app.handle().clone(), file);
            }
            if let Some(file) = export_pdf.clone() {
                pdf::schedule(tauri_app.handle().clone(), file);
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => leaving::on_close(window, api),
            WindowEvent::Resized(_) => on_resize(window),
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("error while building charted")
        .run(|app_handle, event| {
            // macOS hands files opened from the Finder to the running app, not as
            // arguments; the UI opens the next one it takes from initial_path.
            #[cfg(target_os = "macos")]
            if let RunEvent::Opened { urls } = &event
                && let Some(path) = urls.iter().find_map(|u| u.to_file_path().ok())
            {
                *app_handle
                    .state::<Shared>()
                    .initial
                    .lock()
                    .unwrap_or_else(|p| p.into_inner()) = Some(path.display().to_string());
                let _ = app_handle.emit("open-file", ());
            }
            // An exit nobody confirmed is stopped while work is unsaved, and asked about.
            if let RunEvent::ExitRequested { code, api, .. } = &event {
                leaving::on_exit(app_handle, *code, api);
            }
            // Let queries still running on other threads finish (or stop) before the
            // process exits and DuckDB's static data goes away.
            if let RunEvent::Exit = event {
                end_work(app_handle);
            }
        });
}

/// Ends the agent and the running queries, before the process goes.
fn end_work(handle: &tauri::AppHandle) {
    let host = handle
        .state::<Shared>()
        .agent
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();
    if let Some(host) = host {
        host.shutdown();
    }
    charted_core::api::shutdown(std::time::Duration::from_secs(3));
}

/// Apps opened from the Finder get launchd's short PATH, without Homebrew or
/// `~/.local/bin` where the agents are installed: take the login shell's
/// (`charted_core::os::login_shell_path`, which AI setup's "Check again" reads anew).
#[cfg(target_os = "macos")]
fn login_path() {
    if let Some(path) = charted_core::os::login_shell_path() {
        // SAFETY: still single-threaded, before Tauri starts.
        unsafe { std::env::set_var("PATH", path) };
    }
}

fn main() {
    let cli = charted_cli::Cli::parse();
    match cli.command {
        None => gui(None, None, None),
        Some(charted_cli::Command::Open {
            path,
            screenshot,
            export_pdf,
        }) => gui(path, screenshot, export_pdf),
        Some(cmd) => std::process::exit(charted_cli::run(cmd)),
    }
}
