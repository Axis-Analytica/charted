//! Reading the project: the model and report described, visual types, DAX checks, and
//! numbers (visuals' aggregates always; rows and values only with data access).

use charted_compiler::visual::{OrderTarget, VisualQuery};
use charted_core::visualq;
use charted_model::{ColumnKind, FieldRef, Model, Projection};
use serde_json::{Value, json};
use std::fmt::Write;

use super::{Cx, Done, Fail, Res, ToolDef, fail, opt_str, schema, str_arg, str_list};
use crate::catalog;
use crate::names::{self, format_projection, quote_name, quote_table};
use crate::pictures;

pub fn defs() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "describe_model",
            description: "The semantic model: tables (rows), columns (type, format, hidden, calculated expression), measures (DAX, format), hierarchies, relationships, roles, calculation groups and field parameters. Call it first. Pass table to see one table only.".into(),
            input_schema: schema(
                json!({ "table": { "type": "string", "description": "Only this table" } }),
                &[],
            ),
        },
        ToolDef {
            name: "describe_report",
            description: "The report: its pages (name, size, visual count), theme, bookmarks and report filters. With page (name or id): that page's visuals with ids, types, titles, positions, fields, filters and formatting.".into(),
            input_schema: schema(json!({ "page": { "type": "string" } }), &[]),
        },
        ToolDef {
            name: "list_visual_types",
            description: "Visual types you can add, with their roles (where fields go: grouping roles take columns, value roles take measures or aggregated columns), sizes and, for one type, its formatting properties.".into(),
            input_schema: schema(
                json!({ "type": { "type": "string", "description": "One type, with its format properties" } }),
                &[],
            ),
        },
        ToolDef {
            name: "check_dax",
            description: "Checks a DAX expression without saving it. kind: measure (default), column (needs table), table, role_filter (needs table), calc_item.".into(),
            input_schema: schema(
                json!({
                    "expression": { "type": "string" },
                    "kind": { "type": "string", "enum": ["measure", "column", "table", "role_filter", "calc_item"] },
                    "table": { "type": "string" }
                }),
                &["expression"],
            ),
        },
        ToolDef {
            name: "query_visual",
            description: "The numbers a visual shows (by id or title), as rows named after its fields, to check your work. For a picture (a measure of data category ImageUrl) it says whether it draws, and if not, why. Without data access only visuals that aggregate (a measure or SUM/COUNT…) answer, up to 50 rows.".into(),
            input_schema: schema(
                json!({ "visual": { "type": "string" }, "limit": { "type": "integer", "minimum": 1, "maximum": 100 } }),
                &["visual"],
            ),
        },
        ToolDef {
            name: "query_fields",
            description: "Aggregates without making a visual: values (measures or SUM('T'[C]) …) by group_by columns. Without data access at least one value is needed and up to 50 rows come back.".into(),
            input_schema: schema(
                json!({
                    "group_by": { "type": "array", "items": { "type": "string" } },
                    "values": { "type": "array", "items": { "type": "string" } },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                }),
                &[],
            ),
        },
        ToolDef {
            name: "sample_rows",
            description: "Distinct combinations of a table's columns (all, or those named), up to 50. Needs data access.".into(),
            input_schema: schema(
                json!({ "table": { "type": "string" }, "columns": { "type": "array", "items": { "type": "string" } }, "limit": { "type": "integer", "minimum": 1, "maximum": 50 } }),
                &["table"],
            ),
        },
        ToolDef {
            name: "distinct_values",
            description: "A column's values (for filters and slicers), optionally those containing search, up to 100. Needs data access.".into(),
            input_schema: schema(
                json!({ "field": { "type": "string" }, "search": { "type": "string" }, "limit": { "type": "integer", "minimum": 1, "maximum": 100 } }),
                &["field"],
            ),
        },
    ]
}

