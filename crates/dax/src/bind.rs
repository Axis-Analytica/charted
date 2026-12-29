//! Resolves names in a parsed DAX expression against the model and checks that charted
//! can evaluate it. The result (`Bound`) refers to tables, columns and measures by id
//! and makes DAX's structure explicit: table expressions, CALCULATE filter arguments,
//! row contexts. Both the SQL compiler and the reference interpreter consume it.

use std::sync::Arc;

use charted_model::{Cardinality, DataType, Id, Model, Relationship, Table};

use crate::library::LibFn;
use crate::parser::{BinaryOp, Expr, ExprKind, UnaryOp};
use crate::{Diagnostic, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AggFunc {
    Sum,
    Average,
    Min,
    Max,
    /// Non-blank values.
    Count,
    CountBlank,
    CountRows,
    DistinctCount,
    /// DISTINCTCOUNTNOBLANK: distinct values, not counting blank.
    DistinctCountNoBlank,
    Median,
    /// PERCENTILE.INC and .EXC: the k-th percentile, k in the aggregate's `param`.
    PercentileInc,
    PercentileExc,
    StdevS,
    StdevP,
    VarS,
    VarP,
    Product,
    /// GEOMEAN: an error for a negative value.
    GeoMean,
}

impl AggFunc {
    /// Whether it takes a k (PERCENTILE).
    pub fn takes_k(self) -> bool {
        matches!(self, AggFunc::PercentileInc | AggFunc::PercentileExc)
    }

    /// Whether it needs numbers, and gives a number.
    pub fn numeric(self) -> bool {
        !matches!(
            self,
            AggFunc::Min
                | AggFunc::Max
                | AggFunc::Count
                | AggFunc::CountBlank
                | AggFunc::CountRows
                | AggFunc::DistinctCount
                | AggFunc::DistinctCountNoBlank
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScalarFunc {
    /// A plain function of its arguments, from the library table (library.rs).
    Lib(LibFn),
    Divide,
    If,
    Coalesce,
    And,
    Or,
    Not,
    IsBlank,
    /// YEAR, MONTH, DAY and QUARTER of a date.
    Year,
    Month,
    Day,
    Quarter,
    /// MIN and MAX of two values: blank counts as zero unless both are blank.
    Min,
    Max,
    /// SUBSTITUTE ( text, old, new, [instance] ).
    Substitute,
    /// FORMAT ( value, format, [locale] ): the value written by a format string
    /// (`charted_dax::format`).
    Format,
    /// IFERROR ( value, alternate ): the alternate when evaluating the value fails.
    IfError,
    /// ISERROR ( value ): whether evaluating the value fails.
    IsError,
    /// ERROR ( message ): fails with the message.
    Error,
    /// DATE ( year, month, day ): months and days past their range carry over.
    Date,
    /// EOMONTH ( date, months ): the last day of the month `months` away.
    EoMonth,
    /// TODAY: the current date.
    Today,
    /// NOW: the current local date and time; UTCNOW and UTCTODAY in UTC.
    Now,
    UtcNow,
    UtcToday,
    /// WEEKDAY: the day of the week (return type 1: Sunday 1…, 2: Monday 1…, 3: Monday 0…).
    Weekday,
    /// EDATE ( date, months ): the same day `months` away (clamped to the month's end).
    EDate,
    /// DATEDIFF ( date1, date2, unit ): the unit boundaries crossed from date1 to date2.
    DateDiff(Period),
}

/// Facts about the filter context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoFunc {
    /// The column's only visible value, else the alternate (blank by default).
    SelectedValue,
    HasOneValue,
    /// The column (or any column of the table) is filtered.
    IsFiltered,
    /// The column's table, or a table that filters it, is filtered.
    IsCrossFiltered,
    /// The column is a grouping level of the current visual row.
    IsInScope,
    /// LOOKUPVALUE's result: the column's only visible value, the alternate when there
    /// is none, an error when there are several.
    Lookup,
}

/// A calendar unit of the time-intelligence functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Day,
    Month,
    Quarter,
    Year,
}

impl Period {
    pub fn sql(self) -> &'static str {
        match self {
            Period::Day => "day",
            Period::Month => "month",
            Period::Quarter => "quarter",
            Period::Year => "year",
        }
    }
}

/// How a time-intelligence function turns the visible dates into other dates.
#[derive(Debug, Clone, PartialEq)]
pub enum DateOp {
    /// DATEADD, SAMEPERIODLASTYEAR: each date moved by `n` units; a month's last day
    /// also brings the rest of the target month (so whole months stay whole).
    Shift(i32, Period),
    /// PARALLELPERIOD: the whole periods from the first to the last date, moved by `n`.
    Parallel(i32, Period),
    /// PREVIOUSDAY/MONTH/QUARTER/YEAR: the whole period before the first date.
    Previous(Period),
    /// NEXTDAY/MONTH/QUARTER/YEAR: the whole period after the last date.
    Next(Period),
    /// DATESMTD/QTD/YTD: from the start of the last date's period to the last date. A
    /// year can end on another day (month, day), as in "6/30".
    ToDate(Period, Option<(u32, u32)>),
    /// DATESINPERIOD: `n` units starting at the anchor date (backwards when `n` is
    /// negative, ending at the anchor). Going back from a month's last day lands on the
    /// target month's last day, so "the last 12 months" from a month end is 12 whole
    /// months.
    InPeriod(Anchor, i32, Period),
    /// DATESBETWEEN: the dates from the first anchor to the second, inclusive.
    Between(Anchor, Anchor),
}

/// A date argument of DATESINPERIOD and DATESBETWEEN, evaluated in the outer filter
/// context like the other time-intelligence inputs.
#[derive(Debug, Clone, PartialEq)]
pub enum Anchor {
    /// FIRSTDATE or MIN of the date column: the first visible date.
    First,
    /// LASTDATE or MAX of the date column: the last visible date.
    Last,
    /// DATE ( year, month, day ) with constant parts (they carry over as in DATE).
    Date(i32, i32, i32),
    /// BLANK (): no bound (DATESBETWEEN only).
    Open,
    /// Any other date expression (`EOMONTH ( MAX ( 'Date'[Date] ), -1 )`, `TODAY ()`),
    /// evaluated in the outer filter context.
    Expr(Box<Bound>),
}

/// Rows to iterate or filter by.
#[derive(Debug, Clone, PartialEq)]
pub enum TableExpr {
    /// The visible rows of a model table.
    Table(Id),
    /// The distinct visible values of columns of one table (VALUES, DISTINCT).
    Values { table: Id, columns: Vec<Id> },
    /// All rows (or all values of some columns) of a table, ignoring filters.
    All { table: Id, columns: Vec<Id> },
    /// ALLSELECTED as a table: the visible rows (or values of some columns) without the
    /// visual's grouping and iterators' rows, keeping slicer, page and report filters.
    AllSelected { table: Id, columns: Vec<Id> },
    Filter {
        source: Box<TableExpr>,
        condition: Box<Bound>,
    },
    /// A table constructor: rows of values, all as wide. One column is `Value`; more are
    /// `Value1`, `Value2`… (as Power BI names them).
    List(Vec<Vec<Bound>>),
    /// Dates of a date column computed from the visible ones (time intelligence).
    Dates { table: Id, column: Id, op: DateOp },
    /// CALCULATETABLE (and RELATEDTABLE, with no filters): the rows of `source` in the
    /// context changed by `filters` (the current rows transitioned).
    CalculateTable {
        source: Box<TableExpr>,
        filters: Vec<FilterArg>,
    },
    /// ADDCOLUMNS: the rows of `source` with columns computed per row.
    AddColumns {
        source: Box<TableExpr>,
        cols: Vec<(String, Bound)>,
    },
    /// SELECTCOLUMNS: only the columns computed per row of `source`.
    SelectColumns {
        source: Box<TableExpr>,
        cols: Vec<(String, Bound)>,
    },
    /// SUMMARIZE ( table, columns… ): the distinct combinations of the group columns
    /// (of the table and the tables it reaches) in the table's visible rows.
    Summarize {
        source: Box<TableExpr>,
        group: Vec<(Id, Id)>,
    },
    /// SUMMARIZECOLUMNS: the combinations of the group columns' visible values (under
    /// `filters`), with columns computed per combination; combinations where every
    /// computed column is blank are left out.
    SummarizeColumns {
        group: Vec<(Id, Id)>,
        filters: Vec<FilterArg>,
        cols: Vec<(String, Bound)>,
    },
    /// CALENDAR: one row per date from `start` to `end`, in a column `Date`.
    Calendar { start: Box<Bound>, end: Box<Bound> },
    /// GENERATESERIES: `start`, `start + step`… up to `end`, in a column `Value`.
    GenerateSeries {
        start: Box<Bound>,
        end: Box<Bound>,
        step: Box<Bound>,
    },
    /// TOPN: the rows of `source` ranked within the first `n` by the order expressions
    /// (evaluated per row; `true` ascending), ties at the cut kept.
    TopN {
        n: Box<Bound>,
        source: Box<TableExpr>,
        order: Vec<(Bound, bool)>,
    },
    /// KEEPFILTERS around an iterated table: its rows narrow the filters that are there
    /// when they become filters (context transition), rather than replace them.
    Keep { source: Box<TableExpr> },
    /// A table variable read in another context than the one it was defined in (inside
    /// a CALCULATE or an iterator): the rows `Bound::LetTable` gave it. `value` is its
    /// definition, for its shape only.
    Var { name: String, value: Arc<TableExpr> },
    /// GENERATE: each row of `left` with every row `right` has in that row's context.
    /// CROSSJOIN, when not `per_row`: with every row `right` has.
    Generate {
        left: Box<TableExpr>,
        right: Box<TableExpr>,
        per_row: bool,
    },
}

impl TableExpr {
    /// The model table whose rows this iterates (none for literal lists).
    pub fn table(&self) -> Option<&Id> {
        match self {
            TableExpr::Table(t)
            | TableExpr::Values { table: t, .. }
            | TableExpr::All { table: t, .. }
            | TableExpr::AllSelected { table: t, .. }
            | TableExpr::Dates { table: t, .. } => Some(t),
            TableExpr::Filter { source, .. }
            | TableExpr::Keep { source }
            | TableExpr::TopN { source, .. }
            | TableExpr::CalculateTable { source, .. }
            | TableExpr::AddColumns { source, .. }
            | TableExpr::SelectColumns { source, .. }
            | TableExpr::Summarize { source, .. } => source.table(),
            TableExpr::Var { value, .. } => value.table(),
            TableExpr::Generate { left, right, .. } => left.table().or_else(|| right.table()),
            TableExpr::SummarizeColumns { group, .. } => group.first().map(|(t, _)| t),
            TableExpr::List(_) | TableExpr::Calendar { .. } | TableExpr::GenerateSeries { .. } => {
                None
            }
        }
    }

    /// The columns a row of this table has (`None`: every column of the table).
    pub fn columns(&self) -> Option<&[Id]> {
        match self {
            TableExpr::Table(_) => None,
            TableExpr::Values { columns, .. }
            | TableExpr::All { columns, .. }
            | TableExpr::AllSelected { columns, .. }
                if !columns.is_empty() =>
            {
                Some(columns)
            }
            TableExpr::Values { .. } | TableExpr::All { .. } | TableExpr::AllSelected { .. } => {
                None
            }
            TableExpr::Dates { column, .. } => Some(std::slice::from_ref(column)),
            TableExpr::Filter { source, .. }
            | TableExpr::Keep { source }
            | TableExpr::TopN { source, .. }
            | TableExpr::CalculateTable { source, .. }
            | TableExpr::AddColumns { source, .. } => source.columns(),
            TableExpr::Var { value, .. } => value.columns(),
            TableExpr::SelectColumns { .. }
            | TableExpr::Generate { .. }
            | TableExpr::Summarize { .. }
            | TableExpr::SummarizeColumns { .. }
            | TableExpr::List(_)
            | TableExpr::Calendar { .. }
            | TableExpr::GenerateSeries { .. } => Some(&[]),
        }
    }

    /// `VALUES`, `ALL` or `ALLSELECTED` of one table's columns, through `FILTER` and
    /// `CALCULATETABLE`. Distinct values of those columns follow the column dictionary.
    pub fn dictionary(&self) -> Option<(&Id, &[Id])> {
        let mut cur = self;
        loop {
            match cur {
                TableExpr::Var { value, .. } => cur = value.as_ref(),
                TableExpr::Filter { source, .. }
                | TableExpr::Keep { source }
                | TableExpr::CalculateTable { source, .. } => {
                    cur = source.as_ref();
                }
                TableExpr::Values { table, columns }
                | TableExpr::All { table, columns }
                | TableExpr::AllSelected { table, columns }
                    if !columns.is_empty() =>
                {
                    return Some((table, columns));
                }
                _ => return None,
            }
        }
    }

    /// Whether every row is one the filter context of this expression shows, so that as a
    /// filter it can only narrow that context.
    pub fn narrows(&self) -> bool {
        match self {
            TableExpr::Table(_) | TableExpr::Values { .. } => true,
            TableExpr::Filter { source, .. }
            | TableExpr::Keep { source }
            | TableExpr::TopN { source, .. }
            | TableExpr::AddColumns { source, .. }
            | TableExpr::SelectColumns { source, .. }
            | TableExpr::Summarize { source, .. } => source.narrows(),
            _ => false,
        }
    }

    /// Whether no two rows are alike, by construction.
    fn distinct(&self) -> bool {
        match self {
            TableExpr::Values { .. }
            | TableExpr::AllSelected { .. }
            | TableExpr::Dates { .. }
            | TableExpr::Summarize { .. }
            | TableExpr::SummarizeColumns { .. }
            | TableExpr::Calendar { .. }
            | TableExpr::GenerateSeries { .. } => true,
            TableExpr::All { columns, .. } => !columns.is_empty(),
            TableExpr::Filter { source, .. }
            | TableExpr::Keep { source }
            | TableExpr::TopN { source, .. }
            | TableExpr::CalculateTable { source, .. }
            | TableExpr::AddColumns { source, .. } => source.distinct(),
            TableExpr::Var { value, .. } => value.distinct(),
            TableExpr::Generate { left, right, .. } => left.distinct() && right.distinct(),
            _ => false,
        }
    }

    /// Model tables whose whole rows these rows have. As a CALCULATE filter such rows are
    /// of the expanded table: they also filter the tables they look up.
    pub fn whole_tables(&self) -> Vec<&Id> {
        match self {
            TableExpr::Generate { left, right, .. } => {
                let mut out = left.whole_tables();
                out.extend(right.whole_tables());
                out
            }
            TableExpr::Filter { source, .. }
            | TableExpr::Keep { source }
            | TableExpr::TopN { source, .. }
            | TableExpr::CalculateTable { source, .. }
            | TableExpr::AddColumns { source, .. } => source.whole_tables(),
            TableExpr::Var { value, .. } => value.whole_tables(),
            _ if self.columns().is_none() => self.table().into_iter().collect(),
            _ => Vec::new(),
        }
    }

    /// A single text column's dictionary (`VALUES` / `ALL` / `ALLSELECTED` of that
    /// column). Number columns are not included: Power BI sorts those, and a whole
    /// table is not a column dictionary.
    pub fn text_column_dictionary<'a>(&'a self, model: &Model) -> Option<(&'a Id, &'a Id)> {
        let (table, columns) = self.dictionary()?;
        let [column] = columns else {
            return None;
        };
        let text = model.table(table)?.column(column)?.data_type == DataType::String;
        text.then_some((table, column))
    }
}

/// Columns named by `VALUES`, `ALL` or `ALLSELECTED`. An empty list is the whole table.
pub fn whole_table_columns(model: &Model, table: &Id, columns: &[Id]) -> Vec<Id> {
    if !columns.is_empty() {
        return columns.to_vec();
    }
    model
        .table(table)
        .map(|t| t.columns.iter().map(|c| c.id.clone()).collect())
        .unwrap_or_default()
}

/// The key under which a row holds an added column (`[Name]`): not a model id.
pub fn ext_key(name: &str) -> Id {
    format!("\u{0}{}", name.to_lowercase())
}

impl TableExpr {
    /// The columns of the table's rows, in order: each one's key (a model column's id,
    /// or `ext_key` of an added column) and its name.
    pub fn shape(&self, model: &Model) -> Vec<(Id, String)> {
        let model_cols = |ids: &[Id]| -> Vec<(Id, String)> {
            ids.iter()
                .map(|id| {
                    let name = model
                        .tables
                        .iter()
                        .find_map(|t| t.column(id))
                        .map(|c| c.name.clone())
                        .unwrap_or_default();
                    (id.clone(), name)
                })
                .collect()
        };
        let all = |t: &Id| -> Vec<Id> {
            model
                .table(t)
                .map(|t| t.columns.iter().map(|c| c.id.clone()).collect())
                .unwrap_or_default()
        };
        let ext = |cols: &[(String, Bound)]| -> Vec<(Id, String)> {
            cols.iter().map(|(n, _)| (ext_key(n), n.clone())).collect()
        };
        match self {
            TableExpr::Table(t) => model_cols(&all(t)),
            TableExpr::Values { table, columns }
            | TableExpr::All { table, columns }
            | TableExpr::AllSelected { table, columns } => {
                if columns.is_empty() {
                    model_cols(&all(table))
                } else {
                    model_cols(columns)
                }
            }
            TableExpr::Dates { column, .. } => model_cols(std::slice::from_ref(column)),
            TableExpr::Filter { source, .. }
            | TableExpr::Keep { source }
            | TableExpr::TopN { source, .. }
            | TableExpr::CalculateTable { source, .. } => source.shape(model),
            TableExpr::Var { value, .. } => value.shape(model),
            TableExpr::Generate { left, right, .. } => {
                let mut s = left.shape(model);
                s.extend(right.shape(model));
                s
            }
            TableExpr::AddColumns { source, cols } => {
                let mut s = source.shape(model);
                s.extend(ext(cols));
                s
            }
            TableExpr::SelectColumns { cols, .. } => ext(cols),
            TableExpr::Summarize { group, .. } => {
                model_cols(&group.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>())
            }
            TableExpr::SummarizeColumns { group, cols, .. } => {
                let mut s = model_cols(&group.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>());
                s.extend(ext(cols));
                s
            }
            TableExpr::Calendar { .. } => vec![(ext_key("Date"), "Date".into())],
            TableExpr::GenerateSeries { .. } => vec![(ext_key("Value"), "Value".into())],
            TableExpr::List(rows) => list_names(rows)
                .into_iter()
                .map(|n| (ext_key(&n), n))
                .collect(),
        }
    }

