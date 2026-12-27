//! Writes a charted model as a Power BI project: TMDL for the semantic model (tables,
//! columns, measures, relationships, an M partition per table generated from its load
//! steps) inside a PBIP folder that Power BI Desktop opens. Pure: returns the files.
//!
//! Layout:
//! ```text
//! <Name>.pbip
//! <Name>.SemanticModel/definition.pbism
//! <Name>.SemanticModel/definition/{database,model,relationships,expressions}.tmdl
//! <Name>.SemanticModel/definition/tables/<Table>.tmdl
//! <Name>.SemanticModel/definition/roles/<Role>.tmdl
//! <Name>.Report/definition.pbir
//! <Name>.Report/definition/…            the report as PBIR (see `pbir`)
//! ```

pub mod autodates;
pub mod catalog;
pub mod images;
pub mod kept;
pub mod mquery;
pub mod pbir;
pub mod read;
pub mod tmsl;

use charted_compiler::steps::{Query, Source};
use charted_model::*;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// A file to write: a path relative to the export folder, and its text. A picture is a
/// data URL here, as it is where a report's files are read ([`file_bytes`]).
pub type File = (String, String);

/// What goes into a file of an export.
pub fn file_bytes((path, text): &File) -> std::borrow::Cow<'_, [u8]> {
    match images::is_image_name(path).then(|| images::bytes(text)) {
        Some(Some(bytes)) => bytes.into(),
        _ => text.as_bytes().into(),
    }
}

/// TMDL names are quoted when they contain anything but letters, digits and `_`.
pub fn name(n: &str) -> String {
    if !n.is_empty()
        && n.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !n.starts_with(|c: char| c.is_ascii_digit())
    {
        n.to_string()
    } else {
        // A name is one line: a line break in it would start another object.
        format!("'{}'", n.replace(char::is_control, " ").replace('\'', "''"))
    }
}

fn data_type(t: DataType) -> &'static str {
    match t {
        DataType::String => "string",
        DataType::Int64 => "int64",
        DataType::Double => "double",
        DataType::Decimal => "decimal",
        DataType::Boolean => "boolean",
        DataType::Date | DataType::DateTime | DataType::DateTimeTz | DataType::Time => "dateTime",
        DataType::Binary => "binary",
        DataType::Unknown => "string",
    }
}

/// `summarizeBy`, unless it is the default (Power BI's own: numbers sum).
fn summarize(c: &Column) -> Option<&'static str> {
    Some(match c.summarize_by {
        Summarize::None => "none",
        Summarize::Sum => "sum",
        Summarize::Average => "average",
        Summarize::Min => "min",
        Summarize::Max => "max",
        Summarize::Count => "count",
        Summarize::DistinctCount => "distinctCount",
        Summarize::Default => return None,
    })
}

/// A DAX expression after `=`: inline when it is one line, otherwise on the following
/// lines, indented one level deeper than `indent`. Table references are quoted
/// (`'Date'[Date]`), since Power BI refuses some unquoted ones.
fn expression(out: &mut String, expr: &str, indent: usize) {
    let expr = &charted_dax::lexer::quote_tables(expr);
    let lines: Vec<&str> = expr.trim().lines().collect();
    if lines.len() <= 1 {
        let _ = writeln!(out, " {}", expr.trim());
        return;
    }
    out.push('\n');
    let pad = "\t".repeat(indent + 2);
    for l in lines {
        let _ = writeln!(out, "{pad}{}", l.trim_end());
    }
}

fn prop(out: &mut String, indent: usize, key: &str, value: impl std::fmt::Display) {
    let _ = writeln!(out, "{}{key}: {value}", "\t".repeat(indent));
}

use charted_compiler::steps::{m_document, m_steps, m_string, m_type};

