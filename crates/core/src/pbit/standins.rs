//! Made-up rows in the place of real ones, for a template of any model: the tables' names,
//! types and relationships go to the same generator as *Start from a schema*
//! ([`crate::madeup`]). None of the project's rows are read for it, so none can come along.
//! Only two things of the project's are looked at besides the model's shape: the values its
//! filters and formulas name already (they are in the file anyway), so that a page about
//! "Bikes" finds some, and the last day of a calendar nothing is made up for.

use charted_dax::lexer::{Tok, lex};
use charted_engine::Database;
use charted_model::*;
use charted_samplegen::calendar::days_from_civil;
use charted_schema::{Schema, SchemaColumn, SchemaRelationship, SchemaTable, rows};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::physical;
use crate::session::CoreError;

/// Values a column is given besides the ones named, so that it isn't about these alone.
const VARIETY: usize = 4;
/// Longest name the generator takes.
const NAME: usize = 100;

/// Values the report and the formulas name, by table and column.
pub(super) type Named = BTreeMap<(Id, Id), BTreeSet<String>>;

/// The shape of `filled` as the generator takes it, with the calendars they lead to; the
/// tables are in the order of `filled`, then of `calendars`.
fn schema(model: &Model, filled: &[&Table], calendars: &[&Table]) -> (Schema, Vec<Vec<usize>>) {
    let mut named = named_values(model);
    // A key's value has to be among those of the table it leads to.
    for r in &model.relationships {
        let from = (r.from_table.clone(), r.from_column.clone());
        if let Some(values) = named.get(&from).cloned() {
            let to = (r.to_table.clone(), r.to_column.clone());
            named.entry(to).or_default().extend(values);
        }
    }
    let mut out = Schema::default();
    let mut kept: Vec<Vec<usize>> = Vec::new();
    let mut taken = HashSet::new();
    for t in filled.iter().chain(calendars) {
        let mut names = HashSet::new();
        let mut at = Vec::new();
        let mut columns = Vec::new();
        for (i, c) in t.columns.iter().enumerate() {
            if physical(c).is_none() || c.data_type == DataType::Unknown {
                continue;
            }
            let known = named.get(&(t.id.clone(), c.id.clone()));
            let known = known.filter(|_| c.data_type == DataType::String);
            let mut values: Vec<String> = known.into_iter().flatten().cloned().collect();
            if !values.is_empty() {
                let more = VARIETY.saturating_sub(values.len());
                values.extend((0..more).map(|n| format!("{} {}", c.name, n + 2)));
            }
            at.push(i);
            columns.push(SchemaColumn {
                name: free(&c.name, "Column", &mut names),
                data_type: c.data_type,
                sql_type: String::new(),
                guessed: false,
                unique: c.is_key,
                required: c.is_key,
                values,
                range: None,
            });
        }
        // The generator knows a calendar by its name, and gives it every day.
        let calendar = t.is_date_table || calendars.iter().any(|c| c.id == t.id);
        let dated = columns.iter().any(|c| c.data_type.is_temporal());
        let name = match calendar && dated {
            true => (["Date", "Calendar", "Calendar Date", "Date Calendar"].iter())
                .find(|n| taken.insert(n.to_lowercase()))
                .map_or_else(|| free(&t.name, "Table", &mut taken), |n| (*n).into()),
            false => free(&t.name, "Table", &mut taken),
        };
        kept.push(at);
        out.tables.push(SchemaTable {
            name,
            columns,
            ..Default::default()
        });
    }
    let end = |table: &str, column: &str| {
        let mut all = filled.iter().chain(calendars);
        let i = all.position(|t| t.id == table)?;
        let t: &Table = filled.iter().chain(calendars).nth(i)?;
        let k = (kept[i].iter()).position(|c| t.columns[*c].id == column)?;
        let made = &out.tables[i];
        Some((
            made.name.clone(),
            made.columns[k].name.clone(),
            made.columns[k].data_type,
        ))
    };
    let mut relationships: Vec<SchemaRelationship> = Vec::new();
    for r in &model.relationships {
        let ends = (
            end(&r.from_table, &r.from_column),
            end(&r.to_table, &r.to_column),
        );
        let (Some(from), Some(to)) = ends else {
            continue;
        };
        let known = (relationships.iter()).any(|x| {
            (&x.from_table, &x.from_column, &x.to_table, &x.to_column)
                == (&from.0, &from.1, &to.0, &to.1)
        });
        // Values of different types never match; the generator doesn't take them either.
        if from.0 != to.0 && from.2 == to.2 && !known {
            relationships.push(SchemaRelationship {
                from_table: from.0,
                from_column: from.1,
                to_table: to.0,
                to_column: to.1,
                guessed: false,
                active: r.active,
            });
        }
    }
    out.relationships = relationships;
    (out, kept)
}

