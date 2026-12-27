use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// A feed whose answers a test sets.
struct Fake {
    /// How long an answer about versions takes, in milliseconds.
    slow: AtomicUsize,
    configured: bool,
    kind: InstallKind,
    latest: Mutex<Result<Option<String>, UpdateError>>,
    download: Mutex<Result<(), UpdateError>>,
    dirty: AtomicBool,
    install: Mutex<Result<(), UpdateError>>,
    asked: AtomicUsize,
    downloads: AtomicUsize,
    installs: AtomicUsize,
}

impl Feed for Fake {
    fn configured(&self) -> bool {
        self.configured
    }
    fn kind(&self) -> InstallKind {
        self.kind
    }
    fn latest(&self, _: &str) -> Result<Option<String>, UpdateError> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let ms = self.slow.load(Ordering::SeqCst) as u64;
        std::thread::sleep(std::time::Duration::from_millis(ms));
        self.latest.lock().unwrap().clone()
    }
    fn download(
        &self,
        _: &str,
        progress: &(dyn Fn(u64, Option<u64>) -> bool + Sync),
    ) -> Result<(), UpdateError> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        for done in 1..=1000 {
            if !progress(done, Some(1000)) {
                return Err(UpdateError::new(UpdateProblem::Cancelled, ""));
            }
        }
        self.download.lock().unwrap().clone()
    }
    fn install(&self) -> Result<(), UpdateError> {
        if self.dirty.load(Ordering::SeqCst) {
            return Err(UpdateError::new(UpdateProblem::Unsaved, ""));
        }
        self.installs.fetch_add(1, Ordering::SeqCst);
        self.install.lock().unwrap().clone()
    }
}

struct Bench {
    feed: Arc<Fake>,
    dir: tempfile::TempDir,
    pushed: Arc<Mutex<Vec<UpdatePhase>>>,
}

impl Bench {
    fn new(offers: Option<&str>) -> Self {
        Self::of(offers, InstallKind::MacApp, true)
    }
    fn of(offers: Option<&str>, kind: InstallKind, configured: bool) -> Self {
        Self {
            feed: Arc::new(Fake {
                slow: AtomicUsize::new(0),
                configured,
                kind,
                latest: Mutex::new(Ok(offers.map(str::to_string))),
                download: Mutex::new(Ok(())),
                dirty: AtomicBool::new(false),
                install: Mutex::new(Ok(())),
                asked: AtomicUsize::new(0),
                downloads: AtomicUsize::new(0),
                installs: AtomicUsize::new(0),
            }),
            dir: tempfile::tempdir().unwrap(),
            pushed: Default::default(),
        }
    }
    /// charted started at this version.
    fn start(&self, version: &str) -> Updates {
        let pushed = self.pushed.clone();
        Updates::with_version(self.feed.clone(), self.dir.path(), version, move |s| {
            pushed.lock().unwrap().push(s.phase)
        })
    }
    fn asked(&self) -> usize {
        self.feed.asked.load(Ordering::SeqCst)
    }
    fn fail(&self, problem: UpdateProblem) {
        *self.feed.latest.lock().unwrap() = Err(UpdateError::new(problem, "no route"));
    }
}

const T: u64 = 1_800_000_000;

#[test]
fn versions_are_compared_as_versions() {
    assert!(newer("1.7.0", "1.8.0"));
    assert!(newer("1.9.0", "1.10.0"), "not as text");
    assert!(newer("1.7.0", "v1.7.1"));
    assert!(!newer("1.8.0", "1.8.0"));
    assert!(!newer("1.8.0", "1.7.9"), "never back");
    assert!(
        !newer("1.8.0", "1.8.0+build2"),
        "the same version, built again"
    );
    assert!(!newer("1.8.0", "2.0.0-beta.1"), "no pre-release unasked");
    assert!(newer("2.0.0-beta.1", "2.0.0-beta.2"));
    assert!(newer("2.0.0-beta.1", "2.0.0"));
    assert!(!newer("1.8.0", "latest"));
    assert!(!newer("1.8.0", ""));
}

#[test]
fn a_public_key_is_told_from_junk() {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut raw = b"Ed".to_vec();
    raw.extend([7u8; 40]);
    let text = format!(
        "untrusted comment: minisign public key\n{}\n",
        b64.encode(&raw)
    );
    assert!(is_public_key(&b64.encode(&text)));
    assert!(!is_public_key(""));
    assert!(!is_public_key("  "));
    assert!(!is_public_key("PASTE THE PUBLIC KEY HERE"));
    assert!(!is_public_key(&text), "not in base64");
    let short = format!("untrusted comment: x\n{}\n", b64.encode(&raw[..20]));
    assert!(!is_public_key(&b64.encode(short)));
}

