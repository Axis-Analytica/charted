//! Updates: when charted asks whether there is a newer version, what it remembers of the
//! answer, and what may happen next. No network and no window here: the shell brings the
//! `Feed` (src-tauri/src/updates.rs, on Tauri's updater plugin), the development server a
//! scripted one, so all of this is tested without either.
//!
//! The rules (docs/PRIVACY.md states them to users):
//! - the automatic check runs at most once a day, counting attempts, and can be turned off;
//!   when it fails, nobody is told;
//! - nothing is downloaded or installed until the user asks for it;
//! - an app that a package manager installed is never replaced: the user gets a notice;
//! - with no signing key in the app (`Feed::configured`), there are no updates at all.

use crate::ApiError;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use ts_rs::TS;

/// Seconds between automatic checks.
const DAY: u64 = 24 * 60 * 60;

const FILE: &str = "updates.json";

/// How this copy of charted was installed, which decides who updates it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum InstallKind {
    /// A Mac app put in place by hand (from the `.dmg`).
    MacApp,
    /// The Windows setup program.
    Setup,
    AppImage,
    /// A Mac app running from its disk image, or from where macOS runs a download it
    /// hasn't let go of yet: a read-only place.
    DiskImage,
    Homebrew,
    Winget,
    /// The `.msi`, which IT departments roll out.
    Msi,
    Deb,
    Rpm,
    Pacman,
    /// Built from source, unpacked by hand, or packaged by someone else.
    Other,
}

impl InstallKind {
    /// Whether charted may replace itself. Everything else belongs to a package manager
    /// (or to nobody charted knows of), and only gets a notice.
    pub fn updates_itself(self) -> bool {
        matches!(self, Self::MacApp | Self::Setup | Self::AppImage)
    }
}

/// What the bundler wrote into the program about the package it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bundle {
    MacApp,
    Nsis,
    Msi,
    AppImage,
    Deb,
    Rpm,
}

/// Where to look when working out the `InstallKind`; tests point it at made-up folders.
#[derive(Debug, Clone, Default)]
pub struct Install {
    pub bundle: Option<Bundle>,
    pub exe: PathBuf,
    /// `$APPIMAGE`, set by the AppImage's own start-up code.
    pub appimage: Option<PathBuf>,
    /// Homebrew's folders of installed casks.
    pub caskrooms: Vec<PathBuf>,
    /// pacman's list of installed packages.
    pub pacman: PathBuf,
}

/// The file beside `charted.exe` that names the package manager that ran the setup program
/// (src-tauri/windows/hooks.nsh writes it, when winget's manifest passes `/INSTALLEDBY`).
pub const INSTALLED_BY: &str = "installed-by.txt";

impl Install {
    /// This process, on this machine.
    pub fn here(bundle: Option<Bundle>) -> Self {
        let mut caskrooms: Vec<PathBuf> = ["/opt/homebrew/Caskroom", "/usr/local/Caskroom"]
            .map(PathBuf::from)
            .into();
        if let Some(prefix) = std::env::var_os("HOMEBREW_PREFIX") {
            caskrooms.push(PathBuf::from(prefix).join("Caskroom"));
        }
        Self {
            bundle,
            exe: std::env::current_exe().unwrap_or_default(),
            appimage: std::env::var_os("APPIMAGE").map(PathBuf::from),
            caskrooms,
            pacman: "/var/lib/pacman/local".into(),
        }
    }

    pub fn kind(&self) -> InstallKind {
        match self.bundle {
            Some(Bundle::MacApp) => self.mac(),
            Some(Bundle::Msi) => InstallKind::Msi,
            Some(Bundle::Nsis) => self.setup(),
            Some(Bundle::Deb) => InstallKind::Deb,
            Some(Bundle::Rpm) => InstallKind::Rpm,
            // Unpacked, an AppImage has no single file to replace.
            Some(Bundle::AppImage) if self.appimage.as_deref().is_some_and(Path::is_file) => {
                InstallKind::AppImage
            }
            Some(Bundle::AppImage) => InstallKind::Other,
            None if self.exe.starts_with("/usr") && self.in_pacman() => InstallKind::Pacman,
            None => InstallKind::Other,
        }
    }

    fn mac(&self) -> InstallKind {
        // …/charted.app/Contents/MacOS/charted
        let app = self.exe.ancestors().nth(3);
        let Some(app) = app.filter(|a| a.extension().is_some_and(|e| e == "app")) else {
            return InstallKind::Other;
        };
        if self.caskrooms.iter().any(|c| cask_of(c, app)) {
            return InstallKind::Homebrew;
        }
        let translocated = app
            .components()
            .any(|c| c.as_os_str() == "AppTranslocation");
        if translocated || app.parent().is_some_and(read_only) {
            return InstallKind::DiskImage;
        }
        InstallKind::MacApp
    }