    /// Columns added to the rows (`[Name]` inside expressions over them).
    pub fn ext_names(&self) -> Vec<String> {
        match self {
            TableExpr::Filter { source, .. }
            | TableExpr::Keep { source }
            | TableExpr::TopN { source, .. }
            | TableExpr::CalculateTable { source, .. } => source.ext_names(),
            TableExpr::Var { value, .. } => value.ext_names(),
            TableExpr::Generate { left, right, .. } => {
                let mut s = left.ext_names();
                s.extend(right.ext_names());
                s
            }
            TableExpr::AddColumns { source, cols } => {
                let mut s = source.ext_names();
                s.extend(cols.iter().map(|(n, _)| n.clone()));
                s
            }
            TableExpr::SelectColumns { cols, .. } | TableExpr::SummarizeColumns { cols, .. } => {
                cols.iter().map(|(n, _)| n.clone()).collect()
            }
            TableExpr::Calendar { .. } => vec!["Date".into()],
            TableExpr::GenerateSeries { .. } => vec!["Value".into()],
            TableExpr::List(rows) => list_names(rows),
            _ => Vec::new(),
        }
    }

    /// The model columns these rows filter by, as a CALCULATE filter: those they have,
    /// and those SELECTCOLUMNS gave a new name.
    pub fn filter_columns(&self, model: &Model) -> Vec<Id> {
        match self {
            TableExpr::Filter { source, .. }
            | TableExpr::Keep { source }
            | TableExpr::TopN { source, .. }
            | TableExpr::CalculateTable { source, .. }
            | TableExpr::AddColumns { source, .. } => source.filter_columns(model),
            TableExpr::Var { value, .. } => value.filter_columns(model),
            TableExpr::Generate { left, right, .. } => {
                let mut columns = left.filter_columns(model);
                columns.extend(right.filter_columns(model));
                columns
            }
            TableExpr::SelectColumns { cols, .. } => cols
                .iter()
                .filter_map(|(_, x)| match x {
                    Bound::Column { column, .. } => Some(column.clone()),
                    _ => None,
                })
                .collect(),
            _ => self
                .shape(model)
                .into_iter()
                .map(|(key, _)| key)
                .filter(|key| !key.starts_with('\u{0}'))
                .collect(),
        }
    }

    /// Model columns of other tables the rows carry (SUMMARIZE's group columns, and
    /// those of GENERATE's two tables).
    pub fn carried(&self, model: &Model) -> Vec<Id> {
        match self {
            TableExpr::Filter { source, .. }
            | TableExpr::Keep { source }
            | TableExpr::TopN { source, .. }
            | TableExpr::CalculateTable { source, .. }
            | TableExpr::AddColumns { source, .. } => source.carried(model),
            TableExpr::Var { value, .. } => value.carried(model),
            TableExpr::Generate { .. } => self
                .shape(model)
                .into_iter()
                .map(|(key, _)| key)
                .filter(|key| !key.starts_with('\u{0}'))
                .collect(),
            TableExpr::Summarize { group, .. } | TableExpr::SummarizeColumns { group, .. } => {
                group.iter().map(|(_, c)| c.clone()).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// A CALCULATE filter argument.
#[derive(Debug, Clone, PartialEq)]
pub enum FilterArg {
    /// Replaces the filters on the table's columns with its rows. A boolean condition
    /// `T[c] > 5` is `FILTER ( ALL ( T[c] ), T[c] > 5 )`.
    Table(TableExpr),
    /// ALL / REMOVEFILTERS: removes the filters on these columns, or on the table and
    /// every table it reaches (its expanded table) when `columns` is empty.
    RemoveFilters { table: Id, columns: Vec<Id> },
    /// ALLEXCEPT: removes the filters on the expanded table except on `keep`.
    AllExcept { table: Id, keep: Vec<Id> },
    /// ALLSELECTED: removes the visual's grouping on these columns (or on the table),
    /// keeping filters from the filter pane and slicers.
    RemoveGrouping { table: Id, columns: Vec<Id> },
    /// KEEPFILTERS: adds the filter without replacing existing ones.
    Keep(Box<FilterArg>),
    /// USERELATIONSHIP: uses this (inactive) relationship instead of the active one.
    UseRelationship(Id),
    /// REMOVEFILTERS () or ALL () without arguments: removes every filter in the model.
    RemoveAll,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Bound {
    Number(f64),
    /// A whole number kept as a 64-bit integer (a literal, or `+` `-` `*` of those).
    /// Division and any non-integer promote to [`Bound::Number`].
    Whole(i64),
    Text(String),
    Bool(bool),
    Blank,
    /// A column of the current row (inside an iterator, FILTER or a calculated column).
    Column {
        table: Id,
        column: Id,
    },
    /// PATH ( id, parent ): the ids from the top of the current row's parent-child
    /// hierarchy down to its own, joined by `|` (a calculated column's function).
    Path {
        table: Id,
        id: Id,
        parent: Id,
    },
    /// RELATED: a column of the table the current row relates to.
    Related {
        table: Id,
        column: Id,
    },
    /// `[Name]`, a column ADDCOLUMNS, SELECTCOLUMNS, SUMMARIZECOLUMNS, CALENDAR or
    /// GENERATESERIES added to the rows being iterated.
    Ext {
        name: String,
    },
    /// EARLIER ( column, n ): the column's value in the row context `n` levels out from
    /// the innermost row of its table.
    Earlier {
        table: Id,
        column: Id,
        n: usize,
    },
    Measure {
        table: Id,
        measure: Id,
    },
    Var(String),
    Let {
        name: String,
        value: Box<Bound>,
        body: Box<Bound>,
    },
    /// A table variable `body` reads in other contexts (`TableExpr::Var`): its rows are
    /// those `value` has here.
    LetTable {
        name: String,
        value: Arc<TableExpr>,
        body: Box<Bound>,
    },
    /// An aggregate over the rows of `source` (in the filter context). `arg` is
    /// evaluated per row; COUNTROWS has none.
    Aggregate {
        func: AggFunc,
        source: TableExpr,
        arg: Option<Box<Bound>>,
        /// PERCENTILE's k, evaluated in the outer context.
        param: Option<Box<Bound>>,
    },
    /// CONCATENATEX: `expr` per row of `source` as text, joined by `delimiter`. With
    /// `order` (`true` ascending), ties break by the text. Without it, one text
    /// column keeps storage order (see `TableExpr::text_column_dictionary`).
    ConcatX {
        source: TableExpr,
        expr: Box<Bound>,
        delimiter: String,
        order: Option<(Box<Bound>, bool)>,
    },
    /// RANKX: 1 + how many rows of `source` have an `expr` beating `value` (`expr` in
    /// the current context when omitted); with `dense`, how many distinct values.
    Rank {
        source: TableExpr,
        expr: Box<Bound>,
        value: Option<Box<Bound>>,
        ascending: bool,
        dense: bool,
    },
    Calculate {
        expr: Box<Bound>,
        filters: Vec<FilterArg>,
    },
    Call {
        func: ScalarFunc,
        args: Vec<Bound>,
    },
    Info {
        func: InfoFunc,
        table: Id,
        /// Empty for ISFILTERED and ISCROSSFILTERED on a whole table.
        column: Option<Id>,
        alternate: Option<Box<Bound>>,
    },
    Switch {
        value: Box<Bound>,
        cases: Vec<(Bound, Bound)>,
        default: Option<Box<Bound>>,
    },
    In {
        value: Box<Bound>,
        list: Vec<Bound>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Bound>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Bound>,
        right: Box<Bound>,
    },
}

/// DAX functions charted knows of but cannot evaluate yet, so their message can say so.
pub const KNOWN: &[&str] = &["CROSSFILTER"];

/// Other DAX functions charted doesn't evaluate, which real reports use: told apart from
/// a misspelt name.
const NOT_YET: &[&str] = &[
    "CALENDARAUTO",
    "CLOSINGBALANCEMONTH",
    "CLOSINGBALANCEQUARTER",
    "CLOSINGBALANCEYEAR",
    "CONTAINSROW",
    "CONVERT",
    "CURRENTGROUP",
    "CUSTOMDATA",
    "DETAILROWS",
    "ENDOFMONTH",
    "ENDOFQUARTER",
    "ENDOFYEAR",
    "EXCEPT",
    "GENERATEALL",
    "GROUPBY",
    "HASONEFILTER",
    "INDEX",
    "INTERSECT",
    "LASTREFRESHTIME",
    "MATCHBY",
    "MOVINGAVERAGE",
    "NATURALINNERJOIN",
    "NATURALLEFTOUTERJOIN",
    "NONVISUAL",
    "OFFSET",
    "OPENINGBALANCEMONTH",
    "OPENINGBALANCEQUARTER",
    "OPENINGBALANCEYEAR",
    "ORDERBY",
    "PARTITIONBY",
    "ROLLUP",
    "ROLLUPADDISSUBTOTAL",
    "ROLLUPGROUP",
    "ROWNUMBER",
    "RUNNINGSUM",
    "SAMPLE",
    "STARTOFMONTH",
    "STARTOFQUARTER",
    "STARTOFYEAR",
    "SUBSTITUTEWITHINDEX",
    "TOCSV",
    "TOJSON",
    "TOPNSKIP",
    "UNION",
    "USERNAME",
    "USEROBJECTID",
    "USERPRINCIPALNAME",
    "WINDOW",
];

/// Why a function charted has no answer for can't be used.
fn unknown(name: &str) -> String {
    let upper = name.to_ascii_uppercase();
    if KNOWN.contains(&upper.as_str()) || NOT_YET.contains(&upper.as_str()) {
        format!("{upper} isn't supported by charted yet (see docs/dax-support.md)")
    } else {
        format!("{name} isn't a DAX function")
    }
}

/// Table functions whose one row and one column can stand for a value.
const AS_VALUE: &[&str] = &[
    "VALUES",
    "DISTINCT",
    "FILTER",
    "TOPN",
    "CALCULATETABLE",
    "SELECTCOLUMNS",
    "SUMMARIZE",
    "ROW",
    "DATEADD",
    "SAMEPERIODLASTYEAR",
    "PREVIOUSDAY",
    "NEXTDAY",
];

/// What Power BI says when a table with several rows stands where a value is needed.
const SEVERAL: &str = "A table of multiple values was supplied where a single value was expected.";

/// Whether charted evaluates the function `name` (in capitals).
pub fn supported(name: &str) -> bool {
    SUPPORTED.contains(&name) || crate::library::LibFn::by_name(name).is_some()
}

/// Functions charted evaluates, for docs/dax-support.md, besides the library
/// functions (library.rs).
pub const SUPPORTED: &[&str] = &[
    "ISEMPTY",
    "APPROXIMATEDISTINCTCOUNT",
    "AVERAGEA",
    "COUNTAX",
    "DISTINCTCOUNTNOBLANK",
    "GEOMEAN",
    "GEOMEANX",
    "MAXA",
    "MEDIAN",
    "MEDIANX",
    "MINA",
    "PERCENTILE.EXC",
    "PERCENTILE.INC",
    "PERCENTILEX.EXC",
    "PERCENTILEX.INC",
    "PRODUCT",
    "PRODUCTX",
    "STDEV.P",
    "STDEV.S",
    "STDEVX.P",
    "STDEVX.S",
    "VAR.P",
    "VAR.S",
    "VARX.P",
    "VARX.S",
    "ADDCOLUMNS",
    "ALL",
    "ALLEXCEPT",
    "ALLSELECTED",
    "AND",
    "AVERAGE",
    "AVERAGEX",
    "BLANK",
    "CALCULATE",
    "CALCULATETABLE",
    "CALENDAR",
    "COALESCE",
    "CONCATENATE",
    "CONCATENATEX",
    "CONTAINS",
    "CROSSJOIN",
    "DATATABLE",
    "ROW",
    "ISCROSSFILTERED",
    "COUNT",
    "COUNTA",
    "COUNTBLANK",
    "COUNTROWS",
    "COUNTX",
    "DATE",
    "DATEADD",
    "DATEDIFF",
    "DATESBETWEEN",
    "DATESINPERIOD",
    "DATESMTD",
    "DATESQTD",
    "DATESYTD",
    "DAY",
    "DISTINCT",
    "DISTINCTCOUNT",
    "DIVIDE",
    "EARLIER",
    "EDATE",
    "EOMONTH",
    "ERROR",
    "FALSE",
    "FILTER",
    "FIRSTDATE",
    "FIRSTNONBLANK",
    "FORMAT",
    "GENERATE",
    "GENERATESERIES",
    "HASONEVALUE",
    "IF",
    "IFERROR",
    "ISERROR",
    "ISBLANK",
    "ISFILTERED",
    "ISINSCOPE",
    "ISSELECTEDMEASURE",
    "ISAFTER",
    "ISONORAFTER",
    "KEEPFILTERS",
    "LASTDATE",
    "LASTNONBLANK",
    "LOOKUPVALUE",
    "MAX",
    "MAXX",
    "MIN",
    "MINX",
    "MONTH",
    "NAMEOF",
    "NEXTDAY",
    "NEXTMONTH",
    "NEXTQUARTER",
    "NEXTYEAR",
    "NOT",
    "OR",
    "PARALLELPERIOD",
    "PATH",
    "PI",
    "PREVIOUSDAY",
    "PREVIOUSMONTH",
    "PREVIOUSQUARTER",
    "PREVIOUSYEAR",
    "QUARTER",
    "RANKX",
    "RELATED",
    "RELATEDTABLE",
    "REMOVEFILTERS",
    "SAMEPERIODLASTYEAR",
    "SELECTCOLUMNS",
    "SELECTEDMEASURE",
    "SELECTEDMEASUREFORMATSTRING",
    "SELECTEDMEASURENAME",
    "SELECTEDVALUE",
    "SUBSTITUTE",
    "SUM",
    "SUMMARIZE",
    "SUMMARIZECOLUMNS",
    "SUMX",
    "SWITCH",
    "TODAY",
    "NOW",
    "UTCNOW",
    "UTCTODAY",
    "TOPN",
    "TREATAS",
    "TOTALMTD",
    "TOTALQTD",
    "TOTALYTD",
    "TRUE",
    "USERCULTURE",
    "USERELATIONSHIP",
    "VALUES",
    "WEEKDAY",
    "YEAR",
];

/// Binds `expr`.
pub fn bind(model: &Model, expr: &Expr) -> (Option<Bound>, Vec<Diagnostic>) {
    bind_in(model, expr, None)
}

/// Binds a table expression (a calculated table).
pub fn bind_table(model: &Model, expr: &Expr) -> (Option<TableExpr>, Vec<Diagnostic>) {
    let mut b = outside(model);
    // Variables in front of the table are written out where they are used.
    let written = write_out(model, expr);
    let bound = b.table_expr(written.as_ref().unwrap_or(expr), &[]);
    let ok = b.diags.is_empty();
    (bound.filter(|_| ok), b.diags)
}

/// Outside any row.
fn outside(model: &Model) -> Binder<'_> {
    Binder {
        model,
        diags: Vec::new(),
        vars: Vec::new(),
        depth: 0,
        exts: Vec::new(),
        carried: Vec::new(),
        item: false,
        home: None,
        searches: 0,
    }
}

/// `VAR a = … RETURN table`, with each variable's value in the places it is used. That gives
/// the same only where the value can't come out differently there than in front of the table:
/// none for a value that reads a measure or changes filters (a row around it would filter
/// it), or for one used inside a function that changes filters. Those aren't written out, and
/// the binder says so.
fn write_out(model: &Model, expr: &Expr) -> Option<Expr> {
    let ExprKind::Var { .. } = &expr.kind else {
        return None;
    };
    let mut vars: Vec<(String, Expr)> = Vec::new();
    let mut at = expr;
    while let ExprKind::Var {
        name, value, body, ..
    } = &at.kind
    {
        let value = put_in(value, &vars, false)?;
        // One that reads a row has none here, whatever rows are around the places it is
        // used in: as in Power BI, that is an error.
        let mut b = outside(model);
        let stands = match b.is_table(&value) {
            true => b.table_expr(&value, &[]).is_some(),
            false => b.expr(&value, &[]).is_some(),
        };
        if !stands || !b.diags.is_empty() || !stays_the_same(model, &value) {
            return None;
        }
        vars.push((name.clone(), value));
        at = body;
    }
    put_in(at, &vars, false)
}

/// Whether a value is the same whatever the filters are: constants, variables, columns of the
/// row, and what is worked out from those alone.
fn unfiltered(b: &Bound) -> bool {
    match b {
        Bound::Number(_)
        | Bound::Whole(_)
        | Bound::Text(_)
        | Bound::Bool(_)
        | Bound::Blank
        | Bound::Var(_)
        | Bound::Column { .. }
        | Bound::Related { .. }
        | Bound::Ext { .. }
        | Bound::Earlier { .. } => true,
        Bound::Binary { left, right, .. } => unfiltered(left) && unfiltered(right),
        Bound::Call { args, .. } => args.iter().all(unfiltered),
        _ => false,
    }
}

/// Functions that change what is filtered: a value inside one is worked out anew.
const FILTERING: &[&str] = &[
    "CALCULATE",
    "CALCULATETABLE",
    "RELATEDTABLE",
    "SUMMARIZECOLUMNS",
    "SUMMARIZE",
    "GENERATE",
    "GENERATEALL",
    "TOTALYTD",
    "TOTALQTD",
    "TOTALMTD",
    "FIRSTNONBLANK",
    "LASTNONBLANK",
];

/// Whether an expression gives the same in any row, as long as the filters are the same: it
/// reads no measure and changes no filters.
fn stays_the_same(model: &Model, e: &Expr) -> bool {
    match &e.kind {
        // With or without a table's name before it.
        ExprKind::Ref { name, .. } => !(model.tables.iter().flat_map(|t| &t.measures))
            .any(|m| m.name.eq_ignore_ascii_case(name)),
        ExprKind::Variation { .. } | ExprKind::Error => false,
        ExprKind::Call { name, args } => {
            let upper = name.to_ascii_uppercase();
            !FILTERING.contains(&upper.as_str())
                && !["RAND", "RANDBETWEEN", "EARLIER", "EARLIEST"].contains(&upper.as_str())
                && args.iter().all(|a| stays_the_same(model, a))
        }
        ExprKind::List(items) | ExprKind::Tuple(items) => {
            items.iter().all(|a| stays_the_same(model, a))
        }
        ExprKind::Unary { expr, .. } => stays_the_same(model, expr),
        ExprKind::Binary { left, right, .. } => {
            stays_the_same(model, left) && stays_the_same(model, right)
        }
        ExprKind::Var { value, body, .. } => {
            stays_the_same(model, value) && stays_the_same(model, body)
        }
        _ => true,
    }
}

/// `e` with `vars` written out, or None when one is used where filters are changed.
fn put_in(e: &Expr, vars: &[(String, Expr)], filtering: bool) -> Option<Expr> {
    let each = |items: &[Expr], filtering: bool| -> Option<Vec<Expr>> {
        items.iter().map(|i| put_in(i, vars, filtering)).collect()
    };
    let kind = match &e.kind {
        ExprKind::Table(name) => {
            let found = (vars.iter().rev()).find(|(n, _)| n.eq_ignore_ascii_case(name));
            return match found {
                Some(_) if filtering => None,
                Some((_, value)) => Some(value.clone()),
                None => Some(e.clone()),
            };
        }
        ExprKind::Call { name, args } => ExprKind::Call {
            name: name.clone(),
            args: each(
                args,
                filtering || FILTERING.contains(&name.to_ascii_uppercase().as_str()),
            )?,
        },
        ExprKind::List(items) => ExprKind::List(each(items, filtering)?),
        ExprKind::Tuple(items) => ExprKind::Tuple(each(items, filtering)?),
        ExprKind::Unary { op, expr } => ExprKind::Unary {
            op: *op,
            expr: Box::new(put_in(expr, vars, filtering)?),
        },
        ExprKind::Binary { op, left, right } => ExprKind::Binary {
            op: *op,
            left: Box::new(put_in(left, vars, filtering)?),
            right: Box::new(put_in(right, vars, filtering)?),
        },
        ExprKind::Var {
            name,
            name_span,
            value,
            body,
        } => {
            let value = put_in(value, vars, filtering)?;
            // One of the same name inside hides the one in front.
            let left: Vec<(String, Expr)> = (vars.iter())
                .filter(|(n, _)| !n.eq_ignore_ascii_case(name))
                .cloned()
                .collect();
            ExprKind::Var {
                name: name.clone(),
                name_span: *name_span,
                value: Box::new(value),
                body: Box::new(put_in(body, &left, filtering)?),
            }
        }
        _ => return Some(e.clone()),
    };
    Some(Expr { kind, span: e.span })
}

/// Binds an expression evaluated per row of `row_table` (a calculated column).
pub fn bind_in(
    model: &Model,
    expr: &Expr,
    row_table: Option<&str>,
) -> (Option<Bound>, Vec<Diagnostic>) {
    bind_at(model, expr, row_table, row_table)
}

/// Binds a measure of the table `home`.
pub fn bind_measure(
    model: &Model,
    expr: &Expr,
    home: Option<&str>,
) -> (Option<Bound>, Vec<Diagnostic>) {
    bind_at(model, expr, None, home)
}

fn bind_at(
    model: &Model,
    expr: &Expr,
    row_table: Option<&str>,
    home: Option<&str>,
) -> (Option<Bound>, Vec<Diagnostic>) {
    let mut b = Binder {
        model,
        diags: Vec::new(),
        vars: Vec::new(),
        depth: 0,
        exts: Vec::new(),
        carried: Vec::new(),
        item: false,
        home: home.and_then(|t| model.table(t)),
        searches: 0,
    };
    let rows: Vec<&Table> = row_table.and_then(|t| model.table(t)).into_iter().collect();
    let bound = b.expr(expr, &rows);
    let ok = b.diags.is_empty();
    (bound.filter(|_| ok), b.diags)
}

/// Binds a calculation item's expression, where SELECTEDMEASURE () and its kin stand
/// for the measure the item is applied to.
pub fn bind_item(model: &Model, expr: &Expr) -> (Option<Bound>, Vec<Diagnostic>) {
    let mut b = Binder {
        model,
        diags: Vec::new(),
        vars: Vec::new(),
        depth: 0,
        exts: Vec::new(),
        carried: Vec::new(),
        item: true,
        home: None,
        searches: 0,
    };
    let bound = b.expr(expr, &[]);
    let ok = b.diags.is_empty();
    (bound.filter(|_| ok), b.diags)
}

struct Binder<'a> {
    model: &'a Model,
    diags: Vec<Diagnostic>,
    /// Variables in scope, innermost last.
    vars: Vec<Var>,
    /// How many filter or row context changes (CALCULATE, iterators, FILTER) enclose
    /// the expression being bound.
    depth: usize,
    /// Columns added to the rows being iterated (`[Name]`), innermost last.
    exts: Vec<String>,
    /// Other tables' columns the rows being iterated carry (SUMMARIZE's groups).
    carried: Vec<Id>,
    /// Binding a calculation item's expression (SELECTEDMEASURE () is allowed).
    item: bool,
    /// The table the formula belongs to: columns written without a table are its.
    home: Option<&'a Table>,
    /// How many searches (`found`) were bound, to name their variables.
    searches: usize,
}

/// A variable in scope: its definition, and the context depth it was defined at (its
/// value can stand in for the definition only at that same depth).
struct Var {
    name: String,
    value: Expr,
    depth: usize,
    /// A table (`VAR period = DATESINPERIOD ( … )`), as bound where it's defined.
    table: Option<Arc<TableExpr>>,
    /// Whether the table is read in another context, by name (`TableExpr::Var`).
    by_name: bool,
    /// Set for a value defined inside a table expression, which has no place to keep it:
    /// its definition is bound again where it is used.
    again: Option<Seen>,
}

/// How many row contexts there were where a variable was defined.
#[derive(Clone, Copy)]
struct Seen {
    rows: usize,
    exts: usize,
}

/// Functions that return tables (for telling a table variable from a scalar one).
const TABLE_FUNCTIONS: &[&str] = &[
    "VALUES",
    "DISTINCT",
    "ALL",
    "ALLSELECTED",
    "FILTER",
    "TOPN",
    "CALCULATETABLE",
    "RELATEDTABLE",
    "ADDCOLUMNS",
    "SELECTCOLUMNS",
    "SUMMARIZE",
    "SUMMARIZECOLUMNS",
    "CALENDAR",
    "CROSSJOIN",
    "DATATABLE",
    "GENERATE",
    "GENERATESERIES",
    "ROW",
    "SAMEPERIODLASTYEAR",
    "DATEADD",
    "PARALLELPERIOD",
    "DATESYTD",
    "DATESQTD",
    "DATESMTD",
    "DATESINPERIOD",
    "DATESBETWEEN",
    "PREVIOUSDAY",
    "PREVIOUSMONTH",
    "PREVIOUSQUARTER",
    "PREVIOUSYEAR",
    "NEXTDAY",
    "NEXTMONTH",
    "NEXTQUARTER",
    "NEXTYEAR",
];

/// Tables whose rows are being iterated, innermost last.
type Rows<'a, 'b> = &'b [&'a Table];

/// One way a relationship looks a row up: each row of the many side (or of either side
/// of a one-to-one relationship) has at most one row on the one side, which is part of
/// its expanded table, and the one side gets a blank row for keys it lacks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToOne<'m> {
    pub many: &'m Id,
    pub many_column: &'m Id,
    pub one: &'m Id,
    pub one_column: &'m Id,
}

/// The lookups a relationship gives. A many-to-many relationship gives none: it only
/// passes filters on (Power BI calls it limited).
pub fn to_one(r: &Relationship) -> impl Iterator<Item = ToOne<'_>> {
    let forward = ToOne {
        many: &r.from_table,
        many_column: &r.from_column,
        one: &r.to_table,
        one_column: &r.to_column,
    };
    let backward = ToOne {
        many: &r.to_table,
        many_column: &r.to_column,
        one: &r.from_table,
        one_column: &r.from_column,
    };
    let (f, b) = match (r.from_cardinality, r.to_cardinality) {
        (Cardinality::Many, Cardinality::One) => (true, false),
        (Cardinality::One, Cardinality::Many) => (false, true),
        (Cardinality::One, Cardinality::One) => (true, true),
        (Cardinality::Many, Cardinality::Many) => (false, false),
    };
    f.then_some(forward)
        .into_iter()
        .chain(b.then_some(backward))
}

