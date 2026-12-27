//! What only the data says of how charted draws a visual: how many small charts there are,
//! and how large its numbers. An export runs without it too (a project without its rows), and
//! leaves these to Power BI then.
//!
//! Settings that follow from the data go stale when the data changes, so an export says as few
//! as it can: never a value, only what reads right for numbers of any size, and only where
//! Power BI's own choice differs from charted's.
use super::format::{Objects, set};
use super::*;

/// What charted shows in a visual, by its data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    /// How many small charts its *Small multiples* field makes.
    pub panels: Option<usize>,
    /// How many rows a table has.
    pub rows: Option<usize>,
    /// The largest number of each field, whatever its sign, by role.
    pub largest: BTreeMap<String, Vec<f64>>,
    /// The highest stack of a stacked chart.
    pub stack: Option<f64>,
}

/// The same for the visuals of a report, by their ids.
pub type Seen = BTreeMap<Id, Shown>;

/// From where charted shortens a number (`withUnits` in `common.ts`).
const SHORT: f64 = 1e4;

/// The unit charted gives a number, and Power BI another: on a chart it goes over to
/// millions at a tenth of one ("$0.3M"), and so on. Cards don't.
fn unit(n: f64) -> Option<&'static str> {
    match n {
        n if (1e5..1e6).contains(&n) => Some("K"),
        n if (1e8..1e9).contains(&n) => Some("M"),
        // Power BI has trillions, charted not.
        n if n >= 1e11 => Some("B"),
        _ => None,
    }
}

/// The decimals of a shortened number, "$620.3K". Power BI has none, or two. charted has two
/// under ten ("$6.23M"), which would be wrong again when the number grows; one is right for any.
const DECIMALS: &str = "1";

/// Unit and decimals for the labels of one field.
fn label(n: f64) -> (Option<&'static str>, Option<&'static str>) {
    match n {
        n if n >= SHORT => (unit(n), Some(DECIMALS)),
        // Whole here, "8.5K" there.
        n if n >= 1e3 => (Some("none"), None),
        _ => (None, None),
    }
}

/// How many columns and rows small charts are in: as many columns as set and not more than
/// there are charts, and rows for all of them (`Cartesian.tsx`). Power BI has six at the most.
pub(super) fn grid(panels: usize, columns: f64) -> (usize, usize) {
    let columns = (columns.max(1.0) as usize).clamp(1, panels.clamp(1, 6));
    (columns, panels.div_ceil(columns).clamp(1, 6))
}

/// Says the units and decimals charted shows where they were left on automatic.
pub(super) fn numbers(ty: &str, out: &mut Objects, shown: &Shown) {
    let get = |out: &Objects, o: &str, p: &str| out.get(o).and_then(|x| x.get(p)).cloned();
    let auto = |out: &Objects, o: &str| get(out, o, "displayUnits") == Some(json!("auto"));
    let on = |out: &Objects, o: &str| get(out, o, "show") == Some(json!(true));
    let say = |out: &mut Objects, o: &str, units: Option<&str>, places: Option<&str>| {
        if let Some(u) = units {
            set(out, (o, "displayUnits"), json!(u));
        }
        let own = get(out, o, "decimals");
        let own = own.is_some_and(|d| !matches!(d.as_str(), Some("")));
        if let Some(p) = places.filter(|_| !own) {
            set(out, (o, "decimals"), json!(p));
        }
    };
    let of = |role: &str| shown.largest.get(role).map_or(&[][..], Vec::as_slice);
    let most = |role: &str| of(role).iter().copied().fold(0.0, f64::max);
    // The axis of a chart ends a little above its largest number.
    let axis = |n: f64| {
        unit(if n < 1e5 || (1e6..1e8).contains(&n) {
            n * 1.25
        } else {
            n
        })
    };
    if ty == "card" {
        // Power BI's own unit is charted's there, and follows the data.
        let n = most("values");
        if n >= SHORT && auto(out, "callout") {
            say(out, "callout", None, Some(DECIMALS));
        }
        return;
    }
    if ty.starts_with("hundredPercent") {
        return;
    }
    let labels = of("values").iter().chain(of("lineValues"));
    let labels: Vec<_> = labels.map(|n| label(*n)).collect();
    // One setting for all fields: said when it is right for each.
    if let Some(first) = labels.first()
        && labels.iter().all(|l| l == first)
        && on(out, "dataLabels")
        && auto(out, "dataLabels")
    {
        say(out, "dataLabels", first.0, first.1);
    }
    let axes = match ty {
        "scatterChart" => vec![("categoryAxis", most("x")), ("valueAxis", most("y"))],
        _ => {
            let (bars, lines) = (
                shown.stack.unwrap_or(0.0).max(most("values")),
                most("lineValues"),
            );
            match on(out, "secondaryAxis") {
                true => vec![("valueAxis", bars), ("secondaryAxis", lines)],
                false => vec![("valueAxis", bars.max(lines))],
            }
        }
    };
    for (o, n) in axes {
        if auto(out, o) {
            say(out, o, axis(n), None);
        }
    }
}

/// Whether charted ranks a chart by its values when no order is chosen, as
/// `visualq::report_visual_query` does. Power BI ranks bars so and pies not.
pub(super) fn ranked<'a>(model: &Model, v: &'a Visual) -> Option<&'a Projection> {
    let ranks = matches!(
        v.visual_type.as_str(),
        "columnChart"
            | "barChart"
            | "stackedColumnChart"
            | "stackedBarChart"
            | "hundredPercentStackedColumnChart"
            | "hundredPercentStackedBarChart"
            | "lineClusteredColumnComboChart"
            | "lineStackedColumnComboChart"
            | "funnel"
            | "treemap"
            | "pieChart"
            | "donutChart"
    );
    if !ranks || v.sort.is_some() || !drawn::made_here(&v.id) {
        return None;
    }
    let role = drill_role(&v.visual_type)?;
    let levels = v.roles.get(role)?;
    let start = match levels.len() {
        n if n > 1 => v.drill_levels(n).0,
        _ => 0,
    };
    let FieldRef::Column { table, column } = &levels.get(start)?.field else {
        return None;
    };
    let c = model.table(table)?.column(column)?;
    // An axis with an order of its own keeps it.
    let natural = c.sort_by.is_some() || c.data_type.is_numeric() || c.data_type.is_temporal();
    v.roles.get("values")?.first().filter(|_| !natural)
}
