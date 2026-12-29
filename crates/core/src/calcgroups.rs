//! Calculation groups: a visual whose query picks calculation items (with the group's
//! column on an axis, or a slicer or filter leaving one item) shows its measures with
//! those items applied.
//!
//! Each measure the visual shows becomes a measure of its own, applying the item
//! picked in the current filter context:
//! `SWITCH ( SELECTEDVALUE ( 'Time'[Name] ), "YTD", CALCULATE ( 'Sales'[Total], … ), …,
//! 'Sales'[Total] )`, so rows where no single item is picked (totals, subtotals) show
//! the measure itself. With several groups the higher precedence applies outermost.
//! Items apply to the measures a visual shows, not to the measures those use.

use charted_compiler::visual::{QueryFilter, VisualQuery};
use charted_dax::calcitem::{self, Selected};
use charted_dax::lexer::{Tok, lex};
use charted_model::{CalculationItem, ColumnKind, FieldRef, FilterKind, Id, Measure, Model, Table};

/// Which of a calculation group's columns `column` is: its item names (`Value1`) or
/// their places (`Value2`).
fn role_of(table: &Table, column: &Id) -> Option<usize> {
    match &table.column(column)?.kind {
        ColumnKind::Data { source_column } if source_column == "Value1" => Some(1),
        ColumnKind::Data { source_column } if source_column == "Value2" => Some(2),
        _ => None,
    }
}

/// The items `filters` leave of `table`'s group, or `None` when nothing filters it.
fn picked<'a>(
    table: &Table,
    items: &'a [CalculationItem],
    filters: &[QueryFilter],
) -> Option<Vec<(usize, &'a CalculationItem)>> {
    let mut filtered = false;
    let mut keep: Vec<(usize, &CalculationItem)> = items.iter().enumerate().collect();
    for f in filters {
        let FieldRef::Column { table: t, column } = &f.field.field else {
            continue;
        };
        if *t != table.id {
            continue;
        }
        let Some(which) = role_of(table, column) else {
            continue;
        };
        let FilterKind::Basic { values, exclude } = &f.filter else {
            continue;
        };
        filtered = true;
        keep.retain(|(i, it)| {
            let v = if which == 1 {
                it.name.clone()
            } else {
                i.to_string()
            };
            values.iter().any(|x| x.as_deref() == Some(v.as_str())) != *exclude
        });
    }
    filtered.then_some(keep)
}

/// The longest expression an item is written out to. Items that each use the one before twice
/// double it every time: thirty of them would fill the memory.
const LONGEST: usize = 100_000;

/// An item's expression applied to `selected`, with what it says of the group's other items
/// (`CALCULATE ( SELECTEDMEASURE (), 'Time'[Name] = "PY" )`) worked out. None when it uses
/// the group's column in a way charted doesn't follow, or items go round in a circle.
fn written_out(
    table: &str,
    column: &str,
    all: &[CalculationItem],
    item: &CalculationItem,
    selected: &Selected,
    depth: usize,
) -> Option<String> {
    let mut other = |name: &str| {
        let it = all.iter().find(|i| i.name.eq_ignore_ascii_case(name))?;
        (depth < all.len()).then_some(())?;
        written_out(table, column, all, it, selected, depth + 1)
    };
    let src = calcitem::sideways(&item.expression, table, column, &mut other)?;
    let out = calcitem::apply(&src, selected);
    (out.len() <= LONGEST).then_some(out)
}

/// What is worth saying of a model's calculation groups when it is imported: the items
/// that can't be worked out, and those whose own format is seen only when they are picked
/// alone. By the group's and the item's name.
pub fn limits(model: &Model) -> (Vec<String>, Vec<String>) {
    let (mut unread, mut formats) = (Vec::new(), Vec::new());
    for t in &model.tables {
        let Some(g) = &t.calculation_group else {
            continue;
        };
        let column = t.columns.iter().find(|c| role_of(t, &c.id) == Some(1));
        let column = column.map_or("", |c| c.name.as_str());
        let selected = Selected {
            reference: "1",
            name: "",
            format_string: None,
        };
        for it in &g.items {
            let name = format!("{}[{}]", t.name, it.name);
            if written_out(&t.name, column, &g.items, it, &selected, 0).is_none() {
                unread.push(name.clone());
            }
            if it.format_string.is_some() {
                formats.push(name);
            }
        }
    }
    (unread, formats)
}

/// A group that applies to the query: its column (to read the item picked) and the
/// items it may pick.
struct Active<'a> {
    table: &'a str,
    name: &'a str,
    all: &'a [CalculationItem],
    column: String,
    precedence: i32,
    items: Vec<(usize, &'a CalculationItem)>,
}

