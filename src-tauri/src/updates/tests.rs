//! The feed against a server on this machine, in an app without a window. The files in
//! `fixtures/updates` were signed with a key made for this and thrown away: only its
//! public half is kept (docs/SIGNING-SETUP.md says how to sign new ones).

use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::mpsc::Sender;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/updates");
    std::fs::read(path.join(name)).unwrap()
}

fn text(name: &str) -> String {
    String::from_utf8(fixture(name)).unwrap().trim().to_string()
}

/// What the server answers for a path.
enum Reply {
    Bytes(Vec<u8>),
    Status(u16),
    /// The headers and the first bytes, then nothing more.
    Stall,
}

/// A server that answers until the test ends, and tells what it was asked.
fn server(answer: impl Fn(&str, u16) -> Reply + Send + 'static) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    std::thread::spawn(move || {
        let mut stalled = Vec::new();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                request.push(byte[0]);
            }
            let request = String::from_utf8_lossy(&request).into_owned();
            let path = request.split(' ').nth(1).unwrap_or("").to_string();
            seen.lock().unwrap().push(request);
            let head = |status: &str, length: usize| {
                format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                )
            };
            let _ = match answer(&path, port) {
                Reply::Bytes(b) => stream
                    .write_all(head("200 OK", b.len()).as_bytes())
                    .and_then(|()| stream.write_all(&b)),
                Reply::Status(s) => stream.write_all(head(&format!("{s} No"), 0).as_bytes()),
                Reply::Stall => {
                    let r = stream
                        .write_all(head("200 OK", 1000).as_bytes())
                        .and_then(|()| stream.write_all(b"some"));
                    stalled.push(stream);
                    r
                }
            };
        }
    });
    (port, asked)
}

/// `latest.json` as the release workflow writes it, for every system the tests run on.
fn manifest(version: &str, port: u16, file: &str, signature: &str) -> Reply {
    let entry = serde_json::json!({
        "url": format!("http://127.0.0.1:{port}/{file}"), "signature": signature
    });
    let platforms: serde_json::Map<_, _> = ["darwin", "linux", "windows"]
        .iter()
        .flat_map(|os| ["x86_64", "aarch64"].map(|arch| (format!("{os}-{arch}"), entry.clone())))
        .collect();
    let all = serde_json::json!({ "version": version, "platforms": platforms });
    Reply::Bytes(all.to_string().into_bytes())
}

/// The ordinary case: 99.0.0, properly signed.
fn good(path: &str, port: u16) -> Reply {
    match path {
        "/latest.json" => manifest("99.0.0", port, "file", &text("charted.app.tar.gz.sig")),
        _ => Reply::Bytes(fixture("charted.app.tar.gz")),
    }
}

fn app(port: u16, key: &str) -> tauri::App<MockRuntime> {
    let mut context = mock_context(noop_assets());
    context.package_info_mut().version = "1.8.0".parse().unwrap();
    context.config_mut().plugins.0.insert(
        "updater".into(),
        serde_json::json!({
            "pubkey": key,
            "endpoints": [format!("http://127.0.0.1:{port}/latest.json")],
            "dangerousInsecureTransportProtocol": true,
            "requireSignedVersion": true,
        }),
    );
    mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)
        .unwrap()
}

/// Checks and downloads, as the feed does.
fn get(port: u16, exe: Option<&Path>) -> Result<Option<(String, Update, Vec<u8>)>, UpdateError> {
    let app = app(port, &text("throwaway.pub"));
    tauri::async_runtime::block_on(async {
        let answer = ask(|| {
            let b = app.updater_builder().no_proxy();
            match exe {
                Some(exe) => b.executable_path(exe),
                None => b,
            }
        })
        .await?;
        let Some((version, update)) = answer else {
            return Ok(None);
        };
        let update = update.expect("a download for this system");
        let bytes = fetch(&update, &|_, _| true).await?;
        Ok(Some((version, update, bytes)))
    })
}

fn refused(answer: impl Fn(&str, u16) -> Reply + Send + 'static) -> UpdateProblem {
    let (port, _) = server(answer);
    match get(port, None) {
        Err(e) => e.problem,
        Ok(_) => panic!("it was taken"),
    }
}

#[test]
fn a_signed_version_is_found_and_downloaded() {
    let (port, asked) = server(good);
    let (version, _, bytes) = get(port, None).unwrap().unwrap();
    assert_eq!(version, "99.0.0");
    assert_eq!(bytes, fixture("charted.app.tar.gz"));

    // What leaves the machine (docs/PRIVACY.md): two plain requests that say nothing about
    // the user, the project, the system or charted's version.
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    for request in asked.iter() {
        let mut lines = request.trim_end().split("\r\n");
        assert!(
            ["GET /latest.json HTTP/1.1", "GET /file HTTP/1.1"].contains(&lines.next().unwrap())
        );
        for line in lines {
            let (name, value) = line.split_once(": ").unwrap();
            match name.to_ascii_lowercase().as_str() {
                "accept" | "host" => {}
                "user-agent" => assert!(value.starts_with("tauri-plugin-updater/"), "{value}"),
                _ => panic!("an unexpected header: {line}"),
            }
        }
        assert!(!request.contains("1.8.0"));
    }
}

