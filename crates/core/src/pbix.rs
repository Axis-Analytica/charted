//! Power BI Desktop's own files (`.pbix` reports and `.pbit` templates): which ones
//! charted can't open, and what to do instead. Reading them is `charted-pbix`'s work,
//! and `pbimport` makes a project of what it finds.

use charted_pbix::Error;
use std::path::Path;

use crate::session::CoreError;

/// Why a file of Power BI Desktop's can't be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopFile {
    /// Encrypted by a sensitivity label, for the people it was shared with: only Power
    /// BI can open it. (A label that doesn't encrypt leaves the file an ordinary one.)
    Protected,
    /// A report on a model that is somewhere else (a published one, for example).
    Connected,
    /// A kind of file charted doesn't read, and what kind.
    Unsupported(String),
    /// Damaged, too large, or not from Power BI, and which.
    Unreadable(String),
}

const SAVE_AS: &str = "Open the file in Power BI Desktop, choose File > Save as, and pick \"Power BI project files (*.pbip)\" as the type. Then open the .pbip in charted.";

impl DesktopFile {
    /// The name the UI switches on (`ApiError.detail`).
    pub fn name(&self) -> &'static str {
        match self {
            Self::Protected => "protected",
            Self::Connected => "connected",
            Self::Unsupported(_) => "unsupported",
            Self::Unreadable(_) => "unreadable",
        }
    }

    /// What to tell the user, for where the UI has no words of its own (the command
    /// line, the agent).
    pub fn message(&self) -> String {
        match self {
            Self::Protected => {
                "This Power BI file is protected by a sensitivity label. It is encrypted, so only Power BI can open it, for the people it was shared with. charted reads Power BI projects (.pbip): ask the file's owner whether it can be saved as one.".into()
            }
            Self::Connected => {
                "This report uses a model that isn't in the file, such as one published to Power BI, so there is nothing for charted to import. Open the file that has the model instead.".into()
            }
            Self::Unsupported(why) => {
                format!("charted can't read this Power BI file: {why}. {SAVE_AS}")
            }
            Self::Unreadable(why) => format!(
                "charted couldn't read this Power BI file: {why}. If Power BI Desktop opens it, save it as a project there. {SAVE_AS}"
            ),
        }
    }
}

/// Whether `path` is a file of Power BI Desktop's, by its extension.
pub fn is_desktop_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pbix") || e.eq_ignore_ascii_case("pbit"))
}

/// What a file that didn't open is answered with.
pub fn refusal(path: &Path, e: Error) -> CoreError {
    CoreError::PowerBiDesktopFile(match e {
        Error::Protected => DesktopFile::Protected,
        Error::Unsupported(kind) => DesktopFile::Unsupported(kind.to_string()),
        Error::NotPowerBi | Error::Damaged(_) | Error::TooLarge(_) => {
            DesktopFile::Unreadable(e.to_string())
        }
        Error::Io(e) => {
            return CoreError::Invalid(format!("couldn't read {}: {e}", path.display()));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_files_by_extension() {
        for (name, is) in [
            ("Sales.pbix", true),
            ("SALES.PBIT", true),
            ("Sales.pbip", false),
            ("pbix", false),
        ] {
            assert_eq!(is_desktop_file(Path::new(name)), is, "{name}");
        }
    }

    #[test]
    fn the_refusals_say_what_to_do() {
        let said = |e: Error| {
            let e = refusal(Path::new("Sales.pbix"), e);
            assert_eq!(e.code(), "powerBiDesktopFile");
            (e.detail().unwrap(), e.to_string())
        };
        let (kind, text) = said(Error::Protected);
        assert_eq!(kind, "protected");
        assert!(text.contains("sensitivity label") && !text.contains("Save as"));
        let (kind, text) = said(Error::Unsupported(charted_pbix::Variant::Multithreaded));
        assert_eq!(kind, "unsupported");
        assert!(text.contains("multithreaded") && text.contains("Save as"));
        let (kind, text) = said(Error::Damaged("its model ends early"));
        assert_eq!(kind, "unreadable");
        assert!(text.contains("ends early") && text.contains(".pbip"));
    }
}