#[test]
fn the_automatic_check_runs_once_a_day_across_restarts() {
    let b = Bench::new(None);
    b.start("1.8.0").tick_at(T);
    assert_eq!(b.asked(), 1, "never checked: due at once");
    let again = b.start("1.8.0");
    again.tick_at(T + 60);
    again.tick_at(T + DAY - 1);
    assert_eq!(b.asked(), 1);
    again.tick_at(T + DAY);
    assert_eq!(b.asked(), 2);
    // A clock set back by a year doesn't stop the checks for a year.
    again.tick_at(T - 365 * DAY);
    assert_eq!(b.asked(), 3);
    again.tick_at(T - 365 * DAY + 10);
    assert_eq!(b.asked(), 3);
}

#[test]
fn two_windows_share_the_day() {
    let b = Bench::new(None);
    let (one, two) = (b.start("1.8.0"), b.start("1.8.0"));
    one.tick_at(T);
    two.tick_at(T + 1);
    assert_eq!(b.asked(), 1);
}

#[test]
fn turned_off_it_never_asks_by_itself_and_still_does_when_told_to() {
    let b = Bench::new(Some("1.9.0"));
    let u = b.start("1.8.0");
    assert!(u.status().automatic, "on until turned off");
    let s = u.handle(UpdateRequest::SetAutomatic { on: false }).unwrap();
    assert!(!s.automatic);
    u.tick_at(T);
    let later = b.start("1.8.0");
    later.tick_at(T + 9 * DAY);
    assert_eq!(b.asked(), 0, "kept across restarts");
    let s = later.handle(UpdateRequest::Check).unwrap();
    assert_eq!(b.asked(), 1);
    assert_eq!(s.found.as_deref(), Some("1.9.0"));
    assert!(!s.notice, "only the dialog that asked says so");
}

#[test]
fn turning_it_off_in_one_window_holds_in_another() {
    let b = Bench::new(None);
    let (one, two) = (b.start("1.8.0"), b.start("1.8.0"));
    one.handle(UpdateRequest::SetAutomatic { on: false })
        .unwrap();
    two.tick_at(T);
    assert_eq!(b.asked(), 0);
}

#[test]
fn without_a_key_nothing_happens() {
    let b = Bench::of(Some("9.0.0"), InstallKind::MacApp, false);
    let u = b.start("1.8.0");
    u.tick_at(T);
    for r in [
        UpdateRequest::Check,
        UpdateRequest::Download,
        UpdateRequest::Install,
    ] {
        let s = u.handle(r).unwrap();
        assert_eq!(
            (s.configured, s.found, s.phase),
            (false, None, UpdatePhase::Idle)
        );
    }
    assert_eq!(b.asked(), 0);
    assert!(b.pushed.lock().unwrap().is_empty());
    assert!(!b.dir.path().join(FILE).exists());
}

#[test]
fn a_failed_automatic_check_is_silent_and_counts_for_the_day() {
    let b = Bench::new(None);
    b.fail(UpdateProblem::Offline);
    let u = b.start("1.8.0");
    u.tick_at(T);
    let s = u.status();
    assert_eq!((s.phase, s.checked), (UpdatePhase::Idle, None));
    u.tick_at(T + 3600);
    assert_eq!(b.asked(), 1);
    assert!(
        !b.pushed
            .lock()
            .unwrap()
            .iter()
            .any(|p| matches!(p, UpdatePhase::Failed { .. }))
    );
}

#[test]
fn a_failed_check_the_user_asked_for_says_why() {
    for problem in [UpdateProblem::Offline, UpdateProblem::Server] {
        let b = Bench::new(None);
        b.fail(problem);
        let s = b.start("1.8.0").handle(UpdateRequest::Check).unwrap();
        assert_eq!(
            s.phase,
            UpdatePhase::Failed {
                problem,
                detail: "no route".into()
            }
        );
    }
}

#[test]
fn what_was_found_is_remembered_until_it_runs() {
    let b = Bench::new(Some("1.9.0"));
    b.start("1.8.0").tick_at(T);
    let s = b.start("1.8.0").status();
    assert_eq!(s.found.as_deref(), Some("1.9.0"));
    assert!(s.notice);
    assert!(crate::crash::is_project_page(&s.page.unwrap()));
    let s = b.start("1.9.0").status();
    assert_eq!((s.found, s.notice, s.page), (None, false, None));
}

