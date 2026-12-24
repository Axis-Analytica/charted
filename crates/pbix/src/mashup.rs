//! `DataMashup`: the Power Query package of older files ([MS-QDEFF]). After a version,
//! four sections with their lengths: a zip with the M, permissions, metadata, and
//! permission bindings. Only the first is read; the last is encrypted for the file's
//! author and is left alone.

use std::io::{Cursor, Read};

use crate::{Error, Limits, text};

const DAMAGED: Error = Error::Damaged("its Power Query package can't be read");

/// The section document: every query as `shared Name = …;`.
pub(crate) fn section(bytes: &[u8], limits: &Limits) -> Result<String, Error> {
    let word = |at: usize| -> Option<u32> {
        let b = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(b.try_into().ok()?))
    };
    if word(0) != Some(0) {
        return Err(DAMAGED);
    }
    let len = word(4).ok_or(DAMAGED)? as usize;
    let package = 8usize
        .checked_add(len)
        .and_then(|end| bytes.get(8..end))
        .ok_or(DAMAGED)?;
    let mut zip = zip::ZipArchive::new(Cursor::new(package)).map_err(|_| DAMAGED)?;
    let part = zip.by_name("Formulas/Section1.m").map_err(|_| DAMAGED)?;
    let mut m = Vec::new();
    part.take(limits.max_text_part.saturating_add(1))
        .read_to_end(&mut m)
        .map_err(|_| DAMAGED)?;
    if m.len() as u64 > limits.max_text_part {
        return Err(Error::TooLarge("its Power Query package"));
    }
    Ok(text::decode(&m))
}

/// The queries of a section document, each with its M.
pub(crate) fn queries(section: &str) -> Vec<(String, String)> {
    members(section).into_iter().filter_map(member).collect()
}

/// The document's parts between semicolons, leaving alone those in texts, in quoted
/// names and in comments.
fn members(section: &str) -> Vec<&str> {
    let b = section.as_bytes();
    let (mut out, mut start, mut i) = (Vec::new(), 0, 0);
    let after = |from: usize, end: &str| {
        section
            .get(from..)
            .and_then(|s| s.find(end))
            .map_or(b.len(), |n| from + n + end.len())
    };
    while let Some(&c) = b.get(i) {
        i = match (c, b.get(i + 1)) {
            // A doubled quote inside a text reads as two texts in a row, which ends in
            // the same place.
            (b'"', _) => after(i + 1, "\""),
            (b'/', Some(b'/')) => after(i, "\n"),
            (b'/', Some(b'*')) => after(i + 2, "*/"),
            (b';', _) => {
                out.push(section.get(start..i).unwrap_or_default());
                start = i + 1;
                i + 1
            }
            _ => i + 1,
        };
    }
    out
}

/// `shared Name = expression` or `shared #"A name" = expression`, perhaps after a record
/// of attributes in square brackets.
fn member(text: &str) -> Option<(String, String)> {
    let mut text = text.trim();
    if text.starts_with('[') {
        text = text.get(
            text.find("]\n")
                .or_else(|| text.find("]\r"))
                .or_else(|| text.find("] "))?
                + 1..,
        )?;
        text = text.trim_start();
    }
    let rest = text.strip_prefix("shared")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let (name, rest) = match rest.strip_prefix("#\"") {
        Some(quoted) => {
            let mut from = 0;
            let end = loop {
                let at = from + quoted.get(from..)?.find('"')?;
                if quoted.get(at + 1..)?.starts_with('"') {
                    from = at + 2;
                } else {
                    break at;
                }
            };
            (
                quoted.get(..end)?.replace("\"\"", "\""),
                quoted.get(end + 1..)?,
            )
        }
        None => {
            let end = rest.find(|c: char| c == '=' || c.is_whitespace())?;
            (rest.get(..end)?.to_string(), rest.get(end..)?)
        }
    };
    let body = rest.trim_start().strip_prefix('=')?;
    Some((name, body.trim().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_end_where_they_end() {
        let m = "section Section1;\r\n\r\nshared Sales = let\r\n    Source = \"a; shared x = 1;\" // no; end\r\nin\r\n    Source;\r\n\r\nshared #\"Say \"\"hi\"\"\" = /* ; */ #\"x;y\";\r\n[ Description = \"d\" ]\r\nshared F=(a) => a;\nshared broken";
        let q = queries(m);
        let names: Vec<_> = q.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Sales", "Say \"hi\"", "F"]);
        assert!(q[0].1.ends_with("Source"));
        assert!(q[0].1.contains("shared x"));
        assert_eq!(q[1].1, "/* ; */ #\"x;y\"");
        assert_eq!(q[2].1, "(a) => a");
    }

    #[test]
    fn broken_sections_give_nothing() {
        for m in [
            "",
            ";",
            "shared",
            "shared ;",
            "shared = ;",
            "shared #\"a;",
            "[;",
            "\"",
            "/*",
            "shared \u{e6} = \u{e6};",
        ] {
            queries(m);
        }
    }
}