/// Whether `to` is on the one side of a chain of active relationships from `from`.
pub fn reaches(model: &Model, from: &str, to: &str) -> bool {
    let mut seen = vec![from.to_string()];
    let mut i = 0;
    while i < seen.len() {
        let t = seen[i].clone();
        for r in model.relationships.iter().filter(|r| r.active) {
            let next = to_one(r).find(|x| *x.many == t).map(|x| x.one);
            if let Some(n) = next
                && !seen.contains(n)
            {
                if n == to {
                    return true;
                }
                seen.push(n.clone());
            }
        }
        i += 1;
    }
    false
}

impl<'a> Binder<'a> {
    /// `name, expression` pairs of SUMMARIZE and SUMMARIZECOLUMNS: each expression is
    /// evaluated per row of `rows_of` in that row's filter context (CALCULATE ( e )).
    fn pairs(
        &mut self,
        args: &[Expr],
        rows_of: &TableExpr,
        rows: Rows<'a, '_>,
    ) -> Option<Vec<(String, Bound)>> {
        if !args.len().is_multiple_of(2) {
            return self
                .err(
                    args[args.len() - 1].span,
                    "names and expressions go in pairs",
                )
                .and(None);
        }
        let mut cols = Vec::new();
        for pair in args.chunks(2) {
            let ExprKind::Text(name) = &pair[0].kind else {
                return self
                    .err(pair[0].span, "the new column's name, as text")
                    .and(None);
            };
            let x = self.with_row(rows_of, |b| b.expr(&pair[1], rows))?;
            cols.push((
                name.clone(),
                Bound::Calculate {
                    expr: Box::new(x),
                    filters: Vec::new(),
                },
            ));
        }
        Some(cols)
    }

