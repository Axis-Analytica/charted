//! Reads a Power BI semantic model — TMDL (a PBIP's `definition/` folder) or TMSL
//! (`model.bim`) — into a charted model and its queries. What charted can't use is
//! listed in the import report instead of being dropped silently:
//! perspectives, translations and M queries it can't run (kept word for word and given back
//! on export; their tables come in without data). Calculated tables, field parameters, what-if parameters and
//! calculation groups come in as calculated tables.
//!
//! charted's own exports carry each table's query as an annotation (`chartedQuery`),
//! the exact type of date columns (`chartedDataType`) and the key of a date table
//! (`chartedKey`), so they come back exactly.

use charted_compiler::steps::{PowerBiPartition, PowerBiParts, Query, Source, Step};
use charted_model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

use crate::{autodates, kept, mquery};

/// Something in the Power BI model that charted didn't import, or imported partly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Skipped {
    /// What it is: "table", "measure", "hierarchy", "role", "query", "visual"…
    pub kind: String,
    /// Its name, e.g. "Sales[Margin %]".
    pub name: String,
    pub reason: String,
    /// Why, as one of a fixed set, so the app can say what to do next.
    #[serde(default)]
    pub code: SkipCode,
}

/// Why something is on the import report. Every line the import can produce has one;
/// the app keeps a next step for each (`ui/src/app/importAdvice.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SkipCode {
    /// A date column whose automatic date table is missing or isn't what Power BI makes.
    AutoDateTable,
    /// A table's or a shared query's Power Query (M), which charted can't run: kept, and
    /// exported unchanged.
    #[serde(
        alias = "queryNotUnderstood",
        alias = "partitionUnsupported",
        alias = "queryDependsOnSkipped"
    )]
    QueryKept,
    /// A table's partitions, kept and exported unchanged: several, or one that isn't M.
    PartitionsKept,
    /// A measure with a dynamic format string.
    DynamicFormat,
    /// A hierarchy level whose column wasn't imported.
    HierarchyLevel,
    /// A relationship with a column that wasn't imported.
    RelationshipColumn,
    /// A role's filter on a table that wasn't imported.
    RoleFilterTable,
    Perspective,
    Translation,
    /// A link in the project folder that leads out of it.
    FileOutside,
    /// More files than an import reads.
    TooManyFiles,
    FileUnreadable,
    /// A data file the project names isn't where it says.
    DataNotFound,
    /// Data on the web, which loads on the first refresh.
    DataFromWeb,
    DataLoadFailed,
    /// DAX charted doesn't evaluate yet, in a measure, a calculated column or a role.
    MeasureUnsupported,
    ColumnUnsupported,
    RoleUnsupported,
    /// A visual type charted doesn't have.
    VisualType,
    /// Fields of a visual with no place in charted's visual of that type.
    VisualFields,
    /// A filter whose condition isn't one charted reads.
    FilterCondition,
    /// What a bookmark does besides what charted's bookmarks do.
    BookmarkParts,
    /// A table a `.pbix` file holds no rows of.
    EmbeddedData,
    /// A column whose values a `.pbix` file holds in a way charted can't read.
    ValuesNotRead,
    /// A calculated column or table for which charted's own result isn't Power BI's.
    StoredDiffers,
    /// Settings of a kind charted doesn't bring in (or has no setting for).
    Formatting,
    /// A picture that isn't in the file, or isn't one charted draws.
    ImageNotRead,
    /// A field whose values are pictures, where charted doesn't draw them.
    DataPictures,
    /// A visual that comes in as another type, the nearest charted has.
    VisualShownAs,
    /// A report written before codes existed.
    #[default]
    Other,
}

impl SkipCode {
    /// Whether the line is about something kept for Power BI rather than lost.
    pub fn is_kept(self) -> bool {
        matches!(self, SkipCode::QueryKept | SkipCode::PartitionsKept)
    }
}

/// What a kept query's line says of its table, for an import that has rows to correct.
pub const NO_DATA: &str = "so the table has no data here";

