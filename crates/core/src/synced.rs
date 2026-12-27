//! Whether a folder is one that a cloud service uploads, as far as this computer says so.
//! Only names, environment variables and one settings file of Dropbox's are read; no
//! service is asked. A service charted doesn't know goes unnoticed.

use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Synced {
    /// "OneDrive", "iCloud Drive", "Dropbox"…
    pub service: String,
    /// False for Documents and Desktop on a Mac when nothing says whether iCloud has them.
    pub certain: bool,
}

const ICLOUD: &str = "iCloud Drive";

/// What `by` looks at.
struct Places {
    home: PathBuf,
    /// `OneDrive`, `OneDriveCommercial` and `OneDriveConsumer` of the environment (Windows).
    onedrive: Vec<PathBuf>,
    /// Where Dropbox keeps `info.json`, which names its folders.
    dropbox: Vec<PathBuf>,
    mac: bool,
    windows: bool,
}

impl Places {
    fn here() -> Self {
        let home = crate::os::home_dir().unwrap_or_default();
        let env = |names: &[&str]| -> Vec<PathBuf> {
            names
                .iter()
                .filter_map(std::env::var_os)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .collect()
        };
        let windows = cfg!(windows);
        Self {
            onedrive: if windows {
                env(&["OneDrive", "OneDriveCommercial", "OneDriveConsumer"])
            } else {
                vec![]
            },
            dropbox: if windows {
                env(&["APPDATA", "LOCALAPPDATA"])
                    .into_iter()
                    .map(|d| d.join("Dropbox/info.json"))
                    .collect()
            } else {
                vec![home.join(".dropbox/info.json")]
            },
            mac: cfg!(target_os = "macos"),
            windows,
            home,
        }
    }
}

/// The service that uploads what is in `path`, which needn't exist yet.
pub fn by(path: &Path) -> Option<Synced> {
    find(&Places::here(), path)
}

fn find(p: &Places, path: &Path) -> Option<Synced> {
    let sure = |service: &str| {
        Some(Synced {
            service: service.into(),
            certain: true,
        })
    };
    let path = &real(path);
    if p.onedrive.iter().any(|r| inside(path, r)) {
        return sure("OneDrive");
    }
    if p.dropbox
        .iter()
        .flat_map(|f| dropbox_folders(f))
        .any(|r| inside(path, &r))
    {
        return sure("Dropbox");
    }
    // Google Drive's own folder when it keeps a copy of everything, and before 2022.
    if ["My Drive", "Google Drive"]
        .iter()
        .any(|d| inside(path, &p.home.join(d)))
        || (p.windows && on_google_drive(path))
    {
        return sure("Google Drive");
    }
    if !p.mac {
        return None;
    }
    let library = p.home.join("Library");
    if inside(path, &library.join("Mobile Documents")) {
        return sure(ICLOUD);
    }
    // One folder for each account: "OneDrive-Contoso", "GoogleDrive-me@example.com".
    if let Some(folder) = first_below(path, &library.join("CloudStorage")) {
        return sure(service_name(folder.split('-').next().unwrap_or(&folder)));
    }
    let folder = ["Documents", "Desktop"]
        .into_iter()
        .find(|f| inside(path, &p.home.join(f)))?;
    // macOS marks a folder that a service keeps in step, and iCloud Drive has a link to
    // each of the two it took over. Neither is documented, so without them it is a "may".
    let own = p.home.join(folder);
    let link = library
        .join("Mobile Documents/com~apple~CloudDocs")
        .join(folder);
    Some(Synced {
        service: ICLOUD.into(),
        certain: marked(&own) || std::fs::canonicalize(link).is_ok_and(|l| same(&l, &real(&own))),
    })
}

/// The path with links followed, as far as it exists.
fn real(path: &Path) -> PathBuf {
    for a in path.ancestors() {
        if let Ok(r) = crate::os::canonicalize(a) {
            return match path.strip_prefix(a) {
                Ok(rest) if !rest.as_os_str().is_empty() => r.join(rest),
                _ => r,
            };
        }
    }
    path.to_path_buf()
}

/// Names compare without case, as Windows and macOS do. On Linux that only matters to
/// someone with both "Dropbox" and "dropbox".
fn names(path: &Path) -> Vec<String> {
    path.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

fn same(a: &Path, b: &Path) -> bool {
    names(a) == names(b)
}

fn inside(path: &Path, root: &Path) -> bool {
    names(path).starts_with(&names(&real(root)))
}

/// The name of the folder in `root` that `path` is in.
fn first_below(path: &Path, root: &Path) -> Option<String> {
    let root = real(root);
    if !inside(path, &root) {
        return None;
    }
    let below = path.components().nth(root.components().count())?;
    Some(below.as_os_str().to_string_lossy().into_owned())
}

fn service_name(folder: &str) -> &str {
    match folder {
        "GoogleDrive" => "Google Drive",
        "ProtonDrive" => "Proton Drive",
        other => other,
    }
}

/// Google Drive's own drive on Windows: `G:\My Drive`, `G:\Shared drives` (in English).
fn on_google_drive(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(_)))
        && names(path)
            .get(2)
            .is_some_and(|n| n == "my drive" || n == "shared drives")
}