/// The M query that loads a table, reading files relative to the `SourceFolder`
/// parameter. `queries` are the project's queries (merges and appends name them).
pub fn m_query(q: &Query, table: Option<&Table>, queries: &[Query]) -> String {
    if q.source.is_kept() {
        return charted_compiler::steps::to_m(q, queries);
    }
    let mut steps = m_steps(q, queries);
    // Text sources need their column types set, unless the query already does it last;
    // typed sources (Parquet, databases) carry them.
    let typed_last = matches!(
        q.steps.last(),
        Some(charted_compiler::steps::Step::ChangeTypes { .. })
    );
    let text = matches!(
        q.source,
        Source::Csv { .. } | Source::Json { .. } | Source::Excel { .. } | Source::Folder { .. }
    );
    if let (Some(t), true, false) = (table, text, typed_last) {
        let types: Vec<String> = t
            .columns
            .iter()
            .filter_map(|c| match &c.kind {
                ColumnKind::Data { source_column } => Some(format!(
                    "{{{}, {}}}",
                    m_string(source_column),
                    m_type(c.data_type)
                )),
                _ => None,
            })
            .collect();
        if !types.is_empty() {
            let prev = charted_compiler::steps::m_ident(&steps.last().unwrap().0);
            let mut name = "Changed Type".to_string();
            let mut k = 2;
            while steps.iter().any(|(x, _)| *x == name) {
                name = format!("Changed Type {k}");
                k += 1;
            }
            steps.push((
                name,
                format!(
                    "Table.TransformColumnTypes({prev}, {{{}}}{})",
                    types.join(", "),
                    // Numbers written "1.234,5" read in a culture that writes them so.
                    if matches!(&q.source, Source::Csv { decimal: Some(d), .. } if d == ",") {
                        ", \"de-DE\""
                    } else {
                        ""
                    }
                ),
            ));
        }
    }
    m_document(&steps)
}

/// charted's own annotations on a query. M that charted only keeps speaks for itself; its
/// id is noted when another query reads it, which `chartedQuery` says by id.
fn own_annotations(q: &Query, queries: &[Query]) -> Vec<String> {
    if !q.source.is_kept() {
        let mut q = q.clone();
        if let Some(original) = queries.iter().find(|x| x.id == q.id) {
            q.name.clone_from(&original.name);
        }
        return vec![format!(
            "annotation chartedQuery = {}",
            serde_json::to_string(&q).unwrap_or_default()
        )];
    }
    queries
        .iter()
        .any(|x| !x.source.is_kept() && x.references().iter().any(|r| *r == q.id))
        .then(|| format!("annotation chartedQueryId = {}", q.id))
        .into_iter()
        .collect()
}

/// Text kept in an object's `powerbi` extras.
fn extra<'a>(extras: &'a Extras, key: &str) -> Option<&'a str> {
    extras.get("powerbi")?.get(key)?.as_str()
}

/// The name each query has in an export, with its id: M refers to queries by these. Power
/// BI knows a query that loads a table by the table's name.
pub fn exported_names<'a>(model: &'a Model, queries: &'a [Query]) -> Vec<(&'a str, &'a str)> {
    queries
        .iter()
        .filter(|q| exported(model, q))
        .map(|q| {
            let name = loaded_table(model, q).map_or(&q.name, |t| &t.name);
            (name.as_str(), q.id.as_str())
        })
        .collect()
}

/// Whether an export has the query. A table's partitions go with the table.
fn exported(model: &Model, q: &Query) -> bool {
    loaded_table(model, q).is_some()
        || !matches!(&q.source, Source::PowerQuery { partitions, .. } if !partitions.is_empty())
}

/// The model table a query loads.
fn loaded_table<'a>(model: &'a Model, q: &Query) -> Option<&'a Table> {
    model
        .tables
        .iter()
        .find(|t| !q.no_load && t.source == q.table && t.calculated.is_none())
}

