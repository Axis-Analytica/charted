//! Text as Power BI Desktop stores it: UTF-16LE for its older parts, UTF-8 for the
//! newer ones, either with a byte order mark or without.

/// Decodes a part known to be JSON or XML, whose first character is ASCII: a zero second
/// byte means UTF-16LE.
pub(crate) fn decode(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.get(1) == Some(&0) {
        utf16le(bytes)
    } else {
        let s = String::from_utf8_lossy(bytes);
        s.strip_prefix('\u{feff}').unwrap_or(&s).to_string()
    }
}

/// UTF-16LE, without its byte order mark. An odd last byte is ignored.
pub(crate) fn utf16le(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xff, 0xfe]).unwrap_or(bytes);
    let units = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c));
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// Part names are URIs: a space in a file's name is stored as `%20`.
pub(crate) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        let hex = |at: usize| b.get(at).and_then(|c| (*c as char).to_digit(16));
        if c == b'%'
            && let (Some(high), Some(low)) = (hex(i + 1), hex(i + 2))
        {
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(c);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_encodings_with_and_without_a_mark() {
        let wide = |s: &str| {
            s.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>()
        };
        assert_eq!(decode(b"{\"a\":1}"), "{\"a\":1}");
        assert_eq!(decode(b"\xef\xbb\xbf{}"), "{}");
        assert_eq!(decode(&wide("{\"\u{e6}\":1}")), "{\"\u{e6}\":1}");
        assert_eq!(decode(&wide("\u{feff}{}")), "{}");
        assert_eq!(decode(b""), "");
        // A lone surrogate and an odd byte are damage, not a panic.
        assert_eq!(utf16le(&[0x00, 0xd8, 0x41]), "\u{fffd}");
    }

    #[test]
    fn names_with_escapes() {
        assert_eq!(percent_decode("My%20theme.json"), "My theme.json");
        assert_eq!(percent_decode("50%"), "50%");
        assert_eq!(percent_decode("%zz%4"), "%zz%4");
        assert_eq!(percent_decode("%C3%A6"), "\u{e6}");
    }
}