/// A semantic model read from Power BI files.
#[derive(Debug, Clone, Default)]
pub struct Imported {
    pub model: Model,
    pub queries: Vec<Query>,
    pub skipped: Vec<Skipped>,
    /// The model's M parameters (such as `SourceFolder`), by name.
    pub parameters: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
struct ImColumn {
    name: String,
    lineage: Option<String>,
    data_type: String,
    source_column: Option<String>,
    expression: Option<String>,
    hidden: bool,
    key: bool,
    format: Option<String>,
    folder: Option<String>,
    category: Option<String>,
    summarize: Option<String>,
    sort_by: Option<String>,
    description: Option<String>,
    annotations: BTreeMap<String, String>,
    row_number: bool,
    /// The hidden table its date hierarchy is in (its `variation`).
    dates: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct ImMeasure {
    name: String,
    lineage: Option<String>,
    expression: String,
    format: Option<String>,
    folder: Option<String>,
    hidden: bool,
    description: Option<String>,
    category: Option<String>,
    dynamic_format: bool,
}

#[derive(Debug, Clone, Default)]
struct ImHierarchy {
    name: String,
    lineage: Option<String>,
    description: Option<String>,
    hidden: bool,
    folder: Option<String>,
    /// (ordinal, name, column name)
    levels: Vec<(i64, String, String)>,
}

#[derive(Debug, Clone, Default)]
struct ImPartition {
    /// As an export writes it (without charted's own annotations).
    part: PowerBiPartition,
    /// The M, or a calculated table's DAX.
    source: String,
    annotations: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
struct ImTable {
    name: String,
    lineage: Option<String>,
    description: Option<String>,
    hidden: bool,
    date_table: bool,
    columns: Vec<ImColumn>,
    measures: Vec<ImMeasure>,
    partitions: Vec<ImPartition>,
    hierarchies: Vec<ImHierarchy>,
    calculation_group: Option<CalculationGroup>,
    annotations: BTreeMap<String, String>,
    /// One of Desktop's automatic date tables, or the template of them.
    auto_date: bool,
    /// Its `refreshPolicy`, as TMDL.
    refresh_policy: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct ImRelationship {
    name: String,
    from: (String, String),
    to: (String, String),
    active: bool,
    both: bool,
    from_many: bool,
    to_many: bool,
}

#[derive(Debug, Clone, Default)]
struct ImExpression {
    name: String,
    expression: String,
    description: Option<String>,
    lineage: Option<String>,
    /// As in `PowerBiParts`.
    properties: String,
    annotations: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
struct ImRole {
    name: String,
    /// charted's id (the `chartedId` annotation).
    id: Option<String>,
    description: Option<String>,
    permission: Option<String>,
    members: Vec<String>,
    /// (table name, DAX filter)
    filters: Vec<(String, String)>,
}

/// The semantic model, as TMDL and TMSL both describe it.
#[derive(Debug, Clone, Default)]
struct Sm {
    name: String,
    description: Option<String>,
    /// The language Desktop writes names and formats values in.
    culture: Option<String>,
    tables: Vec<ImTable>,
    relationships: Vec<ImRelationship>,
    expressions: Vec<ImExpression>,
    roles: Vec<ImRole>,
    /// Table order (`ref table` in model.tmdl).
    order: Vec<String>,
    /// Role order (`ref role`).
    role_order: Vec<String>,
    /// Model-level objects charted doesn't support: (kind, name).
    other: Vec<(String, String)>,
    /// What an export needs and charted has no field for (`kept`'s keys).
    powerbi: serde_json::Map<String, serde_json::Value>,
    /// Settings with no form charted knows in an export: (object, setting).
    lost: Vec<(String, String)>,
}

impl Sm {
    /// Notes the project's compatibility level when it's above what an export has anyway:
    /// what is kept may need it.
    fn keep_level(&mut self, level: u64) {
        if level > kept::COMPATIBILITY_LEVEL {
            self.powerbi
                .insert(kept::COMPATIBILITY.into(), level.into());
        }
    }
}

// --- TMDL -------------------------------------------------------------------

/// A line of TMDL: its indentation depth and its text, with the description lines
/// (`///`) before it.
#[derive(Debug, Clone)]
pub(crate) struct Node {
    depth: usize,
    pub text: String,
    pub doc: Vec<String>,
    /// The lines after an `… =` at the end of the line: an expression, word for word
    /// but for the indentation it has as part of the file.
    pub block: Option<String>,
    pub children: Vec<Node>,
}

/// Lines indented deeper than this count as this deep: TMDL nests a few levels, and
/// unbounded nesting would overflow the stack.
const MAX_DEPTH: usize = 128;

/// Indentation depth: tabs, or groups of spaces (TMDL can be written with either).
fn depth_of(line: &str, unit: usize) -> usize {
    let mut d = 0;
    let mut spaces = 0;
    for c in line.chars() {
        match c {
            '\t' => d += 1,
            ' ' => {
                spaces += 1;
                if spaces == unit {
                    d += 1;
                    spaces = 0;
                }
            }
            _ => break,
        }
    }
    d
}

/// `line` without `depth` levels of indentation.
fn dedent(line: &str, depth: usize, unit: usize) -> &str {
    let (mut d, mut spaces) = (0, 0);
    for (i, c) in line.char_indices() {
        if d == depth {
            return &line[i..];
        }
        match c {
            '\t' => {
                d += 1;
                spaces = 0;
            }
            ' ' => {
                spaces += 1;
                if spaces == unit {
                    d += 1;
                    spaces = 0;
                }
            }
            _ => return &line[i..],
        }
    }
    ""
}

/// The expression in the lines from `from`, after a header at `depth` that ends in `=`
/// (and, when `fenced`, ```), and the line after it.
fn block(
    lines: &[&str],
    from: usize,
    depth: usize,
    unit: usize,
    fenced: bool,
) -> (Option<String>, usize) {
    let inner = depth + 2;
    let mut from = from;
    let mut fenced = fenced;
    if !fenced && lines.get(from).is_some_and(|l| l.trim() == "```") {
        fenced = true;
        from += 1;
    }
    if fenced {
        // Everything up to the closing ```, whose indentation the lines share.
        let end = (from..lines.len())
            .find(|&i| lines[i].trim() == "```")
            .unwrap_or(lines.len());
        let by = lines.get(end).map_or(inner, |l| depth_of(l, unit));
        let body: Vec<&str> = lines[from..end]
            .iter()
            .map(|l| dedent(l, by, unit))
            .collect();
        return (Some(body.join("\n")), (end + 1).min(lines.len()));
    }
    // Everything indented two levels deeper than the header, and blank lines between.
    let mut end = from;
    for (i, l) in lines.iter().enumerate().skip(from) {
        if l.trim().is_empty() {
            continue;
        }
        if depth_of(l, unit) < inner {
            break;
        }
        end = i + 1;
    }
    if end == from {
        return (None, from);
    }
    let body: Vec<&str> = lines[from..end]
        .iter()
        .map(|l| dedent(l, inner, unit))
        .collect();
    (Some(body.join("\n")), end)
}

pub(crate) fn parse_tree(text: &str) -> Vec<Node> {
    let text = text.trim_start_matches('\u{feff}');
    // The space indent unit, if the file uses spaces.
    let unit = text
        .lines()
        .filter(|l| l.starts_with(' ') && !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches(' ').len())
        .min()
        .unwrap_or(4)
        .max(1);
    let lines: Vec<&str> = text.lines().collect();
    let mut flat: Vec<Node> = Vec::new();
    let mut doc = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let raw = lines[i];
        i += 1;
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(d) = t.strip_prefix("///") {
            doc.push(d.trim().to_string());
            continue;
        }
        let depth = depth_of(raw, unit);
        // `measure X =` and `measure X = ```` have their expression on the next lines.
        let fence = t
            .strip_suffix("```")
            .map(str::trim_end)
            .filter(|h| h.ends_with('='));
        let mut expression = None;
        if fence.is_some() || t.ends_with('=') {
            (expression, i) = block(&lines, i, depth, unit, fence.is_some());
        }
        flat.push(Node {
            depth: depth.min(MAX_DEPTH),
            text: fence.unwrap_or(t).to_string(),
            doc: std::mem::take(&mut doc),
            block: expression,
            children: Vec::new(),
        });
    }
    // Nest by depth.
    fn build(flat: &mut std::iter::Peekable<std::vec::IntoIter<Node>>, depth: usize) -> Vec<Node> {
        let mut out: Vec<Node> = Vec::new();
        while let Some(n) = flat.peek() {
            if n.depth < depth {
                break;
            }
            let mut n = flat.next().unwrap();
            n.children = build(flat, n.depth + 1);
            out.push(n);
        }
        out
    }
    let min = flat.iter().map(|n| n.depth).min().unwrap_or(0);
    build(&mut flat.into_iter().peekable(), min)
}

/// A TMDL name at the start of `s`: `'quoted ''name'''` or a bare word; and the rest.
pub(crate) fn take_name(s: &str) -> (String, &str) {
    let s = s.trim_start();
    if let Some(rest) = s.strip_prefix('\'') {
        let mut out = String::new();
        let mut chars = rest.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            if c == '\'' {
                if matches!(chars.peek(), Some((_, '\''))) {
                    chars.next();
                    out.push('\'');
                    continue;
                }
                return (out, &rest[i + 1..]);
            }
            out.push(c);
        }
        return (out, "");
    }
    if let Some(rest) = s.strip_prefix('"') {
        let end = rest.find('"').unwrap_or(rest.len());
        return (rest[..end].to_string(), rest.get(end + 1..).unwrap_or(""));
    }
    let end = s
        .find(|c: char| c.is_whitespace() || c == '=' || c == ':' || c == '.')
        .unwrap_or(s.len());
    (s[..end].to_string(), &s[end..])
}

/// `Table.Column` (either part quoted).
pub(crate) fn dotted(s: &str) -> (String, String) {
    let (a, rest) = take_name(s);
    match rest.trim_start().strip_prefix('.') {
        Some(r) => (a, take_name(r).0),
        None => (String::new(), a),
    }
}

/// An object line: `keyword Name` or `keyword Name = expression`.
pub(crate) fn object(text: &str) -> Option<(String, String, Option<String>)> {
    let (kw, rest) = text.split_once(char::is_whitespace)?;
    if kw.ends_with(':') {
        return None;
    }
    let (name, after) = take_name(rest);
    let after = after.trim_start();
    let expr = after.strip_prefix('=').map(|e| e.trim().to_string());
    Some((kw.to_string(), name, expr))
}

/// A property line: `key: value`, or a flag (`isHidden`).
pub(crate) fn property(text: &str) -> (String, Option<String>) {
    match text.split_once(':') {
        Some((k, v)) if !k.contains(char::is_whitespace) => {
            (k.to_string(), Some(v.trim().to_string()))
        }
        _ => (text.trim().to_string(), None),
    }
}

/// An object's properties (its children that are `key: value` or flags).
fn props(n: &Node) -> BTreeMap<String, String> {
    n.children
        .iter()
        .filter(|c| c.depth == n.depth + 1 && object(&c.text).is_none())
        .map(|c| {
            let (k, v) = property(&c.text);
            (k, v.unwrap_or_else(|| "true".into()))
        })
        .collect()
}

fn annotations(n: &Node) -> BTreeMap<String, String> {
    n.children
        .iter()
        .filter(|c| c.depth == n.depth + 1)
        .filter_map(|c| {
            let (kw, name, expr) = object(&c.text)?;
            (kw == "annotation").then(|| (name, expr.unwrap_or_default()))
        })
        .collect()
}

/// An expression after `=`: inline, or the lines indented under the object (deeper than
/// its properties), word for word.
pub(crate) fn raw_expression(n: &Node, inline: Option<String>) -> String {
    inline
        .filter(|e| !e.is_empty())
        .or_else(|| n.block.clone())
        .unwrap_or_default()
}

/// A DAX expression, without the spaces and blank lines around it.
fn expression_of(n: &Node, inline: Option<String>) -> String {
    let e = raw_expression(n, inline);
    let lines: Vec<&str> = e.lines().map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').to_string()
}

/// A node as TMDL lines, indented from `depth`.
fn render(n: &Node, depth: usize, out: &mut String) {
    let pad = "\t".repeat(depth);
    for d in &n.doc {
        out.push_str(&format!("{pad}/// {d}\n"));
    }
    out.push_str(&pad);
    out.push_str(&n.text);
    match &n.block {
        Some(b) => kept::block(out, b, depth + 2),
        None => out.push('\n'),
    }
    for c in &n.children {
        render(c, depth + 1, out);
    }
}

/// The nodes `keep` picks, as TMDL lines.
fn render_all<'a>(
    nodes: impl IntoIterator<Item = &'a Node>,
    keep: impl Fn(&Node) -> bool,
) -> String {
    let mut out = String::new();
    for n in nodes.into_iter().filter(|n| keep(n)) {
        render(n, 0, &mut out);
    }
    out.truncate(out.trim_end_matches('\n').len());
    out
}

/// Whether a line is `annotation charted… = …`, which only charted writes.
fn charteds_own(n: &Node) -> bool {
    object(&n.text).is_some_and(|(kw, name, _)| {
        kw == "annotation" && (name == "chartedQuery" || name == "chartedQueryId")
    })
}

fn doc(n: &Node) -> Option<String> {
    (!n.doc.is_empty()).then(|| n.doc.join("\n"))
}

fn tmdl_table(n: &Node, name: String) -> ImTable {
    let p = props(n);
    let mut t = ImTable {
        name,
        lineage: p.get("lineageTag").cloned(),
        description: doc(n),
        hidden: p.contains_key("isHidden"),
        date_table: p.get("dataCategory").is_some_and(|c| c == "Time"),
        annotations: annotations(n),
        auto_date: p.contains_key("showAsVariationsOnly"),
        refresh_policy: Some(render_all(&n.children, |c| c.text == "refreshPolicy"))
            .filter(|p| !p.is_empty()),
        ..Default::default()
    };
    for c in n.children.iter().filter(|c| c.depth == n.depth + 1) {
        if c.text.starts_with("calculationGroup") {
            t.calculation_group = Some(tmdl_calculation_group(c));
            continue;
        }
        let Some((kw, name, expr)) = object(&c.text) else {
            continue;
        };
        let cp = props(c);
        match kw.as_str() {
            "column" => t.columns.push(ImColumn {
                lineage: cp.get("lineageTag").cloned(),
                data_type: cp
                    .get("dataType")
                    .cloned()
                    .unwrap_or_else(|| "string".into()),
                source_column: cp.get("sourceColumn").cloned(),
                expression: expr.map(|e| expression_of(c, Some(e))),
                hidden: cp.contains_key("isHidden"),
                key: cp.contains_key("isKey"),
                format: cp.get("formatString").cloned(),
                folder: cp.get("displayFolder").cloned(),
                category: cp.get("dataCategory").cloned(),
                summarize: cp.get("summarizeBy").cloned(),
                sort_by: cp.get("sortByColumn").map(|s| take_name(s).0),
                description: doc(c),
                annotations: annotations(c),
                row_number: cp.get("type").is_some_and(|t| t == "rowNumber"),
                dates: c.children.iter().find_map(|v| {
                    (object(&v.text)?.0 == "variation").then_some(())?;
                    Some(take_name(props(v).get("defaultHierarchy")?).0)
                }),
                name,
            }),
            "measure" => t.measures.push(ImMeasure {
                lineage: cp.get("lineageTag").cloned(),
                expression: expression_of(c, expr),
                format: cp.get("formatString").cloned(),
                folder: cp.get("displayFolder").cloned(),
                hidden: cp.contains_key("isHidden"),
                description: doc(c),
                category: cp.get("dataCategory").cloned(),
                dynamic_format: c
                    .children
                    .iter()
                    .any(|x| x.text.starts_with("formatStringDefinition")),
                name,
            }),
            "partition" => {
                let kind = expr.unwrap_or_default();
                let source = |s: &Node| {
                    let (k, v) = s.text.split_once('=')?;
                    (k.trim() == "source").then(|| raw_expression(s, Some(v.trim().to_string())))
                };
                let m = kind.eq_ignore_ascii_case("m");
                let text = c.children.iter().find_map(source).unwrap_or_default();
                t.partitions.push(ImPartition {
                    part: PowerBiPartition {
                        name,
                        kind,
                        m: if m { text.clone() } else { String::new() },
                        description: doc(c),
                        properties: render_all(&c.children, |x| {
                            !(charteds_own(x) || m && source(x).is_some())
                        }),
                    },
                    source: text,
                    annotations: annotations(c),
                });
            }
            "hierarchy" => {
                let levels = c
                    .children
                    .iter()
                    .filter(|l| l.depth == c.depth + 1)
                    .filter_map(|l| {
                        let (kw, name, _) = object(&l.text)?;
                        (kw == "level").then_some((l, name))
                    })
                    .enumerate()
                    .map(|(i, (l, name))| {
                        let lp = props(l);
                        let ordinal = lp
                            .get("ordinal")
                            .and_then(|o| o.parse().ok())
                            .unwrap_or(i as i64);
                        let column = lp.get("column").map(|c| take_name(c).0).unwrap_or_default();
                        (ordinal, name, column)
                    })
                    .collect();
                t.hierarchies.push(ImHierarchy {
                    lineage: cp.get("lineageTag").cloned(),
                    description: doc(c),
                    hidden: cp.contains_key("isHidden"),
                    folder: cp.get("displayFolder").cloned(),
                    levels,
                    name,
                })
            }
            _ => {}
        }
    }
    t
}

/// A `calculationGroup` and its `calculationItem`s, in ordinal order.
fn tmdl_calculation_group(n: &Node) -> CalculationGroup {
    let p = props(n);
    let mut items: Vec<(i64, CalculationItem)> = Vec::new();
    for (i, c) in n
        .children
        .iter()
        .filter(|c| c.depth == n.depth + 1)
        .enumerate()
    {
        let Some((kw, name, expr)) = object(&c.text) else {
            continue;
        };
        if kw != "calculationItem" {
            continue;
        }
        let cp = props(c);
        let format_string = c
            .children
            .iter()
            .filter(|x| x.depth == c.depth + 1)
            .find_map(|x| {
                let (k, v) = x.text.split_once('=')?;
                (k.trim() == "formatStringDefinition")
                    .then(|| expression_of(x, Some(v.trim().to_string())))
            });
        let ordinal = cp
            .get("ordinal")
            .and_then(|o| o.parse().ok())
            .unwrap_or(i as i64);
        items.push((
            ordinal,
            CalculationItem {
                name,
                expression: expression_of(c, expr),
                format_string,
                description: doc(c),
            },
        ));
    }
    items.sort_by_key(|(o, _)| *o);
    CalculationGroup {
        precedence: p
            .get("precedence")
            .and_then(|x| x.parse().ok())
            .unwrap_or(0),
        items: items.into_iter().map(|(_, it)| it).collect(),
    }
}

/// A model.bim `calculationGroup`.
fn bim_calculation_group(g: &serde_json::Value) -> CalculationGroup {
    let mut items: Vec<(i64, CalculationItem)> = g
        .get("calculationItems")
        .and_then(|a| a.as_array())
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, it)| {
            let text = |k: &str| it.get(k).and_then(|v| v.as_str()).map(str::to_string);
            (
                it.get("ordinal")
                    .and_then(|o| o.as_i64())
                    .unwrap_or(i as i64),
                CalculationItem {
                    name: text("name").unwrap_or_default(),
                    expression: lines_or_text(it.get("expression")),
                    format_string: it
                        .get("formatStringDefinition")
                        .map(|f| lines_or_text(f.get("expression"))),
                    description: text("description"),
                },
            )
        })
        .collect();
    items.sort_by_key(|(o, _)| *o);
    CalculationGroup {
        precedence: g.get("precedence").and_then(|p| p.as_i64()).unwrap_or(0) as i32,
        items: items.into_iter().map(|(_, it)| it).collect(),
    }
}