#[test]
fn not_now_holds_for_that_version() {
    let b = Bench::new(Some("1.9.0"));
    let u = b.start("1.8.0");
    u.tick_at(T);
    let s = u.handle(UpdateRequest::Dismiss).unwrap();
    assert!(!s.notice);
    assert_eq!(s.found.as_deref(), Some("1.9.0"), "the dialog still has it");
    u.tick_at(T + DAY);
    assert!(!b.start("1.8.0").status().notice);
    *b.feed.latest.lock().unwrap() = Ok(Some("1.9.1".into()));
    u.tick_at(T + 2 * DAY);
    assert!(u.status().notice);
}

#[test]
fn a_server_that_offers_an_older_version_is_not_believed() {
    let b = Bench::new(Some("1.2.0"));
    let s = b.start("1.8.0").handle(UpdateRequest::Check).unwrap();
    assert_eq!((s.found, s.phase), (None, UpdatePhase::Idle));
}

#[test]
fn nothing_is_downloaded_or_installed_until_asked() {
    let b = Bench::new(Some("1.9.0"));
    let u = b.start("1.8.0");
    u.tick_at(T);
    u.handle(UpdateRequest::Check).unwrap();
    // Install before a download is nothing to do.
    u.handle(UpdateRequest::Install).unwrap();
    assert_eq!(b.feed.downloads.load(Ordering::SeqCst), 0);
    assert_eq!(b.feed.installs.load(Ordering::SeqCst), 0);
    let s = u.handle(UpdateRequest::Download).unwrap();
    assert_eq!(s.phase, UpdatePhase::Ready);
    assert_eq!(b.feed.installs.load(Ordering::SeqCst), 0);
    // Waiting for the restart, neither a check nor a second download disturbs it.
    u.tick_at(T + 5 * DAY);
    u.handle(UpdateRequest::Check).unwrap();
    let s = u.handle(UpdateRequest::Download).unwrap();
    assert_eq!(s.phase, UpdatePhase::Ready);
    assert_eq!(b.feed.downloads.load(Ordering::SeqCst), 1);
    let later = u.status().revision;
    assert!(s.revision < later, "each status is newer than the last");
    let steps = b.pushed.lock().unwrap().len();
    assert!(steps < 120, "one push per step of the bar: {steps}");
    u.handle(UpdateRequest::Install).unwrap();
    assert_eq!(b.feed.installs.load(Ordering::SeqCst), 1);
}

#[test]
fn unsaved_changes_stop_the_install_and_keep_the_download() {
    let b = Bench::new(Some("1.9.0"));
    let u = b.start("1.8.0");
    u.handle(UpdateRequest::Check).unwrap();
    u.handle(UpdateRequest::Download).unwrap();
    b.feed.dirty.store(true, Ordering::SeqCst);
    let e = u.handle(UpdateRequest::Install).unwrap_err();
    assert_eq!(e.code, "unsaved");
    assert_eq!(u.status().phase, UpdatePhase::Ready);
    assert_eq!(b.feed.installs.load(Ordering::SeqCst), 0);
    b.feed.dirty.store(false, Ordering::SeqCst);
    u.handle(UpdateRequest::Install).unwrap();
    assert_eq!(b.feed.installs.load(Ordering::SeqCst), 1);
}

#[test]
fn a_bad_download_or_install_says_so_and_can_be_tried_again() {
    let b = Bench::new(Some("1.9.0"));
    let u = b.start("1.8.0");
    u.handle(UpdateRequest::Check).unwrap();
    *b.feed.download.lock().unwrap() = Err(UpdateError::new(UpdateProblem::Signature, "bad"));
    let s = u.handle(UpdateRequest::Download).unwrap();
    assert!(
        matches!(
            s.phase,
            UpdatePhase::Failed {
                problem: UpdateProblem::Signature,
                ..
            }
        ),
        "{:?}",
        s.phase
    );
    *b.feed.download.lock().unwrap() = Ok(());
    u.handle(UpdateRequest::Download).unwrap();
    *b.feed.install.lock().unwrap() = Err(UpdateError::new(UpdateProblem::Install, "full"));
    let s = u.handle(UpdateRequest::Install).unwrap();
    assert!(matches!(
        s.phase,
        UpdatePhase::Failed {
            problem: UpdateProblem::Install,
            ..
        }
    ));
    assert_eq!(
        u.handle(UpdateRequest::Download).unwrap().phase,
        UpdatePhase::Ready
    );
}