/// Names of queries that M charted keeps as it is refers to, and which a change from one
/// set of tables and queries to another would leave without the query they name now:
/// (what refers to it, the name).
pub fn broken_references(
    before: (&Model, &[Query]),
    after: (&Model, &[Query]),
) -> Option<(String, String)> {
    let ids = |(model, queries): (&Model, &[Query])| {
        let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (name, id) in exported_names(model, queries) {
            out.entry(name.into()).or_default().insert(id.into());
        }
        out
    };
    let (old, new) = (ids(before), ids(after));
    if old == new {
        return None;
    }
    let (model, queries) = after;
    let kept = queries.iter().flat_map(|q| {
        q.kept_m()
            .into_iter()
            .map(|m| (q.name.clone(), m.to_string()))
    });
    let policies = model.tables.iter().filter_map(|t| {
        let policy = extra(&t.extras, kept::REFRESH_POLICY)?;
        // The M is indented as part of the TMDL; the names in it are the same.
        Some((
            t.name.clone(),
            policy.split_once("sourceExpression")?.1.into(),
        ))
    });
    kept.chain(policies).find_map(|(by, m): (String, String)| {
        charted_compiler::mrefs::references(&m)
            .into_iter()
            .find(|n| old.contains_key(n) && old.get(n) != new.get(n))
            .map(|n| (by, n))
    })
}

/// `queries` are the project's, `named` the same with the names the export gives them.
/// How a table is hidden among Desktop's automatic date tables: the template of them
/// belongs to no column.
fn auto_date_mark(t: &Table) -> Option<(&'static str, &'static str)> {
    t.is_auto_date().then(|| {
        if t.name.starts_with(autodates::TEMPLATE) {
            ("isPrivate", autodates::IS_TEMPLATE)
        } else {
            (AUTO_DATE, autodates::IS_LOCAL)
        }
    })
}