#[test]
fn the_version_running_is_not_an_update() {
    for version in ["1.8.0", "1.7.0", "99.0.0-beta.1"] {
        let (port, asked) = server(move |_, port| manifest(version, port, "file", "x"));
        assert!(get(port, None).unwrap().is_none(), "{version}");
        assert_eq!(asked.lock().unwrap().len(), 1, "nothing was downloaded");
    }
}

#[test]
fn a_download_that_was_changed_is_refused() {
    let problem = refused(|path, port| match path {
        "/latest.json" => good(path, port),
        _ => {
            let mut b = fixture("charted.app.tar.gz");
            *b.last_mut().unwrap() ^= 1;
            Reply::Bytes(b)
        }
    });
    assert_eq!(problem, UpdateProblem::Signature);
}

#[test]
fn an_older_release_under_a_new_number_is_refused() {
    // Properly signed, but as 99.0.0.
    let signed = refused(|path, port| match path {
        "/latest.json" => manifest("99.1.0", port, "file", &text("charted.app.tar.gz.sig")),
        _ => good(path, port),
    });
    assert_eq!(signed, UpdateProblem::Signature);
    // Signed without saying which version it is.
    let unsaid = refused(|path, port| match path {
        "/latest.json" => manifest("99.0.0", port, "file", &text("no-version.sig")),
        _ => good(path, port),
    });
    assert_eq!(unsaid, UpdateProblem::Signature);
}

#[test]
fn failures_are_told_apart() {
    // No server there.
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    match get(port, None) {
        Err(e) => assert_eq!(e.problem, UpdateProblem::Offline, "{}", e.detail),
        Ok(_) => panic!("an answer from nobody"),
    }
    // A latest release without a latest.json, a page that isn't JSON (a hotel's sign-in),
    // JSON that isn't a list of releases, a list whose file is gone.
    assert_eq!(refused(|_, _| Reply::Status(404)), UpdateProblem::Server);
    assert_eq!(
        refused(|_, _| Reply::Bytes(b"<html>Sign in</html>".into())),
        UpdateProblem::Server
    );
    assert_eq!(
        refused(|_, _| Reply::Bytes(b"{\"version\":\"soon\"}".into())),
        UpdateProblem::Server
    );
    assert_eq!(
        refused(|path, port| match path {
            "/latest.json" => good(path, port),
            _ => Reply::Status(404),
        }),
        UpdateProblem::Server
    );
}

#[test]
fn a_release_without_a_file_for_this_system_still_has_a_number() {
    let (port, _) = server(|_, _| {
        Reply::Bytes(br#"{"version":"99.0.0","platforms":{"plan9-mips":{"url":"https://x.test/f","signature":""}}}"#.into())
    });
    let app = app(port, &text("throwaway.pub"));
    let answer = tauri::async_runtime::block_on(ask(|| app.updater_builder().no_proxy()));
    let (version, update) = answer.unwrap().unwrap();
    assert_eq!(version, "99.0.0");
    assert!(update.is_none());
}

#[test]
fn a_stalled_download_can_be_stopped() {
    let (port, _) = server(|path, port| match path {
        "/latest.json" => good(path, port),
        _ => Reply::Stall,
    });
    let app = app(port, &text("throwaway.pub"));
    let (tx, rx): (Sender<u64>, _) = std::sync::mpsc::channel();
    let e = tauri::async_runtime::block_on(async {
        let (_, update) = ask(|| app.updater_builder().no_proxy())
            .await
            .unwrap()
            .unwrap();
        fetch(&update.unwrap(), &move |done, _| {
            let _ = tx.send(done);
            done < 4
        })
        .await
        .unwrap_err()
    });
    assert_eq!(e.problem, UpdateProblem::Cancelled);
    assert_eq!(rx.iter().last(), Some(4), "the first bytes had arrived");
}

/// Runs the program at `exe` and returns what it prints.
#[cfg(target_os = "macos")]
fn says(exe: &Path) -> String {
    let out = std::process::Command::new(exe)
        .arg("--version")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[cfg(target_os = "macos")]
#[test]
fn a_mac_app_is_replaced_whole() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let macos = dir.path().join("charted.app/Contents/MacOS");
    std::fs::create_dir_all(&macos).unwrap();
    let exe = macos.join("charted");
    std::fs::write(&exe, "#!/bin/sh\necho charted 1.8.0\n").unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(macos.join("left-over"), "").unwrap();
    // Read, not run: macOS looks over every new program before its first start.
    let holds = || std::fs::read_to_string(&exe).unwrap();

    let (port, _) = server(good);
    let (_, update, bytes) = get(port, Some(&exe)).unwrap().unwrap();
    assert_eq!(
        holds(),
        "#!/bin/sh\necho charted 1.8.0\n",
        "downloading changes nothing"
    );
    update.install(&bytes).unwrap();
    assert_eq!(holds(), "#!/bin/sh\necho charted 99.0.0\n");
    assert!(!macos.join("left-over").exists());
    let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().collect();
    assert_eq!(left.len(), 1, "nothing beside the app: {left:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn an_appimage_is_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("charted.AppImage");
    std::fs::write(&file, "the old one").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (port, _) = server(|path, port| match path {
        "/latest.json" => manifest("99.0.0", port, "file", &text("charted.AppImage.sig")),
        _ => Reply::Bytes(fixture("charted.AppImage")),
    });
    let (_, update, bytes) = get(port, Some(&file)).unwrap().unwrap();
    update.install(&bytes).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), fixture("charted.AppImage"));
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111, "it can still be started");
}

