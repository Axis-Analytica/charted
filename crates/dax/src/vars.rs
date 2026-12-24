//! The variables of a formula, each with a formula of its own that gives its value: what
//! *Show SQL* evaluates to show the value of every VAR.
//!
//! `VAR a = … VAR b = … RETURN …` gives, for `b`, `VAR a = … VAR b = … RETURN b`, which by
//! DAX's own rules has the value `b` has in the formula. That holds where the variable is
//! computed in the formula's own filter context: under other variables, operators and
//! functions such as IF. A variable inside CALCULATE or an iterator (SUMX, FILTER…) is
//! computed in another context, or once per row, and has no single value to show.

use crate::lexer::{Tok, lex};
use crate::library::LibFn;
use crate::parser::{Expr, ExprKind, parse};

#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    /// Its definition, as written.
    pub definition: String,
    /// The variables in scope and this one, without the RETURN: a formula that ends with
    /// `RETURN name` gives its value.
    pub scope: String,
    /// The function that computes it in another context than the formula's, if any.
    pub inside: Option<String>,
}

/// Functions whose arguments are computed in the context of the call, besides the
/// library's (`LibFn`). A function that isn't known to is taken to change it.
const TRANSPARENT: &[&str] = &[
    "IF",
    "SWITCH",
    "IFERROR",
    "ISERROR",
    "DIVIDE",
    "COALESCE",
    "AND",
    "OR",
    "NOT",
    "ISBLANK",
    "FORMAT",
    "MIN",
    "MAX",
    "CONCATENATE",
    "LEFT",
    "RIGHT",
    "MID",
    "LEN",
    "UPPER",
    "LOWER",
    "TRIM",
    "SUBSTITUTE",
    "ABS",
    "ROUND",
    "ROUNDUP",
    "ROUNDDOWN",
    "INT",
    "MOD",
    "POWER",
    "SQRT",
    "DATE",
    "YEAR",
    "MONTH",
    "DAY",
    "DATEDIFF",
    "EDATE",
    "EOMONTH",
    "WEEKDAY",
    "ERROR",
];

/// Every variable of `src`, in the order written (empty when it doesn't parse).
pub fn variables(src: &str) -> Vec<Variable> {
    let parsed = parse(src);
    let mut out = Vec::new();
    if parsed.diagnostics.is_empty() {
        walk(src, &parsed.expr, "", None, &mut out);
    }
    out
}

fn walk(src: &str, e: &Expr, scope: &str, inside: Option<&str>, out: &mut Vec<Variable>) {
    match &e.kind {
        ExprKind::Var {
            name,
            name_span,
            value,
            body,
        } => {
            walk(src, value, scope, inside, out);
            let definition = definition(src, name_span.end, value.span.end);
            let scope = format!("{scope}VAR {name} = {definition}\n");
            out.push(Variable {
                name: name.clone(),
                definition: definition.to_string(),
                scope: scope.clone(),
                inside: inside.map(str::to_string),
            });
            walk(src, body, &scope, inside, out);
        }
        ExprKind::Call { name, args } => {
            let plain = LibFn::by_name(name).is_some()
                || TRANSPARENT.iter().any(|f| f.eq_ignore_ascii_case(name));
            let upper = name.to_ascii_uppercase();
            let inside = inside.or((!plain).then_some(upper.as_str()));
            for a in args {
                walk(src, a, scope, inside, out);
            }
        }
        ExprKind::Unary { expr, .. } => walk(src, expr, scope, inside, out),
        ExprKind::Binary { left, right, .. } => {
            walk(src, left, scope, inside, out);
            walk(src, right, scope, inside, out);
        }
        ExprKind::List(items) | ExprKind::Tuple(items) => {
            for a in items {
                walk(src, a, scope, inside, out);
            }
        }
        _ => {}
    }
}

/// The text of a value after `VAR name`, which ends at `name_end`. The parser's span of a
/// value leaves out brackets around it, so `end` moves past the ones still open there.
fn definition(src: &str, name_end: usize, end: usize) -> &str {
    let mut from = None;
    let mut open = 0i32;
    let mut to = end;
    for t in lex(src).iter().filter(|t| t.span.start >= name_end) {
        if from.is_none() {
            // The "=".
            from = Some(t.span.end);
            continue;
        }
        if t.span.start >= end && (open <= 0 || t.tok != Tok::RParen) {
            break;
        }
        match t.tok {
            Tok::LParen => open += 1,
            Tok::RParen => open -= 1,
            _ => {}
        }
        to = to.max(t.span.end);
    }
    src[from.unwrap_or(name_end)..to].trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(src: &str) -> Vec<(String, String, Option<String>)> {
        variables(src)
            .into_iter()
            .map(|v| (v.name, v.definition, v.inside))
            .collect()
    }

    #[test]
    fn a_variable_keeps_the_ones_before_it_in_scope() {
        let v = variables(
            "VAR a = ( 1 + 2 ) * ( 3 ) // three\nVAR b = ((a + 1))\nRETURN IF ( b > 1, VAR c = b RETURN c * 2, a )",
        );
        let names: Vec<&str> = v.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
        assert_eq!(v[0].definition, "( 1 + 2 ) * ( 3 )");
        assert_eq!(v[1].definition, "((a + 1))");
        assert_eq!(
            v[2].scope,
            "VAR a = ( 1 + 2 ) * ( 3 )\nVAR b = ((a + 1))\nVAR c = b\n"
        );
        assert!(v.iter().all(|v| v.inside.is_none()));
        // Each one parses as a formula of its own.
        for v in &v {
            let p = parse(&format!("{}RETURN {}", v.scope, v.name));
            assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        }
    }

    #[test]
    fn a_variable_in_another_context_names_the_function() {
        assert_eq!(
            found(
                "VAR t = VAR x = 1 RETURN x + 1 RETURN t + SUMX ( Sales, VAR q = Sales[Qty] RETURN IF ( q > 1, VAR z = q RETURN z ) )"
            ),
            [
                ("x".into(), "1".into(), None),
                ("t".into(), "VAR x = 1 RETURN x + 1".into(), None),
                ("q".into(), "Sales[Qty]".into(), Some("SUMX".into())),
                ("z".into(), "q".into(), Some("SUMX".into())),
            ]
        );
        assert!(variables("VAR a = RETURN").is_empty());
    }
}