fn tmdl_relationship(n: &Node, name: String) -> ImRelationship {
    let p = props(n);
    ImRelationship {
        name,
        from: dotted(p.get("fromColumn").map(String::as_str).unwrap_or_default()),
        to: dotted(p.get("toColumn").map(String::as_str).unwrap_or_default()),
        active: p.get("isActive").is_none_or(|v| v != "false"),
        both: p
            .get("crossFilteringBehavior")
            .is_some_and(|v| v == "bothDirections"),
        from_many: p.get("fromCardinality").is_none_or(|v| v == "many"),
        to_many: p.get("toCardinality").is_some_and(|v| v == "many"),
    }
}

fn tmdl_role(n: &Node, name: String) -> ImRole {
    let p = props(n);
    let mut r = ImRole {
        name,
        id: annotations(n).remove("chartedId"),
        description: doc(n),
        permission: p.get("modelPermission").cloned(),
        ..Default::default()
    };
    for c in n.children.iter().filter(|c| c.depth == n.depth + 1) {
        match object(&c.text) {
            Some((kw, member, _)) if kw == "member" => r.members.push(member),
            Some((kw, table, expr)) if kw == "tablePermission" => {
                let e = expression_of(c, expr);
                if !e.trim().is_empty() {
                    r.filters.push((table, e));
                }
            }
            _ => {}
        }
    }
    r
}