fn table_tmdl(
    model: &Model,
    t: &Table,
    query: Option<&Query>,
    queries: &[Query],
    named: &[Query],
) -> String {
    let mut out = String::new();
    let auto = auto_date_mark(t);
    if let Some(d) = &t.description {
        for l in d.lines() {
            let _ = writeln!(out, "/// {l}");
        }
    }
    let _ = writeln!(out, "table {}", name(&t.name));
    prop(&mut out, 1, "lineageTag", &t.id);
    if t.is_date_table {
        prop(&mut out, 1, "dataCategory", "Time");
    }
    if t.hidden {
        let _ = writeln!(out, "\tisHidden");
    }
    if let Some((property, _)) = auto {
        let _ = writeln!(out, "\t{property}");
    }
    if let Some(g) = &t.calculation_group {
        out.push('\n');
        let _ = writeln!(out, "\tcalculationGroup");
        if g.precedence != 0 {
            prop(&mut out, 2, "precedence", g.precedence);
        }
        for (i, it) in g.items.iter().enumerate() {
            out.push('\n');
            if let Some(d) = &it.description {
                for l in d.lines() {
                    let _ = writeln!(out, "\t\t/// {l}");
                }
            }
            let _ = write!(out, "\t\tcalculationItem {} =", name(&it.name));
            expression(&mut out, &it.expression, 2);
            prop(&mut out, 3, "ordinal", i);
            if let Some(f) = &it.format_string {
                let _ = write!(out, "\t\t\tformatStringDefinition =");
                expression(&mut out, f, 3);
            }
        }
    }
    for m in &t.measures {
        out.push('\n');
        if let Some(d) = &m.description {
            for l in d.lines() {
                let _ = writeln!(out, "\t/// {l}");
            }
        }
        let _ = write!(out, "\tmeasure {} =", name(&m.name));
        expression(&mut out, &m.expression, 1);
        if let Some(f) = &m.format_string {
            prop(&mut out, 2, "formatString", f);
        }
        if let Some(f) = &m.display_folder {
            prop(&mut out, 2, "displayFolder", f);
        }
        if m.hidden {
            let _ = writeln!(out, "\t\tisHidden");
        }
        if let Some(c) = m.data_category() {
            prop(&mut out, 2, "dataCategory", c);
        }
        prop(&mut out, 2, "lineageTag", &m.id);
    }
    // Power BI marks a date table by its date column's isKey as well as the table's
    // dataCategory, and a table has one key. Without it on the date, time intelligence keeps
    // the filters on the table's other columns: with a year chosen, last year is blank. So
    // the date gets the key, also where the relationships use a number such as DateKey.
    let is_date = |c: &&Column| matches!(c.data_type, DataType::Date | DataType::DateTime);
    let date_key = (t.is_date_table)
        .then(|| {
            (t.columns.iter().filter(is_date).find(|c| c.is_key))
                .or_else(|| t.columns.iter().find(is_date))
        })
        .flatten()
        .map(|c| c.id.clone());
    for c in &t.columns {
        out.push('\n');
        if let Some(d) = &c.description {
            for l in d.lines() {
                let _ = writeln!(out, "\t/// {l}");
            }
        }
        match &c.kind {
            ColumnKind::Data { .. } => {
                let _ = writeln!(out, "\tcolumn {}", name(&c.name));
            }
            ColumnKind::Calculated { expression: e, .. } => {
                let _ = write!(out, "\tcolumn {} =", name(&c.name));
                expression(&mut out, e, 1);
            }
        }
        prop(&mut out, 2, "dataType", data_type(c.data_type));
        let is_key = (date_key.as_ref()).map_or(c.is_key, |date| *date == c.id);
        if is_key {
            let _ = writeln!(out, "\t\tisKey");
        }
        if c.hidden {
            let _ = writeln!(out, "\t\tisHidden");
        }
        let default_format = c.format_string.is_none() && c.data_type == DataType::Date;
        match (&c.format_string, c.data_type) {
            (Some(f), _) => prop(&mut out, 2, "formatString", f),
            (None, DataType::Date) => prop(&mut out, 2, "formatString", "Short Date"),
            _ => {}
        }
        if let Some(f) = &c.display_folder {
            prop(&mut out, 2, "displayFolder", f);
        }
        if let Some(cat) = &c.data_category {
            prop(&mut out, 2, "dataCategory", cat);
        }
        prop(&mut out, 2, "lineageTag", &c.id);
        if let Some(s) = summarize(c) {
            prop(&mut out, 2, "summarizeBy", s);
        }
        match &c.kind {
            // A calculation group's columns are its items' Name and Ordinal.
            ColumnKind::Data { source_column } if t.calculation_group.is_some() => {
                let source = if source_column == "Value2" {
                    "Ordinal"
                } else {
                    "Name"
                };
                prop(&mut out, 2, "sourceColumn", source);
            }
            // A calculated table's column names its result column.
            ColumnKind::Data { source_column } if t.calculated.is_some() => {
                if c.name == *source_column {
                    let _ = writeln!(out, "\t\tisNameInferred");
                }
                prop(
                    &mut out,
                    2,
                    "sourceColumn",
                    format!("[{}]", source_column.replace(']', "]]")),
                );
            }
            ColumnKind::Data { source_column } => {
                prop(&mut out, 2, "sourceColumn", source_column);
            }
            ColumnKind::Calculated { .. } => {}
        }
        if let Some(by) = &c.sort_by
            && let Some(s) = t.column(by)
        {
            prop(&mut out, 2, "sortByColumn", name(&s.name));
        }
        // A date column's hierarchy is that of its automatic date table.
        if let Some((dates, _)) = model.auto_date_table(&c.id)
            && let Some(h) = autodates::hierarchy(dates)
            && let Some(r) = (model.relationships.iter())
                .find(|r| r.from_column == c.id && r.to_table == dates.id)
        {
            let _ = writeln!(out, "\n\t\tvariation {}", pbir::VARIATION);
            let _ = writeln!(out, "\t\t\tisDefault");
            prop(&mut out, 3, "relationship", &r.id);
            let of = format!("{}.{}", name(&dates.name), name(h));
            prop(&mut out, 3, "defaultHierarchy", of);
        }
        out.push('\n');
        // Power BI knows its parameters by this property: a field parameter's label
        // column (rows of NAMEOF), and a what-if parameter's values (GENERATESERIES).
        if let (Some(calc), ColumnKind::Data { source_column }, None) =
            (&t.calculated, &c.kind, &t.calculation_group)
        {
            let e = calc.expression.to_ascii_uppercase();
            let meta = if source_column == "Value1" && e.contains("NAMEOF") {
                Some("{\n\t\t\t\t  \"version\": 3,\n\t\t\t\t  \"kind\": 2\n\t\t\t\t}")
            } else if source_column == "Value" && e.trim_start().starts_with("GENERATESERIES") {
                Some("{\n\t\t\t\t  \"version\": 0\n\t\t\t\t}")
            } else {
                None
            };
            if let Some(m) = meta {
                let _ = writeln!(
                    out,
                    "\t\textendedProperty ParameterMetadata =\n\t\t\t\t{m}\n"
                );
            }
        }
        let _ = writeln!(out, "\t\tannotation SummarizationSetBy = Automatic");
        if let Some(id) = auto.and_then(|_| autodates::template_id(c)) {
            let _ = writeln!(out, "\t\tannotation TemplateId = {id}");
        }
        // Power BI has one date/time type: keep charted's exact one.
        if c.data_type.is_temporal() {
            let _ = writeln!(
                out,
                "\t\tannotation chartedDataType = {}",
                serde_json::to_value(c.data_type)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default()
            );
        }
        if default_format {
            let _ = writeln!(out, "\t\tannotation chartedDefaultFormat = true");
        }
        // Only where the key was another column's: a date table without one is given it.
        if is_key != c.is_key && t.columns.iter().any(|c| c.is_key) {
            let _ = writeln!(out, "\t\tannotation chartedKey = {}", c.is_key);
        }
        // A group or bin column is a plain calculated column to Power BI; the group
        // dialog's settings ride along so charted can reopen them.
        if let Some(g) = c.extras.get("charted").and_then(|v| v.get("group")) {
            let _ = writeln!(
                out,
                "\t\tannotation chartedGroup = {}",
                serde_json::to_string(g).unwrap_or_default()
            );
        }
    }
    for h in &t.hierarchies {
        out.push('\n');
        if let Some(d) = &h.description {
            for l in d.lines() {
                let _ = writeln!(out, "\t/// {l}");
            }
        }
        let _ = writeln!(out, "\thierarchy {}", name(&h.name));
        if h.hidden {
            let _ = writeln!(out, "\t\tisHidden");
        }
        if let Some(f) = &h.display_folder {
            prop(&mut out, 2, "displayFolder", f);
        }
        prop(&mut out, 2, "lineageTag", &h.id);
        for l in &h.levels {
            let Some(c) = t.column(&l.column) else {
                continue;
            };
            out.push('\n');
            let _ = writeln!(out, "\t\tlevel {}", name(&l.name));
            prop(
                &mut out,
                3,
                "lineageTag",
                logical_id(&format!("{}\u{1}{}", h.id, l.name)),
            );
            prop(&mut out, 3, "column", name(&c.name));
        }
        if auto.is_some() {
            let _ = writeln!(out, "\n\t\tannotation TemplateId = DateHierarchy");
        }
    }
    if t.calculation_group.is_some() {
        out.push('\n');
        let _ = writeln!(out, "\tpartition {} = calculationGroup", name(&t.name));
        prop(&mut out, 2, "mode", "import");
    } else if let Some(calc) = &t.calculated {
        out.push('\n');
        let _ = writeln!(out, "\tpartition {} = calculated", name(&t.name));
        prop(&mut out, 2, "mode", "import");
        let _ = write!(out, "\t\tsource =");
        expression(&mut out, &calc.expression, 2);
    } else if let Some(q) = query {
        // charted's own query, so importing this file brings it back exactly.
        for a in own_annotations(q, queries) {
            let _ = writeln!(out, "\n\t{a}");
        }
        if let Some(policy) = extra(&t.extras, kept::REFRESH_POLICY) {
            out.push('\n');
            kept::lines(&mut out, policy, 1);
        }
        match &q.source {
            Source::PowerQuery { partitions, .. } if !partitions.is_empty() => {
                for p in partitions {
                    kept::partition(&mut out, p);
                }
            }
            // A file can't be read in the DirectQuery mode the table had before its
            // source was changed.
            s if s.is_file() && q.power_bi.is_some() => {
                let mut parts = q.power_bi.clone().unwrap_or_default();
                parts.properties = kept::import_mode(&parts.properties);
                let m = m_query(q, Some(t), named);
                kept::m_partition(&mut out, &t.name, &m, Some(&parts));
            }
            _ => kept::m_partition(
                &mut out,
                &t.name,
                &m_query(q, Some(t), named),
                q.power_bi.as_ref(),
            ),
        }
    }
    if let Some((_, note)) = auto {
        let _ = writeln!(out, "\n\tannotation {note} = true");
        let _ = writeln!(out, "\n\tannotation DefaultItem = DateHierarchy");
    }
    out
}