/// A real build replaces another (no window: only `--version` is run). By hand:
///   CHARTED_OLD_APP=<a copy of charted.app> CHARTED_NEW_APP=<charted.app.tar.gz, with its
///   .sig beside it> CHARTED_NEW_VERSION=<its version, not 1.8.0 or lower> CHARTED_PUBKEY=<file>
///   cargo test -p charted -- --ignored a_real_app
#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs two builds of the app and the key one was signed with"]
fn a_real_app_is_replaced_and_starts() {
    let var = |n: &str| {
        std::path::PathBuf::from(std::env::var_os(n).unwrap_or_else(|| panic!("set {n}")))
    };
    let exe = var("CHARTED_OLD_APP").join("Contents/MacOS/charted");
    let new = var("CHARTED_NEW_APP");
    let version = std::env::var("CHARTED_NEW_VERSION").unwrap();
    let key = std::fs::read_to_string(var("CHARTED_PUBKEY")).unwrap();
    let sig = std::fs::read_to_string(format!("{}.sig", new.display())).unwrap();
    let plist = exe.with_file_name("../Info.plist");
    let is = || {
        let out = std::process::Command::new("/usr/libexec/PlistBuddy")
            .args(["-c", "Print CFBundleShortVersionString"])
            .arg(&plist)
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    println!("before: {}, {}", is(), says(&exe));
    assert_ne!(is(), version);
    let announced = version.clone();
    let (port, _) = server(move |path, port| match path {
        "/latest.json" => manifest(&announced, port, "file", sig.trim()),
        _ => Reply::Bytes(std::fs::read(&new).unwrap()),
    });
    let app = app(port, key.trim());
    let (update, bytes) = tauri::async_runtime::block_on(async {
        let (_, update) = ask(|| {
            // The mock app calls itself 1.8.0.
            app.updater_builder().no_proxy().executable_path(&exe)
        })
        .await
        .unwrap()
        .unwrap();
        let update = update.unwrap();
        let bytes = fetch(&update, &|_, _| true).await.unwrap();
        (update, bytes)
    });
    update.install(&bytes).unwrap();
    println!("after: {}, {}", is(), says(&exe));
    assert_eq!(is(), version);
    let signed = std::process::Command::new("codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(var("CHARTED_OLD_APP"))
        .status()
        .unwrap();
    assert!(signed.success(), "the signature holds in its new place");
}

/// The settings that ship: they can't be half right without this noticing.
#[test]
fn the_shipped_settings_are_safe() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |f: &str| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(dir.join(f)).unwrap()).unwrap()
    };
    let conf = read("tauri.conf.json");
    let updater = &conf["plugins"]["updater"];
    let key = updater["pubkey"].as_str().unwrap();
    assert!(
        key.is_empty() || is_public_key(key),
        "neither unset nor a key"
    );
    assert_ne!(key, text("throwaway.pub"), "the tests' key");
    assert_eq!(updater["requireSignedVersion"], true);
    assert_eq!(
        updater["endpoints"],
        serde_json::json!([
            "https://github.com/Axis-Analytica/charted/releases/latest/download/latest.json"
        ])
    );
    for unsafe_setting in ["dangerous", "allowDowngrades"] {
        assert!(!updater.to_string().contains(unsafe_setting));
    }
    // The page can neither reach the plugin nor the network.
    let page = read("capabilities/default.json");
    assert!(!page.to_string().contains("updater:"));
    assert_eq!(
        conf["app"]["security"]["csp"]["connect-src"],
        "'self' ipc: http://ipc.localhost"
    );
    for f in ["tauri.macos.conf.json", "tauri.windows.conf.json"] {
        let own = read(f);
        assert!(
            own["plugins"].is_null() && own["app"]["security"].is_null(),
            "{f}"
        );
    }
}
