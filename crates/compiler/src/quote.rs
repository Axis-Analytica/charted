//! SQL quoting. Every identifier and literal that reaches generated SQL goes through here.

/// Control characters the compiler uses to mark where SQL is spliced into a template
/// (see `visual`). Text from a project mustn't carry one, or it could move SQL inside
/// quotes and so out of them again.
const MARKERS: [char; 3] = ['\u{1}', '\u{2}', '\u{7}'];

pub fn ident(name: &str) -> String {
    // No real column has these in its name.
    let name = name.replace(MARKERS, "\u{fffd}");
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub fn string(value: &str) -> String {
    if !value.contains(MARKERS) {
        return plain(value);
    }
    // The same text, with each marker written as `chr(n)`.
    let mut parts = Vec::new();
    let mut rest = value;
    while let Some(at) = rest.find(MARKERS) {
        parts.push(plain(&rest[..at]));
        parts.push(format!("chr({})", u32::from(rest.as_bytes()[at])));
        rest = &rest[at + 1..];
    }
    parts.push(plain(rest));
    format!("({})", parts.join(" || "))
}

fn plain(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    /// The compiler splices SQL into templates at \u{1}, \u{2} and \u{7} markers, so a
    /// literal or a name from the project must never carry one.
    #[test]
    fn literals_and_names_carry_no_markers() {
        let s = super::string("a\u{2}lib1\u{2}'b\u{1}0\u{1}\u{7}");
        assert!(!s.contains(['\u{1}', '\u{2}', '\u{7}']), "{s:?}");
        assert!(!super::ident("x\u{7}y").contains('\u{7}'));
        assert_eq!(super::string("it's"), "'it''s'");
    }
}