fn relationships_tmdl(m: &Model) -> String {
    let mut out = String::new();
    for r in &m.relationships {
        let (Some(ft), Some(tt)) = (m.table(&r.from_table), m.table(&r.to_table)) else {
            continue;
        };
        let (Some(fc), Some(tc)) = (ft.column(&r.from_column), tt.column(&r.to_column)) else {
            continue;
        };
        let _ = writeln!(out, "relationship {}", r.id);
        if !r.active {
            prop(&mut out, 1, "isActive", "false");
        }
        if r.cross_filter == CrossFilter::Both {
            prop(&mut out, 1, "crossFilteringBehavior", "bothDirections");
        }
        if r.from_cardinality == Cardinality::One {
            prop(&mut out, 1, "fromCardinality", "one");
        }
        if r.to_cardinality == Cardinality::Many {
            prop(&mut out, 1, "toCardinality", "many");
        }
        // Desktop's own: a time of day still finds its day.
        if tt.is_auto_date() {
            prop(&mut out, 1, "joinOnDateBehavior", "datePartOnly");
        }
        prop(
            &mut out,
            1,
            "fromColumn",
            format!("{}.{}", name(&ft.name), name(&fc.name)),
        );
        prop(
            &mut out,
            1,
            "toColumn",
            format!("{}.{}", name(&tt.name), name(&tc.name)),
        );
        out.push('\n');
    }
    out
}