    fn setup(&self) -> InstallKind {
        let by = self.exe.with_file_name(INSTALLED_BY);
        match std::fs::read_to_string(by) {
            Ok(by) if by.trim().eq_ignore_ascii_case("winget") => InstallKind::Winget,
            _ => InstallKind::Setup,
        }
    }

    fn in_pacman(&self) -> bool {
        // Folders are named <package>-<version>-<release>: charted-1.7.0-1,
        // charted-bin-1.7.0-1.
        std::fs::read_dir(&self.pacman).is_ok_and(|dir| {
            dir.flatten().any(|e| {
                let name = e.file_name();
                let name = name.to_string_lossy();
                let mut parts = name.rsplitn(3, '-');
                let package = parts.nth(2);
                matches!(package, Some("charted" | "charted-bin"))
            })
        })
    }
}

/// Whether Homebrew installed the app at `app`: its cask's folder holds a link to it. (A
/// copy put elsewhere by hand is not Homebrew's.)
fn cask_of(caskroom: &Path, app: &Path) -> bool {
    let Ok(versions) = std::fs::read_dir(caskroom.join("charted")) else {
        return false;
    };
    let mut links = versions
        .flatten()
        .map(|v| v.path().join("charted.app"))
        .filter(|l| l.symlink_metadata().is_ok())
        .peekable();
    if links.peek().is_none() {
        // No link to go by: the cask is installed, so take the app for its.
        return true;
    }
    let app = crate::os::canonicalize(app).unwrap_or_else(|_| app.to_path_buf());
    links.any(|l| crate::os::canonicalize(&l).is_ok_and(|l| l == app))
}

/// Whether `dir` is on a file system nobody can write to (a disk image). A folder that
/// only an administrator can write to is not: the updater asks for the password there.
#[cfg(unix)]
fn read_only(dir: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: a valid NUL-terminated path, which the call only reads.
    unsafe {
        libc::access(path.as_ptr(), libc::W_OK) != 0
            && std::io::Error::last_os_error().raw_os_error() == Some(libc::EROFS)
    }
}

#[cfg(not(unix))]
fn read_only(_: &Path) -> bool {
    false
}

/// Whether `offered` is worth offering to someone running `current`: a higher version by
/// semantic versioning, and a pre-release only to someone already on one. Anything that
/// isn't a version is not.
pub fn newer(current: &str, offered: &str) -> bool {
    let parse = |v: &str| Version::parse(v.trim().trim_start_matches('v'));
    match (parse(current), parse(offered)) {
        (Ok(current), Ok(offered)) => {
            offered.cmp_precedence(&current).is_gt()
                && (offered.pre.is_empty() || !current.pre.is_empty())
        }
        _ => false,
    }
}

/// Whether `key` can be the public half of a signing key as Tauri writes it: base64 of
/// minisign's two lines. An empty setting is the ordinary "not set up yet".
pub fn is_public_key(key: &str) -> bool {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let Some(text) = b64
        .decode(key.trim())
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
    else {
        return false;
    };
    let mut lines = text.lines();
    lines.next().is_some_and(|l| l.starts_with("untrusted comment:"))
        // An algorithm name (2 bytes), a key number (8) and the key (32).
        && lines
            .next()
            .and_then(|l| b64.decode(l.trim()).ok())
            .is_some_and(|b| b.len() == 42 && b.starts_with(b"Ed"))
}

/// Why an update didn't happen, as far as the user can do something about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum UpdateProblem {
    /// No answer from the server.
    Offline,
    /// An answer that is no list of releases.
    Server,
    /// The download isn't what charted's makers signed.
    Signature,
    /// The new version couldn't be put in place.
    Install,
    /// The user stopped the download.
    Cancelled,
    /// The open project has unsaved changes: the caller asks about them first.
    Unsaved,
}

/// A problem and the technical reason, for the dialog's small print.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateError {
    pub problem: UpdateProblem,
    pub detail: String,
}

impl UpdateError {
    pub fn new(problem: UpdateProblem, detail: impl ToString) -> Self {
        Self {
            problem,
            detail: detail.to_string(),
        }
    }
}

