//! The outer file: a `.pbix` or `.pbit` is a zip (an Open Packaging Conventions
//! package). This reads its parts and says which kind of file it is.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

/// The largest part this prototype will read into memory.
const MAX_PART: u64 = 2 << 30;

/// The first bytes of a Windows DPAPI blob (`CryptProtectData`): version 1 and the
/// provider GUID df9d8cd0-1501-11d1-8c7a-00c04fc297eb.
pub const DPAPI: [u8; 20] = [
    0x01, 0x00, 0x00, 0x00, 0xd0, 0x8c, 0x9d, 0xdf, 0x01, 0x15, 0xd1, 0x11, 0x8c, 0x7a, 0x00, 0xc0,
    0x4f, 0xc2, 0x97, 0xeb,
];

/// What a file turned out to be, from its first bytes and its parts.
#[derive(Debug, PartialEq)]
pub enum Kind {
    /// A report with its model and data (`DataModel`).
    Pbix,
    /// A template: the model as JSON (`DataModelSchema`), no data.
    Pbit,
    /// A report connected to a model that lives somewhere else: no model inside.
    Thin,
    /// Not a zip. Files protected with a sensitivity label are an OLE compound file
    /// that only Microsoft's rights management can open.
    Protected,
    /// Not a zip and not a protected file.
    NotPowerBi,
}

pub struct Package {
    pub parts: BTreeMap<String, Vec<u8>>,
}

/// The file's kind from its first bytes alone (no parsing).
pub fn sniff(head: &[u8]) -> Option<Kind> {
    if head.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]) {
        Some(Kind::Protected)
    } else if head.starts_with(b"PK") {
        None
    } else {
        Some(Kind::NotPowerBi)
    }
}

impl Package {
    pub fn open(path: &Path) -> Result<Result<Self, Kind>, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("couldn't read the file: {e}"))?;
        if let Some(kind) = sniff(&bytes) {
            return Ok(Err(kind));
        }
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
            .map_err(|e| format!("the file isn't a readable zip: {e}"))?;
        let mut parts = BTreeMap::new();
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
            if f.is_dir() {
                continue;
            }
            let name = f.name().map_err(|e| e.to_string())?.into_owned();
            if f.size() > MAX_PART {
                return Err(format!("{name} is too large for this prototype"));
            }
            let mut data = Vec::with_capacity(f.size() as usize);
            f.read_to_end(&mut data).map_err(|e| e.to_string())?;
            parts.insert(name, data);
        }
        Ok(Ok(Self { parts }))
    }

    pub fn kind(&self) -> Kind {
        if self.parts.contains_key("DataModel") {
            Kind::Pbix
        } else if self.parts.contains_key("DataModelSchema") {
            Kind::Pbit
        } else if self.parts.contains_key("Connections") {
            Kind::Thin
        } else {
            Kind::NotPowerBi
        }
    }

    /// A part stored as UTF-16LE text (`Report/Layout`, `DataModelSchema`, `Version`,
    /// `Settings`, `Metadata`).
    pub fn utf16(&self, name: &str) -> Option<String> {
        self.parts.get(name).map(|b| utf16le(b))
    }

    /// The report as PBIR files (`definition/…`, `StaticResources/…`), when the file
    /// was saved in the newer report format. These parts are UTF-8.
    pub fn pbir_files(&self) -> Option<BTreeMap<String, String>> {
        self.parts.get("Report/definition/report.json")?;
        Some(
            self.parts
                .iter()
                .filter_map(|(k, v)| {
                    let rel = k.strip_prefix("Report/")?;
                    (rel.starts_with("definition/") || rel.starts_with("StaticResources/"))
                        .then(|| Some((percent_decode(rel), String::from_utf8(v.clone()).ok()?)))?
                })
                .collect(),
        )
    }
}

pub fn utf16le(b: &[u8]) -> String {
    let units: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let s = String::from_utf16_lossy(&units);
    s.trim_start_matches('\u{feff}').to_string()
}

/// Part names are URIs: a space in a file name is stored as `%20`.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(h) = s.get(i + 1..i + 3)
            && let Ok(v) = u8::from_str_radix(h, 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
