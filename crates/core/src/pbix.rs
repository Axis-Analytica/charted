//! Power BI Desktop's own files (`.pbix` reports and `.pbit` templates). charted reads
//! Power BI projects, not these, so opening one is answered with what to do instead:
//! save it as a project in Power BI Desktop. docs/pbix-spike.md has what reading them
//! would take.

use crate::session::CoreError;
use std::io::Read;
use std::path::Path;

/// A file of Power BI Desktop's that charted doesn't read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopFile {
    /// A report with its model and data.
    Pbix,
    /// A template: a report and model without data.
    Pbit,
    /// A `.pbix` or `.pbit` encrypted by a sensitivity label, for the people it was
    /// shared with: only Power BI can open it. (A label that doesn't encrypt leaves
    /// the file an ordinary one.)
    Protected,
}

/// An encrypted Office-style file starts as an OLE compound file, not as a zip.
const COMPOUND_FILE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

impl DesktopFile {
    /// What `path` is, by its extension; then whether it is a protected one, by its
    /// first bytes. None for every other file.
    pub fn of(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        let kind = match ext.as_str() {
            "pbix" => Self::Pbix,
            "pbit" => Self::Pbit,
            _ => return None,
        };
        let mut head = [0u8; 8];
        let protected = std::fs::File::open(path)
            .and_then(|mut f| f.read_exact(&mut head))
            .is_ok_and(|()| head == COMPOUND_FILE);
        Some(if protected { Self::Protected } else { kind })
    }

    /// The name the UI switches on (`ApiError.detail`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Pbix => "pbix",
            Self::Pbit => "pbit",
            Self::Protected => "protected",
        }
    }

    /// What to tell the user, for where the UI has no words of its own (the command
    /// line, the agent).
    pub fn message(self) -> &'static str {
        match self {
            Self::Pbix => {
                "charted can't open .pbix files yet. Open the file in Power BI Desktop, choose File > Save as, and pick \"Power BI project files (*.pbip)\" as the type. Then open the .pbip in charted."
            }
            Self::Pbit => {
                "charted can't open .pbit templates yet. Open the template in Power BI Desktop, choose File > Save as, and pick \"Power BI project files (*.pbip)\" as the type. Then open the .pbip in charted."
            }
            Self::Protected => {
                "This Power BI file is protected by a sensitivity label. It is encrypted, so only Power BI can open it, for the people it was shared with. charted reads Power BI projects (.pbip): ask the file's owner whether it can be saved as one."
            }
        }
    }
}

/// Refuses a Power BI Desktop file with the guide to saving it as a project.
pub fn refuse(path: &Path) -> Result<(), CoreError> {
    match DesktopFile::of(path) {
        Some(kind) => Err(CoreError::PowerBiDesktopFile(kind)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_files_by_extension_and_first_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let p = tmp.path().join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        };
        assert_eq!(
            DesktopFile::of(&file("Sales.pbix", b"PK\x03\x04rest")),
            Some(DesktopFile::Pbix)
        );
        assert_eq!(
            DesktopFile::of(&file("SALES.PBIX", b"PK")),
            Some(DesktopFile::Pbix)
        );
        assert_eq!(
            DesktopFile::of(&file("Sales.pbit", b"PK\x03\x04rest")),
            Some(DesktopFile::Pbit)
        );
        let mut labelled = COMPOUND_FILE.to_vec();
        labelled.extend_from_slice(&[0; 64]);
        assert_eq!(
            DesktopFile::of(&file("Secret.pbix", &labelled)),
            Some(DesktopFile::Protected)
        );
        // A file that isn't there is still named by its extension.
        assert_eq!(
            DesktopFile::of(&tmp.path().join("gone.pbix")),
            Some(DesktopFile::Pbix)
        );
        assert_eq!(DesktopFile::of(&file("Sales.pbip", b"{}")), None);
        assert_eq!(DesktopFile::of(tmp.path()), None);
    }

    #[test]
    fn the_refusal_says_what_to_do() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("Sales.pbix");
        std::fs::write(&p, b"PK\x03\x04").unwrap();
        let e = refuse(&p).unwrap_err();
        assert_eq!(e.code(), "powerBiDesktopFile");
        assert_eq!(e.detail().as_deref(), Some("pbix"));
        let text = e.to_string();
        assert!(text.contains("Save as") && text.contains(".pbip"), "{text}");
        assert!(refuse(&tmp.path().join("Sales.pbip")).is_ok());
    }
}