/// `{"personal": {"path": "/home/ada/Dropbox", …}, "business": {…}}`
fn dropbox_folders(info: &Path) -> Vec<PathBuf> {
    let read: serde_json::Value = std::fs::read(info)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    read.as_object()
        .into_iter()
        .flat_map(|o| o.values())
        .filter_map(|account| account.get("path")?.as_str())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .collect()
}

/// Whether macOS says that a file provider keeps this folder.
#[cfg(target_os = "macos")]
fn marked(folder: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: both strings end in NUL, and without a buffer only the size is asked for.
    unsafe {
        libc::getxattr(
            path.as_ptr(),
            c"com.apple.file-provider-domain-id".as_ptr(),
            std::ptr::null_mut(),
            0,
            0,
            0,
        ) >= 0
    }
}

#[cfg(not(target_os = "macos"))]
fn marked(_: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(home: &Path) -> Places {
        Places {
            home: home.into(),
            onedrive: vec![],
            dropbox: vec![],
            mac: false,
            windows: false,
        }
    }

    fn service(p: &Places, path: PathBuf) -> Option<(String, bool)> {
        find(p, &path).map(|s| (s.service, s.certain))
    }

    #[test]
    fn onedrive_is_known_by_its_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let mut p = places(home);
        p.windows = true;
        p.onedrive = vec![home.join("OneDrive"), home.join("OneDrive - Contoso")];
        let sure = Some(("OneDrive".to_string(), true));
        assert_eq!(service(&p, home.join("OneDrive/Documents/charted")), sure);
        assert_eq!(service(&p, home.join("onedrive - contoso")), sure);
        assert_eq!(service(&p, home.join("charted")), None);
        // A name that only begins the same.
        assert_eq!(service(&p, home.join("OneDrive2/charted")), None);
    }

    #[test]
    fn dropbox_and_google_drive() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let info = home.join("info.json");
        let folder = home.join("Files/Dropbox");
        let text = serde_json::json!({ "personal": { "path": folder, "host": 1 } });
        std::fs::write(&info, text.to_string()).unwrap();
        let mut p = places(home);
        p.dropbox = vec![home.join("none.json"), info.clone()];
        assert_eq!(
            service(&p, folder.join("bi")),
            Some(("Dropbox".into(), true))
        );
        assert_eq!(
            service(&p, home.join("My Drive/bi")),
            Some(("Google Drive".into(), true))
        );
        assert_eq!(service(&p, home.join("Files")), None);
        std::fs::write(&info, "not JSON").unwrap();
        assert_eq!(service(&p, folder), None);
    }

    #[test]
    fn a_macs_clouds() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let mut p = places(home);
        p.mac = true;
        let drive = home.join("Library/Mobile Documents/com~apple~CloudDocs");
        std::fs::create_dir_all(&drive).unwrap();
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        let icloud = |certain| Some(("iCloud Drive".to_string(), certain));
        assert_eq!(service(&p, drive.join("bi")), icloud(true));
        assert_eq!(service(&p, home.join("charted")), None);
        let cloud = home.join("Library/CloudStorage");
        for (folder, name) in [
            ("OneDrive-Contoso", "OneDrive"),
            ("GoogleDrive-ada@example.com", "Google Drive"),
            ("Dropbox", "Dropbox"),
        ] {
            assert_eq!(
                service(&p, cloud.join(folder).join("bi")),
                Some((name.into(), true))
            );
        }
        // Nothing says whether iCloud has Documents, so it may.
        let documents = home.join("Documents/charted");
        assert_eq!(service(&p, documents.clone()), icloud(false));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(home.join("Documents"), drive.join("Documents")).unwrap();
            assert_eq!(service(&p, documents.clone()), icloud(true));
        }
        // Elsewhere Documents is an ordinary folder.
        p.mac = false;
        assert_eq!(service(&p, documents), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_into_a_synced_folder_counts() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        std::fs::create_dir_all(home.join("OneDrive/bi")).unwrap();
        std::os::unix::fs::symlink(home.join("OneDrive/bi"), home.join("bi")).unwrap();
        let mut p = places(home);
        p.onedrive = vec![home.join("OneDrive")];
        assert!(find(&p, &home.join("bi/new")).is_some());
    }
}