#[test]
fn a_version_found_days_ago_is_looked_up_again_before_it_is_fetched() {
    let b = Bench::new(Some("1.9.0"));
    b.start("1.8.0").tick_at(T);
    let u = b.start("1.8.0");
    *b.feed.latest.lock().unwrap() = Ok(Some("1.9.1".into()));
    let s = u.handle(UpdateRequest::Download).unwrap();
    assert_eq!(
        (s.phase, s.found.as_deref()),
        (UpdatePhase::Ready, Some("1.9.1"))
    );
    // Taken back since: there is nothing to fetch.
    let b = Bench::new(Some("1.9.0"));
    b.start("1.8.0").tick_at(T);
    *b.feed.latest.lock().unwrap() = Ok(None);
    let s = b.start("1.8.0").handle(UpdateRequest::Download).unwrap();
    assert_eq!((s.phase, s.found), (UpdatePhase::Idle, None));
    assert_eq!(b.feed.downloads.load(Ordering::SeqCst), 0);
}

#[test]
fn a_download_asked_for_during_a_check_follows_it() {
    let b = Bench::new(Some("1.9.0"));
    b.start("1.8.0").tick_at(T);
    b.feed.slow.store(300, Ordering::SeqCst);
    let u = Arc::new(b.start("1.8.0"));
    let checking = {
        let u = u.clone();
        std::thread::spawn(move || u.handle(UpdateRequest::Check).unwrap())
    };
    while u.status().phase != UpdatePhase::Checking {
        std::thread::yield_now();
    }
    let s = u.handle(UpdateRequest::Download).unwrap();
    assert_eq!(s.phase, UpdatePhase::Ready);
    checking.join().unwrap();
}

#[test]
fn a_failure_does_not_stop_the_next_days_check() {
    let b = Bench::new(None);
    b.fail(UpdateProblem::Offline);
    let u = b.start("1.8.0");
    u.handle(UpdateRequest::Check).unwrap();
    assert!(matches!(u.status().phase, UpdatePhase::Failed { .. }));
    *b.feed.latest.lock().unwrap() = Ok(Some("1.9.0".into()));
    u.tick_at(now() + DAY);
    assert!(u.status().notice);
}

#[test]
fn a_download_can_be_stopped() {
    let b = Bench::new(Some("1.9.0"));
    let u = Arc::new(b.start("1.8.0"));
    u.handle(UpdateRequest::Check).unwrap();
    // Stopped from the first step of its bar on.
    let stop = Arc::new(Mutex::new(None::<std::sync::Weak<Updates>>));
    let s2 = stop.clone();
    let v = Arc::new(Updates::with_version(
        b.feed.clone(),
        b.dir.path(),
        "1.8.0",
        move |s| {
            if matches!(s.phase, UpdatePhase::Downloading { done, .. } if done > 0)
                && let Some(u) = s2.lock().unwrap().as_ref().and_then(|w| w.upgrade())
            {
                u.handle(UpdateRequest::Cancel).unwrap();
            }
        },
    ));
    *stop.lock().unwrap() = Some(Arc::downgrade(&v));
    let s = v.handle(UpdateRequest::Download).unwrap();
    assert_eq!(s.phase, UpdatePhase::Idle);
    assert_eq!(s.found.as_deref(), Some("1.9.0"));
}

#[test]
fn a_package_managers_copy_gets_a_notice_and_no_download() {
    for kind in [
        InstallKind::DiskImage,
        InstallKind::Homebrew,
        InstallKind::Winget,
        InstallKind::Msi,
        InstallKind::Deb,
        InstallKind::Rpm,
        InstallKind::Pacman,
        InstallKind::Other,
    ] {
        let b = Bench::of(Some("1.9.0"), kind, true);
        let u = b.start("1.8.0");
        u.tick_at(T);
        let s = u.handle(UpdateRequest::Download).unwrap();
        assert!(s.notice && !s.updates_itself, "{kind:?}");
        assert_eq!(s.phase, UpdatePhase::Idle);
        assert_eq!(b.feed.downloads.load(Ordering::SeqCst), 0, "{kind:?}");
    }
}

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "").unwrap();
}

fn install(bundle: Option<Bundle>, exe: PathBuf) -> Install {
    Install {
        bundle,
        exe,
        ..Default::default()
    }
}