/// A name the generator takes that no other has.
fn free(name: &str, or: &str, taken: &mut HashSet<String>) -> String {
    let clean: String = (name.chars().filter(|c| !c.is_control()))
        .take(NAME - 5)
        .collect();
    let clean = match clean.trim() {
        "" => or,
        c => c,
    };
    let mut out = clean.to_string();
    let mut k = 2;
    while !taken.insert(out.to_lowercase()) {
        out = format!("{clean} {k}");
        k += 1;
    }
    out
}

/// Whether made-up rows can take the place of these tables' own, or why not.
pub(super) fn fits(model: &Model, filled: &[&Table]) -> Result<(), String> {
    let (mut s, _) = schema(model, filled, &[]);
    s.tables.retain(|t| !t.columns.is_empty());
    s.check()
}

/// A database of its own with made-up rows for `filled`, under the names the project's has.
/// `ends` are the calendars whose rows aren't made up, with their last days since 1970.
pub(super) fn make(
    model: &Model,
    filled: &[&Table],
    ends: &[(&Table, i64)],
    cancelled: super::Cancelled,
) -> Result<Database, CoreError> {
    let calendars: Vec<&Table> = ends.iter().map(|(t, _)| *t).collect();
    let (s, columns) = schema(model, filled, &calendars);
    let empty: Vec<usize> = (s.tables.iter().enumerate())
        .filter(|(_, t)| t.columns.is_empty())
        .map(|(i, _)| i)
        .collect();
    let mut whole = s.clone();
    whole.tables.retain(|t| !t.columns.is_empty());
    whole.check().map_err(CoreError::Invalid)?;
    // Everything happens before the calendar ends, and in the years the report asks about.
    let end = (ends.iter().map(|(_, d)| d + 1))
        .chain(asked_year(model).map(|y| days_from_civil(y, 12, 31)))
        .min();
    let mut made = crate::madeup::rows(&whole, end).into_iter();
    super::stop(cancelled)?;
    let named = named_values(model);
    let db = Database::open(None, &Default::default())?;
    for (i, t) in filled.iter().enumerate() {
        let rows = match empty.contains(&i) {
            true => rows::Rows {
                count: 0,
                columns: vec![],
            },
            false => made.next().unwrap_or(rows::Rows {
                count: 0,
                columns: vec![],
            }),
        };
        // A column without a type is there too, and blank.
        let mut all = rows::Rows {
            count: rows.count,
            columns: vec![],
        };
        let mut given = rows.columns.into_iter();
        let mut names = Vec::new();
        for (k, c) in t.columns.iter().enumerate() {
            let Some(name) = physical(c) else { continue };
            names.push((name, c.data_type));
            let mut cells = match columns[i].contains(&k) {
                true => given.next().unwrap_or_default(),
                false => vec![rows::Cell::Null; rows.count],
            };
            if let Some(numbers) = numbers(model, &named, t, c) {
                // The numbers named, and then one of the column's own.
                let ours = numbers.iter().cycle().zip(&mut cells).enumerate();
                for (n, (number, cell)) in ours {
                    if n % (numbers.len() + 1) < numbers.len() {
                        *cell = number.clone();
                    }
                }
            }
            all.columns.push(cells);
        }
        super::stop(cancelled)?;
        crate::madeup::fill(&db, &t.source, names.into_iter(), &all)?;
    }
    Ok(db)
}

