//! What differs between Linux, macOS and Windows: the home folder, finding a program on
//! PATH, and whether a process is still running.

use std::path::PathBuf;

/// The user's home folder (`$HOME`, or the profile folder on Windows).
pub fn home_dir() -> Option<PathBuf> {
    dirs::home_dir()
}

/// `std::fs::canonicalize`, but plain `C:\…` paths on Windows rather than `\\?\C:\…`.
pub fn canonicalize(path: &std::path::Path) -> std::io::Result<PathBuf> {
    dunce::canonicalize(path)
}

/// The app's identifier (`src-tauri/tauri.conf.json`).
pub const IDENTIFIER: &str = "io.github.axisanalytica.charted";

/// Where charted keeps its settings, recent files and crash records:
/// `$XDG_STATE_HOME/charted` (`~/.local/state/charted`) on Linux, and
/// `~/Library/Application Support/charted` on macOS.
///
/// On Windows it is `state` in the app's own data folder,
/// `%LOCALAPPDATA%\io.github.axisanalytica.charted`, beside the web view's data. Not
/// `%LOCALAPPDATA%\charted`: the setup program installs into that one. The first call
/// moves what earlier versions left there (`crate::statemove`). The uninstaller deletes the
/// app's data folder when, and only when, its "Delete the application data" is ticked.
pub fn state_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("XDG_STATE_HOME") {
        return PathBuf::from(d).join("charted");
    }
    if cfg!(windows)
        && let Some(local) = dirs::data_local_dir()
    {
        static SETTLED: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        return SETTLED
            .get_or_init(|| {
                let own = local.join(IDENTIFIER).join("state");
                crate::statemove::settle(&local.join("charted"), &own)
            })
            .clone();
    }
    dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("charted")
}

/// A PATH read again after the app started (`refresh_search_path`), which wins over the
/// process's own. The environment itself is never changed once threads are running.
static SEARCH_PATH: std::sync::RwLock<Option<std::ffi::OsString>> = std::sync::RwLock::new(None);

/// Folders agents and other tools install themselves into, which a PATH taken when the
/// user logged in (or the app started) may not hold yet.
fn install_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = home_dir() {
        for d in [
            ".local/bin",
            ".claude/local",
            ".npm-global/bin",
            ".bun/bin",
            ".volta/bin",
            ".cargo/bin",
        ] {
            dirs.push(home.join(d));
        }
    }
    if cfg!(windows) {
        // Where npm puts global commands.
        if let Some(d) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(d).join("npm"));
        }
    } else if cfg!(target_os = "macos") {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    dirs
}

fn join_dirs(lists: impl IntoIterator<Item = std::ffi::OsString>) -> Option<std::ffi::OsString> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for l in lists {
        dirs.extend(std::env::split_paths(&l));
    }
    dirs.extend(install_dirs());
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| !d.as_os_str().is_empty() && seen.insert(d.clone()));
    std::env::join_paths(dirs).ok()
}

/// Where programs are looked for and what the programs charted starts get as PATH: the
/// PATH read last (`refresh_search_path`) or the process's own, then the usual install
/// folders. So a program installed while charted runs is found without a restart.
pub fn search_path() -> Option<std::ffi::OsString> {
    let read = SEARCH_PATH
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    join_dirs(read.into_iter().chain(std::env::var_os("PATH")))
}

/// The PATH an interactive login shell has, then the process's own and the usual install
/// folders. Apps opened from the Finder get launchd's short PATH, without Homebrew or
/// `~/.local/bin` where the agents are installed; installers add to `~/.zshrc`, which a
/// non-interactive shell skips. The shell gets three seconds (its setup may fail or be
/// slow); without an answer the rest still stands.
#[cfg(unix)]
pub fn login_shell_path() -> Option<std::ffi::OsString> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let from_shell = shell_path(&shell, std::time::Duration::from_secs(3));
    join_dirs(
        from_shell
            .map(std::ffi::OsString::from)
            .into_iter()
            .chain(std::env::var_os("PATH")),
    )
}