/// Where new versions come from and how one is put in place. Every call blocks.
pub trait Feed: Send + Sync {
    /// Whether the app has a public key to check updates against.
    fn configured(&self) -> bool;
    fn kind(&self) -> InstallKind;
    /// The version on offer, when it is `newer` than `current`.
    fn latest(&self, current: &str) -> Result<Option<String>, UpdateError>;
    /// Fetches `version`, which `latest` has just named, and checks its signature. `progress` gets the bytes so far and in
    /// all, and answers whether to go on.
    fn download(
        &self,
        version: &str,
        progress: &(dyn Fn(u64, Option<u64>) -> bool + Sync),
    ) -> Result<(), UpdateError>;
    /// Puts what was downloaded in place and starts it. Must refuse with `Unsaved`, having
    /// changed nothing, while the project has unsaved changes.
    fn install(&self) -> Result<(), UpdateError>;
}

/// What the user chose and what the last check said (`<state dir>/updates.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    automatic: bool,
    /// The last time a check was tried, whether or not it got an answer (seconds since
    /// 1970).
    tried: u64,
    /// The last time one got an answer.
    answered: Option<u64>,
    /// The newer version it named.
    found: Option<String>,
    /// The version the user said "Not now" to.
    dismissed: Option<String>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            automatic: true,
            tried: 0,
            answered: None,
            found: None,
            dismissed: None,
        }
    }
}

