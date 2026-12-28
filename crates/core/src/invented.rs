//! Whether everything in the open project is rows charted made up, and nothing else: the
//! one case in which an agent may see pages and values without the user's switch ("Let the
//! agent see data").
//!
//! A path or a mark in the project proves nothing: both come with the project, and someone's
//! real rows can lie in `data/made-up` too. So the proof is the rows themselves. When charted
//! makes a table up it keeps a fingerprint of every row in the user's own settings (never in
//! the project), and [`check`] takes the fingerprint of what is loaded now, each time it is
//! asked. A table counts only when its rows are, to the last value, some that charted made on
//! this computer. Whatever else gets in, by whatever way (a refresh, another source, a step, a
//! merge, typed rows, an import, a planted cache), has other rows and is refused.
//!
//! It fails closed: what can't be checked is taken for real.

use std::path::Path;

use charted_dax::{BinaryOp, Expr, ExprKind};
use charted_engine::{Database, DbError, sql};
use charted_model::{ColumnKind, Model, Table};
use serde::{Deserialize, Serialize};

use crate::Session;

/// The fingerprints of the tables charted made up, in the user's settings.
const FILE: &str = "made-up.json";
/// The most of them kept; the oldest go first.
const KEPT: usize = 5_000;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Known {
    #[serde(default)]
    tables: Vec<String>,
}

