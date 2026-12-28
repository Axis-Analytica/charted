//! Calculation items: an item's expression applied to a measure, by replacing
//! SELECTEDMEASURE () with a reference to it (and SELECTEDMEASURENAME,
//! ISSELECTEDMEASURE and SELECTEDMEASUREFORMATSTRING with what they give for it).

use crate::lexer::{Tok, lex};

/// The measure an item is applied to.
pub struct Selected<'a> {
    /// A DAX reference to it (`'Sales'[Total Sales]`), or an expression in parentheses.
    pub reference: &'a str,
    pub name: &'a str,
    pub format_string: Option<&'a str>,
}

/// The functions that stand for the measure a calculation item is applied to.
pub const FUNCTIONS: &[&str] = &[
    "SELECTEDMEASURE",
    "SELECTEDMEASURENAME",
    "SELECTEDMEASUREFORMATSTRING",
    "ISSELECTEDMEASURE",
];

/// A DAX string literal.
pub fn text(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// `src` (an item's expression) applied to `m`.
pub fn apply(src: &str, m: &Selected) -> String {
    let toks = lex(src);
    let mut out = String::new();
    let mut at = 0;
    let mut i = 0;
    while i < toks.len() {
        let Tok::Ident(name) = &toks[i].tok else {
            i += 1;
            continue;
        };
        let upper = name.to_ascii_uppercase();
        if !FUNCTIONS.contains(&upper.as_str())
            || !matches!(toks.get(i + 1).map(|t| &t.tok), Some(Tok::LParen))
        {
            i += 1;
            continue;
        }
        // The matching parenthesis, and the measures named in between.
        let mut depth = 0;
        let mut j = i + 1;
        let mut named = false;
        while j < toks.len() {
            match &toks[j].tok {
                Tok::LParen => depth += 1,
                Tok::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                Tok::Bracket(b) if b.eq_ignore_ascii_case(m.name) => named = true,
                Tok::Eof => break,
                _ => {}
            }
            j += 1;
        }
        if j >= toks.len() || !matches!(toks[j].tok, Tok::RParen) {
            break;
        }
        let with = match upper.as_str() {
            "SELECTEDMEASURE" => m.reference.to_string(),
            "SELECTEDMEASURENAME" => text(m.name),
            "SELECTEDMEASUREFORMATSTRING" => m
                .format_string
                .map(text)
                .unwrap_or_else(|| "BLANK ( )".into()),
            _ => if named { "TRUE ( )" } else { "FALSE ( )" }.to_string(),
        };
        out.push_str(&src[at..toks[i].span.start]);
        out.push_str(&with);
        at = toks[j].span.end;
        i = j + 1;
    }
    out.push_str(&src[at..]);
    out
}

/// The measure under another item of the group, `CALCULATE ( SELECTEDMEASURE (), …,
/// 'Group'[Name] = "PY" )`, with that item in its place: `other` gives the item applied,
/// by its name. An item of a group applies where the group's filter picks it, inside
/// another item too.
///
/// None when the group's column is used in some other way.
pub fn sideways(
    src: &str,
    table: &str,
    column: &str,
    other: &mut dyn FnMut(&str) -> Option<String>,
) -> Option<String> {
    let toks = lex(src);
    let tok = |i: usize| toks.get(i).map(|t| &t.tok);
    let is_group = |i: usize| {
        let named =
            matches!(tok(i), Some(Tok::Ident(n) | Tok::Quoted(n)) if n.eq_ignore_ascii_case(table));
        named && matches!(tok(i + 1), Some(Tok::Bracket(c)) if c.eq_ignore_ascii_case(column))
    };
    let is_call = |i: usize, name: &str| {
        matches!(tok(i), Some(Tok::Ident(n)) if n.eq_ignore_ascii_case(name))
            && tok(i + 1) == Some(&Tok::LParen)
    };
    let mut out = String::new();
    let mut at = 0;
    let mut i = 0;
    while i < toks.len() {
        if is_group(i) {
            return None;
        }
        if !is_call(i, "CALCULATE") {
            i += 1;
            continue;
        }
        // Its arguments, each from one token to another.
        let mut args: Vec<(usize, usize)> = Vec::new();
        let (mut depth, mut from, mut j) = (1, i + 2, i + 2);
        while depth > 0 {
            match tok(j)? {
                Tok::LParen | Tok::LBrace => depth += 1,
                Tok::RParen | Tok::RBrace => depth -= 1,
                Tok::Eof => return None,
                _ => {}
            }
            if depth == 0 || depth == 1 && tok(j) == Some(&Tok::Comma) {
                args.push((from, j));
                from = j + 1;
            }
            j += 1;
        }
        let picks = |(a, b): (usize, usize)| match (b - a, tok(a + 2), tok(a + 3)) {
            (4, Some(Tok::Eq | Tok::EqEq), Some(Tok::Text(name))) if is_group(a) => Some(name),
            _ => None,
        };
        let picked = args.iter().skip(1).position(|x| picks(*x).is_some());
        let Some(k) = picked.map(|k| k + 1) else {
            i += 2;
            continue;
        };
        let bare = args[0].1 - args[0].0 == 3 && is_call(args[0].0, "SELECTEDMEASURE");
        let rest: Vec<&(usize, usize)> = (args.iter().enumerate().skip(1))
            .filter(|(n, _)| *n != k)
            .map(|(_, x)| x)
            .collect();
        if !bare || rest.iter().any(|x| (x.0..x.1).any(is_group)) {
            return None;
        }
        out.push_str(&src[at..toks[i].span.start]);
        out.push_str(&format!("CALCULATE ( ( {} )", other(picks(args[k])?)?));
        for (a, b) in rest {
            out.push_str(", ");
            out.push_str(&src[toks[*a].span.start..toks[b - 1].span.end]);
        }
        out.push_str(" )");
        at = toks[j - 1].span.end;
        i = j;
    }
    out.push_str(&src[at..]);
    Some(out)
}