/// A role: its model permission, members and a `tablePermission` per filtered table.
fn role_tmdl(m: &Model, r: &Role) -> String {
    let mut out = String::new();
    if let Some(d) = &r.description {
        for l in d.lines() {
            let _ = writeln!(out, "/// {l}");
        }
    }
    let _ = writeln!(out, "role {}", name(&r.name));
    let permission = r
        .extras
        .get("powerbi")
        .and_then(|p| p.get("modelPermission"))
        .and_then(|p| p.as_str())
        .unwrap_or("read");
    prop(&mut out, 1, "modelPermission", permission);
    for member in &r.members {
        let _ = writeln!(out, "\n\tmember {}", name(member));
    }
    for f in &r.filters {
        let Some(t) = m.table(&f.table) else {
            continue;
        };
        let _ = write!(out, "\n\ttablePermission {} =", name(&t.name));
        expression(&mut out, &f.expression, 1);
    }
    // Power BI roles have no lineage tag: charted's id comes back from an annotation.
    let _ = writeln!(out, "\n\tannotation chartedId = {}", r.id);
    out.push('\n');
    out
}

/// A stable UUID-shaped id for `key` (the same project exports the same ids).
fn logical_id(key: &str) -> String {
    let mut h: [u64; 2] = [0xcbf29ce484222325, 0x84222325cbf29ce4];
    for (i, b) in key.bytes().enumerate() {
        let x = &mut h[i % 2];
        *x ^= u64::from(b);
        *x = x.wrapping_mul(0x100000001b3);
    }
    let hex = format!("{:016x}{:016x}", h[0], h[1]);
    format!(
        "{}-{}-4{}-a{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[13..16],
        &hex[17..20],
        &hex[20..32]
    )
}