impl Kept {
    fn read(state_dir: &Path) -> Self {
        std::fs::read(state_dir.join(FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Whether it was written: without that, "once a day" can't be kept.
    fn write(&self, state_dir: &Path) -> bool {
        let _ = std::fs::create_dir_all(state_dir);
        let part = state_dir.join(format!("{FILE}.part"));
        std::fs::write(&part, serde_json::to_vec_pretty(self).unwrap_or_default()).is_ok()
            && std::fs::rename(part, state_dir.join(FILE)).is_ok()
    }

    fn due(&self, now: u64) -> bool {
        // A clock that was set back must not put the next check off for years.
        self.automatic && (now >= self.tried.saturating_add(DAY) || now < self.tried)
    }
}

/// What is going on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum UpdatePhase {
    Idle,
    Checking,
    Downloading {
        #[ts(type = "number")]
        done: u64,
        #[ts(type = "number | null")]
        total: Option<u64>,
    },
    /// Downloaded and checked; a restart puts it in place.
    Ready,
    Installing,
    Failed {
        problem: UpdateProblem,
        detail: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateStatus {
    /// Goes up with every status: a reply and a pushed one can arrive in either order, and
    /// the newer wins.
    #[ts(type = "number")]
    pub revision: u64,
    /// False: this build has no updates (no signing key), and nothing about them is shown.
    pub configured: bool,
    pub kind: InstallKind,
    pub updates_itself: bool,
    pub current: String,
    pub automatic: bool,
    /// The last answer from the server (seconds since 1970).
    #[ts(type = "number | null")]
    pub checked: Option<u64>,
    /// A version newer than this one.
    pub found: Option<String>,
    /// That version's page on GitHub.
    pub page: Option<String>,
    /// Whether to tell the user about it unasked.
    pub notice: bool,
    pub phase: UpdatePhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum UpdateRequest {
    Status,
    /// The user asks now; the automatic one is `Updates::tick`.
    Check,
    SetAutomatic {
        on: bool,
    },
    /// "Not now", for the version found.
    Dismiss,
    Download,
    /// Stops a download.
    Cancel,
    /// Puts the downloaded version in place and restarts. The error `unsaved` says to ask
    /// about the project's changes first.
    Install,
}

struct Inner {
    kept: Kept,
    phase: UpdatePhase,
    cancel: bool,
    revision: u64,
}

/// Called with every change, to show it.
type Push = Box<dyn Fn(UpdateStatus) + Send + Sync>;

pub struct Updates {
    feed: Arc<dyn Feed>,
    state_dir: PathBuf,
    current: String,
    push: Push,
    inner: Mutex<Inner>,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Updates {
    pub fn new(
        feed: Arc<dyn Feed>,
        state_dir: &Path,
        push: impl Fn(UpdateStatus) + Send + Sync + 'static,
    ) -> Self {
        Self::with_version(feed, state_dir, env!("CARGO_PKG_VERSION"), push)
    }

    fn with_version(
        feed: Arc<dyn Feed>,
        state_dir: &Path,
        current: &str,
        push: impl Fn(UpdateStatus) + Send + Sync + 'static,
    ) -> Self {
        Self {
            feed,
            state_dir: state_dir.to_path_buf(),
            current: current.into(),
            push: Box::new(push),
            inner: Mutex::new(Inner {
                kept: Kept::read(state_dir),
                phase: UpdatePhase::Idle,
                cancel: false,
                revision: 0,
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn status(&self) -> UpdateStatus {
        let configured = self.feed.configured();
        let kind = self.feed.kind();
        let mut inner = self.lock();
        inner.revision += 1;
        // What was found before the update that is now running is old news.
        let found = inner
            .kept
            .found
            .clone()
            .filter(|v| configured && newer(&self.current, v));
        UpdateStatus {
            revision: inner.revision,
            configured,
            kind,
            updates_itself: kind.updates_itself(),
            current: self.current.clone(),
            automatic: inner.kept.automatic,
            checked: inner.kept.answered,
            page: found.as_deref().map(crate::crash::release_page),
            notice: inner.kept.automatic
                && inner.phase == UpdatePhase::Idle
                && found.is_some()
                && found != inner.kept.dismissed,
            found,
            phase: inner.phase.clone(),
        }
    }

    fn show(&self, phase: UpdatePhase) {
        self.lock().phase = phase;
        (self.push)(self.status());
    }

    /// Goes to `phase` unless something is already going on.
    fn begin(&self, phase: UpdatePhase) -> bool {
        {
            let mut inner = self.lock();
            if matches!(
                inner.phase,
                UpdatePhase::Checking | UpdatePhase::Downloading { .. } | UpdatePhase::Installing
            ) {
                return false;
            }
            inner.phase = phase;
            inner.cancel = false;
        }
        (self.push)(self.status());
        true
    }

    fn failed(&self, e: UpdateError) {
        self.show(UpdatePhase::Failed {
            problem: e.problem,
            detail: e.detail,
        });
    }

    /// The automatic check, when one is due. Call it at the start and now and then after.
    pub fn tick(&self) {
        self.tick_at(now());
    }

    fn tick_at(&self, now: u64) {
        if !self.feed.configured() {
            return;
        }
        {
            let mut inner = self.lock();
            // What went wrong yesterday is no reason not to look today.
            if !matches!(inner.phase, UpdatePhase::Idle | UpdatePhase::Failed { .. }) {
                return;
            }
            // Another window of charted may have checked, or turned it off, since.
            inner.kept = Kept::read(&self.state_dir);
            if !inner.kept.due(now) {
                return;
            }
        }
        self.check(now, true);
    }

    fn check(&self, now: u64, automatic: bool) {
        if !self.begin(UpdatePhase::Checking) {
            return;
        }
        // Written down before asking, so that a crash or a second window can't ask again.
        let written = {
            let mut inner = self.lock();
            inner.kept.tried = now;
            inner.kept.write(&self.state_dir)
        };
        if automatic && !written {
            return self.show(UpdatePhase::Idle);
        }
        match self.feed.latest(&self.current) {
            Ok(found) => {
                {
                    let mut inner = self.lock();
                    inner.kept.answered = Some(now);
                    inner.kept.found = found.filter(|v| newer(&self.current, v));
                    inner.kept.write(&self.state_dir);
                }
                self.show(UpdatePhase::Idle);
            }
            Err(e) if automatic => {
                tracing::debug!("no answer about updates: {}", e.detail);
                self.show(UpdatePhase::Idle);
            }
            Err(e) => self.failed(e),
        }
    }

    fn download(&self) {
        // Pressed while a check is still running: it is what the user wants next, so it
        // waits rather than being dropped (a check gives up by itself after a while).
        while self.lock().phase == UpdatePhase::Checking {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let status = self.status();
        if status.found.is_none()
            || !status.updates_itself
            || status.phase == UpdatePhase::Ready
            || !self.begin(UpdatePhase::Downloading {
                done: 0,
                total: None,
            })
        {
            return;
        }
        // The version may have been found days ago: what is out now is what is fetched.
        let version = match self.feed.latest(&self.current) {
            Ok(found) => {
                let found = found.filter(|v| newer(&self.current, v));
                let mut inner = self.lock();
                inner.kept.answered = Some(now());
                inner.kept.found = found.clone();
                inner.kept.write(&self.state_dir);
                found
            }
            Err(e) => return self.failed(e),
        };
        let Some(version) = version else {
            return self.show(UpdatePhase::Idle);
        };
        // A step of the bar at a time, not one push per packet.
        let shown = Mutex::new(0u64);
        let progress = |done: u64, total: Option<u64>| {
            let step = total.map_or(1 << 20, |t| (t / 100).max(1));
            let mut last = shown.lock().unwrap_or_else(|p| p.into_inner());
            if done >= *last + step {
                *last = done;
                drop(last);
                self.show(UpdatePhase::Downloading { done, total });
            }
            !self.lock().cancel
        };
        match self.feed.download(&version, &progress) {
            Ok(()) => self.show(UpdatePhase::Ready),
            Err(e) if e.problem == UpdateProblem::Cancelled => self.show(UpdatePhase::Idle),
            Err(e) => self.failed(e),
        }
    }

    fn install(&self) -> Result<(), ApiError> {
        {
            let mut inner = self.lock();
            if inner.phase != UpdatePhase::Ready {
                return Ok(());
            }
            inner.phase = UpdatePhase::Installing;
        }
        (self.push)(self.status());
        match self.feed.install() {
            // charted is restarting.
            Ok(()) => Ok(()),
            Err(e) if e.problem == UpdateProblem::Unsaved => {
                self.show(UpdatePhase::Ready);
                Err(ApiError {
                    code: "unsaved".into(),
                    message: "the project has unsaved changes".into(),
                    detail: None,
                })
            }
            Err(e) => {
                self.failed(e);
                Ok(())
            }
        }
    }

    /// Carries out a request, waiting for what it starts; `push` tells of the steps.
    pub fn handle(&self, request: UpdateRequest) -> Result<UpdateStatus, ApiError> {
        if self.feed.configured() {
            match request {
                UpdateRequest::Status => {}
                UpdateRequest::Check => {
                    // What is downloaded and waiting stays so.
                    if self.lock().phase != UpdatePhase::Ready {
                        self.check(now(), false);
                    }
                }
                UpdateRequest::SetAutomatic { on } => {
                    let mut inner = self.lock();
                    inner.kept.automatic = on;
                    inner.kept.write(&self.state_dir);
                }
                UpdateRequest::Dismiss => {
                    let mut inner = self.lock();
                    inner.kept.dismissed = inner.kept.found.clone();
                    inner.kept.write(&self.state_dir);
                }
                UpdateRequest::Download => self.download(),
                UpdateRequest::Cancel => self.lock().cancel = true,
                UpdateRequest::Install => self.install()?,
            }
        } else {
            self.lock().phase = UpdatePhase::Idle;
        }
        Ok(self.status())
    }
}

/// A feed that follows a script: a JSON file, read anew at every question. The development
/// server's end-to-end tests write it; the app never uses it.
///
/// `{ "kind": "macApp", "version": "9.9.9", "fail": "offline", "ms": 300 }`; no file, no
/// updates. `install` writes `<file>.installed`.
pub struct ScriptedFeed {
    pub file: PathBuf,
    /// Whether the open project has unsaved changes.
    pub dirty: Box<dyn Fn() -> bool + Send + Sync>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Script {
    kind: InstallKind,
    #[serde(default)]
    version: Option<String>,
    /// What goes wrong, at the step it belongs to.
    #[serde(default)]
    fail: Option<UpdateProblem>,
    /// How long each step takes.
    #[serde(default)]
    ms: u64,
}

impl ScriptedFeed {
    fn script(&self) -> Option<Script> {
        serde_json::from_slice(&std::fs::read(&self.file).ok()?).ok()
    }

    fn step(&self, fails: &[UpdateProblem]) -> Result<Script, UpdateError> {
        let s = self
            .script()
            .ok_or_else(|| UpdateError::new(UpdateProblem::Server, "no script"))?;
        std::thread::sleep(std::time::Duration::from_millis(s.ms));
        match s.fail {
            Some(p) if fails.contains(&p) => Err(UpdateError::new(p, "the script says so")),
            _ => Ok(s),
        }
    }
}

impl Feed for ScriptedFeed {
    fn configured(&self) -> bool {
        self.script().is_some()
    }
    fn kind(&self) -> InstallKind {
        self.script().map_or(InstallKind::Other, |s| s.kind)
    }
    fn latest(&self, _: &str) -> Result<Option<String>, UpdateError> {
        let log = self.file.with_extension("asked");
        let asked = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::write(log, asked + "x");
        Ok(self
            .step(&[UpdateProblem::Offline, UpdateProblem::Server])?
            .version)
    }
    fn download(
        &self,
        _: &str,
        progress: &(dyn Fn(u64, Option<u64>) -> bool + Sync),
    ) -> Result<(), UpdateError> {
        for part in 1..=20 {
            self.step(&[])?;
            if !progress((part * 5) << 20, Some(100 << 20)) {
                return Err(UpdateError::new(UpdateProblem::Cancelled, ""));
            }
        }
        self.step(&[UpdateProblem::Signature]).map(|_| ())
    }
    fn install(&self) -> Result<(), UpdateError> {
        if (self.dirty)() {
            return Err(UpdateError::new(UpdateProblem::Unsaved, ""));
        }
        self.step(&[UpdateProblem::Install])?;
        let _ = std::fs::write(self.file.with_extension("installed"), "");
        Ok(())
    }
}

#[cfg(test)]
mod tests;
