//! The app theme: which look charted itself wears, per user, kept in
//! `<state dir>/settings.json`. A theme restyles the whole app and, for a report with
//! no theme of its own, the report's pages and chart colours. The colours live in the UI
//! (`ui/src/design/appThemes.ts`); the core keeps only the choice.

use crate::settings::Settings;
use std::path::Path;

/// "system": Pine in light mode and Evergreen in dark, following the system live.
pub const SYSTEM: &str = "system";
/// Follows the Omarchy desktop theme and Hyprland's rounding (Linux under Omarchy).
pub const OMARCHY: &str = "omarchy";
/// The named themes, in the order the gallery shows them.
pub const NAMED: &[&str] = &[
    "pine",
    "evergreen",
    "harbor",
    "paper",
    "graphite",
    "ember",
    "orchid",
    "clay",
    "lagoon",
    "blush",
    "honey",
    "ink",
    "midnight",
    "plum",
    "carbon",
];

/// A theme id as stored: lower case, a known one. "default" (or nothing) clears the
/// choice, so the desktop's default applies again.
pub fn parse(theme: Option<&str>) -> Result<Option<String>, String> {
    let Some(t) = theme.map(|t| t.trim().to_ascii_lowercase()) else {
        return Ok(None);
    };
    if t.is_empty() || t == "default" {
        return Ok(None);
    }
    let t = match t.as_str() {
        "match system" | "auto" => SYSTEM.to_string(),
        "desktop" => OMARCHY.to_string(),
        _ => t,
    };
    if t == SYSTEM || t == OMARCHY || NAMED.contains(&t.as_str()) {
        Ok(Some(t))
    } else {
        Err(format!(
            "there's no app theme {t}; there are system, omarchy, {}",
            NAMED.join(", ")
        ))
    }
}

/// The user's choice, or None when they made none (or the file names a theme this
/// version doesn't have).
pub fn read(state_dir: &Path) -> Option<String> {
    let chosen = Settings::read(state_dir).app_theme;
    parse(chosen.as_deref()).ok().flatten()
}

pub fn write(state_dir: &Path, theme: Option<&str>) {
    let _ = Settings::change(state_dir, |s| s.app_theme = theme.map(str::to_string));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::FILE;

    #[test]
    fn the_choice_is_kept_and_other_settings_survive() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path()), None, "no file: the desktop's default");
        write(dir.path(), Some("harbor"));
        assert_eq!(read(dir.path()).as_deref(), Some("harbor"));
        std::fs::write(
            dir.path().join(FILE),
            r#"{ "appTheme": "pine", "future": { "x": 1 } }"#,
        )
        .unwrap();
        assert_eq!(read(dir.path()).as_deref(), Some("pine"));
        write(dir.path(), None);
        assert_eq!(read(dir.path()), None);
        let text = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(text.contains("future"), "unknown settings are kept: {text}");
        std::fs::write(dir.path().join(FILE), r#"{ "appTheme": "neon" }"#).unwrap();
        assert_eq!(read(dir.path()), None, "an unknown theme is the default");
    }

    #[test]
    fn names_are_checked() {
        assert_eq!(parse(Some(" Pine ")).unwrap().as_deref(), Some("pine"));
        assert_eq!(parse(Some("default")).unwrap(), None);
        assert_eq!(parse(None).unwrap(), None);
        assert_eq!(parse(Some("Desktop")).unwrap().as_deref(), Some(OMARCHY));
        assert!(parse(Some("neon")).unwrap_err().contains("evergreen"));
    }
}