fn known(state_dir: &Path) -> Known {
    (std::fs::read(state_dir.join(FILE)).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Keeps the fingerprints of tables just made up. When that fails, they count as real.
pub fn remember(state_dir: &Path, prints: &[String]) {
    // A project can be made up without the app's lock, beside an agent that adds tables: one
    // mustn't undo what the other keeps.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|p| p.into_inner());
    let mut k = known(state_dir);
    k.tables.retain(|p| !prints.contains(p));
    k.tables.extend(prints.iter().cloned());
    let over = k.tables.len().saturating_sub(KEPT);
    k.tables.drain(..over);
    if let Ok(bytes) = serde_json::to_vec(&k)
        && let Err(e) = crate::atomic::write(&state_dir.join(FILE), &bytes)
    {
        tracing::warn!("couldn't keep which rows are made up: {e}");
    }
}

/// A fingerprint of a loaded table: its columns' names and types, how many rows it has, and
/// every value of each, in any order of the rows. `skip` are columns that aren't its own.
pub fn fingerprint(db: &Database, table: &str, skip: &[String]) -> Result<String, DbError> {
    let mut columns = db.describe(&sql::ident(table))?;
    columns.retain(|c| !skip.contains(&c.name));
    columns.sort_by(|a, b| a.name.cmp(&b.name));
    let shape: String = (columns.iter())
        .map(|c| format!("{}:{}:{};", c.name.len(), c.name, c.duckdb_type))
        .collect();
    // Each value with its length before it, so that no two rows read alike.
    let cells: Vec<String> = (columns.iter())
        .map(|c| {
            let v = sql::ident(&c.name);
            // A moment is written as the time zone has it, which can differ.
            let text = if c.duckdb_type.to_ascii_uppercase().contains("TIME ZONE") {
                format!("epoch_us({v})::VARCHAR")
            } else {
                format!("{v}::VARCHAR")
            };
            format!("coalesce(strlen({text})::VARCHAR || ':' || {text}, '-')")
        })
        .collect();
    if cells.is_empty() {
        return Ok(String::new());
    }
    let print = db.query_text(&format!(
        "SELECT CASE WHEN count(*) = 0 THEN '' ELSE sha256({} || count(*)::VARCHAR || ':' || string_agg(h, '' ORDER BY h)) END \
         FROM (SELECT sha256({}) AS h FROM {})",
        sql::string(&shape),
        cells.join(" || "),
        sql::ident(table)
    ))?;
    Ok(print.unwrap_or_default())
}

/// Why the project isn't all made up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Not {
    /// It has no tables: there is nothing to see, and nothing known of what comes.
    Empty,
    /// These have rows that charted didn't make up, or can't tell that it did.
    Real(Vec<String>),
}

/// Whether all of the project's data is rows charted made up, going by the rows that are
/// loaded at this moment.
pub fn check(session: &Session, state_dir: &Path) -> Result<(), Not> {
    look(session, state_dir, false)
}

/// The same for the window, which asks after every change: a table's fingerprint is kept
/// until something is loaded.
pub(crate) fn shown(session: &Session, state_dir: &Path) -> bool {
    look(session, state_dir, true).is_ok()
}

fn look(session: &Session, state_dir: &Path, kept: bool) -> Result<(), Not> {
    let project = &session.project;
    let model = &project.model;
    if !model.tables.iter().any(holds_rows) {
        return Err(Not::Empty);
    }
    let known = known(state_dir);
    let mut real: Vec<String> = Vec::new();
    // A query that isn't loaded can be merged into one that is, or loaded with a click.
    for q in &project.queries {
        let sources = q.sources_read(&project.queries);
        if !sources.iter().all(|s| crate::madeup::is_made_up(s)) {
            real.push(q.name.clone());
        }
    }
    for t in &model.tables {
        let fine = if t.calculated.is_some() {
            is_worked_out(session, model, t)
        } else {
            !holds_rows(t) || is_known(session, t, &known, kept)
        };
        if !fine {
            real.push(t.name.clone());
        }
    }
    // Values that came with an import, which stand in for ones that were worked out.
    real.extend(project.manifest.stored.keys().cloned());
    real.sort();
    real.dedup();
    if real.is_empty() {
        Ok(())
    } else {
        Err(Not::Real(real))
    }
}

/// A calculation group has names and formulas, no rows.
fn holds_rows(t: &Table) -> bool {
    t.calculation_group.is_none()
}

fn is_known(session: &Session, t: &Table, known: &Known, kept: bool) -> bool {
    let project = &session.project;
    // The mark as well as the rows: a table with no query has rows from somewhere else.
    let marked = (project.queries.iter())
        .any(|q| q.table == t.source && !q.no_load && crate::madeup::is_made_up(&q.source));
    let worked_out: Vec<String> = (t.columns.iter())
        .filter(|c| matches!(c.kind, ColumnKind::Calculated { .. }))
        .map(|c| charted_compiler::calc_column_name(&c.id))
        .collect();
    if !marked || t.columns.iter().any(|c| session.calc_error(&c.id)) {
        return false;
    }
    let mut prints = session.prints.lock().unwrap_or_else(|p| p.into_inner());
    let print = match prints.get(&t.source).filter(|_| kept) {
        Some(p) => p.clone(),
        None => fingerprint(session.database(), &t.source, &worked_out).unwrap_or_default(),
    };
    prints.insert(t.source.clone(), print.clone());
    !print.is_empty() && known.tables.contains(&print)
}

/// Whether a calculated table is only worked out from the others (which are checked
/// themselves), not typed into its formula. Agents are sent formulas with or without the
/// switch, so a formula can't hide anything from them: this keeps to "no typed rows".
fn is_worked_out(session: &Session, model: &Model, t: &Table) -> bool {
    let Some(c) = &t.calculated else { return false };
    if session.calc_error(&t.id) || t.columns.iter().any(|c| session.calc_error(&c.id)) {
        return false;
    }
    if crate::fieldparams::items(model, t).is_some() {
        return true;
    }
    let parsed = charted_dax::parse_for(model, &c.expression, None);
    parsed.diagnostics.is_empty() && !types_rows(&parsed.expr)
}

/// Whether a formula writes rows out: DATATABLE, ROW, or a list in braces other than the
/// one IN looks in.
fn types_rows(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::List(_) | ExprKind::Error => true,
        ExprKind::Call { name, args } => {
            ["DATATABLE", "ROW"]
                .iter()
                .any(|n| name.eq_ignore_ascii_case(n))
                || args.iter().any(types_rows)
        }
        ExprKind::Tuple(items) => items.iter().any(types_rows),
        ExprKind::Unary { expr, .. } => types_rows(expr),
        ExprKind::Binary {
            op: BinaryOp::In,
            left,
            right,
        } => {
            types_rows(left)
                || match &right.kind {
                    ExprKind::List(items) => items.iter().any(types_rows),
                    _ => types_rows(right),
                }
        }
        ExprKind::Binary { left, right, .. } => types_rows(left) || types_rows(right),
        ExprKind::Var { value, body, .. } => types_rows(value) || types_rows(body),
        ExprKind::Number(_)
        | ExprKind::Whole(_)
        | ExprKind::Text(_)
        | ExprKind::Bool(_)
        | ExprKind::Ref { .. }
        | ExprKind::Variation { .. }
        | ExprKind::Table(_)
        | ExprKind::Omitted => false,
    }
}