/// The latest year that a filter or a formula names for a date or a calendar's year.
fn asked_year(model: &Model) -> Option<i32> {
    let years = named_values(model)
        .into_iter()
        .flat_map(|((t, c), values)| {
            let table = model.table(&t);
            let column = table.and_then(|t| t.column(&c));
            let dated = column.is_some_and(|c| {
                c.data_type.is_temporal()
                    || c.name.to_lowercase().contains("year")
                    || table.is_some_and(|t| t.is_date_table)
            });
            let values = if dated { values } else { Default::default() };
            values.into_iter().filter_map(|v| {
                // `2024`, `2024-05-01`, `2024-05`; an end of "before 2025-01-01" too.
                let year: i32 = v.get(..4)?.parse().ok()?;
                let rest = v[4..].chars().next();
                ((1950..2100).contains(&year) && rest.is_none_or(|c| c == '-')).then_some(year)
            })
        });
    years.max()
}

/// The numbers named for a column that is no key: a flag, a level, a year.
fn numbers(model: &Model, named: &Named, t: &Table, c: &Column) -> Option<Vec<rows::Cell>> {
    let related = (model.relationships.iter()).any(|r| {
        (&r.from_table, &r.from_column) == (&t.id, &c.id)
            || (&r.to_table, &r.to_column) == (&t.id, &c.id)
    });
    if related || c.is_key || t.is_date_table {
        return None;
    }
    let values = named.get(&(t.id.clone(), c.id.clone()))?;
    let values: Vec<rows::Cell> = (values.iter())
        .filter_map(|v| match c.data_type {
            DataType::Int64 => v.parse().ok().map(rows::Cell::Int),
            DataType::Double | DataType::Decimal => v.parse().ok().map(rows::Cell::Num),
            _ => None,
        })
        .collect();
    (!values.is_empty()).then_some(values)
}

/// The values the report's filters, slicers, bookmarks and drills name, and with them those
/// of the formulas.
pub(super) fn named_values(model: &Model) -> Named {
    let mut out = chosen_values(model);
    let tables = &model.tables;
    for t in tables {
        let texts = (t.measures.iter().map(|m| m.expression.as_str()))
            .chain(t.calculated.iter().map(|c| c.expression.as_str()))
            .chain(t.columns.iter().filter_map(|c| match &c.kind {
                ColumnKind::Calculated { expression, .. } => Some(expression.as_str()),
                ColumnKind::Data { .. } => None,
            }));
        for text in texts {
            compared(model, t, text, &mut out);
        }
    }
    out
}

