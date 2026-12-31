//! Compiles a visual's query (grouping columns, values, filters, order) to one DuckDB
//! SELECT with DAX semantics. `interp.rs` is the reference these must agree with.
//!
//! How it works:
//! - The visual's grouping columns are the keys. Every value is lowered to SQL over a
//!   *frame*: a relation with one row per key combination (or, inside an iterator
//!   that needs context transition, per key combination and iterated row).
//! - Every aggregate is computed in a filter context: the keys it is grouped by, the
//!   filters on it and the relationships in force. Each distinct (table, context,
//!   aggregate) becomes a CTE over that table, left-joined many-to-one to the tables it
//!   reaches, grouped by the keys it can reach and filtered by the filters it can
//!   reach. Keys and filters it cannot reach do not affect it (single-direction
//!   propagation), so its value repeats across them.
//! - CALCULATE changes the context: ALL removes keys and filters, filter arguments
//!   replace them, a row context becomes keys (context transition). A measure is
//!   CALCULATE around its expression.
//! - Iterators over plain rows (`SUMX ( Sales, Sales[Qty] * RELATED ( … ) )`) are
//!   aggregates of a row expression. Iterators whose expression needs context
//!   transition get a frame of their own: the outer frame joined to the iterated rows,
//!   with the expression evaluated per row and aggregated back.
//! - The result rows are every combination of the keys' values (existing ones within
//!   a table, crossed between tables), minus rows where every value is blank, like
//!   SUMMARIZECOLUMNS: a value that isn't blank without data shows on every row.
//! - BLANK follows DAX: `+`/`-` treat it as zero unless both sides are blank, DIVIDE by
//!   zero or blank gives the alternate result, counts of nothing are blank.

use charted_dax::{
    AggFunc, Anchor, ArgKind, BinaryOp, Bound, DateOp, FilterArg, InfoFunc, LibFn, Period, Returns,
    ScalarFunc, TableExpr, UnaryOp,
};
use charted_model::{
    Aggregation, ColumnKind, Condition, DataType, DateUnit, FieldRef, FilterKind, FilterOp, Id,
    Model, Projection, RelativePeriod, Table,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::rc::Rc;
use ts_rs::TS;

use crate::graph::Reach;
use crate::quote::{ident, string};
use charted_dax::bind::{to_one, whole_table_columns};

/// The physical storage of the loaded tables, which the model may cast.
pub trait Catalog {
    /// The DuckDB type of a loaded column (as `DataType`), if the column exists.
    fn physical_type(&self, source: &str, column: &str) -> Option<DataType>;
}

impl<F: Fn(&str, &str) -> Option<DataType>> Catalog for F {
    fn physical_type(&self, source: &str, column: &str) -> Option<DataType> {
        self(source, column)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QueryFilter {
    pub field: Projection,
    pub filter: FilterKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "index", rename_all = "camelCase")]
#[ts(export)]
pub enum OrderTarget {
    Group(usize),
    Value(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OrderBy {
    pub target: OrderTarget,
    #[serde(default)]
    pub descending: bool,
}

/// What a visual asks for. Output columns are named `g0…` for groups and `v0…` for
/// values, in this order.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VisualQuery {
    /// Columns to group by (projections whose field is a column).
    #[serde(default)]
    pub groups: Vec<Projection>,
    /// Measures, or columns with an aggregation.
    #[serde(default)]
    pub values: Vec<Projection>,
    #[serde(default)]
    pub filters: Vec<QueryFilter>,
    /// Filters on a value (a measure, or a column with an aggregation) keep the rows of
    /// these groups whose value passes. Empty for the query's own groups. A total or a
    /// subtotal has fewer groups than its visual, and adds up only what the visual shows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub value_groups: Vec<Projection>,
    /// When empty, groups ascend in their sort order.
    #[serde(default)]
    pub order: Vec<OrderBy>,
    #[serde(default)]
    pub limit: Option<u32>,
    /// Also return each group's value as text (`k0…`, after the values), as filters
    /// compare it: selections in a visual become filters on these.
    #[serde(default)]
    pub keys: bool,
    /// Row-level security: rows of these tables, and of the tables that reach them
    /// through many-to-one relationships, are left out unless the condition holds.
    /// Unlike filters, nothing in DAX removes them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub security: Vec<RowFilter>,
}

/// A role's filter on a table: a DAX condition evaluated per row (`[Region] = "North"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RowFilter {
    pub table: Id,
    pub expression: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum CompileError {
    #[error("{0}")]
    Field(String),
    #[error("the measure [{measure}] has an error: {message}")]
    Measure { measure: String, message: String },
    #[error("[{0}] refers to itself through other measures")]
    Circular(String),
    #[error(
        "there is more than one active path between '{from}' and '{to}'; deactivate one of the relationships"
    )]
    Ambiguous { from: String, to: String },
    #[error("{0} isn't supported yet")]
    Unsupported(String),
    /// Its SQL would be more than `MAX_SQL`.
    #[error(
        "this formula is too large to work out. Split it into smaller measures, or use fewer variables that build on one another"
    )]
    TooLarge,
}

/// The longest SQL a value may come to where it can't be shared (`Compiler::shared`). It is
/// a backstop: DuckDB needs about 400 times the memory of the text to read it.
const MAX_SQL: usize = 2_000_000;
/// A value whose SQL is longer is worked out once and referred to by name.
const SHARED_SQL: usize = 8_000;

type Result<T> = std::result::Result<T, CompileError>;

/// The value kinds that matter for SQL generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ValueType {
    Number,
    /// A 64-bit integer: a whole-number literal, or `+` `-` `*` of those. Division
    /// and any non-integer promote to [`ValueType::Number`]. Written in full when
    /// it becomes text (`1000000000000000`, not `1E+15`).
    Integer,
    Text,
    Bool,
    Date,
    /// A date with a time (SQL TIMESTAMP). DAX has one date/time type; charted keeps
    /// whole dates as DATE and uses this where a time can appear.
    DateTime,
}

impl ValueType {
    pub fn of(t: DataType) -> Self {
        match t {
            DataType::String | DataType::Binary | DataType::Unknown => ValueType::Text,
            DataType::Boolean => ValueType::Bool,
            DataType::DateTime | DataType::DateTimeTz => ValueType::DateTime,
            DataType::Date | DataType::Time => ValueType::Date,
            _ => ValueType::Number,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Compiled {
    pub sql: String,
    /// The type of each value column (`v0…`).
    pub value_types: Vec<ValueType>,
}

/// What an aggregate over a table sees: its grouping keys (with their SQL), its
/// filter predicates, its FROM clause, and whether the joins can repeat its rows
/// (a both-directions relationship crossed from the one side).
type Scope = (Vec<(Key, String)>, Vec<String>, String, bool);

/// A frame column holding a column's value for the current frame row.
#[derive(Debug, Clone, PartialEq)]
struct Key {
    name: String,
    table: Id,
    column: Id,
}

/// How a filter restricts rows of its table.
#[derive(Debug, Clone, PartialEq)]
enum Pred {
    /// A row condition over the table's columns.
    Cond(Bound),
    /// A visual or filter-pane filter on one column.
    Kind(Id, FilterKind),
    /// SQL over one column, `\u{7}` standing for the column.
    Sql(Id, String),
    /// The columns' values are among the rows of a value set CTE, matched on the keys
    /// the set was computed for (VALUES as a CALCULATE filter).
    InSet {
        set: usize,
        /// The columns it filters, and the set's column for each (`v0`…).
        columns: Vec<(Id, usize)>,
        /// Those that tell its rows apart; all are matched once one of them is gone.
        identity: Vec<Id>,
        keys: Vec<Key>,
        /// Groups where DATEADD or SAMEPERIODLASTYEAR saw a selection with gaps.
        /// The set of dates is empty for those groups; the expression that uses the
        /// filter raises [`DATE_SHIFT_GAP`] when its group is in this CTE.
        gap: Option<usize>,
    },
}

impl Pred {
    /// The columns a value set's rows are matched on: those that tell them apart, or all
    /// that are left when one of those is gone.
    fn matched(&self) -> Vec<(&Id, usize)> {
        let Pred::InSet {
            columns, identity, ..
        } = self
        else {
            return Vec::new();
        };
        let has = |x: &Id| columns.iter().any(|(c, _)| c == x);
        let whole = identity.iter().all(has);
        columns
            .iter()
            .filter(|(c, _)| !whole || identity.contains(c))
            .map(|(c, i)| (c, *i))
            .collect()
    }
}

/// Power BI's error when DATEADD or SAMEPERIODLASTYEAR is given a selection that is
/// not one contiguous block of the date column. Raised by the expression that uses
/// the set, not by the set itself, so a branch that is not taken stays quiet.
pub(crate) const DATE_SHIFT_GAP: &str = "DATEADD and SAMEPERIODLASTYEAR expect a contiguous selection when the date column is not unique, has gaps or it contains a time portion.";

#[derive(Debug, Clone, PartialEq)]
struct CFilter {
    /// Its table; of a value set with columns of several (SUMMARIZE, CROSSJOIN), the
    /// first one's (`Compiler::filter_tables` has them all).
    table: Id,
    /// The columns it filters (replaced by a later filter on any of them).
    columns: Vec<Id>,
    pred: Pred,
    /// A filter the visual query supplied (a SUMMARIZECOLUMNS filter table), rather
    /// than one the expression added.
    query: bool,
    /// `FILTER ( T, condition )` and `FILTER ( VALUES ( … ), condition )` are kept as the
    /// condition alone, which is enough while the context they were read in lasts. This is
    /// that context: once something of it is gone, the rows are computed (`settle`).
    read_in: Option<ReadIn>,
    /// Set when its rows are whole rows of tables: they also filter the tables those rows
    /// look up (their expanded table).
    lookups: Option<Lookups>,
}

/// The tables that a filter's whole rows look up. It isn't part of the filter's own
/// condition: a table that filter reaches is limited by the rows themselves, and for one it
/// doesn't reach `Compiler::looked_up` reads the keys from them.
#[derive(Debug, Clone, PartialEq)]
struct Lookups {
    /// The table of the rows, a table they look up and its key.
    to: Vec<(Id, Id, Id)>,
    /// The columns of a value set (`Pred::InSet`) as it was made; a later filter may take
    /// some off the condition.
    columns: Vec<(Id, usize)>,
    /// The relationships USERELATIONSHIP had switched on where the rows were read.
    use_rels: Vec<Id>,
}

#[derive(Debug, Clone, PartialEq)]
struct ReadIn {
    ctx: Rc<Ctx>,
    /// Whether the rows include the table's blank row (VALUES has it, the table hasn't).
    blank: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Ctx {
    keys: Vec<Key>,
    filters: Vec<CFilter>,
    use_rels: Vec<Id>,
    /// Columns that are filtered because a whole row filters its expanded table, which has
    /// every column of the tables the row looks up. The key among them is a filter of its
    /// own; for the others this is all there is to know (ISFILTERED).
    expanded: Vec<(Id, Id)>,
}

impl Ctx {
    /// Notes that every column of `table` is filtered.
    fn expand(&mut self, model: &Model, table: &str) {
        let columns = model.table(table).into_iter().flat_map(|t| &t.columns);
        for c in columns {
            let c = (table.to_string(), c.id.clone());
            if !self.expanded.contains(&c) {
                self.expanded.push(c);
            }
        }
    }
}

/// Values of an iterated row available in a frame: model column → frame column.
#[derive(Debug, Clone)]
struct RowBinding {
    table: Id,
    /// The other tables GENERATE's rows are of.
    also: Vec<Id>,
    /// The row's columns that can be read: model column → frame column.
    columns: Vec<(Id, String)>,
    /// The columns that identify the row (its key, or all of them): context transition
    /// filters on these.
    identity: Vec<Id>,
    /// Every column the row has: context transition replaces the filters on them.
    covers: Vec<Id>,
    /// KEEPFILTERS: it narrows those filters instead.
    keep: bool,
    /// A CALCULATE around this already made it a filter, which its filter arguments may
    /// have replaced: it can be read, but doesn't become a filter again.
    spent: bool,
    /// Types of columns added to the rows (ADDCOLUMNS…), by key.
    ext_types: Vec<(Id, ValueType)>,
    /// RELATED lookups: (table, column) → frame column.
    related: Vec<((Id, Id), String)>,
    /// Frame columns that, with the identity, tell rows apart: rows alike in every model
    /// column, and rows of only new columns.
    apart: Vec<String>,
    /// For each relationship that leads from the row to one row of another table: the
    /// row's column, that table, its column, and the frame column with the key, which is
    /// blank when that table lacks it (the row then belongs to its blank row).
    matched: Vec<(Id, Id, Id, String)>,
}

impl RowBinding {
    /// The frame columns it reads.
    fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for n in self
            .columns
            .iter()
            .map(|(_, n)| n)
            .chain(self.related.iter().map(|(_, n)| n))
            .chain(&self.apart)
        {
            if !out.contains(n) {
                out.push(n.clone());
            }
        }
        out
    }

    /// Reads `new` instead of the frame column `old`.
    fn rename(&mut self, old: &str, new: &str) {
        for n in self
            .columns
            .iter_mut()
            .map(|(_, n)| n)
            .chain(self.related.iter_mut().map(|(_, n)| n))
            .chain(&mut self.apart)
            .filter(|n| *n == old)
        {
            *n = new.to_string();
        }
    }

    /// The frame columns that tell its rows apart.
    fn identifying(&self) -> Vec<String> {
        self.columns
            .iter()
            .filter(|(c, _)| self.identity.contains(c))
            .map(|(_, n)| n)
            .chain(&self.apart)
            .cloned()
            .collect()
    }

    /// GENERATE's row: this one's columns and `right`'s.
    fn with(mut self, right: RowBinding) -> RowBinding {
        if self.table.is_empty() {
            self.table = right.table;
        } else if right.table != self.table && !right.table.is_empty() {
            self.also.push(right.table);
        }
        self.also.extend(right.also);
        self.columns.extend(right.columns);
        self.identity.extend(right.identity);
        self.covers.extend(right.covers);
        self.ext_types.extend(right.ext_types);
        self.related.extend(right.related);
        self.apart.extend(right.apart);
        self
    }
}

/// The rows as CALCULATE's own expression sees them.
fn spent(rows: &[RowBinding]) -> Vec<RowBinding> {
    rows.iter()
        .map(|r| RowBinding {
            spent: true,
            ..r.clone()
        })
        .collect()
}

/// A relation the scalars of one level are evaluated over.
#[derive(Debug, Clone)]
struct Frame {
    /// A CTE name.
    rel: String,
    keys: Vec<Key>,
}

/// An iterated table's rows joined to a frame (`Compiler::row_frame`).
struct RowFrame {
    frame: Frame,
    /// The outer rows' bindings and the iterated row's, last.
    rows: Vec<RowBinding>,
    /// FILTER conditions evaluated over the frame (unrendered).
    conds: Vec<String>,
}

/// SQL for a value, with `\u{1}n\u{1}` standing for CTE n's value column, and `f.` for
/// the frame.
#[derive(Debug, Clone)]
struct Scalar {
    sql: String,
    ty: ValueType,
}

struct CteDef {
    name: String,
    sql: String,
    /// Frame key names it is grouped by (joined on).
    keys: Vec<String>,
}

impl CteDef {
    /// As WITH has it. A shared value (`Compiler::shared`) is read many times and is worked
    /// out once: DuckDB would otherwise be free to write it out at each.
    fn with(&self) -> String {
        let how = if self.name.starts_with("once") {
            "MATERIALIZED "
        } else {
            ""
        };
        format!("{} AS {how}({})", self.name, self.sql)
    }
}

/// A table variable: its definition and where it was defined, which is where its rows
/// are read, wherever it is used.
#[derive(Clone)]
struct TableVar {
    name: String,
    value: std::sync::Arc<TableExpr>,
    ctx: Ctx,
    frame: Frame,
    rows: Vec<RowBinding>,
    /// The scalar variables its definition can see.
    vars: Vec<(String, Scalar)>,
    /// Its rows, once read: a CTE keyed by the frame's keys, and what reads its columns.
    made: Vec<(String, RowBinding)>,
}

struct Compiler<'a> {
    model: &'a Model,
    catalog: &'a dyn Catalog,
    ctes: Vec<CteDef>,
    /// Variables: name → value in the frame they were defined in.
    vars: Vec<(String, Scalar)>,
    /// Table variables read in other contexts than their own, innermost last.
    table_vars: Vec<TableVar>,
    /// Measures being expanded (cycle detection).
    stack: Vec<Id>,
    /// The visual's keys and its filters, for the key-domain CTE.
    top_keys: Vec<Key>,
    top_filters: Vec<CFilter>,
    dom: Option<String>,
    dks: Vec<(Id, String, Vec<String>)>,
    counter: usize,
    /// Row-level security conditions by table (row expressions over the table).
    security: Vec<(Id, Bound)>,
}

/// A value set made just now, with its columns noted for `Lookups`.
fn numbered(mut f: CFilter) -> CFilter {
    if let (Pred::InSet { columns, .. }, Some(l)) = (&f.pred, &mut f.lookups) {
        l.columns = columns.clone();
    }
    f
}

fn alias(model: &Model, table: &str) -> String {
    let i = model.tables.iter().position(|t| t.id == table).unwrap_or(0);
    format!("t{i}")
}

fn table<'a>(model: &'a Model, id: &str) -> Result<&'a Table> {
    model
        .table(id)
        .ok_or_else(|| CompileError::Field(format!("a field refers to a missing table ({id})")))
}

fn number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{n:.0}")
    } else {
        format!("{n}")
    }
}

/// Whether a row expression can be evaluated inside an aggregate (no measures,
/// aggregates, CALCULATE, context facts or variables).
fn row_pure(b: &Bound) -> bool {
    let mut ok = true;
    charted_dax::bind::walk(b, &mut |x| {
        if matches!(
            x,
            Bound::Measure { .. }
                | Bound::Aggregate { .. }
                | Bound::Rank { .. }
                | Bound::ConcatX { .. }
                | Bound::Earlier { .. }
                | Bound::Path { .. }
                | Bound::Calculate { .. }
                | Bound::Info { .. }
                | Bound::Var(_)
                | Bound::Let { .. }
                | Bound::LetTable { .. }
                | Bound::Ext { .. }
        ) {
            ok = false;
        }
    });
    ok
}

/// ALLSELECTED as a table reads VALUES (or the table) under the context without its
/// grouping keys. A filter on another column of a date table does not limit
/// ALLSELECTED of its date column (see `allselected_keeps_filter`). Other sources are
/// read as they are.
fn unselect(model: &Model, source: &TableExpr, ctx: &Ctx) -> Option<(TableExpr, Ctx)> {
    let TableExpr::AllSelected { table, columns } = source else {
        return None;
    };
    // The whole table is its distinct rows, with the blank row (as in Power BI).
    let requested = columns.clone();
    let columns = if requested.is_empty() {
        model
            .table(table)
            .map(|t| t.columns.iter().map(|c| c.id.clone()).collect())
            .unwrap_or_default()
    } else {
        requested.clone()
    };
    let mut ctx = ctx.clone();
    ctx.keys.clear();
    ctx.filters.retain(|f| {
        crate::allselected_keeps_filter(model, table, &requested, &f.table, &f.columns, f.query)
    });
    Some((
        TableExpr::Values {
            table: table.clone(),
            columns,
        },
        ctx,
    ))
}

/// A row expression over the rows of `table` alone: columns of other tables are an
/// outer row's values, which only a frame has.
fn row_local(b: &Bound, table: &str) -> bool {
    let mut ok = row_pure(b);
    charted_dax::bind::walk(b, &mut |x| {
        if let Bound::Column { table: t, .. } = x
            && t != table
        {
            ok = false;
        }
    });
    ok
}

/// RELATED lookups in an expression, not counting those inside nested row contexts.
fn related_refs(b: &Bound, out: &mut Vec<(Id, Id)>) {
    match b {
        Bound::Related { table, column } => {
            if !out.contains(&(table.clone(), column.clone())) {
                out.push((table.clone(), column.clone()));
            }
        }
        Bound::Aggregate { .. } | Bound::Calculate { .. } | Bound::Measure { .. } => {}
        Bound::Let { value, body, .. } => {
            related_refs(value, out);
            related_refs(body, out);
        }
        Bound::LetTable { body, .. } => related_refs(body, out),
        Bound::Call { args, .. } => args.iter().for_each(|a| related_refs(a, out)),
        Bound::Info {
            alternate: Some(a), ..
        } => related_refs(a, out),
        Bound::Switch {
            value,
            cases,
            default,
        } => {
            related_refs(value, out);
            for (w, t) in cases {
                related_refs(w, out);
                related_refs(t, out);
            }
            if let Some(d) = default {
                related_refs(d, out);
            }
        }
        Bound::In { value, list } => {
            related_refs(value, out);
            list.iter().for_each(|a| related_refs(a, out));
        }
        Bound::Unary { expr, .. } => related_refs(expr, out),
        Bound::Binary { left, right, .. } => {
            related_refs(left, out);
            related_refs(right, out);
        }
        _ => {}
    }
}

fn agg_sql(func: AggFunc, arg: Option<(String, ValueType)>) -> (String, ValueType) {
    let (x, ty) = arg.unwrap_or(("NULL".into(), ValueType::Number));
    // Days between two dates are a date in DAX, and add up and average as numbers.
    let x = match func {
        AggFunc::Sum | AggFunc::Average => serial_sql(&(x, ty)),
        _ => x,
    };
    match func {
        AggFunc::Sum => (format!("sum({x})"), ValueType::Number),
        AggFunc::Average => (format!("avg({x})"), ValueType::Number),
        // In Power BI a NaN among numbers makes MIN and MAX NaN; NaNs alone are blank.
        AggFunc::Min | AggFunc::Max if ty == ValueType::Number => (
            format!(
                "(CASE WHEN bool_and(isnan(CAST({x} AS DOUBLE))) THEN NULL WHEN bool_or(isnan(CAST({x} AS DOUBLE))) THEN 'NaN'::DOUBLE ELSE {}({x}) END)",
                if func == AggFunc::Min { "min" } else { "max" }
            ),
            ty,
        ),
        AggFunc::Min => (format!("min({x})"), ty),
        AggFunc::Max => (format!("max({x})"), ty),
        // Counting nothing is blank in DAX.
        AggFunc::Count => (format!("nullif(count({x}), 0)"), ValueType::Number),
        AggFunc::CountRows => ("nullif(count(*), 0)".into(), ValueType::Number),
        AggFunc::CountBlank => (
            format!("nullif(count(*) FILTER (WHERE ({x}) IS NULL), 0)"),
            ValueType::Number,
        ),
        // DISTINCTCOUNT counts blank as a value.
        AggFunc::DistinctCount => (
            format!("nullif(count(DISTINCT {x}) + coalesce(max((({x}) IS NULL)::INTEGER), 0), 0)"),
            ValueType::Number,
        ),
        AggFunc::DistinctCountNoBlank => {
            (format!("nullif(count(DISTINCT {x}), 0)"), ValueType::Number)
        }
        // The sorted values, blanks first; percentile_sql picks the k-th.
        AggFunc::Median | AggFunc::PercentileInc | AggFunc::PercentileExc => (
            format!("list_sort(list(CAST({x} AS DOUBLE)), 'ASC', 'NULLS FIRST')"),
            ValueType::Number,
        ),
        // A sample of one is 0/0 in Power BI.
        AggFunc::StdevS => (
            format!("(CASE WHEN count({x}) = 1 THEN 'NaN'::DOUBLE ELSE stddev_samp({x}) END)"),
            ValueType::Number,
        ),
        AggFunc::StdevP => (format!("stddev_pop({x})"), ValueType::Number),
        AggFunc::VarS => (
            format!("(CASE WHEN count({x}) = 1 THEN 'NaN'::DOUBLE ELSE var_samp({x}) END)"),
            ValueType::Number,
        ),
        AggFunc::VarP => (format!("var_pop({x})"), ValueType::Number),
        AggFunc::Product => (format!("product({x})"), ValueType::Number),
        AggFunc::GeoMean => (
            format!(
                "(CASE WHEN count({x}) = 0 THEN NULL WHEN min({x}) < 0 THEN error('An argument of function ''GEOMEAN'' has an invalid value.') WHEN min({x}) = 0 THEN 0 ELSE exp(avg(ln(CASE WHEN ({x}) > 0 THEN {x} END))) END)"
            ),
            ValueType::Number,
        ),
    }
}

/// The k-th percentile of a sorted list (`agg_sql`), interpolating as Excel does:
/// inclusive spans the values, exclusive leaves 1/(n+1) at each end. Blanks are in
/// the list, as in Power BI (MEDIAN and PERCENTILE of a column are bound without them):
/// landing on one is blank, and between values it is 0.
fn percentile_sql(list: &str, k: &str, exc: bool) -> String {
    let (name, pos, bad) = if exc {
        (
            "PERCENTILE.EXC",
            "k * (n + 1) - 1",
            "k * (n + 1) < 1 OR k * (n + 1) > n",
        )
    } else {
        ("PERCENTILE.INC", "k * (n - 1)", "k < 0 OR k > 1")
    };
    format!(
        "(SELECT CASE WHEN n = 0 THEN NULL WHEN {bad} THEN error('An argument of function ''{name}'' has an invalid value.') ELSE (SELECT CASE WHEN p = f THEN l[f + 1] WHEN l[f + 1] IS NULL AND l[least(f + 2, n)] IS NULL THEN NULL ELSE coalesce(l[f + 1], 0) + (p - f) * (coalesce(l[least(f + 2, n)], 0) - coalesce(l[f + 1], 0)) END FROM (SELECT CAST(floor(p) AS BIGINT) AS f, p FROM (SELECT {pos} AS p))) END FROM (SELECT l, CAST(coalesce(len(l), 0) AS BIGINT) AS n, CAST(coalesce(k, 0) AS DOUBLE) AS k FROM (SELECT {list} AS l, {k} AS k)))"
    )
}

/// Casts one side to text when a CASE or COALESCE mixes text with other types.
fn unify(parts: &[(String, ValueType)]) -> (Vec<String>, ValueType) {
    let kinds: Vec<ValueType> = parts
        .iter()
        .filter(|(s, _)| !untyped(s))
        .map(|(_, t)| *t)
        .collect();
    let ty = kinds.first().copied().unwrap_or(ValueType::Number);
    if kinds.iter().all(|t| *t == ty) {
        return (parts.iter().map(|(s, _)| s.clone()).collect(), ty);
    }
    // Integers and doubles unify to a double, unless every value is an integer.
    let numeric = |t: ValueType| matches!(t, ValueType::Number | ValueType::Integer);
    if kinds.iter().all(|t| numeric(*t)) {
        let ty = if kinds.contains(&ValueType::Number) {
            ValueType::Number
        } else {
            ValueType::Integer
        };
        return (
            parts
                .iter()
                .map(|(s, t)| {
                    if s == "NULL" || *t == ty {
                        s.clone()
                    } else {
                        format!("CAST({s} AS DOUBLE)")
                    }
                })
                .collect(),
            ty,
        );
    }
    // Dates and date/times: all date/times.
    if kinds.iter().all(|t| t.is_date()) {
        return (
            parts
                .iter()
                .map(|(s, t)| match t {
                    ValueType::Date => format!("CAST({s} AS TIMESTAMP)"),
                    _ => s.clone(),
                })
                .collect(),
            ValueType::DateTime,
        );
    }
    (
        parts
            .iter()
            .map(|(s, _)| format!("CAST({s} AS VARCHAR)"))
            .collect(),
        ValueType::Text,
    )
}

impl ValueType {
    pub fn is_date(self) -> bool {
        matches!(self, ValueType::Date | ValueType::DateTime)
    }
}

/// A value as a number: dates as DAX's serial numbers (days since 1899-12-30, the
/// time a fraction of a day).
fn serial_sql(x: &(String, ValueType)) -> String {
    if x.1.is_date() {
        format!("(epoch(CAST({} AS TIMESTAMP)) / 86400 + 25569)", x.0)
    } else {
        x.0.clone()
    }
}

/// An argument of DIVIDE: text is read as the number it says, or is an error.
fn divided(x: &(String, ValueType)) -> String {
    match x.1 {
        ValueType::Text => format!("CAST({} AS DOUBLE)", x.0),
        _ => serial_sql(x),
    }
}

/// A value as microseconds since 1899-12-30 (day 0): exact for dates and times, so
/// adding days doesn't drift by a microsecond.
fn micros_sql(x: &(String, ValueType)) -> String {
    if x.1.is_date() {
        format!("(epoch_us(CAST({} AS TIMESTAMP)) + 2209161600000000)", x.0)
    } else {
        format!(
            "CAST(round(CAST({} AS DOUBLE) * 86400000000) AS BIGINT)",
            x.0
        )
    }
}

/// A formula's value as its column stores it. DAX turns a date into a number and back
/// (`[End] - [Start]` is a date, in a column of days), which DuckDB's casts don't.
pub fn store_as(value: &str, from: ValueType, to: DataType) -> String {
    let x = (value.to_string(), from);
    let number = matches!(from, ValueType::Number | ValueType::Integer);
    let value = match to {
        DataType::Int64 | DataType::Double | DataType::Decimal if from.is_date() => serial_sql(&x),
        DataType::Date | DataType::DateTime if number => format!(
            "(TIMESTAMP '1899-12-30 00:00:00' + to_microseconds({}))",
            micros_sql(&x)
        ),
        _ => x.0,
    };
    match crate::sqltype(to) {
        Some(ty) => format!("TRY_CAST({value} AS {ty})"),
        None => value,
    }
}

/// A value used as a condition: numbers are true when non-zero, as in DAX.
fn bool_of(x: &(String, ValueType)) -> String {
    match x.1 {
        ValueType::Bool => x.0.clone(),
        ValueType::Number | ValueType::Integer => format!("(({}) <> 0)", x.0),
        _ => format!("(({}) IS NOT NULL)", x.0),
    }
}

/// One TOPN order key. Numbers follow Power BI: negatives, then blank, then zero
/// and positives, so a blank does not tie with zero. `expr` is used more than once
/// and must be a plain column reference.
fn topn_order(expr: &str, ty: ValueType, asc: bool) -> String {
    if matches!(ty, ValueType::Number | ValueType::Integer) {
        let group = format!("(CASE WHEN {expr} IS NULL THEN 1 WHEN {expr} < 0 THEN 0 ELSE 2 END)");
        return if asc {
            format!("{group} ASC, {expr} ASC")
        } else {
            format!("{group} DESC, {expr} DESC")
        };
    }
    let x = blank_as(&(expr.to_string(), ty), ty);
    let x = if ty == ValueType::Text {
        format!("lower({x})")
    } else {
        x
    };
    format!("{x} {}", if asc { "ASC" } else { "DESC" })
}

/// Blank compared as zero, empty text or false.
fn blank_as(x: &(String, ValueType), like: ValueType) -> String {
    match like {
        ValueType::Number => format!("coalesce({}, 0)", x.0),
        ValueType::Integer => format!("coalesce(CAST({} AS BIGINT), 0)", x.0),
        ValueType::Text => format!("coalesce(CAST({} AS VARCHAR), '')", x.0),
        ValueType::Bool => format!("coalesce({}, FALSE)", x.0),
        // Blank is day 0, 1899-12-30, before any real date.
        ValueType::Date => format!("coalesce({}, DATE '1899-12-30')", x.0),
        ValueType::DateTime => format!("coalesce({}, TIMESTAMP '1899-12-30 00:00:00')", x.0),
    }
}