fn active<'a>(model: &'a Model, q: &VisualQuery) -> Vec<Active<'a>> {
    let mut out = Vec::new();
    for t in &model.tables {
        let Some(g) = &t.calculation_group else {
            continue;
        };
        let Some(name) = t.columns.iter().find(|c| role_of(t, &c.id) == Some(1)) else {
            continue;
        };
        let on_axis = q.groups.iter().any(|p| {
            matches!(&p.field, FieldRef::Column { table, column } if *table == t.id && role_of(t, column).is_some())
        });
        // On an axis, each row picks its item; otherwise a filter must pick one.
        let items = match picked(t, &g.items, &q.filters) {
            Some(items) if on_axis || items.len() == 1 => items,
            None if on_axis => g.items.iter().enumerate().collect(),
            _ => continue,
        };
        if items.is_empty() {
            continue;
        }
        out.push(Active {
            table: &t.name,
            name: &name.name,
            all: &g.items,
            column: format!("{}[{}]", quote_table(&t.name), quote_name(&name.name)),
            precedence: g.precedence,
            items,
        });
    }
    out.sort_by_key(|a| a.precedence);
    out
}

fn quote_table(name: &str) -> String {
    format!("'{}'", name.replace('\'', "''"))
}

fn quote_name(name: &str) -> String {
    name.replace(']', "]]")
}

/// A format string expression's value when it is a constant (`"0.0%"`).
fn constant_text(src: &str) -> Option<String> {
    match lex(src).as_slice() {
        [t, e] if matches!(e.tok, Tok::Eof) => match &t.tok {
            Tok::Text(s) => Some(s.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// The query with its measures replaced by ones applying the calculation items picked,
/// and the model those measures are added to; `None` when no group applies.
pub fn apply(model: &Model, q: &mut VisualQuery) -> Option<Model> {
    let groups = active(model, q);
    if groups.is_empty() {
        return None;
    }
    let mut out = model.clone();
    let mut changed = false;
    for p in &mut q.values {
        let FieldRef::Measure { table, measure } = &p.field else {
            continue;
        };
        let Some((t, m)) = model
            .table(table)
            .and_then(|t| Some((t, t.measures.iter().find(|m| m.id == *measure)?)))
        else {
            continue;
        };
        let mut expression = format!("{}[{}]", quote_table(&t.name), quote_name(&m.name));
        let mut format_string = m.format_string.clone();
        for g in &groups {
            let selected = Selected {
                reference: &format!("( {expression} )"),
                name: &m.name,
                format_string: format_string.as_deref(),
            };
            let branches: Vec<String> = g
                .items
                .iter()
                .map(|(_, it)| {
                    let own = written_out(g.table, g.name, g.all, it, &selected, 0);
                    let own = own.unwrap_or_else(|| {
                        let why = format!(
                            "charted can't work out the calculation item {}: it uses the other items in a way charted doesn't follow, or too often",
                            it.name
                        );
                        format!("ERROR ( {} )", calcitem::text(&why))
                    });
                    format!("{}, {own}", calcitem::text(&it.name))
                })
                .collect();
            // One item picked for the whole visual: its format string, when a constant.
            if let [(_, it)] = g.items.as_slice()
                && let Some(f) = &it.format_string
                && let Some(f) = constant_text(&calcitem::apply(f, &selected))
            {
                format_string = Some(f);
            }
            expression = format!(
                "SWITCH ( SELECTEDVALUE ( {} ), {}, {expression} )",
                g.column,
                branches.join(", ")
            );
        }
        let id = format!("__calcgroup_{}", m.id);
        let home = out.table_mut(table).expect("found above");
        if !home.measures.iter().any(|x| x.id == id) {
            home.measures.push(Measure {
                id: id.clone(),
                name: id.clone(),
                expression,
                format_string,
                hidden: true,
                ..m.clone()
            });
        }
        p.field = FieldRef::Measure {
            table: table.clone(),
            measure: id,
        };
        changed = true;
    }
    changed.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each item uses the one before twice, so written out they double: the twentieth would
    /// be a million times the first.
    #[test]
    fn items_that_double_each_other_are_refused_not_written_out() {
        let selected = Selected {
            reference: "[Total]",
            name: "",
            format_string: None,
        };
        let items: Vec<CalculationItem> = (0..40)
            .map(|i| CalculationItem {
                name: format!("I{i}"),
                expression: match i {
                    0 => "SELECTEDMEASURE()".into(),
                    _ => {
                        let one = format!(
                            "CALCULATE(SELECTEDMEASURE(), 'Time'[Name] = \"I{}\")",
                            i - 1
                        );
                        format!("{one} + {one}")
                    }
                },
                format_string: None,
                description: None,
            })
            .collect();
        let out = |i: usize| written_out("Time", "Name", &items, &items[i], &selected, 0);
        assert_eq!(out(5).unwrap().matches("[Total]").count(), 32);
        assert_eq!(out(39), None);
    }
}
