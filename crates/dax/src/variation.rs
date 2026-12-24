//! `Table[Date].[Month]`: a column of the automatic date table behind a date column,
//! which Power BI calls a variation of it. The parser reads the notation; here each one
//! becomes the reference to the hidden table's column that it stands for, so binding and
//! evaluating know nothing of it.

use crate::parser::{Expr, ExprKind, Parsed, parse};
use crate::{Diagnostic, Span};
use charted_model::{Model, Table};

/// Parses a formula of `model`. `home` is the table a column written without one belongs
/// to: that of the row, or the measure's own.
pub fn parse_for(model: &Model, src: &str, home: Option<&str>) -> Parsed {
    let mut p = parse(src);
    let home = home.and_then(|h| model.table(h));
    resolve(model, home, &mut p.expr, &mut p.diagnostics);
    p
}

fn resolve(model: &Model, home: Option<&Table>, e: &mut Expr, diags: &mut Vec<Diagnostic>) {
    match &mut e.kind {
        ExprKind::Variation {
            table,
            column,
            part,
        } => match find(model, home, table.as_deref(), column, part) {
            Ok((table, name)) => {
                e.kind = ExprKind::Ref {
                    table: Some(table),
                    name,
                }
            }
            Err(why) => {
                let span: Span = e.span;
                diags.push(Diagnostic::error(span, why));
                e.kind = ExprKind::Error;
            }
        },
        ExprKind::Call { args, .. } | ExprKind::List(args) | ExprKind::Tuple(args) => {
            for a in args {
                resolve(model, home, a, diags);
            }
        }
        ExprKind::Unary { expr, .. } => resolve(model, home, expr, diags),
        ExprKind::Binary { left, right, .. } => {
            resolve(model, home, left, diags);
            resolve(model, home, right, diags);
        }
        ExprKind::Var { value, body, .. } => {
            resolve(model, home, value, diags);
            resolve(model, home, body, diags);
        }
        _ => {}
    }
}

/// The hidden table and column (by name) of `table[column].[part]`.
fn find(
    model: &Model,
    home: Option<&Table>,
    table: Option<&str>,
    column: &str,
    part: &str,
) -> Result<(String, String), String> {
    let t = match table {
        Some(n) => model
            .table_by_name(n)
            .ok_or_else(|| format!("there's no table named '{n}'"))?,
        None => home
            .filter(|t| t.column_by_name(column).is_some())
            .ok_or(format!(
                "name the table of [{column}], as in Sales[{column}].[{part}]"
            ))?,
    };
    let c = t
        .column_by_name(column)
        .ok_or_else(|| format!("table '{}' has no column named [{column}]", t.name))?;
    let (dates, _) = model.auto_date_table(&c.id).ok_or_else(|| {
        format!(
            "'{}'[{}] has no date hierarchy; use a column of the date table instead of .[{part}]",
            t.name, c.name
        )
    })?;
    let p = dates.column_by_name(part).ok_or_else(|| {
        let has: Vec<String> = dates
            .columns
            .iter()
            .map(|c| format!("[{}]", c.name))
            .collect();
        format!(
            "the date hierarchy of '{}'[{}] has no [{part}]; it has {}",
            t.name,
            c.name,
            has.join(", ")
        )
    })?;
    Ok((dates.name.clone(), p.name.clone()))
}