fn eq_sql(a: &(String, ValueType), b: &(String, ValueType)) -> String {
    let like = if a.1 == ValueType::Text || b.1 == ValueType::Text {
        ValueType::Text
    } else if a.1 == ValueType::Integer && b.1 == ValueType::Integer {
        ValueType::Integer
    } else if (a.1 == ValueType::Integer && b.1 == ValueType::Number)
        || (b.1 == ValueType::Integer && a.1 == ValueType::Number)
    {
        ValueType::Number
    } else {
        a.1
    };
    format!("({} = {})", blank_as(a, like), blank_as(b, like))
}

/// A value as text, as the interpreter's `Value::key` writes it (whole numbers without
/// decimals), or NULL when it is blank.
/// A number as DAX writes it as text: `charted_dax::format::general_number`, through
/// the `dax_general_number` scalar `Database::open` registers. One function, so the
/// SQL and the interpreter cannot drift on the last significant digit.
fn general_number_sql(x: &str) -> String {
    format!("dax_general_number(CAST({x} AS DOUBLE))")
}

fn text_or_null(x: &(String, ValueType)) -> String {
    match x.1 {
        ValueType::Text => x.0.clone(),
        ValueType::Number => general_number_sql(&x.0),
        // An integer's own text is the full decimal, not general-number E-notation.
        ValueType::Integer => format!("CAST({} AS VARCHAR)", x.0),
        // TRUE and FALSE in capitals, as Power BI writes them.
        ValueType::Bool => format!("upper(CAST({} AS VARCHAR))", x.0),
        ValueType::Date | ValueType::DateTime => format!("CAST({} AS VARCHAR)", x.0),
    }
}

/// A text argument of the text functions: blank is empty text.
fn text_sql(x: &(String, ValueType)) -> String {
    format!("coalesce({}, '')", text_or_null(x))
}

/// A whole-number argument: blank counts as zero, decimals are truncated.
fn whole_sql(x: &(String, ValueType)) -> String {
    format!(
        "CAST(trunc(coalesce(CAST({} AS DOUBLE), 0)) AS BIGINT)",
        serial_sql(x)
    )
}

/// A date argument (bad text is blank, as in the interpreter).
fn date_sql(x: &(String, ValueType)) -> String {
    format!("TRY_CAST({} AS DATE)", x.0)
}

/// The text of a SQL string literal as `quote::string` writes it, or None for
/// anything computed.
fn literal_text(sql: &str) -> Option<String> {
    let inner = sql.strip_prefix('\'')?.strip_suffix('\'')?;
    let text = inner.replace("''", "\u{0}");
    (!text.contains('\'')).then(|| text.replace('\u{0}', "'"))
}

/// FORMAT ( value, format, [locale] ) through the `dax_format_*` scalars
/// (`charted_engine::Database::open`), which call `charted_dax::format`, the engine
/// the interpreter calls. Text passes through unchanged. A blank value's text
/// (empty, unless the format has a fourth section) is written here when the format is
/// a literal, since the scalars aren't called with NULL.
fn format_sql(a: &[(String, ValueType)]) -> Result<String> {
    let x = &a[0];
    let format = text_sql(&a[1]);
    let locale = a.get(2).map_or("''".to_string(), text_sql);
    let literal_locale = match a.get(2) {
        Some(l) => literal_text(&l.0),
        None => Some(String::new()),
    };
    let blank = match (literal_text(&a[1].0), literal_locale) {
        (Some(f), Some(l)) => string(
            &charted_dax::format::format_value(charted_dax::FormatValue::Blank, &f, &l)
                .map_err(CompileError::Field)?,
        ),
        _ => format!("dax_format_blank({format}, {locale})"),
    };
    let body = match x.1 {
        ValueType::Number | ValueType::Integer => {
            format!(
                "dax_format_number(CAST({} AS DOUBLE), {format}, {locale})",
                x.0
            )
        }
        ValueType::Date | ValueType::DateTime => format!(
            "dax_format_datetime(epoch_us(CAST({} AS TIMESTAMP)), {format}, {locale})",
            x.0
        ),
        ValueType::Bool => format!("dax_format_bool({}, {format}, {locale})", x.0),
        ValueType::Text => x.0.clone(),
    };
    Ok(format!("coalesce({body}, {blank})"))
}

/// What a caught error is rewritten to: SQL that fails when it is evaluated, like
/// `error()`, but isn't volatile, which DuckDB's TRY refuses. It has no type of its
/// own, so it fits any CASE branch, as `error()` does. In a lambda, because DuckDB takes a
/// bare one for NULL inside `coalesce(…, 0)`, and the error is lost.
const RAISE: &str =
    "list_transform([1], lambda _q: CASE WHEN CAST('charted error' AS BOOLEAN) THEN NULL END)[1]";

/// Whether SQL is a bare `error(…)` call or NULL: a value with no type of its own.
fn untyped(sql: &str) -> bool {
    sql == "NULL" || (sql.starts_with("error(") && call_end(sql, 5) == Some(sql.len()))
}

