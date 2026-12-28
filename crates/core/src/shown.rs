//! What a report's data says of how charted draws it, for an export to Power BI: how many
//! small charts, how many rows, and how large the numbers. Power BI chooses rows for the one and units for
//! the other in its own way (`charted_tmdl::pbir`'s `seen.rs` says what is done with it).

use charted_engine::Database;
use charted_model::{Model, Visual};
use charted_tmdl::pbir::{Seen, Shown};
use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::session::Session;
use crate::visualq::{Schema, VisualSqlOptions, report_visual_sql};

/// Longest for one visual, and for the report. What isn't known by then is left to Power BI.
const ONE: Duration = Duration::from_secs(5);
const ALL: Duration = Duration::from_secs(30);

/// Looks at every visual whose drawing depends on its data. One whose query fails is left out.
pub fn seen(session: &Session) -> Seen {
    let model = &session.project.model;
    seen_in(model, session.schema(), session.database(), &|| false)
}

/// [`seen`], for a job that works on its own copy and can be cancelled.
pub(crate) fn seen_in(
    model: &Model,
    schema: &Schema,
    db: &Database,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Seen {
    let start = Instant::now();
    let out = Mutex::new(Seen::new());
    // Whether the answer came in time; a query that fails has none to wait for.
    let look = |(v, sql): &(&Visual, String)| {
        let left = ALL.saturating_sub(start.elapsed());
        if left.is_zero() || cancelled() {
            return false;
        }
        let rows = match db.json_rows_within(sql, ONE.min(left), cancelled) {
            Ok(Some(rows)) => rows,
            Ok(None) => return false,
            Err(_) => return true,
        };
        let row = (rows.first()).and_then(|r| serde_json::from_str::<Value>(r).ok());
        if let Some(row) = row {
            let mut out = out.lock().unwrap_or_else(|p| p.into_inner());
            out.insert(v.id.clone(), read(v, &row));
        }
        true
    };
    let visuals: Vec<(&Visual, String)> = (model.report.pages.iter())
        .flat_map(|p| &p.visuals)
        .filter_map(|v| Some((v, sql(model, schema, v)?)))
        .collect();
    // Several at a time; most of the work is planning, which DuckDB does on one thread.
    let late = Mutex::new(Vec::new());
    let _ = crate::atomic::each(&visuals, |v| {
        if !look(v) {
            late.lock().unwrap_or_else(|p| p.into_inner()).push(v);
        }
        Ok::<(), ()>(())
    });
    // One that was slowed down by the others gets its time alone.
    for v in late.into_inner().unwrap_or_else(|p| p.into_inner()) {
        look(v);
    }
    out.into_inner().unwrap_or_else(|p| p.into_inner())
}

/// The roles whose numbers are drawn with units.
const NUMBERS: &[&str] = &["values", "lineValues", "x", "y"];

fn fields(v: &Visual) -> impl Iterator<Item = (&'static str, usize)> + '_ {
    let of = |r: &str| v.roles.get(r).map_or(0, Vec::len);
    (NUMBERS.iter()).flat_map(move |r| (0..of(r)).map(move |i| (*r, i)))
}

/// One row about a visual: `panels`, `stack`, and `role:index` for each number, or a table's
/// `rows`.
fn sql(model: &Model, schema: &Schema, v: &Visual) -> Option<String> {
    if v.visual_type == "table" {
        let data = report_visual_sql(model, schema, &v.id, &VisualSqlOptions::default()).ok()?;
        return Some(format!("SELECT count(*) AS rows FROM ({data}) AS d"));
    }
    let chart = v.visual_type.ends_with("Chart");
    if !(chart || v.visual_type == "card") || fields(v).next().is_none() {
        return None;
    }
    let ident = charted_engine::sql::ident;
    let data = report_visual_sql(model, schema, &v.id, &VisualSqlOptions::default()).ok()?;
    // Text isn't a number, and what can't be one is no reason to know nothing.
    let number = |name: &str| format!("TRY_CAST({} AS DOUBLE)", ident(name));
    let mut picks: Vec<String> = fields(v)
        .map(|(r, i)| format!("{r}:{i}"))
        .map(|n| format!("max(abs({})) AS {}", number(&n), ident(&n)))
        .collect();
    let has = |r: &str| v.roles.get(r).is_some_and(|ps| !ps.is_empty());
    if has("smallMultiples") {
        let key = ident("key:smallMultiples:0");
        picks.push(format!(
            "(SELECT count(*) FROM (SELECT DISTINCT {key} FROM d)) AS panels"
        ));
    }
    if v.visual_type.to_lowercase().starts_with("stacked") || v.visual_type.contains("Stacked") {
        // Each stack is a category's, in its small chart; what is below zero has its own.
        let mut by: Vec<String> = (shown_levels(v))
            .map(|i| format!("key:category:{i}"))
            .collect();
        by.extend(has("smallMultiples").then(|| "key:smallMultiples:0".to_string()));
        let by: Vec<String> = by.iter().map(|k| ident(k)).collect();
        let values = (0..v.roles.get("values").map_or(0, Vec::len)).map(|i| {
            let n = number(&format!("values:{i}"));
            (
                format!("coalesce(greatest({n}, 0), 0)"),
                format!("coalesce(greatest(-{n}, 0), 0)"),
            )
        });
        let (up, down): (Vec<_>, Vec<_>) = values.unzip();
        if !up.is_empty() {
            let group = match by.is_empty() {
                true => String::new(),
                false => format!(" GROUP BY {}", by.join(", ")),
            };
            picks.push(format!(
                "(SELECT max(s) FROM (SELECT greatest(sum({}), sum({})) AS s FROM d{group})) AS stack",
                up.join(" + "),
                down.join(" + ")
            ));
        }
    }
    Some(format!(
        "WITH d AS ({data}) SELECT {} FROM d",
        picks.join(", ")
    ))
}

/// The levels of the category that are drawn.
fn shown_levels(v: &Visual) -> std::ops::Range<usize> {
    match v.roles.get("category").map_or(0, Vec::len) {
        n @ (0 | 1) => 0..n,
        n => {
            let (start, depth, _) = v.drill_levels(n);
            start..depth + 1
        }
    }
}

fn read(v: &Visual, row: &Value) -> Shown {
    let number = |name: &str| row.get(name)?.as_f64().filter(|n| n.is_finite());
    let mut out = Shown {
        panels: number("panels").map(|n| n as usize).filter(|n| *n > 0),
        stack: number("stack"),
        rows: number("rows").map(|n| n as usize),
        ..Default::default()
    };
    for (role, i) in fields(v) {
        let n = number(&format!("{role}:{i}")).unwrap_or(0.0);
        out.largest.entry(role.into()).or_default().push(n);
    }
    out
}