/// Reads TMDL files (paths relative to the `definition` folder, and their text).
fn read_tmdl(files: &BTreeMap<String, String>) -> Sm {
    let mut sm = Sm::default();
    for (path, text) in files {
        if !path.ends_with(".tmdl") {
            continue;
        }
        let nodes = parse_tree(text);
        let mut keep = |key: &str, word: &str, nodes: &[Node]| {
            let text = render_all(nodes, |n| n.text.split_whitespace().next() == Some(word));
            if !text.is_empty() {
                let v = sm.powerbi.entry(key).or_insert_with(|| "".into());
                let had = v.as_str().unwrap_or_default();
                *v = format!("{had}{}{text}", if had.is_empty() { "" } else { "\n" }).into();
            }
        };
        keep(kept::DATA_SOURCES, "dataSource", &nodes);
        keep(kept::QUERY_GROUPS, "queryGroup", &nodes);
        for n in nodes.iter().filter(|n| n.text.starts_with("model ")) {
            keep(kept::DATA_SOURCES, "dataSource", &n.children);
            keep(kept::QUERY_GROUPS, "queryGroup", &n.children);
        }
        for n in nodes {
            if n.text.split_whitespace().next() == Some("database")
                && let Some(level) = props(&n)
                    .get("compatibilityLevel")
                    .and_then(|v| v.parse::<u64>().ok())
            {
                sm.keep_level(level);
            }
            let Some((kw, name, expr)) = object(&n.text) else {
                continue;
            };
            match kw.as_str() {
                "model" => {
                    sm.description = doc(&n);
                    let p = props(&n);
                    sm.culture = p.get("culture").cloned();
                    for key in kept::MODEL_PROPERTIES {
                        if let Some(v) = p.get(*key) {
                            sm.powerbi.insert(key.to_string(), v.clone().into());
                        }
                    }
                    for c in &n.children {
                        if let Some((k, name, _)) = object(&c.text) {
                            match k.as_str() {
                                "ref" => {
                                    let (what, rest) = c.text["ref".len()..]
                                        .trim()
                                        .split_once(char::is_whitespace)
                                        .unwrap_or(("", ""));
                                    match what {
                                        "table" => sm.order.push(take_name(rest).0),
                                        "role" => sm.role_order.push(take_name(rest).0),
                                        _ => {}
                                    }
                                }
                                "role" => sm.roles.push(tmdl_role(c, name)),
                                "perspective" | "culture" => sm.other.push((k, name)),
                                _ => {}
                            }
                        }
                    }
                }
                "table" => sm.tables.push(tmdl_table(&n, name)),
                "relationship" => sm.relationships.push(tmdl_relationship(&n, name)),
                "role" => sm.roles.push(tmdl_role(&n, name)),
                // Desktop writes `ref role` at the top of model.tmdl.
                "ref" if name == "role" => {
                    let rest = n.text["ref".len()..].trim_start()["role".len()..].trim();
                    sm.role_order.push(take_name(rest).0);
                }
                "expression" => {
                    sm.expressions.push(ImExpression {
                        name,
                        expression: raw_expression(&n, expr),
                        description: doc(&n),
                        lineage: props(&n).remove("lineageTag"),
                        properties: render_all(&n.children, |c| !charteds_own(c)),
                        annotations: annotations(&n),
                    });
                }
                // A culture is only lost when it translates names; Desktop writes one
                // with just its linguistic schema into every project.
                "cultureInfo" | "culture"
                    if !n
                        .children
                        .iter()
                        .any(|c| c.text.trim_start().starts_with("translations")) => {}
                "perspective" | "cultureInfo" | "culture" => {
                    sm.other.push((kw.replace("cultureInfo", "culture"), name))
                }
                _ => {}
            }
        }
    }
    sm
}

// --- TMSL (model.bim) -----------------------------------------------------------------

