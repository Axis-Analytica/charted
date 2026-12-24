//! Which names a piece of M (Power Query) refers to from outside itself: other queries,
//! functions and parameters, and M's own library. charted keeps M it can't run word for
//! word, and that M finds the other queries by name, so a query it names must keep its
//! name (`Session` checks it, and the Power BI export relies on it).
//!
//! It reads just enough of the language to tell names apart: text, comments, field access
//! (`[Amount]`) and the steps of a `let` aren't references. When in doubt a name counts as
//! one, since missing one could break an export without a word.

use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(String),
    Let,
    In,
    Open(char),
    Close,
    Comma,
    /// A single `=` (a step or a field; also a comparison).
    Equals,
    Other,
}

const KEYWORDS: &[&str] = &[
    "and",
    "as",
    "each",
    "else",
    "error",
    "false",
    "if",
    "is",
    "meta",
    "not",
    "null",
    "or",
    "otherwise",
    "section",
    "shared",
    "then",
    "true",
    "try",
    "type",
];

/// The text of a quoted name or string starting after its opening quote, and where it
/// ends (after the closing quote).
fn quoted(c: &[char], mut i: usize) -> (String, usize) {
    let mut out = String::new();
    while i < c.len() {
        if c[i] == '"' {
            if c.get(i + 1) == Some(&'"') {
                out.push('"');
                i += 2;
                continue;
            }
            return (out, i + 1);
        }
        out.push(c[i]);
        i += 1;
    }
    (out, i)
}

/// `#(lf)`, `#(tab)`, `#(0041)` and `#(#)` in quoted text.
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find("#(") {
        let Some(end) = rest[at..].find(')') else {
            break;
        };
        out.push_str(&rest[..at]);
        for code in rest[at + 2..at + end].split(',') {
            match code.trim() {
                "lf" => out.push('\n'),
                "cr" => out.push('\r'),
                "tab" => out.push('\t'),
                "#" => out.push('#'),
                hex => out.extend(u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)),
            }
        }
        rest = &rest[at + end + 1..];
    }
    out.push_str(rest);
    out
}

fn tokens(m: &str) -> Vec<Tok> {
    let c: Vec<char> = m.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let word = |ch: char| ch.is_alphanumeric() || ch == '_';
    while i < c.len() {
        let next = c.get(i + 1).copied();
        match c[i] {
            ch if ch.is_whitespace() => i += 1,
            '/' if next == Some('/') => {
                while i < c.len()
                    && !matches!(c[i], '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
                {
                    i += 1;
                }
            }
            '/' if next == Some('*') => {
                i += 2;
                while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
            }
            '"' => {
                i = quoted(&c, i + 1).1;
                out.push(Tok::Other);
            }
            '#' if next == Some('"') => {
                let (name, end) = quoted(&c, i + 2);
                out.push(Tok::Name(unescape(&name)));
                i = end;
            }
            // `#date`, `#table`: M's own.
            '#' => {
                i += 1;
                while i < c.len() && word(c[i]) {
                    i += 1;
                }
                out.push(Tok::Other);
            }
            ch @ ('(' | '[' | '{') => {
                out.push(Tok::Open(ch));
                i += 1;
            }
            ')' | ']' | '}' => {
                out.push(Tok::Close);
                i += 1;
            }
            ',' => {
                out.push(Tok::Comma);
                i += 1;
            }
            '=' if next == Some('>') => {
                out.push(Tok::Other);
                i += 2;
            }
            '=' => {
                out.push(Tok::Equals);
                i += 1;
            }
            '<' | '>' if next == Some('=') => {
                out.push(Tok::Other);
                i += 2;
            }
            ch if ch.is_ascii_digit() => {
                // A number, with its exponent (`1e5` isn't a name).
                while i < c.len() && (word(c[i]) || c[i] == '.') {
                    i += 1;
                }
                out.push(Tok::Other);
            }
            ch if word(ch) => {
                let start = i;
                // `Table.SelectRows` is one name.
                while i < c.len()
                    && (word(c[i]) || (c[i] == '.' && c.get(i + 1).copied().is_some_and(word)))
                {
                    i += 1;
                }
                let name: String = c[start..i].iter().collect();
                out.push(match name.as_str() {
                    "let" => Tok::Let,
                    "in" => Tok::In,
                    k if KEYWORDS.contains(&k) => Tok::Other,
                    _ => Tok::Name(name),
                });
            }
            _ => {
                out.push(Tok::Other);
                i += 1;
            }
        }
    }
    out
}

/// How deeply expressions may nest before scopes are given up on (every name then counts
/// as a reference).
const MAX_DEPTH: usize = 200;

struct Walk<'a> {
    t: &'a [Tok],
    scopes: Vec<BTreeSet<&'a str>>,
    out: BTreeSet<String>,
}

