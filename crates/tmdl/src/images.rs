//! Pictures of a report's own resources, as the data URLs charted stores images as.
//! What a picture is, is told by its first bytes, never by its name. Nothing here
//! fetches anything: a picture at a web address stays where it is.
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

/// The largest picture charted puts on a page (as when one is chosen there).
pub const MAX_IMAGE: usize = 5 << 20;

/// What a file is, when it's a picture charted draws.
fn mime(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => {
            // SVG is text: an <svg> element after, at most, a declaration and comments.
            let head = std::str::from_utf8(bytes).ok()?;
            let head = head.trim_start_matches('\u{feff}').trim_start();
            let start = head.find("<svg")?;
            let before = &head[..start];
            (head.starts_with("<svg") || before.starts_with("<?xml") || before.starts_with("<!"))
                .then_some("image/svg+xml")
        }
    }
}

/// Whether a file's name says it may be a picture (its bytes decide).
pub fn is_image_name(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    matches!(
        ext.as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg")
    )
}

/// A picture as a data URL, or None for anything else and for one that is too large.
pub fn data_url(bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_IMAGE {
        return None;
    }
    Some(format!(
        "data:{};base64,{}",
        mime(bytes)?,
        STANDARD.encode(bytes)
    ))
}

/// A data URL from a file, read and written anew, so that it is the picture it says it is.
pub fn checked_data_url(url: &str) -> Option<String> {
    let (kind, data) = url.trim().strip_prefix("data:image/")?.split_once(',')?;
    // Base64 is a third longer than what it holds; a percent-encoded byte takes three.
    if data.len() > MAX_IMAGE * 3 {
        return None;
    }
    let bytes = if kind.to_ascii_lowercase().ends_with(";base64") {
        let clean: String = data.chars().filter(|c| !c.is_whitespace()).collect();
        STANDARD.decode(clean).ok()?
    } else {
        percent_decoded(data)
    };
    data_url(&bytes)
}

/// The picture in a data URL `data_url` made.
pub fn bytes(url: &str) -> Option<Vec<u8>> {
    let (_, data) = url.strip_prefix("data:image/")?.split_once(";base64,")?;
    STANDARD.decode(data).ok()
}

fn percent_decoded(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && let (Some(h), Some(l)) = (
                b.get(i + 1).copied().and_then(hex),
                b.get(i + 2).copied().and_then(hex),
            )
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3];

    #[test]
    fn a_picture_is_what_its_bytes_say() {
        assert!(data_url(PNG).unwrap().starts_with("data:image/png;base64,"));
        let svg = data_url(b"<?xml version=\"1.0\"?>\n<svg xmlns='x'/>").unwrap();
        assert!(svg.starts_with("data:image/svg+xml;base64,"));
        for not in [
            &b"<html><svg></svg></html>"[..],
            b"MZ\x90\0",
            b"",
            b"plain text about <svg",
        ] {
            assert_eq!(data_url(not), None);
        }
        assert_eq!(data_url(&vec![0xff; MAX_IMAGE + 1]), None);
    }

    #[test]
    fn a_data_url_is_read_and_written_anew() {
        let url = data_url(PNG).unwrap();
        assert_eq!(checked_data_url(&url), Some(url.clone()));
        // The type it claims gives way to what it is.
        let lying = url.replace("image/png", "image/svg+xml");
        assert_eq!(checked_data_url(&lying), Some(url));
        assert!(checked_data_url("data:image/svg+xml;utf8,%3Csvg%20/%3E").is_some());
        for not in [
            "https://example.com/a.png",
            "data:text/html;base64,PHN2Zz4=",
            "data:image/png;base64,!!!",
            "file:///etc/passwd",
        ] {
            assert_eq!(checked_data_url(not), None, "{not}");
        }
    }
}
