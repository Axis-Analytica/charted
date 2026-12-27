//! Updates in the app: `charted_core::updates` decides what happens and when; this is its
//! `Feed`, on Tauri's updater plugin, and the timer of the automatic check.
//!
//! The plugin's own commands are in no capability, so the page can't call them: it has the
//! one command `updates`. What is asked is one fixed address (tauri.conf.json), with
//! nothing about the user in it, or even charted's version. With no public key in
//! tauri.conf.json nothing is ever asked.

use crate::{Shared, leaving};
use charted_core::ApiError;
use charted_core::updates::{
    Bundle, Feed, Install, InstallKind, UpdateError, UpdateProblem, UpdateRequest, UpdateStatus,
    Updates, is_public_key, newer,
};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::utils::config::BundleType;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Error, Update, Updater, UpdaterExt};

/// How long after the start the first automatic check may run, and how often after that
/// it is looked whether one is due (charted can stay open for days).
const FIRST: Duration = Duration::from_secs(10);
const AGAIN: Duration = Duration::from_secs(60 * 60);

/// How long to wait for an answer, and for the next part of a download.
const ANSWER: Duration = Duration::from_secs(20);
const STALLED: Duration = Duration::from_secs(60);

fn bundle() -> Option<Bundle> {
    match tauri::utils::platform::bundle_type()? {
        BundleType::App | BundleType::Dmg => Some(Bundle::MacApp),
        BundleType::Nsis => Some(Bundle::Nsis),
        BundleType::Msi => Some(Bundle::Msi),
        BundleType::AppImage => Some(Bundle::AppImage),
        BundleType::Deb => Some(Bundle::Deb),
        BundleType::Rpm => Some(Bundle::Rpm),
    }
}

/// What a failure means to the user, whatever step it came from.
fn problem(e: &Error, otherwise: UpdateProblem) -> UpdateProblem {
    match e {
        Error::Reqwest(e) if e.is_decode() || e.is_status() => UpdateProblem::Server,
        Error::Reqwest(_) => UpdateProblem::Offline,
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => UpdateProblem::Signature,
        Error::ReleaseNotFound
        | Error::Serialization(_)
        | Error::Network(_)
        | Error::TargetNotFound(_)
        | Error::TargetsNotFound(_) => UpdateProblem::Server,
        _ => otherwise,
    }
}

fn failure(e: &Error, otherwise: UpdateProblem) -> UpdateError {
    UpdateError::new(problem(e, otherwise), e)
}

/// The version announced, and the plugin's own account of how to fetch it: absent where
/// the release has no download this copy could use, which a copy that only shows a notice
/// doesn't need.
type Answer = Option<(String, Option<Update>)>;

async fn ask(
    build: impl FnOnce() -> tauri_plugin_updater::UpdaterBuilder,
) -> Result<Answer, UpdateError> {
    let announced = Arc::new(Mutex::new(None));
    let seen = announced.clone();
    let updater: Updater = build()
        .version_comparator(move |current, release| {
            let version = release.version.to_string();
            let newer = newer(&current.to_string(), &version);
            if newer {
                *seen.lock().unwrap_or_else(|p| p.into_inner()) = Some(version);
            }
            newer
        })
        .timeout(ANSWER)
        .configure_client(|c| c.connect_timeout(ANSWER).read_timeout(STALLED))
        .build()
        .map_err(|e| failure(&e, UpdateProblem::Server))?;
    let update = match updater.check().await {
        Ok(update) => update,
        Err(Error::TargetsNotFound(_)) => None,
        Err(e) => return Err(failure(&e, UpdateProblem::Server)),
    };
    let version = announced.lock().unwrap_or_else(|p| p.into_inner()).take();
    Ok(version.map(|v| (v, update)))
}

/// Downloads and checks the signature. `progress` answers whether to go on, and is asked
/// also while nothing arrives, so that Cancel works on a stalled connection.
async fn fetch(
    update: &Update,
    progress: &(dyn Fn(u64, Option<u64>) -> bool + Sync),
) -> Result<Vec<u8>, UpdateError> {
    let so_far = Mutex::new((0u64, None));
    let state = || *so_far.lock().unwrap_or_else(|p| p.into_inner());
    let download = update.download(
        |bytes, total| {
            let mut s = so_far.lock().unwrap_or_else(|p| p.into_inner());
            *s = (s.0 + bytes as u64, total);
        },
        || {},
    );
    let stopped = async {
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let (done, total) = state();
            if !progress(done, total) {
                return;
            }
        }
    };
    tokio::select! {
        bytes = download => bytes.map_err(|e| failure(&e, UpdateProblem::Server)),
        () = stopped => Err(UpdateError::new(UpdateProblem::Cancelled, "")),
    }
}

/// A download that is checked and waits for the restart.
struct Fetched {
    update: Update,
    bytes: Vec<u8>,
}