#[test]
fn a_mac_app_is_its_own_unless_homebrew_put_it_there() {
    let dir = tempfile::tempdir().unwrap();
    let apps = dir.path().join("Applications");
    let exe = apps.join("charted.app/Contents/MacOS/charted");
    touch(&exe);
    let mut i = install(Some(Bundle::MacApp), exe.clone());
    let room = dir.path().join("Caskroom");
    i.caskrooms = vec![room.clone()];
    assert_eq!(i.kind(), InstallKind::MacApp);
    // Tauri calls every Mac program an app; one outside an app is a build from source.
    let bare = install(
        Some(Bundle::MacApp),
        dir.path().join("target/debug/charted"),
    );
    assert_eq!(bare.kind(), InstallKind::Other);
    let moved = "/private/var/folders/x/AppTranslocation/ABC/d/charted.app/Contents/MacOS/charted";
    assert_eq!(
        install(Some(Bundle::MacApp), moved.into()).kind(),
        InstallKind::DiskImage
    );
    std::fs::create_dir_all(room.join("charted/1.8.0")).unwrap();
    assert_eq!(i.kind(), InstallKind::Homebrew, "a cask without a link");
    #[cfg(unix)]
    {
        let link = room.join("charted/1.8.0/charted.app");
        std::os::unix::fs::symlink(apps.join("charted.app"), &link).unwrap();
        assert_eq!(i.kind(), InstallKind::Homebrew);
        // Another copy, put in place by hand, isn't Homebrew's.
        let other = dir.path().join("mine/charted.app/Contents/MacOS/charted");
        touch(&other);
        i.exe = other;
        assert_eq!(i.kind(), InstallKind::MacApp);
    }
}

/// The system's own volume is mounted read-only, as a disk image is.
#[cfg(target_os = "macos")]
#[test]
fn an_app_on_a_read_only_volume_cannot_update_itself() {
    let on = |dir: &str| {
        install(
            Some(Bundle::MacApp),
            Path::new(dir).join("charted.app/Contents/MacOS/charted"),
        )
        .kind()
    };
    assert_eq!(on("/"), InstallKind::DiskImage);
    // Only an administrator can write here: the updater asks for the password.
    assert_eq!(on("/usr/local"), InstallKind::MacApp);
}

#[test]
fn the_setup_program_leaves_word_when_winget_ran_it() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("charted.exe");
    assert_eq!(
        install(Some(Bundle::Nsis), exe.clone()).kind(),
        InstallKind::Setup
    );
    std::fs::write(dir.path().join(INSTALLED_BY), "winget\r\n").unwrap();
    assert_eq!(
        install(Some(Bundle::Nsis), exe.clone()).kind(),
        InstallKind::Winget
    );
    std::fs::write(dir.path().join(INSTALLED_BY), "").unwrap();
    assert_eq!(
        install(Some(Bundle::Nsis), exe.clone()).kind(),
        InstallKind::Setup
    );
    assert_eq!(install(Some(Bundle::Msi), exe).kind(), InstallKind::Msi);
}

#[test]
fn linux_packages_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let usr = PathBuf::from("/usr/bin/charted");
    assert_eq!(
        install(Some(Bundle::Deb), usr.clone()).kind(),
        InstallKind::Deb
    );
    assert_eq!(
        install(Some(Bundle::Rpm), usr.clone()).kind(),
        InstallKind::Rpm
    );
    let mut image = install(
        Some(Bundle::AppImage),
        "/tmp/.mount_x/usr/bin/charted".into(),
    );
    assert_eq!(image.kind(), InstallKind::Other, "unpacked");
    let file = dir.path().join("charted.AppImage");
    touch(&file);
    image.appimage = Some(file);
    assert_eq!(image.kind(), InstallKind::AppImage);

    let mut arch = install(None, usr);
    arch.pacman = dir.path().join("local");
    assert_eq!(arch.kind(), InstallKind::Other, "no pacman");
    std::fs::create_dir_all(arch.pacman.join("charted-tools-1.0-1")).unwrap();
    assert_eq!(arch.kind(), InstallKind::Other, "another package");
    std::fs::create_dir_all(arch.pacman.join("charted-bin-1.7.0-1")).unwrap();
    assert_eq!(arch.kind(), InstallKind::Pacman);
    arch.exe = "/home/me/charted/usr/bin/charted".into();
    assert_eq!(
        arch.kind(),
        InstallKind::Other,
        "the tarball, unpacked by hand"
    );
}
