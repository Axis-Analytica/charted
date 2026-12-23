//! `DataMashup`: the Power Query package of older files ([MS-QDEFF]). Four
//! length-prefixed sections after a version: a zip with the M (`Formulas/Section1.m`),
//! permissions (XML), metadata (XML), and permission bindings (a Windows DPAPI blob,
//! which is not needed to read the queries and is left alone).

use std::io::Read;

pub struct Mashup {
    /// The section document: every query as `shared Name = …;`.
    pub m: String,
    pub bindings_are_dpapi: bool,
}

pub fn read(bytes: &[u8]) -> Result<Mashup, String> {
    let mut at = 0;
    let mut section = || -> Result<&[u8], String> {
        let len = bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize)
            .ok_or("truncated mashup")?;
        let s = bytes.get(at + 4..at + 4 + len).ok_or("truncated mashup")?;
        at += 4 + len;
        Ok(s)
    };
    // The version is four zero bytes, which also reads as an empty section.
    if !section()?.is_empty() {
        return Err("unknown mashup version".into());
    }
    let package = section()?;
    let _permissions = section()?;
    let _metadata = section()?;
    let bindings = section()?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(package))
        .map_err(|e| format!("mashup package: {e}"))?;
    let mut m = String::new();
    zip.by_name("Formulas/Section1.m")
        .map_err(|e| format!("mashup package: {e}"))?
        .read_to_string(&mut m)
        .map_err(|e| e.to_string())?;
    Ok(Mashup {
        m: m.trim_start_matches('\u{feff}').to_string(),
        bindings_are_dpapi: bindings.starts_with(&crate::container::DPAPI),
    })
}

/// The names of the section's queries (`shared Name =` or `shared #"A name" =`).
pub fn query_names(m: &str) -> Vec<String> {
    m.split("\nshared ")
        .skip(1)
        .filter_map(|s| {
            let s = s.trim_start();
            if let Some(rest) = s.strip_prefix("#\"") {
                Some(rest.split("\" =").next()?.replace("\"\"", "\""))
            } else {
                Some(s.split(" =").next()?.trim().to_string())
            }
        })
        .collect()
}