pub fn call(cx: &Cx, name: &str, args: &Value) -> Option<Res<Done>> {
    Some(match name {
        "describe_model" => {
            cx.with_model(|m, s| Done::read(describe_model(m, s, opt_str(args, "table"))?))
        }
        "describe_report" => {
            cx.with_model(|m, _| Done::read(describe_report(m, opt_str(args, "page"))?))
        }
        "list_visual_types" => list_visual_types(cx, opt_str(args, "type")),
        "check_dax" => cx.with_model(|m, s| check_dax(m, s, args)),
        "query_visual" => query_visual(cx, args),
        "query_fields" => query_fields(cx, args),
        "sample_rows" => sample_rows(cx, args),
        "distinct_values" => distinct_values(cx, args),
        _ => return None,
    })
}

fn kind_text(c: &charted_model::Column) -> String {
    let mut s = format!("{:?}", c.data_type).to_lowercase();
    if let Some(f) = &c.format_string {
        let _ = write!(s, " fmt \"{f}\"");
    }
    if c.hidden {
        s.push_str(" hidden");
    }
    if c.is_key {
        s.push_str(" key");
    }
    s
}

pub fn describe_model(
    m: &Model,
    s: &charted_core::session::Session,
    only: Option<&str>,
) -> Res<String> {
    let mut out = String::new();
    let made_up = charted_core::madeup::tables(m, &s.project.queries);
    if !made_up.is_empty() {
        out.push_str("The rows of tables marked \"made-up rows\" are invented; their numbers say nothing about the real data.\n");
    }
    let tables: Vec<_> = match only {
        Some(t) => vec![names::find_table(m, t)?],
        None => m.tables.iter().collect(),
    };
    for t in tables {
        // Named in short: a line for each date column, and how its parts are written.
        if let (None, Some((ot, oc))) = (only, m.auto_date_owner(&t.id)) {
            let dax = format!("{}{}", quote_table(&ot.name), quote_name(&oc.name));
            let parts: Vec<String> = (t.columns.iter()).map(|c| quote_name(&c.name)).collect();
            let _ = writeln!(
                out,
                "{} hidden, the automatic dates of {dax}. In visuals its columns are fields; in DAX they are {dax}.[…]\n  columns: {}",
                quote_table(&t.name),
                parts.join(" | ")
            );
            continue;
        }
        let rows = if s.database().table_exists(&t.source).unwrap_or(false) {
            s.database()
                .query_u64(&format!(
                    "SELECT count(*) FROM {}",
                    charted_engine::sql::ident(&t.source)
                ))
                .unwrap_or(0)
        } else {
            0
        };
        let mut head = format!("{} ({rows} rows)", quote_table(&t.name));
        if made_up.iter().any(|x| x.table == t.id) {
            head.push_str(" made-up rows");
        }
        if t.hidden {
            head.push_str(" hidden");
        }
        if t.is_date_table {
            head.push_str(" date table");
        }
        if let Some(g) = &t.calculation_group {
            let items = g
                .items
                .iter()
                .map(|i| format!("\"{}\" = {}", i.name, i.expression))
                .collect::<Vec<_>>()
                .join("; ");
            let _ = write!(
                head,
                " calculation group (precedence {}): {items}",
                g.precedence
            );
        } else if let Some(c) = &t.calculated {
            if charted_core::fieldparams::items(m, t).is_some() {
                head.push_str(" field parameter");
            }
            let _ = write!(head, " calculated = {}", c.expression.replace('\n', " "));
        }
        let _ = writeln!(out, "{head}");
        if let Some(d) = &t.description {
            let _ = writeln!(out, "  description: {d}");
        }
        let cols: Vec<String> = t
            .columns
            .iter()
            .map(|c| {
                let mut s = format!("{} {}", quote_name(&c.name), kind_text(c));
                if let ColumnKind::Calculated { expression, .. } = &c.kind {
                    let _ = write!(s, " = {}", expression.replace('\n', " "));
                }
                if let Some(by) = c.sort_by.as_ref().and_then(|id| t.column(id)) {
                    let _ = write!(s, " sorted by {}", quote_name(&by.name));
                }
                s
            })
            .collect();
        if !cols.is_empty() {
            let _ = writeln!(out, "  columns: {}", cols.join(" | "));
        }
        for me in &t.measures {
            let mut s = format!(
                "  measure {} = {}",
                quote_name(&me.name),
                me.expression.replace('\n', " ")
            );
            if let Some(f) = &me.format_string {
                let _ = write!(s, "  fmt \"{f}\"");
            }
            if me.hidden {
                s.push_str(" hidden");
            }
            if let Some(f) = &me.display_folder {
                let _ = write!(s, " folder {f}");
            }
            let _ = writeln!(out, "{s}");
        }
        for h in &t.hierarchies {
            let levels = h
                .levels
                .iter()
                .map(|l| quote_name(t.column(&l.column).map_or(&l.name, |c| &c.name)))
                .collect::<Vec<_>>()
                .join(" > ");
            let _ = writeln!(out, "  hierarchy {} = {levels}", quote_name(&h.name));
        }
    }
    if only.is_none() {
        for r in &m.relationships {
            let field = |t: &str, c: &str| {
                names::format_field(
                    m,
                    &FieldRef::Column {
                        table: t.into(),
                        column: c.into(),
                    },
                )
            };
            let card = |c: charted_model::Cardinality| {
                if c == charted_model::Cardinality::One {
                    "1"
                } else {
                    "*"
                }
            };
            let _ = writeln!(
                out,
                "relationship {} {}→{} {}{}{}",
                field(&r.from_table, &r.from_column),
                card(r.from_cardinality),
                card(r.to_cardinality),
                field(&r.to_table, &r.to_column),
                if r.cross_filter == charted_model::CrossFilter::Both {
                    " both directions"
                } else {
                    ""
                },
                if r.active { "" } else { " inactive" }
            );
        }
        for r in &m.roles {
            let filters = r
                .filters
                .iter()
                .map(|f| {
                    format!(
                        "{}: {}",
                        m.table(&f.table).map_or(f.table.as_str(), |t| &t.name),
                        f.expression
                    )
                })
                .collect::<Vec<_>>()
                .join("; ");
            let _ = writeln!(out, "role \"{}\": {filters}", r.name);
        }
    }
    Ok(out)
}

