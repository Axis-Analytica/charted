//! Names Power BI doesn't accept for a variable. It stops at `VAR top = …` with an error
//! that doesn't say why ("Failed to resolve name 'SYNTAXERROR'"), so charted does.
//!
//! The names were tried in Power BI Desktop 2.154.956.0 (December 2026), 473 of them, as
//! `VAR name = 1 RETURN name`. The parser refuses those that are DAX's own
//! (`RESERVED_VARS` in the parser). Charted computes the others, which are words of MDX
//! for the most part, and warns: a report may already have them.

use crate::Span;
use crate::lexer::{Tok, lex};
use crate::parser::RESERVED_VARS;

/// The refused names that the parser takes. Sorted, for binary search.
const ALSO_REFUSED: &[&str] = &[
    "ABSOLUTE",
    "ACTION",
    "ADDCALCULATEDMEMBERS",
    "AFTER",
    "AGGREGATE",
    "ALLMEMBERS",
    "ALTER",
    "ANCESTOR",
    "ANCESTORS",
    "ASCENDANTS",
    "AVG",
    "AXIS",
    "BASC",
    "BDESC",
    "BEFORE",
    "BEFORE_AND_AFTER",
    "BINARY",
    "BOTTOMCOUNT",
    "BOTTOMPERCENT",
    "BOTTOMSUM",
    "CACHE",
    "CALCULATION",
    "CALCULATIONS",
    "CALL",
    "CELL",
    "CHAPTERS",
    "CHILDREN",
    "CLOSINGPERIOD",
    "COALESCEEMPTY",
    "COLUMNS",
    "CORRELATION",
    "COUSIN",
    "COVARIANCE",
    "CREATE",
    "CUBE",
    "CURRENT",
    "CURRENTCUBE",
    "CURRENTMEMBER",
    "DATAMEMBER",
    "DENSE",
    "DESCRIPTION",
    "DIMENSION",
    "DIMENSIONS",
    "DRILLDOWNLEVEL",
    "DROP",
    "DYNAMIC",
    "EMPTY",
    "END",
    "ERROR",
    "EXCEPT",
    "EXCLUDE",
    "EXCLUDEEMPTY",
    "EXISTING",
    "EXISTS",
    "EXTRACT",
    "FIRSTCHILD",
    "FIRSTSIBLING",
    "FOR",
    "FREEZE",
    "FROM",
    "GLOBAL",
    "GROUP",
    "GROUPING",
    "HEAD",
    "HIDDEN",
    "HIERARCHIZE",
    "HIERARCHY",
    "IIF",
    "INTERSECT",
    "IS",
    "ISANCESTOR",
    "ISEMPTY",
    "ITEM",
    "KEY",
    "KPI",
    "LAG",
    "LASTCHILD",
    "LEAD",
    "LEVEL",
    "LEVELS",
    "LINREGPOINT",
    "LOOKUPCUBE",
    "MEMBER",
    "MEMBERS",
    "MOVE",
    "MTD",
    "NAME",
    "NAMETOSET",
    "NEST",
    "NON",
    "NONEMPTY",
    "NONEMPTYCROSSJOIN",
    "NULL",
    "ON",
    "OPENINGPERIOD",
    "ORDINAL",
    "PAGES",
    "PARENT",
    "PASS",
    "PATH",
    "PATHCONTAINS",
    "PATHITEM",
    "PATHITEMREVERSE",
    "PATHLENGTH",
    "PERIODSTODATE",
    "POST",
    "PREDICT",
    "PREVMEMBER",
    "PROPERTIES",
    "PROPERTY",
    "QTD",
    "RANK",
    "RECURSIVE",
    "REFRESH",
    "RENAME",
    "ROLLUP",
    "ROOT",
    "ROWS",
    "SCOPE",
    "SECTIONS",
    "SELECT",
    "SELF",
    "SESSION",
    "SET",
    "SIBLINGS",
    "SKIP",
    "SOLVE_ORDER",
    "STDDEV",
    "STORAGE",
    "STRIPCALCULATEDMEMBERS",
    "STRTOMEMBER",
    "STRTOSET",
    "SUBSET",
    "TAIL",
    "TEXT",
    "THIS",
    "TO",
    "TOGGLEDRILLSTATE",
    "TOP",
    "TOPCOUNT",
    "TOPPERCENT",
    "TOPSUM",
    "TOTALS",
    "TUPLETOSTR",
    "TYPE",
    "UNIQUE",
    "UNIQUENAME",
    "UPDATE",
    "USE",
    "USERNAME",
    "VALIDMEASURE",
    "VARIANCE",
    "VISIBLE",
    "VISUAL",
    "WHERE",
    "WITH",
    "WTD",
    "XOR",
    "YTD",
];

/// A variable whose name Power BI doesn't accept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedName {
    pub name: String,
    /// Where it is declared.
    pub span: Span,
    /// A name close to it that Power BI accepts and the formula doesn't have.
    pub instead: String,
}

fn refused(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    let listed = |l: &[&str]| l.binary_search(&upper.as_str()).is_ok();
    // Letters outside a to z (æ, ü, å) and dots are refused wherever they are.
    !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || listed(RESERVED_VARS)
        || listed(ALSO_REFUSED)
}