    /// The row contexts inside an iterator over `source`: its model table, if it has one
    /// (CALENDAR and GENERATESERIES rows only have added columns).
    fn inner_rows<'r>(
        &mut self,
        source: &TableExpr,
        rows: Rows<'a, 'r>,
        span: Span,
        name: &str,
    ) -> Option<Vec<&'a Table>> {
        let mut inner = rows.to_vec();
        match source.table().and_then(|t| self.model.table(t)) {
            Some(t) => inner.push(t),
            None if !source.ext_names().is_empty() => {}
            None => {
                return self
                    .err(
                        span,
                        format!("{name} over a list of values isn't supported yet"),
                    )
                    .and(None);
            }
        }
        Some(inner)
    }

    /// Binds inside the row context of `source`: its added and carried columns can be
    /// named.
    fn with_row<T>(&mut self, source: &TableExpr, f: impl FnOnce(&mut Self) -> T) -> T {
        let (ne, nc) = (self.exts.len(), self.carried.len());
        self.exts.extend(source.ext_names());
        self.carried.extend(source.carried(self.model));
        let out = self.nested(f);
        self.exts.truncate(ne);
        self.carried.truncate(nc);
        out
    }

    fn err(&mut self, span: Span, message: impl Into<String>) -> Option<Bound> {
        self.diags.push(Diagnostic::error(span, message.into()));
        None
    }

    fn table(&mut self, name: &str, span: Span) -> Option<&'a Table> {
        let t = self.model.table_by_name(name);
        if t.is_none() {
            self.err(span, format!("there's no table named '{name}'"));
        }
        t
    }

    fn measure_named(&self, name: &str) -> Option<(&'a Table, &'a charted_model::Measure)> {
        self.model.tables.iter().find_map(|t| {
            t.measures
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(name))
                .map(|m| (t, m))
        })
    }

    fn expr(&mut self, e: &Expr, rows: Rows<'a, '_>) -> Option<Bound> {
        match &e.kind {
            ExprKind::Number(n) => Some(Bound::Number(*n)),
            ExprKind::Whole(n) => Some(Bound::Whole(*n)),
            ExprKind::Text(s) => Some(Bound::Text(s.clone())),
            ExprKind::Bool(v) => Some(Bound::Bool(*v)),
            ExprKind::Error => None,
            ExprKind::Omitted => self.err(e.span, "this argument is missing").and(None),
            ExprKind::Table(name) => {
                if let Some(v) = self
                    .vars
                    .iter()
                    .rev()
                    .find(|v| v.name.eq_ignore_ascii_case(name))
                {
                    if v.table.is_some() {
                        let n = v.name.clone();
                        let single = self.single_date(e).is_some();
                        let t = self.table_expr(e, rows)?;
                        return self.one_value(&n, t, single, e.span);
                    }
                    if v.again.is_some() {
                        return self.value_again(name, e.span, rows);
                    }
                    return Some(Bound::Var(v.name.clone()));
                }
                self.table(name, e.span)?;
                self.err(
                    e.span,
                    format!("'{name}' is a table; use it inside a function such as COUNTROWS"),
                )
            }
            ExprKind::List(_) => self.err(e.span, "a list of values can only be used with IN"),
            ExprKind::Tuple(_) => self.err(
                e.span,
                "a row of values ( a, b ) can only be used in a table { … }",
            ),
            ExprKind::Ref { table, name } => self.reference(table.as_deref(), name, e.span, rows),
            ExprKind::Variation { column, part, .. } => {
                self.err(e.span, format!("[{column}].[{part}] can't be used here"))
            }
            ExprKind::Var {
                name, value, body, ..
            } => {
                // A table variable stands for its definition where the context is the
                // one it was defined in, and is read by name anywhere else.
                if self.is_table(value) {
                    let table = Arc::new(self.table_expr(value, rows)?);
                    self.vars.push(Var {
                        name: name.clone(),
                        value: (**value).clone(),
                        depth: self.depth,
                        table: Some(table.clone()),
                        by_name: false,
                        again: None,
                    });
                    let b = self.expr(body, rows);
                    let by_name = self.vars.pop().is_some_and(|v| v.by_name);
                    return Some(if by_name {
                        Bound::LetTable {
                            name: name.clone(),
                            value: table,
                            body: Box::new(b?),
                        }
                    } else {
                        b?
                    });
                }
                let v = self.expr(value, rows);
                self.vars.push(Var {
                    name: name.clone(),
                    value: (**value).clone(),
                    depth: self.depth,
                    table: None,
                    by_name: false,
                    again: None,
                });
                let b = self.expr(body, rows);
                self.vars.pop();
                Some(Bound::Let {
                    name: name.clone(),
                    value: Box::new(v?),
                    body: Box::new(b?),
                })
            }
            ExprKind::Unary { op, expr } => {
                let inner = self.expr(expr, rows)?;
                Some(Bound::Unary {
                    op: *op,
                    expr: Box::new(inner),
                })
            }
            ExprKind::Binary {
                op: BinaryOp::In,
                left,
                right,
            } => {
                if !matches!(right.kind, ExprKind::List(_)) && self.is_table(right) {
                    let parts = match &left.kind {
                        ExprKind::Tuple(parts) => parts.as_slice(),
                        _ => std::slice::from_ref(&**left),
                    };
                    let values: Vec<Option<Bound>> =
                        parts.iter().map(|p| self.expr(p, rows)).collect();
                    let t = self.table_expr(right, rows)?;
                    let values = values.into_iter().collect::<Option<Vec<_>>>()?;
                    let n = values.len();
                    return self.found_in(values, t, BinaryOp::Eq).or_else(|| {
                        self.err(
                            right.span,
                            format!("IN needs a table with as many columns as values ({n})"),
                        )
                    });
                }
                let v = self.expr(left, rows);
                let ExprKind::List(items) = &right.kind else {
                    return self.err(
                        right.span,
                        "IN needs a list of values, such as { \"Red\", \"Blue\" }",
                    );
                };
                let list: Vec<Option<Bound>> = items.iter().map(|i| self.expr(i, rows)).collect();
                Some(Bound::In {
                    value: Box::new(v?),
                    list: list.into_iter().collect::<Option<Vec<_>>>()?,
                })
            }
            ExprKind::Binary { op, left, right } => {
                let l = self.expr(left, rows);
                let r = self.expr(right, rows);
                Some(Bound::Binary {
                    op: *op,
                    left: Box::new(l?),
                    right: Box::new(r?),
                })
            }
            ExprKind::Call { name, args } => self.call(name, args, e.span, rows),
        }
    }

    fn reference(
        &mut self,
        table: Option<&str>,
        name: &str,
        span: Span,
        rows: Rows<'a, '_>,
    ) -> Option<Bound> {
        let (t, c) = match table {
            Some(tn) => {
                let t = self.table(tn, span)?;
                if let Some(m) = t
                    .measures
                    .iter()
                    .find(|m| m.name.eq_ignore_ascii_case(name))
                {
                    return Some(Bound::Measure {
                        table: t.id.clone(),
                        measure: m.id.clone(),
                    });
                }
                match t.column_by_name(name) {
                    Some(c) => (t, c),
                    None => {
                        return self.err(
                            span,
                            format!("table '{}' has no column or measure named [{name}]", t.name),
                        );
                    }
                }
            }
            None => {
                if let Some(e) = self
                    .exts
                    .iter()
                    .rev()
                    .find(|e| e.eq_ignore_ascii_case(name))
                {
                    return Some(Bound::Ext { name: e.clone() });
                }
                if let Some((t, m)) = self.measure_named(name) {
                    return Some(Bound::Measure {
                        table: t.id.clone(),
                        measure: m.id.clone(),
                    });
                }
                match rows
                    .iter()
                    .rev()
                    .find_map(|t| t.column_by_name(name).map(|c| (*t, c)))
                    .or_else(|| self.home_column(name))
                {
                    Some(tc) => tc,
                    None => return self.err(span, format!("there's no measure named [{name}]")),
                }
            }
        };
        if rows.iter().any(|r| r.id == t.id) || self.carried.contains(&c.id) {
            return Some(Bound::Column {
                table: t.id.clone(),
                column: c.id.clone(),
            });
        }
        // `Sales[Date].[Month]` in a row of Sales is that row's month.
        let owner = self.model.auto_date_owner(&t.id);
        if let Some((o, _)) = owner
            && rows.iter().any(|r| r.id == o.id)
        {
            return Some(Bound::Related {
                table: t.id.clone(),
                column: c.id.clone(),
            });
        }
        let shown = match owner {
            Some((o, d)) => format!("'{}'[{}].[{}]", o.name, d.name, c.name),
            None => format!("'{}'[{}]", t.name, c.name),
        };
        if let Some(r) = rows.last() {
            return self.err(
                span,
                format!(
                    "{shown} isn't a column of '{}'; use RELATED ( {shown} ) to look it up",
                    r.name
                ),
            );
        }
        self.err(
            span,
            format!(
                "a single value for column {shown} can't be determined here; wrap it in an aggregation such as SUM"
            ),
        )
    }

    /// NAMEOF's argument: a column or measure, written out as `'Table'[Name]` (a
    /// measure under its home table), as Power BI returns it.
    fn name_of(&mut self, e: &Expr) -> Option<String> {
        let ExprKind::Ref { table, name } = &e.kind else {
            return self
                .err(
                    e.span,
                    "NAMEOF needs a column or a measure, such as [Total Sales]",
                )
                .and(None);
        };
        let quote =
            |t: &str, n: &str| format!("'{}'[{}]", t.replace('\'', "''"), n.replace(']', "]]"));
        if let Some(tn) = table {
            let t = self.table(tn, e.span)?;
            if let Some(m) = t
                .measures
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(name))
            {
                return Some(quote(&t.name, &m.name));
            }
            return match t.column_by_name(name) {
                Some(c) => Some(quote(&t.name, &c.name)),
                None => self
                    .err(
                        e.span,
                        format!("table '{}' has no column or measure named [{name}]", t.name),
                    )
                    .and(None),
            };
        }
        match self.measure_named(name) {
            Some((t, m)) => Some(quote(&t.name, &m.name)),
            None => self
                .err(e.span, format!("there's no measure named [{name}]"))
                .and(None),
        }
    }

    /// The column that `[name]` without a table means in this formula.
    fn home_column(&self, name: &str) -> Option<(&'a Table, &'a charted_model::Column)> {
        let t = self.home?;
        Some((t, t.column_by_name(name)?))
    }

    /// A `Table[Column]` argument, by name, without row-context checks.
    /// FIRSTNONBLANK ( column, expression ): the first of the column's visible values for
    /// which the expression isn't blank, as TOPN over the FILTER it is short for. The
    /// value itself is never the blank one, of the column or of the blank row, so with
    /// nothing else there is no row (Power BI Desktop, December 2026).
    fn nonblank(
        &mut self,
        name: &str,
        args: &[Expr],
        span: Span,
        rows: &[&'a Table],
    ) -> Option<TableExpr> {
        if !self.arity(name, args, span, 2, 2) {
            return None;
        }
        let (t, c) = self.column_arg(&args[0])?;
        let values = TableExpr::Values {
            table: t.id.clone(),
            columns: vec![c.id.clone()],
        };
        let inner = self.inner_rows(&values, rows, args[0].span, name)?;
        let value = self.with_row(&values, |b| b.expr(&args[1], &inner))?;
        let own = Bound::Column {
            table: t.id.clone(),
            column: c.id.clone(),
        };
        let present = |x: Bound| {
            Box::new(Bound::Call {
                func: ScalarFunc::Not,
                args: vec![Bound::Call {
                    func: ScalarFunc::IsBlank,
                    args: vec![x],
                }],
            })
        };
        Some(TableExpr::TopN {
            n: Box::new(Bound::Number(1.0)),
            source: Box::new(TableExpr::Filter {
                source: Box::new(values),
                condition: Box::new(Bound::Binary {
                    op: BinaryOp::And,
                    left: present(own.clone()),
                    right: present(value),
                }),
            }),
            order: vec![(own, name == "FIRSTNONBLANK")],
        })
    }

    fn column_arg(&mut self, e: &Expr) -> Option<(&'a Table, &'a charted_model::Column)> {
        let ExprKind::Ref { table, name } = &e.kind else {
            return self
                .err(e.span, "this needs a column, such as Sales[Amount]")
                .and(None);
        };
        let Some(tn) = table else {
            if let Some(found) = self.home_column(name) {
                return Some(found);
            }
            return self
                .err(
                    e.span,
                    format!("name the table of [{name}], as in Sales[{name}]"),
                )
                .and(None);
        };
        let t = self.table(tn, e.span)?;
        match t.column_by_name(name) {
            Some(c) => Some((t, c)),
            None => self
                .err(
                    e.span,
                    format!("table '{}' has no column named [{name}]", t.name),
                )
                .and(None),
        }
    }

    /// A date column argument of a time-intelligence function.
    fn date_column(&mut self, e: &Expr) -> Option<(&'a Table, &'a charted_model::Column)> {
        let (t, c) = self.column_arg(e)?;
        if !matches!(
            c.data_type,
            DataType::Date | DataType::DateTime | DataType::DateTimeTz
        ) {
            return self
                .err(
                    e.span,
                    format!("'{}'[{}] isn't a date column; time intelligence needs the date column of a date table", t.name, c.name),
                )
                .and(None);
        }
        Some((t, c))
    }

    /// A whole number argument, such as DATEADD's -1.
    fn whole(&mut self, e: &Expr) -> Option<i32> {
        let v = match &e.kind {
            ExprKind::Number(n) => Some(*n),
            ExprKind::Whole(n) => Some(*n as f64),
            ExprKind::Unary {
                op: UnaryOp::Neg,
                expr,
            } => match &expr.kind {
                ExprKind::Number(n) => Some(-n),
                ExprKind::Whole(n) => Some(-(*n as f64)),
                _ => None,
            },
            _ => None,
        };
        match v {
            Some(n) if n.fract() == 0.0 && n.abs() < 10_000.0 => Some(n as i32),
            _ => self
                .err(e.span, "this needs a whole number, such as -1")
                .and(None),
        }
    }

    /// DAY, MONTH, QUARTER or YEAR.
    fn period(&mut self, e: &Expr) -> Option<Period> {
        let name = match &e.kind {
            ExprKind::Table(n) => Some(n.as_str()),
            ExprKind::Ref { table: None, name } => Some(name.as_str()),
            _ => None,
        };
        match name.map(str::to_ascii_uppercase).as_deref() {
            Some("DAY") => Some(Period::Day),
            Some("MONTH") => Some(Period::Month),
            Some("QUARTER") => Some(Period::Quarter),
            Some("YEAR") => Some(Period::Year),
            _ => self
                .err(e.span, "this needs DAY, MONTH, QUARTER or YEAR")
                .and(None),
        }
    }

    /// A year-end date such as "6/30" (month/day) or "30-6" when the day comes first.
    fn year_end(&mut self, e: &Expr) -> Option<(u32, u32)> {
        let parsed = match &e.kind {
            ExprKind::Text(t) => {
                let parts: Vec<u32> = t
                    .split(['/', '-', ' ', '.'])
                    .filter(|p| !p.is_empty())
                    .map_while(|p| p.parse().ok())
                    .collect();
                match parts[..] {
                    [m, d] if (1..=12).contains(&m) && (1..=31).contains(&d) => Some((m, d)),
                    [d, m] if (1..=12).contains(&m) && (1..=31).contains(&d) => Some((m, d)),
                    _ => None,
                }
            }
            _ => None,
        };
        parsed.or_else(|| {
            self.err(e.span, "the year end is text such as \"6/30\" (month/day)")
                .and(None)
        })
    }

    /// SAMEPERIODLASTYEAR, DATEADD, PARALLELPERIOD, DATESYTD/QTD/MTD, PREVIOUS… and NEXT….
    fn dates(
        &mut self,
        name: &str,
        args: &[Expr],
        span: Span,
        rows: Rows<'a, '_>,
    ) -> Option<TableExpr> {
        let (min, max) = match name {
            "DATEADD" | "PARALLELPERIOD" | "DATESBETWEEN" => (3, 3),
            "DATESINPERIOD" => (4, 4),
            "DATESYTD" => (1, 2),
            _ => (1, 1),
        };
        if !self.arity(name, args, span, min, max) {
            return None;
        }
        if name == "DATEADD"
            && let Some(of) = self.single_date(&args[0])
        {
            return self.one_date_later(&of, args, rows);
        }
        let (t, c) = self.date_column(&args[0])?;
        let unit = |n: &str| match &n[n.len() - 3..] {
            "DAY" => Period::Day,
            "NTH" => Period::Month,
            "TER" => Period::Quarter,
            _ => Period::Year,
        };
        let op = match name {
            "SAMEPERIODLASTYEAR" => DateOp::Shift(-1, Period::Year),
            "DATEADD" => DateOp::Shift(self.whole(&args[1])?, self.period(&args[2])?),
            "PARALLELPERIOD" => DateOp::Parallel(self.whole(&args[1])?, self.period(&args[2])?),
            "DATESYTD" => DateOp::ToDate(
                Period::Year,
                match args.get(1) {
                    Some(y) => Some(self.year_end(y)?),
                    None => None,
                },
            ),
            "DATESINPERIOD" => {
                let anchor = self.anchor(&args[1], &c.id, false, rows);
                let n = self.whole(&args[2]);
                let p = self.period(&args[3]);
                DateOp::InPeriod(anchor?, n?, p?)
            }
            "DATESBETWEEN" => {
                let start = self.anchor(&args[1], &c.id, true, rows);
                let end = self.anchor(&args[2], &c.id, true, rows);
                DateOp::Between(start?, end?)
            }
            "DATESQTD" => DateOp::ToDate(Period::Quarter, None),
            "DATESMTD" => DateOp::ToDate(Period::Month, None),
            n if n.starts_with("PREVIOUS") => DateOp::Previous(unit(n)),
            n => DateOp::Next(unit(n)),
        };
        Some(TableExpr::Dates {
            table: t.id.clone(),
            column: c.id.clone(),
            op,
        })
    }

    /// The date column that a table of one date is of: LASTDATE or FIRSTDATE of it, one of
    /// those shifted by DATEADD, or a variable that is such a table.
    fn single_date(&self, e: &Expr) -> Option<Expr> {
        match &e.kind {
            ExprKind::Table(name) => {
                let v = (self.vars.iter().rev()).find(|v| v.name.eq_ignore_ascii_case(name))?;
                self.single_date(&v.value)
            }
            ExprKind::Call { name, args } => {
                let first = args.first()?;
                match name.to_ascii_uppercase().as_str() {
                    "LASTDATE" | "FIRSTDATE" => {
                        matches!(first.kind, ExprKind::Ref { .. }).then(|| first.clone())
                    }
                    "DATEADD" => self.single_date(first),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The date in a table of one date. One shifted twice is worked out at once, without
    /// asking whether the date column has the day in between.
    fn date_value(&mut self, e: &Expr, rows: Rows<'a, '_>) -> Option<Bound> {
        match &e.kind {
            ExprKind::Table(name) => {
                let i = (self.vars.iter()).rposition(|v| v.name.eq_ignore_ascii_case(name))?;
                if self.vars[i].depth != self.depth {
                    return self.expr(e, rows);
                }
                let value = self.vars[i].value.clone();
                let later = self.vars.split_off(i);
                let date = self.date_value(&value, rows);
                self.vars.extend(later);
                date
            }
            ExprKind::Call { name, args }
                if args.len() == 3 && name.eq_ignore_ascii_case("DATEADD") =>
            {
                self.shifted(args, rows)
            }
            _ => self.expr(e, rows),
        }
    }

    /// The date that so many days, months, quarters or years are after another.
    fn shifted(&mut self, args: &[Expr], rows: Rows<'a, '_>) -> Option<Bound> {
        let from = Box::new(self.date_value(&args[0], rows)?);
        let n = self.expr(&args[1], rows)?;
        let months = |k: i64| Bound::Binary {
            op: BinaryOp::Mul,
            left: Box::new(n.clone()),
            right: Box::new(Bound::Whole(k)),
        };
        let date = |n: Bound| Bound::Call {
            func: ScalarFunc::EDate,
            args: vec![(*from).clone(), n],
        };
        Some(match self.period(&args[2])? {
            Period::Day => Bound::Binary {
                op: BinaryOp::Add,
                left: from.clone(),
                right: Box::new(n.clone()),
            },
            Period::Month => date(months(1)),
            Period::Quarter => date(months(3)),
            Period::Year => date(months(12)),
        })
    }

    /// DATEADD of one date: the date that many days, months, quarters or years on, if the
    /// column has it.
    fn one_date_later(
        &mut self,
        column: &Expr,
        args: &[Expr],
        rows: Rows<'a, '_>,
    ) -> Option<TableExpr> {
        let (t, c) = self.date_column(column)?;
        let to = self.shifted(args, rows)?;
        let is = Bound::Binary {
            op: BinaryOp::Eq,
            left: Box::new(Bound::Column {
                table: t.id.clone(),
                column: c.id.clone(),
            }),
            right: Box::new(to),
        };
        Some(TableExpr::Filter {
            source: Box::new(TableExpr::All {
                table: t.id.clone(),
                columns: vec![c.id.clone()],
            }),
            condition: Box::new(is),
        })
    }

    /// Binds inside a filter or row context change (see `Var`).
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.depth += 1;
        let out = f(self);
        self.depth -= 1;
        out
    }

    /// A date argument of DATESINPERIOD or DATESBETWEEN: MAX, MIN, LASTDATE or
    /// FIRSTDATE of the date column itself, a DATE of constants, BLANK (when `open` is
    /// allowed), a variable defined as one of these in the same context, or any other
    /// date expression.
    fn anchor(&mut self, e: &Expr, column: &Id, open: bool, rows: Rows<'a, '_>) -> Option<Anchor> {
        self.anchor_in(e, column, open, self.vars.len(), rows)
    }

    /// `anchor` with only the first `scope` variables visible (a variable's definition
    /// sees only those defined before it).
    fn anchor_in(
        &mut self,
        e: &Expr,
        column: &Id,
        open: bool,
        scope: usize,
        rows: Rows<'a, '_>,
    ) -> Option<Anchor> {
        let number = |e: &Expr| match &e.kind {
            ExprKind::Number(_) | ExprKind::Whole(_) => true,
            ExprKind::Unary {
                op: UnaryOp::Neg,
                expr,
            } => matches!(expr.kind, ExprKind::Number(_) | ExprKind::Whole(_)),
            _ => false,
        };
        if let ExprKind::Call { name, args } = &e.kind {
            let upper = name.to_ascii_uppercase();
            match (upper.as_str(), args.len()) {
                ("MAX" | "LASTDATE" | "MIN" | "FIRSTDATE", 1)
                    if matches!(&args[0].kind, ExprKind::Ref { table: Some(_), .. }) =>
                {
                    let (_, c) = self.column_arg(&args[0])?;
                    if &c.id == column {
                        return Some(if matches!(upper.as_str(), "MAX" | "LASTDATE") {
                            Anchor::Last
                        } else {
                            Anchor::First
                        });
                    }
                }
                ("DATE", 3) if args.iter().all(number) => {
                    let y = self.whole(&args[0])?;
                    let m = self.whole(&args[1])?;
                    let d = self.whole(&args[2])?;
                    return Some(Anchor::Date(y, m, d));
                }
                ("BLANK", 0) if open => return Some(Anchor::Open),
                _ => {}
            }
        }
        // `[name]` is a measure or a column, never a variable.
        if let ExprKind::Table(name) = &e.kind {
            let found = self.vars[..scope]
                .iter()
                .rposition(|v| v.name.eq_ignore_ascii_case(name));
            // A variable from the same context stands for its definition.
            if let Some(i) = found
                && self.vars[i].depth == self.depth
            {
                let value = self.vars[i].value.clone();
                return self.anchor_in(&value, column, open, i, rows);
            }
        }
        // Anything else is a date expression evaluated in the outer context.
        Some(Anchor::Expr(Box::new(self.expr(e, rows)?)))
    }

    fn arity(&mut self, name: &str, args: &[Expr], span: Span, min: usize, max: usize) -> bool {
        if args.len() < min || args.len() > max {
            let want = if min == max {
                format!("{min}")
            } else if max == usize::MAX {
                format!("at least {min}")
            } else {
                format!("{min} to {max}")
            };
            self.err(
                span,
                format!("{name} takes {want} argument(s), not {}", args.len()),
            );
            return false;
        }
        true
    }

    /// A table expression: a table name, VALUES, DISTINCT, ALL, FILTER or a list.
    /// Whether an expression is a table (a table function, a table, a table variable).
    fn is_table(&self, e: &Expr) -> bool {
        match &e.kind {
            // VAR … RETURN gives what comes after RETURN: often one of the variables.
            ExprKind::Var { .. } => {
                let mut defined: Vec<(&str, &Expr)> = Vec::new();
                let mut at = e;
                while let ExprKind::Var {
                    name, value, body, ..
                } = &at.kind
                {
                    defined.push((name, value));
                    at = body;
                }
                while let ExprKind::Table(n) = &at.kind
                    && let Some(i) =
                        (defined.iter()).rposition(|(name, _)| name.eq_ignore_ascii_case(n))
                {
                    at = defined[i].1;
                    defined.truncate(i);
                }
                self.is_table(at)
            }
            ExprKind::Call { name, .. } => {
                TABLE_FUNCTIONS.contains(&name.to_ascii_uppercase().as_str())
            }
            ExprKind::List(_) => true,
            ExprKind::Table(name) => {
                match self
                    .vars
                    .iter()
                    .rev()
                    .find(|v| v.name.eq_ignore_ascii_case(name))
                {
                    Some(v) => v.table.is_some(),
                    None => self.model.table_by_name(name).is_some(),
                }
            }
            _ => false,
        }
    }

    /// A table variable used as a table. In the context it was defined in it is its
    /// definition, bound again (with the variables it could see). In any other its rows
    /// are the ones it had there, read by name.
    fn table_var(&mut self, name: &str, rows: Rows<'a, '_>) -> Option<Option<TableExpr>> {
        let i = self
            .vars
            .iter()
            .rposition(|v| v.name.eq_ignore_ascii_case(name))?;
        let table = self.vars[i].table.clone()?;
        // A later variable that hides one the definition may read would change it.
        let hidden = self.vars[i + 1..].iter().any(|later| {
            self.vars[..i]
                .iter()
                .any(|v| v.name.eq_ignore_ascii_case(&later.name))
        });
        if self.vars[i].depth != self.depth || hidden {
            self.vars[i].by_name = true;
            return Some(Some(TableExpr::Var {
                name: self.vars[i].name.clone(),
                value: table,
            }));
        }
        let value = self.vars[i].value.clone();
        let later = self.vars.split_off(i);
        let t = self.table_expr(&value, rows);
        self.vars.extend(later);
        Some(t)
    }

    /// A value defined inside a table expression, bound again where it is used: right when
    /// it means the same there. In another context that is so for what doesn't depend on
    /// filters, and for the columns of rows no later row of the same table hides. A related
    /// column is looked up from the innermost row, so any later row hides that.
    fn value_again(&mut self, name: &str, span: Span, rows: Rows<'a, '_>) -> Option<Bound> {
        let i = (self.vars.iter()).rposition(|v| v.name.eq_ignore_ascii_case(name))?;
        let (value, seen, same) = {
            let v = &self.vars[i];
            (v.value.clone(), v.again?, v.depth == self.depth)
        };
        let later = self.vars.split_off(i);
        let bound = self.expr(&value, rows);
        self.vars.extend(later);
        let bound = bound?;
        let mut moves = true;
        walk(&bound, &mut |x| {
            moves &= match x {
                Bound::Related { .. } => rows.len() <= seen.rows,
                Bound::Column { table, .. } => !rows[seen.rows.min(rows.len())..]
                    .iter()
                    .any(|t| t.id == *table),
                Bound::Ext { name } => {
                    !(self.exts.iter().skip(seen.exts)).any(|x| x.eq_ignore_ascii_case(name))
                }
                Bound::Number(_)
                | Bound::Whole(_)
                | Bound::Text(_)
                | Bound::Bool(_)
                | Bound::Blank
                | Bound::Var(_)
                | Bound::Call { .. }
                | Bound::Switch { .. }
                | Bound::In { .. }
                | Bound::Unary { .. }
                | Bound::Binary { .. } => true,
                _ => false,
            };
        });
        if same || moves {
            return Some(bound);
        }
        self.err(
            span,
            format!("charted can't use the variable {name} here yet: it was worked out before the rows it is now used in"),
        )
    }

    /// The value of a table that has one column and at most one row, as Power BI reads it
    /// where a value is needed. More rows are an error when it is worked out; with `single`
    /// there can't be any.
    fn one_value(&mut self, what: &str, t: TableExpr, single: bool, span: Span) -> Option<Bound> {
        let shape = t.shape(self.model);
        let [(key, name)] = shape.as_slice() else {
            return self.err(
                span,
                format!("{what} is a table of {} columns; use it inside CALCULATE, an iterator such as SUMX, or COUNTROWS", shape.len()),
            );
        };
        if t.table().is_none() && t.ext_names().is_empty() {
            return self.err(
                span,
                format!("{what} is a table; use it inside CALCULATE, an iterator such as SUMX, or COUNTROWS"),
            );
        }
        let cell = self.cell(key, name)?;
        let of = |func, arg: Option<Bound>| Bound::Aggregate {
            func,
            source: t.clone(),
            arg: arg.map(Box::new),
            param: None,
        };
        if single {
            return Some(of(AggFunc::Max, Some(cell)));
        }
        Some(Bound::Call {
            func: ScalarFunc::If,
            args: vec![
                Bound::Binary {
                    op: BinaryOp::Gt,
                    left: Box::new(of(AggFunc::CountRows, None)),
                    right: Box::new(Bound::Number(1.0)),
                },
                Bound::Call {
                    func: ScalarFunc::Error,
                    args: vec![Bound::Text(SEVERAL.into())],
                },
                of(AggFunc::Max, Some(cell)),
            ],
        })
    }

    /// A column of a table expression's rows, by its key in the table's shape.
    fn cell(&self, key: &str, name: &str) -> Option<Bound> {
        if key.starts_with('\u{0}') {
            return Some(Bound::Ext { name: name.into() });
        }
        let mut tables = self.model.tables.iter();
        let t = tables.find(|t| t.column(key).is_some())?;
        Some(Bound::Column {
            table: t.id.clone(),
            column: key.into(),
        })
    }

    /// CONTAINS ( table, column, value, … ): whether a row has these values.
    fn contains(&mut self, args: &[Expr], span: Span, rows: Rows<'a, '_>) -> Option<Bound> {
        if !self.arity("CONTAINS", args, span, 3, usize::MAX) {
            return None;
        }
        if args.len().is_multiple_of(2) {
            return self.err(
                span,
                "CONTAINS takes a table, then columns and values in pairs",
            );
        }
        let source = self.table_expr(&args[0], rows)?;
        let shape = source.shape(self.model);
        let mut pairs = Vec::new();
        for pair in args[1..].chunks(2) {
            let added = match &pair[0].kind {
                ExprKind::Ref { table: None, name } => (shape.iter())
                    .find(|(k, n)| k.starts_with('\u{0}') && n.eq_ignore_ascii_case(name))
                    .cloned(),
                _ => None,
            };
            let column = match added {
                Some(c) => c,
                None => {
                    let id = self.column_arg(&pair[0])?.1.id.clone();
                    let Some(c) = shape.iter().find(|(k, _)| *k == id) else {
                        return self.err(
                            pair[0].span,
                            "CONTAINS looks in the columns of its table, and this isn't one",
                        );
                    };
                    c.clone()
                }
            };
            pairs.push((self.expr(&pair[1], rows)?, column));
        }
        self.found(pairs, source, BinaryOp::Eq)
    }

    /// ISONORAFTER and ISAFTER ( value, value, [order], … ): whether the first values come
    /// after the second ones in a table sorted this way, or are the same (ISONORAFTER).
    fn on_or_after(
        &mut self,
        name: &str,
        args: &[Expr],
        span: Span,
        rows: Rows<'a, '_>,
    ) -> Option<Bound> {
        let mut keys = Vec::new();
        let mut rest = args;
        while let [a, b, more @ ..] = rest {
            let (a, b) = (self.expr(a, rows)?, self.expr(b, rows)?);
            let order = more.first().and_then(|o| match &o.kind {
                ExprKind::Table(_) | ExprKind::Ref { table: None, .. } => order_keyword(o),
                ExprKind::Omitted => Some(true),
                _ => None,
            });
            rest = if order.is_some() { &more[1..] } else { more };
            keys.push((a, b, order.unwrap_or(true)));
        }
        if !rest.is_empty() || keys.is_empty() {
            return self.err(
                span,
                format!("{name} takes values in pairs, each with ASC or DESC"),
            );
        }
        let is = |op, a: &Bound, b: &Bound| Bound::Binary {
            op,
            left: Box::new(a.clone()),
            right: Box::new(b.clone()),
        };
        let both = |op, a: Bound, b: Bound| Bound::Binary {
            op,
            left: Box::new(a),
            right: Box::new(b),
        };
        let mut out = Bound::Bool(name == "ISONORAFTER");
        for (i, (a, b, ascending)) in keys.iter().rev().enumerate() {
            let past = is(
                if *ascending {
                    BinaryOp::Gt
                } else {
                    BinaryOp::Lt
                },
                a,
                b,
            );
            out = if i == 0 && name == "ISONORAFTER" {
                is(
                    if *ascending {
                        BinaryOp::Ge
                    } else {
                        BinaryOp::Le
                    },
                    a,
                    b,
                )
            } else if i == 0 {
                past
            } else {
                both(
                    BinaryOp::Or,
                    past,
                    both(BinaryOp::And, is(BinaryOp::Eq, a, b), out),
                )
            };
        }
        Some(out)
    }

    /// Whether some row of `source` holds `values`, one for each of its columns (`IN`,
    /// TREATAS); `None` when it has another number of columns. The values are variables,
    /// so that the rows being searched don't hide the columns they read.
    fn found_in(&mut self, values: Vec<Bound>, source: TableExpr, op: BinaryOp) -> Option<Bound> {
        let shape = source.shape(self.model);
        if shape.len() != values.len() {
            return None;
        }
        self.found(values.into_iter().zip(shape).collect(), source, op)
    }

    /// The same for some of its columns (`CONTAINS`).
    fn found(
        &mut self,
        pairs: Vec<(Bound, (Id, String))>,
        source: TableExpr,
        op: BinaryOp,
    ) -> Option<Bound> {
        let mut lets = Vec::new();
        let mut condition: Option<Bound> = None;
        for (value, (key, name)) in pairs {
            let own = self.cell(&key, &name)?;
            self.searches += 1;
            let var = format!("__found{}", self.searches);
            lets.push((var.clone(), value));
            let same = Bound::Binary {
                op,
                left: Box::new(own),
                right: Box::new(Bound::Var(var)),
            };
            condition = Some(match condition {
                None => same,
                Some(c) => Bound::Binary {
                    op: BinaryOp::And,
                    left: Box::new(c),
                    right: Box::new(same),
                },
            });
        }
        let mut out = Bound::Binary {
            op: BinaryOp::Gt,
            left: Box::new(Bound::Aggregate {
                func: AggFunc::CountRows,
                source: TableExpr::Filter {
                    source: Box::new(source),
                    condition: Box::new(condition?),
                },
                arg: None,
                param: None,
            }),
            right: Box::new(Bound::Number(0.0)),
        };
        for (name, value) in lets.into_iter().rev() {
            out = Bound::Let {
                name,
                value: Box::new(value),
                body: Box::new(out),
            };
        }
        Some(out)
    }

    fn table_expr(&mut self, e: &Expr, rows: Rows<'a, '_>) -> Option<TableExpr> {
        if let ExprKind::Table(name) = &e.kind
            && let Some(t) = self.table_var(name, rows)
        {
            return t;
        }
        match &e.kind {
            ExprKind::Var {
                name, value, body, ..
            } => {
                let table = match self.is_table(value) {
                    true => Some(Arc::new(self.table_expr(value, rows)?)),
                    false => {
                        self.expr(value, rows)?;
                        None
                    }
                };
                let again = table.is_none().then_some(Seen {
                    rows: rows.len(),
                    exts: self.exts.len(),
                });
                self.vars.push(Var {
                    name: name.clone(),
                    value: (**value).clone(),
                    depth: self.depth,
                    table,
                    by_name: false,
                    again,
                });
                let t = self.table_expr(body, rows);
                let by_name = self.vars.pop().is_some_and(|v| v.by_name);
                if by_name {
                    return self
                        .err(value.span, format!("{name} is a table that this table expression reads in another context, which charted can't do yet"))
                        .and(None);
                }
                t
            }
            ExprKind::Table(name) => Some(TableExpr::Table(self.table(name, e.span)?.id.clone())),
            ExprKind::List(items) => {
                let width = |i: &Expr| match &i.kind {
                    ExprKind::Tuple(v) => v.len(),
                    _ => 1,
                };
                let w = items.first().map(width).unwrap_or(1);
                let mut out = Vec::new();
                let mut ok = true;
                for i in items {
                    if width(i) != w {
                        self.err(i.span, format!("every row of the table needs {w} values"));
                        ok = false;
                        continue;
                    }
                    let cells: Vec<&Expr> = match &i.kind {
                        ExprKind::Tuple(v) => v.iter().collect(),
                        _ => vec![i],
                    };
                    let row: Vec<Option<Bound>> = cells.into_iter().map(|c| self.expr(c, rows)).collect();
                    match row.into_iter().collect::<Option<Vec<_>>>() {
                        Some(r) => out.push(r),
                        None => ok = false,
                    }
                }
                ok.then_some(TableExpr::List(out))
            }
            ExprKind::Call { name, args } => {
                let upper = name.to_ascii_uppercase();
                match upper.as_str() {
                    "VALUES" | "DISTINCT" => {
                        if !self.arity(&upper, args, e.span, 1, 1) {
                            return None;
                        }
                        // VALUES ( table ) has the blank row a table on the one side of a
                        // relationship gets for unmatched keys; DISTINCT ( table ) and the
                        // table itself don't (as in Power BI).
                        let table = matches!(&args[0].kind, ExprKind::Table(n) if !self.vars.iter().any(|v| v.name.eq_ignore_ascii_case(n)));
                        if !table && self.is_table(&args[0]) {
                            if upper == "VALUES" {
                                return self.err(args[0].span, "VALUES takes a column or a table's name; use DISTINCT for a table expression").and(None);
                            }
                            let t = self.table_expr(&args[0], rows)?;
                            if !t.distinct() {
                                return self.err(args[0].span, "charted can't yet remove the duplicate rows of this table").and(None);
                            }
                            return Some(t);
                        }
                        if let ExprKind::Table(tn) = &args[0].kind {
                            let t = self.table(tn, args[0].span)?;
                            if upper == "DISTINCT" {
                                return Some(TableExpr::Table(t.id.clone()));
                            }
                            // Empty columns means the whole table, as `ALL ( table )` does. A
                            // one-column table must not look like `VALUES` of that column.
                            return Some(TableExpr::Values {
                                table: t.id.clone(),
                                columns: Vec::new(),
                            });
                        }
                        let (t, c) = self.column_arg(&args[0])?;
                        Some(TableExpr::Values {
                            table: t.id.clone(),
                            columns: vec![c.id.clone()],
                        })
                    }
                    "ALL" | "REMOVEFILTERS" => {
                        let (table, columns) = self.all_args(&upper, args, e.span)?;
                        Some(TableExpr::All { table, columns })
                    }
                    "ALLSELECTED" => {
                        let (table, columns) = self.all_args(&upper, args, e.span)?;
                        Some(TableExpr::AllSelected { table, columns })
                    }
                    "ADDCOLUMNS" | "SELECTCOLUMNS" => {
                        let fewest = if upper == "ADDCOLUMNS" { 3 } else { 2 };
                        if !self.arity(&upper, args, e.span, fewest, usize::MAX) {
                            return None;
                        }
                        let source = self.table_expr(&args[0], rows)?;
                        let inner = self.inner_rows(&source, rows, args[0].span, &upper)?;
                        let mut cols = Vec::new();
                        let mut rest = &args[1..];
                        while let [first, more @ ..] = rest {
                            // SELECTCOLUMNS takes a column without a new name too.
                            if let (ExprKind::Ref { name, .. }, "SELECTCOLUMNS") = (&first.kind, upper.as_str()) {
                                let x = self.with_row(&source, |b| b.expr(first, &inner))?;
                                cols.push((name.clone(), x));
                                rest = more;
                                continue;
                            }
                            if more.is_empty() {
                                return self.err(e.span, format!("{upper} takes a table, then names and expressions in pairs")).and(None);
                            }
                            let pair = &rest[..2];
                            rest = &more[1..];
                            let ExprKind::Text(name) = &pair[0].kind else {
                                return self.err(pair[0].span, "the new column's name, as text").and(None);
                            };
                            let x = self.with_row(&source, |b| b.expr(&pair[1], &inner))?;
                            cols.push((name.clone(), x));
                        }
                        Some(if upper == "ADDCOLUMNS" {
                            TableExpr::AddColumns { source: Box::new(source), cols }
                        } else {
                            TableExpr::SelectColumns { source: Box::new(source), cols }
                        })
                    }
                    "SUMMARIZE" => {
                        if !self.arity(&upper, args, e.span, 2, usize::MAX) {
                            return None;
                        }
                        let source = self.table_expr(&args[0], rows)?;
                        let first = args.iter().skip(1).position(|a| matches!(a.kind, ExprKind::Text(_))).map(|i| i + 1).unwrap_or(args.len());
                        let mut group = Vec::new();
                        for a in &args[1..first] {
                            let (t, c) = self.column_arg(a)?;
                            // The table's own columns and those it can look up (its
                            // expanded table): a many-to-many relationship looks up none.
                            let own = source.table().is_none_or(|x| *x == t.id || reaches(self.model, x, &t.id));
                            if !own && !source.carried(self.model).contains(&c.id) {
                                return self.err(a.span, format!("SUMMARIZE can't group by '{}'[{}]: the table has no such column, and no many-to-one relationship leads to it", t.name, c.name)).and(None);
                            }
                            group.push((t.id.clone(), c.id.clone()));
                        }
                        let table = Box::new(TableExpr::Summarize { source: Box::new(source), group });
                        if first == args.len() {
                            return Some(*table);
                        }
                        // Added columns are evaluated per group, as CALCULATE would.
                        let cols = self.pairs(&args[first..], &table, rows)?;
                        Some(TableExpr::AddColumns { source: table, cols })
                    }
                    "SUMMARIZECOLUMNS" => {
                        let first = args.iter().position(|a| matches!(a.kind, ExprKind::Text(_))).unwrap_or(args.len());
                        let mut group = Vec::new();
                        let mut filters = Vec::new();
                        for a in &args[..first] {
                            if matches!(a.kind, ExprKind::Ref { table: Some(_), .. }) {
                                let (t, c) = self.column_arg(a)?;
                                group.push((t.id.clone(), c.id.clone()));
                            } else {
                                filters.push(self.filter_arg(a, rows)?);
                            }
                        }
                        if group.is_empty() {
                            return self.err(e.span, "SUMMARIZECOLUMNS needs at least one column to group by").and(None);
                        }
                        let shape = TableExpr::SummarizeColumns { group: group.clone(), filters: filters.clone(), cols: Vec::new() };
                        let cols = self.pairs(&args[first..], &shape, rows)?;
                        Some(TableExpr::SummarizeColumns { group, filters, cols })
                    }
                    "GENERATE" => {
                        if !self.arity(&upper, args, e.span, 2, 2) {
                            return None;
                        }
                        let left = self.table_expr(&args[0], rows)?;
                        let inner = self.inner_rows(&left, rows, args[0].span, &upper)?;
                        let right = self.with_row(&left, |b| b.table_expr(&args[1], &inner))?;
                        let (l, r) = (left.shape(self.model), right.shape(self.model));
                        if let Some((_, n)) = r.iter().find(|c| l.contains(c)) {
                            return self.err(e.span, format!("GENERATE's tables both have the column [{n}]; rename one with SELECTCOLUMNS")).and(None);
                        }
                        Some(TableExpr::Generate { left: Box::new(left), right: Box::new(right), per_row: true })
                    }
                    "CROSSJOIN" => {
                        if !self.arity(&upper, args, e.span, 2, usize::MAX) {
                            return None;
                        }
                        let tables: Vec<Option<TableExpr>> = args.iter().map(|a| self.table_expr(a, rows)).collect();
                        let mut joined: Option<TableExpr> = None;
                        for (t, a) in tables.into_iter().zip(args) {
                            let right = t?;
                            let Some(left) = joined else {
                                joined = Some(right);
                                continue;
                            };
                            let shape = left.shape(self.model);
                            if let Some((_, n)) = right.shape(self.model).iter().find(|c| shape.contains(c)) {
                                return self.err(a.span, format!("CROSSJOIN's tables both have the column [{n}]; rename one with SELECTCOLUMNS")).and(None);
                            }
                            joined = Some(TableExpr::Generate { left: Box::new(left), right: Box::new(right), per_row: false });
                        }
                        joined
                    }
                    "ROW" => {
                        if !self.arity(&upper, args, e.span, 2, usize::MAX) {
                            return None;
                        }
                        if !args.len().is_multiple_of(2) {
                            return self.err(e.span, "ROW takes names and expressions in pairs").and(None);
                        }
                        let mut cols = Vec::new();
                        for pair in args.chunks(2) {
                            let ExprKind::Text(name) = &pair[0].kind else {
                                return self.err(pair[0].span, "the new column's name, as text").and(None);
                            };
                            cols.push((name.clone(), self.expr(&pair[1], rows)?));
                        }
                        Some(TableExpr::SelectColumns {
                            source: Box::new(TableExpr::List(vec![vec![Bound::Whole(1)]])),
                            cols,
                        })
                    }
                    "DATATABLE" => self.data_table(args, e.span),
                    "CALENDAR" => {
                        if !self.arity(&upper, args, e.span, 2, 2) {
                            return None;
                        }
                        let start = self.expr(&args[0], rows);
                        let end = self.expr(&args[1], rows);
                        Some(TableExpr::Calendar { start: Box::new(start?), end: Box::new(end?) })
                    }
                    "GENERATESERIES" => {
                        if !self.arity(&upper, args, e.span, 2, 3) {
                            return None;
                        }
                        let start = self.expr(&args[0], rows);
                        let end = self.expr(&args[1], rows);
                        let step = match args.get(2) {
                            Some(a) => self.expr(a, rows),
                            None => Some(Bound::Number(1.0)),
                        };
                        Some(TableExpr::GenerateSeries { start: Box::new(start?), end: Box::new(end?), step: Box::new(step?) })
                    }
                    "CALCULATETABLE" | "RELATEDTABLE" => {
                        let max = if upper == "RELATEDTABLE" { 1 } else { usize::MAX };
                        if !self.arity(&upper, args, e.span, 1, max) {
                            return None;
                        }
                        // Its table is read in the context its filters make: a variable
                        // in it keeps the rows it has here.
                        let source = self.nested(|b| b.table_expr(&args[0], rows))?;
                        let filters: Vec<Option<FilterArg>> = args[1..].iter().map(|a| self.filter_arg(a, rows)).collect();
                        Some(TableExpr::CalculateTable {
                            source: Box::new(source),
                            filters: filters.into_iter().collect::<Option<Vec<_>>>()?,
                        })
                    }
                    "TOPN" => {
                        if !self.arity(&upper, args, e.span, 3, usize::MAX) {
                            return None;
                        }
                        let n = self.expr(&args[0], rows);
                        let source = self.table_expr(&args[1], rows)?;
                        let inner = self.inner_rows(&source, rows, args[1].span, "TOPN")?;
                        // Order expressions, each optionally followed by ASC or DESC.
                        let mut order: Vec<(Bound, bool)> = Vec::new();
                        let mut i = 2;
                        while i < args.len() {
                            let o = self.with_row(&source, |b| b.expr(&args[i], &inner))?;
                            let asc = match args.get(i + 1).and_then(order_keyword) {
                                Some(a) => {
                                    i += 1;
                                    a
                                }
                                None => false,
                            };
                            order.push((o, asc));
                            i += 1;
                        }
                        Some(TableExpr::TopN {
                            n: Box::new(n?),
                            source: Box::new(source),
                            order,
                        })
                    }
                    "KEEPFILTERS" => {
                        if !self.arity(&upper, args, e.span, 1, 1) {
                            return None;
                        }
                        Some(TableExpr::Keep {
                            source: Box::new(self.table_expr(&args[0], rows)?),
                        })
                    }
                    "FIRSTNONBLANK" | "LASTNONBLANK" => self.nonblank(&upper, args, e.span, rows),
                    "FILTER" => {
                        if !self.arity(&upper, args, e.span, 2, 2) {
                            return None;
                        }
                        let source = self.table_expr(&args[0], rows)?;
                        let inner = self.inner_rows(&source, rows, args[0].span, "FILTER")?;
                        let condition = self.with_row(&source, |b| b.expr(&args[1], &inner))?;
                        Some(TableExpr::Filter {
                            source: Box::new(source),
                            condition: Box::new(condition),
                        })
                    }
                    "SAMEPERIODLASTYEAR" | "DATEADD" | "PARALLELPERIOD" | "DATESYTD" | "DATESQTD" | "DATESMTD" | "DATESINPERIOD" | "DATESBETWEEN" | "PREVIOUSDAY" | "PREVIOUSMONTH" | "PREVIOUSQUARTER" | "PREVIOUSYEAR" | "NEXTDAY" | "NEXTMONTH" | "NEXTQUARTER" | "NEXTYEAR" => self.dates(&upper, args, e.span, rows),
                    _ if KNOWN.contains(&upper.as_str()) || NOT_YET.contains(&upper.as_str()) => {
                        self.err(e.span, unknown(name)).and(None)
                    }
                    _ => self
                        .err(
                            e.span,
                            format!("{upper} doesn't return a table charted can use here (try a table name, VALUES, ALL or FILTER)"),
                        )
                        .and(None),
                }
            }
            _ => self
                .err(e.span, "this needs a table, such as Sales, VALUES ( Product[Category] ) or FILTER ( … )")
                .and(None),
        }
    }

    /// DATATABLE ( name, type, …, { { value, … }, … } ): a table written out, its values
    /// constants of the types given.
    fn data_table(&mut self, args: &[Expr], span: Span) -> Option<TableExpr> {
        if args.len() < 3 || args.len().is_multiple_of(2) {
            return self
                .err(span, "DATATABLE takes names and types in pairs, then the rows as { { value, … }, … }")
                .and(None);
        }
        let (columns, rows) = args.split_at(args.len() - 1);
        let mut types = Vec::new();
        for pair in columns.chunks(2) {
            let ExprKind::Text(name) = &pair[0].kind else {
                return self
                    .err(pair[0].span, "the new column's name, as text")
                    .and(None);
            };
            let keyword = match &pair[1].kind {
                ExprKind::Table(t) => t.to_ascii_uppercase(),
                _ => String::new(),
            };
            let ty = match keyword.as_str() {
                "INTEGER" => DataType::Int64,
                "DOUBLE" | "CURRENCY" => DataType::Double,
                "STRING" => DataType::String,
                "BOOLEAN" => DataType::Boolean,
                "DATETIME" => DataType::DateTime,
                _ => {
                    return self
                        .err(
                            pair[1].span,
                            "the type is INTEGER, DOUBLE, STRING, BOOLEAN, CURRENCY or DATETIME",
                        )
                        .and(None);
                }
            };
            types.push((name.clone(), ty));
        }
        let ExprKind::List(items) = &rows[0].kind else {
            return self
                .err(
                    rows[0].span,
                    "DATATABLE's rows are written { { value, … }, … }",
                )
                .and(None);
        };
        let mut out = Vec::new();
        for item in items {
            let ExprKind::List(cells) = &item.kind else {
                return self
                    .err(item.span, "each row is written { value, … }")
                    .and(None);
            };
            if cells.len() != types.len() {
                return self
                    .err(item.span, format!("every row needs {} values", types.len()))
                    .and(None);
            }
            let mut row = Vec::new();
            for (cell, (_, ty)) in cells.iter().zip(&types) {
                let Some(value) = constant(cell, *ty) else {
                    return self
                        .err(cell.span, "DATATABLE takes constants of the column's type")
                        .and(None);
                };
                row.push(value);
            }
            out.push(row);
        }
        if out.is_empty() {
            return self
                .err(rows[0].span, "charted's DATATABLE needs at least one row")
                .and(None);
        }
        let names = list_names(&out);
        Some(TableExpr::SelectColumns {
            source: Box::new(TableExpr::List(out)),
            cols: types
                .into_iter()
                .zip(names)
                .map(|((name, _), from)| (name, Bound::Ext { name: from }))
                .collect(),
        })
    }

    /// ALL/REMOVEFILTERS/ALLSELECTED arguments: a table, or columns of one table.
    fn all_args(&mut self, name: &str, args: &[Expr], span: Span) -> Option<(Id, Vec<Id>)> {
        if args.is_empty() {
            return self
                .err(
                    span,
                    format!(
                        "{name} without arguments only works as a CALCULATE filter; name a table or columns"
                    ),
                )
                .and(None);
        }
        if let [
            Expr {
                kind: ExprKind::Table(tn),
                span: s,
            },
        ] = args
        {
            return Some((self.table(tn, *s)?.id.clone(), Vec::new()));
        }
        let mut table: Option<Id> = None;
        let mut columns = Vec::new();
        for a in args {
            let (t, c) = self.column_arg(a)?;
            if table.as_ref().is_some_and(|x| x != &t.id) {
                return self
                    .err(
                        a.span,
                        format!("all columns given to {name} must belong to one table"),
                    )
                    .and(None);
            }
            table = Some(t.id.clone());
            columns.push(c.id.clone());
        }
        Some((table?, columns))
    }

    /// A CALCULATE filter argument.
    fn filter_arg(&mut self, e: &Expr, rows: Rows<'a, '_>) -> Option<FilterArg> {
        if let ExprKind::Table(name) = &e.kind
            && let Some(t) = self.table_var(name, rows)
        {
            return Some(FilterArg::Table(t?));
        }
        if matches!(e.kind, ExprKind::Var { .. }) && self.is_table(e) {
            return Some(FilterArg::Table(self.table_expr(e, rows)?));
        }
        if let ExprKind::Call { name, args } = &e.kind {
            let upper = name.to_ascii_uppercase();
            match upper.as_str() {
                // Without arguments, they clear the whole model's filters (only allowed
                // as a CALCULATE filter, as in DAX).
                "ALL" | "REMOVEFILTERS" if args.is_empty() => return Some(FilterArg::RemoveAll),
                "ALL" | "REMOVEFILTERS" => {
                    let (table, columns) = self.all_args(&upper, args, e.span)?;
                    return Some(FilterArg::RemoveFilters { table, columns });
                }
                "ALLSELECTED" => {
                    let (table, columns) = self.all_args(&upper, args, e.span)?;
                    return Some(FilterArg::RemoveGrouping { table, columns });
                }
                "ALLEXCEPT" => {
                    if !self.arity(&upper, args, e.span, 2, usize::MAX) {
                        return None;
                    }
                    let ExprKind::Table(tn) = &args[0].kind else {
                        return self
                            .err(args[0].span, "ALLEXCEPT starts with a table name")
                            .and(None);
                    };
                    let t = self.table(tn, args[0].span)?;
                    let mut keep = Vec::new();
                    for a in &args[1..] {
                        keep.push(self.column_arg(a)?.1.id.clone());
                    }
                    return Some(FilterArg::AllExcept {
                        table: t.id.clone(),
                        keep,
                    });
                }
                "KEEPFILTERS" => {
                    if !self.arity(&upper, args, e.span, 1, 1) {
                        return None;
                    }
                    return Some(FilterArg::Keep(Box::new(self.filter_arg(&args[0], rows)?)));
                }
                "USERELATIONSHIP" => {
                    if !self.arity(&upper, args, e.span, 2, 2) {
                        return None;
                    }
                    let (ta, ca) = self.column_arg(&args[0])?;
                    let (tb, cb) = self.column_arg(&args[1])?;
                    let found = self.model.relationships.iter().find(|r| {
                        (r.from_column == ca.id && r.to_column == cb.id)
                            || (r.from_column == cb.id && r.to_column == ca.id)
                    });
                    return match found {
                        Some(r) => Some(FilterArg::UseRelationship(r.id.clone())),
                        None => self
                            .err(
                                e.span,
                                format!(
                                    "there's no relationship between '{}'[{}] and '{}'[{}]",
                                    ta.name, ca.name, tb.name, cb.name
                                ),
                            )
                            .and(None),
                    };
                }
                "TREATAS" => return self.treatas(args, e.span, rows),
                _ if KNOWN.contains(&upper.as_str()) || NOT_YET.contains(&upper.as_str()) => {
                    return self.err(e.span, unknown(name)).and(None);
                }
                "ROW" | "FILTER" | "VALUES" | "DISTINCT" | "TOPN" | "CALCULATETABLE"
                | "RELATEDTABLE" | "ADDCOLUMNS" | "SELECTCOLUMNS" | "SUMMARIZE"
                | "SUMMARIZECOLUMNS" | "GENERATE" | "CROSSJOIN" | "FIRSTNONBLANK"
                | "LASTNONBLANK" | "SAMEPERIODLASTYEAR" | "DATEADD" | "PARALLELPERIOD"
                | "DATESYTD" | "DATESQTD" | "DATESMTD" | "DATESINPERIOD" | "DATESBETWEEN"
                | "PREVIOUSDAY" | "PREVIOUSMONTH" | "PREVIOUSQUARTER" | "PREVIOUSYEAR"
                | "NEXTDAY" | "NEXTMONTH" | "NEXTQUARTER" | "NEXTYEAR" => {
                    let t = self.table_expr(e, rows)?;
                    return Some(FilterArg::Table(t));
                }
                _ => {}
            }
        }
        if let ExprKind::Table(name) = &e.kind {
            return Some(FilterArg::Table(TableExpr::Table(
                self.table(name, e.span)?.id.clone(),
            )));
        }
        // A boolean condition over columns of one table: FILTER ( ALL ( columns ), condition ).
        let mut cols: Vec<(Id, Id)> = Vec::new();
        let short = |name: &str| {
            let other = self.exts.iter().any(|x| x.eq_ignore_ascii_case(name))
                || self.measure_named(name).is_some();
            let (t, c) = self.home_column(name).filter(|_| !other)?;
            Some((t.id.clone(), c.id.clone()))
        };
        collect_refs(self.model, &short, e, &mut cols);
        let Some((table, _)) = cols.first().cloned() else {
            return self
                .err(
                    e.span,
                    "a filter condition needs a column, such as Product[Color] = \"Red\"",
                )
                .and(None);
        };
        if cols.iter().any(|(t, _)| *t != table) {
            return self
                .err(
                    e.span,
                    "a filter condition can only use columns of one table; use FILTER for more",
                )
                .and(None);
        }
        let t = self.model.table(&table)?;
        let mut inner: Vec<&Table> = rows.to_vec();
        inner.push(t);
        let condition = self.nested(|b| b.expr(e, &inner))?;
        let mut columns: Vec<Id> = Vec::new();
        for (_, c) in cols {
            if !columns.contains(&c) {
                columns.push(c);
            }
        }
        Some(FilterArg::Table(TableExpr::Filter {
            source: Box::new(TableExpr::All { table, columns }),
            condition: Box::new(condition),
        }))
    }

    /// TREATAS ( table, columns… ) as a CALCULATE filter: the target columns keep the
    /// values (or combinations) found in the table's rows. It's
    /// FILTER ( ALL ( columns ), the row's values are among the table's ), so values the
    /// columns don't have are dropped, as in Power BI. The columns must be of one table.
    fn treatas(&mut self, args: &[Expr], span: Span, rows: Rows<'a, '_>) -> Option<FilterArg> {
        if !self.arity("TREATAS", args, span, 2, usize::MAX) {
            return None;
        }
        let source = self.table_expr(&args[0], rows)?;
        let mut target: Option<Id> = None;
        let mut columns = Vec::new();
        for a in &args[1..] {
            let (t, c) = self.column_arg(a)?;
            if target.as_ref().is_some_and(|x| x != &t.id) {
                return self
                    .err(
                        a.span,
                        "charted's TREATAS needs its columns to be of one table",
                    )
                    .and(None);
            }
            target = Some(t.id.clone());
            columns.push(c.id.clone());
        }
        let target = target?;
        let column = |c: &Id| Bound::Column {
            table: target.clone(),
            column: c.clone(),
        };
        let condition = match &source {
            // A list of values: IN.
            TableExpr::List(items) if columns.len() == 1 && items.iter().all(|r| r.len() == 1) => {
                Bound::In {
                    value: Box::new(column(&columns[0])),
                    list: items.iter().map(|r| r[0].clone()).collect(),
                }
            }
            // New columns, and the columns' own values: the row's must not be read as the
            // source's.
            _ if source
                .columns()
                .is_some_and(|s| s.is_empty() || s.iter().any(|c| columns.contains(c))) =>
            {
                let values = columns.iter().map(column).collect();
                match self.found_in(values, source.clone(), BinaryOp::StrictEq) {
                    Some(found) => found,
                    None => {
                        return self
                            .err(span, "TREATAS needs as many columns as its table has")
                            .and(None);
                    }
                }
            }
            _ => {
                let (Some(st), Some(sc)) = (source.table(), source.columns()) else {
                    return self
                        .err(args[0].span, "charted's TREATAS reads columns of a model table, such as VALUES ( T[c] )")
                        .and(None);
                };
                if sc.len() != columns.len() {
                    return self
                        .err(
                            span,
                            format!(
                                "TREATAS has {} columns to fill but its table has {}",
                                columns.len(),
                                sc.len()
                            ),
                        )
                        .and(None);
                }
                // Some row of the table has the same values: COUNTROWS ( FILTER ( table,
                // its columns == the row's ) ) > 0.
                let mut matches: Option<Bound> = None;
                for (s, c) in sc.iter().zip(&columns) {
                    let eq = Bound::Binary {
                        op: BinaryOp::StrictEq,
                        left: Box::new(Bound::Column {
                            table: st.clone(),
                            column: s.clone(),
                        }),
                        right: Box::new(column(c)),
                    };
                    matches = Some(match matches {
                        None => eq,
                        Some(m) => Bound::Binary {
                            op: BinaryOp::And,
                            left: Box::new(m),
                            right: Box::new(eq),
                        },
                    });
                }
                Bound::Binary {
                    op: BinaryOp::Gt,
                    left: Box::new(Bound::Aggregate {
                        func: AggFunc::CountRows,
                        source: TableExpr::Filter {
                            source: Box::new(source.clone()),
                            condition: Box::new(matches?),
                        },
                        arg: None,
                        param: None,
                    }),
                    right: Box::new(Bound::Number(0.0)),
                }
            }
        };
        Some(FilterArg::Table(TableExpr::Filter {
            source: Box::new(TableExpr::All {
                table: target,
                columns,
            }),
            condition: Box::new(condition),
        }))
    }

    fn call(&mut self, name: &str, args: &[Expr], span: Span, rows: Rows<'a, '_>) -> Option<Bound> {
        let upper = name.to_ascii_uppercase();
        let simple_agg = match upper.as_str() {
            "SUM" => Some(AggFunc::Sum),
            "AVERAGE" | "AVERAGEA" => Some(AggFunc::Average),
            "MIN" | "MINA" if args.len() == 1 => Some(AggFunc::Min),
            "MAX" | "MAXA" if args.len() == 1 => Some(AggFunc::Max),
            "COUNT" | "COUNTA" => Some(AggFunc::Count),
            "COUNTBLANK" => Some(AggFunc::CountBlank),
            "DISTINCTCOUNT" => Some(AggFunc::DistinctCount),
            "DISTINCTCOUNTNOBLANK" | "APPROXIMATEDISTINCTCOUNT" => {
                Some(AggFunc::DistinctCountNoBlank)
            }
            "MEDIAN" => Some(AggFunc::Median),
            "PERCENTILE.INC" => Some(AggFunc::PercentileInc),
            "PERCENTILE.EXC" => Some(AggFunc::PercentileExc),
            "STDEV.S" => Some(AggFunc::StdevS),
            "STDEV.P" => Some(AggFunc::StdevP),
            "VAR.S" => Some(AggFunc::VarS),
            "VAR.P" => Some(AggFunc::VarP),
            "PRODUCT" => Some(AggFunc::Product),
            "GEOMEAN" => Some(AggFunc::GeoMean),
            _ => None,
        };
        if let Some(func) = simple_agg {
            let k = func.takes_k() as usize;
            if !self.arity(&upper, args, span, 1 + k, 1 + k) {
                return None;
            }
            let (t, col) = self.column_arg(&args[0])?;
            if func.numeric() && !col.data_type.is_numeric() {
                return self.err(
                    args[0].span,
                    format!(
                        "{upper} can't work with {} values; '{}'[{}] isn't numeric",
                        type_name(col.data_type),
                        t.name,
                        col.name
                    ),
                );
            }
            let param = match args.get(1) {
                Some(a) => Some(Box::new(self.expr(a, rows)?)),
                None => None,
            };
            let column = Bound::Column {
                table: t.id.clone(),
                column: col.id.clone(),
            };
            let mut source = TableExpr::Table(t.id.clone());
            // These leave out the column's blanks, where MEDIANX and PERCENTILEX of the same
            // column count them (Power BI Desktop, December 2026).
            if func == AggFunc::Median || func.takes_k() {
                let not = |x| Bound::Call {
                    func: ScalarFunc::Not,
                    args: vec![x],
                };
                source = TableExpr::Filter {
                    source: Box::new(source),
                    condition: Box::new(not(Bound::Call {
                        func: ScalarFunc::IsBlank,
                        args: vec![column.clone()],
                    })),
                };
            }
            return Some(Bound::Aggregate {
                func,
                source,
                arg: Some(Box::new(column)),
                param,
            });
        }
        let iterator = match upper.as_str() {
            "SUMX" => Some(AggFunc::Sum),
            "AVERAGEX" => Some(AggFunc::Average),
            "MINX" => Some(AggFunc::Min),
            "MAXX" => Some(AggFunc::Max),
            "COUNTX" | "COUNTAX" => Some(AggFunc::Count),
            "MEDIANX" => Some(AggFunc::Median),
            "PERCENTILEX.INC" => Some(AggFunc::PercentileInc),
            "PERCENTILEX.EXC" => Some(AggFunc::PercentileExc),
            "STDEVX.S" => Some(AggFunc::StdevS),
            "STDEVX.P" => Some(AggFunc::StdevP),
            "VARX.S" => Some(AggFunc::VarS),
            "VARX.P" => Some(AggFunc::VarP),
            "PRODUCTX" => Some(AggFunc::Product),
            "GEOMEANX" => Some(AggFunc::GeoMean),
            _ => None,
        };
        if let Some(func) = iterator {
            let k = func.takes_k() as usize;
            if !self.arity(&upper, args, span, 2 + k, 2 + k) {
                return None;
            }
            let source = self.table_expr(&args[0], rows)?;
            let inner = self.inner_rows(&source, rows, args[0].span, &upper)?;
            let arg = self.with_row(&source, |b| b.expr(&args[1], &inner))?;
            let param = match args.get(2) {
                Some(a) => Some(Box::new(self.expr(a, rows)?)),
                None => None,
            };
            return Some(Bound::Aggregate {
                func,
                source,
                arg: Some(Box::new(arg)),
                param,
            });
        }
        match upper.as_str() {
            "CONCATENATEX" => {
                if !self.arity(&upper, args, span, 2, 5) {
                    return None;
                }
                let source = self.table_expr(&args[0], rows)?;
                let inner = self.inner_rows(&source, rows, args[0].span, "CONCATENATEX")?;
                let expr = self.with_row(&source, |b| b.expr(&args[1], &inner));
                let delimiter = match args.get(2).map(|a| &a.kind) {
                    Some(ExprKind::Text(d)) => d.clone(),
                    Some(ExprKind::Omitted) | None => String::new(),
                    Some(_) => return self.err(args[2].span, "charted needs the delimiter written as text"),
                };
                let order = match args.get(3) {
                    Some(Expr { kind: ExprKind::Omitted, .. }) | None => None,
                    Some(o) => {
                        let o = self.with_row(&source, |b| b.expr(o, &inner))?;
                        let asc = args.get(4).and_then(order_keyword).unwrap_or(true);
                        Some((Box::new(o), asc))
                    }
                };
                Some(Bound::ConcatX {
                    source,
                    expr: Box::new(expr?),
                    delimiter,
                    order,
                })
            }
            "RANKX" => {
                if !self.arity(&upper, args, span, 2, 5) {
                    return None;
                }
                let source = self.table_expr(&args[0], rows)?;
                let inner = self.inner_rows(&source, rows, args[0].span, "RANKX")?;
                let expr = self.with_row(&source, |b| b.expr(&args[1], &inner));
                let value = match args.get(2) {
                    Some(Expr { kind: ExprKind::Omitted, .. }) | None => None,
                    Some(v) => Some(Box::new(self.expr(v, rows)?)),
                };
                let keyword = |e: Option<&Expr>| match e.map(|e| &e.kind) {
                    Some(ExprKind::Table(n) | ExprKind::Ref { table: None, name: n }) => Some(n.to_ascii_uppercase()),
                    Some(ExprKind::Number(n)) => Some(if *n == 0.0 { "DESC".into() } else { "ASC".into() }),
                    Some(ExprKind::Whole(n)) => Some(if *n == 0 { "DESC".into() } else { "ASC".into() }),
                    Some(ExprKind::Bool(b)) => Some(if *b { "ASC".into() } else { "DESC".into() }),
                    Some(ExprKind::Omitted) | None => Some(String::new()),
                    _ => None,
                };
                let ascending = match keyword(args.get(3)).as_deref() {
                    Some("ASC") => true,
                    Some("DESC" | "") => false,
                    _ => return self.err(args[3].span, "the order is ASC or DESC"),
                };
                let dense = match keyword(args.get(4)).as_deref() {
                    Some("DENSE") => true,
                    Some("SKIP" | "") => false,
                    _ => return self.err(args[4].span, "ties are SKIP or DENSE"),
                };
                Some(Bound::Rank {
                    source,
                    expr: Box::new(expr?),
                    value,
                    ascending,
                    dense,
                })
            }
            "COUNTROWS" | "ISEMPTY" => {
                if !self.arity(&upper, args, span, 1, 1) {
                    return None;
                }
                let source = self.table_expr(&args[0], rows)?;
                if source.table().is_none() && source.ext_names().is_empty() {
                    return self.err(args[0].span, format!("{upper} of a list of values isn't supported yet"));
                }
                let count = Bound::Aggregate {
                    func: AggFunc::CountRows,
                    source,
                    arg: None,
                    param: None,
                };
                // ISEMPTY: no rows, which COUNTROWS gives as blank.
                Some(if upper == "ISEMPTY" {
                    Bound::Call {
                        func: ScalarFunc::IsBlank,
                        args: vec![count],
                    }
                } else {
                    count
                })
            }
            "CALCULATE" => {
                if !self.arity(&upper, args, span, 1, usize::MAX) {
                    return None;
                }
                let expr = self.nested(|b| b.expr(&args[0], rows));
                let filters: Vec<Option<FilterArg>> = args[1..].iter().map(|a| self.filter_arg(a, rows)).collect();
                Some(Bound::Calculate {
                    expr: Box::new(expr?),
                    filters: filters.into_iter().collect::<Option<Vec<_>>>()?,
                })
            }
            "NAMEOF" => {
                if !self.arity(&upper, args, span, 1, 1) {
                    return None;
                }
                let name = self.name_of(&args[0])?;
                Some(Bound::Text(name))
            }
            "RELATED" => {
                if !self.arity(&upper, args, span, 1, 1) {
                    return None;
                }
                let (t, c) = self.column_arg(&args[0])?;
                let Some(r) = rows.last() else {
                    return self.err(span, "RELATED needs a row context (use it inside SUMX, FILTER or a calculated column)");
                };
                if r.id != t.id && !reaches(self.model, &r.id, &t.id) {
                    return self.err(
                        span,
                        format!("'{}' isn't related to '{}' through active relationships on its one side", t.name, r.name),
                    );
                }
                Some(Bound::Related {
                    table: t.id.clone(),
                    column: c.id.clone(),
                })
            }
            "EARLIER" => {
                if !self.arity(&upper, args, span, 1, 2) {
                    return None;
                }
                let (t, c) = self.column_arg(&args[0])?;
                let n = match args.get(1) {
                    Some(a) => self.whole(a)?,
                    None => 1,
                };
                let levels = rows.iter().filter(|r| r.id == t.id).count();
                if n < 1 || levels <= n as usize {
                    return self.err(
                        span,
                        format!("EARLIER needs {} row contexts on '{}' (an iterator such as FILTER inside a calculated column)", n + 1, t.name),
                    );
                }
                Some(Bound::Earlier {
                    table: t.id.clone(),
                    column: c.id.clone(),
                    n: n as usize,
                })
            }
            "PATH" => {
                if !self.arity(&upper, args, span, 2, 2) {
                    return None;
                }
                let (t, id) = self.column_arg(&args[0])?;
                let (pt, parent) = self.column_arg(&args[1])?;
                if pt.id != t.id {
                    return self.err(span, "PATH's id and parent columns must be columns of one table");
                }
                if !rows.iter().any(|r| r.id == t.id) {
                    return self.err(span, format!("PATH needs a row of '{}': use it in a calculated column of that table", t.name));
                }
                Some(Bound::Path {
                    table: t.id.clone(),
                    id: id.id.clone(),
                    parent: parent.id.clone(),
                })
            }
            "PATHITEM" | "PATHITEMREVERSE" => {
                // The third argument: TEXT (0, the default) or INTEGER (1), which reads
                // the item as a number.
                if !self.arity(&upper, args, span, 2, 3) {
                    return None;
                }
                let integer = match args.get(2).map(|a| (a, &a.kind)) {
                    None | Some((_, ExprKind::Omitted)) => false,
                    Some((_, ExprKind::Table(n) | ExprKind::Ref { table: None, name: n })) if n.eq_ignore_ascii_case("TEXT") => false,
                    Some((_, ExprKind::Table(n) | ExprKind::Ref { table: None, name: n })) if n.eq_ignore_ascii_case("INTEGER") => true,
                    Some((a, _)) => match self.whole(a)? {
                        0 => false,
                        1 => true,
                        _ => return self.err(span, format!("{upper}'s type is TEXT or INTEGER")),
                    },
                };
                let func = if upper == "PATHITEM" { LibFn::PathItem } else { LibFn::PathItemReverse };
                let item = Bound::Call {
                    func: ScalarFunc::Lib(func),
                    args: vec![self.expr(&args[0], rows)?, self.expr(&args[1], rows)?],
                };
                Some(if integer {
                    Bound::Call { func: ScalarFunc::Lib(LibFn::Value), args: vec![item] }
                } else {
                    item
                })
            }
            "LOOKUPVALUE" => {
                if args.len() < 3 {
                    return self.err(span, "LOOKUPVALUE takes a result column, then search columns and values");
                }
                let (rt, rc) = self.column_arg(&args[0])?;
                let pairs = (args.len() - 1) / 2;
                let mut alternate = if args.len().is_multiple_of(2) { Some(Box::new(self.expr(&args[args.len() - 1], rows)?)) } else { None };
                // Each value is a variable, evaluated in the calling context; the search
                // columns are FILTER ( ALL ( column ), column = value ) arguments. Power BI
                // ignores the filter context for the search itself (checked in the Service:
                // filters on the result table, on its own columns and on related tables
                // all leave the answer unchanged), so every filter is removed first.
                let mut lets = Vec::new();
                // So is the alternate, which the search's filters would change. One that no
                // filter changes stays where it is, so that an ERROR there is only raised
                // when nothing is found.
                if let Some(a) = &mut alternate
                    && !unfiltered(a)
                {
                    let name = format!("__lookup{}_alternate", self.vars.len());
                    let value = std::mem::replace(&mut **a, Bound::Var(name.clone()));
                    lets.push((name, value));
                }
                let mut filters = vec![FilterArg::RemoveAll];
                for i in 0..pairs {
                    let (st, sc) = self.column_arg(&args[1 + 2 * i])?;
                    let value = self.expr(&args[2 + 2 * i], rows)?;
                    let name = format!("__lookup{}_{i}", self.vars.len());
                    lets.push((name.clone(), value));
                    // The search is over the table's own rows: blank matches only a
                    // blank cell (not "" or 0), and never the blank row a table on the
                    // one side of a relationship gets for unmatched keys (it's blank in
                    // the relationship's key column, which real rows aren't).
                    let mut condition = Bound::Binary {
                        op: BinaryOp::StrictEq,
                        left: Box::new(Bound::Column {
                            table: st.id.clone(),
                            column: sc.id.clone(),
                        }),
                        right: Box::new(Bound::Var(name)),
                    };
                    let key = self.model.relationships.iter().flat_map(to_one).find(|x| *x.one == st.id).map(|x| x.one_column.clone());
                    let columns = match key {
                        Some(key) => {
                            condition = Bound::Binary {
                                op: BinaryOp::And,
                                left: Box::new(condition),
                                right: Box::new(Bound::Call {
                                    func: ScalarFunc::Not,
                                    args: vec![Bound::Call {
                                        func: ScalarFunc::IsBlank,
                                        args: vec![Bound::Column {
                                            table: st.id.clone(),
                                            column: key.clone(),
                                        }],
                                    }],
                                }),
                            };
                            if key == sc.id { vec![key] } else { vec![sc.id.clone(), key] }
                        }
                        None => vec![sc.id.clone()],
                    };
                    filters.push(FilterArg::Table(TableExpr::Filter {
                        source: Box::new(TableExpr::All { table: st.id.clone(), columns }),
                        condition: Box::new(condition),
                    }));
                }
                let mut out = Bound::Calculate {
                    expr: Box::new(Bound::Info {
                        func: InfoFunc::Lookup,
                        table: rt.id.clone(),
                        column: Some(rc.id.clone()),
                        alternate,
                    }),
                    filters,
                };
                for (name, value) in lets.into_iter().rev() {
                    out = Bound::Let {
                        name,
                        value: Box::new(value),
                        body: Box::new(out),
                    };
                }
                Some(out)
            }
            "SELECTEDMEASURE" | "SELECTEDMEASURENAME" | "SELECTEDMEASUREFORMATSTRING"
            | "ISSELECTEDMEASURE" => {
                if !self.item {
                    return self.err(
                        span,
                        format!("{upper} only works in a calculation item's expression"),
                    );
                }
                if upper == "ISSELECTEDMEASURE" {
                    if !self.arity(&upper, args, span, 1, usize::MAX) {
                        return None;
                    }
                    for a in args {
                        if !matches!(self.expr(a, rows)?, Bound::Measure { .. }) {
                            return self.err(a.span, "ISSELECTEDMEASURE takes measures");
                        }
                    }
                    return Some(Bound::Bool(false));
                }
                if !self.arity(&upper, args, span, 0, 0) {
                    return None;
                }
                // Stand-ins: the item is applied to a measure by rewriting it
                // (calcitem::apply) before it is compiled.
                Some(match upper.as_str() {
                    "SELECTEDMEASURE" => Bound::Blank,
                    _ => Bound::Text(String::new()),
                })
            }
            "SELECTEDVALUE" | "HASONEVALUE" | "ISINSCOPE" | "ISFILTERED" | "ISCROSSFILTERED" => {
                let (min, max) = if upper == "SELECTEDVALUE" { (1, 2) } else { (1, 1) };
                if !self.arity(&upper, args, span, min, max) {
                    return None;
                }
                let func = match upper.as_str() {
                    "SELECTEDVALUE" => InfoFunc::SelectedValue,
                    "HASONEVALUE" => InfoFunc::HasOneValue,
                    "ISINSCOPE" => InfoFunc::IsInScope,
                    "ISCROSSFILTERED" => InfoFunc::IsCrossFiltered,
                    _ => InfoFunc::IsFiltered,
                };
                if matches!(func, InfoFunc::IsFiltered | InfoFunc::IsCrossFiltered)
                    && let ExprKind::Table(tn) = &args[0].kind
                {
                    let t = self.table(tn, args[0].span)?;
                    return Some(Bound::Info {
                        func,
                        table: t.id.clone(),
                        column: None,
                        alternate: None,
                    });
                }
                let (t, c) = self.column_arg(&args[0])?;
                let alternate = match args.get(1) {
                    Some(a) => Some(Box::new(self.expr(a, rows)?)),
                    None => None,
                };
                Some(Bound::Info {
                    func,
                    table: t.id.clone(),
                    column: Some(c.id.clone()),
                    alternate,
                })
            }
            "SWITCH" => {
                if !self.arity(&upper, args, span, 3, usize::MAX) {
                    return None;
                }
                let value = self.expr(&args[0], rows);
                let mut cases = Vec::new();
                let mut i = 1;
                while i + 1 < args.len() {
                    let w = self.expr(&args[i], rows);
                    let then = self.expr(&args[i + 1], rows);
                    cases.push((w?, then?));
                    i += 2;
                }
                let default = match args.get(i) {
                    Some(d) => Some(Box::new(self.expr(d, rows)?)),
                    None => None,
                };
                Some(Bound::Switch {
                    value: Box::new(value?),
                    cases,
                    default,
                })
            }
            "BLANK" => self.arity(&upper, args, span, 0, 0).then_some(Bound::Blank),
            "PI" => self
                .arity(&upper, args, span, 0, 0)
                .then_some(Bound::Number(std::f64::consts::PI)),
            // CONCATENATE is the & operator with two arguments.
            "CONCATENATE" => {
                if !self.arity(&upper, args, span, 2, 2) {
                    return None;
                }
                let l = self.expr(&args[0], rows);
                let r = self.expr(&args[1], rows);
                Some(Bound::Binary {
                    op: BinaryOp::Concat,
                    left: Box::new(l?),
                    right: Box::new(r?),
                })
            }
            "FORMAT" => {
                if !self.arity(&upper, args, span, 2, 3) {
                    return None;
                }
                // A format or locale written out is checked now. One that is computed
                // is checked when it is evaluated.
                let text = |e: &Expr| match &e.kind {
                    ExprKind::Text(t) => Some(t.clone()),
                    _ => None,
                };
                let locale = match args.get(2) {
                    Some(l) => text(l),
                    None => Some(String::new()),
                };
                if let (Some(f), Some(l)) = (text(&args[1]), &locale)
                    && let Err(message) = crate::format::Formatter::new(&f, l)
                {
                    return self.err(args.get(2).map_or(args[1].span, |l| l.span), message);
                }
                let bound: Vec<Option<Bound>> = args.iter().map(|a| self.expr(a, rows)).collect();
                Some(Bound::Call {
                    func: ScalarFunc::Format,
                    args: bound.into_iter().collect::<Option<Vec<_>>>()?,
                })
            }
            "IFERROR" | "ISERROR" | "ERROR" => {
                let n = if upper == "IFERROR" { 2 } else { 1 };
                if !self.arity(&upper, args, span, n, n) {
                    return None;
                }
                let bound: Vec<Option<Bound>> = args.iter().map(|a| self.expr(a, rows)).collect();
                Some(Bound::Call {
                    func: match upper.as_str() {
                        "IFERROR" => ScalarFunc::IfError,
                        "ISERROR" => ScalarFunc::IsError,
                        _ => ScalarFunc::Error,
                    },
                    args: bound.into_iter().collect::<Option<Vec<_>>>()?,
                })
            }
            "DATEDIFF" => {
                if !self.arity(&upper, args, span, 3, 3) {
                    return None;
                }
                let a = self.expr(&args[0], rows);
                let b = self.expr(&args[1], rows);
                let p = self.period(&args[2]);
                Some(Bound::Call {
                    func: ScalarFunc::DateDiff(p?),
                    args: vec![a?, b?],
                })
            }
            "TRUE" | "FALSE" => self.arity(&upper, args, span, 0, 0).then_some(Bound::Bool(upper == "TRUE")),
            "TOTALYTD" | "TOTALQTD" | "TOTALMTD" => {
                let ytd = upper == "TOTALYTD";
                if !self.arity(&upper, args, span, 2, if ytd { 4 } else { 3 }) {
                    return None;
                }
                let expr = self.nested(|b| b.expr(&args[0], rows));
                let period = match upper.as_str() {
                    "TOTALYTD" => "DATESYTD",
                    "TOTALQTD" => "DATESQTD",
                    _ => "DATESMTD",
                };
                // TOTALYTD ( e, dates, [filter], [year end] ): the year end is the last text.
                let (filter, year_end) = match &args[2..] {
                    [] => (None, None),
                    [x] if ytd && matches!(x.kind, ExprKind::Text(_)) => (None, Some(x)),
                    [f] => (Some(f), None),
                    [f, y, ..] => (Some(f), Some(y)),
                };
                let mut dargs = vec![args[1].clone()];
                dargs.extend(year_end.cloned());
                let dates = self.dates(period, &dargs, span, rows);
                let mut filters = vec![FilterArg::Table(dates?)];
                if let Some(f) = filter {
                    filters.push(self.filter_arg(f, rows)?);
                }
                Some(Bound::Calculate {
                    expr: Box::new(expr?),
                    filters,
                })
            }
            "FIRSTDATE" | "LASTDATE" => {
                if !self.arity(&upper, args, span, 1, 1) {
                    return None;
                }
                let (t, c) = self.date_column(&args[0])?;
                Some(Bound::Aggregate {
                    func: if upper == "FIRSTDATE" { AggFunc::Min } else { AggFunc::Max },
                    source: TableExpr::Table(t.id.clone()),
                    arg: Some(Box::new(Bound::Column {
                        table: t.id.clone(),
                        column: c.id.clone(),
                    })),
                    param: None,
                })
            }
            // The one value of the one row, as Power BI reads a table of one cell.
            "FIRSTNONBLANK" | "LASTNONBLANK" => {
                let source = self.nonblank(&upper, args, span, rows)?;
                let (t, c) = self.column_arg(&args[0])?;
                Some(Bound::Aggregate {
                    func: AggFunc::Max,
                    source,
                    arg: Some(Box::new(Bound::Column {
                        table: t.id.clone(),
                        column: c.id.clone(),
                    })),
                    param: None,
                })
            }
            _ if AS_VALUE.contains(&upper.as_str()) => {
                let e = Expr {
                    kind: ExprKind::Call {
                        name: name.to_string(),
                        args: args.to_vec(),
                    },
                    span,
                };
                let single = self.single_date(&e).is_some();
                let t = self.table_expr(&e, rows)?;
                self.one_value(&upper, t, single, span)
            }
            "CONTAINS" => self.contains(args, span, rows),
            "ISONORAFTER" | "ISAFTER" => self.on_or_after(&upper, args, span, rows),
            // The language of the person who looks: charted writes numbers and dates as in
            // en-US unless a format says otherwise.
            "USERCULTURE" => self
                .arity(&upper, args, span, 0, 0)
                .then(|| Bound::Text("en-US".into())),
            "ALL" | "RELATEDTABLE" | "ADDCOLUMNS" | "SUMMARIZECOLUMNS" | "CALENDAR" | "GENERATE" | "CROSSJOIN" | "DATATABLE" | "GENERATESERIES" | "REMOVEFILTERS" | "ALLEXCEPT" | "ALLSELECTED" | "KEEPFILTERS"
            | "USERELATIONSHIP" | "PARALLELPERIOD" | "DATESYTD" | "DATESQTD" | "DATESMTD" | "DATESINPERIOD" | "DATESBETWEEN" | "PREVIOUSMONTH" | "PREVIOUSQUARTER" | "PREVIOUSYEAR" | "NEXTMONTH" | "NEXTQUARTER" | "NEXTYEAR" => self.err(
                span,
                format!("{upper} returns a table; use it inside CALCULATE, an iterator such as SUMX, or COUNTROWS"),
            ),
            _ if LibFn::by_name(&upper).is_some() => {
                let func = LibFn::by_name(&upper)?;
                let (min, max) = func.arity();
                if !self.arity(&upper, args, span, min, max) {
                    return None;
                }
                let bound: Vec<Option<Bound>> = args.iter().map(|a| self.expr(a, rows)).collect();
                Some(Bound::Call {
                    func: ScalarFunc::Lib(func),
                    args: bound.into_iter().collect::<Option<Vec<_>>>()?,
                })
            }
            _ => {
                let (func, min, max) = match upper.as_str() {
                    "DIVIDE" => (ScalarFunc::Divide, 2, 3),
                    "IF" => (ScalarFunc::If, 2, 3),
                    "COALESCE" => (ScalarFunc::Coalesce, 2, usize::MAX),
                    "AND" => (ScalarFunc::And, 2, 2),
                    "OR" => (ScalarFunc::Or, 2, 2),
                    "NOT" => (ScalarFunc::Not, 1, 1),
                    "ISBLANK" => (ScalarFunc::IsBlank, 1, 1),
                    "YEAR" => (ScalarFunc::Year, 1, 1),
                    "MONTH" => (ScalarFunc::Month, 1, 1),
                    "DAY" => (ScalarFunc::Day, 1, 1),
                    "QUARTER" => (ScalarFunc::Quarter, 1, 1),
                    "MIN" => (ScalarFunc::Min, 2, 2),
                    "MAX" => (ScalarFunc::Max, 2, 2),
                    "SUBSTITUTE" => (ScalarFunc::Substitute, 3, 4),
                    "DATE" => (ScalarFunc::Date, 3, 3),
                    "EOMONTH" => (ScalarFunc::EoMonth, 2, 2),
                    "TODAY" => (ScalarFunc::Today, 0, 0),
                    "NOW" => (ScalarFunc::Now, 0, 0),
                    "UTCNOW" => (ScalarFunc::UtcNow, 0, 0),
                    "UTCTODAY" => (ScalarFunc::UtcToday, 0, 0),
                    "WEEKDAY" => (ScalarFunc::Weekday, 1, 2),
                    "EDATE" => (ScalarFunc::EDate, 2, 2),
                    _ => return self.err(span, unknown(name)),
                };
                if !self.arity(&upper, args, span, min, max) {
                    return None;
                }
                let bound: Vec<Option<Bound>> = args.iter().map(|a| self.expr(a, rows)).collect();
                Some(Bound::Call {
                    func,
                    args: bound.into_iter().collect::<Option<Vec<_>>>()?,
                })
            }
        }
    }
}

/// Column references (`Table[Column]`, by id) that appear in an expression.
/// `short` finds the column of one written without its table, if it is a column.
fn collect_refs(
    model: &Model,
    short: &dyn Fn(&str) -> Option<(Id, Id)>,
    e: &Expr,
    out: &mut Vec<(Id, Id)>,
) {
    match &e.kind {
        ExprKind::Ref {
            table: Some(tn),
            name,
        } => {
            if let Some(t) = model.table_by_name(tn)
                && let Some(c) = t.column_by_name(name)
            {
                out.push((t.id.clone(), c.id.clone()));
            }
        }
        ExprKind::Ref { table: None, name } => out.extend(short(name)),
        ExprKind::Call { args, .. } => args.iter().for_each(|a| collect_refs(model, short, a, out)),
        ExprKind::List(items) | ExprKind::Tuple(items) => items
            .iter()
            .for_each(|a| collect_refs(model, short, a, out)),
        ExprKind::Unary { expr, .. } => collect_refs(model, short, expr, out),
        ExprKind::Binary { left, right, .. } => {
            collect_refs(model, short, left, out);
            collect_refs(model, short, right, out);
        }
        ExprKind::Var { value, body, .. } => {
            collect_refs(model, short, value, out);
            collect_refs(model, short, body, out);
        }
        _ => {}
    }
}

fn type_name(t: DataType) -> &'static str {
    match t {
        DataType::String => "text",
        DataType::Boolean => "true/false",
        DataType::Date | DataType::DateTime | DataType::DateTimeTz | DataType::Time => "date",
        _ => "these",
    }
}

/// Measures that `bound` refers to directly.
pub fn measure_refs(bound: &Bound, out: &mut Vec<Id>) {
    walk(bound, &mut |b| {
        if let Bound::Measure { measure, .. } = b {
            out.push(measure.clone());
        }
    });
}

/// Visits every node of a bound expression, including inside table expressions and
/// filter arguments.
pub fn walk(b: &Bound, f: &mut dyn FnMut(&Bound)) {
    f(b);
    match b {
        Bound::Let { value, body, .. } => {
            walk(value, f);
            walk(body, f);
        }
        Bound::LetTable { value, body, .. } => {
            walk_table(value, f);
            walk(body, f);
        }
        Bound::Aggregate {
            source, arg, param, ..
        } => {
            walk_table(source, f);
            if let Some(a) = arg {
                walk(a, f);
            }
            if let Some(p) = param {
                walk(p, f);
            }
        }
        Bound::ConcatX {
            source,
            expr,
            order,
            ..
        } => {
            walk_table(source, f);
            walk(expr, f);
            if let Some((o, _)) = order {
                walk(o, f);
            }
        }
        Bound::Rank {
            source,
            expr,
            value,
            ..
        } => {
            walk_table(source, f);
            walk(expr, f);
            if let Some(v) = value {
                walk(v, f);
            }
        }
        Bound::Calculate { expr, filters } => {
            walk(expr, f);
            for fa in filters {
                walk_filter(fa, f);
            }
        }
        Bound::Call { args, .. } => args.iter().for_each(|a| walk(a, f)),
        Bound::Info {
            alternate: Some(a), ..
        } => walk(a, f),
        Bound::Switch {
            value,
            cases,
            default,
        } => {
            walk(value, f);
            for (w, t) in cases {
                walk(w, f);
                walk(t, f);
            }
            if let Some(d) = default {
                walk(d, f);
            }
        }
        Bound::In { value, list } => {
            walk(value, f);
            list.iter().for_each(|a| walk(a, f));
        }
        Bound::Unary { expr, .. } => walk(expr, f),
        Bound::Binary { left, right, .. } => {
            walk(left, f);
            walk(right, f);
        }
        _ => {}
    }
}

/// ASC/DESC (or 1/0, TRUE/FALSE) as an order argument: `true` ascending.
fn order_keyword(e: &Expr) -> Option<bool> {
    match &e.kind {
        ExprKind::Table(n)
        | ExprKind::Ref {
            table: None,
            name: n,
        } => match n.to_ascii_uppercase().as_str() {
            "ASC" => Some(true),
            "DESC" => Some(false),
            _ => None,
        },
        ExprKind::Number(n) => Some(*n != 0.0),
        ExprKind::Whole(n) => Some(*n != 0),
        ExprKind::Bool(b) => Some(*b),
        _ => None,
    }
}

/// A constant of DATATABLE as a value of its column's type.
fn constant(e: &Expr, ty: DataType) -> Option<Bound> {
    let negative = matches!(
        &e.kind,
        ExprKind::Unary {
            op: UnaryOp::Neg,
            ..
        }
    );
    let inner = match &e.kind {
        ExprKind::Unary {
            op: UnaryOp::Neg | UnaryOp::Plus,
            expr,
        } => &expr.kind,
        kind => kind,
    };
    if let ExprKind::Call { name, args } = inner
        && args.is_empty()
    {
        return match name.to_ascii_uppercase().as_str() {
            "BLANK" => Some(Bound::Blank),
            "TRUE" if ty == DataType::Boolean => Some(Bound::Bool(true)),
            "FALSE" if ty == DataType::Boolean => Some(Bound::Bool(false)),
            _ => None,
        };
    }
    let sign = if negative { -1 } else { 1 };
    match (inner, ty) {
        (ExprKind::Whole(n), DataType::Int64) => Some(Bound::Whole(sign * n)),
        (ExprKind::Whole(n), DataType::Double) => Some(Bound::Number((sign * n) as f64)),
        (ExprKind::Number(n), DataType::Double) => Some(Bound::Number(f64::from(sign as i32) * n)),
        (ExprKind::Bool(b), DataType::Boolean) => Some(Bound::Bool(*b)),
        (ExprKind::Text(t), DataType::String) => Some(Bound::Text(t.clone())),
        (ExprKind::Text(t), DataType::DateTime) => moment(t),
        _ => None,
    }
}

/// `2025-01-31` or `2025-01-31 10:30:00` as the date and time it is.
fn moment(text: &str) -> Option<Bound> {
    let (day, time) = text
        .trim()
        .split_once([' ', 'T'])
        .unwrap_or((text.trim(), "0:0:0"));
    let parts = |t: &str, by: char| -> Option<Vec<i64>> {
        let p: Vec<i64> = t.split(by).map(|x| x.parse().ok()).collect::<Option<_>>()?;
        p.iter().all(|x| *x >= 0).then_some(p)
    };
    let (d, mut t) = (parts(day, '-')?, parts(time, ':')?);
    t.resize(3, 0);
    let days = match d.get(1)? {
        4 | 6 | 9 | 11 => 30,
        2 if d[0] % 4 == 0 && (d[0] % 100 != 0 || d[0] % 400 == 0) => 29,
        2 => 28,
        1..=12 => 31,
        _ => return None,
    };
    if d.len() != 3
        || !(1900..=9999).contains(&d[0])
        || !(1..=days).contains(&d[2])
        || t[0] > 23
        || t[1] > 59
        || t[2] > 59
    {
        return None;
    }
    let call = |func, v: &[i64]| Bound::Call {
        func,
        args: v.iter().map(|x| Bound::Whole(*x)).collect(),
    };
    Some(Bound::Binary {
        op: BinaryOp::Add,
        left: Box::new(call(ScalarFunc::Date, &d)),
        right: Box::new(call(ScalarFunc::Lib(LibFn::Time), &t)),
    })
}

/// A table constructor's column names: `Value`, or `Value1`, `Value2`… for rows of
/// several values.
fn list_names(rows: &[Vec<Bound>]) -> Vec<String> {
    match rows.first().map_or(1, Vec::len) {
        1 => vec!["Value".into()],
        n => (1..=n).map(|i| format!("Value{i}")).collect(),
    }
}

fn walk_table(t: &TableExpr, f: &mut dyn FnMut(&Bound)) {
    match t {
        TableExpr::Filter { source, condition } => {
            walk_table(source, f);
            walk(condition, f);
        }
        TableExpr::List(rows) => rows.iter().flatten().for_each(|a| walk(a, f)),
        TableExpr::CalculateTable { source, filters } => {
            walk_table(source, f);
            filters.iter().for_each(|fa| walk_filter(fa, f));
        }
        TableExpr::AddColumns { source, cols } | TableExpr::SelectColumns { source, cols } => {
            walk_table(source, f);
            cols.iter().for_each(|(_, x)| walk(x, f));
        }
        TableExpr::Summarize { source, .. } | TableExpr::Keep { source } => walk_table(source, f),
        TableExpr::SummarizeColumns { filters, cols, .. } => {
            filters.iter().for_each(|fa| walk_filter(fa, f));
            cols.iter().for_each(|(_, x)| walk(x, f));
        }
        TableExpr::Generate { left, right, .. } => {
            walk_table(left, f);
            walk_table(right, f);
        }
        TableExpr::Calendar { start, end } => {
            walk(start, f);
            walk(end, f);
        }
        TableExpr::GenerateSeries { start, end, step } => {
            walk(start, f);
            walk(end, f);
            walk(step, f);
        }
        TableExpr::TopN { n, source, order } => {
            walk(n, f);
            walk_table(source, f);
            order.iter().for_each(|(o, _)| walk(o, f));
        }
        TableExpr::Dates { op, .. } => {
            let anchors: Vec<&Anchor> = match op {
                DateOp::InPeriod(a, ..) => vec![a],
                DateOp::Between(a, b) => vec![a, b],
                _ => Vec::new(),
            };
            for a in anchors {
                if let Anchor::Expr(e) = a {
                    walk(e, f);
                }
            }
        }
        _ => {}
    }
}

fn walk_filter(fa: &FilterArg, f: &mut dyn FnMut(&Bound)) {
    match fa {
        FilterArg::Table(t) => walk_table(t, f),
        FilterArg::Keep(inner) => walk_filter(inner, f),
        _ => {}
    }
}