#[cfg(unix)]
fn shell_path(shell: &str, wait: std::time::Duration) -> Option<String> {
    use std::io::Read;
    // Markers, since an interactive shell's setup may print its own text.
    let mut child = std::process::Command::new(shell)
        .args(["-l", "-i", "-c", "printf '__PATH__%s__PATH__' \"$PATH\""])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let start = std::time::Instant::now();
    let mut found = None;
    while start.elapsed() < wait {
        if let Ok(Some(_)) = child.try_wait() {
            let mut out = String::new();
            if let Some(mut s) = child.stdout.take() {
                let _ = s.read_to_string(&mut out);
            }
            found = out.split("__PATH__").nth(1).map(str::to_string);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    found.filter(|p| !p.is_empty())
}

/// Reads the PATH again, for a program installed since charted started. On macOS that
/// asks the login shell (up to three seconds); elsewhere the install folders
/// `search_path` always adds are what a new install lands in.
pub fn refresh_search_path() {
    #[cfg(target_os = "macos")]
    if let Some(path) = login_shell_path() {
        *SEARCH_PATH.write().unwrap_or_else(|p| p.into_inner()) = Some(path);
    }
}

/// `name` on the search path, as `which` finds it. On Windows also `name.exe`, `name.cmd`
/// and the rest of PATHEXT, which is how npm installs agents there.
pub fn find_program(name: &str) -> Option<PathBuf> {
    find_program_in(&search_path()?, name)
}

/// `name` in the folders of `path` (a PATH), as `find_program` looks for it.
pub fn find_program_in(path: &std::ffi::OsStr, name: &str) -> Option<PathBuf> {
    let exts: Vec<String> = if cfg!(windows) {
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        std::iter::once(String::new())
            .chain(
                pathext
                    .split(';')
                    .filter(|e| !e.is_empty())
                    .map(str::to_lowercase),
            )
            .collect()
    } else {
        vec![String::new()]
    };
    std::env::split_paths(path).find_map(|d| {
        exts.iter()
            .map(|e| d.join(format!("{name}{e}")))
            .find(|p| p.is_file())
    })
}

/// The script an npm `.cmd` shim runs with node (`"%dp0%\\node_modules\\…\\cli.js"`),
/// resolved against the shim's folder. Running `node script` directly avoids cmd.exe,
/// which can't pass arguments with line breaks through a batch file.
pub fn npm_shim_script(shim: &str, shim_dir: &std::path::Path) -> Option<PathBuf> {
    let start = shim.rfind("\"%dp0%\\")? + "\"%dp0%\\".len();
    let end = start + shim[start..].find('"')?;
    let rel = &shim[start..end];
    [".js", ".mjs", ".cjs"]
        .iter()
        .any(|e| rel.ends_with(e))
        .then(|| shim_dir.join(rel.replace('\\', std::path::MAIN_SEPARATOR_STR)))
}

/// Whether the process `pid` is running.
#[cfg(target_os = "linux")]
pub fn pid_alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(all(unix, not(target_os = "linux")))]
pub fn pid_alive(pid: u32) -> bool {
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 only checks that the process exists. EPERM means it exists but
    // belongs to someone else.
    unsafe {
        libc::kill(pid, 0) == 0
            || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

#[cfg(windows)]
pub fn pid_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: the handle is checked and closed; the exit code is written to a local.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0;
        CloseHandle(h);
        ok && code == STILL_ACTIVE as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_identifier_is_the_apps() {
        let conf = include_str!("../../../src-tauri/tauri.conf.json");
        let conf: serde_json::Value = serde_json::from_str(conf).unwrap();
        assert_eq!(conf["identifier"], IDENTIFIER);
    }

    #[test]
    fn this_process_is_alive() {
        assert!(pid_alive(std::process::id()));
        assert!(!pid_alive(u32::MAX - 1));
    }

    #[test]
    fn reads_npm_shims() {
        let shim = "@ECHO off\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n)\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n";
        let dir = std::path::Path::new("npm");
        let sep = std::path::MAIN_SEPARATOR_STR;
        assert_eq!(
            npm_shim_script(shim, dir),
            Some(dir.join(["node_modules", "@openai", "codex", "bin", "codex.js"].join(sep)))
        );
        assert_eq!(
            npm_shim_script("@echo off\r\n\"%dp0%\\tool.exe\" %*", dir),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn reads_a_login_shells_path() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        // A shell whose setup prints text of its own before the answer.
        let shell = dir.path().join("shell");
        std::fs::write(
            &shell,
            "#!/bin/sh\necho 'welcome back'\nPATH=/from/shell:/usr/bin\neval \"$4\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
        let wait = std::time::Duration::from_secs(10);
        assert_eq!(
            shell_path(&shell.display().to_string(), wait).as_deref(),
            Some("/from/shell:/usr/bin")
        );
        // A shell that never answers is given up on.
        let slow = dir.path().join("slow");
        std::fs::write(&slow, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755)).unwrap();
        let short = std::time::Duration::from_millis(200);
        assert_eq!(shell_path(&slow.display().to_string(), short), None);
        assert_eq!(shell_path("/no/such/shell", short), None);
    }

    #[test]
    fn the_search_path_adds_install_folders_once() {
        let home = home_dir().unwrap();
        let local = home.join(".local/bin");
        let joined = join_dirs([std::env::join_paths([
            PathBuf::from("/usr/bin"),
            local.clone(),
            PathBuf::from("/usr/bin"),
        ])
        .unwrap()])
        .unwrap();
        let dirs: Vec<PathBuf> = std::env::split_paths(&joined).collect();
        assert_eq!(dirs[..2], [PathBuf::from("/usr/bin"), local.clone()]);
        assert_eq!(dirs.iter().filter(|d| **d == local).count(), 1);
        assert!(dirs.contains(&home.join(".bun/bin")));
    }

    #[test]
    fn finds_programs_on_path() {
        let dir = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) {
            "fake-agent.cmd"
        } else {
            "fake-agent"
        };
        std::fs::write(dir.path().join(name), "").unwrap();
        let found = find_program_in(dir.path().as_os_str(), "fake-agent");
        let missing = find_program_in(dir.path().as_os_str(), "not-an-agent");
        assert_eq!(found, Some(dir.path().join(name)));
        assert_eq!(missing, None);
    }
}