fn projections(m: &Model, ps: &[Projection]) -> String {
    ps.iter()
        .map(|p| format_projection(m, p))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A filter in words, for the step the user sees ("top 20 by [Total Sales]").
pub fn describe_filter(m: &Model, k: &charted_model::FilterKind) -> String {
    use charted_model::FilterKind as K;
    let lower = |d: &dyn std::fmt::Debug| format!("{d:?}").to_lowercase();
    match k {
        K::All => "all".into(),
        K::Basic { values, exclude } => {
            let mut v: Vec<String> = values
                .iter()
                .take(5)
                .map(|x| x.clone().unwrap_or_else(|| "(Blank)".into()))
                .collect();
            if values.len() > 5 {
                v.push("…".into());
            }
            format!("{} {}", if *exclude { "isn't" } else { "is" }, v.join(", "))
        }
        K::Advanced { conditions, or } => conditions
            .iter()
            .map(|c| {
                [Some(lower(&c.op)), c.value.clone(), c.value2.clone()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join(if *or { " or " } else { " and " }),
        K::TopN {
            count, bottom, by, ..
        } => {
            format!(
                "{} {count} by {}",
                if *bottom { "bottom" } else { "top" },
                format_projection(m, by)
            )
        }
        K::RelativeDate {
            period,
            count,
            unit,
            ..
        } => format!("{} {count} {}", lower(period), lower(unit)),
    }
}

fn filter_text(m: &Model, f: &charted_model::ReportFilter) -> String {
    format!(
        "{} {}",
        format_projection(m, &f.field),
        serde_json::to_string(&f.filter).unwrap_or_default()
    )
}

pub fn describe_report(m: &Model, page: Option<&str>) -> Res<String> {
    let r = &m.report;
    let mut out = String::new();
    let Some(key) = page else {
        for (i, p) in r.pages.iter().enumerate() {
            let s = &p.settings;
            let _ = writeln!(
                out,
                "{i}. \"{}\" id {} {}×{}, {} visuals{}{}",
                s.name,
                p.id,
                s.width,
                s.height,
                p.visuals.len(),
                if s.hidden { ", hidden" } else { "" },
                if s.tooltip { ", tooltip page" } else { "" }
            );
        }
        let _ = writeln!(
            out,
            "theme: {}",
            r.theme
                .as_ref()
                .map_or("follows the app's theme", |t| t.name.as_str())
        );
        for f in &r.filters {
            let _ = writeln!(out, "report filter: {}", filter_text(m, f));
        }
        for b in &r.bookmarks {
            let _ = writeln!(out, "bookmark \"{}\" (page {})", b.name, b.page);
        }
        return Ok(out);
    };
    let p = names::find_page(m, key)?;
    let s = &p.settings;
    let _ = writeln!(
        out,
        "page \"{}\" id {} {}×{}",
        s.name, p.id, s.width, s.height
    );
    for f in &s.filters {
        let _ = writeln!(out, "page filter: {}", filter_text(m, f));
    }
    for v in &p.visuals {
        let pos = &v.position;
        let _ = writeln!(
            out,
            "- {} \"{}\" id {} at x{} y{} w{} h{} layer {}{}",
            v.visual_type,
            visualq::visual_title(m, v),
            v.id,
            pos.x,
            pos.y,
            pos.width,
            pos.height,
            pos.z,
            if v.hidden { " hidden" } else { "" }
        );
        for (role, ps) in &v.roles {
            if !ps.is_empty() {
                let _ = writeln!(out, "    {role}: {}", projections(m, ps));
            }
        }
        for f in &v.filters {
            let _ = writeln!(out, "    filter: {}", filter_text(m, f));
        }
        if let Some(sort) = &v.sort {
            let _ = writeln!(
                out,
                "    sort: {} {} {}",
                sort.role,
                sort.index,
                if sort.descending {
                    "descending"
                } else {
                    "ascending"
                }
            );
        }
        if !v.objects.is_empty() {
            let _ = writeln!(
                out,
                "    format: {}",
                without_pictures(&Value::Object(v.objects.clone()))
            );
        }
    }
    Ok(out)
}

/// Settings without the pictures in them: one is the user's own, says nothing as text, and
/// can be megabytes long.
fn without_pictures(v: &Value) -> Value {
    match v {
        Value::String(s)
            if s.trim_start()
                .get(..5)
                .is_some_and(|x| x.eq_ignore_ascii_case("data:")) =>
        {
            "(a picture)".into()
        }
        Value::Array(a) => a.iter().map(without_pictures).collect(),
        Value::Object(o) => o
            .iter()
            .map(|(k, v)| (k.clone(), without_pictures(v)))
            .collect::<serde_json::Map<_, _>>()
            .into(),
        v => v.clone(),
    }
}

/// The fonts charted ships with (ui/src/design/fonts.ts).
pub const BUNDLED_FONTS: &str = "Inter, Roboto, Open Sans, Lato, Montserrat, Poppins, Source Sans 3, Noto Sans, Nunito, IBM Plex Sans, Oswald, Merriweather, Lora, Playfair Display, Roboto Mono";

fn list_visual_types(cx: &Cx, ty: Option<&str>) -> Res<Done> {
    if let Some(t) = ty {
        let Some(v) = catalog::visual(t) else {
            return fail(format!(
                "there's no visual type {t}; types: {}",
                catalog::types()
            ));
        };
        return Done::read(v.describe(true));
    }
    let mut out = catalog::catalog()
        .visuals
        .iter()
        .map(|v| v.describe(false))
        .collect::<Vec<_>>()
        .join("\n");
    let themes = catalog::catalog()
        .themes
        .iter()
        .filter_map(|t| t.get("name").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(", ");
    let _ = write!(
        out,
        "\nbuilt-in themes (set_theme builtin): {themes}; \"app\" follows charted's own theme (set_app_theme changes that one)"
    );
    let mut yours: Vec<String> = cx
        .lock()
        .state()
        .map(|s| s.fonts.into_iter().map(|f| f.family).collect())
        .unwrap_or_default();
    yours.dedup();
    let _ = write!(
        out,
        "\nfonts (fontFamily, set_theme fonts): {BUNDLED_FONTS}{}; Power BI names like Segoe UI, Arial, Helvetica or Georgia also work (a similar bundled font shows where they aren't installed)",
        if yours.is_empty() {
            String::new()
        } else {
            format!("; the user's own: {}", yours.join(", "))
        }
    );
    Done::read(out)
}

fn check_dax(m: &Model, s: &charted_core::session::Session, args: &Value) -> Res<Done> {
    let src = str_arg(args, "expression")?;
    let kind = opt_str(args, "kind").unwrap_or("measure");
    let table = || -> Res<&charted_model::Table> {
        names::find_table(m, str_arg(args, "table")?).map_err(Fail::from)
    };
    let ds = match kind {
        "measure" => visualq::check_dax(m, s.schema(), src, None).diagnostics,
        "column" => charted_dax::check_in(m, src, Some(&table()?.id)).1,
        "table" => charted_dax::check_table(m, src).1,
        "role_filter" => charted_core::roles::check_filter(m, &table()?.id, src),
        "calc_item" => charted_dax::check_item(m, src),
        k => {
            return fail(format!(
                "kind {k} isn't one of measure, column, table, role_filter, calc_item"
            ));
        }
    };
    Done::read(super::diagnostics(src, &ds).unwrap_or_else(|| {
        let mut out = "OK: no problems.".to_string();
        for v in charted_dax::refused_names(src) {
            out.push_str(&format!(
                " Power BI doesn't accept a variable named {}; use {}.",
                v.name, v.instead
            ));
        }
        out
    }))
}

fn limit(args: &Value, data: bool) -> u64 {
    let max = if data { 100 } else { 50 };
    args.get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(max)
        .clamp(1, max)
}

/// Rows as compact JSON lines, or a note when there are none.
fn rows_text(rows: Vec<String>, limit: u64) -> String {
    if rows.is_empty() {
        return "(no rows)".into();
    }
    let n = rows.len();
    let mut out = rows.join("\n");
    if n as u64 >= limit {
        let _ = write!(out, "\n(first {limit} rows)");
    }
    out
}

/// Functions that put any number of values in one text.
const JOINING: &[&str] = &["CONCATENATEX", "PATH", "TOCSV", "TOJSON"];

/// Whether a formula joins values into one text, itself or through a measure, a calculated
/// column or a calculated table it uses. `seen` holds the formulas looked at.
fn joins(m: &Model, src: &str, seen: &mut std::collections::HashSet<String>) -> bool {
    use charted_dax::{Expr, ExprKind};
    if !seen.insert(src.to_string()) {
        return false;
    }
    fn look(m: &Model, e: &Expr, seen: &mut std::collections::HashSet<String>) -> bool {
        let mut each = |list: &[Expr]| list.iter().any(|e| look(m, e, seen));
        match &e.kind {
            ExprKind::Call { name, args } => {
                JOINING.iter().any(|j| j.eq_ignore_ascii_case(name)) || each(args)
            }
            ExprKind::List(items) | ExprKind::Tuple(items) => each(items),
            ExprKind::Unary { expr, .. } => look(m, expr, seen),
            ExprKind::Binary { left, right, .. } => look(m, left, seen) || look(m, right, seen),
            ExprKind::Var { value, body, .. } => look(m, value, seen) || look(m, body, seen),
            // By name alone, whatever its table: one too many is asked for data access,
            // none too few.
            ExprKind::Ref { table, name } => {
                let measures = m.tables.iter().flat_map(|t| &t.measures);
                let mut uses: Vec<&str> = (measures)
                    .filter(|x| x.name.eq_ignore_ascii_case(name))
                    .map(|x| x.expression.as_str())
                    .collect();
                for t in &m.tables {
                    let of = |c: &&charted_model::Column| c.name.eq_ignore_ascii_case(name);
                    uses.extend(t.columns.iter().filter(of).filter_map(|c| match &c.kind {
                        ColumnKind::Calculated { expression, .. } => Some(expression.as_str()),
                        ColumnKind::Data { .. } => None,
                    }));
                    let named = table
                        .as_ref()
                        .is_none_or(|n| n.eq_ignore_ascii_case(&t.name));
                    if named && t.columns.iter().any(|c| of(&c)) {
                        uses.extend(t.calculated.as_ref().map(|c| c.expression.as_str()));
                    }
                }
                uses.into_iter().any(|src| joins(m, src, seen))
            }
            ExprKind::Table(name) => (m.table_by_name(name))
                .and_then(|t| t.calculated.as_ref())
                .is_some_and(|c| joins(m, &c.expression, seen)),
            _ => false,
        }
    }
    look(m, &charted_dax::parse(src).expr, seen)
}

/// Refuses a query without data access when one of its fields can be a list of values: the
/// limit is on rows, and one text can hold a whole column.
fn refuse_lists(m: &Model, q: &VisualQuery) -> Res<()> {
    for p in q.groups.iter().chain(&q.values) {
        // What it holds isn't given, only whether it draws.
        if pictures::is_picture(m, p) {
            continue;
        }
        let mut seen = Default::default();
        let list = match &p.field {
            FieldRef::Measure { table, measure } => (m.table(table))
                .and_then(|t| t.measures.iter().find(|x| x.id == *measure))
                .is_some_and(|x| joins(m, &x.expression, &mut seen)),
            FieldRef::Column { table, column } => m.table(table).is_some_and(|t| {
                let formula = t.column(column).and_then(|c| match &c.kind {
                    ColumnKind::Calculated { expression, .. } => Some(expression.as_str()),
                    ColumnKind::Data { .. } => None,
                });
                let items = t.calculation_group.iter().flat_map(|g| &g.items);
                (formula.into_iter())
                    .chain(t.calculated.as_ref().map(|c| c.expression.as_str()))
                    .chain(items.map(|i| i.expression.as_str()))
                    .any(|src| joins(m, src, &mut seen))
            }),
        };
        if list {
            return fail(format!(
                "{} joins values into one text ({}), which can list a whole column, and data access is off. Use a measure that gives a number or a single value, or ask the user to turn on \"Let the agent see data\".",
                format_projection(m, p),
                JOINING[0]
            ));
        }
    }
    Ok(())
}

fn aggregates(p: &Projection) -> bool {
    p.aggregation.is_some() || matches!(p.field, FieldRef::Measure { .. })
}

fn query_visual(cx: &Cx, args: &Value) -> Res<Done> {
    let data = cx.turn.data();
    let limit = limit(args, data);
    let (db, sql, sort_note, drawn) = cx.with_model(|m, s| {
        let (_, v) = names::find_visual(m, None, str_arg(args, "visual")?)?;
        if !data && !v.roles.values().flatten().any(aggregates) {
            return fail(format!(
                "{} \"{}\" shows rows or values rather than totals, and data access is off; query a visual that aggregates (a measure or SUM/COUNT …), or ask the user to turn on \"Let the agent see data\".",
                v.visual_type,
                visualq::visual_title(m, v)
            ));
        }
        if !data {
            refuse_lists(m, &visualq::report_visual_query(m, &v.id, false, &[])?.0)?;
        }
        let sql = visualq::report_visual_sql(
            m,
            s.schema(),
            &v.id,
            &visualq::VisualSqlOptions {
                captions: true,
                ..Default::default()
            },
        )?;
        // Columns are told apart by position: two fields can have one name.
        let (q, _) = visualq::report_visual_query(m, &v.id, false, &[])?;
        let shown: Vec<&Projection> = q.groups.iter().chain(&q.values).collect();
        let at: Vec<usize> = (0..shown.len())
            .filter(|&i| pictures::is_picture(m, shown[i]))
            .collect();
        let drawn = (!at.is_empty() && !v.is_slicer()).then(|| {
            let names = shown.iter().map(|p| visualq::projection_name(m, p));
            (at, names.collect::<Vec<_>>())
        });
        Ok((s.database().clone(), sql, sort_note(m, &v.id), drawn))
    })?;
    let mut text = match drawn {
        None => rows_text(db.json_rows(&sql, Some(limit))?, limit),
        Some((at, names)) => {
            let columns: Vec<String> = (0..names.len()).map(|i| format!("c{i}")).collect();
            let sql = format!("SELECT * FROM ({sql}) AS p({})", columns.join(", "));
            let pictures: Vec<String> = at.iter().map(|i| columns[*i].clone()).collect();
            let rows = pictures::told(db.json_rows(&sql, Some(limit))?, &pictures)?;
            format!(
                "columns c0… are: {}\n{}",
                names.join(", "),
                rows_text(rows, limit)
            )
        }
    };
    if let Some(note) = sort_note {
        text = format!("{note}\n{text}");
    }
    Done::read(text)
}

/// How a visual orders its rows, so the agent can tell whether months or weekdays show in
/// calendar order: a text axis without a sort-by column sorts alphabetically.
fn sort_note(m: &Model, visual: &str) -> Option<String> {
    let (q, _) = visualq::report_visual_query(m, visual, false, &[]).ok()?;
    let name = |t: &OrderTarget| match *t {
        OrderTarget::Group(i) => q.groups.get(i).map(|p| format_projection(m, p)),
        OrderTarget::Value(i) => q.values.get(i).map(|p| format_projection(m, p)),
    };
    if let Some(o) = q.order.first() {
        let by = name(&o.target)?;
        let way = if o.descending {
            "largest first"
        } else {
            "smallest first"
        };
        return Some(match o.target {
            OrderTarget::Value(_) => format!("Sorted by {by}, {way}."),
            OrderTarget::Group(_) => format!(
                "Sorted by {by}, {}.",
                if o.descending {
                    "descending"
                } else {
                    "ascending"
                }
            ),
        });
    }
    let g = q.groups.first()?;
    let by = format_projection(m, g);
    let FieldRef::Column { table, column } = &g.field else {
        return Some(format!("Sorted by {by}."));
    };
    let t = m.table(table)?;
    let c = t.column(column)?;
    Some(match c.sort_by.as_ref().and_then(|id| t.column(id)) {
        Some(key) => format!(
            "Sorted by {by} in the order of its sort-by column {}.",
            quote_name(&key.name)
        ),
        None if c.data_type.is_numeric() || c.data_type.is_temporal() => {
            format!("Sorted by {by}, ascending.")
        }
        None => format!(
            "Sorted by {by} alphabetically: it's text with no sort-by column. If it holds months or weekdays, give it a sort-by column (tool `column`, sort_by) so they show in calendar order."
        ),
    })
}

fn resolve_all(m: &Model, list: &[String]) -> Res<Vec<Projection>> {
    list.iter()
        .map(|f| names::field(m, f).map_err(Fail::from))
        .collect()
}

fn query_fields(cx: &Cx, args: &Value) -> Res<Done> {
    let data = cx.turn.data();
    let limit = limit(args, data);
    let (db, sql, header, pictures) = cx.with_model(|m, s| {
        let groups = resolve_all(m, &str_list(args, "group_by"))?;
        let mut values = resolve_all(m, &str_list(args, "values"))?;
        if let Some(g) = groups.iter().find(|p| p.aggregation.is_some() || matches!(p.field, FieldRef::Measure { .. })) {
            return fail(format!("group_by takes columns; {} goes in values", format_projection(m, g)));
        }
        for v in &mut values {
            if let (FieldRef::Column { table, column }, None) = (&v.field, v.aggregation) {
                let c = m.table(table).and_then(|t| t.column(column));
                v.aggregation = Some(if c.is_some_and(|c| c.data_type.is_numeric()) {
                    charted_model::Aggregation::Sum
                } else {
                    charted_model::Aggregation::Count
                });
            }
        }
        if values.is_empty() && !data {
            return fail("give at least one value (a measure or SUM/COUNT …): data access is off, so values alone can't be listed");
        }
        if groups.is_empty() && values.is_empty() {
            return fail("give group_by columns, values, or both");
        }
        let header: Vec<String> = groups.iter().chain(&values).map(|p| format_projection(m, p)).collect();
        let q = VisualQuery {
            groups,
            values,
            limit: Some(limit as u32),
            ..Default::default()
        };
        if !data {
            refuse_lists(m, &q)?;
        }
        let pictures: Vec<String> = (q.values.iter().enumerate())
            .filter(|(_, p)| pictures::is_picture(m, p))
            .map(|(i, _)| format!("v{i}"))
            .collect();
        let c = visualq::compile(m, s.schema(), &q)?;
        Ok((s.database().clone(), c.sql, header, pictures))
    })?;
    let rows = pictures::told(db.json_rows(&sql, Some(limit))?, &pictures)?;
    Done::read(format!(
        "columns g0…, v0… are: {}\n{}",
        header.join(", "),
        rows_text(rows, limit)
    ))
}

fn sample_rows(cx: &Cx, args: &Value) -> Res<Done> {
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(20)
        .clamp(1, 50);
    let (db, sql, header) = cx.with_model(|m, s| {
        let t = names::find_table(m, str_arg(args, "table")?)?;
        let wanted = str_list(args, "columns");
        let cols: Vec<_> = if wanted.is_empty() {
            t.columns.iter().filter(|c| !c.hidden).take(12).collect()
        } else {
            wanted
                .iter()
                .map(|n| {
                    let bare = n.trim().trim_start_matches('[').trim_end_matches(']');
                    t.column_by_name(bare).ok_or_else(|| {
                        Fail(format!(
                            "{} has no column {}",
                            quote_table(&t.name),
                            quote_name(bare)
                        ))
                    })
                })
                .collect::<Res<_>>()?
        };
        let groups: Vec<Projection> = cols
            .iter()
            .map(|c| Projection {
                field: FieldRef::Column {
                    table: t.id.clone(),
                    column: c.id.clone(),
                },
                aggregation: None,
                display_name: None,
            })
            .collect();
        let header = cols
            .iter()
            .map(|c| quote_name(&c.name))
            .collect::<Vec<_>>()
            .join(", ");
        let q = VisualQuery {
            groups,
            limit: Some(limit as u32),
            ..Default::default()
        };
        Ok((
            s.database().clone(),
            visualq::compile(m, s.schema(), &q)?.sql,
            header,
        ))
    })?;
    Done::read(format!(
        "g0… are {header}\n{}",
        rows_text(db.json_rows(&sql, Some(limit))?, limit)
    ))
}

fn distinct_values(cx: &Cx, args: &Value) -> Res<Done> {
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(50)
        .clamp(1, 100) as u32;
    let (db, sql) = cx.with_model(|m, s| {
        let p = names::field(m, str_arg(args, "field")?)?;
        let sql =
            visualq::field_values_sql(m, s.schema(), &p, &[], &[], opt_str(args, "search"), limit)?;
        Ok((s.database().clone(), sql))
    })?;
    let v = visualq::run_field_values(&db, &sql)?;
    let list = v
        .values
        .iter()
        .map(|x| x.value.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Done::read(format!("{} values in all; {list}", v.total))
}