/// The files of a PBIP project for `model`, named `project`. `source_folder` is the
/// default for the `SourceFolder` parameter that M queries read files from.
pub fn pbip(project: &str, model: &Model, queries: &[Query], source_folder: &str) -> Vec<File> {
    let seen = pbir::Seen::new();
    pbip_in(project, model, queries, source_folder, None, &seen)
}

/// The same, for a report without a theme drawn in the app's `theme`, and with what its data
/// says of how it is drawn.
pub fn pbip_in(
    project: &str,
    model: &Model,
    queries: &[Query],
    source_folder: &str,
    theme: Option<&ReportTheme>,
    seen: &pbir::Seen,
) -> Vec<File> {
    let project = &project_file_name(project);
    let sm = format!("{project}.SemanticModel");
    let rp = format!("{project}.Report");
    let def = format!("{sm}/definition");
    let mut files: Vec<File> = Vec::new();
    let powerbi = |key: &str| model.extras.get("powerbi").and_then(|p| p.get(key));
    let table_of = |q: &Query| loaded_table(model, q);
    let named: Vec<Query> = exported_names(model, queries)
        .into_iter()
        .zip(queries.iter().filter(|q| exported(model, q)))
        .map(|((name, _), q)| Query {
            name: name.into(),
            ..q.clone()
        })
        .collect();

    files.push((
        format!("{project}.pbip"),
        pretty(&json!({
            "$schema": "https://developer.microsoft.com/json-schemas/fabric/pbip/pbipProperties/1.0.0/schema.json",
            "version": "1.0",
            "artifacts": [{ "report": { "path": rp } }],
            "settings": { "enableAutoRecovery": true }
        })),
    ));
    files.push((
        format!("{sm}/definition.pbism"),
        pretty(&json!({
            "$schema": "https://developer.microsoft.com/json-schemas/fabric/item/semanticModel/definitionProperties/1.0.0/schema.json",
            "version": "4.2",
            "settings": {}
        })),
    ));
    files.push((
        format!("{def}/database.tmdl"),
        format!(
            "database\n\tcompatibilityLevel: {}\n",
            powerbi(kept::COMPATIBILITY)
                .and_then(|v| v.as_u64())
                .unwrap_or_default()
                .max(kept::COMPATIBILITY_LEVEL)
        ),
    ));

    let mut model_tmdl = String::from(
        "model Model\n\tculture: en-US\n\tdefaultPowerBIDataSourceVersion: powerBI_V3\n\tsourceQueryCulture: en-US\n",
    );
    // Power BI requires it of models with calculation groups.
    if model.tables.iter().any(|t| t.calculation_group.is_some()) {
        model_tmdl.push_str("\tdiscourageImplicitMeasures\n");
    }
    for key in kept::MODEL_PROPERTIES {
        if let Some(v) = powerbi(key).and_then(|v| v.as_str()) {
            prop(&mut model_tmdl, 1, key, v);
        }
    }
    model_tmdl
        .push_str("\tdataAccessOptions\n\t\tlegacyRedirects\n\t\treturnErrorValuesAsNull\n\n");
    // Desktop shouldn't add automatic date tables on opening to a model without them.
    let template = autodates::template(model);
    let _ = writeln!(
        model_tmdl,
        "annotation __PBI_TimeIntelligenceEnabled = {}\n",
        u8::from(template.is_some())
    );
    // Calculated tables have no query.
    let order: Vec<String> = model
        .tables
        .iter()
        .filter(|t| t.calculated.is_none())
        .map(|t| t.name.clone())
        .collect();
    let _ = writeln!(
        model_tmdl,
        "annotation PBI_QueryOrder = {}\n",
        serde_json::to_string(&order).unwrap_or_default()
    );
    model_tmdl.push_str(&kept::query_groups(
        extra(&model.extras, kept::QUERY_GROUPS).unwrap_or_default(),
        queries,
    ));
    for t in model.tables.iter().chain(&template) {
        let _ = writeln!(model_tmdl, "ref table {}", name(&t.name));
    }
    model_tmdl.push_str("\nref cultureInfo en-US\n");
    if !model.roles.is_empty() {
        model_tmdl.push('\n');
        for r in &model.roles {
            let _ = writeln!(model_tmdl, "ref role {}", name(&r.name));
        }
    }
    files.push((format!("{def}/model.tmdl"), model_tmdl));
    // The culture Desktop writes into every project (Q&A's linguistic schema).
    files.push((
        format!("{def}/cultures/en-US.tmdl"),
        "cultureInfo en-US\n\n\tlinguisticMetadata =\n\t\t\t{\n\t\t\t  \"Version\": \"1.0.0\",\n\t\t\t  \"Language\": \"en-US\"\n\t\t\t}\n\t\tcontentType: json\n\n".into(),
    ));
    // Fabric's Git integration names each item in a .platform file; Desktop ignores it.
    for (dir, kind) in [(&sm, "SemanticModel"), (&rp, "Report")] {
        files.push((
            format!("{dir}/.platform"),
            pretty(&json!({
                "$schema": "https://developer.microsoft.com/json-schemas/fabric/gitIntegration/platformProperties/2.0.0/schema.json",
                "metadata": { "type": kind, "displayName": project },
                "config": { "version": "2.0", "logicalId": logical_id(&format!("{project}\u{1}{kind}")) }
            })),
        ));
    }

    let folder = if source_folder.ends_with('/') || source_folder.ends_with('\\') {
        source_folder.to_string()
    } else {
        format!("{source_folder}/")
    };
    let mut expressions = format!(
        "/// The folder the data files are read from. Change it where the files live.\nexpression {} = {} meta [IsParameterQuery=true, Type=\"Text\", IsParameterQueryRequired=true]\n\tlineageTag: {}\n",
        name(&charted_compiler::steps::folder_parameter(&named)),
        m_string(&folder),
        kept::FOLDER_TAG
    );
    // Queries that load no table are shared expressions: those that only feed others,
    // and those whose table was removed.
    for q in named.iter().filter(|q| q.no_load || table_of(q).is_none()) {
        kept::shared(
            &mut expressions,
            &q.name,
            &m_query(q, None, &named),
            q.power_bi.as_ref(),
            &own_annotations(q, queries),
        );
    }
    files.push((format!("{def}/expressions.tmdl"), expressions));
    if let Some(d) = extra(&model.extras, kept::DATA_SOURCES) {
        files.push((format!("{def}/dataSources.tmdl"), format!("{d}\n")));
    }
    if !model.relationships.is_empty() {
        files.push((
            format!("{def}/relationships.tmdl"),
            relationships_tmdl(model),
        ));
    }
    for r in &model.roles {
        files.push((
            format!("{def}/roles/{}.tmdl", file_name(&r.name)),
            role_tmdl(model, r),
        ));
    }
    for t in model.tables.iter().chain(&template) {
        let q = named.iter().find(|q| !q.no_load && q.table == t.source);
        files.push((
            format!("{def}/tables/{}.tmdl", file_name(&t.name)),
            table_tmdl(model, t, q, queries, &named),
        ));
    }

    files.push((
        format!("{rp}/definition.pbir"),
        pretty(&json!({
            "$schema": "https://developer.microsoft.com/json-schemas/fabric/item/report/definitionProperties/2.0.0/schema.json",
            "version": "4.0",
            "datasetReference": { "byPath": { "path": format!("../{sm}") } }
        })),
    ));
    for (path, text) in pbir::report_files_in(model, theme, seen) {
        files.push((format!("{rp}/{path}"), text));
    }
    files
}

fn pretty(v: &serde_json::Value) -> String {
    let mut s = serde_json::to_string_pretty(v).unwrap_or_default();
    s.push('\n');
    s
}

/// The project's name, safe to start file and folder names with: it comes from the
/// manifest of a project someone else may have written.
pub fn project_file_name(name: &str) -> String {
    let name = file_name(name);
    let name = name.trim_start_matches('.').trim();
    if name.is_empty() {
        "project".into()
    } else {
        name.to_string()
    }
}

/// A table name usable as a file name.
fn file_name(n: &str) -> String {
    n.chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect()
}
