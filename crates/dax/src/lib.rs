//! DAX for charted: a lexer, an error-tolerant parser and a binder that resolves names
//! against the model. Free of I/O so it also builds for WebAssembly (the editor's
//! language service).

pub mod bind;
pub mod calcitem;
pub mod catalog;
pub mod format;
pub mod ide;
pub mod lexer;
pub mod library;
pub mod parser;
pub mod ties;
mod variation;
pub mod varnames;
pub mod vars;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use bind::{
    AggFunc, Anchor, Bound, DateOp, FilterArg, InfoFunc, Period, ScalarFunc, TableExpr, bind,
    bind_in,
};
pub use format::{FormatValue, Formatter};
pub use library::{ArgKind, LibFn, Returns};
pub use parser::{BinaryOp, Expr, ExprKind, Parsed, UnaryOp, parse};
pub use variation::parse_for;
pub use varnames::{RefusedName, refused_names};

/// A byte range in the formula text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn to(self, other: Span) -> Span {
        Span {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Diagnostic {
    pub message: String,
    pub span: Span,
    /// A second location the message refers to, such as an unclosed parenthesis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub related: Option<Span>,
}

impl Diagnostic {
    pub fn error(span: Span, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            span,
            related: None,
        }
    }
}

/// Parses and binds a formula, returning every problem found.
pub fn check(model: &charted_model::Model, src: &str) -> (Option<Bound>, Vec<Diagnostic>) {
    check_in(model, src, None)
}

/// Parses and binds a table expression (a calculated table).
pub fn check_table(
    model: &charted_model::Model,
    src: &str,
) -> (Option<TableExpr>, Vec<Diagnostic>) {
    let parsed = parse_for(model, src, None);
    if !parsed.diagnostics.is_empty() {
        return (None, parsed.diagnostics);
    }
    bind::bind_table(model, &parsed.expr)
}

/// Parses and binds a calculation item's expression.
pub fn check_item(model: &charted_model::Model, src: &str) -> Vec<Diagnostic> {
    let parsed = parse_for(model, src, None);
    if !parsed.diagnostics.is_empty() {
        return parsed.diagnostics;
    }
    bind::bind_item(model, &parsed.expr).1
}

/// Parses and binds a measure of the table `home`: a column written without its table, as
/// in `SUM ( [Amount] )`, is one of that table's.
pub fn check_measure(
    model: &charted_model::Model,
    src: &str,
    home: Option<&str>,
) -> (Option<Bound>, Vec<Diagnostic>) {
    let parsed = parse_for(model, src, home);
    if !parsed.diagnostics.is_empty() {
        return (None, parsed.diagnostics);
    }
    bind::bind_measure(model, &parsed.expr, home)
}

/// Parses and binds a measure the model has.
pub fn check_model_measure(
    model: &charted_model::Model,
    m: &charted_model::Measure,
) -> (Option<Bound>, Vec<Diagnostic>) {
    check_measure(model, &m.expression, home_of(model, &m.id))
}

/// The table a measure belongs to.
pub fn home_of<'a>(model: &'a charted_model::Model, measure: &str) -> Option<&'a str> {
    let holds = |t: &&charted_model::Table| t.measures.iter().any(|m| m.id == measure);
    model.tables.iter().find(holds).map(|t| t.id.as_str())
}

/// Parses and binds a formula evaluated per row of `row_table` (a calculated column).
pub fn check_in(
    model: &charted_model::Model,
    src: &str,
    row_table: Option<&str>,
) -> (Option<Bound>, Vec<Diagnostic>) {
    let parsed = parse_for(model, src, row_table);
    if !parsed.diagnostics.is_empty() {
        return (None, parsed.diagnostics);
    }
    bind_in(model, &parsed.expr, row_table)
}
