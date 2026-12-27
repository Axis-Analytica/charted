//! Where new projects go: the folder the user chose, or `charted` in their home folder.
//!
//! Not in Documents: OneDrive often takes that folder over on Windows, and iCloud can on a
//! Mac, and both would upload the projects. charted says that data stays on the computer.
//! The same folder is used on every system, so one sentence says where projects are.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ts_rs::TS;

use crate::session::CoreError;
use crate::settings::Settings;
use crate::synced::Synced;

/// Where new projects go, as the UI shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProjectsFolder {
    pub path: String,
    /// Where they go when nothing is chosen.
    pub usual: String,
    /// The service that uploads what is in `path`, if one does.
    pub synced: Option<Synced>,
}

impl ProjectsFolder {
    pub fn read(state_dir: &Path) -> Self {
        let dir = dir(state_dir);
        Self {
            synced: crate::synced::by(&dir),
            path: dir.display().to_string(),
            usual: usual().display().to_string(),
        }
    }
}

/// The folder new projects go in, one folder each.
pub fn dir(state_dir: &Path) -> PathBuf {
    Settings::read(state_dir)
        .projects_dir
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
        .unwrap_or_else(usual)
}

/// `charted` in the home folder. Someone who sets `XDG_DOCUMENTS_DIR` in the environment
/// (as the tests do) gets `charted` in there. The documents folder the desktop has in
/// `user-dirs.dirs` is no longer looked up: nobody chose that one for charted.
pub fn usual() -> PathBuf {
    usual_in(
        std::env::var_os("XDG_DOCUMENTS_DIR").map(PathBuf::from),
        crate::os::home_dir().unwrap_or_default(),
    )
}

fn usual_in(documents: Option<PathBuf>, home: PathBuf) -> PathBuf {
    documents
        .filter(|d| d.is_absolute())
        .unwrap_or(home)
        .join("charted")
}

/// Keeps `dir` as the folder for new projects; None goes back to the usual one.
pub fn choose(state_dir: &Path, dir: Option<&Path>) -> Result<(), CoreError> {
    if let Some(d) = dir
        && !(d.is_absolute() && d.is_dir())
    {
        return Err(CoreError::Invalid(format!(
            "{} isn't a folder on this computer",
            d.display()
        )));
    }
    let chosen = dir
        .filter(|d| **d != usual())
        .map(|d| d.display().to_string());
    Settings::change(state_dir, |s| s.projects_dir = chosen)
        .map_err(|e| CoreError::Invalid(format!("couldn't keep the folder for new projects: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_go_to_the_home_folder_unless_told_otherwise() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, docs) = (tmp.path().join("home"), tmp.path().join("docs"));
        assert_eq!(usual_in(None, home.clone()), home.join("charted"));
        assert_eq!(
            usual_in(Some(docs.clone()), home.clone()),
            docs.join("charted")
        );
        // An empty or relative one says nothing.
        for odd in ["", "docs"] {
            assert_eq!(
                usual_in(Some(odd.into()), home.clone()),
                home.join("charted")
            );
        }
    }

    #[test]
    fn a_chosen_folder_is_kept_beside_the_other_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let mine = tmp.path().join("mine");
        std::fs::create_dir_all(&mine).unwrap();
        crate::apptheme::write(&state, Some("harbor"));
        assert_eq!(dir(&state), usual());
        choose(&state, Some(&mine)).unwrap();
        assert_eq!(dir(&state), mine);
        crate::apptheme::write(&state, Some("ember"));
        assert_eq!(dir(&state), mine);
        // Not a folder: refused, and the choice stays.
        assert!(choose(&state, Some(&tmp.path().join("gone"))).is_err());
        assert!(choose(&state, Some(Path::new("mine"))).is_err());
        assert_eq!(dir(&state), mine);
        choose(&state, None).unwrap();
        assert_eq!(dir(&state), usual());
        assert_eq!(crate::apptheme::read(&state).as_deref(), Some("ember"));
    }
}
