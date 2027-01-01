//! The user's settings that are one value each, kept in `<state dir>/settings.json`.

use serde::{Deserialize, Serialize};
use std::path::Path;

pub(crate) const FILE: &str = "settings.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Settings {
    /// None: the default for the desktop (Omarchy's theme there, "system" elsewhere).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_theme: Option<String>,
    /// Where new projects go; None: the usual folder (`crate::projectsdir`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projects_dir: Option<String>,
    /// In percent; None: 100 (`crate::interfacesize`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interface_size: Option<u16>,
    /// Settings this version doesn't know are kept.
    #[serde(flatten)]
    other: serde_json::Map<String, serde_json::Value>,
}

impl Settings {
    pub fn read(state_dir: &Path) -> Self {
        std::fs::read(state_dir.join(FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Changes the settings as they are on disk now, so another window's are kept.
    pub fn change(state_dir: &Path, f: impl FnOnce(&mut Self)) -> std::io::Result<()> {
        let mut s = Self::read(state_dir);
        f(&mut s);
        crate::atomic::write(
            &state_dir.join(FILE),
            &serde_json::to_vec_pretty(&s).unwrap_or_default(),
        )
    }
}