/// Values that were picked on the pages: they go into a template whatever its rows are.
pub(super) fn chosen_values(model: &Model) -> Named {
    let mut out = Named::new();
    let mut add = |field: &FieldRef, value: &str| {
        if let FieldRef::Column { table, column } = field
            && !value.is_empty()
        {
            let at = (table.clone(), column.clone());
            out.entry(at).or_default().insert(value.into());
        }
    };
    let mut filter = |field: &FieldRef, kind: &FilterKind| match kind {
        FilterKind::Basic { values, .. } => {
            values.iter().flatten().for_each(|v| add(field, v));
        }
        FilterKind::Advanced { conditions, .. } => {
            let both = conditions.iter().flat_map(|c| [&c.value, &c.value2]);
            both.flatten().for_each(|v| add(field, v));
        }
        _ => {}
    };
    let report = &model.report;
    let slicer = |v: &Visual| v.roles.values().flatten().next().map(|p| p.field.clone());
    let bookmarks = &report.bookmarks;
    let all = (report.filters.iter())
        .chain(report.pages.iter().flat_map(|p| &p.settings.filters))
        .chain(
            report
                .pages
                .iter()
                .flat_map(|p| &p.visuals)
                .flat_map(|v| &v.filters),
        )
        .chain(
            bookmarks
                .iter()
                .flat_map(|b| b.report_filters.iter().chain(&b.page_filters)),
        )
        .chain(
            bookmarks
                .iter()
                .flat_map(|b| b.visuals.values())
                .flat_map(|v| &v.filters),
        );
    for f in all {
        filter(&f.field.field, &f.filter);
    }
    for v in report.pages.iter().flat_map(|p| &p.visuals) {
        let states = bookmarks.iter().filter_map(|b| b.visuals.get(&v.id));
        if let Some(field) = slicer(v) {
            let chosen = states.clone().map(|s| &s.selection).chain([&v.selection]);
            chosen.flatten().for_each(|k| filter(&field, k));
        }
        let drills = states.map(|s| &s.drill).chain([&v.drill]);
        let into: Vec<&Vec<Option<String>>> = (drills.flatten())
            .filter_map(|d| match d {
                DrillStep::Into { keys } => Some(keys),
                _ => None,
            })
            .collect();
        let levels = drill_role(&v.visual_type).and_then(|r| v.roles.get(r));
        for keys in into {
            for (level, key) in levels.into_iter().flatten().zip(keys) {
                if let (FieldRef::Column { .. }, Some(key)) = (&level.field, key) {
                    let one = FilterKind::Basic {
                        values: vec![Some(key.clone())],
                        exclude: false,
                    };
                    filter(&level.field, &one);
                }
            }
        }
        // A colour of its own for one series or point, by its value.
        let colored = v.objects.get("pointColors").and_then(Value::as_object);
        if let Some(colored) = colored {
            let by = ["series", "legend", "category"].iter();
            let by = by.filter_map(|r| v.roles.get(*r)).flatten().next();
            if let Some(p) = by {
                // Those of a measure are by its id, without the sign.
                let values = colored.keys().filter_map(|k| k.strip_prefix('='));
                let values = values.map(|k| Some(k.to_string())).collect();
                filter(
                    &p.field,
                    &FilterKind::Basic {
                        values,
                        exclude: false,
                    },
                );
            }
        }
    }
    out
}

/// Texts and whole numbers that a formula of `home` compares a column with: `Product[Kind] = "Bikes"`, the
/// other way round, and `IN { … }`.
fn compared(model: &Model, home: &Table, dax: &str, out: &mut Named) {
    let tokens = lex(dax);
    let tok = |i: usize| tokens.get(i).map(|t| &t.tok);
    for i in 0..tokens.len() {
        let Some(Tok::Bracket(column)) = tok(i) else {
            continue;
        };
        let before = i.checked_sub(1).and_then(tok);
        let table = match before {
            Some(Tok::Ident(t) | Tok::Quoted(t)) => model.table_by_name(t),
            _ => Some(home),
        };
        let Some((t, c)) = table.and_then(|t| Some((t, t.column_by_name(column)?))) else {
            continue;
        };
        let mut values: Vec<String> = Vec::new();
        let value = |t: Option<&Tok>| match t {
            Some(Tok::Text(v)) => Some(v.clone()),
            Some(Tok::Whole(n)) => Some(n.to_string()),
            _ => None,
        };
        // `SELECTEDVALUE ( Product[Kind] ) = "Bikes"` too.
        let next = i + 1 + usize::from(tok(i + 1) == Some(&Tok::RParen));
        match (tok(next), tok(next + 1)) {
            (Some(Tok::Eq | Tok::EqEq), v) => values.extend(value(v)),
            (Some(Tok::Ident(word)), Some(Tok::LBrace)) if word.eq_ignore_ascii_case("in") => {
                let list = (next + 2..).map(tok);
                let list = list.take_while(|t| value(*t).is_some() || *t == Some(&Tok::Comma));
                values.extend(list.filter_map(value));
            }
            _ => {}
        }
        let start = i - usize::from(matches!(before, Some(Tok::Ident(_) | Tok::Quoted(_))));
        if let Some(Tok::Eq | Tok::EqEq) = start.checked_sub(1).and_then(tok) {
            values.extend(value(start.checked_sub(2).and_then(tok)));
        }
        let values = values.into_iter().filter(|v| !v.is_empty());
        out.entry((t.id.clone(), c.id.clone()))
            .or_default()
            .extend(values);
    }
    out.retain(|_, v| !v.is_empty());
}