/// Text that TMSL may store as one string or as an array of lines.
fn lines_or_text(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Array(a)) => a
            .iter()
            .filter_map(|l| l.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn bim_annotations(v: &serde_json::Value) -> BTreeMap<String, String> {
    v.get("annotations")
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some((
                        x.get("name")?.as_str()?.to_string(),
                        lines_or_text(x.get("value")),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn read_bim(text: &str) -> Result<Sm, String> {
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("model.bim isn't valid JSON: {e}"))?;
    let m = v.get("model").unwrap_or(&v);
    let s = |x: &serde_json::Value, k: &str| x.get(k).and_then(|v| v.as_str()).map(str::to_string);
    let b = |x: &serde_json::Value, k: &str| x.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let arr = |x: &serde_json::Value, k: &str| {
        x.get(k)
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
    };
    let mut sm = Sm {
        name: s(&v, "name").unwrap_or_default(),
        description: s(m, "description"),
        culture: s(m, "culture"),
        ..Default::default()
    };
    if let Some(l) = v.get("compatibilityLevel").and_then(|l| l.as_u64()) {
        sm.keep_level(l);
    }
    for key in kept::MODEL_PROPERTIES {
        if let Some(x) = s(m, key) {
            sm.powerbi.insert(key.to_string(), x.into());
        }
    }
    let mut lost: Vec<(String, String)> = Vec::new();
    // Notes the settings an object lost under its name.
    let mut noted = |object: String, keys: Vec<String>| {
        lost.extend(keys.into_iter().map(|k| (object.clone(), k)));
    };
    for (list, key, word, id) in [
        ("queryGroups", kept::QUERY_GROUPS, "queryGroup", "folder"),
        ("dataSources", kept::DATA_SOURCES, "dataSource", "name"),
    ] {
        let mut text = String::new();
        for g in arr(m, list) {
            let n = s(&g, id).or(s(&g, "name")).unwrap_or_default();
            let kind = s(&g, "type").map(|t| format!(" = {t}")).unwrap_or_default();
            let mut keys = Vec::new();
            let body = kept::from_json(&g, &[id, "name", "type"], 1, &mut keys);
            text.push_str(&format!("{word} {}{kind}\n{body}", crate::name(&n)));
            noted(n, keys);
        }
        if !text.is_empty() {
            sm.powerbi
                .insert(key.into(), text.trim_end_matches('\n').into());
        }
    }
    for t in arr(m, "tables") {
        let mut it = ImTable {
            name: s(&t, "name").unwrap_or_default(),
            lineage: s(&t, "lineageTag"),
            description: s(&t, "description"),
            hidden: b(&t, "isHidden"),
            date_table: s(&t, "dataCategory").is_some_and(|c| c == "Time"),
            annotations: bim_annotations(&t),
            auto_date: b(&t, "showAsVariationsOnly"),
            calculation_group: t.get("calculationGroup").map(bim_calculation_group),
            refresh_policy: t.get("refreshPolicy").map(|p| {
                let mut keys = Vec::new();
                let body = kept::from_json(p, &[], 1, &mut keys);
                noted(s(&t, "name").unwrap_or_default(), keys);
                format!("refreshPolicy\n{}", body.trim_end_matches('\n'))
            }),
            hierarchies: arr(&t, "hierarchies")
                .iter()
                .map(|h| ImHierarchy {
                    name: s(h, "name").unwrap_or_default(),
                    lineage: s(h, "lineageTag"),
                    description: s(h, "description"),
                    hidden: b(h, "isHidden"),
                    folder: s(h, "displayFolder"),
                    levels: arr(h, "levels")
                        .iter()
                        .enumerate()
                        .map(|(i, l)| {
                            (
                                l.get("ordinal")
                                    .and_then(|o| o.as_i64())
                                    .unwrap_or(i as i64),
                                s(l, "name").unwrap_or_default(),
                                s(l, "column").unwrap_or_default(),
                            )
                        })
                        .collect(),
                })
                .collect(),
            ..Default::default()
        };
        for c in arr(&t, "columns") {
            let kind = s(&c, "type").unwrap_or_default();
            it.columns.push(ImColumn {
                name: s(&c, "name").unwrap_or_default(),
                lineage: s(&c, "lineageTag"),
                data_type: s(&c, "dataType").unwrap_or_else(|| "string".into()),
                source_column: s(&c, "sourceColumn"),
                expression: (kind == "calculated").then(|| lines_or_text(c.get("expression"))),
                hidden: b(&c, "isHidden"),
                key: b(&c, "isKey"),
                format: s(&c, "formatString"),
                folder: s(&c, "displayFolder"),
                category: s(&c, "dataCategory"),
                summarize: s(&c, "summarizeBy"),
                sort_by: s(&c, "sortByColumn"),
                description: s(&c, "description"),
                annotations: bim_annotations(&c),
                row_number: kind == "rowNumber",
                dates: arr(&c, "variations")
                    .iter()
                    .find_map(|v| s(v.get("defaultHierarchy")?, "table")),
            });
        }
        for me in arr(&t, "measures") {
            it.measures.push(ImMeasure {
                name: s(&me, "name").unwrap_or_default(),
                lineage: s(&me, "lineageTag"),
                expression: lines_or_text(me.get("expression")),
                format: s(&me, "formatString"),
                folder: s(&me, "displayFolder"),
                hidden: b(&me, "isHidden"),
                description: s(&me, "description"),
                category: s(&me, "dataCategory"),
                dynamic_format: me.get("formatStringDefinition").is_some(),
            });
        }
        for p in arr(&t, "partitions") {
            let src = p.get("source").cloned().unwrap_or_default();
            let mut keys = Vec::new();
            let mut part = kept::partition_from_json(&p, &mut keys);
            noted(it.name.clone(), keys);
            part.properties = kept::without(&part.properties, "chartedQuery");
            it.partitions.push(ImPartition {
                part,
                source: lines_or_text(src.get("expression").or(src.get("query"))),
                annotations: bim_annotations(&p),
            });
        }
        sm.tables.push(it);
    }
    for r in arr(m, "relationships") {
        sm.relationships.push(ImRelationship {
            name: s(&r, "name").unwrap_or_default(),
            from: (
                s(&r, "fromTable").unwrap_or_default(),
                s(&r, "fromColumn").unwrap_or_default(),
            ),
            to: (
                s(&r, "toTable").unwrap_or_default(),
                s(&r, "toColumn").unwrap_or_default(),
            ),
            active: r.get("isActive").and_then(|v| v.as_bool()).unwrap_or(true),
            both: s(&r, "crossFilteringBehavior").is_some_and(|v| v == "bothDirections"),
            from_many: s(&r, "fromCardinality").is_none_or(|v| v == "many"),
            to_many: s(&r, "toCardinality").is_some_and(|v| v == "many"),
        });
    }
    for e in arr(m, "expressions") {
        let mut keys = Vec::new();
        let properties = kept::from_json(
            &e,
            &["name", "kind", "expression", "description", "modifiedTime"],
            0,
            &mut keys,
        );
        noted(s(&e, "name").unwrap_or_default(), keys);
        sm.expressions.push(ImExpression {
            name: s(&e, "name").unwrap_or_default(),
            expression: lines_or_text(e.get("expression")),
            description: Some(lines_or_text(e.get("description"))).filter(|d| !d.is_empty()),
            lineage: s(&e, "lineageTag"),
            properties: kept::without(&properties, "chartedQuery"),
            annotations: bim_annotations(&e),
        });
    }
    for r in arr(m, "roles") {
        sm.roles.push(ImRole {
            name: s(&r, "name").unwrap_or_default(),
            id: bim_annotations(&r).remove("chartedId"),
            description: s(&r, "description"),
            permission: s(&r, "modelPermission"),
            members: arr(&r, "members")
                .iter()
                .filter_map(|x| s(x, "memberName"))
                .collect(),
            filters: arr(&r, "tablePermissions")
                .iter()
                .filter_map(|p| {
                    let e = lines_or_text(p.get("filterExpression"));
                    (!e.trim().is_empty()).then(|| (s(p, "name").unwrap_or_default(), e))
                })
                .collect(),
        });
    }
    for (k, kind) in [("perspectives", "perspective"), ("cultures", "culture")] {
        for x in arr(m, k) {
            if kind == "culture" && x.get("translations").is_none() {
                continue;
            }
            sm.other
                .push((kind.into(), s(&x, "name").unwrap_or_default()));
        }
    }
    sm.lost = lost;
    Ok(sm)
}

// --- Into charted ---------------------------------------------------------------

fn data_type(t: &str, format: Option<&str>) -> DataType {
    match t.to_ascii_lowercase().as_str() {
        "int64" => DataType::Int64,
        "double" => DataType::Double,
        "decimal" => DataType::Decimal,
        "boolean" => DataType::Boolean,
        "binary" => DataType::Binary,
        // Power BI has one date/time type; the format says whether times are shown.
        "datetime" => match format {
            // Its name has an h.
            Some(f) if f.eq_ignore_ascii_case("Short Date") => DataType::Date,
            Some(f)
                if f.contains('h') || f.contains('H') || f.eq_ignore_ascii_case("General Date") =>
            {
                DataType::DateTime
            }
            _ => DataType::Date,
        },
        _ => DataType::String,
    }
}

fn summarize(s: Option<&str>) -> Summarize {
    match s.map(str::to_ascii_lowercase).as_deref() {
        Some("none") => Summarize::None,
        Some("sum") => Summarize::Sum,
        Some("average") => Summarize::Average,
        Some("min") => Summarize::Min,
        Some("max") => Summarize::Max,
        Some("count") => Summarize::Count,
        Some("distinctcount") => Summarize::DistinctCount,
        _ => Summarize::Default,
    }
}

/// A DuckDB table name for a model table.
fn source_name(name: &str, taken: &[String]) -> String {
    let base: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_string();
    let base = if base.is_empty() {
        "table".to_string()
    } else {
        base
    };
    let mut out = base.clone();
    let mut k = 2;
    while taken.contains(&out) {
        out = format!("{base}_{k}");
        k += 1;
    }
    out
}

/// The parameter values M queries refer to (`SourceFolder = "C:\data\" meta [...]`).
fn parameters(sm: &Sm) -> BTreeMap<String, String> {
    sm.expressions
        .iter()
        .filter(|e| {
            e.expression.contains("IsParameterQuery=true")
                || e.expression.contains("IsParameterQuery = true")
        })
        .filter_map(|e| {
            let v = e.expression.split(" meta ").next()?.trim();
            Some((e.name.clone(), mquery::string_literal(v)?))
        })
        .collect()
}

/// What Power BI has besides the M of an imported query, unless it's what an export
/// writes anyway (`standard`).
fn parts_of(
    name: Option<String>,
    description: Option<String>,
    properties: String,
    standard: &str,
) -> Option<PowerBiParts> {
    (name.is_some() || description.is_some() || properties != standard).then_some(PowerBiParts {
        name,
        description,
        properties,
    })
}

/// Gives a kept query the columns its table expects of it.
fn set_columns(source: &mut Source, table: &[Column]) {
    let Source::PowerQuery { columns, .. } = source else {
        return;
    };
    columns.clear();
    for c in table {
        if let ColumnKind::Data { source_column } = &c.kind
            && !columns
                .iter()
                .any(|(n, _)| n.eq_ignore_ascii_case(source_column))
        {
            columns.push((source_column.clone(), c.data_type));
        }
    }
}

/// M that charted keeps without running it.
fn keep_m(m: &str) -> Source {
    Source::PowerQuery {
        m: m.to_string(),
        snapshot: None,
        columns: Vec::new(),
        partitions: Vec::new(),
    }
}

/// Whether a table is, by its name or its marks, one Desktop made for a date column.
fn is_local_dates(t: &ImTable) -> bool {
    t.auto_date
        || t.name.starts_with(autodates::LOCAL)
        || t.annotations.contains_key(autodates::IS_LOCAL)
}

/// Sorts out Power BI's automatic date tables: those that are what Desktop makes stay,
/// last and hidden, with their relationship as it must be; the template goes. Returns
/// what is wrong with the others, which go too: (column or table, reason).
fn auto_dates(sm: &mut Sm, tables: &mut Vec<ImTable>) -> Vec<(String, String)> {
    let mut wrong: Vec<(String, String)> = Vec::new();
    tables.retain(|t| {
        !(t.name.starts_with(autodates::TEMPLATE)
            || t.annotations.contains_key(autodates::IS_TEMPLATE))
    });
    let local: Vec<String> = tables
        .iter()
        .filter(|t| is_local_dates(t))
        .map(|t| t.name.clone())
        .collect();
    let named = |(t, c): &(String, String)| format!("{t}[{c}]");
    // The date columns that have one, whose table may be missing.
    let mut owners: Vec<((String, String), String)> = Vec::new();
    for t in tables.iter().filter(|t| !is_local_dates(t)) {
        for c in &t.columns {
            if let Some(d) = &c.dates {
                owners.push(((t.name.clone(), c.name.clone()), d.clone()));
            }
        }
    }
    for r in &sm.relationships {
        if (r.to.0.starts_with(autodates::LOCAL) || local.contains(&r.to.0))
            && !owners.iter().any(|(_, d)| *d == r.to.0)
        {
            owners.push((r.from.clone(), r.to.0.clone()));
        }
    }
    let mut kept: Vec<String> = Vec::new();
    let mut behind: Vec<(String, String)> = Vec::new();
    for t in tables.iter().filter(|t| is_local_dates(t)) {
        let relationship = sm.relationships.iter().find(|r| r.to.0 == t.name);
        let holds = |table: &str, column: &str| {
            tables.iter().any(|t| {
                t.name == table
                    && !is_local_dates(t)
                    && (t.columns.iter()).any(|c| c.name == column && !c.row_number)
            })
        };
        let calendar = match t.partitions.as_slice() {
            [p] => {
                p.part.kind.eq_ignore_ascii_case("calculated") && autodates::is_calendar(&p.source)
            }
            _ => false,
        };
        let reason = match relationship {
            _ if !calendar => "its hidden date table isn't the calendar Power BI makes",
            None => "no relationship leads to its hidden date table",
            Some(r)
                if !holds(&r.from.0, &r.from.1) || !t.columns.iter().any(|c| c.name == r.to.1) =>
            {
                "the relationship to its hidden date table names a column that isn't there"
            }
            Some(r) if behind.contains(&r.from) => "it has another hidden date table already",
            Some(_) if kept.len() >= autodates::MOST => {
                "charted reads the hidden date tables of the first 300 date columns"
            }
            Some(r) => {
                behind.push(r.from.clone());
                kept.push(t.name.clone());
                continue;
            }
        };
        let owner = owners.iter().find(|(_, d)| *d == t.name);
        let name = owner.map_or_else(|| t.name.clone(), |(c, _)| named(c));
        wrong.push((name, reason.into()));
    }
    for (c, d) in &owners {
        if !tables.iter().any(|t| t.name == *d) {
            wrong.push((named(c), "its hidden date table isn't in the file".into()));
        }
    }
    let culture = sm.culture.as_deref();
    tables.retain(|t| !is_local_dates(t) || kept.contains(&t.name));
    for t in tables.iter_mut().filter(|t| is_local_dates(t)) {
        t.auto_date = true;
        t.hidden = true;
        t.date_table = false;
        t.measures.clear();
        for c in &mut t.columns {
            c.hidden = true;
            if let Some(e) = c
                .expression
                .as_deref()
                .and_then(|e| autodates::in_language(e, culture))
            {
                c.expression = Some(e);
            }
        }
    }
    tables.sort_by_key(|t| t.auto_date);
    // Relationships of tables that went go with them.
    let gone = |t: &String| {
        !kept.contains(t)
            && (local.contains(t)
                || t.starts_with(autodates::LOCAL)
                || t.starts_with(autodates::TEMPLATE))
    };
    sm.relationships
        .retain(|r| !gone(&r.to.0) && !gone(&r.from.0));
    for r in &mut sm.relationships {
        if kept.contains(&r.to.0) {
            (r.from_many, r.to_many, r.both, r.active) = (true, false, false, true);
        }
    }
    wrong
}

fn into_charted(mut sm: Sm, project_name: &str) -> Imported {
    // Objects without a lineage tag get ids made from their names, so importing the
    // same files twice gives the same ids.
    let counter = std::cell::Cell::new(0u64);
    let new_id = || {
        counter.set(counter.get() + 1);
        uuid::Uuid::new_v5(
            &uuid::Uuid::NAMESPACE_OID,
            format!("{project_name}/{}", counter.get()).as_bytes(),
        )
        .to_string()
    };
    let mut skipped = Vec::new();
    let mut skip = |code: SkipCode, kind: &str, name: String, reason: &str| {
        skipped.push(Skipped {
            kind: kind.into(),
            name,
            reason: reason.into(),
            code,
        })
    };
    let mut params = parameters(&sm);
    let mut model = Model {
        name: if sm.name.is_empty() || sm.name == "Model" {
            project_name.to_string()
        } else {
            sm.name.clone()
        },
        description: sm.description.clone(),
        ..Default::default()
    };
    if !sm.powerbi.is_empty() {
        model
            .extras
            .insert("powerbi".into(), sm.powerbi.clone().into());
    }
    let mut queries: Vec<Query> = Vec::new();
    // Queries read from M, whose references name other queries rather than give ids, and
    // that M.
    let mut by_name: BTreeMap<String, String> = BTreeMap::new();
    let mut taken: Vec<String> = Vec::new();
    let mut tables = sm.tables.clone();
    if !sm.order.is_empty() {
        tables.sort_by_key(|t| {
            sm.order
                .iter()
                .position(|o| *o == t.name)
                .unwrap_or(usize::MAX)
        });
    }
    for (name, reason) in auto_dates(&mut sm, &mut tables) {
        skip(
            SkipCode::AutoDateTable,
            "date hierarchy",
            name,
            &format!("{reason}, so .[Month] and the like of it can't be read"),
        );
    }
    for t in &tables {
        let id = t.lineage.clone().unwrap_or_else(&new_id);
        // The query: charted's own (annotation), or one understood from M.
        let partition = t.partitions.first();
        let own: Option<Query> = partition
            .and_then(|p| p.annotations.get("chartedQuery"))
            .or_else(|| t.annotations.get("chartedQuery"))
            .and_then(|j| serde_json::from_str(j).ok());
        // charted loads a table with one query: several partitions, or one that isn't M,
        // stay as they are.
        let is = |p: &ImPartition, kind: &str| p.part.kind.eq_ignore_ascii_case(kind);
        let several = t.partitions.len() > 1;
        let mut calculated = None;
        let query_of = |id: Option<String>, source: Source, power_bi: Option<PowerBiParts>| Query {
            id: id.unwrap_or_else(&new_id),
            name: t.name.clone(),
            table: source_name(&t.name, &taken),
            source,
            steps: Vec::new(),
            step_names: Default::default(),
            no_load: false,
            power_bi,
        };
        let kept_id = t.annotations.get("chartedQueryId").cloned();
        let query = match (own, partition) {
            // A calculation group's rows are its items.
            _ if t.calculation_group.is_some() => {
                let g = t.calculation_group.as_ref().expect("a calculation group");
                calculated = Some(CalculatedTable {
                    expression: calculation_group_expression(g),
                    language: ExpressionLanguage::Dax,
                });
                None
            }
            (own, Some(p)) if several || own.is_none() && !is(p, "m") && !is(p, "calculated") => {
                let what = if several {
                    format!(
                        "it has {} partitions, which charted doesn't load",
                        t.partitions.len()
                    )
                } else {
                    format!("it has {} partition, which charted doesn't load", {
                        let k = &p.part.kind;
                        let an = k.starts_with(['a', 'e', 'i', 'o', 'u']);
                        format!("{} {k}", if an { "an" } else { "a" })
                    })
                };
                skip(
                    SkipCode::PartitionsKept,
                    "query",
                    t.name.clone(),
                    &format!("{what}, {NO_DATA}; an export has them as they were"),
                );
                let source = Source::PowerQuery {
                    m: String::new(),
                    snapshot: None,
                    columns: Vec::new(),
                    partitions: t.partitions.iter().map(|p| p.part.clone()).collect(),
                };
                Some(query_of(kept_id, source, None))
            }
            (Some(q), _) => Some(q),
            (None, Some(p)) if is(p, "m") => {
                let parts = parts_of(
                    Some(p.part.name.clone()).filter(|n| *n != t.name),
                    p.part.description.clone(),
                    p.part.properties.clone(),
                    "mode: import",
                );
                match mquery::to_query(&p.source, &params) {
                    Ok((source, steps)) => {
                        if p.source.contains("RealRows = (")
                            && mquery::template_rows(&p.source).is_some()
                        {
                            skip(
                                SkipCode::Other,
                                "query",
                                t.name.clone(),
                                "the template's sample rows came in; where it reads the real ones isn't kept",
                            );
                        }
                        let q = Query {
                            steps,
                            ..query_of(None, source, parts)
                        };
                        by_name.insert(q.id.clone(), p.source.clone());
                        Some(q)
                    }
                    Err(why) => {
                        skip(
                            SkipCode::QueryKept,
                            "query",
                            t.name.clone(),
                            &format!(
                                "charted can't run its Power Query ({why}), {NO_DATA}; an export has the query as it was"
                            ),
                        );
                        Some(query_of(kept_id, keep_m(&p.source), parts))
                    }
                }
            }
            (None, Some(p)) => {
                // Field parameters (rows of NAMEOF) and what-if parameters
                // (GENERATESERIES) are calculated tables too.
                let lines: Vec<&str> = p.source.lines().map(str::trim_end).collect();
                calculated = Some(CalculatedTable {
                    expression: lines.join("\n").trim().to_string(),
                    language: ExpressionLanguage::Dax,
                });
                None
            }
            (None, None) => None,
        };
        // Columns the query itself types as date/time (`type datetime`).
        let timed: Vec<String> = query
            .iter()
            .flat_map(|q| &q.steps)
            .flat_map(|s| match s {
                Step::ChangeTypes { columns } => columns
                    .iter()
                    .filter(|(_, t)| matches!(t, DataType::DateTime | DataType::DateTimeTz))
                    .map(|(c, _)| c.clone())
                    .collect(),
                _ => vec![],
            })
            .collect();
        let source = match (&query, &calculated) {
            (Some(q), _) => q.table.clone(),
            (None, Some(_)) => calculated_table_source(&id),
            (None, None) => source_name(&t.name, &taken),
        };
        taken.push(source.clone());
        let mut columns: Vec<Column> = Vec::new();
        for c in &t.columns {
            if c.row_number {
                continue;
            }
            columns.push(Column {
                id: c.lineage.clone().unwrap_or_else(&new_id),
                name: c.name.clone(),
                data_type: c
                    .annotations
                    .get("chartedDataType")
                    .and_then(|d| serde_json::from_value(serde_json::Value::String(d.clone())).ok())
                    .unwrap_or_else(|| match data_type(&c.data_type, c.format.as_deref()) {
                        // Without a format, Power BI shows the time a query gives.
                        DataType::Date
                            if c.format.is_none()
                                && timed.contains(c.source_column.as_ref().unwrap_or(&c.name)) =>
                        {
                            DataType::DateTime
                        }
                        t => t,
                    }),
                kind: match &c.expression {
                    Some(e) => ColumnKind::Calculated {
                        expression: e.clone(),
                        language: ExpressionLanguage::Dax,
                    },
                    // A calculation group's Name and Ordinal are its rows' Value1 and
                    // Value2.
                    None if t.calculation_group.is_some() => ColumnKind::Data {
                        source_column: match c.source_column.as_deref() {
                            Some("Ordinal") => "Value2",
                            _ => "Value1",
                        }
                        .into(),
                    },
                    // A calculated table's columns name their result column, as
                    // `[Name]` or `Table[Name]`.
                    None if calculated.is_some() => ColumnKind::Data {
                        source_column: c
                            .source_column
                            .as_deref()
                            .and_then(|s| s.strip_suffix(']'))
                            .and_then(|s| s.rsplit_once('['))
                            .map(|(_, n)| n.replace("]]", "]"))
                            .unwrap_or_else(|| c.name.clone()),
                    },
                    None => ColumnKind::Data {
                        source_column: c.source_column.clone().unwrap_or_else(|| c.name.clone()),
                    },
                },
                description: c.description.clone(),
                format_string: c.format.clone().filter(|f| {
                    !(f == "Short Date" && c.annotations.contains_key("chartedDefaultFormat"))
                }),
                summarize_by: summarize(c.summarize.as_deref()),
                data_category: c.category.clone(),
                sort_by: None,
                display_folder: c.folder.clone(),
                hidden: c.hidden,
                // The date has the key of a date table in Power BI, whichever charted's is.
                is_key: (c.annotations.get("chartedKey")).map_or(c.key, |k| k == "true"),
                extras: c
                    .annotations
                    .get("chartedGroup")
                    .and_then(|g| serde_json::from_str::<serde_json::Value>(g).ok())
                    .map(|g| [("charted".to_string(), serde_json::json!({ "group": g }))].into())
                    .unwrap_or_default(),
            });
        }
        if let Some(mut q) = query {
            set_columns(&mut q.source, &columns);
            queries.push(q);
        }
        // Sort-by columns by name, now that every column has an id.
        for c in &t.columns {
            if let Some(by) = &c.sort_by {
                let target = columns.iter().find(|x| x.name == *by).map(|x| x.id.clone());
                if let Some(col) = columns.iter_mut().find(|x| x.name == c.name) {
                    col.sort_by = target;
                }
            }
        }
        let measures = t
            .measures
            .iter()
            .map(|m| {
                if m.dynamic_format {
                    skip(SkipCode::DynamicFormat, "measure", format!("{}[{}]", t.name, m.name), "dynamic format strings aren't supported; the measure keeps its static format");
                }
                let mut out = Measure {
                    id: m.lineage.clone().unwrap_or_else(&new_id),
                    name: m.name.clone(),
                    expression: m.expression.clone(),
                    language: ExpressionLanguage::Dax,
                    description: m.description.clone(),
                    format_string: m.format.clone(),
                    display_folder: m.folder.clone(),
                    hidden: m.hidden,
                    extras: Default::default(),
                };
                out.set_data_category(m.category.clone());
                out
            })
            .collect();
        let mut hierarchies: Vec<Hierarchy> = Vec::new();
        for h in &t.hierarchies {
            let mut levels = h.levels.clone();
            levels.sort_by_key(|l| l.0);
            let mut out = Vec::new();
            for (_, level, column) in &levels {
                match columns.iter().find(|c| c.name == *column) {
                    Some(c) if !out.iter().any(|l: &Level| l.column == c.id) => out.push(Level {
                        name: if level.is_empty() {
                            column.clone()
                        } else {
                            level.clone()
                        },
                        column: c.id.clone(),
                    }),
                    _ => skip(
                        SkipCode::HierarchyLevel,
                        "hierarchy level",
                        format!("{}[{}].{}", t.name, h.name, level),
                        "its column wasn't imported",
                    ),
                }
            }
            if out.is_empty() {
                continue;
            }
            hierarchies.push(Hierarchy {
                id: h.lineage.clone().unwrap_or_else(&new_id),
                name: h.name.clone(),
                description: h.description.clone(),
                levels: out,
                hidden: h.hidden,
                display_folder: h.folder.clone(),
                extras: Default::default(),
            });
        }
        model.tables.push(Table {
            id,
            name: t.name.clone(),
            description: t.description.clone(),
            source,
            columns,
            measures,
            hierarchies,
            hidden: t.hidden,
            is_date_table: t.date_table,
            calculation_group: t.calculation_group.clone(),
            calculated,
            extras: match (t.auto_date, &t.refresh_policy) {
                (true, _) => Some(serde_json::json!({ (AUTO_DATE): true })),
                (_, Some(p)) => Some(serde_json::json!({ kept::REFRESH_POLICY: p })),
                _ => None,
            }
            .map(|p| ("powerbi".to_string(), p))
            .into_iter()
            .collect(),
        });
    }
    // Queries that load no table: those that feed others, functions and parameters.
    for e in &sm.expressions {
        // The folder charted's own queries read from: written anew by an export.
        if e.lineage.as_deref() == Some(kept::FOLDER_TAG) {
            continue;
        }
        let own: Option<Query> = e
            .annotations
            .get("chartedQuery")
            .and_then(|j| serde_json::from_str(j).ok());
        if let Some(q) = own {
            queries.push(q);
            continue;
        }
        let mut q = Query {
            id: e
                .annotations
                .get("chartedQueryId")
                .cloned()
                .unwrap_or_else(&new_id),
            name: e.name.clone(),
            table: source_name(&e.name, &taken),
            source: keep_m(&e.expression),
            steps: Vec::new(),
            step_names: Default::default(),
            no_load: true,
            power_bi: parts_of(
                None,
                e.description.clone(),
                e.properties.clone(),
                "annotation PBI_ResultType = Table",
            ),
        };
        taken.push(q.table.clone());
        // charted reads a text parameter's value where queries use it, and keeps the
        // parameter.
        if !params.contains_key(&e.name) {
            match mquery::to_query(&e.expression, &params) {
                Ok((source, steps)) => {
                    by_name.insert(q.id.clone(), e.expression.clone());
                    q.source = source;
                    q.steps = steps;
                }
                Err(why) => skip(
                    SkipCode::QueryKept,
                    "query",
                    e.name.clone(),
                    &format!(
                        "charted can't run this Power Query ({why}); an export has it as it was"
                    ),
                ),
            }
        }
        queries.push(q);
    }
    // Queries read from M refer to others by name: now every query has its id.
    let ids: BTreeMap<String, String> = queries
        .iter()
        .map(|q| (q.name.clone(), q.id.clone()))
        .collect();
    let mut wait: Vec<(String, String)> = Vec::new();
    for q in queries.iter_mut() {
        if let Source::Reference { query } = &mut q.source
            && by_name.contains_key(&q.id)
        {
            match ids.get(query.as_str()) {
                Some(id) => *query = id.clone(),
                None => wait.push((q.id.clone(), query.clone())),
            }
        }
    }
    // Those that start from a query charted can't run can't run either.
    for k in queries.iter().filter(|q| q.source.is_kept()) {
        for q in &queries {
            if matches!(&q.source, Source::Reference { query } if *query == k.id)
                && by_name.contains_key(&q.id)
            {
                wait.push((q.id.clone(), k.name.clone()));
            }
        }
    }
    while let Some((id, other)) = wait.pop() {
        let Some(i) = queries
            .iter()
            .position(|q| q.id == id && !q.source.is_kept())
        else {
            continue;
        };
        let name = queries[i].name.clone();
        queries[i].source = keep_m(&by_name[&id]);
        queries[i].steps.clear();
        if let Some(t) = model
            .tables
            .iter()
            .find(|t| !queries[i].no_load && t.source == queries[i].table)
        {
            set_columns(&mut queries[i].source, &t.columns);
        }
        for o in &queries {
            if matches!(&o.source, Source::Reference { query } if *query == id)
                && by_name.contains_key(&o.id)
            {
                wait.push((o.id.clone(), name.clone()));
            }
        }
        let no_data = if queries[i].no_load {
            ""
        } else {
            ", so the table has no data here"
        };
        skip(
            SkipCode::QueryKept,
            "query",
            name,
            &format!(
                "it starts from \"{other}\", which charted can't run{no_data}; an export has the query as it was"
            ),
        );
    }
    for (object, setting) in &sm.lost {
        skip(
            SkipCode::Other,
            "setting",
            object.clone(),
            &format!("its {setting} setting wasn't kept, so an export won't have it"),
        );
    }
    // Paths in charted's own queries start from its own folder parameter, whatever name
    // the export gave it.
    if let Some(folder) = sm
        .expressions
        .iter()
        .find(|e| e.lineage.as_deref() == Some(kept::FOLDER_TAG))
        .and_then(|e| params.get(&e.name).cloned())
    {
        params.insert("SourceFolder".into(), folder);
    }
    for r in &sm.relationships {
        let find = |(tn, cn): &(String, String)| {
            let t = model.tables.iter().find(|t| t.name == *tn)?;
            let c = t.columns.iter().find(|c| c.name == *cn)?;
            Some((t.id.clone(), c.id.clone()))
        };
        match (find(&r.from), find(&r.to)) {
            (Some((ft, fc)), Some((tt, tc))) => model.relationships.push(Relationship {
                id: if r.name.is_empty() {
                    new_id()
                } else {
                    r.name.clone()
                },
                from_table: ft,
                from_column: fc,
                to_table: tt,
                to_column: tc,
                from_cardinality: if r.from_many {
                    Cardinality::Many
                } else {
                    Cardinality::One
                },
                to_cardinality: if r.to_many {
                    Cardinality::Many
                } else {
                    Cardinality::One
                },
                cross_filter: if r.both {
                    CrossFilter::Both
                } else {
                    CrossFilter::Single
                },
                active: r.active,
                extras: Default::default(),
            }),
            _ => skip(
                SkipCode::RelationshipColumn,
                "relationship",
                format!("{}[{}] → {}[{}]", r.from.0, r.from.1, r.to.0, r.to.1),
                "one of its columns wasn't imported",
            ),
        }
    }
    let mut roles = sm.roles.clone();
    roles.sort_by_key(|r| {
        sm.role_order
            .iter()
            .position(|o| *o == r.name)
            .unwrap_or(usize::MAX)
    });
    for r in &roles {
        let mut role = Role {
            id: r.id.clone().unwrap_or_else(&new_id),
            name: r.name.clone(),
            description: r.description.clone(),
            filters: Vec::new(),
            members: r.members.clone(),
            extras: Default::default(),
        };
        for (table, expression) in &r.filters {
            match model.tables.iter().find(|t| t.name == *table) {
                Some(t) => role.filters.push(RoleFilter {
                    table: t.id.clone(),
                    expression: expression.clone(),
                }),
                None => skip(
                    SkipCode::RoleFilterTable,
                    "role filter",
                    format!("{}: {table}", r.name),
                    "its table wasn't imported",
                ),
            }
        }
        if let Some(p) = r.permission.as_ref().filter(|p| *p != "read") {
            role.extras.insert(
                "powerbi".into(),
                serde_json::json!({ "modelPermission": p }),
            );
        }
        model.roles.push(role);
    }
    for (kind, name) in &sm.other {
        let (code, reason) = match kind.as_str() {
            "perspective" => (SkipCode::Perspective, "perspectives aren't supported"),
            _ => (SkipCode::Translation, "translations aren't supported"),
        };
        skip(code, kind, name.clone(), reason);
    }
    Imported {
        model,
        queries,
        skipped,
        parameters: params,
    }
}

/// Reads a semantic model from a PBIP's `definition/` TMDL files (paths relative to
/// that folder).
pub fn from_tmdl(files: &BTreeMap<String, String>, project_name: &str) -> Imported {
    into_charted(read_tmdl(files), project_name)
}

/// Reads a semantic model from `model.bim` (TMSL JSON).
pub fn from_bim(text: &str, project_name: &str) -> Result<Imported, String> {
    Ok(into_charted(read_bim(text)?, project_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_trees() {
        assert_eq!(take_name("'Sales ''24'[x]"), ("Sales '24".into(), "[x]"));
        assert_eq!(
            dotted("'Date Table'.'Order Date'"),
            ("Date Table".into(), "Order Date".into())
        );
        assert_eq!(dotted("Sales.Amount"), ("Sales".into(), "Amount".into()));
        let t = parse_tree(
            "table Sales\n\tlineageTag: abc\n\n\tmeasure 'Total' =\n\t\t\tSUM ( Sales[Amount] )\n\t\t\t+ 1\n\t\tformatString: 0\n\n\tcolumn Amount\n\t\tdataType: double\n",
        );
        assert_eq!(t.len(), 1);
        let table = tmdl_table(&t[0], "Sales".into());
        assert_eq!(table.lineage.as_deref(), Some("abc"));
        assert_eq!(table.measures[0].expression, "SUM ( Sales[Amount] )\n+ 1");
        assert_eq!(table.measures[0].format.as_deref(), Some("0"));
        assert_eq!(table.columns[0].data_type, "double");
    }

    #[test]
    fn hierarchies_from_model_bim() {
        let bim = r#"{"name": "M", "model": {"tables": [{"name": "Product",
            "columns": [{"name": "Category", "dataType": "string", "sourceColumn": "Category"},
                        {"name": "Sub", "dataType": "string", "sourceColumn": "Sub"}],
            "hierarchies": [{"name": "Cats", "lineageTag": "h1", "displayFolder": "F", "isHidden": true,
                "levels": [{"name": "Subcategory", "ordinal": 1, "column": "Sub"},
                           {"name": "Category", "ordinal": 0, "column": "Category"},
                           {"name": "Gone", "ordinal": 2, "column": "Missing"}]}]}]}}"#;
        let im = from_bim(bim, "M").unwrap();
        let t = &im.model.tables[0];
        let h = &t.hierarchies[0];
        assert_eq!((h.id.as_str(), h.name.as_str()), ("h1", "Cats"));
        assert!(h.hidden);
        assert_eq!(h.display_folder.as_deref(), Some("F"));
        let names: Vec<&str> = h.levels.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Category", "Subcategory"]);
        assert_eq!(h.levels[1].column, t.column_by_name("Sub").unwrap().id);
        assert_eq!(im.skipped.len(), 1, "{:?}", im.skipped);
        assert_eq!(im.skipped[0].kind, "hierarchy level");
    }
}