struct AppFeed {
    handle: AppHandle,
    configured: bool,
    kind: OnceLock<InstallKind>,
    /// What the last check named, for the download that follows it.
    offered: Mutex<Option<(String, Update)>>,
    fetched: Mutex<Option<Fetched>>,
}

impl AppFeed {
    fn new(handle: &AppHandle) -> Self {
        let key = handle.config().plugins.0.get("updater");
        let key = key.and_then(|u| u["pubkey"].as_str()).unwrap_or_default();
        Self {
            handle: handle.clone(),
            // A development build is not something to update.
            configured: !cfg!(debug_assertions) && is_public_key(key),
            kind: OnceLock::new(),
            offered: Mutex::new(None),
            fetched: Mutex::new(None),
        }
    }

    fn ask(&self) -> Result<Answer, UpdateError> {
        let handle = self.handle.clone();
        tauri::async_runtime::block_on(ask(move || builder(&handle)))
    }
}

/// The plugin's builder. On Windows it ends the process itself once the setup program has
/// started, so the agent and the running queries are ended first, as any exit does.
fn builder(handle: &AppHandle) -> tauri_plugin_updater::UpdaterBuilder {
    let builder = handle.updater_builder();
    #[cfg(windows)]
    let builder = {
        let handle = handle.clone();
        builder.on_before_exit(move || {
            crate::end_work(&handle);
            handle.cleanup_before_exit();
        })
    };
    builder
}

impl Feed for AppFeed {
    fn configured(&self) -> bool {
        self.configured
    }

    fn kind(&self) -> InstallKind {
        *self.kind.get_or_init(|| Install::here(bundle()).kind())
    }

    fn latest(&self, _: &str) -> Result<Option<String>, UpdateError> {
        let Some((version, update)) = self.ask()? else {
            return Ok(None);
        };
        if self.kind().updates_itself() {
            // A release without a file for this system is one this copy can't take.
            let update = update.ok_or_else(|| {
                UpdateError::new(UpdateProblem::Server, "no download for this system")
            })?;
            *self.offered.lock().unwrap_or_else(|p| p.into_inner()) =
                Some((version.clone(), update));
        }
        Ok(Some(version))
    }

    fn download(
        &self,
        version: &str,
        progress: &(dyn Fn(u64, Option<u64>) -> bool + Sync),
    ) -> Result<(), UpdateError> {
        let offered = {
            let offered = self.offered.lock().unwrap_or_else(|p| p.into_inner());
            offered.clone().filter(|(v, _)| v == version)
        };
        let (_, update) = offered.ok_or_else(|| {
            UpdateError::new(
                UpdateProblem::Server,
                format!("nothing to fetch for {version}"),
            )
        })?;
        let bytes = tauri::async_runtime::block_on(fetch(&update, progress))?;
        *self.fetched.lock().unwrap_or_else(|p| p.into_inner()) = Some(Fetched { update, bytes });
        Ok(())
    }

    fn install(&self) -> Result<(), UpdateError> {
        let mut fetched = self.fetched.lock().unwrap_or_else(|p| p.into_inner());
        let Some(f) = fetched.as_ref() else {
            return Err(UpdateError::new(
                UpdateProblem::Install,
                "nothing downloaded",
            ));
        };
        let done = leaving::restart(&self.handle, || {
            f.update
                .install(&f.bytes)
                .map_err(|e| failure(&e, UpdateProblem::Install))
        });
        match done {
            None => Err(UpdateError::new(UpdateProblem::Unsaved, "")),
            Some(result) => {
                *fetched = None;
                result
            }
        }
    }
}

/// Starts updates for the app: the state behind the command `updates`, and the timer of
/// the automatic check (not in a run with nobody there, `alone`).
pub fn start(handle: &AppHandle, alone: bool) -> Arc<Updates> {
    let state_dir = {
        let shared = handle.state::<Shared>();
        crate::lock(&shared.app).state_dir().to_path_buf()
    };
    let feed = Arc::new(AppFeed::new(handle));
    let configured = feed.configured;
    let pushed = handle.clone();
    let updates = Arc::new(Updates::new(feed, &state_dir, move |status| {
        let _ = pushed.emit("update-status", status);
    }));
    if configured && !alone {
        let updates = Arc::downgrade(&updates);
        std::thread::spawn(move || {
            std::thread::sleep(FIRST);
            while let Some(u) = updates.upgrade() {
                u.tick();
                drop(u);
                std::thread::sleep(AGAIN);
            }
        });
    }
    updates
}

#[tauri::command]
pub async fn updates(
    state: tauri::State<'_, Arc<Updates>>,
    request: UpdateRequest,
) -> Result<UpdateStatus, ApiError> {
    let updates = state.inner().clone();
    crate::blocking(move || updates.handle(request)).await
}

#[cfg(test)]
mod tests;