/// `name` in the letters Power BI takes: `omsætning` is `omsaetning`, `a.b` is `a_b`.
fn plain(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        match c {
            _ if c.is_ascii_alphanumeric() => out.push(c),
            'æ' | 'ä' => out.push_str("ae"),
            'Æ' | 'Ä' => out.push_str("Ae"),
            'ø' | 'ö' | 'œ' => out.push_str("oe"),
            'Ø' | 'Ö' | 'Œ' => out.push_str("Oe"),
            'å' => out.push_str("aa"),
            'Å' => out.push_str("Aa"),
            'ü' => out.push_str("ue"),
            'Ü' => out.push_str("Ue"),
            'ß' => out.push_str("ss"),
            'à' | 'á' | 'â' | 'ã' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' => out.push('o'),
            'ù' | 'ú' | 'û' => out.push('u'),
            'ç' => out.push('c'),
            'ñ' => out.push('n'),
            _ => out.push('_'),
        }
    }
    // Nothing of it is left, as of a name in Arabic.
    if out.bytes().all(|b| b == b'_') {
        return "_var".into();
    }
    out
}

/// A name for the variable `name` that Power BI accepts and `taken` doesn't have.
fn instead(name: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let plain = plain(name);
    let fits = |n: &String| !refused(n) && !taken(n);
    if fits(&plain) {
        return plain;
    }
    let under = if plain.starts_with('_') {
        plain
    } else {
        format!("_{plain}")
    };
    if fits(&under) {
        return under;
    }
    (2..)
        .map(|n| format!("{under}{n}"))
        .find(fits)
        .expect("there is always another number")
}

/// The variables of `src` whose names Power BI doesn't accept, in order. It reads the
/// words alone, so it also answers for a formula with errors in it.
pub fn refused_names(src: &str) -> Vec<RefusedName> {
    let toks = lex(src);
    let mut out: Vec<RefusedName> = Vec::new();
    for w in toks.windows(2) {
        let (Tok::Ident(k), Tok::Ident(name)) = (&w[0].tok, &w[1].tok) else {
            continue;
        };
        if !k.eq_ignore_ascii_case("VAR") || !refused(name) {
            continue;
        }
        let taken = |n: &str| {
            let word = |t: &Tok| matches!(t, Tok::Ident(x) if x.eq_ignore_ascii_case(n));
            toks.iter().any(|t| word(&t.tok)) || out.iter().any(|r| r.instead == n)
        };
        let instead = instead(name, &taken);
        out.push(RefusedName {
            name: name.clone(),
            span: w[1].span,
            instead,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(src: &str) -> Vec<(String, String)> {
        let found = refused_names(src);
        for r in &found {
            assert_eq!(&src[r.span.start..r.span.end], r.name);
        }
        found.into_iter().map(|r| (r.name, r.instead)).collect()
    }

    fn one(src: &str) -> String {
        let found = of(src);
        assert_eq!(found.len(), 1, "{src}: {found:?}");
        found[0].1.clone()
    }

    #[test]
    fn names_power_bi_refuses_get_another() {
        assert!(ALSO_REFUSED.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(one("VAR top = 1 RETURN top"), "_top");
        assert_eq!(one("var Key = 1 return Key"), "_Key");
        // Refused by the parser as well.
        assert_eq!(one("VAR all = 1 RETURN all"), "_all");
        // Letters outside a to z, and dots.
        assert_eq!(one("VAR æ = 1 RETURN æ"), "ae");
        assert_eq!(one("VAR omsætning = 1 RETURN omsætning"), "omsaetning");
        assert_eq!(one("VAR a.b = 1 RETURN a.b"), "a_b");
        assert_eq!(one("VAR المبيعات = 1 RETURN المبيعات"), "_var");
        // Not a name the formula already has, nor one just suggested.
        assert_eq!(one("VAR _top = 1 VAR top = 2 RETURN _top + top"), "_top2");
        assert_eq!(
            of("VAR å = 1 VAR ä = 2 VAR aa = 3 RETURN å + ä + aa"),
            [("å".into(), "_aa".into()), ("ä".into(), "ae".into())]
        );
    }

    #[test]
    fn names_power_bi_accepts_are_left_alone() {
        for name in [
            "a", "a1", "_x", "__x", "today", "total", "index", "result", "upper", "product",
        ] {
            let src = format!("VAR {name} = 1 RETURN {name}");
            assert!(of(&src).is_empty(), "{name}");
            assert!(crate::parse(&src).diagnostics.is_empty(), "{name}");
        }
        assert!(of("SUM ( Key[top] ) + 'top'[key] // VAR top = 1").is_empty());
        assert!(of("").is_empty());
        // A formula that is broken elsewhere.
        assert_eq!(one("VAR top = ( RETURN"), "_top");
    }

    #[test]
    fn charted_computes_the_names_it_only_warns_about() {
        for name in ALSO_REFUSED {
            let src = format!("VAR {name} = 1 RETURN {name}");
            let p = crate::parse(&src);
            assert!(p.diagnostics.is_empty(), "{name}: {:?}", p.diagnostics);
        }
    }
}