/// The index just past the `)` that closes the `(` at `open`, skipping quoted text.
fn call_end(sql: &str, open: usize) -> Option<usize> {
    let b = sql.as_bytes();
    let mut depth = 0usize;
    let mut i = open;
    while i < b.len() {
        match b[i] {
            q @ (b'\'' | b'"') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
            }
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// An expression's SQL for IFERROR and ISERROR to try, and the subqueries taken out of
/// it. Each `error(…)` call becomes `RAISE`. DuckDB's TRY refuses a subquery, so each
/// one is replaced by `_s.sN`, to be computed outside the TRY (`try_sql`). DuckDB runs
/// a subquery for every row whichever CASE branch is taken, so moving it changes
/// nothing. None when a subquery can't be moved: it is an IN list, or it reads a
/// lambda's parameter.
fn catchable(sql: &str) -> Option<(String, Vec<String>)> {
    let b = sql.as_bytes();
    let word = |i: usize| i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
    let mut out = String::with_capacity(sql.len());
    let mut subs = Vec::new();
    let mut i = 0;
    let mut from = 0;
    while i < b.len() {
        match b[i] {
            q @ (b'\'' | b'"') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
            }
            b'e' if sql[i..].starts_with("error(") && !word(i) => {
                let end = call_end(sql, i + 5)?;
                out.push_str(&sql[from..i]);
                out.push_str(RAISE);
                from = end;
                i = end;
                continue;
            }
            b'(' if sql[i..].starts_with("(SELECT ") => {
                let end = call_end(sql, i)?;
                let before = sql[from..i].trim_end();
                let start = if before.ends_with("EXISTS") {
                    from + before.len() - "EXISTS".len()
                } else {
                    i
                };
                let sub = &sql[start..end];
                if before.ends_with(" IN")
                    || ["_l.", "_e.", "_s.", "_g."].iter().any(|v| sub.contains(v))
                {
                    return None;
                }
                out.push_str(&sql[from..start]);
                out.push_str(&format!("_s.s{}", subs.len()));
                subs.push(sub.to_string());
                from = end;
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out.push_str(&sql[from..]);
    Some((out, subs))
}

/// A number that is infinite or not a number (`1 / 0`) is an error to IFERROR and ISERROR,
/// though not on its own.
fn finite_or_error(x: &(String, ValueType)) -> (String, ValueType) {
    if x.1 != ValueType::Number || untyped(&x.0) {
        return x.clone();
    }
    (
        format!(
            "list_transform([{}], lambda _n: CASE WHEN _n IS NULL OR isfinite(CAST(_n AS DOUBLE)) THEN _n ELSE error('not a number') END)[1]",
            x.0
        ),
        x.1,
    )
}

/// The value in a one-field struct, or a NULL struct when evaluating it fails. DuckDB's
/// TRY gives NULL for the rows that fail, and the struct tells a failure from a blank.
///
/// The error of a date shift over a selection with gaps goes through, as in Power BI: it
/// is what made the value fail when the value doesn't without it.
fn try_sql(x: &str) -> Result<String> {
    let gap = format!("error({})", string(DATE_SHIFT_GAP));
    if !x.contains(&gap) {
        return tried(x);
    }
    Ok(format!(
        "list_transform([{{'a': {}, 'b': {}}}], lambda _g: CASE WHEN _g.a IS NULL AND _g.b IS NOT NULL THEN {gap} ELSE _g.a END)[1]",
        tried(x)?,
        tried(&x.replace(&gap, "NULL"))?
    ))
}

/// `try_sql` for every error alike.
fn tried(x: &str) -> Result<String> {
    let (x, subs) = catchable(x).ok_or_else(|| {
        CompileError::Unsupported("IFERROR or ISERROR around this expression".into())
    })?;
    let tried = format!("TRY(struct_pack(v := {x}))");
    if subs.is_empty() {
        return Ok(tried);
    }
    let fields: Vec<String> = subs
        .iter()
        .enumerate()
        .map(|(i, s)| format!("s{i} := {s}"))
        .collect();
    Ok(format!(
        "list_transform([struct_pack({})], lambda _s: {tried})[1]",
        fields.join(", ")
    ))
}

/// An argument read as its kind says (see `charted_dax::ArgKind`); the interpreter's
/// `lib_args` reads them the same way.
fn lib_arg(kind: ArgKind, x: &(String, ValueType)) -> String {
    match kind {
        ArgKind::Num | ArgKind::NumBlank => {
            format!("coalesce(CAST({} AS DOUBLE), 0)", serial_sql(x))
        }
        ArgKind::NumOrBlank => format!("CAST({} AS DOUBLE)", serial_sql(x)),
        ArgKind::Int => format!(
            "CAST(round(coalesce(CAST({} AS DOUBLE), 0)) AS BIGINT)",
            serial_sql(x)
        ),
        ArgKind::Text => text_sql(x),
        ArgKind::TextOrBlank => text_or_null(x),
        ArgKind::Any => x.0.clone(),
        ArgKind::TypeOf => format!(
            "(CASE WHEN ({}) IS NULL THEN 'blank' ELSE '{}' END)",
            x.0,
            match x.1 {
                // A date is a number to ISNUMBER, as in Power BI.
                ValueType::Number | ValueType::Integer | ValueType::Date | ValueType::DateTime => {
                    "number"
                }
                ValueType::Text => "text",
                ValueType::Bool => "logical",
            }
        ),
        ArgKind::Moment | ArgKind::Day0 => {
            let us = match x.1 {
                ValueType::Text => format!(
                    "coalesce(epoch_us(TRY_CAST({x} AS TIMESTAMP)) + 2209161600000000, CASE WHEN {x} IS NULL THEN NULL ELSE error('Cannot convert value ''' || {x} || ''' of type Text to type Date.') END)",
                    x = x.0
                ),
                ValueType::Bool => {
                    micros_sql(&(format!("CAST({} AS DOUBLE)", x.0), ValueType::Number))
                }
                _ => micros_sql(x),
            };
            if kind == ArgKind::Day0 {
                format!("coalesce({us}, 0)")
            } else {
                us
            }
        }
    }
}

/// `CAST(n AS BIGINT)` and `(-CAST(n AS BIGINT))`: constants, so a library template
/// may inline them. A lambda around them is illegal when the body has a subquery
/// (PATHITEM).
fn integer_const(x: &str) -> bool {
    let x = x.trim();
    if let Some(n) = x.strip_prefix("(-").and_then(|s| s.strip_suffix(')')) {
        return integer_const(n.trim());
    }
    if let Some(n) = x
        .strip_prefix("CAST(")
        .and_then(|s| s.strip_suffix(" AS BIGINT)"))
    {
        let n = n.trim();
        let digits = n.strip_prefix('-').unwrap_or(n);
        return !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit());
    }
    false
}

/// SQL that is cheap and safe to write more than once: a literal or a column.
fn trivial_sql(x: &str) -> bool {
    let x = x.trim();
    let quoted = |q: char| {
        x.len() >= 2 && x.starts_with(q) && x.ends_with(q) && !x[1..x.len() - 1].contains(q)
    };
    x == "NULL"
        || x == "TRUE"
        || x == "FALSE"
        || x.parse::<f64>().is_ok()
        // `CAST(2 AS BIGINT)` and `(-CAST(2 AS BIGINT))` are constants too. Wrapping
        // one in a lambda is illegal when the function body has a subquery (PATHITEM).
        || integer_const(x)
        || quoted('\'')
        || x.split('.').all(|p| {
            p.len() >= 2
                && p.starts_with('"')
                && p.ends_with('"')
                && !p[1..p.len() - 1].contains('"')
        })
}

/// A library function's SQL. Its template (`lib_template`) is written with each
/// argument in place; an argument the template uses more than once, unless trivial, is
/// computed once and passed through a one-element list and a lambda, so nesting can't
/// grow the SQL exponentially or compute a subquery twice.
fn lib_sql(f: LibFn, a: &[(String, ValueType)]) -> (String, ValueType) {
    // Not \u{1}…\u{1}: the measure placeholders use those.
    let marker = |i: usize| format!("\u{2}lib{i}\u{2}");
    // The argument as given, before its kind reads it.
    let raw = |i: usize| format!("\u{2}raw{i}\u{2}");
    let markers: Vec<String> = (0..a.len()).map(marker).collect();
    let mut body = lib_template(f, &markers);
    if f.kind(0) == ArgKind::NumBlank && !a.is_empty() {
        // A blank first argument: the function of 0, and blank if that is 0.
        let mut zero = markers.clone();
        zero[0] = "CAST(0 AS DOUBLE)".into();
        let bad = format!(
            "error('An argument of function ''{}'' has an invalid value.')",
            f.name()
        );
        body = format!(
            "(CASE WHEN {} IS NULL THEN nullif({}, 0) ELSE {body} END)",
            raw(0),
            math_template(f, &zero, &bad, true)
        );
    }
    // A blank date makes the result blank.
    let moments: Vec<String> = (0..a.len())
        .filter(|&i| f.kind(i) == ArgKind::Moment)
        .map(|i| format!("{} IS NULL", marker(i)))
        .collect();
    if !moments.is_empty() {
        body = format!(
            "(CASE WHEN {} THEN NULL ELSE {body} END)",
            moments.join(" OR ")
        );
    }
    let mut fields = Vec::new();
    for (i, x) in a.iter().enumerate() {
        let (m, r) = (marker(i), raw(i));
        let uses = body.matches(&m).count() + body.matches(&r).count();
        let (arg, given) = if uses > 1 && !trivial_sql(&x.0) {
            fields.push(format!("a{i} := {}", x.0));
            let bound = format!("_l.a{i}");
            (lib_arg(f.kind(i), &(bound.clone(), x.1)), bound)
        } else {
            (lib_arg(f.kind(i), x), x.0.clone())
        };
        body = body.replace(&m, &arg).replace(&r, &format!("({given})"));
    }
    if !fields.is_empty() {
        body = format!(
            "list_transform([struct_pack({})], lambda _l: {body})[1]",
            fields.join(", ")
        );
    }
    let ty = match f.returns() {
        Returns::Num => ValueType::Number,
        Returns::Text => ValueType::Text,
        Returns::Bool => ValueType::Bool,
        Returns::Date => ValueType::Date,
        Returns::DateTime => ValueType::DateTime,
    };
    (body, ty)
}

/// The error for a PATH whose parents go round a loop (the same in the interpreter).
pub fn path_loop(model: &Model, table: &str, id: &str, parent: &str) -> String {
    let t = model.table(table);
    let name = |c: &str| {
        t.and_then(|t| t.column(c))
            .map(|c| c.name.clone())
            .unwrap_or_default()
    };
    let t = t.map(|t| t.name.clone()).unwrap_or_default();
    format!(
        "The PATH function has found a loop in columns '{t}'[{}] and '{t}'[{}].",
        name(id),
        name(parent)
    )
}

/// Each library function in SQL, its arguments `a` already read as their kinds say.
fn lib_template(f: LibFn, a: &[String]) -> String {
    let opt = |i: usize, default: &str| a.get(i).cloned().unwrap_or_else(|| default.into());
    // The same message as the interpreter's (lib_fn).
    let bad = format!(
        "error('An argument of function ''{}'' has an invalid value.')",
        f.name()
    );
    match f {
        LibFn::Abs => format!("abs({})", a[0]),
        // TRUE and FALSE are 1 and 0 (INT ( x > 0 ) is a common idiom).
        LibFn::Int => format!("floor({})", a[0]),
        // DAX rounds halves away from zero, as DuckDB does.
        LibFn::Round => format!("round({}, CAST({} AS INTEGER))", a[0], a[1]),
        LibFn::Mod => format!(
            "(CASE WHEN {d} = 0 THEN error('Division by zero has occurred when evaluating function ''MOD''.') ELSE {x} - {d} * floor({x} / {d}) END)",
            x = a[0],
            d = a[1]
        ),
        LibFn::Upper => format!("upper({})", a[0]),
        LibFn::Lower => format!("lower({})", a[0]),
        LibFn::Len => format!("length({})", a[0]),
        LibFn::Trim => format!("trim(regexp_replace({}, ' +', ' ', 'g'))", a[0]),
        LibFn::Left | LibFn::Right => format!(
            "{}({}, CASE WHEN {n} < 0 THEN {bad} ELSE {n} END)",
            f.name().to_lowercase(),
            a[0],
            n = opt(1, "1"),
        ),
        LibFn::Mid => format!(
            "substring({}, CASE WHEN {s} < 1 OR {n} < 0 THEN {bad} ELSE {s} END, {n})",
            a[0],
            s = a[1],
            n = a[2],
        ),
        // Spaces, a leading $ and thousands separators are allowed, and a date counts
        // its days from 1899-12-30, as in Power BI.
        LibFn::Value => format!(
            "(CASE WHEN {x} IS NULL THEN NULL ELSE coalesce(TRY_CAST(regexp_replace(trim({x}), '^\\$|,', '', 'g') AS DOUBLE), CAST(date_diff('day', DATE '1899-12-30', TRY_CAST(trim({x}) AS DATE)) AS DOUBLE), error('Cannot convert value ''' || {x} || ''' of type Text to type Number.')) END)",
            x = a[0]
        ),
        LibFn::PathLength => format!("len(string_split({}, '|'))", a[0]),
        LibFn::PathItem => format!(
            "(CASE WHEN {n} < 1 THEN NULL ELSE list_extract(string_split({}, '|'), {n}) END)",
            a[0],
            n = a[1]
        ),
        LibFn::PathItemReverse => format!(
            "(CASE WHEN {n} < 1 THEN NULL ELSE list_extract(string_split({}, '|'), -({n})) END)",
            a[0],
            n = a[1]
        ),
        LibFn::PathContains => format!("list_contains(string_split({}, '|'), {})", a[0], a[1]),
        LibFn::Find
        | LibFn::Search
        | LibFn::ContainsString
        | LibFn::ContainsStringExact
        | LibFn::Exact
        | LibFn::Replace
        | LibFn::Rept
        | LibFn::Fixed
        | LibFn::Unichar
        | LibFn::Unicode
        | LibFn::CombineValues => text_template(f, a, &bad),
        LibFn::IsNumber => format!("({} = 'number')", a[0]),
        LibFn::IsText => format!("({} = 'text')", a[0]),
        LibFn::IsNonText => format!("({} <> 'text')", a[0]),
        LibFn::IsLogical => format!("({} = 'logical')", a[0]),
        LibFn::IsEven => format!("({} % 2 = 0)", a[0]),
        LibFn::IsOdd => format!("({} % 2 <> 0)", a[0]),
        // A negative shift goes the other way.
        LibFn::BitAnd | LibFn::BitOr | LibFn::BitXor | LibFn::BitLShift | LibFn::BitRShift => {
            let (x, n) = (a[0].clone(), a[1].clone());
            let (left, right) = if f == LibFn::BitLShift {
                ("<<", ">>")
            } else {
                (">>", "<<")
            };
            format!(
                "CAST({} AS DOUBLE)",
                match f {
                    LibFn::BitAnd => format!("({x} & {n})"),
                    LibFn::BitOr => format!("({x} | {n})"),
                    LibFn::BitXor => format!("xor({x}, {n})"),
                    _ => format!(
                        "(CASE WHEN {n} >= 0 THEN {x} {left} {n} ELSE {x} {right} -{n} END)"
                    ),
                }
            )
        }
        LibFn::Hour
        | LibFn::Minute
        | LibFn::Second
        | LibFn::Time
        | LibFn::TimeValue
        | LibFn::DateValue
        | LibFn::WeekNum
        | LibFn::YearFrac
        | LibFn::NetworkDays => time_template(f, a, &bad),
        // Math: the same formulas as the interpreter's (lib_fn), so the two agree to
        // the last bit. Ratios are snapped to 9 decimals before rounding them up or
        // down, so 3.2 * 10 isn't taken for 32.000000000000004.
        LibFn::Ceiling
        | LibFn::Floor
        | LibFn::IsoCeiling
        | LibFn::RoundUp
        | LibFn::RoundDown
        | LibFn::Trunc
        | LibFn::MRound
        | LibFn::Even
        | LibFn::Odd
        | LibFn::Sqrt
        | LibFn::SqrtPi
        | LibFn::Power
        | LibFn::Exp
        | LibFn::Ln
        | LibFn::Log
        | LibFn::Log10
        | LibFn::Sign
        | LibFn::Quotient
        | LibFn::Fact
        | LibFn::Gcd
        | LibFn::Lcm
        | LibFn::Degrees
        | LibFn::Radians
        | LibFn::Sin
        | LibFn::Cos
        | LibFn::Tan
        | LibFn::Cot
        | LibFn::Asin
        | LibFn::Acos
        | LibFn::Atan
        | LibFn::Acot
        | LibFn::Sinh
        | LibFn::Cosh
        | LibFn::Tanh
        | LibFn::Coth
        | LibFn::Asinh
        | LibFn::Acosh
        | LibFn::Atanh
        | LibFn::Acoth
        | LibFn::Currency
        | LibFn::Rand
        | LibFn::RandBetween => math_template(f, a, &bad, false),
    }
}

/// `blank`: the first argument was blank (and is 0 here); LN of it is -Infinity, not
/// an error, as in Power BI.
/// SEARCH's pattern as a regular expression: `?` is any character, `*` any run, and
/// `~` makes the next one literal (the interpreter's `wildcard_find`).
fn wildcard_regex(p: &str) -> String {
    format!(
        "replace(replace(replace(replace(replace(replace(replace(replace(regexp_replace({p}, '([.^$+(){{}}\\[\\]|\\\\])', '\\\\\\1', 'g'), '~~', chr(1)), '~?', chr(2)), '~*', chr(3)), '?', '.'), '*', '.*'), chr(1), '~'), chr(2), '\\?'), chr(3), '\\*')"
    )
}

/// The serial day of microseconds since 1899-12-30 (`ArgKind::Moment`).
fn day_sql(us: &str) -> String {
    format!("CAST(floor({us} / 86400000000) AS BIGINT)")
}

/// NETWORKDAYS: the days from `lo` to `hi` (serial days, `lo` <= `hi`) that aren't
/// weekend days under weekend code `w`, counted without a loop: whole weeks, then
/// each weekend day that falls in the remaining days (the interpreter's
/// `work_days`).
fn work_days_sql(lo: &str, hi: &str, w: &str, bad: &str) -> String {
    let n = format!("({hi} - {lo} + 1)");
    // 1899-12-30 (serial 0) was a Saturday; Sunday is 0.
    let dow = format!("(({lo} + 6) % 7)");
    let hit =
        |x: &str| format!("(CASE WHEN ((({x}) - {dow}) % 7 + 7) % 7 < {n} % 7 THEN 1 ELSE 0 END)");
    format!(
        "(CASE WHEN {w} BETWEEN 1 AND 7 THEN {n} - ({n} // 7) * 2 - {} - {} WHEN {w} BETWEEN 11 AND 17 THEN {n} - {n} // 7 - {} ELSE {bad} END)",
        hit(&format!("({w} + 5) % 7")),
        hit(&format!("({w} + 6) % 7")),
        hit(&format!("{w} - 11")),
    )
}

/// YEARFRAC basis 1 (actual/actual) of dates `_y.a` <= `_y.b`, as Excel does it:
/// within a year, over 366 days if a 29 February is in reach; across years, over the
/// average length of the years spanned (the interpreter's `actual_actual`).
fn actual_actual_sql() -> String {
    let leap = |y: &str| format!("(({y}) % 4 = 0 AND ({y}) % 100 <> 0 OR ({y}) % 400 = 0)");
    let (y1, y2) = ("year(_y.a)", "year(_y.b)");
    format!(
        "(CASE WHEN {y1} = {y2} OR ({y2} = {y1} + 1 AND (month(_y.a) > month(_y.b) OR (month(_y.a) = month(_y.b) AND day(_y.a) >= day(_y.b)))) THEN (_y.b - _y.a) / (CASE WHEN {y1} = {y2} THEN CASE WHEN {l1} THEN 366 ELSE 365 END WHEN ({l1} AND month(_y.a) < 3) OR ({l2} AND (month(_y.b) > 2 OR (month(_y.b) = 2 AND day(_y.b) = 29))) THEN 366 ELSE 365 END) ELSE (_y.b - _y.a) / ((make_date({y2} + 1, 1, 1) - make_date({y1}, 1, 1)) / ({y2} - {y1} + 1)) END)",
        l1 = leap(y1),
        l2 = leap(y2),
    )
}

/// The date and time functions; Moment arguments are microseconds since 1899-12-30.
fn time_template(f: LibFn, a: &[String], bad: &str) -> String {
    let opt = |i: usize, default: &str| a.get(i).cloned().unwrap_or_else(|| default.into());
    // The time of day, in microseconds.
    let tod = |u: &str| format!("({u} - {} * 86400000000)", day_sql(u));
    let date = |u: &str| format!("(DATE '1899-12-30' + CAST({} AS INTEGER))", day_sql(u));
    let not_date = |t: &str| {
        format!("error('Cannot convert value ''' || {t} || ''' of type Text to type Date.')")
    };
    match f {
        LibFn::Hour => format!("CAST(floor({} / 3600000000) AS DOUBLE)", tod(&a[0])),
        LibFn::Minute => format!("CAST(floor({} / 60000000) % 60 AS DOUBLE)", tod(&a[0])),
        LibFn::Second => format!("CAST(floor({} / 1000000) % 60 AS DOUBLE)", tod(&a[0])),
        // Hours past 24 wrap round; a negative time is an error.
        LibFn::Time => {
            let total = format!("({} * 3600 + {} * 60 + {})", a[0], a[1], a[2]);
            format!(
                "(CASE WHEN {total} < 0 THEN {bad} ELSE TIMESTAMP '1899-12-30 00:00:00' + to_microseconds(CAST(({total} % 86400) * 1000000 AS BIGINT)) END)"
            )
        }
        LibFn::TimeValue => {
            let t = &a[0];
            format!(
                "(CASE WHEN {t} IS NULL THEN NULL ELSE DATE '1899-12-30' + coalesce(TRY_CAST(trim({t}) AS TIME), CAST(try_strptime(upper(trim({t})), '%I:%M %p') AS TIME), CAST(try_strptime(upper(trim({t})), '%I:%M:%S %p') AS TIME), CAST(TRY_CAST(trim({t}) AS TIMESTAMP) AS TIME), {}) END)",
                not_date(t)
            )
        }
        LibFn::DateValue => {
            let t = &a[0];
            format!(
                "(CASE WHEN {t} IS NULL THEN NULL ELSE coalesce(CAST(TRY_CAST(trim({t}) AS TIMESTAMP) AS DATE), CAST(try_strptime(trim({t}), '%m/%d/%Y') AS DATE), {}) END)",
                not_date(t)
            )
        }
        // Week 1 holds 1 January, weeks starting on the type's day; 21 is ISO.
        LibFn::WeekNum => {
            let d = date(&a[0]);
            let t = opt(1, "1");
            format!(
                "(CASE WHEN {t} = 21 THEN CAST(week({d}) AS DOUBLE) WHEN {t} IN (1, 2, 11, 12, 13, 14, 15, 16, 17) THEN CAST((dayofyear({d}) - 1 + (dayofweek(date_trunc('year', {d})) - (CASE {t} WHEN 1 THEN 0 WHEN 2 THEN 1 WHEN 17 THEN 0 ELSE {t} - 10 END) + 7) % 7) // 7 + 1 AS DOUBLE) ELSE {bad} END)"
            )
        }
        // Basis 0 (US 30/360), 2 (actual/360), 3 (actual/365), 4 (European 30/360),
        // in whole days, in either order; basis 1 (actual/actual) isn't done yet.
        LibFn::YearFrac => {
            let (d1, d2) = (day_sql(&a[0]), day_sql(&a[1]));
            let b = opt(2, "0");
            let last_feb = |x: &str| format!("(month({x}) = 2 AND day({x} + 1) = 1)");
            let us = format!(
                "(CASE WHEN {} THEN 30 WHEN day(_y.a) = 31 THEN 30 ELSE day(_y.a) END)",
                last_feb("_y.a")
            );
            let us2 = format!(
                "(CASE WHEN {} AND {} THEN 30 WHEN day(_y.b) = 31 AND day(_y.a) >= 30 THEN 30 ELSE day(_y.b) END)",
                last_feb("_y.a"),
                last_feb("_y.b")
            );
            let thirty = |e1: &str, e2: &str| {
                format!(
                    "((year(_y.b) - year(_y.a)) * 360 + (month(_y.b) - month(_y.a)) * 30 + ({e2} - {e1})) / 360"
                )
            };
            format!(
                "list_transform([struct_pack(a := DATE '1899-12-30' + CAST(least({d1}, {d2}) AS INTEGER), b := DATE '1899-12-30' + CAST(greatest({d1}, {d2}) AS INTEGER))], lambda _y: CASE {b} WHEN 0 THEN {} WHEN 2 THEN (_y.b - _y.a) / 360 WHEN 3 THEN (_y.b - _y.a) / 365 WHEN 4 THEN {} WHEN 1 THEN {} ELSE {bad} END)[1]",
                thirty(&us, &us2),
                thirty("least(day(_y.a), 30)", "least(day(_y.b), 30)"),
                actual_actual_sql(),
            )
        }
        LibFn::NetworkDays => {
            let (d1, d2) = (day_sql(&a[0]), day_sql(&a[1]));
            let w = opt(2, "1");
            format!(
                "CAST(CASE WHEN {d1} <= {d2} THEN {} ELSE -{} END AS DOUBLE)",
                work_days_sql(&d1, &d2, &w, bad),
                work_days_sql(&d2, &d1, &w, bad)
            )
        }
        _ => unreachable!("{} isn't a date function", f.name()),
    }
}

fn text_template(f: LibFn, a: &[String], bad: &str) -> String {
    let opt = |i: usize, default: &str| a.get(i).cloned().unwrap_or_else(|| default.into());
    match f {
        // The position of the first match at or after `start`; text not found is the
        // fourth argument, or an error without one.
        LibFn::Find | LibFn::Search => {
            let (find, within, start) = (&a[0], &a[1], opt(2, "1"));
            let missing = a.get(3).cloned().unwrap_or_else(|| {
                format!(
                    "error('The search Text provided to function ''{}'' could not be found in the given text.')",
                    f.name()
                )
            });
            let rest = format!("substring({within}, {start})");
            let at = if f == LibFn::Find {
                format!("instr({rest}, {find})")
            } else {
                let rx = wildcard_regex(find);
                format!(
                    "(CASE WHEN regexp_matches({rest}, {rx}, 'is') THEN instr({rest}, regexp_extract({rest}, {rx}, 0, 'is')) ELSE 0 END)"
                )
            };
            format!(
                "(CASE WHEN {start} < 1 OR {start} > length({within}) + 1 THEN {bad} WHEN {at} > 0 THEN {at} + {start} - 1 ELSE {missing} END)"
            )
        }
        LibFn::ContainsString => {
            // Nothing is found in empty text, not even empty text.
            format!(
                "(length({w}) > 0 AND regexp_matches({w}, {}, 'is'))",
                wildcard_regex(&a[1]),
                w = a[0]
            )
        }
        LibFn::ContainsStringExact => format!("contains({}, {})", a[0], a[1]),
        LibFn::Exact => format!("({} = {})", a[0], a[1]),
        LibFn::Replace => format!(
            "(CASE WHEN {s} < 1 OR {n} < 0 THEN {bad} ELSE substring({t}, 1, {s} - 1) || {new} || substring({t}, {s} + {n}) END)",
            t = a[0],
            s = a[1],
            n = a[2],
            new = a[3]
        ),
        LibFn::Rept => format!(
            "(CASE WHEN {n} < 0 THEN {bad} ELSE repeat({t}, {n}) END)",
            t = a[0],
            n = a[1]
        ),
        // Rounded to `d` decimals (halves away from zero) as a whole number of
        // 10^-d, then written with thousands separators unless the third argument
        // says not to; the interpreter does the same arithmetic.
        LibFn::Fixed => {
            let (x, d, plain) = (&a[0], opt(1, "2"), opt(2, "0"));
            let n = format!("round(abs({x}) * pow(10, {d}))");
            let whole = format!(
                "(CASE WHEN {d} > 0 THEN trunc({n} / pow(10, {d})) ELSE {n} / pow(10, {d}) END)"
            );
            let digits = format!(
                "(CASE WHEN {plain} <> 0 THEN format('{{:.0f}}', {whole}) ELSE format('{{:,.0f}}', {whole}) END)"
            );
            let frac = format!(
                "(CASE WHEN {d} > 0 THEN '.' || lpad(format('{{:.0f}}', {n} - {whole} * pow(10, {d})), CAST({d} AS INTEGER), '0') ELSE '' END)"
            );
            format!(
                "(CASE WHEN {x} IS NULL THEN NULL ELSE (CASE WHEN {x} < 0 AND {n} > 0 THEN '-' ELSE '' END) || {digits} || {frac} END)"
            )
        }
        LibFn::Unichar => format!(
            "(CASE WHEN {x} < 1 OR {x} > 1114111 THEN {bad} ELSE chr(CAST(trunc({x}) AS INTEGER)) END)",
            x = a[0]
        ),
        LibFn::Unicode => format!(
            "(CASE WHEN length({t}) = 0 THEN NULL ELSE CAST(unicode({t}) AS DOUBLE) END)",
            t = a[0]
        ),
        LibFn::CombineValues => a[1..].join(&format!(" || {} || ", a[0])),
        _ => unreachable!("{} isn't a text function", f.name()),
    }
}

fn math_template(f: LibFn, a: &[String], bad: &str, blank: bool) -> String {
    let x = a.first().cloned().unwrap_or_default();
    let opt = |i: usize, default: &str| a.get(i).cloned().unwrap_or_else(|| default.into());
    let div0 = format!(
        "error('Division by zero has occurred when evaluating function ''{}''.')",
        f.name()
    );
    let guard =
        |cond: String, value: String| format!("(CASE WHEN {cond} THEN {bad} ELSE {value} END)");
    match f {
        LibFn::Ceiling | LibFn::Floor => {
            let s = &a[1];
            let (op, zero) = if f == LibFn::Ceiling {
                ("ceil", "0")
            } else {
                ("floor", bad)
            };
            format!(
                "(CASE WHEN {s} = 0 THEN {zero} WHEN {x} > 0 AND {s} < 0 THEN {bad} ELSE {s} * {op}(round({x} / {s}, 9)) END)"
            )
        }
        LibFn::IsoCeiling => {
            let s = opt(1, "1");
            format!("(CASE WHEN {s} = 0 THEN 0 ELSE abs({s}) * ceil(round({x} / abs({s}), 9)) END)")
        }
        LibFn::RoundUp | LibFn::RoundDown | LibFn::Trunc => {
            let d = opt(1, "0");
            let op = if f == LibFn::RoundUp { "ceil" } else { "floor" };
            format!(
                "(sign({x}) * {op}(round(abs({x}) * pow(10, trunc({d})), 9)) / pow(10, trunc({d})))"
            )
        }
        LibFn::MRound => {
            let m = &a[1];
            format!(
                "(CASE WHEN {m} = 0 THEN 0 WHEN ({x} > 0 AND {m} < 0) OR ({x} < 0 AND {m} > 0) THEN {bad} ELSE {m} * round(round({x} / {m}, 9)) END)"
            )
        }
        LibFn::Even => format!("(sign({x}) * ceil(abs({x}) / 2) * 2)"),
        LibFn::Odd => format!(
            "(CASE WHEN {x} < 0 THEN -(ceil((abs({x}) + 1) / 2) * 2 - 1) ELSE ceil((abs({x}) + 1) / 2) * 2 - 1 END)"
        ),
        LibFn::Sqrt => guard(format!("{x} < 0"), format!("sqrt({x})")),
        LibFn::SqrtPi => guard(format!("{x} < 0"), format!("sqrt({x} * pi())")),
        // 0 to a negative power is an error; an odd root of a negative number is
        // negative (POWER ( -8, 1/3 ) is -2).
        LibFn::Power => {
            let y = &a[1];
            format!(
                "(CASE WHEN {x} = 0 AND {y} < 0 THEN {bad} WHEN {x} < 0 AND {y} <> trunc({y}) AND abs(1 / {y} - round(1 / {y})) < 1e-9 AND CAST(round(1 / {y}) AS BIGINT) % 2 <> 0 THEN -pow(-({x}), {y}) ELSE pow({x}, {y}) END)"
            )
        }
        LibFn::Ln | LibFn::Log10 if blank => "'-inf'::DOUBLE".into(),
        LibFn::Log if blank => {
            let b = opt(1, "10");
            format!("(CASE WHEN {b} <= 0 OR {b} = 1 THEN {bad} ELSE '-inf'::DOUBLE / ln({b}) END)")
        }
        LibFn::Exp => format!("exp({x})"),
        LibFn::Ln => guard(format!("{x} <= 0"), format!("ln({x})")),
        LibFn::Log => {
            let b = opt(1, "10");
            guard(
                format!("{x} <= 0 OR {b} <= 0 OR {b} = 1"),
                format!("(ln({x}) / ln({b}))"),
            )
        }
        LibFn::Log10 => guard(format!("{x} <= 0"), format!("log10({x})")),
        LibFn::Sign => format!("CAST(sign({x}) AS DOUBLE)"),
        LibFn::Quotient => format!(
            "(CASE WHEN {d} = 0 THEN {div0} ELSE trunc({x} / {d}) END)",
            d = a[1]
        ),
        LibFn::Fact => guard(
            format!("{x} < 0 OR {x} >= 171"),
            format!(
                "(CASE WHEN {x} < 1 THEN 1 ELSE list_product(list_transform(range(1, CAST(trunc({x}) AS BIGINT) + 1), lambda _i: CAST(_i AS DOUBLE))) END)"
            ),
        ),
        LibFn::Gcd | LibFn::Lcm => {
            let y = &a[1];
            guard(
                format!("{x} < 0 OR {y} < 0"),
                format!(
                    "CAST({}(CAST(trunc({x}) AS BIGINT), CAST(trunc({y}) AS BIGINT)) AS DOUBLE)",
                    f.name().to_lowercase()
                ),
            )
        }
        LibFn::Degrees => format!("({x} * 180 / pi())"),
        LibFn::Radians => format!("({x} * pi() / 180)"),
        LibFn::Sin => format!("sin({x})"),
        LibFn::Cos => format!("cos({x})"),
        LibFn::Tan => format!("tan({x})"),
        LibFn::Cot => format!("(CASE WHEN {x} = 0 THEN {div0} ELSE 1 / tan({x}) END)"),
        LibFn::Asin => guard(format!("abs({x}) > 1"), format!("asin({x})")),
        LibFn::Acos => guard(format!("abs({x}) > 1"), format!("acos({x})")),
        LibFn::Atan => format!("atan({x})"),
        LibFn::Acot => format!("(pi() / 2 - atan({x}))"),
        LibFn::Sinh => format!("((exp({x}) - exp(-({x}))) / 2)"),
        LibFn::Cosh => format!("((exp({x}) + exp(-({x}))) / 2)"),
        LibFn::Tanh => format!(
            "(CASE WHEN {x} > 20 THEN 1 WHEN {x} < -20 THEN -1 ELSE (exp({x}) - exp(-({x}))) / (exp({x}) + exp(-({x}))) END)"
        ),
        LibFn::Coth => format!(
            "(CASE WHEN {x} = 0 THEN {div0} WHEN {x} > 20 THEN 1 WHEN {x} < -20 THEN -1 ELSE (exp({x}) + exp(-({x}))) / (exp({x}) - exp(-({x}))) END)"
        ),
        LibFn::Asinh => format!("ln({x} + sqrt({x} * {x} + 1))"),
        LibFn::Acosh => guard(format!("{x} < 1"), format!("ln({x} + sqrt({x} * {x} - 1))")),
        LibFn::Atanh => guard(
            format!("abs({x}) >= 1"),
            format!("(0.5 * ln((1 + {x}) / (1 - {x})))"),
        ),
        LibFn::Acoth => guard(
            format!("abs({x}) <= 1"),
            format!("(0.5 * ln(({x} + 1) / ({x} - 1)))"),
        ),
        LibFn::Currency => format!("round({x}, 4)"),
        LibFn::Rand => "random()".into(),
        LibFn::RandBetween => format!(
            "CAST(floor(random() * ({b} - {lo} + 1)) + {lo} AS DOUBLE)",
            lo = a[0],
            b = a[1]
        ),
        _ => unreachable!("{} isn't a math function", f.name()),
    }
}

fn call_sql(func: &ScalarFunc, a: &[(String, ValueType)]) -> Result<(String, ValueType)> {
    let num = ValueType::Number;
    Ok(match func {
        ScalarFunc::Lib(f) => lib_sql(*f, a),
        ScalarFunc::Divide => {
            let alt = a.get(2).map(|x| x.0.as_str()).unwrap_or("NULL");
            (
                format!(
                    "(CASE WHEN coalesce({b}, 0) = 0 THEN {alt} ELSE ({x}) / ({b}) END)",
                    x = divided(&a[0]),
                    b = divided(&a[1])
                ),
                num,
            )
        }
        ScalarFunc::If => {
            let mut branches = vec![a[1].clone()];
            branches.push(a.get(2).cloned().unwrap_or(("NULL".into(), a[1].1)));
            let (b, ty) = unify(&branches);
            (
                format!(
                    "(CASE WHEN coalesce({}, FALSE) THEN {} ELSE {} END)",
                    bool_of(&a[0]),
                    b[0],
                    b[1]
                ),
                ty,
            )
        }
        ScalarFunc::Coalesce => {
            let (b, ty) = unify(a);
            (format!("coalesce({})", b.join(", ")), ty)
        }
        ScalarFunc::And => (
            format!(
                "(coalesce({}, FALSE) AND coalesce({}, FALSE))",
                bool_of(&a[0]),
                bool_of(&a[1])
            ),
            ValueType::Bool,
        ),
        ScalarFunc::Or => (
            format!(
                "(coalesce({}, FALSE) OR coalesce({}, FALSE))",
                bool_of(&a[0]),
                bool_of(&a[1])
            ),
            ValueType::Bool,
        ),
        ScalarFunc::Not => (
            format!("(NOT coalesce({}, FALSE))", bool_of(&a[0])),
            ValueType::Bool,
        ),
        ScalarFunc::IsBlank => (format!("(({}) IS NULL)", a[0].0), ValueType::Bool),
        ScalarFunc::Year | ScalarFunc::Month | ScalarFunc::Day | ScalarFunc::Quarter => {
            let part = match func {
                ScalarFunc::Year => "year",
                ScalarFunc::Month => "month",
                ScalarFunc::Day => "day",
                _ => "quarter",
            };
            (
                format!("CAST({part}(TRY_CAST({} AS TIMESTAMP)) AS BIGINT)", a[0].0),
                num,
            )
        }
        ScalarFunc::Min | ScalarFunc::Max => {
            let f = if matches!(func, ScalarFunc::Min) {
                "least"
            } else {
                "greatest"
            };
            let numeric = |t: ValueType| {
                matches!(t, ValueType::Number | ValueType::Integer | ValueType::Bool)
            };
            if numeric(a[0].1) && numeric(a[1].1) {
                // Numbers: blank compares as zero but comes back as blank when it wins;
                // on a tie the other one does (as interp's scalar). Each argument is
                // computed once, through a lambda.
                let op = if f == "least" { "<" } else { ">" };
                (
                    format!(
                        "list_transform([struct_pack(x := CAST({x} AS DOUBLE), y := CAST({y} AS DOUBLE))], lambda _l: CASE WHEN coalesce(_l.x, 0) {op} coalesce(_l.y, 0) THEN _l.x WHEN coalesce(_l.y, 0) {op} coalesce(_l.x, 0) THEN _l.y ELSE coalesce(_l.x, _l.y) END)[1]",
                        x = a[0].0,
                        y = a[1].0
                    ),
                    num,
                )
            } else {
                // Text and dates: least/greatest ignore the blank one.
                let (p, ty) = unify(a);
                (format!("{f}({}, {})", p[0], p[1]), ty)
            }
        }
        ScalarFunc::Substitute => {
            let (t, old, new) = (text_sql(&a[0]), text_sql(&a[1]), text_sql(&a[2]));
            let sql = match a.get(3) {
                None => {
                    format!("(CASE WHEN {old} = '' THEN {t} ELSE replace({t}, {old}, {new}) END)")
                }
                // Only the k-th occurrence: the parts around it, joined back.
                Some(k) => {
                    let k = whole_sql(k);
                    let parts = format!("string_split({t}, {old})");
                    format!(
                        "(CASE WHEN {old} = '' OR {k} < 1 OR {k} >= len({parts}) THEN {t} ELSE array_to_string(list_slice({parts}, 1, {k}), {old}) || {new} || array_to_string(list_slice({parts}, {k} + 1, len({parts})), {old}) END)"
                    )
                }
            };
            (sql, ValueType::Text)
        }
        ScalarFunc::Format => (format_sql(a)?, ValueType::Text),
        // An error in the value's own SQL is caught. One raised inside an aggregate or
        // iterator the value refers to is computed elsewhere in the query and still
        // fails it (docs/KNOWN-LIMITS.md).
        ScalarFunc::IfError => {
            let (b, ty) = unify(&[finite_or_error(&a[0]), a[1].clone()]);
            (
                format!(
                    "list_transform([{}], lambda _e: CASE WHEN _e IS NULL THEN {} ELSE _e.v END)[1]",
                    try_sql(&b[0])?,
                    b[1]
                ),
                ty,
            )
        }
        ScalarFunc::IsError => (
            format!("({} IS NULL)", try_sql(&finite_or_error(&a[0]).0)?),
            ValueType::Bool,
        ),
        ScalarFunc::Error => (format!("error({})", text_sql(&a[0])), ValueType::Text),
        ScalarFunc::Date => {
            // As Power BI: the parts are rounded, months and days roll over, but a day
            // of 0 or a year outside 1–9999 is an error (interp's `ScalarFunc::Date`).
            let part = |x: &(String, ValueType)| {
                format!(
                    "CAST(round(coalesce(CAST({} AS DOUBLE), 0)) AS BIGINT)",
                    x.0
                )
            };
            let bad = "error('An argument of function ''DATE'' has the wrong data type or the result is too large or too small.')";
            (
                format!(
                    "list_transform([struct_pack(y := {}, m := {}, d := {})], lambda _l: CASE WHEN _l.d = 0 THEN {bad} ELSE list_transform([CAST(make_date(CASE WHEN _l.y BETWEEN 0 AND 1899 THEN _l.y + 1900 ELSE _l.y END, 1, 1) + to_months(CAST(_l.m - 1 AS INTEGER)) + to_days(CAST(_l.d - 1 AS INTEGER)) AS DATE)], lambda _r: CASE WHEN year(_r) BETWEEN 1 AND 9999 THEN _r ELSE {bad} END)[1] END)[1]",
                    part(&a[0]),
                    part(&a[1]),
                    part(&a[2])
                ),
                ValueType::Date,
            )
        }
        // The local date and time, as Power BI Desktop's; tests fix the clock.
        ScalarFunc::Today | ScalarFunc::UtcToday => (
            match crate::clock::fixed() {
                Some(at) => format!("DATE {}", string(&at[..10])),
                None if *func == ScalarFunc::Today => "current_date".into(),
                None => "CAST(timezone('UTC', now()) AS DATE)".into(),
            },
            ValueType::Date,
        ),
        ScalarFunc::Now | ScalarFunc::UtcNow => (
            match crate::clock::fixed() {
                Some(at) => format!("TIMESTAMP {}", string(&at)),
                None if *func == ScalarFunc::Now => "current_localtimestamp()".into(),
                None => "CAST(timezone('UTC', now()) AS TIMESTAMP)".into(),
            },
            ValueType::DateTime,
        ),
        ScalarFunc::Weekday => {
            let d = date_sql(&a[0]);
            let kind = a.get(1).map(whole_sql).unwrap_or_else(|| "1".into());
            (
                format!(
                    "(CASE {kind} WHEN 2 THEN isodow({d}) WHEN 3 THEN isodow({d}) - 1 ELSE dayofweek({d}) + 1 END)"
                ),
                num,
            )
        }
        ScalarFunc::EoMonth => (
            format!(
                "last_day(CAST(date_trunc('month', {}) + to_months(CAST({} AS INTEGER)) AS DATE))",
                date_sql(&a[0]),
                whole_sql(&a[1])
            ),
            ValueType::Date,
        ),
        ScalarFunc::EDate => (
            format!(
                "CAST({} + to_months(CAST({} AS INTEGER)) AS DATE)",
                date_sql(&a[0]),
                whole_sql(&a[1])
            ),
            ValueType::Date,
        ),
        // date_diff counts the unit boundaries crossed, as DATEDIFF does.
        ScalarFunc::DateDiff(p) => (
            format!(
                "date_diff('{}', {}, {})",
                p.sql(),
                date_sql(&a[0]),
                date_sql(&a[1])
            ),
            num,
        ),
    })
}

fn unary_sql(op: UnaryOp, x: &(String, ValueType)) -> (String, ValueType) {
    match op {
        // Negating an integer stays an integer. CAST first so a 32-bit literal
        // doesn't overflow on the way there; i64::MIN is not a DAX literal.
        UnaryOp::Neg if x.1 == ValueType::Integer => {
            (format!("(-CAST({} AS BIGINT))", x.0), ValueType::Integer)
        }
        UnaryOp::Neg => (format!("(-({}))", serial_sql(x)), ValueType::Number),
        UnaryOp::Plus => x.clone(),
        UnaryOp::Not => (
            format!("(NOT coalesce({}, FALSE))", bool_of(x)),
            ValueType::Bool,
        ),
    }
}

fn binary_sql(
    op: BinaryOp,
    l: &(String, ValueType),
    r: &(String, ValueType),
) -> (String, ValueType) {
    let dated = l.1.is_date() || r.1.is_date();
    // A date with a number: both as serial numbers.
    let (ls, rs) = (serial_sql(l), serial_sql(r));
    let (a, b) = if dated
        && (!(l.1.is_date() && r.1.is_date())
            || matches!(op, BinaryOp::Mul | BinaryOp::Div | BinaryOp::Pow))
    {
        (&ls, &rs)
    } else {
        (&l.0, &r.0)
    };
    let like = if l.1 == ValueType::Text || r.1 == ValueType::Text {
        ValueType::Text
    } else if l.1.is_date() && r.1.is_date() {
        ValueType::DateTime
    } else if dated {
        ValueType::Number
    } else if l.1 == ValueType::Integer && r.1 == ValueType::Integer {
        ValueType::Integer
    } else if (l.1 == ValueType::Integer && r.1 == ValueType::Number)
        || (r.1 == ValueType::Integer && l.1 == ValueType::Number)
    {
        // 1 = 1.5 stays a double comparison (casting 1.5 to bigint would truncate).
        ValueType::Number
    } else {
        l.1
    };
    let cmp = |sym: &str| {
        let (l, r) = if like == ValueType::Number {
            (
                &(ls.clone(), ValueType::Number),
                &(rs.clone(), ValueType::Number),
            )
        } else {
            (l, r)
        };
        let (a, b) = (blank_as(l, like), blank_as(r, like));
        if like != ValueType::Number {
            return (format!("({a} {sym} {b})"), ValueType::Bool);
        }
        // Comparing with NaN is false in Power BI (only <> holds); DuckDB orders NaN
        // above every number. A literal side can't be NaN.
        let nan: Vec<String> = [&a, &b]
            .into_iter()
            .filter(|x| x.parse::<f64>().is_err())
            .map(|x| format!("isnan(CAST({x} AS DOUBLE))"))
            .collect();
        if nan.is_empty() {
            return (format!("({a} {sym} {b})"), ValueType::Bool);
        }
        (
            format!(
                "(CASE WHEN {} THEN {} ELSE ({a} {sym} {b}) END)",
                nan.join(" OR "),
                if sym == "<>" { "TRUE" } else { "FALSE" }
            ),
            ValueType::Bool,
        )
    };
    // DuckDB doesn't look at the second operand of these where the first is blank, nor at
    // one with no type of its own, and an error there was lost. Both are read first.
    let whole = l.1 == ValueType::Integer && r.1 == ValueType::Integer;
    let first = match op {
        BinaryOp::Mul if whole => Some(("BIGINT", "_d.a * _d.b", ValueType::Integer)),
        BinaryOp::Mul => Some(("DOUBLE", "_d.a * _d.b", ValueType::Number)),
        BinaryOp::Div => Some(("DOUBLE", "_d.a / coalesce(_d.b, 0)", ValueType::Number)),
        BinaryOp::Pow => Some(("DOUBLE", "power(_d.a, _d.b)", ValueType::Number)),
        _ => None,
    };
    if let Some((ty, body, out)) = first
        && b.contains("error(")
    {
        return (
            format!(
                "list_transform([struct_pack(a := CAST({a} AS {ty}), b := CAST({b} AS {ty}))], lambda _d: {body})[1]"
            ),
            out,
        );
    }
    match op {
        // Adding to or subtracting from a date gives a date/time (blank is day 0).
        BinaryOp::Add | BinaryOp::Sub if dated => {
            let sym = if op == BinaryOp::Add { "+" } else { "-" };
            (
                format!(
                    "(CASE WHEN ({}) IS NULL AND ({}) IS NULL THEN NULL ELSE (TIMESTAMP '1899-12-30 00:00:00' + to_microseconds(coalesce({}, 0) {sym} coalesce({}, 0))) END)",
                    l.0,
                    r.0,
                    micros_sql(l),
                    micros_sql(r)
                ),
                ValueType::DateTime,
            )
        }
        BinaryOp::Add | BinaryOp::Sub if l.1 == ValueType::Integer && r.1 == ValueType::Integer => {
            let sym = if op == BinaryOp::Add { "+" } else { "-" };
            // BIGINT, not DuckDB's default INT32: 1000000 * 1000000 overflows INT32
            // and still fits in DAX's 64-bit integers. Overflow errors, as in Power BI.
            (
                format!(
                    "(CASE WHEN ({a}) IS NULL AND ({b}) IS NULL THEN NULL ELSE coalesce(CAST({a} AS BIGINT), 0) {sym} coalesce(CAST({b} AS BIGINT), 0) END)"
                ),
                ValueType::Integer,
            )
        }
        BinaryOp::Add | BinaryOp::Sub => {
            let sym = if op == BinaryOp::Add { "+" } else { "-" };
            (
                format!(
                    "(CASE WHEN ({a}) IS NULL AND ({b}) IS NULL THEN NULL ELSE coalesce({a}, 0) {sym} coalesce({b}, 0) END)"
                ),
                ValueType::Number,
            )
        }
        // Two integers stay 64-bit. Anything else is a double (and a blank factor
        // stays blank: NULL times a number is NULL).
        BinaryOp::Mul if l.1 == ValueType::Integer && r.1 == ValueType::Integer => (
            format!("(CAST({a} AS BIGINT) * CAST({b} AS BIGINT))"),
            ValueType::Integer,
        ),
        BinaryOp::Mul => (
            format!("(CAST({a} AS DOUBLE) * CAST({b} AS DOUBLE))"),
            ValueType::Number,
        ),
        // A blank numerator gives blank (NULL / x); a blank divisor is 0, and DuckDB's
        // IEEE division gives inf and nan as Power BI does.
        BinaryOp::Div => (
            format!("(CAST({a} AS DOUBLE) / coalesce(CAST({b} AS DOUBLE), 0))"),
            ValueType::Number,
        ),
        BinaryOp::Pow => (format!("power({a}, {b})"), ValueType::Number),
        BinaryOp::Concat => (
            format!("({} || {})", text_sql(l), text_sql(r)),
            ValueType::Text,
        ),
        BinaryOp::Eq => cmp("="),
        BinaryOp::StrictEq => (
            format!("(({a}) IS NOT DISTINCT FROM ({b}))"),
            ValueType::Bool,
        ),
        BinaryOp::Ne => cmp("<>"),
        BinaryOp::Lt => cmp("<"),
        BinaryOp::Le => cmp("<="),
        BinaryOp::Gt => cmp(">"),
        BinaryOp::Ge => cmp(">="),
        BinaryOp::And => (
            format!(
                "(coalesce({}, FALSE) AND coalesce({}, FALSE))",
                bool_of(l),
                bool_of(r)
            ),
            ValueType::Bool,
        ),
        BinaryOp::Or => (
            format!(
                "(coalesce({}, FALSE) OR coalesce({}, FALSE))",
                bool_of(l),
                bool_of(r)
            ),
            ValueType::Bool,
        ),
        BinaryOp::In => ("NULL".into(), ValueType::Bool),
    }
}

/// A literal compared against a value of type `t`.
fn typed_literal(text: &str, t: DataType) -> String {
    match crate::sqltype(t) {
        Some(target) if t != DataType::String => {
            format!("TRY_CAST({} AS {target})", string(text.trim()))
        }
        _ => string(text),
    }
}

/// A basic filter listing more values than this (a slicer with hundreds chosen) is
/// compared against one JSON literal instead of an IN list.
const LONG_LIST: usize = 100;

/// The predicate for a column filter, over `e` (a column of type `t`).
fn predicate(e: &str, t: DataType, kind: &FilterKind) -> Option<String> {
    let text = format!("CAST({e} AS VARCHAR)");
    match kind {
        FilterKind::All | FilterKind::TopN { .. } => None,
        FilterKind::Basic { values, exclude } => {
            // A date/time column's keys have a time; a whole date (as Power BI's
            // literals at midnight come in) means midnight.
            let timed = matches!(t, DataType::DateTime | DataType::DateTimeTz);
            let listed: Vec<std::borrow::Cow<str>> = values
                .iter()
                .flatten()
                .map(|v| match v.len() {
                    10 if timed && v.as_bytes()[4] == b'-' => format!("{v} 00:00:00").into(),
                    _ => v.as_str().into(),
                })
                .collect();
            let mut parts = Vec::new();
            if listed.len() > LONG_LIST {
                // One literal, not thousands: DuckDB spends its time parsing and
                // planning a long IN list (67 ms for 5,000 values against 10 ms this
                // way, on a query that takes 5 ms unfiltered).
                let json = serde_json::to_string(&listed).expect("a list of strings");
                parts.push(format!(
                    "{text} IN (SELECT unnest(from_json({}, '[\"VARCHAR\"]')))",
                    string(&json)
                ));
            } else if !listed.is_empty() {
                let listed: Vec<String> = listed.iter().map(|v| string(v)).collect();
                parts.push(format!("{text} IN ({})", listed.join(", ")));
            }
            if values.iter().any(Option::is_none) {
                parts.push(format!("{e} IS NULL"));
            }
            let any = if parts.is_empty() {
                "FALSE".to_string()
            } else {
                format!("({})", parts.join(" OR "))
            };
            Some(if *exclude {
                format!("NOT coalesce({any}, FALSE)")
            } else {
                any
            })
        }
        FilterKind::Advanced { conditions, or } => {
            let parts: Vec<String> = conditions
                .iter()
                .filter_map(|c| condition(e, t, c))
                .collect();
            if parts.is_empty() {
                return None;
            }
            Some(format!(
                "({})",
                parts.join(if *or { " OR " } else { " AND " })
            ))
        }
        FilterKind::RelativeDate {
            period,
            count,
            unit,
        } => {
            let (lo, hi) = relative_range(*period, *count, *unit);
            Some(format!(
                "(CAST({e} AS DATE) >= {lo} AND CAST({e} AS DATE) < {hi})"
            ))
        }
    }
}

/// The half-open date range `[lo, hi)` of a relative date filter, as SQL over
/// `current_date`. "Last 3 months" runs from the day after the same date three months
/// ago through today; "this month" is the calendar month; "next" starts tomorrow.
pub fn relative_range(period: RelativePeriod, count: u32, unit: DateUnit) -> (String, String) {
    let n = count.max(1);
    let unit_sql = match unit {
        DateUnit::Days => "day",
        DateUnit::Weeks => "week",
        DateUnit::Months => "month",
        DateUnit::Years => "year",
    };
    let today = "current_date";
    let tomorrow = "CAST(current_date + INTERVAL 1 day AS DATE)";
    match period {
        RelativePeriod::Last => (
            format!("CAST({tomorrow} - INTERVAL {n} {unit_sql} AS DATE)"),
            tomorrow.to_string(),
        ),
        RelativePeriod::Next => (
            tomorrow.to_string(),
            format!("CAST({tomorrow} + INTERVAL {n} {unit_sql} AS DATE)"),
        ),
        RelativePeriod::This => {
            let start = format!("CAST(date_trunc('{unit_sql}', {today}) AS DATE)");
            let end = if unit == DateUnit::Days {
                tomorrow.to_string()
            } else {
                format!("CAST({start} + INTERVAL 1 {unit_sql} AS DATE)")
            };
            (start, end)
        }
    }
}

fn condition(e: &str, t: DataType, c: &Condition) -> Option<String> {
    let text = format!("lower(CAST({e} AS VARCHAR))");
    let lit = |v: &Option<String>| v.as_deref().map(|s| typed_literal(s, t));
    let low = |v: &Option<String>| v.as_deref().map(|s| format!("lower({})", string(s)));
    let is_text = t == DataType::String;
    Some(match c.op {
        FilterOp::IsBlank => format!("({e} IS NULL OR CAST({e} AS VARCHAR) = '')"),
        FilterOp::IsNotBlank => format!("({e} IS NOT NULL AND CAST({e} AS VARCHAR) <> '')"),
        FilterOp::Contains => format!("contains({text}, {})", low(&c.value)?),
        FilterOp::NotContains => {
            format!("NOT coalesce(contains({text}, {}), FALSE)", low(&c.value)?)
        }
        FilterOp::StartsWith => format!("starts_with({text}, {})", low(&c.value)?),
        FilterOp::EndsWith => format!("ends_with({text}, {})", low(&c.value)?),
        FilterOp::Equals if is_text => format!("{text} = {}", low(&c.value)?),
        FilterOp::NotEquals if is_text => format!("{text} IS DISTINCT FROM {}", low(&c.value)?),
        FilterOp::Between => format!("{e} BETWEEN {} AND {}", lit(&c.value)?, lit(&c.value2)?),
        op => {
            let sym = match op {
                FilterOp::Equals => "=",
                FilterOp::NotEquals => "IS DISTINCT FROM",
                FilterOp::Less => "<",
                FilterOp::LessOrEqual => "<=",
                FilterOp::Greater => ">",
                _ => ">=",
            };
            format!("{e} {sym} {}", lit(&c.value)?)
        }
    })
}

impl<'a> Compiler<'a> {
    fn fresh(&mut self, prefix: &str) -> String {
        self.counter += 1;
        format!("{prefix}{}", self.counter)
    }

    /// A column's value in its model type, over its table's alias.
    fn column_sql(&self, table_id: &str, column: &str) -> Result<(String, ValueType)> {
        let t = table(self.model, table_id)?;
        let c = t.column(column).ok_or_else(|| {
            CompileError::Field(format!(
                "a field refers to a missing column of '{}'",
                t.name
            ))
        })?;
        let source_column = match &c.kind {
            ColumnKind::Data { source_column } => source_column.clone(),
            // Calculated columns are materialised next to the loaded ones.
            ColumnKind::Calculated { .. } => crate::calc_column_name(&c.id),
        };
        let raw = format!("{}.{}", alias(self.model, table_id), ident(&source_column));
        let physical = self.catalog.physical_type(&t.source, &source_column);
        if physical.is_none() && matches!(c.kind, ColumnKind::Calculated { .. }) {
            return Err(CompileError::Field(format!(
                "the calculated column '{}'[{}] hasn't been computed yet",
                t.name, c.name
            )));
        }
        let sql = match (physical, crate::sqltype(c.data_type)) {
            (Some(p), Some(target)) if p != c.data_type => format!("TRY_CAST({raw} AS {target})"),
            _ => raw,
        };
        Ok((sql, ValueType::of(c.data_type)))
    }

    /// A relationship's column as it is compared with the one in `other`. An automatic
    /// date table has whole days, so a date and time matches on its day (Power BI's
    /// `joinOnDateBehavior: datePartOnly`, which only those tables have).
    fn join_key(&self, table_id: &str, column: &str, other: &str) -> Result<String> {
        let (sql, _) = self.column_sql(table_id, column)?;
        Ok(if self.timed_key(table_id, column, other) {
            format!("CAST({sql} AS DATE)")
        } else {
            sql
        })
    }

    /// Whether a column with times relates to an automatic date table.
    fn timed_key(&self, table_id: &str, column: &str, other: &str) -> bool {
        self.model.is_auto_date(other)
            && matches!(
                self.column_type(table_id, column),
                DataType::DateTime | DataType::DateTimeTz
            )
    }

    /// `column_sql` over `as_alias` instead of the table's usual alias.
    fn column_as(&self, table_id: &str, column: &str, as_alias: &str) -> Result<String> {
        let (sql, _) = self.column_sql(table_id, column)?;
        let prefix = format!("{}.", alias(self.model, table_id));
        Ok(sql.replacen(&prefix, &format!("{as_alias}."), 1))
    }

    /// Sort key for CONCATENATEX with no order expression: the column dictionary.
    ///
    /// A blank stored in a single column is data id 0, so it sorts first. Any other
    /// value sorts by the first physical row that holds it. A blank that exists only
    /// as the relationship's blank row is not in the dictionary and sorts last.
    fn storage_rank_sql(
        &self,
        table_id: &str,
        column: &Id,
        row: &RowBinding,
    ) -> Result<Option<String>> {
        let Some((_, frame)) = row.columns.iter().find(|(id, _)| id == column) else {
            return Ok(None);
        };
        let phys = self.column_as(table_id, column, "sord")?;
        let tab = table(self.model, table_id)?;
        Ok(Some(format!(
            "COALESCE((SELECT MIN(CASE WHEN {phys} IS NULL THEN -1 ELSE sord.rowid END) FROM {} AS sord WHERE {phys} IS NOT DISTINCT FROM f.{frame}), 9223372036854775807)",
            ident(&tab.source)
        )))
    }

    /// The table a column belongs to (ids are unique across tables).
    fn table_of(&self, column: &str) -> Option<Id> {
        self.model
            .tables
            .iter()
            .find(|t| t.column(column).is_some())
            .map(|t| t.id.clone())
    }

    fn column_type(&self, table_id: &str, column: &str) -> DataType {
        self.model
            .table(table_id)
            .and_then(|t| t.column(column))
            .map(|c| c.data_type)
            .unwrap_or(DataType::String)
    }

    /// SQL for a filter's condition over the aliases of the tables of a CTE.
    fn pred_sql(&mut self, f: &CFilter) -> Result<Option<String>> {
        Ok(match &f.pred {
            Pred::Cond(b) => Some(bool_of(&self.row(b, None)?)),
            Pred::Kind(col, kind) => {
                let (e, _) = self.column_sql(&f.table, col)?;
                predicate(&e, self.column_type(&f.table, col), kind)
            }
            Pred::Sql(col, template) => {
                let (e, _) = self.column_sql(&f.table, col)?;
                Some(template.replace('\u{7}', &e))
            }
            Pred::InSet { set, keys, .. } => {
                let mut conds = Vec::new();
                for (c, i) in f.pred.matched() {
                    conds.push(format!(
                        "s.v{i} IS NOT DISTINCT FROM {}",
                        self.set_column(f, c)?
                    ));
                }
                for k in keys {
                    conds.push(format!(
                        "s.{} IS NOT DISTINCT FROM {}",
                        k.name,
                        self.column_sql(&k.table, &k.column)?.0
                    ));
                }
                Some(format!(
                    "EXISTS (SELECT 1 FROM {} AS s WHERE {})",
                    self.ctes[*set].name,
                    conds.join(" AND ")
                ))
            }
        })
    }

    /// The tables a filter's columns are of.
    fn filter_tables(&self, f: &CFilter) -> Vec<Id> {
        let mut out: Vec<Id> = Vec::new();
        for c in &f.columns {
            let t = self.table_of(c).unwrap_or_else(|| f.table.clone());
            if !out.contains(&t) {
                out.push(t);
            }
        }
        out
    }

    /// What a filter is to the tables `reached`: itself, or the values its rows have in
    /// their columns when it has columns of others as well.
    fn reaching(&self, f: &CFilter, reached: impl Fn(&str) -> bool) -> Option<CFilter> {
        let tables = self.filter_tables(f);
        let there = tables.iter().filter(|t| reached(t)).count();
        if there == 0 {
            return None;
        }
        let mut f = f.clone();
        if there < tables.len() {
            let here = |c: &Id| self.table_of(c).is_some_and(|t| reached(&t));
            f.columns.retain(here);
            if let Pred::InSet { columns, .. } = &mut f.pred {
                columns.retain(|(c, _)| here(c));
            }
        }
        Some(f)
    }

    /// What a filter of whole rows is to the tables `reached` when their own columns don't
    /// get there: the keys of the tables they look up, together, as a value set.
    fn looked_up(
        &mut self,
        f: &CFilter,
        reached: impl Fn(&str) -> bool,
    ) -> Result<Option<CFilter>> {
        let Some(l) = &f.lookups else {
            return Ok(None);
        };
        let to: Vec<(Id, Id, Id)> = (l.to.iter())
            .filter(|(from, t, _)| !reached(from) && reached(t))
            .cloned()
            .collect();
        if to.is_empty() {
            return Ok(None);
        }
        self.lookup_set(f, &to).map(Some)
    }

    /// The keys that whole rows have in the tables they look up, blank where a table lacks
    /// the row's key.
    fn lookup_set(&mut self, f: &CFilter, to: &[(Id, Id, Id)]) -> Result<CFilter> {
        let rows = self.condition_set(f)?;
        let (Pred::InSet { set, keys, gap, .. }, Some(l)) = (&rows.pred, &rows.lookups) else {
            unreachable!("condition_set gives a value set");
        };
        let mut from = format!("{} AS s", self.ctes[*set].name);
        let mut select: Vec<String> = keys
            .iter()
            .map(|k| format!("s.{0} AS {0}", k.name))
            .collect();
        for (n, (start, one_table, key)) in to.iter().enumerate() {
            let reach = Reach::expanded(self.model, start, &l.use_rels);
            let mut at = String::new();
            for (h, hop) in reach.path(one_table).iter().enumerate() {
                let own = self.join_key(&hop.from, &hop.from_column, &hop.to)?;
                let own = if h == 0 {
                    let i = (l.columns.iter())
                        .find(|(c, _)| *c == hop.from_column)
                        .map(|(_, i)| *i)
                        .ok_or_else(|| CompileError::Field("missing relationship column".into()))?;
                    own.replace(
                        &self.column_sql(&hop.from, &hop.from_column)?.0,
                        &format!("s.v{i}"),
                    )
                } else {
                    self.over(&own, &hop.from, &at)
                };
                at = format!("l{n}_{h}");
                let one = self.join_key(&hop.to, &hop.to_column, &hop.from)?;
                from.push_str(&format!(
                    " LEFT JOIN {} AS {at} ON {} = {own}",
                    ident(&table(self.model, &hop.to)?.source),
                    self.over(&one, &hop.to, &at),
                ));
            }
            select.push(format!("{} AS v{n}", self.column_as(one_table, key, &at)?));
        }
        let columns: Vec<Id> = to.iter().map(|(.., key)| key.clone()).collect();
        let (keys, gap) = (keys.clone(), *gap);
        let sql = format!("SELECT DISTINCT {} FROM {from}", select.join(", "));
        let set = self.add_cte(sql, Vec::new());
        Ok(CFilter {
            table: to[0].1.clone(),
            columns: columns.clone(),
            pred: Pred::InSet {
                set,
                columns: columns.iter().cloned().zip(0..).collect(),
                identity: columns,
                keys,
                gap,
            },
            query: false,
            read_in: None,
            lookups: None,
        })
    }

    /// The tables that the whole rows of `t` look up.
    fn lookups_of(&self, t: &TableExpr, use_rels: &[Id]) -> Option<Lookups> {
        let mut to = Vec::new();
        for from in t.whole_tables() {
            let reach = Reach::expanded(self.model, from, use_rels);
            for other in self.model.tables.iter().filter(|x| x.id != *from) {
                if let Some(last) = reach.path(&other.id).last() {
                    to.push((from.clone(), other.id.clone(), last.to_column.clone()));
                }
            }
        }
        (!to.is_empty()).then(|| Lookups {
            to,
            columns: Vec::new(),
            use_rels: use_rels.to_vec(),
        })
    }

    /// SQL over the alias `at` instead of a table's usual one.
    fn over(&self, sql: &str, table: &str, at: &str) -> String {
        sql.replacen(
            &format!("{}.", alias(self.model, table)),
            &format!("{at}."),
            1,
        )
    }

    /// The SQL of a column of a value set, whichever table it is of.
    fn set_column(&self, f: &CFilter, column: &Id) -> Result<String> {
        let t = self.table_of(column).unwrap_or_else(|| f.table.clone());
        Ok(self.column_sql(&t, column)?.0)
    }

    /// Tables a filter's condition needs joined (its table, and RELATED lookups). The keys
    /// a value set was made for come with the set, not from their tables.
    fn pred_tables(&self, f: &CFilter) -> Vec<Id> {
        let mut out = self.filter_tables(f);
        if let Pred::Cond(b) = &f.pred {
            let mut rel = Vec::new();
            related_refs(b, &mut rel);
            out.extend(rel.into_iter().map(|(t, _)| t));
        }
        out
    }

    /// A table's rows a role sees, as a FROM item under the table's alias.
    fn seen(&mut self, id: &str) -> Result<String> {
        let (_, preds, from, _) = self.scope(id, &Ctx::default(), &[], false)?;
        let name = alias(self.model, id);
        let source = ident(&table(self.model, id)?.source);
        Ok(if preds.is_empty() {
            format!("{source} AS {name}")
        } else {
            format!(
                "(SELECT * FROM {source} AS seen WHERE seen.rowid IN (SELECT {name}.rowid FROM {from} WHERE {})) AS {name}",
                preds.join(" AND ")
            )
        })
    }

    /// `source AS alias` for `base`, left-joined to every table in `needed` along its path.
    fn joins(&mut self, reach: &Reach, base: &str, needed: &[Id]) -> Result<(String, bool)> {
        let model = self.model;
        let src = |id: &str| -> Result<String> {
            Ok(format!(
                "{} AS {}",
                ident(&table(model, id)?.source),
                alias(model, id)
            ))
        };
        let mut joined: Vec<Id> = vec![base.to_string()];
        let mut sql = src(base)?;
        let mut expands = false;
        let secured = Reach::secured(model, base);
        for t in needed {
            if reach.is_ambiguous(t) {
                return Err(CompileError::Ambiguous {
                    from: table(model, base)?.name.clone(),
                    to: table(model, t)?.name.clone(),
                });
            }
            for hop in reach.path(t) {
                if joined.contains(&hop.to) {
                    continue;
                }
                // Role filters on the tables of the single direction go in WHERE. Beyond
                // those, a hidden row must not be the one that matches.
                let joined_to = if self.security.is_empty() || secured.reaches(base, &hop.to) {
                    src(&hop.to)?
                } else {
                    self.seen(&hop.to)?
                };
                let col = |tid: &str, cid: &str, other: &str| self.join_key(tid, cid, other);
                sql.push_str(&format!(
                    " {}JOIN {} ON {} = {}",
                    if hop.limited { "" } else { "LEFT " },
                    joined_to,
                    col(&hop.from, &hop.from_column, &hop.to)?,
                    col(&hop.to, &hop.to_column, &hop.from)?
                ));
                joined.push(hop.to.clone());
                expands |= hop.expands;
            }
        }
        Ok((sql, expands))
    }

    /// SQL that is true when another table refers to keys `t` lacks: `t` then has a blank
    /// member (DAX's blank row).
    fn blank_exists(&mut self, t: &str) -> Result<Option<String>> {
        let mut exists = Vec::new();
        let rels: Vec<(Id, Id, Id)> = self
            .model
            .relationships
            .iter()
            .filter(|r| r.active)
            .flat_map(to_one)
            .filter(|x| x.one == t)
            .map(|x| (x.many.clone(), x.many_column.clone(), x.one_column.clone()))
            .collect();
        for (from_table, from_column, to_column) in rels {
            let fk = self.join_key(&from_table, &from_column, t)?;
            let (pk, _) = self.column_sql(t, &to_column)?;
            let inner = format!(
                "SELECT 1 FROM {} AS {} WHERE {pk} = {fk}",
                ident(&table(self.model, t)?.source),
                alias(self.model, t),
            );
            if self.security.is_empty() {
                exists.push(format!(
                    "EXISTS (SELECT 1 FROM {} AS {} WHERE {fk} IS NOT NULL AND NOT EXISTS ({inner}))",
                    ident(&table(self.model, &from_table)?.source),
                    alias(self.model, &from_table),
                ));
            } else {
                // Only rows the role sees (a missing related row fails its filters).
                let (_, preds, from, _) = self.scope(&from_table, &Ctx::default(), &[], false)?;
                let mut wh = vec![format!("{fk} IS NOT NULL"), format!("NOT EXISTS ({inner})")];
                wh.extend(preds);
                exists.push(format!(
                    "EXISTS (SELECT 1 FROM {from} WHERE {})",
                    wh.join(" AND ")
                ));
            }
        }
        Ok((!exists.is_empty()).then(|| format!("({})", exists.join(" OR "))))
    }

    /// A FROM clause whose base table contributes only its blank member (an all-null row).
    fn blank_from(&self, from: &str, base: &str) -> Result<String> {
        let t = table(self.model, base)?;
        let head = format!("{} AS {}", ident(&t.source), alias(self.model, base));
        Ok(from.replacen(
            &head,
            &format!("(SELECT 1) AS one LEFT JOIN {head} ON FALSE"),
            1,
        ))
    }

    /// `SELECT DISTINCT cols FROM from WHERE preds`, plus the blank member's row when the
    /// table has one and it passes `preds`.
    fn distinct_with_blank(
        &mut self,
        cols: &str,
        base: &str,
        from: &str,
        preds: &[String],
    ) -> Result<String> {
        let wh = if preds.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", preds.join(" AND "))
        };
        let mut sql = format!("SELECT DISTINCT {cols} FROM {from}{wh}");
        if let Some(exists) = self.blank_exists(base)? {
            let mut p = preds.to_vec();
            p.push(exists);
            sql.push_str(&format!(
                " UNION SELECT DISTINCT {cols} FROM {} WHERE {}",
                self.blank_from(from, base)?,
                p.join(" AND ")
            ));
        }
        Ok(sql)
    }

    /// The grouping keys and filters of `ctx` that reach `base`, and its FROM clause.
    /// The grouping keys (with their SQL) and filters of `ctx` that reach `base`, and
    /// its FROM clause. Value sets computed per key are joined, and supply those keys.
    fn scope(
        &mut self,
        base: &str,
        ctx: &Ctx,
        extra_tables: &[Id],
        apply_ctx: bool,
    ) -> Result<Scope> {
        let reach = Reach::with(self.model, base, &ctx.use_rels);
        // Only a table with one row for each row of this one can be looked up.
        let own = Reach::expanded(self.model, base, &ctx.use_rels);
        if let Some(t) = extra_tables.iter().find(|t| !own.reaches(base, t)) {
            return Err(CompileError::Field(format!(
                "'{}' has no many-to-one relationship to '{}'",
                table(self.model, base)?.name,
                table(self.model, t)?.name
            )));
        }
        let keys: Vec<Key> = if apply_ctx {
            ctx.keys
                .iter()
                .filter(|k| reach.reaches(base, &k.table))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let mut filters: Vec<CFilter> = Vec::new();
        if apply_ctx {
            for f in &ctx.filters {
                let own = self.reaching(f, |t| reach.reaches(base, t));
                filters.extend(own);
                filters.extend(self.looked_up(f, |t| reach.reaches(base, t))?);
            }
        }
        let mut needed: Vec<Id> = keys.iter().map(|k| k.table.clone()).collect();
        for f in &filters {
            needed.extend(self.pred_tables(f));
        }
        needed.extend(extra_tables.iter().cloned());
        // Row-level security on this table and the tables it reaches, whatever the context.
        let secured = Reach::secured(self.model, base);
        let security: Vec<(Id, Bound)> = self
            .security
            .iter()
            .filter(|(t, _)| secured.reaches(base, t))
            .cloned()
            .collect();
        for (t, b) in &security {
            needed.push(t.clone());
            let mut rel = Vec::new();
            related_refs(b, &mut rel);
            needed.extend(rel.into_iter().map(|(t, _)| t));
        }
        for t in &needed {
            if t != base && !reach.reaches(base, t) {
                return Err(CompileError::Field(format!(
                    "'{}' isn't related to '{}'",
                    table(self.model, t)?.name,
                    table(self.model, base)?.name
                )));
            }
        }
        let (mut from, expands) = self.joins(&reach, base, &needed)?;
        let mut out_keys: Vec<(Key, String)> = keys
            .iter()
            .map(|k| Ok((k.clone(), self.column_sql(&k.table, &k.column)?.0)))
            .collect::<Result<_>>()?;
        let mut preds = Vec::new();
        for (_, b) in &security {
            preds.push(format!("coalesce({}, FALSE)", bool_of(&self.row(b, None)?)));
        }
        for f in &filters {
            if let Pred::InSet {
                set,
                columns,
                identity,
                keys: set_keys,
                ..
            } = &f.pred
                && !set_keys.is_empty()
            {
                // Joined: each row counts for every key whose set holds its values.
                let s = self.fresh("vs");
                let mut on = Vec::new();
                let matched = f.pred.matched();
                for (c, i) in &matched {
                    on.push(format!(
                        "{s}.v{i} IS NOT DISTINCT FROM {}",
                        self.set_column(f, c)?
                    ));
                }
                for k in set_keys {
                    match out_keys.iter().find(|(x, _)| x.name == k.name) {
                        Some((_, e)) => on.push(format!("{s}.{} IS NOT DISTINCT FROM {e}", k.name)),
                        None => out_keys.push((k.clone(), format!("{s}.{}", k.name))),
                    }
                }
                // Without the columns that told its rows apart, several may be alike.
                let whole = identity.iter().all(|x| columns.iter().any(|(c, _)| c == x));
                let rows = if whole {
                    self.ctes[*set].name.clone()
                } else {
                    let cols: Vec<String> = matched
                        .iter()
                        .map(|(_, i)| format!("v{i}"))
                        .chain(set_keys.iter().map(|k| k.name.clone()))
                        .collect();
                    format!(
                        "(SELECT DISTINCT {} FROM {})",
                        cols.join(", "),
                        self.ctes[*set].name
                    )
                };
                from.push_str(&format!(" JOIN {rows} AS {s} ON {}", on.join(" AND ")));
                continue;
            }
            if let Some(p) = self.pred_sql(f)? {
                preds.push(p);
            }
        }
        Ok((out_keys, preds, from, expands))
    }

    fn add_cte(&mut self, sql: String, keys: Vec<String>) -> usize {
        if let Some(i) = self
            .ctes
            .iter()
            .position(|c| c.sql == sql && c.keys == keys)
        {
            return i;
        }
        let name = format!("c{}", self.ctes.len());
        self.ctes.push(CteDef { name, sql, keys });
        self.ctes.len() - 1
    }

    /// An aggregate of a row expression over a table's rows, as a CTE value.
    fn simple_aggregate(
        &mut self,
        func: AggFunc,
        source: &TableExpr,
        arg: Option<&Bound>,
        ctx: &Ctx,
    ) -> Result<Scalar> {
        // Unwrap the source: FILTERs with row conditions, VALUES/ALL with columns.
        let mut conds: Vec<&Bound> = Vec::new();
        let mut cur = source;
        while let TableExpr::Filter { source, condition } = cur {
            conds.push(condition);
            cur = source;
        }
        let selected = unselect(self.model, cur, ctx);
        let (cur, ctx) = match &selected {
            Some((t, c)) => (t, c),
            None => (cur, ctx),
        };
        let (base, distinct, apply_ctx) = match cur {
            TableExpr::Table(t) => (t.clone(), None, true),
            TableExpr::Values { table, columns } => (
                table.clone(),
                Some(whole_table_columns(self.model, table, columns)),
                true,
            ),
            TableExpr::All { table, columns } => (
                table.clone(),
                if columns.is_empty() {
                    None
                } else {
                    Some(columns.clone())
                },
                false,
            ),
            TableExpr::List(_) => {
                return Err(CompileError::Unsupported(
                    "iterating a list of values".into(),
                ));
            }
            TableExpr::Dates { .. } => {
                return Err(CompileError::Unsupported(
                    "iterating a time-intelligence table (use it as a CALCULATE filter)".into(),
                ));
            }
            _ => unreachable!(
                "filters and ALLSELECTED were unwrapped; other tables take the frame path"
            ),
        };
        let mut related: Vec<(Id, Id)> = Vec::new();
        if let Some(a) = arg {
            related_refs(a, &mut related);
        }
        for c in &conds {
            related_refs(c, &mut related);
        }
        let extra: Vec<Id> = related.iter().map(|(t, _)| t.clone()).collect();
        let (keys, mut preds, from, expands) = self.scope(&base, ctx, &extra, apply_ctx)?;
        for c in &conds {
            preds.push(bool_of(&self.row(c, None)?));
        }
        let key_exprs: Vec<(String, String)> = keys
            .iter()
            .map(|(k, e)| (e.clone(), k.name.clone()))
            .collect();
        let wh = if preds.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", preds.join(" AND "))
        };
        let key_names: Vec<String> = keys.iter().map(|(k, _)| k.name.clone()).collect();
        let sql = match distinct {
            // Joins that can repeat the base rows: each base row counts once per key.
            None if expands => {
                let mut inner: Vec<String> = key_exprs
                    .iter()
                    .map(|(e, n)| format!("{e} AS {n}"))
                    .collect();
                inner.push(format!("{}.rowid AS rid", alias(self.model, &base)));
                let row = match arg {
                    Some(a) => {
                        let (x, ty) = self.row(a, None)?;
                        inner.push(format!("{x} AS a"));
                        Some(("a".to_string(), ty))
                    }
                    None => None,
                };
                let (agg, _) = agg_sql(func, row);
                let mut sql = format!(
                    "SELECT {}{agg} AS v FROM (SELECT DISTINCT {} FROM {from}{wh}) AS t",
                    key_names
                        .iter()
                        .map(|n| format!("{n}, "))
                        .collect::<String>(),
                    inner.join(", ")
                );
                if !keys.is_empty() {
                    sql.push_str(&format!(" GROUP BY {}", key_names.join(", ")));
                }
                sql
            }
            None => {
                let row = match arg {
                    Some(a) => Some(self.row(a, None)?),
                    None => None,
                };
                let (agg, _) = agg_sql(func, row);
                let mut select: Vec<String> = key_exprs
                    .iter()
                    .map(|(e, n)| format!("{e} AS {n}"))
                    .collect();
                select.push(format!("{agg} AS v"));
                let mut sql = format!("SELECT {} FROM {from}{wh}", select.join(", "));
                if !keys.is_empty() {
                    sql.push_str(&format!(
                        " GROUP BY {}",
                        (1..=keys.len())
                            .map(|i| i.to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                sql
            }
            Some(cols) => {
                // Distinct rows of some columns, then the aggregate over them.
                let mut inner: Vec<String> = key_exprs
                    .iter()
                    .map(|(e, n)| format!("{e} AS {n}"))
                    .collect();
                let mut names = Vec::new();
                for (i, c) in cols.iter().enumerate() {
                    inner.push(format!("{} AS d{i}", self.column_sql(&base, c)?.0));
                    names.push((c.clone(), format!("d{i}")));
                }
                let row = match arg {
                    Some(a) => Some(self.row(a, Some(&names))?),
                    None => None,
                };
                let (agg, _) = agg_sql(func, row);
                let rows = self.distinct_with_blank(&inner.join(", "), &base, &from, &preds)?;
                let mut sql = format!(
                    "SELECT {}{agg} AS v FROM ({rows}) AS t",
                    key_names
                        .iter()
                        .map(|n| format!("{n}, "))
                        .collect::<String>(),
                );
                if !keys.is_empty() {
                    sql.push_str(&format!(" GROUP BY {}", key_names.join(", ")));
                }
                sql
            }
        };
        let i = self.add_cte(sql, key_names);
        let ty = match (func, arg) {
            (AggFunc::Min | AggFunc::Max, Some(a)) => self.row(a, None)?.1,
            _ => ValueType::Number,
        };
        Ok(Scalar {
            sql: format!("\u{1}{i}\u{1}"),
            ty,
        })
    }

    /// A row expression over table aliases (`names`: columns renamed in a subquery).
    fn row(&mut self, b: &Bound, names: Option<&[(Id, String)]>) -> Result<(String, ValueType)> {
        Ok(match b {
            Bound::Number(n) => (number(*n), ValueType::Number),
            Bound::Whole(n) => (format!("CAST({n} AS BIGINT)"), ValueType::Integer),
            Bound::Text(s) => (string(s), ValueType::Text),
            Bound::Bool(v) => (v.to_string().to_uppercase(), ValueType::Bool),
            Bound::Blank => ("NULL".into(), ValueType::Number),
            Bound::Column { table, column } | Bound::Related { table, column } => {
                if let Some(n) = names.and_then(|ns| ns.iter().find(|(c, _)| c == column)) {
                    (n.1.clone(), ValueType::of(self.column_type(table, column)))
                } else {
                    self.column_sql(table, column)?
                }
            }
            Bound::Call { func, args } => {
                let args = args
                    .iter()
                    .map(|a| self.row(a, names))
                    .collect::<Result<Vec<_>>>()?;
                call_sql(func, &args)?
            }
            Bound::Switch {
                value,
                cases,
                default,
            } => {
                let v = self.row(value, names)?;
                let mut parts = Vec::new();
                let mut thens = Vec::new();
                for (w, t) in cases {
                    parts.push(eq_sql(&v, &self.row(w, names)?));
                    thens.push(self.row(t, names)?);
                }
                if let Some(d) = default {
                    thens.push(self.row(d, names)?);
                }
                let (t, ty) = unify(&thens);
                let mut sql = String::from("(CASE");
                for (p, x) in parts.iter().zip(&t) {
                    sql.push_str(&format!(" WHEN {p} THEN {x}"));
                }
                if default.is_some() {
                    sql.push_str(&format!(" ELSE {}", t.last().unwrap()));
                }
                sql.push_str(" END)");
                (sql, ty)
            }
            Bound::In { value, list } => {
                let v = self.row(value, names)?;
                let mut parts = Vec::new();
                for item in list {
                    parts.push(eq_sql(&v, &self.row(item, names)?));
                }
                (format!("({})", parts.join(" OR ")), ValueType::Bool)
            }
            Bound::Unary { op, expr } => unary_sql(*op, &self.row(expr, names)?),
            Bound::Binary { op, left, right } => {
                binary_sql(*op, &self.row(left, names)?, &self.row(right, names)?)
            }
            _ => {
                return Err(CompileError::Unsupported(
                    "this expression in a row context".into(),
                ));
            }
        })
    }

    /// Per table, the distinct visible tuples of the visual's grouping columns on it
    /// (with the blank member): (table, CTE name, key names).
    fn key_domains(&mut self) -> Result<Vec<(Id, String, Vec<String>)>> {
        if !self.dks.is_empty() || self.top_keys.is_empty() {
            return Ok(self.dks.clone());
        }
        let ctx = Ctx {
            expanded: Vec::new(),
            keys: Vec::new(),
            filters: self.top_filters.clone(),
            use_rels: Vec::new(),
        };
        let mut tables: Vec<Id> = Vec::new();
        for k in &self.top_keys {
            if !tables.contains(&k.table) {
                tables.push(k.table.clone());
            }
        }
        for (i, t) in tables.iter().enumerate() {
            let (_, preds, from, _) = self.scope(t, &ctx, std::slice::from_ref(t), true)?;
            let keys: Vec<Key> = self
                .top_keys
                .iter()
                .filter(|k| &k.table == t)
                .cloned()
                .collect();
            let cols = keys
                .iter()
                .map(|k| {
                    Ok(format!(
                        "{} AS {}",
                        self.column_sql(&k.table, &k.column)?.0,
                        k.name
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            let sql = self.distinct_with_blank(&cols.join(", "), t, &from, &preds)?;
            let name = format!("dk{i}");
            self.ctes.push(CteDef {
                name: name.clone(),
                sql,
                keys: Vec::new(),
            });
            self.dks
                .push((t.clone(), name, keys.into_iter().map(|k| k.name).collect()));
        }
        Ok(self.dks.clone())
    }

    /// The domain of the visual's keys: the key domains of every table, cross joined.
    fn domain(&mut self) -> Result<String> {
        if let Some(d) = &self.dom {
            return Ok(d.clone());
        }
        let dks = self.key_domains()?;
        let sql = if dks.is_empty() {
            "SELECT 1 AS one".to_string()
        } else {
            format!(
                "SELECT * FROM {}",
                dks.iter()
                    .map(|(_, n, _)| n.clone())
                    .collect::<Vec<_>>()
                    .join(" CROSS JOIN ")
            )
        };
        let name = "dom".to_string();
        self.ctes.push(CteDef {
            name: name.clone(),
            sql,
            keys: Vec::new(),
        });
        self.dom = Some(name.clone());
        Ok(name)
    }

    /// The scalar SQL for a frame: `\u{1}n\u{1}` → `cN.v`, joining those CTEs.
    fn render(&self, s: &Scalar, frame_rel: &str) -> (String, String) {
        let mut sql = String::new();
        let mut used: BTreeSet<usize> = BTreeSet::new();
        let mut parts = s.sql.split('\u{1}');
        if let Some(first) = parts.next() {
            sql.push_str(first);
        }
        while let (Some(idx), Some(rest)) = (parts.next(), parts.next()) {
            let i: usize = idx.parse().unwrap_or(0);
            used.insert(i);
            sql.push_str(&format!("{}.v", self.ctes[i].name));
            sql.push_str(rest);
        }
        let mut from = format!("{frame_rel} AS f");
        for i in used {
            let c = &self.ctes[i];
            if c.keys.is_empty() {
                from.push_str(&format!(" CROSS JOIN {}", c.name));
            } else {
                let on: Vec<String> = c
                    .keys
                    .iter()
                    .map(|k| format!("f.{k} IS NOT DISTINCT FROM {}.{k}", c.name))
                    .collect();
                from.push_str(&format!(" LEFT JOIN {} ON {}", c.name, on.join(" AND ")));
            }
        }
        (sql, from)
    }

    /// Applies CALCULATE's changes to a context.
    fn calculate_ctx(
        &mut self,
        ctx: &Ctx,
        filters: &[FilterArg],
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<Ctx> {
        // Filter arguments see the context before transition; the result starts after it.
        let outer = ctx.clone();
        let mut c = self.transition(ctx, rows)?;
        // New filters, evaluated in the outer context.
        let mut added: Vec<(CFilter, bool)> = Vec::new();
        // Time intelligence on a date table (marked, or joined on the date column)
        // replaces the filters on all of the table's columns, as in DAX.
        let mut date_tables: Vec<Id> = Vec::new();
        for fa in filters {
            let (inner, keep) = match fa {
                FilterArg::Keep(i) => (&**i, true),
                other => (other, false),
            };
            match inner {
                FilterArg::RemoveFilters { table, columns } => {
                    self.remove(&mut c, table, columns, None)?
                }
                FilterArg::AllExcept { table, keep } => {
                    self.remove(&mut c, table, &[], Some(keep))?
                }
                FilterArg::RemoveGrouping { table, columns } => {
                    let grouped =
                        |t: &Id, x: &Id| t == table && (columns.is_empty() || columns.contains(x));
                    c.keys.retain(|k| !grouped(&k.table, &k.column));
                    c.expanded.retain(|(t, x)| !grouped(t, x));
                }
                FilterArg::UseRelationship(r) => c.use_rels.push(r.clone()),
                FilterArg::RemoveAll => {
                    c.keys.clear();
                    c.filters.clear();
                    c.expanded.clear();
                }
                FilterArg::Table(t) => {
                    let before = added.len();
                    self.table_filter(t, keep, &outer, frame, rows, &mut added)?;
                    // A filter on a date table's date column replaces all its filters.
                    for (f, _) in &added[before..] {
                        for t in self.filter_tables(f) {
                            if !keep && crate::replaces_date_table(self.model, &t, &f.columns) {
                                date_tables.push(t);
                            }
                        }
                    }
                }
                FilterArg::Keep(_) => {
                    return Err(CompileError::Unsupported(
                        "KEEPFILTERS inside KEEPFILTERS".into(),
                    ));
                }
            }
        }
        self.take_off(&mut c, |t, _| date_tables.contains(t))?;
        // Filter arguments replace the filters already there, and are ANDed together. Whole
        // rows of a table replace those on the tables they look up too.
        let looked_up: Vec<Id> = (added.iter())
            .flat_map(|(f, _)| f.lookups.iter().flat_map(|l| &l.to))
            .map(|(_, t, _)| t.clone())
            .collect();
        for (f, keep) in &added {
            if !keep {
                let to = f.lookups.as_ref().map(|l| l.to.as_slice()).unwrap_or(&[]);
                self.take_off(&mut c, |t, x| {
                    f.columns.contains(x) || to.iter().any(|(_, one, _)| one == t)
                })?;
            }
        }
        c.filters.extend(added.into_iter().map(|(f, _)| f));
        for t in &looked_up {
            c.expand(self.model, t);
        }
        self.settle(&mut c)?;
        Ok(c)
    }

    /// The values of some columns visible in a context (VALUES), as a value set
    /// filter: one row per visible tuple and per key of the context the table reaches.
    fn value_set(&mut self, table_id: &str, columns: &[Id], outer: &Ctx) -> Result<CFilter> {
        self.rows_set(table_id, columns, outer, &[], None, true)
    }

    /// `value_set` of the rows that satisfy a row condition, which may look up columns of
    /// the tables in `extra`.
    fn rows_set(
        &mut self,
        table_id: &str,
        columns: &[Id],
        outer: &Ctx,
        extra: &[Id],
        condition: Option<&Bound>,
        blank: bool,
    ) -> Result<CFilter> {
        let (keys, mut preds, from, _) = self.scope(table_id, outer, extra, true)?;
        if let Some(b) = condition {
            preds.push(bool_of(&self.row(b, None)?));
        }
        let mut select = Vec::new();
        for (k, e) in &keys {
            select.push(format!("{e} AS {}", k.name));
        }
        let keys: Vec<Key> = keys.into_iter().map(|(k, _)| k).collect();
        for (i, c) in columns.iter().enumerate() {
            select.push(format!("{} AS v{i}", self.column_sql(table_id, c)?.0));
        }
        let sql = if blank {
            self.distinct_with_blank(&select.join(", "), table_id, &from, &preds)?
        } else {
            format!(
                "SELECT DISTINCT {} FROM {from} WHERE {}",
                select.join(", "),
                if preds.is_empty() {
                    "TRUE".to_string()
                } else {
                    preds.join(" AND ")
                }
            )
        };
        let set = self.add_cte(sql, Vec::new());
        Ok(CFilter {
            table: table_id.to_string(),
            columns: columns.to_vec(),
            pred: Pred::InSet {
                set,
                columns: columns.iter().cloned().zip(0..).collect(),
                identity: columns.to_vec(),
                keys,
                gap: None,
            },
            query: false,
            read_in: None,
            lookups: None,
        })
    }

    /// The dates a time-intelligence function returns, as a value set: computed from
    /// the dates visible under each key of the outer context, and kept to the dates
    /// the column has.
    fn date_set(
        &mut self,
        table_id: &str,
        column: &str,
        op: &DateOp,
        outer: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<CFilter> {
        let (mut keys, preds, from, _) =
            self.scope(table_id, outer, &[table_id.to_string()], true)?;
        let col = format!("CAST({} AS DATE)", self.column_sql(table_id, column)?.0);
        // Ends given as expressions (`EOMONTH ( MAX ( … ), -1 )`, `TODAY ()`) are values
        // of the outer frame: then the first and last visible dates are too, and the set
        // is keyed by the frame's keys.
        let exprs: Vec<&Bound> = match op {
            DateOp::InPeriod(a, ..) => vec![a],
            DateOp::Between(a, b) => vec![a, b],
            _ => Vec::new(),
        }
        .into_iter()
        .filter_map(|a| match a {
            Anchor::Expr(e) => Some(&**e),
            _ => None,
        })
        .collect();
        let per_frame = if exprs.is_empty() {
            None
        } else {
            let date_of = |f: AggFunc| Bound::Aggregate {
                func: f,
                source: TableExpr::Table(table_id.to_string()),
                arg: Some(Box::new(Bound::Column {
                    table: table_id.to_string(),
                    column: column.to_string(),
                })),
                param: None,
            };
            let mut parts = vec![
                self.scalar(&date_of(AggFunc::Min), outer, frame, rows)?,
                self.scalar(&date_of(AggFunc::Max), outer, frame, rows)?,
            ];
            for e in &exprs {
                parts.push(self.scalar(e, outer, frame, rows)?);
            }
            let rel = if frame.rel == "k" {
                self.domain()?
            } else {
                frame.rel.clone()
            };
            let all = Scalar {
                sql: parts.iter().map(|p| p.sql.clone()).collect(),
                ty: ValueType::Date,
            };
            let (_, from) = self.render(&all, &rel);
            let mut select: Vec<String> = frame
                .keys
                .iter()
                .map(|k| format!("f.{0} AS {0}", k.name))
                .collect();
            for (i, p) in parts.iter().enumerate() {
                let (v, _) = self.render(p, &rel);
                let name = match i {
                    0 => "lo".to_string(),
                    1 => "hi".to_string(),
                    _ => format!("a{}", i - 2),
                };
                select.push(format!("{} AS {name}", date_sql(&(v, p.ty))));
            }
            keys = frame
                .keys
                .iter()
                .map(|k| (k.clone(), String::new()))
                .collect();
            Some(format!("(SELECT {} FROM {from})", select.join(", ")))
        };
        let names: Vec<String> = keys.iter().map(|(k, _)| k.name.clone()).collect();
        let mut select: Vec<String> = keys
            .iter()
            .map(|(k, e)| format!("{e} AS {}", k.name))
            .collect();
        select.push(format!("{col} AS v"));
        let mut wh = preds;
        wh.push(format!("{col} IS NOT NULL"));
        let visible = format!(
            "SELECT DISTINCT {} FROM {from} WHERE {}",
            select.join(", "),
            wh.join(" AND ")
        );
        let (_, _, all_from, _) = self.scope(table_id, &Ctx::default(), &[], false)?;
        let all = format!("SELECT DISTINCT {col} AS d FROM {all_from} WHERE {col} IS NOT NULL");
        let by = |p: &str| {
            names
                .iter()
                .map(|k| format!("{p}.{k}, "))
                .collect::<String>()
        };
        let iv = |n: i32, p: Period| match p {
            Period::Day => format!("to_days({n})"),
            Period::Month => format!("to_months({n})"),
            Period::Quarter => format!("to_months({})", 3 * n),
            Period::Year => format!("to_years({n})"),
        };
        let date = |e: String| format!("CAST({e} AS DATE)");
        let trunc = |p: Period, e: &str| date(format!("date_trunc('{}', {e})", p.sql()));
        // DATESINPERIOD and DATESBETWEEN dates: the first or last visible date, a DATE,
        // or `open` for no bound.
        let mut next_expr = 0;
        let mut anchor = |a: &Anchor, open: &str| -> Result<String> {
            Ok(match a {
                Anchor::First => "s.lo".into(),
                Anchor::Last => "s.hi".into(),
                Anchor::Date(y, m, d) => {
                    let n = |x: i32| (x.to_string(), ValueType::Number);
                    call_sql(&ScalarFunc::Date, &[n(*y), n(*m), n(*d)])?.0
                }
                Anchor::Open => open.into(),
                // A blank end of DATESBETWEEN is open, as BLANK () is.
                Anchor::Expr(_) => {
                    next_expr += 1;
                    format!("coalesce(s.a{}, {open})", next_expr - 1)
                }
            })
        };
        // The first and last visible date per key, and how many there are.
        let group_by = if names.is_empty() {
            String::new()
        } else {
            format!(
                " GROUP BY {}",
                names
                    .iter()
                    .map(|k| format!("b.{k}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let span = per_frame.unwrap_or_else(|| {
            format!(
                "(SELECT {}min(v) AS lo, max(v) AS hi, count(*) AS n FROM ({visible}) AS b{group_by})",
                by("b"),
            )
        });
        let between = |lo: String, hi: String| {
            format!(
                "SELECT DISTINCT {}a.d AS v0 FROM {span} AS s JOIN ({all}) AS a ON a.d BETWEEN {lo} AND {hi}",
                by("s")
            )
        };
        // A selection with gaps (dates of the column missing between the first and
        // the last visible date) is not a shift Power BI will compute. The set stays
        // empty; the gap rows are recorded so the expression that uses the set can
        // error. The error is not raised here: this set is built for every branch.
        let mut gap_sql = None;
        let sql = match op.clone() {
            // The visible range moves: its first date by `n` units (the day clamped to
            // the target month), its last too, or to the target month's last day when
            // the range ends on a month's last day and has more than one date.
            DateOp::Shift(n, p) => {
                let lo = date(format!("s.lo + {}", iv(n, p)));
                let moved = date(format!("s.hi + {}", iv(n, p)));
                let hi = if p == Period::Day {
                    moved
                } else {
                    format!(
                        "(CASE WHEN s.lo < s.hi AND s.hi = last_day(s.hi) THEN last_day({moved}) ELSE {moved} END)"
                    )
                };
                let contiguous = format!(
                    "(SELECT count(*) FROM ({all}) AS x WHERE x.d BETWEEN s.lo AND s.hi) = s.n"
                );
                let cols = if names.is_empty() {
                    "1 AS one".to_string()
                } else {
                    names
                        .iter()
                        .map(|k| format!("s.{k}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                gap_sql = Some(format!(
                    "SELECT DISTINCT {cols} FROM {span} AS s WHERE NOT ({contiguous})"
                ));
                format!(
                    "SELECT DISTINCT {}a.d AS v0 FROM {span} AS s JOIN ({all}) AS a ON a.d BETWEEN {lo} AND {hi} WHERE {contiguous}",
                    by("s")
                )
            }
            DateOp::Parallel(n, p) => between(
                trunc(p, &format!("s.lo + {}", iv(n, p))),
                date(format!(
                    "{} + {} - to_days(1)",
                    trunc(p, &format!("s.hi + {}", iv(n, p))),
                    iv(1, p)
                )),
            ),
            DateOp::Previous(p) => between(
                date(format!("{} - {}", trunc(p, "s.lo"), iv(1, p))),
                date(format!("{} - to_days(1)", trunc(p, "s.lo"))),
            ),
            DateOp::Next(p) => between(
                date(format!("{} + {}", trunc(p, "s.hi"), iv(1, p))),
                date(format!("{} + {} - to_days(1)", trunc(p, "s.hi"), iv(2, p))),
            ),
            DateOp::ToDate(p, None) => between(trunc(p, "s.hi"), "s.hi".into()),
            DateOp::ToDate(_, Some((m, d))) => {
                let end = |y: &str| format!("(make_date({y}, {m}, 1) + to_days({}))", d - 1);
                between(
                    date(format!(
                        "CASE WHEN s.hi > {this} THEN {this} ELSE {last} END + to_days(1)",
                        this = end("year(s.hi)"),
                        last = end("year(s.hi) - 1")
                    )),
                    "s.hi".into(),
                )
            }
            DateOp::InPeriod(a, n, p) => {
                // An anchor before the column's first date starts there. With no visible
                // date there is no first or last one (`greatest` passes over a NULL).
                let first = format!("(SELECT min(d) FROM ({all}) AS m)");
                let end = anchor(&a, "s.lo")?;
                let at = if matches!(a, Anchor::First | Anchor::Last) {
                    format!("(CASE WHEN {end} IS NULL THEN NULL ELSE greatest({end}, {first}) END)")
                } else {
                    format!("greatest({end}, {first})")
                };
                if n < 0 {
                    let moved = date(format!("{at} + {}", iv(n, p)));
                    // Back from a month's last day to the target month's last day.
                    let back = if p == Period::Day {
                        moved
                    } else {
                        format!(
                            "(CASE WHEN {at} = last_day({at}) THEN last_day({moved}) ELSE {moved} END)"
                        )
                    };
                    between(date(format!("{back} + to_days(1)")), at)
                } else {
                    between(
                        at.clone(),
                        date(format!("{at} + {} - to_days(1)", iv(n, p))),
                    )
                }
            }
            DateOp::Between(a, b) => between(
                anchor(&a, "DATE '0001-01-01'")?,
                anchor(&b, "DATE '9999-12-31'")?,
            ),
        };
        let set = self.add_cte(sql, Vec::new());
        let gap = gap_sql.map(|sql| self.add_cte(sql, Vec::new()));
        Ok(CFilter {
            table: table_id.to_string(),
            columns: vec![column.to_string()],
            pred: Pred::InSet {
                set,
                columns: vec![(column.to_string(), 0)],
                identity: vec![column.to_string()],
                keys: keys.into_iter().map(|(k, _)| k).collect(),
                gap,
            },
            query: false,
            read_in: None,
            lookups: None,
        })
    }

    /// DATEADD and SAMEPERIODLASTYEAR error on a gapped selection only in the
    /// expression that uses them. The check is a CASE around that expression, so a
    /// SWITCH or IF branch that is not taken does not raise it.
    fn guard_date_gaps(&self, scalar: Scalar, before: &Ctx, after: &Ctx) -> Scalar {
        let seen: BTreeSet<usize> = before
            .filters
            .iter()
            .filter_map(|f| match &f.pred {
                Pred::InSet { gap: Some(g), .. } => Some(*g),
                _ => None,
            })
            .collect();
        let mut preds = Vec::new();
        let mut added = BTreeSet::new();
        for f in &after.filters {
            let Pred::InSet {
                gap: Some(g), keys, ..
            } = &f.pred
            else {
                continue;
            };
            if seen.contains(g) || !added.insert(*g) {
                continue;
            }
            let name = &self.ctes[*g].name;
            preds.push(if keys.is_empty() {
                format!("EXISTS (SELECT 1 FROM {name})")
            } else {
                let on = keys
                    .iter()
                    .map(|k| format!("g.{0} IS NOT DISTINCT FROM f.{0}", k.name))
                    .collect::<Vec<_>>()
                    .join(" AND ");
                format!("EXISTS (SELECT 1 FROM {name} AS g WHERE {on})")
            });
        }
        if preds.is_empty() {
            return scalar;
        }
        Scalar {
            sql: format!(
                "(CASE WHEN {} THEN error({}) ELSE {} END)",
                preds.join(" OR "),
                string(DATE_SHIFT_GAP),
                scalar.sql
            ),
            ty: scalar.ty,
        }
    }

    /// ALL / REMOVEFILTERS / ALLEXCEPT.
    fn remove(
        &mut self,
        c: &mut Ctx,
        table: &str,
        columns: &[Id],
        except: Option<&[Id]>,
    ) -> Result<()> {
        let expanded: Vec<Id> = if columns.is_empty() {
            let reach = Reach::expanded(self.model, table, &c.use_rels);
            self.model
                .tables
                .iter()
                .filter(|t| reach.reaches(table, &t.id))
                .map(|t| t.id.clone())
                .collect()
        } else {
            Vec::new()
        };
        self.take_off(c, |t, x| {
            if columns.is_empty() {
                expanded.contains(t) && except.is_none_or(|keep| !keep.contains(x))
            } else {
                columns.contains(x)
            }
        })
    }

    /// Takes the keys and filters off some columns. A filter over several columns keeps
    /// the others: the values they have in its rows, no longer tied to those taken off.
    fn take_off(&mut self, c: &mut Ctx, off: impl Fn(&Id, &Id) -> bool) -> Result<()> {
        c.keys.retain(|k| !off(&k.table, &k.column));
        c.expanded.retain(|(t, x)| !off(t, x));
        let mut kept = Vec::new();
        for mut f in std::mem::take(&mut c.filters) {
            if let Some(l) = &mut f.lookups {
                l.to.retain(|(_, t, key)| !off(t, key));
                if l.to.is_empty() {
                    f.lookups = None;
                }
            }
            let gone: Vec<Id> = f
                .columns
                .iter()
                .filter(|x| off(&self.table_of(x).unwrap_or_else(|| f.table.clone()), x))
                .cloned()
                .collect();
            if gone.len() == f.columns.len() {
                // The tables its rows look up stay filtered.
                if let Some(l) = f.lookups.clone() {
                    kept.push(self.lookup_set(&f, &l.to)?);
                }
                continue;
            }
            if !gone.is_empty() {
                // A condition that doesn't read them still holds for the others.
                let read = match &f.pred {
                    Pred::Cond(b) => {
                        let mut read = false;
                        charted_dax::bind::walk(b, &mut |x| {
                            if let Bound::Column { column, .. } = x {
                                read |= gone.contains(column);
                            }
                        });
                        read || f.read_in.is_some() || f.lookups.is_some()
                    }
                    _ => false,
                };
                if read {
                    f = self.condition_set(&f)?;
                }
                f.columns.retain(|x| !gone.contains(x));
                if let Pred::InSet { columns, .. } = &mut f.pred {
                    columns.retain(|(x, _)| !gone.contains(x));
                }
            }
            kept.push(f);
        }
        c.filters = kept;
        Ok(())
    }

    /// Computes the rows of the filters kept as a condition (`CFilter::read_in`) whose
    /// context has lost a key or a filter that limited them.
    fn settle(&mut self, c: &mut Ctx) -> Result<()> {
        for i in 0..c.filters.len() {
            let Some(read_in) = c.filters[i].read_in.clone() else {
                continue;
            };
            let table = &c.filters[i].table;
            let reach = Reach::with(self.model, table, &read_in.ctx.use_rels);
            let lasts = read_in
                .ctx
                .keys
                .iter()
                .all(|k| !reach.reaches(table, &k.table) || c.keys.contains(k))
                && read_in.ctx.filters.iter().all(|f| {
                    let reached = |t: &str| reach.reaches(table, t);
                    self.reaching(f, reached).is_none() || c.filters.contains(f)
                })
                && read_in.ctx.use_rels == c.use_rels;
            if !lasts {
                c.filters[i] = self.condition_set(&c.filters[i].clone())?;
            }
        }
        Ok(())
    }

    /// A filter that is a condition, as the rows that satisfy it: those of the context it
    /// was read in, or of the whole table.
    fn condition_set(&mut self, f: &CFilter) -> Result<CFilter> {
        let Pred::Cond(condition) = &f.pred else {
            return Ok(f.clone());
        };
        let columns = f.columns.clone();
        let mut related = Vec::new();
        related_refs(condition, &mut related);
        let extra: Vec<Id> = related.into_iter().map(|(t, _)| t).collect();
        let (ctx, blank) = match &f.read_in {
            Some(r) => ((*r.ctx).clone(), r.blank),
            None => (Ctx::default(), true),
        };
        let mut set = self.rows_set(&f.table, &columns, &ctx, &extra, Some(condition), blank)?;
        set.lookups = f.lookups.clone();
        Ok(numbered(set))
    }

    /// A table used as a CALCULATE filter.
    fn table_filter(
        &mut self,
        t: &TableExpr,
        keep: bool,
        outer: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
        added: &mut Vec<(CFilter, bool)>,
    ) -> Result<()> {
        let local = |c: &Bound, src: &TableExpr| src.table().is_some_and(|tb| row_local(c, tb));
        // Rows this context shows can only narrow its filters, which keeps the context's
        // keys. Not so with a current row: it has become a filter by then, and the rows
        // were read before it did.
        let narrow = keep || (rows.iter().all(|r| r.spent) && t.narrows());
        let lookups = self.lookups_of(t, &outer.use_rels);
        let with = |mut f: CFilter| {
            f.lookups = lookups.clone();
            numbered(f)
        };
        match t {
            TableExpr::Var { name, value } => {
                self.var_filter(name, value, keep, added)?;
            }
            TableExpr::Filter { source, condition }
                if local(condition, source)
                    && match &**source {
                        TableExpr::All { .. } => true,
                        TableExpr::Table(_) | TableExpr::Values { .. } => narrow,
                        _ => false,
                    } =>
            {
                match &**source {
                    // FILTER ( ALL ( columns ), condition ): the condition replaces those columns' filters.
                    TableExpr::All { table, columns } => added.push((
                        CFilter {
                            table: table.clone(),
                            columns: whole_table_columns(self.model, table, columns),
                            pred: Pred::Cond((**condition).clone()),
                            query: false,
                            read_in: None,
                            lookups: lookups.clone(),
                        },
                        keep,
                    )),
                    // FILTER ( Table or VALUES, condition ): visible rows that satisfy it.
                    TableExpr::Table(table) | TableExpr::Values { table, .. } => {
                        let columns = match &**source {
                            TableExpr::Values { columns, .. } => columns.as_slice(),
                            _ => &[],
                        };
                        added.push((
                            CFilter {
                                table: table.clone(),
                                columns: whole_table_columns(self.model, table, columns),
                                pred: Pred::Cond((**condition).clone()),
                                query: false,
                                read_in: Some(ReadIn {
                                    ctx: Rc::new(outer.clone()),
                                    blank: matches!(**source, TableExpr::Values { .. }),
                                }),
                                lookups: lookups.clone(),
                            },
                            true,
                        ))
                    }
                    _ => unreachable!("matched above"),
                }
            }
            // The rows per frame row (conditions and columns may need measures, outer
            // values and outer rows), which filter by their model columns.
            TableExpr::Filter { .. }
            | TableExpr::TopN { .. }
            | TableExpr::CalculateTable { .. }
            | TableExpr::AddColumns { .. }
            | TableExpr::SelectColumns { .. }
            | TableExpr::Summarize { .. }
            | TableExpr::SummarizeColumns { .. }
            | TableExpr::Generate { .. }
            | TableExpr::Calendar { .. }
            | TableExpr::GenerateSeries { .. } => {
                let f = self.filter_set(t, outer, frame, rows)?;
                added.push((with(f), narrow));
            }
            TableExpr::Values { table, columns } => {
                let cols = whole_table_columns(self.model, table, columns);
                added.push((with(self.value_set(table, &cols, outer)?), keep))
            }
            TableExpr::AllSelected { .. } => {
                let (t, c) = unselect(self.model, t, outer).expect("ALLSELECTED");
                self.table_filter(&t, keep, &c, frame, rows, added)?
            }
            TableExpr::Keep { source } => {
                self.table_filter(source, true, outer, frame, rows, added)?
            }
            TableExpr::Table(table) => {
                // Its rows, by the key column when it has one (and they look nothing up),
                // without the blank row that VALUES ( Table ) has.
                let tab = self
                    .model
                    .table(table)
                    .ok_or_else(|| CompileError::Field("missing table".into()))?;
                let cols: Vec<Id> = match tab.columns.iter().find(|c| c.is_key) {
                    Some(k) if lookups.is_none() => vec![k.id.clone()],
                    _ => tab.columns.iter().map(|c| c.id.clone()).collect(),
                };
                added.push((
                    with(self.rows_set(table, &cols, outer, &[], None, false)?),
                    keep,
                ));
            }
            TableExpr::All { table, columns } => added.push((
                CFilter {
                    table: table.clone(),
                    columns: if columns.is_empty() {
                        self.model
                            .table(table)
                            .map(|t| t.columns.iter().map(|c| c.id.clone()).collect())
                            .unwrap_or_default()
                    } else {
                        columns.clone()
                    },
                    pred: Pred::Cond(Bound::Bool(true)),
                    query: false,
                    read_in: None,
                    lookups,
                },
                keep,
            )),
            TableExpr::List(_) => {
                return Err(CompileError::Unsupported(
                    "a list of values as a filter (use TREATAS)".into(),
                ));
            }
            TableExpr::Dates { table, column, op } => {
                added.push((self.date_set(table, column, op, outer, frame, rows)?, keep))
            }
        }
        Ok(())
    }

    /// Runs `f` where a table variable was defined, with what its definition can see.
    fn in_var<T>(
        &mut self,
        name: &str,
        f: impl FnOnce(&mut Self, &TableVar) -> Result<T>,
    ) -> Result<T> {
        let i = self
            .table_vars
            .iter()
            .rposition(|v| v.name == name)
            .ok_or_else(|| CompileError::Field(format!("unknown table variable {name}")))?;
        let later = self.table_vars.split_off(i);
        let var = later[0].clone();
        let vars = std::mem::replace(&mut self.vars, var.vars.clone());
        let out = f(self, &var);
        self.vars = vars;
        self.table_vars.extend(later);
        out
    }

    /// A table variable's rows, as a CTE keyed by the keys of the frame it was defined
    /// in, with the RELATED lookups that are read from them.
    fn var_rows(
        &mut self,
        name: &str,
        related: &[(Id, Id)],
    ) -> Result<(String, RowBinding, Vec<Key>)> {
        let (cte, binding, keys) = self.in_var(name, |c, var| {
            let has = |b: &RowBinding| {
                related
                    .iter()
                    .all(|(t, col)| t == &b.table || b.related.iter().any(|((_, x), _)| x == col))
            };
            if let Some((cte, b)) = var.made.iter().find(|(_, b)| has(b)) {
                return Ok((cte.clone(), b.clone(), var.frame.keys.clone()));
            }
            let lookups: Vec<Bound> = related
                .iter()
                .map(|(t, col)| Bound::Related {
                    table: t.clone(),
                    column: col.clone(),
                })
                .collect();
            let refs: Vec<&Bound> = lookups.iter().collect();
            let rf = c.row_frame(&var.value, &refs, &var.ctx, &var.frame, &var.rows)?;
            let binding = rf.rows.last().cloned().expect("the iterated row");
            let cond = Scalar {
                sql: rf
                    .conds
                    .iter()
                    .map(|x| format!("({x})"))
                    .collect::<Vec<_>>()
                    .join(" AND "),
                ty: ValueType::Bool,
            };
            let (cond_sql, from) = c.render(&cond, &rf.frame.rel);
            let mut select: Vec<String> = var
                .frame
                .keys
                .iter()
                .map(|k| k.name.clone())
                .chain(binding.names())
                .map(|n| format!("f.{n} AS {n}"))
                .collect();
            if select.is_empty() {
                select.push("1 AS one".into());
            }
            let cte = c.fresh("tvar");
            c.ctes.push(CteDef {
                name: cte.clone(),
                sql: format!(
                    "SELECT {} FROM {from}{}",
                    select.join(", "),
                    if cond_sql.is_empty() {
                        String::new()
                    } else {
                        format!(" WHERE {cond_sql}")
                    }
                ),
                keys: Vec::new(),
            });
            Ok((cte, binding, var.frame.keys.clone()))
        })?;
        if let Some(v) = self.table_vars.iter_mut().rev().find(|v| v.name == name)
            && !v.made.iter().any(|(x, _)| *x == cte)
        {
            v.made.push((cte.clone(), binding.clone()));
        }
        Ok((cte, binding, keys))
    }

    /// A table variable as a CALCULATE filter in another context than its own: its rows
    /// there, replacing the filters on their columns.
    fn var_filter(
        &mut self,
        name: &str,
        value: &TableExpr,
        keep: bool,
        added: &mut Vec<(CFilter, bool)>,
    ) -> Result<()> {
        // These are the same filter as at the definition: a condition on the columns
        // alone, or a value set made in that context.
        let direct = match value {
            TableExpr::Filter { source, condition } => match &**source {
                TableExpr::All { table, .. } => row_local(condition, table),
                _ => false,
            },
            TableExpr::Values { .. }
            | TableExpr::All { .. }
            | TableExpr::AllSelected { .. }
            | TableExpr::Dates { .. }
            | TableExpr::Var { .. } => true,
            _ => false,
        };
        if direct {
            let mut own = Vec::new();
            self.in_var(name, |c, var| {
                c.table_filter(value, keep, &var.ctx, &var.frame, &var.rows, &mut own)
            })?;
            added.extend(own.into_iter().map(|(f, _)| (f, keep)));
            return Ok(());
        }
        let (cte, binding, keys) = self.var_rows(name, &[])?;
        let mut f = self.row_filter(&binding, &keys, &format!("{cte} AS f"), "")?;
        f.lookups = self.in_var(name, |c, var| Ok(c.lookups_of(value, &var.ctx.use_rels)))?;
        added.push((numbered(f), keep));
        Ok(())
    }

    /// Context transition: the current rows become keys, replacing the keys and filters
    /// on every column they have.
    fn transition(&mut self, ctx: &Ctx, rows: &[RowBinding]) -> Result<Ctx> {
        let mut c = ctx.clone();
        for r in rows.iter().filter(|r| !r.spent) {
            // A row of a date table (its date column) replaces every filter on the
            // table, as a CALCULATE filter on the date column does.
            let tables = || std::iter::once(&r.table).chain(&r.also);
            for t in tables() {
                if !r.keep && crate::replaces_date_table(self.model, t, &r.covers) {
                    self.take_off(&mut c, |x, _| x == t)?;
                }
            }
            if !r.keep {
                self.take_off(&mut c, |_, x| r.covers.contains(x))?;
            }
            // Every column the row has becomes a filter (ALLEXCEPT may keep some of them),
            // on its own table (SUMMARIZE's rows carry related columns); added columns
            // don't filter.
            for (col, name) in r.columns.iter().filter(|(c, _)| !c.starts_with('\u{0}')) {
                c.keys.push(Key {
                    name: name.clone(),
                    table: self.table_of(col).unwrap_or_else(|| r.table.clone()),
                    column: col.clone(),
                });
            }
            // The row filters its expanded table: each table it reaches on the one side
            // of an active relationship is filtered to the related row, replacing the
            // keys and filters on that table (as in Power BI).
            for rel in self
                .model
                .relationships
                .iter()
                .filter(|rel| rel.active)
                .flat_map(to_one)
                .filter(|x| tables().any(|t| t == x.many))
            {
                if !r.columns.iter().any(|(c, _)| c == rel.many_column) {
                    continue;
                }
                let one = rel.one;
                self.take_off(&mut c, |t, _| t == one)?;
                c.expand(self.model, one);
                // A day can't be told from a key with a time; the row's own columns
                // filter its table all the same.
                if self.timed_key(rel.many, rel.many_column, one) {
                    continue;
                }
                let matched = r
                    .matched
                    .iter()
                    .find(|(c, t, k, _)| (c, t, k) == (rel.many_column, one, rel.one_column));
                if let Some((.., name)) = matched {
                    c.keys.push(Key {
                        name: name.clone(),
                        table: one.clone(),
                        column: rel.one_column.clone(),
                    });
                }
            }
        }
        self.settle(&mut c)?;
        Ok(c)
    }

    fn measure(
        &mut self,
        id: &str,
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<Scalar> {
        let m = self
            .model
            .tables
            .iter()
            .flat_map(|t| &t.measures)
            .find(|m| m.id == id)
            .ok_or_else(|| {
                CompileError::Field(format!("a field refers to a missing measure ({id})"))
            })?;
        if self.stack.iter().any(|s| s == id) {
            return Err(CompileError::Circular(m.name.clone()));
        }
        let (bound, diags) = charted_dax::check_model_measure(self.model, m);
        let bound = bound.ok_or_else(|| CompileError::Measure {
            measure: m.name.clone(),
            message: diags
                .first()
                .map(|d| d.message.clone())
                .unwrap_or_else(|| "it can't be evaluated".into()),
        })?;
        let inner = self.transition(ctx, rows)?;
        self.stack.push(id.to_string());
        let saved = std::mem::take(&mut self.vars);
        let saved_tables = std::mem::take(&mut self.table_vars);
        let s = self.scalar(&bound, &inner, frame, &[]);
        self.vars = saved;
        self.table_vars = saved_tables;
        self.stack.pop();
        s
    }

    /// An iterator whose expression needs context transition: a frame per iterated row.
    fn iterate(
        &mut self,
        func: AggFunc,
        source: &TableExpr,
        arg: &Bound,
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<Scalar> {
        let rf = self.row_frame(source, &[arg], ctx, frame, rows)?;
        let frame_name = rf.frame.rel.clone();
        let filter_sql = rf.conds;
        let value = self.scalar(arg, ctx, &rf.frame, &rf.rows)?;
        let ty = value.ty;
        // Join every CTE the value and the conditions use, then render each.
        let combined = Scalar {
            sql: std::iter::once(value.sql.clone())
                .chain(filter_sql.iter().cloned())
                .collect(),
            ty,
        };
        let (_, from) = self.render(&combined, &frame_name);
        let (val_sql, _) = self.render(&value, &frame_name);
        let cond_sql: Vec<String> = filter_sql
            .iter()
            .map(|f| {
                self.render(
                    &Scalar {
                        sql: f.clone(),
                        ty: ValueType::Bool,
                    },
                    &frame_name,
                )
                .0
            })
            .collect();
        let keys: Vec<String> = frame.keys.iter().map(|k| k.name.clone()).collect();
        // A date shift over a gap in some row is an error of the whole, raised where the
        // whole is used: this query runs for the branches that aren't taken as well.
        let gap = format!("error({})", string(DATE_SHIFT_GAP));
        if val_sql.contains(&gap)
            && let Ok(tried) = tried(&val_sql)
        {
            let mut inner: Vec<String> = keys.iter().map(|k| format!("f.{k} AS {k}")).collect();
            inner.push(format!("{tried} AS tried"));
            let mut sql = format!("SELECT {} FROM {from}", inner.join(", "));
            if !cond_sql.is_empty() {
                sql.push_str(&format!(" WHERE {}", cond_sql.join(" AND ")));
            }
            let (agg, _) = agg_sql(func, Some(("(t.tried).v".into(), ty)));
            let mut select = keys.clone();
            select.push(format!(
                "struct_pack(v := {agg}, gap := bool_or(t.tried IS NULL)) AS v"
            ));
            let mut out = format!("SELECT {} FROM ({sql}) AS t", select.join(", "));
            if !keys.is_empty() {
                out.push_str(&format!(" GROUP BY {}", keys.join(", ")));
            }
            let i = self.add_cte(out, keys);
            return Ok(Scalar {
                sql: format!(
                    "(CASE WHEN (\u{1}{i}\u{1}).gap THEN {gap} ELSE (\u{1}{i}\u{1}).v END)"
                ),
                ty: if matches!(func, AggFunc::Min | AggFunc::Max) {
                    ty
                } else {
                    ValueType::Number
                },
            });
        }
        let (agg, _) = agg_sql(func, Some((val_sql, ty)));
        let mut select: Vec<String> = keys.iter().map(|k| format!("f.{k} AS {k}")).collect();
        select.push(format!("{agg} AS v"));
        let mut out = format!("SELECT {} FROM {from}", select.join(", "));
        if !cond_sql.is_empty() {
            out.push_str(&format!(" WHERE {}", cond_sql.join(" AND ")));
        }
        if !keys.is_empty() {
            out.push_str(&format!(
                " GROUP BY {}",
                keys.iter()
                    .map(|k| format!("f.{k}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        // Built over the key domain, so its keys are combinations the visual can show.
        let i = self.add_cte(out, keys);
        Ok(Scalar {
            sql: format!("\u{1}{i}\u{1}"),
            ty: if matches!(func, AggFunc::Min | AggFunc::Max) {
                ty
            } else {
                ValueType::Number
            },
        })
    }

    /// A row frame materialised with columns added (`(key, value, lineage)`): the rows
    /// that pass `keep` (unrendered SQL), joined back to the outer frame. With `only`,
    /// the rows keep just the added columns (and the model columns they repeat).
    #[allow(clippy::too_many_arguments)]
    fn add_columns(
        &mut self,
        rf: RowFrame,
        added: Vec<(Id, Scalar, Option<Id>)>,
        only: bool,
        keep: Option<String>,
        conds: Vec<&Bound>,
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<RowFrame> {
        let rel = rf.frame.rel.clone();
        let mut binding = rf.rows.last().cloned().expect("the iterated row");
        let combined = Scalar {
            sql: added
                .iter()
                .map(|(_, v, _)| v.sql.clone())
                .chain(rf.conds.iter().cloned())
                .chain(keep.iter().cloned())
                .collect(),
            ty: ValueType::Number,
        };
        let (_, from) = self.render(&combined, &rel);
        let keys: Vec<String> = frame.keys.iter().map(|k| k.name.clone()).collect();
        let mut select: Vec<String> = keys.iter().map(|k| format!("f.{k} AS {k}")).collect();
        if only {
            binding.apart = binding.identifying();
            binding.columns.clear();
            binding.related.clear();
            binding.identity.clear();
            binding.covers.clear();
        }
        select.extend(binding.names().iter().map(|n| format!("f.{n} AS {n}")));
        for (key, v, lineage) in &added {
            let n = self.fresh("r");
            select.push(format!("{} AS {n}", self.render(v, &rel).0));
            if let (true, Some(col)) = (only, lineage) {
                binding.columns.push((col.clone(), n.clone()));
                binding.identity.push(col.clone());
                binding.covers.push(col.clone());
            }
            binding.columns.push((key.clone(), n));
            binding.ext_types.push((key.clone(), v.ty));
        }
        let mut wh: Vec<String> = rf
            .conds
            .iter()
            .map(|c| {
                self.render(
                    &Scalar {
                        sql: c.clone(),
                        ty: ValueType::Bool,
                    },
                    &rel,
                )
                .0
            })
            .collect();
        if let Some(k) = &keep {
            wh.push(
                self.render(
                    &Scalar {
                        sql: format!("({k})"),
                        ty: ValueType::Bool,
                    },
                    &rel,
                )
                .0,
            );
        }
        let rows_name = self.fresh("rows");
        self.ctes.push(CteDef {
            name: rows_name.clone(),
            sql: format!(
                "SELECT {} FROM {from}{}",
                select.join(", "),
                if wh.is_empty() {
                    String::new()
                } else {
                    format!(" WHERE {}", wh.join(" AND "))
                }
            ),
            keys: Vec::new(),
        });
        self.join_rows(&rows_name, &keys, binding, conds, ctx, frame, rows)
    }

    /// TOPN's rows: the source's frame rows ranked by the order values within each outer
    /// frame row, the first `n` kept with their ties. A blank number sorts between zero
    /// and the negatives, so it does not tie with zero.
    #[allow(clippy::too_many_arguments)]
    fn top_rows(
        &mut self,
        n: &Bound,
        source: &TableExpr,
        order: &[(Bound, bool)],
        exprs: &[&Bound],
        conds: Vec<&Bound>,
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<RowFrame> {
        let mut related: Vec<&Bound> = order.iter().map(|(o, _)| o).collect();
        related.extend(exprs);
        related.extend(&conds);
        let rf = self.row_frame(source, &related, ctx, frame, rows)?;
        let binding = rf.rows.last().cloned().expect("the iterated row");
        let mut parts = Vec::new();
        for (o, _) in order {
            parts.push(self.scalar(o, ctx, &rf.frame, &rf.rows)?);
        }
        let count = self.scalar(n, ctx, frame, rows)?;
        let rel = rf.frame.rel.clone();
        let combined = Scalar {
            sql: parts
                .iter()
                .map(|p| p.sql.clone())
                .chain([count.sql.clone()])
                .chain(rf.conds.iter().cloned())
                .collect(),
            ty: ValueType::Number,
        };
        let (_, from) = self.render(&combined, &rel);
        let (n_sql, _) = self.render(&count, &rel);
        let mut ord_cols = Vec::new();
        let mut by = Vec::new();
        for (p, (_, asc)) in parts.iter().zip(order) {
            let (x, _) = self.render(p, &rel);
            // Bound once: a number's sort key reads the value twice.
            let name = self.fresh("ord");
            ord_cols.push(format!("({x}) AS {name}"));
            by.push(topn_order(&name, p.ty, *asc));
        }
        let inner_conds: Vec<String> = rf
            .conds
            .iter()
            .map(|c| {
                self.render(
                    &Scalar {
                        sql: c.clone(),
                        ty: ValueType::Bool,
                    },
                    &rel,
                )
                .0
            })
            .collect();
        let keys: Vec<String> = frame.keys.iter().map(|k| k.name.clone()).collect();
        let partition = if keys.is_empty() {
            String::new()
        } else {
            format!(
                "PARTITION BY {} ",
                keys.iter()
                    .map(|k| format!("f.{k}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        let order_by = if by.is_empty() {
            "1".to_string()
        } else {
            by.join(", ")
        };
        let wh = if inner_conds.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", inner_conds.join(" AND "))
        };
        let row_cols = binding.names();
        let select: Vec<String> = keys
            .iter()
            .chain(row_cols.iter())
            .map(|c| format!("f.{c} AS {c}"))
            .collect();
        let rows_name = self.fresh("rows");
        let ranked = if ord_cols.is_empty() {
            format!(
                "SELECT f.*, rank() OVER ({partition}ORDER BY {order_by}) AS rk, {n_sql} AS n FROM {from}{wh}"
            )
        } else {
            format!(
                "SELECT f.*, rank() OVER ({partition}ORDER BY {order_by}) AS rk FROM (SELECT f.*, {}, {n_sql} AS n FROM {from}{wh}) AS f",
                ord_cols.join(", ")
            )
        };
        let sql = format!(
            "SELECT {} FROM ({ranked}) AS f WHERE f.rk <= f.n",
            if select.is_empty() {
                "1 AS one".to_string()
            } else {
                select.join(", ")
            }
        );
        self.ctes.push(CteDef {
            name: rows_name.clone(),
            sql,
            keys: Vec::new(),
        });
        self.join_rows(&rows_name, &keys, binding, conds, ctx, frame, rows)
    }

    /// CONCATENATEX: per outer frame row, the iterated rows' text joined in order.
    #[allow(clippy::too_many_arguments)]
    fn concat_x(
        &mut self,
        source: &TableExpr,
        expr: &Bound,
        delimiter: &str,
        order: Option<(&Bound, bool)>,
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<Scalar> {
        let mut exprs = vec![expr];
        if let Some((o, _)) = order {
            exprs.push(o);
        }
        let rf = self.row_frame(source, &exprs, ctx, frame, rows)?;
        let value = self.scalar(expr, ctx, &rf.frame, &rf.rows)?;
        let ord = match order {
            Some((o, asc)) => Some((self.scalar(o, ctx, &rf.frame, &rf.rows)?, asc)),
            None => None,
        };
        let rel = rf.frame.rel.clone();
        let combined = Scalar {
            sql: [value.sql.clone()]
                .into_iter()
                .chain(ord.iter().map(|(o, _)| o.sql.clone()))
                .chain(rf.conds.iter().cloned())
                .collect(),
            ty: ValueType::Text,
        };
        let (_, from) = self.render(&combined, &rel);
        let (v, _) = self.render(&value, &rel);
        let t = text_sql(&(v, value.ty));
        // One text column: dictionary order (blank data id 0, then first appearance in
        // the whole table, role filters included) orders the rows when there is no order
        // expression, and is what the sort by one starts from (`charted_dax::ties`). It is
        // not reversed by a descending order expression. Numbers and whole tables stay on
        // text order.
        let storage = match source.text_column_dictionary(self.model) {
            Some((table_id, column)) => {
                let row = rf.rows.last().ok_or_else(|| {
                    CompileError::Unsupported("CONCATENATEX has no row to order".into())
                })?;
                self.storage_rank_sql(table_id, column, row)?
            }
            None => None,
        };
        let order = ord.as_ref().map(|(o, asc)| {
            let (x, _) = self.render(o, &rel);
            let x = blank_as(&(x, o.ty), o.ty);
            let x = if o.ty == ValueType::Text {
                format!("lower({x})")
            } else {
                x
            };
            (x, if *asc { "ASC" } else { "DESC" })
        });
        let conds: Vec<String> = rf
            .conds
            .iter()
            .map(|c| {
                self.render(
                    &Scalar {
                        sql: c.clone(),
                        ty: ValueType::Bool,
                    },
                    &rel,
                )
                .0
            })
            .collect();
        let keys: Vec<String> = frame.keys.iter().map(|k| k.name.clone()).collect();
        let mut select: Vec<String> = keys.iter().map(|k| format!("f.{k} AS {k}")).collect();
        let by_key: Vec<String> = keys.iter().map(|k| format!("f.{k}")).collect();
        let filter = if conds.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", conds.join(" AND "))
        };
        let mut sql;
        if let (Some((order, direction)), Some(storage)) = (&order, &storage) {
            // The sort needs only which rows tie and which come first, so it gets each
            // row's place in the order, and the texts, both in storage order. The order's
            // value is a column first: a window can't be ordered by an expression that
            // DuckDB counts as volatile, as it does ours and `error`.
            let partition = if by_key.is_empty() {
                String::new()
            } else {
                format!("PARTITION BY {} ", keys.join(", "))
            };
            select.push(format!("{order} AS concat_order"));
            select.push(format!("{storage} AS concat_stored"));
            select.push(format!("{t} AS concat_text"));
            let stored = "ORDER BY concat_stored, lower(concat_text), concat_text";
            let mut outer = keys.clone();
            outer.push(format!(
                "dax_concat_sorted(list(concat_place {stored}), list(concat_text {stored}), {}) AS v",
                string(delimiter)
            ));
            sql = format!(
                "SELECT {} FROM (SELECT *, dense_rank() OVER ({partition}ORDER BY concat_order {direction}) AS concat_place FROM (SELECT {} FROM {from}{filter}) AS r) AS c",
                outer.join(", "),
                select.join(", ")
            );
            if !keys.is_empty() {
                sql.push_str(&format!(" GROUP BY {}", keys.join(", ")));
            }
        } else {
            let mut by: Vec<String> = order.iter().map(|(x, d)| format!("{x} {d}")).collect();
            match storage {
                Some(storage) => by.push(storage),
                None => by.extend([format!("lower({t})"), t.clone()]),
            }
            select.push(format!(
                "string_agg({t}, {} ORDER BY {}) AS v",
                string(delimiter),
                by.join(", ")
            ));
            sql = format!("SELECT {} FROM {from}{filter}", select.join(", "));
            if !keys.is_empty() {
                sql.push_str(&format!(" GROUP BY {}", by_key.join(", ")));
            }
        }
        let i = self.add_cte(sql, keys);
        Ok(Scalar {
            sql: format!("\u{1}{i}\u{1}"),
            ty: ValueType::Text,
        })
    }

    /// RANKX: per outer frame row, 1 + the iterated rows whose value beats the outer
    /// value (distinct values when dense). Blank compares as zero or empty text.
    #[allow(clippy::too_many_arguments)]
    fn rank(
        &mut self,
        source: &TableExpr,
        expr: &Bound,
        value: Option<&Bound>,
        ascending: bool,
        dense: bool,
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<Scalar> {
        let rf = self.row_frame(source, &[expr], ctx, frame, rows)?;
        let inner = self.scalar(expr, ctx, &rf.frame, &rf.rows)?;
        let outer = self.scalar(value.unwrap_or(expr), ctx, frame, rows)?;
        let rel = rf.frame.rel.clone();
        let combined = Scalar {
            sql: [inner.sql.clone(), outer.sql.clone()]
                .into_iter()
                .chain(rf.conds.iter().cloned())
                .collect(),
            ty: inner.ty,
        };
        let (_, from) = self.render(&combined, &rel);
        let (iv, _) = self.render(&inner, &rel);
        let (ov, _) = self.render(&outer, &rel);
        let like = if inner.ty == ValueType::Text || outer.ty == ValueType::Text {
            ValueType::Text
        } else {
            inner.ty
        };
        let norm = |x: String, ty: ValueType| {
            let b = blank_as(&(x, ty), like);
            if like == ValueType::Text {
                format!("lower({b})")
            } else {
                b
            }
        };
        let (iv, ov) = (norm(iv, inner.ty), norm(ov, outer.ty));
        let beats = format!("{iv} {} {ov}", if ascending { "<" } else { ">" });
        let count = if dense {
            format!("count(DISTINCT {iv}) FILTER (WHERE {beats})")
        } else {
            format!("count(*) FILTER (WHERE {beats})")
        };
        let conds: Vec<String> = rf
            .conds
            .iter()
            .map(|c| {
                self.render(
                    &Scalar {
                        sql: c.clone(),
                        ty: ValueType::Bool,
                    },
                    &rel,
                )
                .0
            })
            .collect();
        let keys: Vec<String> = frame.keys.iter().map(|k| k.name.clone()).collect();
        let mut select: Vec<String> = keys.iter().map(|k| format!("f.{k} AS {k}")).collect();
        select.push(format!("{count} AS v"));
        let mut sql = format!("SELECT {} FROM {from}", select.join(", "));
        if !conds.is_empty() {
            sql.push_str(&format!(" WHERE {}", conds.join(" AND ")));
        }
        if !keys.is_empty() {
            sql.push_str(&format!(
                " GROUP BY {}",
                keys.iter()
                    .map(|k| format!("f.{k}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let i = self.add_cte(sql, keys);
        Ok(Scalar {
            sql: format!("(1 + coalesce(\u{1}{i}\u{1}, 0))"),
            ty: ValueType::Number,
        })
    }

    /// A FILTER whose condition needs the outer frame (its measures, or values such as
    /// `MAX ( 'Date'[Date] )` from the outer context), used as a CALCULATE filter: the
    /// rows that pass, per row of the frame, as a value set keyed by the frame's keys.
    fn filter_set(
        &mut self,
        source: &TableExpr,
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<CFilter> {
        let rf = self.row_frame(source, &[], ctx, frame, rows)?;
        let b = rf.rows.last().expect("the iterated row");
        let cond = Scalar {
            sql: rf
                .conds
                .iter()
                .map(|c| format!("({c})"))
                .collect::<Vec<_>>()
                .join(" AND "),
            ty: ValueType::Bool,
        };
        let (cond_sql, from) = self.render(&cond, &rf.frame.rel);
        self.row_filter(b, &frame.keys, &from, &cond_sql)
    }

    /// The rows `from` has (aliased `f`), as a filter: a value set keyed by `keys`.
    fn row_filter(
        &mut self,
        b: &RowBinding,
        keys: &[Key],
        from: &str,
        cond_sql: &str,
    ) -> Result<CFilter> {
        // Matched on the columns that identify a row, and filters by all it has.
        let own: Vec<(Id, String)> = b
            .columns
            .iter()
            .filter(|(c, _)| b.identity.contains(c) || b.covers.contains(c))
            .cloned()
            .collect();
        let columns: Vec<Id> = own.iter().map(|(c, _)| c.clone()).collect();
        let Some(table) = columns.first().and_then(|c| self.table_of(c)) else {
            return Err(CompileError::Unsupported(
                "a table of only new columns as a filter".into(),
            ));
        };
        let mut select: Vec<String> = keys
            .iter()
            .map(|k| format!("f.{0} AS {0}", k.name))
            .collect();
        for (i, (_, n)) in own.iter().enumerate() {
            select.push(format!("f.{n} AS v{i}"));
        }
        let sql = format!(
            "SELECT DISTINCT {} FROM {from}{}",
            select.join(", "),
            if cond_sql.is_empty() {
                String::new()
            } else {
                format!(" WHERE {cond_sql}")
            }
        );
        let set = self.add_cte(sql, Vec::new());
        Ok(CFilter {
            table,
            columns: b.covers.clone(),
            pred: Pred::InSet {
                set,
                columns: columns.into_iter().zip(0..).collect(),
                identity: b.identity.clone(),
                keys: keys.to_vec(),
                gap: None,
            },
            query: false,
            read_in: None,
            lookups: None,
        })
    }

    /// The rows of a table expression joined to the frame: a frame with a row per outer
    /// row and iterated row, the bindings that read them, and the FILTER conditions
    /// that need the frame (unrendered SQL; row-level ones are already applied).
    fn row_frame(
        &mut self,
        source: &TableExpr,
        exprs: &[&Bound],
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<RowFrame> {
        let mut conds: Vec<&Bound> = Vec::new();
        let mut cur = source;
        while let TableExpr::Filter { source, condition } = cur {
            conds.push(condition);
            cur = source;
        }
        // The rows are read in their own context (ALLSELECTED drops the keys); the
        // expression is evaluated in the outer one.
        let selected = unselect(self.model, cur, ctx);
        let (cur, rows_ctx) = match &selected {
            Some((t, c)) => (t, c),
            None => (cur, ctx),
        };
        // KEEPFILTERS: its source's rows, which narrow the filters they meet.
        if let TableExpr::Keep { source } = cur {
            let mut rf = self.row_frame(source, exprs, rows_ctx, frame, rows)?;
            if let Some(r) = rf.rows.last_mut() {
                r.keep = true;
            }
            for c in conds {
                let s = self.scalar(c, ctx, &rf.frame, &rf.rows)?;
                rf.conds.push(bool_of(&(s.sql, s.ty)));
            }
            return Ok(rf);
        }
        // CALCULATETABLE: its source's rows read in the context its filters make (the
        // current rows transitioned); FILTERs around it test them in this one.
        if let TableExpr::CalculateTable { source, filters } = cur {
            let inner = self.calculate_ctx(ctx, filters, frame, rows)?;
            let mut rf = self.row_frame(source, exprs, &inner, frame, &spent(rows))?;
            // Outside it, the current rows are as they were.
            for (r, own) in rf.rows.iter_mut().zip(rows) {
                r.spent = own.spent;
            }
            for c in conds {
                let s = self.scalar(c, ctx, &rf.frame, &rf.rows)?;
                rf.conds.push(bool_of(&(s.sql, s.ty)));
            }
            return Ok(rf);
        }
        match cur {
            // A table variable: the rows it had where it was defined, joined to the rows
            // of that frame this one comes from.
            TableExpr::Var { name, .. } => {
                let mut related = Vec::new();
                for x in exprs.iter().chain(&conds) {
                    related_refs(x, &mut related);
                }
                let (cte, mut binding, keys) = self.var_rows(name, &related)?;
                // Its own column names each time: the frame may already have a row of it.
                let mut select: Vec<String> = keys.iter().map(|k| k.name.clone()).collect();
                for n in binding.names() {
                    let new = self.fresh("r");
                    select.push(format!("{n} AS {new}"));
                    binding.rename(&n, &new);
                }
                if select.is_empty() {
                    select.push("one".into());
                }
                let rows_name = self.fresh("rows");
                self.ctes.push(CteDef {
                    name: rows_name.clone(),
                    sql: format!("SELECT {} FROM {cte}", select.join(", ")),
                    keys: Vec::new(),
                });
                let keys: Vec<String> = keys.into_iter().map(|k| k.name).collect();
                return self.join_rows(&rows_name, &keys, binding, conds, ctx, frame, rows);
            }
            // GENERATE: the right table's rows over the left one's frame, then the two
            // rows as one.
            TableExpr::Generate {
                left,
                right,
                per_row,
            } => {
                let mut related: Vec<&Bound> = exprs.to_vec();
                related.extend(&conds);
                let l = self.row_frame(left, &related, ctx, frame, rows)?;
                let left_row = l.rows.last().cloned().expect("the left row");
                // CROSSJOIN's right table doesn't see the left one's row.
                let seen = if *per_row { l.rows.as_slice() } else { rows };
                let mut rf = self.row_frame(right, &related, ctx, &l.frame, seen)?;
                let right_row = rf.rows.pop().expect("the right row");
                rf.conds.extend(l.conds);
                rf.rows.truncate(rows.len());
                rf.rows.push(left_row.with(right_row));
                return self.add_columns(rf, Vec::new(), false, None, conds, ctx, frame, rows);
            }
            TableExpr::AddColumns { source, cols } | TableExpr::SelectColumns { source, cols } => {
                let mut related: Vec<&Bound> = cols.iter().map(|(_, x)| x).collect();
                if matches!(cur, TableExpr::AddColumns { .. }) {
                    related.extend(exprs);
                    related.extend(&conds);
                }
                let rf = self.row_frame(source, &related, ctx, frame, rows)?;
                let mut added = Vec::new();
                for (name, x) in cols {
                    let v = self.scalar(x, ctx, &rf.frame, &rf.rows)?;
                    let lineage = match x {
                        Bound::Column { column, .. } => Some(column.clone()),
                        _ => None,
                    };
                    added.push((charted_dax::bind::ext_key(name), v, lineage));
                }
                let only = matches!(cur, TableExpr::SelectColumns { .. });
                return self.add_columns(rf, added, only, None, conds, ctx, frame, rows);
            }
            TableExpr::Summarize { source, group } => {
                let refs: Vec<Bound> = group
                    .iter()
                    .map(|(t, c)| Bound::Related {
                        table: t.clone(),
                        column: c.clone(),
                    })
                    .collect();
                let rf =
                    self.row_frame(source, &refs.iter().collect::<Vec<_>>(), ctx, frame, rows)?;
                let mut values = Vec::new();
                for r in &refs {
                    values.push(self.scalar(r, ctx, &rf.frame, &rf.rows)?);
                }
                let base = rf.rows.last().map(|b| b.table.clone()).unwrap_or_default();
                let rel = rf.frame.rel.clone();
                let combined = Scalar {
                    sql: values
                        .iter()
                        .map(|v| v.sql.clone())
                        .chain(rf.conds.iter().cloned())
                        .collect(),
                    ty: ValueType::Number,
                };
                let (_, from) = self.render(&combined, &rel);
                let keys: Vec<String> = frame.keys.iter().map(|k| k.name.clone()).collect();
                let mut select: Vec<String> =
                    keys.iter().map(|k| format!("f.{k} AS {k}")).collect();
                let mut binding = RowBinding {
                    table: base,
                    also: Vec::new(),
                    spent: false,
                    apart: Vec::new(),
                    matched: Vec::new(),
                    keep: false,
                    columns: Vec::new(),
                    identity: group.iter().map(|(_, c)| c.clone()).collect(),
                    covers: group.iter().map(|(_, c)| c.clone()).collect(),
                    ext_types: Vec::new(),
                    related: Vec::new(),
                };
                for ((_, c), v) in group.iter().zip(&values) {
                    let n = self.fresh("r");
                    select.push(format!("{} AS {n}", self.render(v, &rel).0));
                    binding.columns.push((c.clone(), n));
                }
                let wh: Vec<String> = rf
                    .conds
                    .iter()
                    .map(|c| {
                        self.render(
                            &Scalar {
                                sql: c.clone(),
                                ty: ValueType::Bool,
                            },
                            &rel,
                        )
                        .0
                    })
                    .collect();
                let rows_name = self.fresh("rows");
                self.ctes.push(CteDef {
                    name: rows_name.clone(),
                    sql: format!(
                        "SELECT DISTINCT {} FROM {from}{}",
                        select.join(", "),
                        if wh.is_empty() {
                            String::new()
                        } else {
                            format!(" WHERE {}", wh.join(" AND "))
                        }
                    ),
                    keys: Vec::new(),
                });
                return self.join_rows(&rows_name, &keys, binding, conds, ctx, frame, rows);
            }
            TableExpr::SummarizeColumns {
                group,
                filters,
                cols,
            } => {
                let inner = self.calculate_ctx(ctx, filters, frame, rows)?;
                let mut tables: Vec<Id> = Vec::new();
                for (t, _) in group {
                    if !tables.contains(t) {
                        tables.push(t.clone());
                    }
                }
                let outer_rel = if frame.rel == "k" {
                    self.domain()?
                } else {
                    frame.rel.clone()
                };
                let keys: Vec<String> = frame.keys.iter().map(|k| k.name.clone()).collect();
                let mut select: Vec<String> =
                    keys.iter().map(|k| format!("o.{k} AS {k}")).collect();
                let mut from = format!("{outer_rel} AS o");
                let mut binding = RowBinding {
                    table: tables[0].clone(),
                    also: Vec::new(),
                    spent: false,
                    apart: Vec::new(),
                    matched: Vec::new(),
                    keep: false,
                    columns: Vec::new(),
                    identity: group.iter().map(|(_, c)| c.clone()).collect(),
                    covers: group.iter().map(|(_, c)| c.clone()).collect(),
                    ext_types: Vec::new(),
                    related: Vec::new(),
                };
                // Each table's visible combinations of its group columns, crossed.
                for (i, t) in tables.iter().enumerate() {
                    let cols_t: Vec<Id> = group
                        .iter()
                        .filter(|(x, _)| x == t)
                        .map(|(_, c)| c.clone())
                        .collect();
                    let f = self.value_set(t, &cols_t, &inner)?;
                    let Pred::InSet {
                        set,
                        keys: set_keys,
                        ..
                    } = &f.pred
                    else {
                        unreachable!("value sets")
                    };
                    let alias_s = format!("s{i}");
                    let on: Vec<String> = set_keys
                        .iter()
                        .map(|k| format!("{alias_s}.{0} IS NOT DISTINCT FROM o.{0}", k.name))
                        .collect();
                    from.push_str(&if on.is_empty() {
                        format!(" CROSS JOIN {} AS {alias_s}", self.ctes[*set].name)
                    } else {
                        format!(
                            " JOIN {} AS {alias_s} ON {}",
                            self.ctes[*set].name,
                            on.join(" AND ")
                        )
                    });
                    for (j, c) in cols_t.iter().enumerate() {
                        let n = self.fresh("r");
                        select.push(format!("{alias_s}.v{j} AS {n}"));
                        binding.columns.push((c.clone(), n));
                    }
                }
                let rows_name = self.fresh("rows");
                self.ctes.push(CteDef {
                    name: rows_name.clone(),
                    sql: format!("SELECT DISTINCT {} FROM {from}", select.join(", ")),
                    keys: Vec::new(),
                });
                if cols.is_empty() {
                    return self.join_rows(&rows_name, &keys, binding, conds, ctx, frame, rows);
                }
                let own = spent(rows);
                let rf =
                    self.join_rows(&rows_name, &keys, binding, Vec::new(), ctx, frame, &own)?;
                // Added columns in the group's filter context; rows where all are blank go.
                let mut added = Vec::new();
                for (name, x) in cols {
                    let v = self.scalar(x, &inner, &rf.frame, &rf.rows)?;
                    added.push((charted_dax::bind::ext_key(name), v, None));
                }
                let keep = added
                    .iter()
                    .map(|(_, v, _)| format!("({}) IS NOT NULL", v.sql))
                    .collect::<Vec<_>>()
                    .join(" OR ");
                return self.add_columns(rf, added, false, Some(keep), conds, ctx, frame, rows);
            }
            TableExpr::List(list) => {
                let names = cur.ext_names();
                let mut cells: Vec<Vec<Scalar>> = Vec::new();
                for r in list {
                    cells.push(
                        r.iter()
                            .map(|b| self.scalar(b, ctx, frame, rows))
                            .collect::<Result<Vec<_>>>()?,
                    );
                }
                let mut types = Vec::new();
                for i in 0..names.len() {
                    // An integer literal and a double (a measure, a blank) share a
                    // column as doubles. Anything else mixed is still rejected.
                    let numeric = |t: ValueType| t == ValueType::Number || t == ValueType::Integer;
                    // A blank is of the other values' type.
                    let known = cells.iter().find(|r| !untyped(&r[i].sql)).map(|r| r[i].ty);
                    for r in cells.iter_mut().filter(|r| untyped(&r[i].sql)) {
                        r[i].ty = known.unwrap_or(ValueType::Number);
                    }
                    let ty = if cells.iter().all(|r| numeric(r[i].ty)) {
                        if cells.iter().any(|r| r[i].ty == ValueType::Number) {
                            ValueType::Number
                        } else {
                            ValueType::Integer
                        }
                    } else {
                        let ty = cells.first().map_or(ValueType::Number, |r| r[i].ty);
                        if cells.iter().any(|r| r[i].ty != ty) {
                            return Err(CompileError::Unsupported(format!(
                                "a table column of values of different types ({})",
                                names[i]
                            )));
                        }
                        ty
                    };
                    if ty == ValueType::Number {
                        for r in &mut cells {
                            if r[i].ty == ValueType::Integer {
                                r[i].sql = format!("CAST({} AS DOUBLE)", r[i].sql);
                                r[i].ty = ValueType::Number;
                            }
                        }
                    }
                    types.push(ty);
                }
                let rel = if frame.rel == "k" {
                    self.domain()?
                } else {
                    frame.rel.clone()
                };
                let combined = Scalar {
                    sql: cells.iter().flatten().map(|c| c.sql.clone()).collect(),
                    ty: ValueType::Number,
                };
                let (_, from) = self.render(&combined, &rel);
                let keys: Vec<String> = frame.keys.iter().map(|k| k.name.clone()).collect();
                let outs: Vec<String> = names.iter().map(|_| self.fresh("r")).collect();
                let place = self.fresh("rid");
                let selects: Vec<String> = cells
                    .iter()
                    .enumerate()
                    .map(|(i, r)| {
                        let vals: Vec<String> = r
                            .iter()
                            .zip(&outs)
                            .map(|(c, n)| format!("{} AS {n}", self.render(c, &rel).0))
                            .chain([format!("{i} AS {place}")])
                            .collect();
                        format!(
                            "SELECT {}{} FROM {from}",
                            keys.iter()
                                .map(|k| format!("f.{k} AS {k}, "))
                                .collect::<String>(),
                            vals.join(", ")
                        )
                    })
                    .collect();
                let sql = if selects.is_empty() {
                    // No rows: the columns, and nothing in them.
                    format!(
                        "SELECT {}{} FROM {from} WHERE false",
                        keys.iter()
                            .map(|k| format!("f.{k} AS {k}, "))
                            .collect::<String>(),
                        outs.iter()
                            .chain([&place])
                            .map(|n| format!("NULL AS {n}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                } else {
                    selects.join(" UNION ALL ")
                };
                let rows_name = self.fresh("rows");
                self.ctes.push(CteDef {
                    name: rows_name.clone(),
                    sql,
                    keys: Vec::new(),
                });
                let binding = RowBinding {
                    table: String::new(),
                    also: Vec::new(),
                    spent: false,
                    apart: vec![place],
                    matched: Vec::new(),
                    keep: false,
                    columns: names
                        .iter()
                        .zip(&outs)
                        .map(|(n, o)| (charted_dax::bind::ext_key(n), o.clone()))
                        .collect(),
                    identity: Vec::new(),
                    covers: Vec::new(),
                    ext_types: names
                        .iter()
                        .zip(&types)
                        .map(|(n, t)| (charted_dax::bind::ext_key(n), *t))
                        .collect(),
                    related: Vec::new(),
                };
                return self.join_rows(&rows_name, &keys, binding, conds, ctx, frame, rows);
            }
            TableExpr::Calendar { start, end } | TableExpr::GenerateSeries { start, end, .. } => {
                let a = self.scalar(start, ctx, frame, rows)?;
                let b = self.scalar(end, ctx, frame, rows)?;
                let step = match cur {
                    TableExpr::GenerateSeries { step, .. } => {
                        Some(self.scalar(step, ctx, frame, rows)?)
                    }
                    _ => None,
                };
                let rel = if frame.rel == "k" {
                    self.domain()?
                } else {
                    frame.rel.clone()
                };
                let combined = Scalar {
                    sql: [a.sql.clone(), b.sql.clone()]
                        .into_iter()
                        .chain(step.iter().map(|x| x.sql.clone()))
                        .collect(),
                    ty: ValueType::Number,
                };
                let (_, from) = self.render(&combined, &rel);
                let (asql, _) = self.render(&a, &rel);
                let (bsql, _) = self.render(&b, &rel);
                let keys: Vec<String> = frame.keys.iter().map(|k| k.name.clone()).collect();
                let n = self.fresh("r");
                let (name, ty, sql) = match &step {
                    None => (
                        "Date",
                        ValueType::Date,
                        format!(
                            "SELECT {}CAST(unnest(generate_series(CAST({} AS TIMESTAMP), CAST({} AS TIMESTAMP), INTERVAL 1 DAY)) AS DATE) AS {n} FROM {from}",
                            keys.iter()
                                .map(|k| format!("f.{k} AS {k}, "))
                                .collect::<String>(),
                            date_sql(&(asql, a.ty)),
                            date_sql(&(bsql, b.ty)),
                        ),
                    ),
                    Some(st) => {
                        let (ssql, _) = self.render(st, &rel);
                        let (a, b, st) = (
                            format!("CAST({asql} AS DOUBLE)"),
                            format!("CAST({bsql} AS DOUBLE)"),
                            format!("CAST({ssql} AS DOUBLE)"),
                        );
                        (
                            "Value",
                            ValueType::Number,
                            format!(
                                "SELECT {}x.a + x.i * x.s AS {n} FROM (SELECT f.*, {a} AS a, {st} AS s, unnest(range(0, CAST(floor(({b} - {a}) / {st} + 1e-9) AS BIGINT) + 1)) AS i FROM {from} WHERE {st} > 0) AS x",
                                keys.iter()
                                    .map(|k| format!("x.{k} AS {k}, "))
                                    .collect::<String>(),
                            ),
                        )
                    }
                };
                let rows_name = self.fresh("rows");
                self.ctes.push(CteDef {
                    name: rows_name.clone(),
                    sql,
                    keys: Vec::new(),
                });
                let key = charted_dax::bind::ext_key(name);
                let binding = RowBinding {
                    table: String::new(),
                    also: Vec::new(),
                    spent: false,
                    apart: vec![n.clone()],
                    matched: Vec::new(),
                    keep: false,
                    columns: vec![(key.clone(), n)],
                    identity: Vec::new(),
                    covers: Vec::new(),
                    ext_types: vec![(key, ty)],
                    related: Vec::new(),
                };
                return self.join_rows(&rows_name, &keys, binding, conds, ctx, frame, rows);
            }
            _ => {}
        }
        // TOPN: its source's rows per row of the frame, ranked within each.
        if let TableExpr::TopN { n, source, order } = cur {
            return self.top_rows(n, source, order, exprs, conds, ctx, frame, rows);
        }
        // A time-intelligence table: the dates of its set, per row of the frame.
        if let TableExpr::Dates { table, column, op } = cur {
            let f = self.date_set(table, column, op, rows_ctx, frame, rows)?;
            let Pred::InSet { set, keys, .. } = &f.pred else {
                unreachable!("date sets are value sets")
            };
            let reach: Vec<String> = keys.iter().map(|k| k.name.clone()).collect();
            let n = self.fresh("r");
            let mut select = reach.clone();
            select.push(format!("v0 AS {n}"));
            let rows_name = self.fresh("rows");
            let sql = format!(
                "SELECT DISTINCT {} FROM {}",
                select.join(", "),
                self.ctes[*set].name
            );
            self.ctes.push(CteDef {
                name: rows_name.clone(),
                sql,
                keys: Vec::new(),
            });
            let binding = RowBinding {
                table: table.clone(),
                also: Vec::new(),
                spent: false,
                apart: Vec::new(),
                matched: Vec::new(),
                keep: false,
                columns: vec![(column.clone(), n)],
                identity: vec![column.clone()],
                covers: vec![column.clone()],
                ext_types: Vec::new(),
                related: Vec::new(),
            };
            return self.join_rows(&rows_name, &reach, binding, conds, ctx, frame, rows);
        }
        let (t, cols, apply_ctx) = match cur {
            TableExpr::Table(t) => (t.clone(), None, true),
            TableExpr::Values { table, columns } => (
                table.clone(),
                Some(whole_table_columns(self.model, table, columns)),
                true,
            ),
            TableExpr::All { table, columns } => (
                table.clone(),
                if columns.is_empty() {
                    None
                } else {
                    Some(columns.clone())
                },
                false,
            ),
            TableExpr::List(_) => {
                return Err(CompileError::Unsupported(
                    "iterating a list of values".into(),
                ));
            }
            _ => unreachable!("other tables were handled above"),
        };
        let tab = table(self.model, &t)?;
        // A whole row has every column, identified by the table's key column when it
        // has one; VALUES and ALL of columns have just those.
        let (cols, identity): (Vec<Id>, Vec<Id>) = match cols {
            Some(c) => (c.clone(), c),
            None => {
                let all: Vec<Id> = tab.columns.iter().map(|c| c.id.clone()).collect();
                match tab.columns.iter().find(|c| c.is_key) {
                    Some(k) => (all, vec![k.id.clone()]),
                    None => (all.clone(), all),
                }
            }
        };
        let mut related = Vec::new();
        for a in exprs {
            related_refs(a, &mut related);
        }
        for c in &conds {
            related_refs(c, &mut related);
        }
        let extra: Vec<Id> = related.iter().map(|(tb, _)| tb.clone()).collect();
        let (keys, mut preds, from, _) = self.scope(&t, rows_ctx, &extra, apply_ctx)?;
        // The context's keys that reach this table join the rows to the frame: each is a
        // column of the frame, though not always one that tells its rows apart.
        let reach_keys = keys;
        let mut binding = RowBinding {
            table: t.clone(),
            also: Vec::new(),
            spent: false,
            apart: Vec::new(),
            matched: Vec::new(),
            keep: false,
            columns: Vec::new(),
            identity,
            covers: cols.clone(),
            ext_types: Vec::new(),
            related: Vec::new(),
        };
        let mut select: Vec<String> = Vec::new();
        for (k, e) in &reach_keys {
            select.push(format!("{e} AS {}", k.name));
        }
        for c in &cols {
            // A calculated column not computed yet (the one being added) can't be read.
            let sql = match self.column_sql(&t, c) {
                Ok((sql, _)) => sql,
                Err(_)
                    if tab
                        .column(c)
                        .is_some_and(|x| matches!(x.kind, ColumnKind::Calculated { .. })) =>
                {
                    continue;
                }
                Err(e) => return Err(e),
            };
            let n = self.fresh("r");
            select.push(format!("{sql} AS {n}"));
            binding.columns.push((c.clone(), n));
        }
        for (rt, rc) in &related {
            let n = self.fresh("r");
            select.push(format!("{} AS {n}", self.column_sql(rt, rc)?.0));
            binding.related.push(((rt.clone(), rc.clone()), n));
        }
        // Row-level FILTER conditions apply here; others after the frame is built.
        let mut later: Vec<&Bound> = Vec::new();
        for c in conds {
            if row_local(c, &t) {
                preds.push(bool_of(&self.row(c, None)?));
            } else {
                later.push(c);
            }
        }
        let rows_name = self.fresh("rows");
        let rows_sql = if matches!(cur, TableExpr::Table(_)) {
            let wh = if preds.is_empty() {
                String::new()
            } else {
                format!(" WHERE {}", preds.join(" AND "))
            };
            // The rowid keeps duplicate rows apart; DISTINCT undoes repeats from joins.
            let rid = self.fresh("rid");
            select.push(format!("{}.rowid AS {rid}", alias(self.model, &t)));
            // Without a key column, rows may be alike in every column.
            if !tab.columns.iter().any(|c| c.is_key) {
                binding.apart.push(rid);
            }
            format!("SELECT DISTINCT {} FROM {from}{wh}", select.join(", "))
        } else {
            // VALUES and ALL include the blank member.
            self.distinct_with_blank(&select.join(", "), &t, &from, &preds)?
        };
        self.ctes.push(CteDef {
            name: rows_name.clone(),
            sql: rows_sql,
            keys: Vec::new(),
        });
        let reach: Vec<String> = reach_keys.into_iter().map(|(k, _)| k.name).collect();
        self.join_rows(&rows_name, &reach, binding, later, ctx, frame, rows)
    }

    /// The keys that relate a row to its rows of other tables, blank where the table lacks
    /// the key: SQL over `rel`, which has the row's columns, and the frame column for each.
    fn match_keys(&mut self, b: &mut RowBinding, rel: &str) -> Result<Vec<(String, String)>> {
        let mut out = Vec::new();
        b.matched.clear();
        for x in self
            .model
            .relationships
            .iter()
            .filter(|r| r.active)
            .flat_map(to_one)
        {
            let ours = *x.many == b.table || b.also.contains(x.many);
            let Some((_, column)) = b.columns.iter().find(|(c, _)| c == x.many_column) else {
                continue;
            };
            if !ours || self.timed_key(x.many, x.many_column, x.one) {
                continue;
            }
            let own = format!("{rel}.{column}");
            let one = table(self.model, x.one)?;
            let key = self.column_as(x.one, x.one_column, "mk")?;
            let name = self.fresh("mk");
            out.push((
                format!(
                    "(CASE WHEN EXISTS (SELECT 1 FROM {} AS mk WHERE {key} = {own}) THEN {own} END)",
                    ident(&one.source)
                ),
                name.clone(),
            ));
            b.matched.push((
                x.many_column.clone(),
                x.one.clone(),
                x.one_column.clone(),
                name,
            ));
        }
        Ok(out)
    }

    /// The frame of an iterated rows CTE: each outer frame row joined to its rows (on
    /// the frame keys in `reach`), with the conditions that need the frame.
    #[allow(clippy::too_many_arguments)]
    fn join_rows(
        &mut self,
        rows_name: &str,
        reach: &[String],
        mut binding: RowBinding,
        later: Vec<&Bound>,
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<RowFrame> {
        let t = binding.table.clone();
        // The new frame: outer frame rows joined to the iterated rows.
        let row_cols = binding.names();
        let join = if reach.is_empty() {
            format!("CROSS JOIN {rows_name} AS r")
        } else {
            format!(
                "JOIN {rows_name} AS r ON {}",
                reach
                    .iter()
                    .map(|k| format!("o.{k} IS NOT DISTINCT FROM r.{k}"))
                    .collect::<Vec<_>>()
                    .join(" AND ")
            )
        };
        // At the top level the frame is the key domain (`k` itself depends on this).
        let outer_rel = if frame.rel == "k" {
            self.domain()?
        } else {
            frame.rel.clone()
        };
        let frame_name = self.fresh("frame");
        // The outer frame's columns (keys and outer rows' values) carry over.
        let mut fsel = vec!["o.*".to_string()];
        fsel.extend(row_cols.iter().map(|c| format!("r.{c}")));
        for (sql, name) in self.match_keys(&mut binding, "r")? {
            fsel.push(format!("{sql} AS {name}"));
        }
        let fsel = fsel.join(", ");
        self.ctes.push(CteDef {
            name: frame_name.clone(),
            sql: format!("SELECT {fsel} FROM {outer_rel} AS o {join}"),
            keys: Vec::new(),
        });
        let mut inner_keys = frame.keys.clone();
        for (c, n) in binding
            .columns
            .iter()
            .filter(|(c, _)| binding.identity.contains(c))
        {
            inner_keys.push(Key {
                name: n.clone(),
                table: t.clone(),
                column: c.clone(),
            });
        }
        // Not a column to filter by, only what tells the frame's rows apart.
        for n in &binding.apart {
            if !inner_keys.iter().any(|k| k.name == *n) {
                inner_keys.push(Key {
                    name: n.clone(),
                    table: String::new(),
                    column: String::new(),
                });
            }
        }
        let inner_frame = Frame {
            rel: frame_name.clone(),
            keys: inner_keys,
        };
        let mut inner_rows = rows.to_vec();
        inner_rows.push(binding);
        // Conditions with measures filter the frame rows.
        let mut conds_sql = Vec::new();
        for c in later {
            let s = self.scalar(c, ctx, &inner_frame, &inner_rows)?;
            conds_sql.push(bool_of(&(s.sql, s.ty)));
        }
        Ok(RowFrame {
            frame: inner_frame,
            rows: inner_rows,
            conds: conds_sql,
        })
    }

    /// An aggregate's value (for PERCENTILE, the sorted list of values).
    fn aggregate_scalar(
        &mut self,
        func: AggFunc,
        source: &TableExpr,
        arg: Option<&Bound>,
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<Scalar> {
        let base = source.table().cloned().unwrap_or_default();
        let local = |b: &Bound| row_local(b, &base);
        let pure = arg.is_none_or(local) && {
            let mut ok = true;
            let mut t = source;
            while let TableExpr::Filter { source, condition } = t {
                ok &= local(condition);
                t = source;
            }
            // Date sets are per frame row: they always take the frame path.
            ok && matches!(
                t,
                TableExpr::Table(_)
                    | TableExpr::Values { .. }
                    | TableExpr::All { .. }
                    | TableExpr::AllSelected { .. }
            )
        };
        if pure {
            self.simple_aggregate(func, source, arg, ctx)
        } else {
            match arg {
                Some(a) => self.iterate(func, source, a, ctx, frame, rows),
                // COUNTROWS: count the rows that pass.
                None => self.iterate(
                    AggFunc::Count,
                    source,
                    &Bound::Number(1.0),
                    ctx,
                    frame,
                    rows,
                ),
            }
        }
    }

    /// Lowers a value in a filter context, over a frame. Every part of a formula comes
    /// through here, so it stops at the first that is too large.
    fn scalar(
        &mut self,
        b: &Bound,
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<Scalar> {
        let out = self.any_scalar(b, ctx, frame, rows)?;
        if out.sql.len() <= SHARED_SQL {
            return Ok(out);
        }
        match self.shared(&out, frame) {
            Some(short) => Ok(short),
            None if out.sql.len() > MAX_SQL => Err(CompileError::TooLarge),
            None => Ok(out),
        }
    }

    /// A long value as a CTE with one row per key of the frame, read by name. Its SQL is
    /// otherwise written wherever the value is used, and arithmetic alone writes its
    /// operands twice, so formulas that build on one another double at every step.
    ///
    /// None where the keys don't settle the value: it reads something else of the frame, is
    /// random, or carries the error that `try_sql` looks for.
    fn shared(&mut self, s: &Scalar, frame: &Frame) -> Option<Scalar> {
        let gap = string(DATE_SHIFT_GAP);
        if s.sql.contains(&gap) || s.sql.contains("random(") || s.sql.contains("uuid(") {
            return None;
        }
        let keys: Vec<String> = frame.keys.iter().map(|k| k.name.clone()).collect();
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let settled = s.sql.match_indices("f.").all(|(i, _)| {
            let inside = s.sql[..i].chars().next_back().is_some_and(word);
            let rest = &s.sql[i + 2..];
            let name = &rest[..rest.find(|c| !word(c)).unwrap_or(rest.len())];
            inside || keys.iter().any(|k| k == name)
        });
        if !settled {
            return None;
        }
        // It may fail where the formula wouldn't have used it (a branch not taken), so the
        // failure waits until it is read.
        let rel = if frame.rel == "k" {
            // The top frame comes last: this is the same rows.
            self.domain().ok()?
        } else {
            frame.rel.clone()
        };
        let (sql, from) = self.render(s, &rel);
        let value = tried(&sql).ok()?;
        let mut select: Vec<String> = keys.iter().map(|k| format!("f.{k} AS {k}")).collect();
        select.push(format!("any_value({value}) AS v"));
        let mut sql = format!("SELECT {} FROM {from}", select.join(", "));
        if !keys.is_empty() {
            let by: Vec<String> = keys.iter().map(|k| format!("f.{k}")).collect();
            sql.push_str(&format!(" GROUP BY {}", by.join(", ")));
        }
        let n = self.add_cte(sql, keys);
        self.ctes[n].name = format!("once{n}");
        Some(Scalar {
            sql: format!(
                "(CASE WHEN \u{1}{n}\u{1} IS NULL THEN error('A part of this formula can''t be worked out.') ELSE \u{1}{n}\u{1}.v END)"
            ),
            ty: s.ty,
        })
    }

    fn any_scalar(
        &mut self,
        b: &Bound,
        ctx: &Ctx,
        frame: &Frame,
        rows: &[RowBinding],
    ) -> Result<Scalar> {
        let lit = |sql: String, ty| Ok(Scalar { sql, ty });
        match b {
            Bound::Number(n) => lit(number(*n), ValueType::Number),
            Bound::Whole(n) => lit(format!("CAST({n} AS BIGINT)"), ValueType::Integer),
            Bound::Text(s) => lit(string(s), ValueType::Text),
            Bound::Bool(v) => lit(v.to_string().to_uppercase(), ValueType::Bool),
            Bound::Blank => lit("NULL".into(), ValueType::Number),
            Bound::Column { table, column } => {
                let name = rows
                    .iter()
                    .rev()
                    .find_map(|r| r.columns.iter().find(|(c, _)| c == column))
                    .map(|(_, n)| n.clone())
                    .ok_or_else(|| {
                        CompileError::Unsupported(
                            "this column reference outside the iterated columns".into(),
                        )
                    })?;
                lit(
                    format!("f.{name}"),
                    ValueType::of(self.column_type(table, column)),
                )
            }
            // The ids from the top of the hierarchy down to the row's, by a recursive
            // walk down from the top rows: those with no parent, and those whose parent
            // isn't a row (the parent then heads the path, as in Power BI). Rows a walk
            // never reaches are in a loop: an error, as in Power BI.
            Bound::Path { table, id, parent } => {
                let row_id = rows
                    .iter()
                    .rev()
                    .find_map(|r| r.columns.iter().find(|(c, _)| c == id))
                    .map(|(_, n)| format!("f.{n}"))
                    .ok_or_else(|| {
                        CompileError::Unsupported("PATH outside a row of its table".into())
                    })?;
                let (_, _, from, _) = self.scope(table, &Ctx::default(), &[], false)?;
                let (ids, ty) = self.column_sql(table, id)?;
                let (pars, pty) = self.column_sql(table, parent)?;
                let none = if pty == ValueType::Text {
                    "coalesce(par, '') = ''"
                } else {
                    "par IS NULL"
                };
                let text = |x: &str, t| text_sql(&(x.to_string(), t));
                let name = self.fresh("path");
                self.ctes.push(CteDef {
                    name: name.clone(),
                    sql: format!(
                        "WITH RECURSIVE b AS (SELECT DISTINCT {ids} AS id, {pars} AS par FROM {from} WHERE {ids} IS NOT NULL), \
                         up AS (SELECT id, CASE WHEN {none} THEN {tid} ELSE {tpar} || '|' || {tid} END AS path, 1 AS d \
                         FROM b WHERE {none} OR par NOT IN (SELECT id FROM b) \
                         UNION SELECT b.id, up.path || '|' || {bid}, up.d + 1 FROM b JOIN up ON b.par = up.id WHERE up.d < 100000) \
                         SELECT id, min(path) AS path FROM up GROUP BY id",
                        tid = text("id", ty),
                        tpar = text("par", pty),
                        bid = text("b.id", ty),
                    ),
                    keys: Vec::new(),
                });
                let message = string(&path_loop(self.model, table, id, parent));
                lit(
                    format!(
                        "(CASE WHEN {row_id} IS NULL THEN NULL ELSE coalesce((SELECT p.path FROM {name} AS p WHERE p.id = {row_id}), error({message})) END)"
                    ),
                    ValueType::Text,
                )
            }
            Bound::Ext { name } => {
                let key = charted_dax::bind::ext_key(name);
                let (col, ty) = rows
                    .iter()
                    .rev()
                    .find_map(|r| {
                        let n = r.columns.iter().find(|(c, _)| c == &key)?;
                        let ty = r.ext_types.iter().find(|(c, _)| c == &key).map(|(_, t)| *t);
                        Some((n.1.clone(), ty.unwrap_or(ValueType::Number)))
                    })
                    .ok_or_else(|| {
                        CompileError::Field(format!("there's no column [{name}] here"))
                    })?;
                lit(format!("f.{col}"), ty)
            }
            Bound::Earlier { table, column, n } => {
                let name = rows
                    .iter()
                    .rev()
                    .filter(|r| &r.table == table)
                    .nth(*n)
                    .and_then(|r| r.columns.iter().find(|(c, _)| c == column))
                    .map(|(_, n)| n.clone())
                    .ok_or_else(|| {
                        CompileError::Unsupported("this EARLIER outside its row contexts".into())
                    })?;
                lit(
                    format!("f.{name}"),
                    ValueType::of(self.column_type(table, column)),
                )
            }
            Bound::Related { table, column } => {
                let r = rows
                    .last()
                    .ok_or_else(|| CompileError::Field("RELATED needs a row context".into()))?;
                let name = if &r.table == table {
                    r.columns
                        .iter()
                        .find(|(c, _)| c == column)
                        .map(|(_, n)| n.clone())
                } else {
                    r.related
                        .iter()
                        .find(|((t, c), _)| t == table && c == column)
                        .map(|(_, n)| n.clone())
                };
                let name =
                    name.ok_or_else(|| CompileError::Unsupported("this RELATED lookup".into()))?;
                lit(
                    format!("f.{name}"),
                    ValueType::of(self.column_type(table, column)),
                )
            }
            Bound::Measure { measure, .. } => self.measure(measure, ctx, frame, rows),
            Bound::Var(name) => self
                .vars
                .iter()
                .rev()
                .find(|(n, _)| n == name)
                .map(|(_, s)| s.clone())
                .ok_or_else(|| CompileError::Field(format!("unknown variable {name}"))),
            Bound::Let { name, value, body } => {
                let v = self.scalar(value, ctx, frame, rows)?;
                self.vars.push((name.clone(), v));
                let out = self.scalar(body, ctx, frame, rows);
                self.vars.pop();
                out
            }
            Bound::LetTable { name, value, body } => {
                self.table_vars.push(TableVar {
                    name: name.clone(),
                    value: value.clone(),
                    ctx: ctx.clone(),
                    frame: frame.clone(),
                    rows: rows.to_vec(),
                    vars: self.vars.clone(),
                    made: Vec::new(),
                });
                let out = self.scalar(body, ctx, frame, rows);
                self.table_vars.pop();
                out
            }
            Bound::ConcatX {
                source,
                expr,
                delimiter,
                order,
            } => self.concat_x(
                source,
                expr,
                delimiter,
                order.as_ref().map(|(o, asc)| (&**o, *asc)),
                ctx,
                frame,
                rows,
            ),
            Bound::Rank {
                source,
                expr,
                value,
                ascending,
                dense,
            } => self.rank(
                source,
                expr,
                value.as_deref(),
                *ascending,
                *dense,
                ctx,
                frame,
                rows,
            ),
            Bound::Aggregate {
                func,
                source,
                arg,
                param,
            } => {
                let list =
                    self.aggregate_scalar(*func, source, arg.as_deref(), ctx, frame, rows)?;
                if !matches!(
                    func,
                    AggFunc::Median | AggFunc::PercentileInc | AggFunc::PercentileExc
                ) {
                    return Ok(list);
                }
                let k = match param.as_deref() {
                    Some(p) => self.scalar(p, ctx, frame, rows)?,
                    None => Scalar {
                        sql: "0.5".into(),
                        ty: ValueType::Number,
                    },
                };
                let k = if k.ty.is_date() {
                    serial_sql(&(k.sql, k.ty))
                } else {
                    k.sql
                };
                Ok(Scalar {
                    sql: percentile_sql(&list.sql, &k, *func == AggFunc::PercentileExc),
                    ty: ValueType::Number,
                })
            }
            Bound::Calculate { expr, filters } => {
                let c = self.calculate_ctx(ctx, filters, frame, rows)?;
                let scalar = self.scalar(expr, &c, frame, &spent(rows))?;
                Ok(self.guard_date_gaps(scalar, ctx, &c))
            }
            Bound::Call { func, args } => {
                let a = args
                    .iter()
                    .map(|x| self.scalar(x, ctx, frame, rows).map(|s| (s.sql, s.ty)))
                    .collect::<Result<Vec<_>>>()?;
                let (sql, ty) = call_sql(func, &a)?;
                lit(sql, ty)
            }
            Bound::Info {
                func,
                table,
                column,
                alternate,
            } => match func {
                InfoFunc::IsInScope => lit(
                    (column.as_ref().is_some_and(|c| {
                        ctx.keys
                            .iter()
                            .any(|k| &k.column == c && self.top_keys.contains(k))
                    }))
                    .to_string()
                    .to_uppercase(),
                    ValueType::Bool,
                ),
                InfoFunc::IsCrossFiltered => {
                    let reach = Reach::with(self.model, table, &ctx.use_rels);
                    let hit = ctx.keys.iter().any(|k| reach.reaches(table, &k.table))
                        || ctx.expanded.iter().any(|(t, _)| reach.reaches(table, t))
                        || ctx
                            .filters
                            .iter()
                            .any(|f| self.reaching(f, |t| reach.reaches(table, t)).is_some());
                    lit(hit.to_string().to_uppercase(), ValueType::Bool)
                }
                InfoFunc::IsFiltered => {
                    let hit = ctx.keys.iter().any(|k| {
                        &k.table == table && column.as_ref().is_none_or(|c| &k.column == c)
                    }) || ctx.filters.iter().any(|f| {
                        self.filter_tables(f).contains(table)
                            && column.as_ref().is_none_or(|c| f.columns.contains(c))
                    }) || ctx
                        .expanded
                        .iter()
                        .any(|(t, x)| t == table && column.as_ref().is_none_or(|c| c == x));
                    lit(hit.to_string().to_uppercase(), ValueType::Bool)
                }
                InfoFunc::SelectedValue | InfoFunc::HasOneValue | InfoFunc::Lookup => {
                    let col = column.clone().unwrap_or_default();
                    let ty = ValueType::of(self.column_type(table, &col));
                    // The visual's own key has its one value, unless it's the blank
                    // row, which the context may hide (Sales filtering Product both
                    // ways): that takes the general path below. LOOKUPVALUE checks the
                    // rows: its search may leave none.
                    // A filter or key the expression added may hide the value too.
                    let only_visual = ctx.keys.iter().all(|k| self.top_keys.contains(k))
                        && ctx.filters.iter().all(|f| self.top_filters.contains(f));
                    let own = ctx
                        .keys
                        .iter()
                        .find(|k| k.column == col)
                        .filter(|_| *func != InfoFunc::Lookup && only_visual)
                        .map(|k| k.name.clone());
                    let col_b = Bound::Column {
                        table: table.clone(),
                        column: col.clone(),
                    };
                    let n = self.simple_aggregate(
                        AggFunc::DistinctCount,
                        &TableExpr::Values {
                            table: table.clone(),
                            columns: vec![col.clone()],
                        },
                        Some(&col_b),
                        ctx,
                    )?;
                    let own_or = |general: String| match &own {
                        Some(k) => {
                            format!("(CASE WHEN f.{k} IS NOT NULL THEN f.{k} ELSE {general} END)")
                        }
                        None => general,
                    };
                    if *func == InfoFunc::HasOneValue {
                        let general = format!("coalesce({} = 1, FALSE)", n.sql);
                        return lit(
                            match &own {
                                Some(k) => format!("(f.{k} IS NOT NULL OR {general})"),
                                None => general,
                            },
                            ValueType::Bool,
                        );
                    }
                    let v = self.simple_aggregate(
                        AggFunc::Min,
                        &TableExpr::Table(table.clone()),
                        Some(&col_b),
                        ctx,
                    )?;
                    let alt = match alternate {
                        Some(a) => self.scalar(a, ctx, frame, rows)?,
                        None => Scalar {
                            sql: "NULL".into(),
                            ty,
                        },
                    };
                    let (parts, ty) = unify(&[(v.sql, ty), (alt.sql, alt.ty)]);
                    // LOOKUPVALUE: several values are an error (unless there's an
                    // alternate), as in Power BI.
                    let several = if *func == InfoFunc::Lookup && alternate.is_none() {
                        format!(
                            " WHEN {} > 1 THEN error('LOOKUPVALUE found more than one value')",
                            n.sql
                        )
                    } else {
                        String::new()
                    };
                    lit(
                        own_or(format!(
                            "(CASE WHEN {} = 1 THEN {}{several} ELSE {} END)",
                            n.sql, parts[0], parts[1]
                        )),
                        ty,
                    )
                }
            },
            Bound::Switch {
                value,
                cases,
                default,
            } => {
                let v = self.scalar(value, ctx, frame, rows)?;
                let v = (v.sql, v.ty);
                let mut whens = Vec::new();
                let mut thens = Vec::new();
                for (w, t) in cases {
                    let ws = self.scalar(w, ctx, frame, rows)?;
                    whens.push(if v.0 == "TRUE" {
                        bool_of(&(ws.sql, ws.ty))
                    } else {
                        eq_sql(&v, &(ws.sql, ws.ty))
                    });
                    let ts = self.scalar(t, ctx, frame, rows)?;
                    thens.push((ts.sql, ts.ty));
                }
                if let Some(d) = default {
                    let ds = self.scalar(d, ctx, frame, rows)?;
                    thens.push((ds.sql, ds.ty));
                }
                let (t, ty) = unify(&thens);
                let mut sql = String::from("(CASE");
                for (w, x) in whens.iter().zip(&t) {
                    sql.push_str(&format!(" WHEN {w} THEN {x}"));
                }
                if default.is_some() {
                    sql.push_str(&format!(" ELSE {}", t.last().unwrap()));
                }
                sql.push_str(" END)");
                lit(sql, ty)
            }
            Bound::In { value, list } => {
                let v = self.scalar(value, ctx, frame, rows)?;
                let v = (v.sql, v.ty);
                let mut parts = Vec::new();
                for item in list {
                    let s = self.scalar(item, ctx, frame, rows)?;
                    parts.push(eq_sql(&v, &(s.sql, s.ty)));
                }
                lit(format!("({})", parts.join(" OR ")), ValueType::Bool)
            }
            Bound::Unary { op, expr } => {
                let e = self.scalar(expr, ctx, frame, rows)?;
                let (sql, ty) = unary_sql(*op, &(e.sql, e.ty));
                lit(sql, ty)
            }
            Bound::Binary { op, left, right } => {
                let l = self.scalar(left, ctx, frame, rows)?;
                let r = self.scalar(right, ctx, frame, rows)?;
                let (sql, ty) = binary_sql(*op, &(l.sql, l.ty), &(r.sql, r.ty));
                lit(sql, ty)
            }
        }
    }
}

/// The expression behind a projection: a measure, or a summarised column.
fn projection_bound(p: &Projection) -> Result<Bound> {
    match (&p.field, p.aggregation) {
        (FieldRef::Measure { table, measure }, _) => Ok(Bound::Measure {
            table: table.clone(),
            measure: measure.clone(),
        }),
        (FieldRef::Column { table, column }, Some(a)) => Ok(Bound::Aggregate {
            func: match a {
                Aggregation::Sum => AggFunc::Sum,
                Aggregation::Average => AggFunc::Average,
                Aggregation::Min => AggFunc::Min,
                Aggregation::Max => AggFunc::Max,
                Aggregation::Count => AggFunc::Count,
                Aggregation::DistinctCount => AggFunc::DistinctCount,
            },
            source: TableExpr::Table(table.clone()),
            arg: Some(Box::new(Bound::Column {
                table: table.clone(),
                column: column.clone(),
            })),
            param: None,
        }),
        (FieldRef::Column { .. }, None) => Err(CompileError::Field(
            "a column used as a value needs an aggregation".into(),
        )),
    }
}

/// The value filters of a query as a filter on the columns of its `value_groups`: the
/// rows of those groups whose values pass.
fn value_set(c: &mut Compiler, q: &VisualQuery) -> Result<CFilter> {
    let plain = |f: &&QueryFilter| {
        matches!(f.field.field, FieldRef::Column { .. }) && f.field.aggregation.is_none()
    };
    let on_values: Vec<&QueryFilter> = q.filters.iter().filter(|f| !plain(f)).collect();
    // Groups without any value are left out below, as the visual leaves them out. A blank
    // that passes a filter is no reason to: then it is the visual's values that count.
    let blanks = on_values.iter().any(|f| keeps_blanks(&f.filter));
    let shown = if blanks { &q.values[..] } else { &[] };
    let sub = compile(
        c.model,
        c.catalog,
        &VisualQuery {
            groups: q.value_groups.clone(),
            values: (on_values.iter().map(|f| f.field.clone()))
                .chain(shown.iter().cloned())
                .collect(),
            filters: q.filters.iter().filter(plain).cloned().collect(),
            security: q.security.clone(),
            ..Default::default()
        },
    )?;
    let passes: Vec<String> = (on_values.iter().zip(&sub.value_types).enumerate())
        .filter_map(|(i, (f, ty))| value_predicate(&format!("r.v{i}"), *ty, &f.filter))
        .collect();
    let mut columns = Vec::new();
    for g in &q.value_groups {
        let FieldRef::Column { table: t, column } = &g.field else {
            return Err(CompileError::Field("only columns can be grouped by".into()));
        };
        columns.push((t.clone(), column.clone()));
    }
    let picks: Vec<String> = (0..columns.len())
        .map(|i| format!("r.g{i} AS v{i}"))
        .collect();
    let mut sql = format!("SELECT {} FROM ({}) AS r", picks.join(", "), sub.sql);
    if !passes.is_empty() {
        sql.push_str(&format!(" WHERE {}", passes.join(" AND ")));
    }
    let set = c.add_cte(sql, Vec::new());
    let ids: Vec<Id> = columns.iter().map(|(_, id)| id.clone()).collect();
    Ok(CFilter {
        table: columns[0].0.clone(),
        columns: ids.clone(),
        pred: Pred::InSet {
            set,
            columns: ids.iter().cloned().zip(0..).collect(),
            identity: ids,
            keys: Vec::new(),
            gap: None,
        },
        query: true,
        read_in: None,
        lookups: None,
    })
}

/// Whether a condition on a value can hold for a blank one.
fn keeps_blanks(kind: &FilterKind) -> bool {
    match kind {
        FilterKind::Basic { values, exclude } => *exclude || values.contains(&None),
        FilterKind::Advanced { conditions, .. } => conditions.iter().any(|c| {
            matches!(
                c.op,
                FilterOp::IsBlank | FilterOp::NotEquals | FilterOp::NotContains
            )
        }),
        _ => false,
    }
}

/// Whether a value passes a filter, as SQL. None for a filter that keeps everything.
fn value_predicate(sql: &str, ty: ValueType, kind: &FilterKind) -> Option<String> {
    match ty {
        ValueType::Text => predicate(sql, DataType::String, kind),
        ValueType::Bool => predicate(sql, DataType::Boolean, kind),
        ValueType::Date => predicate(sql, DataType::Date, kind),
        ValueType::DateTime => predicate(sql, DataType::DateTime, kind),
        _ => predicate(&format!("CAST({sql} AS DOUBLE)"), DataType::Double, kind),
    }
}

pub fn compile(model: &Model, catalog: &dyn Catalog, q: &VisualQuery) -> Result<Compiled> {
    // Keys: the groups, plus hidden sort-by columns that order them.
    let mut keys: Vec<Key> = Vec::new();
    let mut sort_keys: Vec<String> = Vec::new();
    for (i, p) in q.groups.iter().enumerate() {
        let FieldRef::Column { table: t, column } = &p.field else {
            return Err(CompileError::Field("only columns can be grouped by".into()));
        };
        let tab = table(model, t)?;
        let col = tab.column(column).ok_or_else(|| {
            CompileError::Field(format!(
                "a field refers to a missing column of '{}'",
                tab.name
            ))
        })?;
        keys.push(Key {
            name: format!("g{i}"),
            table: t.clone(),
            column: column.clone(),
        });
        sort_keys.push(match &col.sort_by {
            Some(by)
                if tab.column(by).is_some()
                    && !q.groups.iter().any(|g| {
                        g.field
                            == FieldRef::Column {
                                table: t.clone(),
                                column: by.clone(),
                            }
                    }) =>
            {
                format!("s{i}")
            }
            _ => format!("g{i}"),
        });
    }
    let n_groups = keys.len();
    for i in 0..n_groups {
        if sort_keys[i].starts_with('s') {
            let by = table(model, &keys[i].table)?
                .column(&keys[i].column)
                .and_then(|c| c.sort_by.clone())
                .unwrap_or_default();
            keys.push(Key {
                name: format!("s{i}"),
                table: keys[i].table.clone(),
                column: by,
            });
        }
    }

    let mut c = Compiler {
        model,
        catalog,
        ctes: Vec::new(),
        vars: Vec::new(),
        table_vars: Vec::new(),
        stack: Vec::new(),
        top_keys: keys.clone(),
        top_filters: Vec::new(),
        dom: None,
        dks: Vec::new(),
        counter: 0,
        security: Vec::new(),
    };

    // Column filters (Top N filters become value lists via a subquery); value filters
    // apply to the final rows.
    let mut filters: Vec<CFilter> = Vec::new();
    let mut value_filters: Vec<(Bound, &FilterKind)> = Vec::new();
    for (i, f) in q.filters.iter().enumerate() {
        match (&f.field.field, f.field.aggregation) {
            (FieldRef::Column { table: t, column }, None) => match &f.filter {
                FilterKind::TopN { count, bottom, by } => {
                    let others: Vec<QueryFilter> = q
                        .filters
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| *j != i)
                        .map(|(_, f)| f.clone())
                        .collect();
                    let sub = compile(
                        model,
                        catalog,
                        &VisualQuery {
                            groups: vec![f.field.clone()],
                            values: vec![by.clone()],
                            filters: others,
                            value_groups: q.value_groups.clone(),
                            order: Vec::new(),
                            limit: None,
                            keys: false,
                            security: q.security.clone(),
                        },
                    )?;
                    // As TOPN does, all that tie for the last place are kept.
                    let way = if *bottom {
                        "ASC NULLS FIRST"
                    } else {
                        "DESC NULLS LAST"
                    };
                    filters.push(CFilter {
                        table: t.clone(),
                        columns: vec![column.clone()],
                        pred: Pred::Sql(
                            column.clone(),
                            format!(
                                // A blank that wins is one of them: IN doesn't match NULL.
                                "coalesce(CAST(\u{7} AS VARCHAR), chr(1)) IN (SELECT coalesce(CAST(g0 AS VARCHAR), chr(1)) FROM ({}) AS topn QUALIFY rank() OVER (ORDER BY v0 {way}) <= {count})",
                                sub.sql
                            ),
                        ),
                        query: true,
                        read_in: None,
                        lookups: None,
                    });
                }
                FilterKind::All => {}
                kind => filters.push(CFilter {
                    table: t.clone(),
                    columns: vec![column.clone()],
                    pred: Pred::Kind(column.clone(), kind.clone()),
                    query: true,
                    read_in: None,
                    lookups: None,
                }),
            },
            _ => value_filters.push((projection_bound(&f.field)?, &f.filter)),
        }
    }
    let same_groups = q.value_groups.len() == q.groups.len()
        && (q.value_groups.iter()).all(|v| q.groups.iter().any(|g| g.field == v.field));
    if !value_filters.is_empty() && !q.value_groups.is_empty() && !same_groups {
        filters.push(value_set(&mut c, q)?);
        value_filters.clear();
    }
    c.top_filters = filters.clone();
    for f in &q.security {
        let (b, diags) = charted_dax::check_in(model, &f.expression, Some(&f.table));
        let b = b.filter(row_pure).ok_or_else(|| {
            CompileError::Field(format!(
                "the role filter on '{}' {}",
                table(model, &f.table)
                    .map(|t| t.name.as_str())
                    .unwrap_or("?"),
                diags
                    .first()
                    .map(|d| format!("has an error: {}", d.message))
                    .unwrap_or_else(|| "must be a condition on the table's rows".into())
            ))
        })?;
        c.security.push((f.table.clone(), b));
    }

    let ctx = Ctx {
        expanded: Vec::new(),
        keys: keys.clone(),
        filters,
        use_rels: Vec::new(),
    };
    let frame = Frame {
        rel: "k".into(),
        keys: keys.clone(),
    };
    let values = q
        .values
        .iter()
        .map(|p| projection_bound(p).and_then(|b| c.scalar(&b, &ctx, &frame, &[])))
        .collect::<Result<Vec<_>>>()?;
    let vfilters = value_filters
        .iter()
        .map(|(b, kind)| Ok((c.scalar(b, &ctx, &frame, &[])?, *kind)))
        .collect::<Result<Vec<_>>>()?;

    // The frame's rows: every combination of the keys' values (existing ones within a
    // table, crossed between tables). Rows where every value is blank go below, as
    // SUMMARIZECOLUMNS does: a value that isn't blank without data (IF ( [Qty] > 10,
    // "High", "Low" )) shows on every row, as in Power BI.
    let k_sql = if keys.is_empty() {
        "SELECT 1 AS one".to_string()
    } else {
        format!("SELECT * FROM {}", c.domain()?)
    };

    let mut select: Vec<String> = Vec::new();
    for k in &keys {
        let col_ty = table(model, &k.table)?
            .column(&k.column)
            .map(|c| c.data_type);
        select.push(if matches!(col_ty, Some(DataType::Decimal)) {
            format!("CAST(f.{0} AS DOUBLE) AS {0}", k.name)
        } else {
            format!("f.{0} AS {0}", k.name)
        });
    }
    // Render every value over the same joined frame.
    let mut all = String::new();
    for v in &values {
        all.push_str(&v.sql);
    }
    for (v, _) in &vfilters {
        all.push_str(&v.sql);
    }
    let (_, from) = c.render(
        &Scalar {
            sql: all,
            ty: ValueType::Number,
        },
        "k",
    );
    let mut value_types = Vec::new();
    let mut value_names = Vec::new();
    for (i, v) in values.iter().enumerate() {
        let (sql, _) = c.render(v, "k");
        value_types.push(v.ty);
        value_names.push(format!("v{i}"));
        // An integer result is published as a double, the same number the
        // interpreter returns. Text of an integer was already decided inside `&`.
        select.push(if v.ty == ValueType::Number || v.ty == ValueType::Integer {
            format!("CAST({sql} AS DOUBLE) AS v{i}")
        } else {
            format!("{sql} AS v{i}")
        });
    }
    let mut text_keys = Vec::new();
    if q.keys {
        for (i, k) in keys.iter().take(n_groups).enumerate() {
            select.push(format!("CAST(f.{} AS VARCHAR) AS k{i}", k.name));
            text_keys.push(format!("k{i}"));
        }
    }
    let mut where_: Vec<String> = Vec::new();
    for (v, kind) in &vfilters {
        let (sql, _) = c.render(v, "k");
        if let Some(p) = value_predicate(&sql, v.ty, kind) {
            where_.push(p);
        }
    }
    let mut inner = format!(
        "SELECT {} FROM {from}",
        if select.is_empty() {
            "1 AS one".into()
        } else {
            select.join(", ")
        }
    );
    if !where_.is_empty() {
        inner.push_str(&format!(" WHERE {}", where_.join(" AND ")));
    }

    // CTEs in creation order (which respects their dependencies), the key domain
    // first, and the frame `k` last.
    let mut with: Vec<String> = c.ctes.iter().map(CteDef::with).collect();
    with.push(format!("k AS ({k_sql})"));
    // Materialised: DuckDB 2.0 pushes the blank-row filter below into this query and
    // then evaluates some CASE expressions over cross-joined CTEs wrongly (an IF took
    // its ELSE branch for one row only when the filter was there).
    with.push(format!("res AS MATERIALIZED ({inner})"));

    let visible: Vec<String> = keys
        .iter()
        .take(n_groups)
        .map(|k| k.name.clone())
        .chain(value_names.iter().cloned())
        .chain(text_keys.iter().cloned())
        .collect();
    let hidden: Vec<String> = keys.iter().skip(n_groups).map(|k| k.name.clone()).collect();
    let mut outer_cols = visible.clone();
    outer_cols.extend(hidden.iter().cloned());
    let mut sql = format!(
        "WITH {} SELECT {} FROM res AS r",
        with.join(", "),
        if outer_cols.is_empty() {
            "1 AS one".into()
        } else {
            outer_cols.join(", ")
        }
    );
    if !value_names.is_empty() && !keys.is_empty() {
        sql.push_str(&format!(
            " WHERE {}",
            value_names
                .iter()
                .map(|v| format!("{v} IS NOT NULL"))
                .collect::<Vec<_>>()
                .join(" OR ")
        ));
    }
    let mut order: Vec<String> = q
        .order
        .iter()
        .filter_map(|o| {
            let col = match o.target {
                OrderTarget::Group(i) => sort_keys.get(i)?.clone(),
                OrderTarget::Value(i) => value_names.get(i)?.clone(),
            };
            Some(if o.descending {
                format!("{col} DESC NULLS LAST")
            } else {
                format!("{col} ASC NULLS FIRST")
            })
        })
        .collect();
    for k in &sort_keys {
        if !order.iter().any(|o| o.starts_with(&format!("{k} "))) {
            order.push(format!("{k} ASC NULLS FIRST"));
        }
    }
    if !hidden.is_empty() {
        sql = format!("SELECT {} FROM ({sql}) AS o", visible.join(", "));
    }
    if !order.is_empty() {
        sql.push_str(&format!(" ORDER BY {}", order.join(", ")));
    }
    if let Some(n) = q.limit {
        sql.push_str(&format!(" LIMIT {n}"));
    }
    Ok(Compiled { sql, value_types })
}

/// The SQL that computes a calculated column: one row per row of its table, with the
/// table's `rowid` as `rid` and the value as `v`, and the value's type. Row expressions
/// (the row's columns, RELATED, scalar functions) are computed directly; aggregates,
/// measures, CALCULATE and EARLIER over a frame of the table's rows.
pub fn calculated_column(
    model: &Model,
    catalog: &dyn Catalog,
    table_id: &str,
    expression: &str,
) -> Result<(String, ValueType)> {
    let (bound, diags) = charted_dax::check_in(model, expression, Some(table_id));
    let bound = bound.ok_or_else(|| {
        CompileError::Field(
            diags
                .first()
                .map(|d| d.message.clone())
                .unwrap_or_else(|| "the expression has an error".into()),
        )
    })?;
    let mut c = Compiler {
        model,
        catalog,
        ctes: Vec::new(),
        vars: Vec::new(),
        table_vars: Vec::new(),
        stack: Vec::new(),
        top_keys: Vec::new(),
        top_filters: Vec::new(),
        dom: None,
        dks: Vec::new(),
        counter: 0,
        security: Vec::new(),
    };
    let mut related = Vec::new();
    related_refs(&bound, &mut related);
    let extra: Vec<Id> = related.iter().map(|(t, _)| t.clone()).collect();
    let (_, _, from, _) = c.scope(table_id, &Ctx::default(), &extra, false)?;
    if row_pure(&bound) {
        let (v, ty) = c.row(&bound, None)?;
        return Ok((
            format!(
                "SELECT {}.rowid AS rid, {v} AS v FROM {from}",
                alias(model, table_id)
            ),
            ty,
        ));
    }
    // Aggregates, measures and CALCULATE: the table's rows are a frame (every column
    // readable), evaluated with no filters; context transition filters on the key
    // column, or else on the loaded columns (two rows alike get the same value).
    let tab = table(model, table_id)?;
    let mut binding = RowBinding {
        table: table_id.to_string(),
        also: Vec::new(),
        spent: false,
        apart: Vec::new(),
        matched: Vec::new(),
        keep: false,
        columns: Vec::new(),
        identity: Vec::new(),
        covers: tab.columns.iter().map(|x| x.id.clone()).collect(),
        ext_types: Vec::new(),
        related: Vec::new(),
    };
    let mut select = vec![format!("{}.rowid AS rid", alias(model, table_id))];
    for col in &tab.columns {
        // Calculated columns not computed yet can't be read (nor are they needed).
        let Ok((sql, _)) = c.column_sql(table_id, &col.id) else {
            continue;
        };
        let n = c.fresh("r");
        select.push(format!("{sql} AS {n}"));
        binding.columns.push((col.id.clone(), n));
    }
    for (rt, rc) in &related {
        let n = c.fresh("r");
        select.push(format!("{} AS {n}", c.column_sql(rt, rc)?.0));
        binding.related.push(((rt.clone(), rc.clone()), n));
    }
    // The keys that relate the row to other tables, over the row's own columns.
    let matched = c.match_keys(&mut binding, "own")?;
    binding.identity = match tab.columns.iter().find(|x| x.is_key) {
        Some(k) => vec![k.id.clone()],
        None => tab
            .columns
            .iter()
            .filter(|x| matches!(x.kind, ColumnKind::Data { .. }))
            .map(|x| x.id.clone())
            .collect(),
    };
    let keys: Vec<Key> = binding
        .columns
        .iter()
        .filter(|(col, _)| binding.identity.contains(col))
        .map(|(col, n)| Key {
            name: n.clone(),
            table: table_id.to_string(),
            column: col.clone(),
        })
        .collect();
    let mut keys = keys;
    if !tab.columns.iter().any(|x| x.is_key) {
        // Rows alike in every column are still two rows.
        keys.push(Key {
            name: "rid".into(),
            table: String::new(),
            column: String::new(),
        });
    }
    c.ctes.push(CteDef {
        name: "crow".into(),
        sql: if matched.is_empty() {
            format!("SELECT {} FROM {from}", select.join(", "))
        } else {
            let keys: String = matched
                .iter()
                .map(|(sql, name)| format!(", {sql} AS {name}"))
                .collect();
            format!(
                "SELECT own.*{keys} FROM (SELECT {} FROM {from}) AS own",
                select.join(", ")
            )
        },
        keys: Vec::new(),
    });
    let frame = Frame {
        rel: "crow".into(),
        keys,
    };
    let v = c.scalar(&bound, &Ctx::default(), &frame, &[binding])?;
    let (sql, from) = c.render(&v, "crow");
    let with: Vec<String> = c.ctes.iter().map(CteDef::with).collect();
    Ok((
        format!(
            "WITH {} SELECT f.rid AS rid, {sql} AS v FROM {from}",
            with.join(", ")
        ),
        v.ty,
    ))
}

/// A calculated table's columns: name and model type, in order.
pub type TableShape = Vec<(String, DataType)>;

/// The SQL that computes a calculated table (one row per row of the table expression,
/// evaluated with no filters) and its columns.
pub fn calculated_table(
    model: &Model,
    catalog: &dyn Catalog,
    expression: &str,
) -> Result<(String, TableShape)> {
    let (bound, diags) = charted_dax::check_table(model, expression);
    let bound = bound.ok_or_else(|| {
        CompileError::Field(
            diags
                .first()
                .map(|d| d.message.clone())
                .unwrap_or_else(|| "the expression has an error".into()),
        )
    })?;
    let mut c = Compiler {
        model,
        catalog,
        ctes: Vec::new(),
        vars: Vec::new(),
        table_vars: Vec::new(),
        stack: Vec::new(),
        top_keys: Vec::new(),
        top_filters: Vec::new(),
        dom: None,
        dks: Vec::new(),
        counter: 0,
        security: Vec::new(),
    };
    // The rows are iterated from a frame of one row.
    c.ctes.push(CteDef {
        name: "one".into(),
        sql: "SELECT 1 AS one".into(),
        keys: Vec::new(),
    });
    let frame = Frame {
        rel: "one".into(),
        keys: Vec::new(),
    };
    let rf = c.row_frame(&bound, &[], &Ctx::default(), &frame, &[])?;
    let row = rf.rows.last().cloned().expect("the iterated row");
    let cond = Scalar {
        sql: if rf.conds.is_empty() {
            "TRUE".into()
        } else {
            rf.conds
                .iter()
                .map(|x| format!("({x})"))
                .collect::<Vec<_>>()
                .join(" AND ")
        },
        ty: ValueType::Bool,
    };
    let (cond_sql, from) = c.render(&cond, &rf.frame.rel);
    let mut shape: TableShape = Vec::new();
    let mut select = Vec::new();
    for (key, base) in bound.shape(model) {
        let Some((_, n)) = row.columns.iter().find(|(c, _)| c == &key) else {
            continue;
        };
        let ty = match row.ext_types.iter().find(|(c, _)| c == &key) {
            Some((_, t)) => value_type_to_data_type(*t),
            None => model
                .tables
                .iter()
                .find_map(|t| t.column(&key))
                .map(|c| c.data_type)
                .unwrap_or(DataType::String),
        };
        // Power BI names repeated columns "Name", "Name2"…
        let mut name = base.clone();
        let mut i = 1;
        while shape.iter().any(|(x, _)| x.eq_ignore_ascii_case(&name)) {
            i += 1;
            name = format!("{base}{i}");
        }
        select.push(format!("f.{n} AS {}", ident(&name)));
        shape.push((name, ty));
    }
    let with: Vec<String> = c.ctes.iter().map(CteDef::with).collect();
    Ok((
        format!(
            "WITH {} SELECT {} FROM {from} WHERE {cond_sql}",
            with.join(", "),
            select.join(", ")
        ),
        shape,
    ))
}

/// The model type a calculated column's values get.
pub fn value_type_to_data_type(t: ValueType) -> DataType {
    match t {
        ValueType::Number | ValueType::Integer => DataType::Double,
        ValueType::Text => DataType::String,
        ValueType::Bool => DataType::Boolean,
        ValueType::Date => DataType::Date,
        ValueType::DateTime => DataType::DateTime,
    }
}