impl<'a> Walk<'a> {
    /// The steps of the `let` whose first step starts at `i`.
    fn steps(&self, i: usize) -> BTreeSet<&'a str> {
        let mut names = BTreeSet::new();
        let (mut depth, mut lets) = (0usize, 0usize);
        let mut start = true;
        for (j, t) in self.t.iter().enumerate().skip(i) {
            if start
                && depth == 0
                && lets == 0
                && let Tok::Name(n) = t
                && self.t.get(j + 1) == Some(&Tok::Equals)
            {
                names.insert(n.as_str());
            }
            start = false;
            match t {
                Tok::Open(_) => depth += 1,
                Tok::Close if depth == 0 => break,
                Tok::Close => depth -= 1,
                Tok::Let => lets += 1,
                Tok::In if depth == 0 && lets == 0 => break,
                Tok::In => lets = lets.saturating_sub(1),
                Tok::Comma => start = depth == 0 && lets == 0,
                _ => {}
            }
        }
        names
    }

    /// Walks one expression from `i` and returns where it ends: at a comma, `in` or
    /// closing bracket that isn't its own. None when it nests too deeply.
    fn expr(&mut self, mut i: usize, depth: usize) -> Option<usize> {
        if depth > MAX_DEPTH {
            return None;
        }
        while let Some(t) = self.t.get(i) {
            match t {
                Tok::Comma | Tok::In | Tok::Close => return Some(i),
                Tok::Let => {
                    let steps = self.steps(i + 1);
                    self.scopes.push(steps);
                    i += 1;
                    while i < self.t.len() {
                        // The step's own name and its `=`.
                        if matches!(self.t.get(i), Some(Tok::Name(_)))
                            && self.t.get(i + 1) == Some(&Tok::Equals)
                        {
                            i += 2;
                        }
                        i = self.expr(i, depth + 1)?;
                        match self.t.get(i) {
                            Some(Tok::Comma) => i += 1,
                            Some(Tok::In) => {
                                i = self.expr(i + 1, depth + 1)?;
                                break;
                            }
                            _ => break,
                        }
                    }
                    self.scopes.pop();
                    // The result reached the end of what holds the `let`.
                    return Some(i);
                }
                Tok::Open(kind) => {
                    // `[Amount]` reads a field.
                    if *kind == '['
                        && matches!(self.t.get(i + 1), Some(Tok::Name(_)))
                        && self.t.get(i + 2) == Some(&Tok::Close)
                    {
                        i += 3;
                        continue;
                    }
                    i += 1;
                    loop {
                        // `[Name = …]`: a field's name.
                        if *kind == '['
                            && matches!(self.t.get(i), Some(Tok::Name(_)))
                            && self.t.get(i + 1) == Some(&Tok::Equals)
                        {
                            i += 2;
                        }
                        i = self.expr(i, depth + 1)?;
                        match self.t.get(i) {
                            Some(Tok::Close) => {
                                i += 1;
                                break;
                            }
                            None => return Some(i),
                            _ => i += 1,
                        }
                    }
                }
                Tok::Name(n) => {
                    if !self.scopes.iter().any(|s| s.contains(n.as_str())) {
                        self.out.insert(n.clone());
                    }
                    i += 1;
                }
                Tok::Equals | Tok::Other => i += 1,
            }
        }
        Some(i)
    }
}

/// The names `m` uses that it doesn't define itself (library functions included).
pub fn references(m: &str) -> BTreeSet<String> {
    let t = tokens(m);
    let mut w = Walk {
        t: &t,
        scopes: Vec::new(),
        out: BTreeSet::new(),
    };
    let mut i = 0;
    while i < t.len() {
        match w.expr(i, 0) {
            // Past a stray comma or bracket: broken M still names queries.
            Some(end) => i = end + 1,
            None => {
                return t
                    .iter()
                    .filter_map(|t| match t {
                        Tok::Name(n) => Some(n.clone()),
                        _ => None,
                    })
                    .collect();
            }
        }
    }
    w.out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The references that aren't library functions (`Table.…`).
    fn refs(m: &str) -> Vec<String> {
        references(m)
            .into_iter()
            .filter(|n| !n.contains('.'))
            .collect()
    }

    #[test]
    fn names_from_outside_are_references() {
        assert_eq!(
            refs(
                "let Source = Sql.Database(Server, #\"The DB\"), T = Source{[Name=\"Customers\"]}[Data] in T"
            ),
            ["Server", "The DB"]
        );
        // A step hides a query of the same name, in its own `let` only.
        assert_eq!(
            refs("let Customers = Source, Source = Orders in Customers"),
            ["Orders"]
        );
        assert_eq!(
            refs("let a = (let Customers = 1 in Customers) + Customers in a"),
            ["Customers"]
        );
        assert_eq!(
            refs("let x = let y = Orders in y, z = y in z"),
            ["Orders", "y"]
        );
        assert_eq!(refs("fnClean(Orders)"), ["Orders", "fnClean"]);
        assert_eq!(refs("each [Orders] + [#\"Sales Rows\"] + Rate"), ["Rate"]);
        assert_eq!(refs("[Orders = Sales, b = 2]"), ["Sales"]);
        assert_eq!(refs("@Orders"), ["Orders"]);
        assert_eq!(refs("#\"A#(tab)B\" & #\"q\"\"r\""), ["A\tB", "q\"r"]);
    }

    #[test]
    fn text_and_comments_are_not() {
        assert_eq!(
            refs(
                "let s = \"Orders \"\" Sales\", // Budget\n /* Region\n Store */ d = #date(2024, 1, 1e0) in s"
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn any_text_is_read_without_failing() {
        for m in [
            "", "let", "let a = ", ")]}", "\"open", "#\"open", "/* open", "in in in", "a,b)c",
            "[[[", "#",
        ] {
            references(m);
        }
        assert_eq!(refs("a, b) c"), ["a", "b", "c"]);
        let deep = format!("{}Orders{}", "(".repeat(100_000), ")".repeat(100_000));
        assert_eq!(refs(&deep), ["Orders"]);
    }
}
