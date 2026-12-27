//! Data-loading queries: a source plus a list of applied steps (Power Query's model),
//! compiled into a single SELECT that DuckDB optimises as a whole, so filters and column
//! choices are pushed down into the file readers. Each step also has its M equivalent,
//! for Power BI export and for showing alongside the SQL in the query editor.
//!
//! Steps never depend on the data when compiled: anything Power Query would look up at
//! run time (the header row's names, the values a pivot spreads into columns, how many
//! parts a split makes) is resolved when the step is added and stored in it, as Power
//! Query also bakes such names into later steps.

use charted_model::{Condition, DataType, FilterOp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

use crate::mformula;
use crate::quote;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Query {
    pub id: String,
    /// Display name, shown in the query editor.
    pub name: String,
    /// The DuckDB table the query loads into (the model table's `source`).
    pub table: String,
    pub source: Source,
    #[serde(default)]
    pub steps: Vec<Step>,
    /// Display names given to steps, by index (Power Query's renamed steps).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub step_names: BTreeMap<usize, String>,
    /// A query that only feeds others (merges, appends) and loads no table.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_load: bool,
    /// What Power BI has about an imported query besides its M.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub power_bi: Option<PowerBiParts>,
}

/// What Power BI has about a query besides its M: charted has no use for it, and keeps it
/// as TMDL so that an export gives it back.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PowerBiParts {
    /// The table's partition, when it isn't named like the table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    /// Properties and annotations, as TMDL lines without the object's own indentation
    /// (`mode: import`, `queryGroup: Staging`, `annotation PBI_ResultType = Table`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub properties: String,
}

/// One of a table's Power BI partitions, kept as it was.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PowerBiPartition {
    pub name: String,
    /// `m`, `entity`, `policyRange`, `query`…
    pub kind: String,
    /// The M of an `m` partition. Other kinds have their source in `properties`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub m: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    /// As in `PowerBiParts`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub properties: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum Source {
    Csv {
        /// Path relative to the project folder, or absolute.
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        delimiter: Option<String>,
        #[serde(default = "yes")]
        header: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        encoding: Option<String>,
        /// The decimal separator, "," for files written with European conventions
        /// ("1.234,5"). Detected when not set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        decimal: Option<String>,
    },
    Parquet {
        path: String,
    },
    Json {
        path: String,
    },
    /// One sheet of an Excel workbook. charted reads it into a cached CSV first (no
    /// DuckDB extension, no network).
    Excel {
        path: String,
        sheet: String,
        #[serde(default = "yes")]
        header: bool,
    },
    /// Every CSV file in a folder matching `pattern`, combined by column name, with the
    /// file each row came from in `Source.Name`.
    Folder {
        path: String,
        #[serde(default = "csv_pattern")]
        pattern: String,
        #[serde(default = "yes")]
        header: bool,
    },
    /// A table of a SQLite database (DuckDB's sqlite extension, installed with consent).
    Sqlite {
        path: String,
        table: String,
    },
    /// A table of a PostgreSQL database (DuckDB's postgres extension, installed with
    /// consent). The password is kept in the desktop keyring, never in the project.
    Postgres {
        host: String,
        #[serde(default = "pg_port")]
        port: u16,
        database: String,
        user: String,
        #[serde(default = "public")]
        schema: String,
        table: String,
    },
    /// A generated date table: one row per day from `start` to `end` (ISO dates), with
    /// year, quarter, month, weekday and fiscal-year columns. The fiscal year starts in
    /// `fiscal_start` (a month, 1 for calendar years) and is named by the year it ends.
    Calendar {
        start: String,
        end: String,
        #[serde(default = "january")]
        #[ts(type = "number")]
        fiscal_start: u32,
    },
    /// Another query's result, by id (Power Query's Reference).
    Reference {
        query: String,
    },
    /// A table typed in (Power Query's Enter data): each cell as text (blank is null),
    /// converted to its column's type when loaded.
    Table {
        columns: Vec<(String, DataType)>,
        rows: Vec<Vec<Option<String>>>,
    },
    /// Power Query that charted can't run: kept word for word and given back to Power BI
    /// unchanged. Also a function or a parameter, and a table with several partitions or
    /// with one that isn't M (`partitions`; `m` is then empty).
    PowerQuery {
        m: String,
        /// The table's rows as Power BI last loaded them: a Parquet file, relative to the
        /// project folder. Without it the table is empty.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        snapshot: Option<String>,
        /// The columns the query gives and their types, as far as the model says.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        columns: Vec<(String, DataType)>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        partitions: Vec<PowerBiPartition>,
    },
}

/// A calendar bound: an ISO date (YYYY-MM-DD).
fn calendar_date(d: &str) -> Result<&str, StepError> {
    let ok = d.len() == 10
        && d.char_indices().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        });
    if ok {
        Ok(d)
    } else {
        Err(StepError::Invalid(format!(
            "\"{d}\" isn't a date (YYYY-MM-DD)"
        )))
    }
}

fn january() -> u32 {
    1
}

fn yes() -> bool {
    true
}

fn csv_pattern() -> String {
    "*.csv".into()
}

fn pg_port() -> u16 {
    5432
}

fn public() -> String {
    "public".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SplitMode {
    /// At the first delimiter.
    Left,
    /// At the last delimiter.
    Right,
    /// At every delimiter.
    Each,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AggOp {
    Sum,
    Average,
    Min,
    Max,
    Count,
    CountDistinct,
    /// Rows in the group (no column).
    CountRows,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Aggregate {
    pub name: String,
    pub op: AggOp,
    #[serde(default)]
    pub column: Option<String>,
}

/// One condition of a conditional column: when `column` `op` `value`, the output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Rule {
    pub column: String,
    pub op: FilterOp,
    #[serde(default)]
    pub value: Option<String>,
    pub output: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TextOp {
    Lower,
    Upper,
    Trim,
    Clean,
    Capitalize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum Extract {
    Length,
    First { count: u32 },
    Last { count: u32 },
    Range { start: u32, count: u32 },
    BeforeDelimiter { delimiter: String },
    AfterDelimiter { delimiter: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum JoinKind {
    LeftOuter,
    RightOuter,
    FullOuter,
    Inner,
    LeftAnti,
}

/// One field taken out of a column's JSON objects: its key, the column it becomes and
/// that column's type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct JsonField {
    /// The key, as written in the JSON (any characters).
    pub key: String,
    /// The new column's name.
    pub name: String,
    #[serde(default = "text")]
    pub data_type: DataType,
}

/// One applied step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(export)]
pub enum Step {
    RemoveTopRows {
        count: u32,
    },
    KeepTopRows {
        count: u32,
    },
    /// Uses the first row as column names (`names`, resolved when the step was added).
    PromoteHeaders {
        names: Vec<String>,
    },
    /// Values that don't convert become blank (Power Query shows them as errors).
    ChangeTypes {
        columns: Vec<(String, DataType)>,
    },
    SelectColumns {
        columns: Vec<String>,
    },
    RemoveColumns {
        columns: Vec<String>,
    },
    RenameColumns {
        renames: Vec<(String, String)>,
    },
    FilterRows {
        column: String,
        conditions: Vec<Condition>,
        #[serde(default)]
        or: bool,
    },
    /// Keeps the first row of each combination of `columns` (all columns when empty).
    RemoveDuplicates {
        #[serde(default)]
        columns: Vec<String>,
    },
    /// Removes rows where every column is blank.
    RemoveBlankRows,
    ReplaceValues {
        columns: Vec<String>,
        find: String,
        replace: String,
        /// Match the whole cell (otherwise every occurrence inside text is replaced).
        #[serde(default)]
        whole: bool,
    },
    SplitColumn {
        column: String,
        delimiter: String,
        mode: SplitMode,
        /// The new columns' names (their number is the number of parts).
        names: Vec<String>,
    },
    MergeColumns {
        columns: Vec<String>,
        #[serde(default)]
        separator: String,
        name: String,
    },
    /// A column computed by a formula (see `mformula`).
    CustomColumn {
        name: String,
        formula: String,
    },
    ConditionalColumn {
        name: String,
        rules: Vec<Rule>,
        #[serde(default)]
        otherwise: Option<String>,
    },
    GroupBy {
        keys: Vec<String>,
        aggregates: Vec<Aggregate>,
    },
    /// Turns `columns` into attribute/value rows.
    Unpivot {
        columns: Vec<String>,
        #[serde(default = "attribute")]
        attribute: String,
        #[serde(default = "value")]
        value: String,
    },
    /// Spreads the `values` of `column` into columns of `values_column`.
    Pivot {
        column: String,
        values_column: String,
        values: Vec<String>,
        aggregate: AggOp,
    },
    FillDown {
        columns: Vec<String>,
    },
    AddIndex {
        #[serde(default = "index")]
        name: String,
        #[serde(default)]
        #[ts(type = "number")]
        start: i64,
        #[serde(default = "one")]
        #[ts(type = "number")]
        step: i64,
    },
    /// Part of a text column: in place, or as a new column named `new_column`.
    ExtractText {
        column: String,
        extract: Extract,
        #[serde(default)]
        new_column: Option<String>,
    },
    FormatText {
        columns: Vec<String>,
        format: TextOp,
    },
    SortRows {
        /// Column and descending.
        columns: Vec<(String, bool)>,
    },
    /// Joins another query and brings in some of its columns.
    MergeQueries {
        query: String,
        left: Vec<String>,
        right: Vec<String>,
        kind: JoinKind,
        /// The other query's columns to add.
        columns: Vec<String>,
        /// Prefix for the added columns' names (Power Query uses the query name).
        #[serde(default)]
        prefix: Option<String>,
    },
    /// Adds the rows of other queries, matching columns by name.
    AppendQueries {
        queries: Vec<String>,
    },
    /// Spreads the fields of a column's JSON objects into columns (Power Query's Parse
    /// JSON, then expanding the records). The column holds JSON as text; each field
    /// becomes a column of its type, at the end. A nested object or list stays JSON text,
    /// so another step can expand it. Rows whose value is blank, isn't JSON or isn't an
    /// object get blanks, as does a field a row doesn't have or that doesn't convert.
    /// The column itself goes unless `keep`.
    ExpandJsonColumns {
        column: String,
        fields: Vec<JsonField>,
        #[serde(default)]
        keep: bool,
    },
    /// One row per item of a column's JSON arrays (Power Query's expand to new rows),
    /// the other columns repeated, in the order of the rows and then of the items. An
    /// item stays in the column as text: a nested object or list as JSON, anything else
    /// as its value. A row whose value is blank, isn't JSON, isn't a list or is an empty
    /// list is kept once, with a blank (as Power Query keeps it).
    ExpandJsonRows {
        column: String,
    },
}

fn attribute() -> String {
    "Attribute".into()
}

fn value() -> String {
    "Value".into()
}

fn index() -> String {
    "Index".into()
}

fn one() -> i64 {
    1
}

fn text() -> DataType {
    DataType::String
}

impl Source {
    /// The file or folder read, or the database location.
    pub fn path(&self) -> String {
        match self {
            Source::Csv { path, .. }
            | Source::Parquet { path }
            | Source::Json { path }
            | Source::Excel { path, .. }
            | Source::Folder { path, .. }
            | Source::Sqlite { path, .. } => path.clone(),
            Source::Postgres {
                host,
                port,
                database,
                ..
            } => format!("postgresql://{host}:{port}/{database}"),
            Source::PowerQuery { snapshot, .. } => snapshot.clone().unwrap_or_default(),
            Source::Calendar { .. } | Source::Reference { .. } | Source::Table { .. } => {
                String::new()
            }
        }
    }

    /// Whether the source is a local file or folder (watched for changes).
    pub fn is_file(&self) -> bool {
        !matches!(
            self,
            Source::Postgres { .. }
                | Source::Calendar { .. }
                | Source::Reference { .. }
                | Source::Table { .. }
                // Its data only came with the import: no file of the user's to watch.
                | Source::PowerQuery { .. }
        ) && !self.is_web()
    }

    /// Power Query that charted keeps but can't run.
    pub fn is_kept(&self) -> bool {
        matches!(self, Source::PowerQuery { .. })
    }

    /// A file read from the web (an https:// path).
    pub fn is_web(&self) -> bool {
        matches!(
            self,
            Source::Csv { .. } | Source::Parquet { .. } | Source::Json { .. }
        ) && is_url(&self.path())
    }

    /// The DuckDB extension the source needs, if any.
    pub fn extension(&self) -> Option<&'static str> {
        match self {
            Source::Sqlite { .. } => Some("sqlite"),
            Source::Postgres { .. } => Some("postgres"),
            _ if self.is_web() => Some("httpfs"),
            _ => None,
        }
    }
}

impl Step {
    /// Power Query's name for the step.
    pub fn default_name(&self) -> &'static str {
        match self {
            Step::RemoveTopRows { .. } => "Removed Top Rows",
            Step::KeepTopRows { .. } => "Kept First Rows",
            Step::PromoteHeaders { .. } => "Promoted Headers",
            Step::ChangeTypes { .. } => "Changed Type",
            Step::SelectColumns { .. } => "Removed Other Columns",
            Step::RemoveColumns { .. } => "Removed Columns",
            Step::RenameColumns { .. } => "Renamed Columns",
            Step::FilterRows { .. } => "Filtered Rows",
            Step::RemoveDuplicates { .. } => "Removed Duplicates",
            Step::RemoveBlankRows => "Removed Blank Rows",
            Step::ReplaceValues { .. } => "Replaced Value",
            Step::SplitColumn { .. } => "Split Column by Delimiter",
            Step::MergeColumns { .. } => "Merged Columns",
            Step::CustomColumn { .. } => "Added Custom",
            Step::ConditionalColumn { .. } => "Added Conditional Column",
            Step::GroupBy { .. } => "Grouped Rows",
            Step::Unpivot { .. } => "Unpivoted Columns",
            Step::Pivot { .. } => "Pivoted Column",
            Step::FillDown { .. } => "Filled Down",
            Step::AddIndex { .. } => "Added Index",
            Step::ExtractText { .. } => "Extracted Text",
            Step::FormatText { .. } => "Formatted Text",
            Step::SortRows { .. } => "Sorted Rows",
            Step::MergeQueries { .. } => "Merged Queries",
            Step::AppendQueries { .. } => "Appended Query",
            Step::ExpandJsonColumns { .. } => "Expanded JSON",
            Step::ExpandJsonRows { .. } => "Expanded JSON to Rows",
        }
    }

    /// Other queries the step reads.
    pub fn references(&self) -> Vec<&str> {
        match self {
            Step::MergeQueries { query, .. } => vec![query.as_str()],
            Step::AppendQueries { queries } => queries.iter().map(String::as_str).collect(),
            _ => vec![],
        }
    }
}

impl Query {
    /// Other queries the query reads: the one it references, and those its steps merge
    /// or append.
    pub fn references(&self) -> Vec<&str> {
        let mut out = match &self.source {
            Source::Reference { query } => vec![query.as_str()],
            _ => vec![],
        };
        out.extend(self.steps.iter().flat_map(Step::references));
        out
    }

    /// The sources the query reads data from: its own, and those of the queries it
    /// reads, through theirs (each once, loops ignored).
    pub fn sources_read<'a>(&'a self, queries: &'a [Query]) -> Vec<&'a Source> {
        self.queries_read(queries)
            .into_iter()
            .map(|q| &q.source)
            .collect()
    }

    /// This query and every one it starts from, merges or appends, however far.
    pub fn queries_read<'a>(&'a self, queries: &'a [Query]) -> Vec<&'a Query> {
        let mut seen = vec![self.id.as_str()];
        let mut todo = vec![self];
        let mut out = Vec::new();
        while let Some(q) = todo.pop() {
            out.push(q);
            for r in q.references() {
                if !seen.contains(&r)
                    && let Some(other) = queries.iter().find(|x| x.id == r)
                {
                    seen.push(r);
                    todo.push(other);
                }
            }
        }
        out
    }

    /// Why steps can't be added to a query whose Power Query charted only keeps: they
    /// need rows to work on, and one piece of M to follow in Power BI.
    pub fn steps_refused(&self) -> Option<&'static str> {
        match &self.source {
            Source::PowerQuery { partitions, .. } if !partitions.is_empty() => Some(
                "its data comes from Power BI partitions that charted keeps as they are, so steps can't be added to it",
            ),
            Source::PowerQuery { snapshot: None, .. } => Some(
                "charted can't run its Power Query and has no data for it, so steps can't be added to it",
            ),
            _ => None,
        }
    }

    /// The pieces of M a kept query holds (none for one charted runs).
    pub fn kept_m(&self) -> Vec<&str> {
        match &self.source {
            Source::PowerQuery { m, partitions, .. } => std::iter::once(m.as_str())
                .chain(partitions.iter().map(|p| p.m.as_str()))
                .filter(|m| !m.is_empty())
                .collect(),
            _ => vec![],
        }
    }

    /// Display names of the source and each step, unique as Power Query makes them
    /// ("Changed Type", "Changed Type 2", …).
    pub fn step_display_names(&self) -> Vec<String> {
        let mut out = vec!["Source".to_string()];
        for (i, s) in self.steps.iter().enumerate() {
            let base = self
                .step_names
                .get(&i)
                .cloned()
                .unwrap_or_else(|| s.default_name().to_string());
            let mut name = base.clone();
            let mut k = 2;
            while out.contains(&name) {
                name = format!("{base} {k}");
                k += 1;
            }
            out.push(name);
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum StepError {
    #[error("{0}")]
    Invalid(String),
    #[error("the queries {0} refer to each other in a loop")]
    Cycle(String),
    #[error("there is no query called \"{0}\"")]
    UnknownQuery(String),
}

/// What compiling needs besides the query: the project folder, the other queries
/// (merges and appends), and the cached CSV copy of each Excel sheet.
pub struct Ctx<'a> {
    pub project_dir: &'a str,
    pub queries: &'a [Query],
    /// By `sheet_key(path, sheet)`: the cached CSV's absolute path.
    pub sheets: &'a BTreeMap<String, String>,
}

/// The key of an Excel sheet in `Ctx::sheets`.
pub fn sheet_key(path: &str, sheet: &str) -> String {
    format!("{path}\u{1}{sheet}")
}

/// The key of a CSV file's detected settings in `Ctx::sheets` (see `CsvDetected`).
pub fn csv_key(path: &str) -> String {
    format!("{path}\u{2}csv")
}

/// What reading a CSV file's first bytes found, for settings the query leaves unset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CsvDetected {
    pub encoding: Option<String>,
    pub decimal: Option<String>,
    /// Small enough to read whole when working out column types, so a value that
    /// doesn't fit far down the file can't fail the load.
    pub whole: bool,
    /// Some rows below the header have fewer or more values than it.
    pub ragged: bool,
}

impl CsvDetected {
    /// As stored in `Ctx::sheets`.
    pub fn encode(&self) -> String {
        format!(
            "{};{};{};{}",
            self.encoding.as_deref().unwrap_or(""),
            self.decimal.as_deref().unwrap_or(""),
            self.whole,
            self.ragged
        )
    }

    pub fn decode(s: &str) -> Self {
        let mut p = s.split(';');
        let mut next = || p.next().filter(|x| !x.is_empty()).map(String::from);
        let (encoding, decimal) = (next(), next());
        let whole = next().as_deref() == Some("true");
        Self {
            encoding,
            decimal,
            whole,
            ragged: next().as_deref() == Some("true"),
        }
    }
}

/// The DuckDB name a PostgreSQL connection is attached as.
pub fn postgres_alias(host: &str, port: u16, database: &str, user: &str) -> String {
    // FNV-1a: stable across runs and platforms.
    let mut h: u64 = 0xcbf29ce484222325;
    for b in format!("{host}\u{1}{port}\u{1}{database}\u{1}{user}").bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("pg_{:012x}", h & 0xffff_ffff_ffff)
}

/// The key in `Ctx::sheets` for how a PostgreSQL table's columns are read: its value is
/// the list of a SELECT, which gives each column a type charted has.
pub fn postgres_key(source: &Source) -> String {
    match source {
        Source::Postgres {
            host,
            port,
            database,
            user,
            schema,
            table,
        } => format!(
            "postgres\u{1}{}\u{1}{schema}\u{1}{table}",
            postgres_alias(host, *port, database, user)
        ),
        _ => String::new(),
    }
}

/// An http:// or https:// address (a file read from the web).
pub fn is_url(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.starts_with("https://") || p.starts_with("http://")
}

/// An absolute file path on any platform: `/data`, `C:\data`, `C:/data` or
/// `\\server\share`. Plain string logic, since this crate also runs in the browser and
/// projects move between machines.
pub fn is_absolute_path(path: &str) -> bool {
    let b = path.as_bytes();
    path.starts_with('/')
        || path.starts_with('\\')
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'/' | b'\\'))
}

/// A path that opening may contact another computer or a device for, going by its text
/// alone: `\\server\share`, `//server/share`, `\\?\UNC\…`, `\\.\…` and `\??\…`, in any mix
/// of slashes and on any system, and `/net/server`, where macOS and Linux can mount
/// servers as they are asked for. `\\?\C:\…` counts too: nobody writes it by hand.
pub fn is_network_path(path: &str) -> bool {
    let slash = |b: Option<&u8>| matches!(b, Some(b'/' | b'\\'));
    let b = path.as_bytes();
    slash(b.first())
        && (slash(b.get(1))
            || (b.starts_with(b"\\??") || b.starts_with(b"/??")) && slash(b.get(3))
            || path.starts_with("/net/"))
}

/// Whether a path names a file inside the project folder, going by its text alone and the
/// same way on every system: relative, with no `..`, no drive, server or URL, and nothing
/// DuckDB would read as a pattern. A project's snapshots must be such paths, because the
/// project may be someone else's.
pub fn is_project_path(path: &str) -> bool {
    !path.contains(|c: char| c.is_control() || matches!(c, ':' | '*' | '?' | '[' | ']' | '{' | '}'))
        && path
            .split(['/', '\\'])
            .all(|part| !part.is_empty() && !matches!(part.trim_end_matches([' ', '.']), ""))
}

/// Resolves a source path against the project folder (both as plain strings).
pub fn resolve_path(project_dir: &str, path: &str) -> String {
    if is_absolute_path(path) || is_url(path) {
        path.to_string()
    } else {
        format!("{}/{}", project_dir.trim_end_matches('/'), path)
    }
}

/// Whether a query's numbers are written "1.234,5": set on its CSV source, or found
/// in the file (`Ctx::sheets`).
pub fn decimal_comma(source: &Source, sheets: &BTreeMap<String, String>) -> bool {
    match source {
        Source::Csv { path, decimal, .. } => match decimal {
            Some(d) => d == ",",
            None => sheets
                .get(&csv_key(path))
                .is_some_and(|s| CsvDetected::decode(s).decimal.as_deref() == Some(",")),
        },
        _ => false,
    }
}

/// Text written "1.234,5" as SQL text DuckDB reads as a number ("1234.5").
pub fn comma_number_text(e: &str) -> String {
    format!(
        "replace(replace(regexp_replace(trim(CAST({e} AS VARCHAR)), '[$€£\\s]', '', 'g'), '.', ''), ',', '.')"
    )
}

/// The Windows code page Power Query names an encoding by.
pub fn code_page(encoding: Option<&str>) -> u32 {
    match encoding.map(str::to_ascii_lowercase).as_deref() {
        Some("utf-16" | "utf-16le") => 1200,
        // Files that aren't UTF-8 are nearly always Windows' Western European.
        Some("latin-1" | "iso-8859-1" | "windows-1252" | "cp1252") => 1252,
        _ => 65001,
    }
}

/// The encoding charted reads a Power Query code page as.
pub fn encoding_of_code_page(page: u32) -> Option<&'static str> {
    match page {
        1200 => Some("utf-16"),
        28591 | 1252 => Some("latin-1"),
        _ => None,
    }
}

fn source_sql(source: &Source, ctx: &Ctx) -> Result<String, StepError> {
    let file = |p: &str| quote::string(&resolve_path(ctx.project_dir, p));
    Ok(match source {
        Source::Csv {
            path,
            delimiter,
            header,
            encoding,
            decimal,
        } => {
            let found = ctx
                .sheets
                .get(&csv_key(path))
                .map(|s| CsvDetected::decode(s))
                .unwrap_or_default();
            let mut opts = vec![format!("header = {header}")];
            // Rows with fewer values than the header get blanks rather than turning
            // the whole file into one column (read in one pass, as values may hold
            // line breaks).
            if found.ragged {
                opts.push("null_padding = true, parallel = false".into());
            }
            if let Some(d) = delimiter {
                opts.push(format!("delim = {}", quote::string(d)));
            }
            if let Some(e) = encoding.as_ref().or(found.encoding.as_ref()) {
                opts.push(format!("encoding = {}", quote::string(e)));
            }
            if decimal
                .as_ref()
                .or(found.decimal.as_ref())
                .map(String::as_str)
                == Some(",")
            {
                opts.push("decimal_separator = ',', thousands = '.'".into());
            }
            if found.whole {
                opts.push("sample_size = -1".into());
            }
            format!(
                "SELECT * FROM read_csv({}, {})",
                file(path),
                opts.join(", ")
            )
        }
        Source::Calendar {
            start,
            end,
            fiscal_start,
        } => {
            let (a, b) = (calendar_date(start)?, calendar_date(end)?);
            if a > b {
                return Err(StepError::Invalid(
                    "the date table ends before it starts".into(),
                ));
            }
            let fs = (*fiscal_start).clamp(1, 12);
            let next = if fs == 1 {
                "0".to_string()
            } else {
                format!("CASE WHEN month(d) >= {fs} THEN 1 ELSE 0 END")
            };
            format!(
                "SELECT CAST(d AS DATE) AS \"Date\", year(d) AS \"Year\", 'Q' || quarter(d) AS \"Quarter\", \
                 month(d) AS \"MonthNumber\", monthname(d) AS \"MonthName\", strftime(d, '%Y-%m') AS \"YearMonth\", \
                 dayname(d) AS \"Weekday\", isodow(d) AS \"WeekdayNumber\", 'FY' || (year(d) + {next}) AS \"FiscalYear\" \
                 FROM generate_series(DATE '{a}', DATE '{b}', INTERVAL 1 DAY) AS t(d)"
            )
        }
        Source::Table { columns, rows } => table_sql(columns, rows)?,
        Source::PowerQuery {
            snapshot: Some(path),
            columns,
            ..
        } => {
            if !is_project_path(path) {
                return Err(StepError::Invalid(format!(
                    "\"{path}\" isn't a file in the project folder"
                )));
            }
            format!(
                "SELECT {} FROM read_parquet({})",
                kept_columns(columns, true).unwrap_or_else(|| "*".into()),
                file(path)
            )
        }
        // No rows, but the columns the model and the report use.
        Source::PowerQuery { columns, .. } => format!(
            "SELECT {} WHERE false",
            kept_columns(columns, false).unwrap_or_else(|| "CAST(NULL AS VARCHAR) AS \"_\"".into())
        ),
        // Compiled with the query it references (see `sql_upto`).
        Source::Reference { query } => return Err(StepError::UnknownQuery(query.clone())),
        Source::Parquet { path } => format!("SELECT * FROM read_parquet({})", file(path)),
        Source::Json { path } => format!("SELECT * FROM read_json_auto({})", file(path)),
        Source::Excel {
            path,
            sheet,
            header,
        } => {
            let cached = ctx.sheets.get(&sheet_key(path, sheet)).ok_or_else(|| {
                StepError::Invalid(format!("the sheet \"{sheet}\" of {path} hasn't been read"))
            })?;
            format!(
                "SELECT * FROM read_csv({}, header = {header}, all_varchar = {})",
                quote::string(cached),
                !header
            )
        }
        Source::Folder {
            path,
            pattern,
            header,
        } => {
            let glob = format!(
                "{}/{}",
                resolve_path(ctx.project_dir, path).trim_end_matches('/'),
                pattern
            );
            format!(
                "SELECT * EXCLUDE (filename), parse_filename(filename) AS \"Source.Name\" FROM read_csv({}, header = {header}, union_by_name = true, null_padding = true, filename = true)",
                quote::string(&glob)
            )
        }
        Source::Sqlite { path, table } => format!(
            "SELECT * FROM sqlite_scan({}, {})",
            file(path),
            quote::string(table)
        ),
        Source::Postgres {
            host,
            port,
            database,
            user,
            schema,
            table,
        } => format!(
            "SELECT {} FROM {}.{}.{}",
            (ctx.sheets.get(&postgres_key(source))).map_or("*", String::as_str),
            quote::ident(&postgres_alias(host, *port, database, user)),
            quote::ident(schema),
            quote::ident(table)
        ),
    })
}

/// The columns of a kept query, each in its type: read from its data, or null.
fn kept_columns(columns: &[(String, DataType)], read: bool) -> Option<String> {
    let list: Vec<String> = columns
        .iter()
        .map(|(name, t)| {
            let name = quote::ident(name);
            match (read, t) {
                (true, DataType::Unknown) => name,
                (true, t) => format!("TRY_CAST({name} AS {}) AS {name}", duckdb_type(*t)),
                (false, t) => format!("CAST(NULL AS {}) AS {name}", duckdb_type(*t)),
            }
        })
        .collect();
    (!list.is_empty()).then(|| list.join(", "))
}

/// A typed-in table as SQL: its text values in a VALUES list, each column converted to
/// its type (values that don't convert are blank, as with a type change).
fn table_sql(
    columns: &[(String, DataType)],
    rows: &[Vec<Option<String>>],
) -> Result<String, StepError> {
    if columns.is_empty() {
        return Err(StepError::Invalid("the table has no columns".into()));
    }
    let select = columns
        .iter()
        .enumerate()
        .map(|(i, (name, t))| {
            let v = format!("c{i}");
            let e = match t {
                DataType::String | DataType::Unknown => v,
                // A whole number only from a whole value (DuckDB rounds "2.5" to 3).
                DataType::Int64 => format!(
                    "CASE WHEN TRY_CAST({v} AS DOUBLE) = round(TRY_CAST({v} AS DOUBLE)) THEN TRY_CAST(TRY_CAST({v} AS DOUBLE) AS BIGINT) END"
                ),
                t => format!("TRY_CAST({v} AS {})", duckdb_type(*t)),
            };
            format!("{e} AS {}", quote::ident(name))
        })
        .collect::<Vec<_>>()
        .join(", ");
    let names = (0..columns.len())
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let value = |v: Option<&Option<String>>| match v {
        Some(Some(s)) => format!("CAST({} AS VARCHAR)", quote::string(s)),
        _ => "CAST(NULL AS VARCHAR)".into(),
    };
    let row = |r: &[Option<String>]| {
        format!(
            "({})",
            (0..columns.len())
                .map(|i| value(r.get(i)))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    Ok(if rows.is_empty() {
        // No rows: a blank row filtered out keeps the columns and their types.
        format!(
            "SELECT {select} FROM (VALUES {}) AS t({names}) WHERE false",
            row(&[])
        )
    } else {
        let values = rows.iter().map(|r| row(r)).collect::<Vec<_>>().join(", ");
        format!("SELECT {select} FROM (VALUES {values}) AS t({names})")
    })
}

/// The DuckDB type for a model type (Power Query's fixed decimal has four places).
pub fn duckdb_type(t: DataType) -> &'static str {
    match t {
        DataType::String | DataType::Unknown => "VARCHAR",
        DataType::Int64 => "BIGINT",
        DataType::Double => "DOUBLE",
        DataType::Decimal => "DECIMAL(19, 4)",
        DataType::Boolean => "BOOLEAN",
        DataType::Date => "DATE",
        DataType::Time => "TIME",
        DataType::DateTime => "TIMESTAMP",
        DataType::DateTimeTz => "TIMESTAMPTZ",
        DataType::Binary => "BLOB",
    }
}

fn idents(cols: &[String]) -> String {
    cols.iter()
        .map(|c| quote::ident(c))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A condition on a column. Values are text; DuckDB converts them to the column's type
/// for comparisons.
fn condition_sql(col: &str, c: &Condition) -> Option<String> {
    let e = quote::ident(col);
    let text = format!("CAST({e} AS VARCHAR)");
    let v = c.value.as_deref().map(quote::string);
    let like = |pattern: String| format!("{text} LIKE {pattern}");
    let esc = |s: &str| {
        s.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    };
    let raw = c.value.as_deref().unwrap_or("");
    Some(match c.op {
        FilterOp::Equals => format!("{e} = {}", v?),
        FilterOp::NotEquals => format!("{e} IS DISTINCT FROM {}", v?),
        FilterOp::Contains => like(quote::string(&format!("%{}%", esc(raw)))) + " ESCAPE '\\'",
        FilterOp::NotContains => format!(
            "NOT coalesce({} ESCAPE '\\', FALSE)",
            like(quote::string(&format!("%{}%", esc(raw))))
        ),
        FilterOp::StartsWith => like(quote::string(&format!("{}%", esc(raw)))) + " ESCAPE '\\'",
        FilterOp::EndsWith => like(quote::string(&format!("%{}", esc(raw)))) + " ESCAPE '\\'",
        FilterOp::Less => format!("{e} < {}", v?),
        FilterOp::LessOrEqual => format!("{e} <= {}", v?),
        FilterOp::Greater => format!("{e} > {}", v?),
        FilterOp::GreaterOrEqual => format!("{e} >= {}", v?),
        FilterOp::Between => format!(
            "{e} BETWEEN {} AND {}",
            v?,
            c.value2.as_deref().map(quote::string)?
        ),
        FilterOp::IsBlank => format!("({e} IS NULL OR {text} = '')"),
        FilterOp::IsNotBlank => format!("({e} IS NOT NULL AND {text} <> '')"),
    })
}

fn agg_sql(op: AggOp, col: Option<&str>) -> String {
    let c = col.map(quote::ident).unwrap_or_else(|| "*".into());
    match op {
        AggOp::Sum => format!("sum({c})"),
        AggOp::Average => format!("avg({c})"),
        AggOp::Min => format!("min({c})"),
        AggOp::Max => format!("max({c})"),
        AggOp::Count => format!("count({c})"),
        AggOp::CountDistinct => format!("count(DISTINCT {c})"),
        AggOp::CountRows => "count(*)".into(),
    }
}

fn step_sql(
    step: &Step,
    input: &str,
    ctx: &Ctx,
    seen: &mut Vec<String>,
    comma: bool,
) -> Result<String, StepError> {
    Ok(match step {
        Step::RemoveTopRows { count } => format!(
            "SELECT * EXCLUDE (\"__row\") FROM (SELECT *, row_number() OVER () AS \"__row\" FROM {input}) WHERE \"__row\" > {count}"
        ),
        Step::KeepTopRows { count } => format!("SELECT * FROM {input} LIMIT {count}"),
        Step::PromoteHeaders { names } => {
            if names.is_empty() {
                return Err(StepError::Invalid(
                    "there is no row to use as headers".into(),
                ));
            }
            // Positional columns take the first row's names; the first row goes.
            let cols: Vec<String> = names
                .iter()
                .enumerate()
                .map(|(i, n)| format!("#{} AS {}", i + 1, quote::ident(n)))
                .collect();
            format!(
                "SELECT {} FROM (SELECT * FROM (SELECT *, row_number() OVER () AS \"__row\" FROM {input}) WHERE \"__row\" > 1)",
                cols.join(", ")
            )
        }
        Step::ChangeTypes { columns } => {
            let cols: Vec<String> = columns
                .iter()
                .map(|(c, t)| {
                    let e = quote::ident(c);
                    let cast = match t {
                        // In a file that writes numbers "1.234,5", text reads that way.
                        DataType::Int64 | DataType::Double | DataType::Decimal if comma => format!(
                            "CASE WHEN typeof({e}) = 'VARCHAR' THEN TRY_CAST({} AS {ty}) ELSE TRY_CAST({e} AS {ty}) END",
                            comma_number_text(&e),
                            ty = duckdb_type(*t)
                        ),
                        // Text like "1,234.50" or "$12" still reads as a number.
                        DataType::Int64 | DataType::Double | DataType::Decimal => format!(
                            "coalesce(TRY_CAST({e} AS {ty}), TRY_CAST(regexp_replace(CAST({e} AS VARCHAR), '[,$€£\\s]', '', 'g') AS {ty}))",
                            ty = duckdb_type(*t)
                        ),
                        DataType::String => format!("CAST({e} AS VARCHAR)"),
                        _ => format!("TRY_CAST({e} AS {})", duckdb_type(*t)),
                    };
                    format!("{cast} AS {e}")
                })
                .collect();
            format!("SELECT * REPLACE ({}) FROM {input}", cols.join(", "))
        }
        Step::SelectColumns { columns } => format!("SELECT {} FROM {input}", idents(columns)),
        Step::RemoveColumns { columns } => {
            format!("SELECT * EXCLUDE ({}) FROM {input}", idents(columns))
        }
        Step::RenameColumns { renames } => {
            let cols: Vec<String> = renames
                .iter()
                .map(|(from, to)| format!("{} AS {}", quote::ident(from), quote::ident(to)))
                .collect();
            format!("SELECT * RENAME ({}) FROM {input}", cols.join(", "))
        }
        Step::FilterRows {
            column,
            conditions,
            or,
        } => {
            let parts: Vec<String> = conditions
                .iter()
                .filter_map(|c| condition_sql(column, c))
                .collect();
            if parts.is_empty() {
                format!("SELECT * FROM {input}")
            } else {
                format!(
                    "SELECT * FROM {input} WHERE {}",
                    parts
                        .iter()
                        .map(|p| format!("({p})"))
                        .collect::<Vec<_>>()
                        .join(if *or { " OR " } else { " AND " })
                )
            }
        }
        Step::RemoveDuplicates { columns } => {
            // Keeps the first row of each group, in order; blanks match each other.
            let numbered = format!("(SELECT *, row_number() OVER () AS \"__row\" FROM {input})");
            let firsts = if columns.is_empty() {
                format!(
                    "SELECT min(\"__row\") AS m, * EXCLUDE (\"__row\") FROM {numbered} GROUP BY ALL"
                )
            } else {
                format!(
                    "SELECT min(\"__row\") AS m FROM {numbered} GROUP BY {}",
                    idents(columns)
                )
            };
            format!(
                "SELECT * EXCLUDE (\"__row\") FROM {numbered} WHERE \"__row\" IN (SELECT m FROM ({firsts})) ORDER BY \"__row\""
            )
        }
        // Keeps rows where some column has a value.
        Step::RemoveBlankRows => {
            format!("SELECT * FROM {input} WHERE trim(concat_ws('', *COLUMNS(*))) <> ''")
        }
        Step::ReplaceValues {
            columns,
            find,
            replace,
            whole,
        } => {
            let cols: Vec<String> = columns
                .iter()
                .map(|c| {
                    let e = quote::ident(c);
                    let r = quote::string(replace);
                    if *whole {
                        if find.is_empty() {
                            format!("CASE WHEN {e} IS NULL OR CAST({e} AS VARCHAR) = '' THEN {r} ELSE CAST({e} AS VARCHAR) END AS {e}")
                        } else {
                            format!("CASE WHEN CAST({e} AS VARCHAR) = {} THEN {r} ELSE CAST({e} AS VARCHAR) END AS {e}", quote::string(find))
                        }
                    } else {
                        format!("replace(CAST({e} AS VARCHAR), {}, {r}) AS {e}", quote::string(find))
                    }
                })
                .collect();
            format!("SELECT * REPLACE ({}) FROM {input}", cols.join(", "))
        }
        Step::SplitColumn {
            column,
            delimiter,
            mode,
            names,
        } => {
            let e = format!("CAST({} AS VARCHAR)", quote::ident(column));
            let d = quote::string(delimiter);
            let parts: Vec<String> = match mode {
                SplitMode::Each => names
                    .iter()
                    .enumerate()
                    .map(|(i, n)| {
                        format!(
                            "nullif(split_part({e}, {d}, {}), '') AS {}",
                            i + 1,
                            quote::ident(n)
                        )
                    })
                    .collect(),
                SplitMode::Left | SplitMode::Right => {
                    let pos = if *mode == SplitMode::Left {
                        format!("strpos({e}, {d})")
                    } else {
                        format!(
                            "(length({e}) - strpos(reverse({e}), reverse({d})) - length({d}) + 2)"
                        )
                    };
                    let first = format!(
                        "CASE WHEN strpos({e}, {d}) = 0 THEN {e} ELSE left({e}, {pos} - 1) END"
                    );
                    let second = format!(
                        "CASE WHEN strpos({e}, {d}) = 0 THEN NULL ELSE substr({e}, {pos} + length({d})) END"
                    );
                    let mut v = vec![format!("{first} AS {}", quote::ident(&names[0]))];
                    if let Some(n) = names.get(1) {
                        v.push(format!("{second} AS {}", quote::ident(n)));
                    }
                    v
                }
            };
            format!(
                "SELECT * EXCLUDE ({c}), {} FROM {input}",
                parts.join(", "),
                c = quote::ident(column)
            )
        }
        Step::MergeColumns {
            columns,
            separator,
            name,
        } => format!(
            "SELECT * EXCLUDE ({cols}), concat_ws({}, {}) AS {} FROM {input}",
            quote::string(separator),
            columns
                .iter()
                .map(|c| format!("coalesce(CAST({} AS VARCHAR), '')", quote::ident(c)))
                .collect::<Vec<_>>()
                .join(", "),
            quote::ident(name),
            cols = idents(columns)
        ),
        Step::CustomColumn { name, formula } => {
            let e = mformula::parse(formula, &[]).map_err(|e| StepError::Invalid(e.0))?;
            format!(
                "SELECT *, {} AS {} FROM {input}",
                mformula::to_sql(&e),
                quote::ident(name)
            )
        }
        Step::ConditionalColumn {
            name,
            rules,
            otherwise,
        } => {
            let whens: Vec<String> = rules
                .iter()
                .filter_map(|r| {
                    let c = Condition {
                        op: r.op,
                        value: r.value.clone(),
                        value2: None,
                    };
                    condition_sql(&r.column, &c)
                        .map(|p| format!("WHEN {p} THEN {}", quote::string(&r.output)))
                })
                .collect();
            let other = otherwise
                .as_deref()
                .map(quote::string)
                .unwrap_or_else(|| "NULL".into());
            if whens.is_empty() {
                format!("SELECT *, {other} AS {} FROM {input}", quote::ident(name))
            } else {
                format!(
                    "SELECT *, CASE {} ELSE {other} END AS {} FROM {input}",
                    whens.join(" "),
                    quote::ident(name)
                )
            }
        }
        Step::GroupBy { keys, aggregates } => {
            let mut cols: Vec<String> = keys.iter().map(|k| quote::ident(k)).collect();
            for a in aggregates {
                cols.push(format!(
                    "{} AS {}",
                    agg_sql(a.op, a.column.as_deref()),
                    quote::ident(&a.name)
                ));
            }
            if keys.is_empty() {
                format!("SELECT {} FROM {input}", cols.join(", "))
            } else {
                format!(
                    "SELECT {} FROM {input} GROUP BY {} ORDER BY {}",
                    cols.join(", "),
                    idents(keys),
                    idents(keys)
                )
            }
        }
        Step::Unpivot {
            columns,
            attribute,
            value,
        } => format!(
            "SELECT * FROM (UNPIVOT {input} ON {} INTO NAME {} VALUE {})",
            columns
                .iter()
                .map(|c| format!(
                    "CAST({} AS VARCHAR) AS {}",
                    quote::ident(c),
                    quote::ident(c)
                ))
                .collect::<Vec<_>>()
                .join(", "),
            quote::ident(attribute),
            quote::ident(value)
        ),
        Step::Pivot {
            column,
            values_column,
            values,
            aggregate,
        } => format!(
            "SELECT * FROM (PIVOT {input} ON {} IN ({}) USING {})",
            quote::ident(column),
            values
                .iter()
                .map(|v| quote::string(v))
                .collect::<Vec<_>>()
                .join(", "),
            agg_sql(*aggregate, Some(values_column))
        ),
        Step::FillDown { columns } => {
            let cols: Vec<String> = columns
                .iter()
                .map(|c| {
                    let e = quote::ident(c);
                    format!("last_value({e} IGNORE NULLS) OVER (ORDER BY \"__row\" ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW) AS {e}")
                })
                .collect();
            format!(
                "SELECT * EXCLUDE (\"__row\") REPLACE ({}) FROM (SELECT *, row_number() OVER () AS \"__row\" FROM {input}) ORDER BY \"__row\"",
                cols.join(", ")
            )
        }
        Step::AddIndex { name, start, step } => format!(
            "SELECT *, {start} + (row_number() OVER () - 1) * {step} AS {} FROM {input}",
            quote::ident(name)
        ),
        Step::ExtractText {
            column,
            extract,
            new_column,
        } => {
            let e = format!("CAST({} AS VARCHAR)", quote::ident(column));
            let x = match extract {
                Extract::Length => format!("length({e})"),
                Extract::First { count } => format!("left({e}, {count})"),
                Extract::Last { count } => format!("right({e}, {count})"),
                Extract::Range { start, count } => format!("substr({e}, {}, {count})", start + 1),
                Extract::BeforeDelimiter { delimiter } => {
                    let d = quote::string(delimiter);
                    format!(
                        "CASE WHEN strpos({e}, {d}) = 0 THEN {e} ELSE left({e}, strpos({e}, {d}) - 1) END"
                    )
                }
                Extract::AfterDelimiter { delimiter } => {
                    let d = quote::string(delimiter);
                    format!(
                        "CASE WHEN strpos({e}, {d}) = 0 THEN '' ELSE substr({e}, strpos({e}, {d}) + length({d})) END"
                    )
                }
            };
            match new_column {
                Some(n) => format!("SELECT *, {x} AS {} FROM {input}", quote::ident(n)),
                None => format!(
                    "SELECT * REPLACE ({x} AS {}) FROM {input}",
                    quote::ident(column)
                ),
            }
        }
        Step::FormatText { columns, format } => {
            let cols: Vec<String> = columns
                .iter()
                .map(|c| {
                    let e = format!("CAST({} AS VARCHAR)", quote::ident(c));
                    let x = match format {
                        TextOp::Lower => format!("lower({e})"),
                        TextOp::Upper => format!("upper({e})"),
                        TextOp::Trim => format!("trim({e})"),
                        TextOp::Clean => format!("regexp_replace({e}, '[\\x00-\\x1F\\x7F]', '', 'g')"),
                        TextOp::Capitalize => format!(
                            "array_to_string(list_transform(string_split(lower({e}), ' '), lambda w: upper(left(w, 1)) || substr(w, 2)), ' ')"
                        ),
                    };
                    format!("{x} AS {}", quote::ident(c))
                })
                .collect();
            format!("SELECT * REPLACE ({}) FROM {input}", cols.join(", "))
        }
        Step::SortRows { columns } => format!(
            "SELECT * FROM {input} ORDER BY {}",
            columns
                .iter()
                .map(|(c, d)| format!("{} {}", quote::ident(c), if *d { "DESC" } else { "ASC" }))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Step::MergeQueries {
            query,
            left,
            right,
            kind,
            columns,
            prefix,
        } => {
            if left.len() != right.len() || left.is_empty() {
                return Err(StepError::Invalid(
                    "choose the same number of matching columns in both queries".into(),
                ));
            }
            let other = query_sql(lookup(ctx, query)?, ctx, seen)?;
            let on: Vec<String> = left
                .iter()
                .zip(right)
                .map(|(l, r)| format!("a.{} = b.{}", quote::ident(l), quote::ident(r)))
                .collect();
            let added: Vec<String> = columns
                .iter()
                .map(|c| {
                    let n = match prefix {
                        Some(p) if !p.is_empty() => format!("{p}.{c}"),
                        _ => c.clone(),
                    };
                    format!("b.{} AS {}", quote::ident(c), quote::ident(&n))
                })
                .collect();
            let select = std::iter::once("a.*".to_string())
                .chain(added)
                .collect::<Vec<_>>()
                .join(", ");
            match kind {
                JoinKind::LeftAnti => format!(
                    "SELECT a.* FROM {input} AS a ANTI JOIN ({other}) AS b ON {}",
                    on.join(" AND ")
                ),
                _ => {
                    let j = match kind {
                        JoinKind::LeftOuter => "LEFT JOIN",
                        JoinKind::RightOuter => "RIGHT JOIN",
                        JoinKind::FullOuter => "FULL JOIN",
                        _ => "JOIN",
                    };
                    format!(
                        "SELECT {select} FROM {input} AS a {j} ({other}) AS b ON {}",
                        on.join(" AND ")
                    )
                }
            }
        }
        Step::AppendQueries { queries } => {
            let mut parts = vec![format!("SELECT * FROM {input}")];
            for q in queries {
                parts.push(format!(
                    "SELECT * FROM ({})",
                    query_sql(lookup(ctx, q)?, ctx, seen)?
                ));
            }
            parts.join(" UNION ALL BY NAME ")
        }
        Step::ExpandJsonColumns {
            column,
            fields,
            keep,
        } => {
            check_json_fields(fields)?;
            let cols: Vec<String> = fields
                .iter()
                .map(|f| {
                    let v = format!(
                        "json_extract_string(\"__json\", {})",
                        quote::string(&json_pointer(&f.key))
                    );
                    let e = match f.data_type {
                        DataType::String | DataType::Unknown | DataType::Binary => v,
                        // "1e3" is a whole number too.
                        DataType::Int64 => format!(
                            "coalesce(TRY_CAST({v} AS BIGINT), TRY_CAST(TRY_CAST({v} AS DOUBLE) AS BIGINT))"
                        ),
                        t => format!("TRY_CAST({v} AS {})", duckdb_type(t)),
                    };
                    format!("{e} AS {}", quote::ident(&f.name))
                })
                .collect();
            let exclude = if *keep {
                "\"__json\"".to_string()
            } else {
                format!("{}, \"__json\"", quote::ident(column))
            };
            format!(
                "SELECT * EXCLUDE ({exclude}), {} FROM (SELECT * REPLACE ({} AS \"__json\") FROM (SELECT *, {} AS \"__json\" FROM {input}))",
                cols.join(", "),
                json_of_kind("OBJECT", "\"__json\""),
                json_text(column)
            )
        }
        // Rows are numbered so they stay in order; a row with nothing to expand gets one
        // blank item.
        Step::ExpandJsonRows { column } => format!(
            "SELECT * EXCLUDE (\"__row\", \"__json\", \"__items\", \"__i\") REPLACE (\"__items\"[\"__i\"] AS {c}) FROM (SELECT *, unnest(generate_series(1, greatest(coalesce(len(\"__items\"), 0), 1))) AS \"__i\" FROM (SELECT *, row_number() OVER () AS \"__row\", {} AS \"__items\" FROM (SELECT *, {} AS \"__json\" FROM {input}))) ORDER BY \"__row\", \"__i\"",
            json_of_kind("ARRAY", "json_extract_string(\"__json\", '$[*]')"),
            json_text(column),
            c = quote::ident(column)
        ),
    })
}

/// A column's value as JSON text: text as it is, anything else (a JSON file's nested
/// values) written as JSON.
pub fn json_text(column: &str) -> String {
    let c = quote::ident(column);
    format!(
        "CASE WHEN typeof({c}) IN ('VARCHAR', 'JSON') THEN CAST({c} AS VARCHAR) ELSE CAST(to_json({c}) AS VARCHAR) END"
    )
}

/// `then` for rows whose `"__json"` (JSON text) is of `kind` ("OBJECT" or "ARRAY"), blank
/// for the rest. DuckDB's JSON functions fail on text that isn't JSON, so validity is
/// checked first, in a CASE of its own.
fn json_of_kind(kind: &str, then: &str) -> String {
    format!(
        "CASE WHEN json_valid(\"__json\") THEN CASE WHEN json_type(\"__json\") = '{kind}' THEN {then} END END"
    )
}

/// The JSON Pointer (RFC 6901) of a top-level key. Unlike a JSON path, any key can be
/// written: only `~` and `/` are escaped.
pub fn json_pointer(key: &str) -> String {
    format!("/{}", key.replace('~', "~0").replace('/', "~1"))
}

fn check_json_fields(fields: &[JsonField]) -> Result<(), StepError> {
    if fields.is_empty() {
        return Err(StepError::Invalid(
            "choose at least one field to expand".into(),
        ));
    }
    for (i, f) in fields.iter().enumerate() {
        if f.name.trim().is_empty() {
            return Err(StepError::Invalid(format!(
                "the field \"{}\" needs a column name",
                f.key
            )));
        }
        if fields[..i].iter().any(|o| o.name == f.name) {
            return Err(StepError::Invalid(format!(
                "two fields would both become the column \"{}\"",
                f.name
            )));
        }
    }
    Ok(())
}

fn lookup<'a>(ctx: &'a Ctx, id: &str) -> Result<&'a Query, StepError> {
    let q = ctx
        .queries
        .iter()
        .find(|q| q.id == id)
        .ok_or_else(|| StepError::UnknownQuery(id.to_string()))?;
    // A function, a parameter or a staging query: nothing to start from.
    if let Source::PowerQuery {
        snapshot: None,
        columns,
        ..
    } = &q.source
        && columns.is_empty()
        && q.no_load
    {
        return Err(StepError::Invalid(format!(
            "charted keeps the Power Query of \"{}\" but can't run it, so nothing can be built on it here",
            q.name
        )));
    }
    Ok(q)
}

fn query_sql(query: &Query, ctx: &Ctx, seen: &mut Vec<String>) -> Result<String, StepError> {
    sql_upto(query, query.steps.len(), ctx, seen)
}

fn sql_upto(
    query: &Query,
    upto: usize,
    ctx: &Ctx,
    seen: &mut Vec<String>,
) -> Result<String, StepError> {
    if seen.contains(&query.id) {
        let names: Vec<String> = seen
            .iter()
            .filter_map(|id| {
                ctx.queries
                    .iter()
                    .find(|q| &q.id == id)
                    .map(|q| format!("\"{}\"", q.name))
            })
            .collect();
        return Err(StepError::Cycle(names.join(", ")));
    }
    seen.push(query.id.clone());
    let source = match &query.source {
        Source::Reference { query: other } => query_sql(lookup(ctx, other)?, ctx, seen)?,
        s => source_sql(s, ctx)?,
    };
    let comma = decimal_comma(&query.source, ctx.sheets);
    let n = upto.min(query.steps.len());
    let out = if n == 0 {
        source
    } else {
        let mut ctes = vec![format!("s0 AS ({source})")];
        for (i, step) in query.steps.iter().take(n).enumerate() {
            ctes.push(format!(
                "s{} AS ({})",
                i + 1,
                step_sql(step, &format!("s{i}"), ctx, seen, comma)?
            ));
        }
        format!("WITH {}\nSELECT * FROM s{n}", ctes.join(",\n"))
    };
    seen.pop();
    Ok(out)
}

/// Compiles a query to one SELECT statement, with each step as a CTE.
pub fn to_sql(query: &Query, ctx: &Ctx) -> Result<String, StepError> {
    query_sql(query, ctx, &mut Vec::new())
}

/// The SQL of the query's source and its first `upto` steps (the query editor's
/// preview of a selected step).
pub fn to_sql_upto(query: &Query, upto: usize, ctx: &Ctx) -> Result<String, StepError> {
    sql_upto(query, upto, ctx, &mut Vec::new())
}

/// An M string literal.
pub fn m_string(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// An M identifier: `#"Changed Type"` when it needs quoting.
pub fn m_ident(s: &str) -> String {
    if !s.is_empty()
        && s.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !s.starts_with(|c: char| c.is_ascii_digit())
    {
        s.to_string()
    } else {
        format!("#{}", m_string(s))
    }
}

pub fn m_type(t: DataType) -> &'static str {
    match t {
        DataType::String => "type text",
        DataType::Int64 => "Int64.Type",
        DataType::Double => "type number",
        DataType::Decimal => "Currency.Type",
        DataType::Boolean => "type logical",
        DataType::Date => "type date",
        DataType::Time => "type time",
        DataType::DateTime => "type datetime",
        DataType::DateTimeTz => "type datetimezone",
        DataType::Binary | DataType::Unknown => "type any",
    }
}

/// A literal in M: numbers and true/false as such, everything else as text.
fn m_literal(v: &str) -> String {
    if v.parse::<f64>().is_ok() && !v.trim().is_empty() {
        v.trim().to_string()
    } else if v == "true" || v == "false" {
        v.to_string()
    } else {
        m_string(v)
    }
}

fn m_list(xs: &[String]) -> String {
    format!(
        "{{{}}}",
        xs.iter()
            .map(|x| m_string(x))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn m_condition(col: &str, c: &Condition) -> String {
    let x = format!("[{col}]");
    let v = c.value.as_deref().unwrap_or("");
    let lit = m_literal(v);
    match c.op {
        FilterOp::Equals => format!("{x} = {lit}"),
        FilterOp::NotEquals => format!("{x} <> {lit}"),
        FilterOp::Contains => format!("Text.Contains({x}, {})", m_string(v)),
        FilterOp::NotContains => format!("not Text.Contains({x}, {})", m_string(v)),
        FilterOp::StartsWith => format!("Text.StartsWith({x}, {})", m_string(v)),
        FilterOp::EndsWith => format!("Text.EndsWith({x}, {})", m_string(v)),
        FilterOp::Less => format!("{x} < {lit}"),
        FilterOp::LessOrEqual => format!("{x} <= {lit}"),
        FilterOp::Greater => format!("{x} > {lit}"),
        FilterOp::GreaterOrEqual => format!("{x} >= {lit}"),
        FilterOp::Between => format!(
            "{x} >= {lit} and {x} <= {}",
            m_literal(c.value2.as_deref().unwrap_or(""))
        ),
        FilterOp::IsBlank => format!("({x} = null or {x} = \"\")"),
        FilterOp::IsNotBlank => format!("({x} <> null and {x} <> \"\")"),
    }
}

fn m_agg(a: &Aggregate) -> String {
    let c = a
        .column
        .as_deref()
        .map(|c| format!("[{c}]"))
        .unwrap_or_default();
    let f = match a.op {
        AggOp::Sum => format!("List.Sum({c})"),
        AggOp::Average => format!("List.Average({c})"),
        AggOp::Min => format!("List.Min({c})"),
        AggOp::Max => format!("List.Max({c})"),
        AggOp::Count => format!("List.NonNullCount({c})"),
        AggOp::CountDistinct => format!("List.Count(List.Distinct({c}))"),
        AggOp::CountRows => "Table.RowCount(_)".into(),
    };
    format!("{{{}, each {f}}}", m_string(&a.name))
}

/// The name of the M parameter for the folder that queries read files from: `SourceFolder`,
/// unless one of the queries (a parameter kept from Power BI, say) has that name.
pub fn folder_parameter(queries: &[Query]) -> String {
    let mut name = "SourceFolder".to_string();
    let mut k = 2;
    while queries.iter().any(|q| q.name == name) {
        name = format!("SourceFolder {k}");
        k += 1;
    }
    name
}

/// The query's M steps: (step name, expression), the source steps first. Files are
/// read relative to the `SourceFolder` parameter unless absolute; other queries are
/// referred to by name.
pub fn m_steps(q: &Query, queries: &[Query]) -> Vec<(String, String)> {
    let mut steps: Vec<(String, String)> = Vec::new();
    let folder = m_ident(&folder_parameter(queries));
    let file = |p: &str| {
        if is_url(p) {
            format!("Web.Contents({})", m_string(p))
        } else if is_absolute_path(p) {
            format!("File.Contents({})", m_string(p))
        } else {
            format!("File.Contents({folder} & {})", m_string(p))
        }
    };
    let promote = |prev: &str| {
        format!(
            "Table.PromoteHeaders({}, [PromoteAllScalars=true])",
            m_ident(prev)
        )
    };
    match &q.source {
        Source::Csv {
            path,
            delimiter,
            header,
            encoding,
            ..
        } => {
            let delim = delimiter.clone().unwrap_or_else(|| ",".into());
            steps.push((
                "Source".into(),
                format!(
                    "Csv.Document({}, [Delimiter={}, Encoding={}, QuoteStyle=QuoteStyle.Csv])",
                    file(path),
                    m_string(&delim),
                    code_page(encoding.as_deref())
                ),
            ));
            if *header {
                steps.push(("Promoted Headers".into(), promote("Source")));
            }
        }
        Source::Calendar {
            start,
            end,
            fiscal_start,
        } => {
            let m_date = |d: &str| -> String {
                let p: Vec<&str> = d.split('-').collect();
                let n = |x: &str| x.trim_start_matches('0').to_string();
                format!("#date({}, {}, {})", p[0], n(p[1]), n(p[2]))
            };
            let (a, b) = (m_date(start), m_date(end));
            steps.push((
                "Source".into(),
                format!("List.Dates({a}, Duration.Days({b} - {a}) + 1, #duration(1, 0, 0, 0))"),
            ));
            steps.push((
                "To Table".into(),
                "Table.FromList(Source, Splitter.SplitByNothing(), type table [Date = date])"
                    .into(),
            ));
            let fs = (*fiscal_start).clamp(1, 12);
            let fiscal = if fs == 1 {
                "\"FY\" & Text.From(Date.Year([Date]))".to_string()
            } else {
                format!(
                    "\"FY\" & Text.From(Date.Year([Date]) + (if Date.Month([Date]) >= {fs} then 1 else 0))"
                )
            };
            let mut prev = "To Table".to_string();
            for (name, expr, ty) in [
                ("Year", "Date.Year([Date])".to_string(), "Int64.Type"),
                (
                    "Quarter",
                    "\"Q\" & Text.From(Date.QuarterOfYear([Date]))".into(),
                    "type text",
                ),
                ("MonthNumber", "Date.Month([Date])".into(), "Int64.Type"),
                (
                    "MonthName",
                    "Date.MonthName([Date], \"en-US\")".into(),
                    "type text",
                ),
                (
                    "YearMonth",
                    "Date.ToText([Date], \"yyyy-MM\")".into(),
                    "type text",
                ),
                (
                    "Weekday",
                    "Date.DayOfWeekName([Date], \"en-US\")".into(),
                    "type text",
                ),
                (
                    "WeekdayNumber",
                    "Date.DayOfWeek([Date], Day.Monday) + 1".into(),
                    "Int64.Type",
                ),
                ("FiscalYear", fiscal.clone(), "type text"),
            ] {
                let step = format!("Added {name}");
                steps.push((
                    step.clone(),
                    format!(
                        "Table.AddColumn({}, {}, each {expr}, {ty})",
                        m_ident(&prev),
                        m_string(name)
                    ),
                ));
                prev = step;
            }
        }
        Source::Parquet { path } => {
            steps.push(("Source".into(), format!("Parquet.Document({})", file(path))))
        }
        Source::Json { path } => {
            steps.push(("Source".into(), format!("Json.Document({})", file(path))));
            steps.push(("To Table".into(), "Table.FromRecords(Source)".into()));
        }
        Source::Excel {
            path,
            sheet,
            header,
        } => {
            steps.push((
                "Source".into(),
                format!("Excel.Workbook({}, null, true)", file(path)),
            ));
            steps.push((
                "Sheet".into(),
                format!("Source{{[Item={},Kind=\"Sheet\"]}}[Data]", m_string(sheet)),
            ));
            if *header {
                steps.push(("Promoted Headers".into(), promote("Sheet")));
            }
        }
        Source::Folder {
            path,
            pattern,
            header,
        } => {
            let folder = if is_absolute_path(path) {
                m_string(path)
            } else {
                format!("{folder} & {}", m_string(path))
            };
            let ext = pattern.trim_start_matches('*');
            steps.push(("Source".into(), format!("Folder.Files({folder})")));
            steps.push((
                "Filtered Files".into(),
                format!(
                    "Table.SelectRows(Source, each Text.EndsWith([Name], {}))",
                    m_string(ext)
                ),
            ));
            let read = if *header {
                "Table.PromoteHeaders(Csv.Document([Content]), [PromoteAllScalars=true])"
            } else {
                "Csv.Document([Content])"
            };
            steps.push((
                "Read Files".into(),
                format!("Table.AddColumn(#\"Filtered Files\", \"Data\", each {read})"),
            ));
            steps.push((
                "Combined".into(),
                "Table.Combine(Table.TransformRows(#\"Read Files\", each Table.AddColumn([Data], \"Source.Name\", (r) => [Name])))".into(),
            ));
        }
        Source::Sqlite { path, table } => {
            steps.push((
                "Source".into(),
                format!(
                    "Odbc.DataSource(\"database=\" & {})",
                    if is_absolute_path(path) {
                        m_string(path)
                    } else {
                        format!("{folder} & {}", m_string(path))
                    }
                ),
            ));
            steps.push((
                "Table".into(),
                format!("Source{{[Name={}]}}[Data]", m_string(table)),
            ));
        }
        Source::Postgres {
            host,
            port,
            database,
            schema,
            table,
            ..
        } => {
            steps.push((
                "Source".into(),
                format!(
                    "PostgreSQL.Database({}, {})",
                    m_string(&if host.contains(':') {
                        format!("[{host}]:{port}")
                    } else {
                        format!("{host}:{port}")
                    }),
                    m_string(database)
                ),
            ));
            steps.push((
                "Table".into(),
                format!(
                    "Source{{[Schema={},Item={}]}}[Data]",
                    m_string(schema),
                    m_string(table)
                ),
            ));
        }
        // The original stays whole; on lines of its own, since it can end in a comment.
        Source::PowerQuery { m, .. } => steps.push(("Source".into(), format!("(\n{m}\n)"))),
        Source::Reference { .. } | Source::Table { .. } => {}
    }
    let name_of = |id: &str| {
        queries
            .iter()
            .find(|x| x.id == id)
            .map(|x| m_ident(&x.name))
            .unwrap_or_else(|| m_ident(id))
    };
    match &q.source {
        Source::Reference { query } => steps.push(("Source".into(), name_of(query))),
        Source::Table { columns, rows } => {
            steps.push(("Source".into(), table_m(columns, rows)));
            steps.push((
                "Changed Type".into(),
                format!(
                    "Table.TransformColumnTypes(Source, {{{}}})",
                    columns
                        .iter()
                        .map(|(c, t)| format!("{{{}, {}}}", m_string(c), m_type(*t)))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        }
        _ => {}
    }
    let names = q.step_display_names();
    for (i, s) in q.steps.iter().enumerate() {
        let prev = m_ident(&steps.last().unwrap().0);
        let e = match s {
            Step::RemoveTopRows { count } => format!("Table.Skip({prev}, {count})"),
            Step::KeepTopRows { count } => format!("Table.FirstN({prev}, {count})"),
            Step::PromoteHeaders { .. } => {
                format!("Table.PromoteHeaders({prev}, [PromoteAllScalars=true])")
            }
            Step::ChangeTypes { columns } => format!(
                "Table.TransformColumnTypes({prev}, {{{}}}{})",
                columns
                    .iter()
                    .map(|(c, t)| format!("{{{}, {}}}", m_string(c), m_type(*t)))
                    .collect::<Vec<_>>()
                    .join(", "),
                // Numbers written "1.234,5" read in a culture that writes them so.
                if matches!(&q.source, Source::Csv { decimal: Some(d), .. } if d == ",") {
                    ", \"de-DE\""
                } else {
                    ""
                }
            ),
            Step::SelectColumns { columns } => {
                format!("Table.SelectColumns({prev}, {})", m_list(columns))
            }
            Step::RemoveColumns { columns } => {
                format!("Table.RemoveColumns({prev}, {})", m_list(columns))
            }
            Step::RenameColumns { renames } => format!(
                "Table.RenameColumns({prev}, {{{}}})",
                renames
                    .iter()
                    .map(|(a, b)| format!("{{{}, {}}}", m_string(a), m_string(b)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Step::FilterRows {
                column,
                conditions,
                or,
            } => {
                let parts: Vec<String> =
                    conditions.iter().map(|c| m_condition(column, c)).collect();
                format!(
                    "Table.SelectRows({prev}, each {})",
                    if parts.is_empty() {
                        "true".into()
                    } else {
                        parts.join(if *or { " or " } else { " and " })
                    }
                )
            }
            Step::RemoveDuplicates { columns } => {
                if columns.is_empty() {
                    format!("Table.Distinct({prev})")
                } else {
                    format!("Table.Distinct({prev}, {})", m_list(columns))
                }
            }
            Step::RemoveBlankRows => format!(
                "Table.SelectRows({prev}, each not List.IsEmpty(List.RemoveMatchingItems(Record.FieldValues(_), {{\"\", null}})))"
            ),
            Step::ReplaceValues {
                columns,
                find,
                replace,
                whole,
            } => format!(
                "Table.ReplaceValue({prev}, {}, {}, {}, {})",
                if *whole && find.is_empty() {
                    "null".into()
                } else {
                    m_string(find)
                },
                m_string(replace),
                if *whole {
                    "Replacer.ReplaceValue"
                } else {
                    "Replacer.ReplaceText"
                },
                m_list(columns)
            ),
            Step::SplitColumn {
                column,
                delimiter,
                mode,
                names,
            } => {
                let splitter = match mode {
                    SplitMode::Each => format!(
                        "Splitter.SplitTextByDelimiter({}, QuoteStyle.Csv)",
                        m_string(delimiter)
                    ),
                    SplitMode::Left => format!(
                        "Splitter.SplitTextByEachDelimiter({{{}}}, QuoteStyle.Csv, false)",
                        m_string(delimiter)
                    ),
                    SplitMode::Right => format!(
                        "Splitter.SplitTextByEachDelimiter({{{}}}, QuoteStyle.Csv, true)",
                        m_string(delimiter)
                    ),
                };
                format!(
                    "Table.SplitColumn({prev}, {}, {splitter}, {})",
                    m_string(column),
                    m_list(names)
                )
            }
            Step::MergeColumns {
                columns,
                separator,
                name,
            } => format!(
                "Table.CombineColumns(Table.TransformColumnTypes({prev}, {{{}}}), {}, Combiner.CombineTextByDelimiter({}, QuoteStyle.None), {})",
                columns
                    .iter()
                    .map(|c| format!("{{{}, type text}}", m_string(c)))
                    .collect::<Vec<_>>()
                    .join(", "),
                m_list(columns),
                m_string(separator),
                m_string(name)
            ),
            Step::CustomColumn { name, formula } => {
                let body = mformula::parse(formula, &[])
                    .map(|e| mformula::to_m(&e))
                    .unwrap_or_else(|_| formula.clone());
                format!("Table.AddColumn({prev}, {}, each {body})", m_string(name))
            }
            Step::ConditionalColumn {
                name,
                rules,
                otherwise,
            } => {
                let mut body = otherwise
                    .as_deref()
                    .map(m_literal)
                    .unwrap_or_else(|| "null".into());
                for r in rules.iter().rev() {
                    let c = Condition {
                        op: r.op,
                        value: r.value.clone(),
                        value2: None,
                    };
                    body = format!(
                        "if {} then {} else {body}",
                        m_condition(&r.column, &c),
                        m_literal(&r.output)
                    );
                }
                format!("Table.AddColumn({prev}, {}, each {body})", m_string(name))
            }
            Step::GroupBy { keys, aggregates } => format!(
                "Table.Group({prev}, {}, {{{}}})",
                m_list(keys),
                aggregates.iter().map(m_agg).collect::<Vec<_>>().join(", ")
            ),
            Step::Unpivot {
                columns,
                attribute,
                value,
            } => format!(
                "Table.Unpivot({prev}, {}, {}, {})",
                m_list(columns),
                m_string(attribute),
                m_string(value)
            ),
            Step::Pivot {
                column,
                values_column,
                values,
                aggregate,
            } => {
                let f = match aggregate {
                    AggOp::Sum => "List.Sum",
                    AggOp::Average => "List.Average",
                    AggOp::Min => "List.Min",
                    AggOp::Max => "List.Max",
                    AggOp::Count | AggOp::CountRows => "List.NonNullCount",
                    AggOp::CountDistinct => "each List.Count(List.Distinct(_))",
                };
                format!(
                    "Table.Pivot({prev}, {}, {}, {}, {f})",
                    m_list(values),
                    m_string(column),
                    m_string(values_column)
                )
            }
            Step::FillDown { columns } => format!("Table.FillDown({prev}, {})", m_list(columns)),
            Step::AddIndex { name, start, step } => {
                format!(
                    "Table.AddIndexColumn({prev}, {}, {start}, {step}, Int64.Type)",
                    m_string(name)
                )
            }
            Step::ExtractText {
                column,
                extract,
                new_column,
            } => {
                let f = match extract {
                    Extract::Length => "Text.Length".to_string(),
                    Extract::First { count } => format!("each Text.Start(_, {count})"),
                    Extract::Last { count } => format!("each Text.End(_, {count})"),
                    Extract::Range { start, count } => {
                        format!("each Text.Middle(_, {start}, {count})")
                    }
                    Extract::BeforeDelimiter { delimiter } => {
                        format!("each Text.BeforeDelimiter(_, {})", m_string(delimiter))
                    }
                    Extract::AfterDelimiter { delimiter } => {
                        format!("each Text.AfterDelimiter(_, {})", m_string(delimiter))
                    }
                };
                match new_column {
                    Some(n) => {
                        let body = f
                            .strip_prefix("each ")
                            .map(|b| b.replace('_', &format!("[{column}]")))
                            .unwrap_or_else(|| format!("{f}([{column}])"));
                        format!("Table.AddColumn({prev}, {}, each {body})", m_string(n))
                    }
                    None => format!(
                        "Table.TransformColumns({prev}, {{{{{}, {f}, type text}}}})",
                        m_string(column)
                    ),
                }
            }
            Step::FormatText { columns, format } => {
                let f = match format {
                    TextOp::Lower => "Text.Lower",
                    TextOp::Upper => "Text.Upper",
                    TextOp::Trim => "Text.Trim",
                    TextOp::Clean => "Text.Clean",
                    TextOp::Capitalize => "Text.Proper",
                };
                format!(
                    "Table.TransformColumns({prev}, {{{}}})",
                    columns
                        .iter()
                        .map(|c| format!("{{{}, {f}, type text}}", m_string(c)))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
            Step::SortRows { columns } => format!(
                "Table.Sort({prev}, {{{}}})",
                columns
                    .iter()
                    .map(|(c, d)| format!(
                        "{{{}, {}}}",
                        m_string(c),
                        if *d {
                            "Order.Descending"
                        } else {
                            "Order.Ascending"
                        }
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Step::MergeQueries {
                query,
                left,
                right,
                kind,
                columns,
                prefix,
            } => {
                let other = name_of(query);
                let k = match kind {
                    JoinKind::LeftOuter => "JoinKind.LeftOuter",
                    JoinKind::RightOuter => "JoinKind.RightOuter",
                    JoinKind::FullOuter => "JoinKind.FullOuter",
                    JoinKind::Inner => "JoinKind.Inner",
                    JoinKind::LeftAnti => "JoinKind.LeftAnti",
                };
                let nested = format!(
                    "Table.NestedJoin({prev}, {}, {other}, {}, \"__merged\", {k})",
                    m_list(left),
                    m_list(right)
                );
                if *kind == JoinKind::LeftAnti {
                    format!("Table.RemoveColumns({nested}, {{\"__merged\"}})")
                } else {
                    let new_names: Vec<String> = columns
                        .iter()
                        .map(|c| match prefix {
                            Some(p) if !p.is_empty() => format!("{p}.{c}"),
                            _ => c.clone(),
                        })
                        .collect();
                    format!(
                        "Table.ExpandTableColumn({nested}, \"__merged\", {}, {})",
                        m_list(columns),
                        m_list(&new_names)
                    )
                }
            }
            Step::AppendQueries { queries: others } => format!(
                "Table.Combine({{{prev}, {}}})",
                others
                    .iter()
                    .map(|o| name_of(o))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Step::ExpandJsonColumns { .. } | Step::ExpandJsonRows { .. } => {
                json_step_m(s, &prev).unwrap_or_default()
            }
        };
        let mut name = names[i + 1].clone();
        let mut k = 2;
        while steps.iter().any(|(x, _)| *x == name) {
            name = format!("{} {k}", names[i + 1]);
            k += 1;
        }
        steps.push((name, e));
    }
    steps
}

/// The M of a JSON step applied to the step `prev` (an M identifier), for any other step
/// `None`.
///
/// charted keeps JSON as text between steps, so each step parses the column itself
/// (`Json.Document`), expands it (`Table.ExpandRecordColumn`, `Table.ExpandListColumn`)
/// and writes what is still nested back as JSON text (`Json.FromValue`). A chain of
/// these steps is then valid M whatever the order, and Power BI loads the same text
/// charted does. A value that is already a record or list (a JSON file's nested values)
/// is used as it is. Types are set with the invariant "en-US" culture, as JSON writes
/// numbers and dates one way.
pub fn json_step_m(step: &Step, prev: &str) -> Option<String> {
    // Anything that isn't text (a number, true/false, a nested value) as its JSON text.
    const TO_TEXT: &str =
        "each if _ is null or _ is text then _ else Text.FromBinary(Json.FromValue(_))";
    let parsed = |kind: &str, then: &str| {
        format!(
            "each let v = if _ is text then (try Json.Document(_) otherwise null) else _ in if v is {kind} then {then} else null"
        )
    };
    let body = |steps: Vec<(&str, String)>| {
        let mut out = String::from("let\n");
        let n = steps.len();
        for (i, (name, e)) in steps.iter().enumerate() {
            let comma = if i + 1 < n { "," } else { "" };
            out.push_str(&format!("        {name} = {e}{comma}\n"));
        }
        out.push_str(&format!("    in\n        {}", steps[n - 1].0));
        out
    };
    match step {
        Step::ExpandJsonColumns {
            column,
            fields,
            keep,
        } => {
            let keys: Vec<String> = fields.iter().map(|f| f.key.clone()).collect();
            let names: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
            let mut steps = vec![("ToText", TO_TEXT.to_string())];
            // Kept: a copy is expanded, which also puts the new columns last.
            let (table, parse) = if *keep {
                steps.push((
                    "Copied",
                    format!(
                        "Table.DuplicateColumn({prev}, {}, \"__json\")",
                        m_string(column)
                    ),
                ));
                ("Copied", "__json")
            } else {
                (prev, column.as_str())
            };
            steps.push((
                "Parsed",
                format!(
                    "Table.TransformColumns({table}, {{{{{}, {}}}}})",
                    m_string(parse),
                    parsed("record", "v")
                ),
            ));
            steps.push((
                "Expanded",
                format!(
                    "Table.ExpandRecordColumn(Parsed, {}, {}, {})",
                    m_string(parse),
                    m_list(&keys),
                    m_list(&names)
                ),
            ));
            steps.push((
                "AsText",
                format!(
                    "Table.TransformColumns(Expanded, {{{}}})",
                    names
                        .iter()
                        .map(|n| format!("{{{}, ToText}}", m_string(n)))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
            steps.push((
                "Typed",
                format!(
                    "Table.TransformColumnTypes(AsText, {{{}}}, \"en-US\")",
                    fields
                        .iter()
                        .map(|f| format!(
                            "{{{}, {}}}",
                            m_string(&f.name),
                            m_type(match f.data_type {
                                DataType::Unknown | DataType::Binary => DataType::String,
                                t => t,
                            })
                        ))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
            // Power Query expands in place; charted puts the new columns last.
            if !*keep {
                steps.push((
                    "Ordered",
                    format!(
                        "Table.ReorderColumns(Typed, List.RemoveItems(Table.ColumnNames({prev}), {}) & {})",
                        m_list(std::slice::from_ref(column)),
                        m_list(&names)
                    ),
                ));
            }
            Some(body(steps))
        }
        Step::ExpandJsonRows { column } => Some(body(vec![
            ("ToText", TO_TEXT.to_string()),
            (
                "Parsed",
                format!(
                    "Table.TransformColumns({prev}, {{{{{}, {}}}}})",
                    m_string(column),
                    parsed("list and not List.IsEmpty(v)", "List.Transform(v, ToText)")
                ),
            ),
            (
                "Expanded",
                format!("Table.ExpandListColumn(Parsed, {})", m_string(column)),
            ),
            (
                "Typed",
                format!(
                    "Table.TransformColumnTypes(Expanded, {{{{{}, type text}}}})",
                    m_string(column)
                ),
            ),
        ])),
        _ => None,
    }
}

/// A typed-in table as Power BI's Enter data writes it: the rows as JSON, compressed
/// (raw deflate) and in base64, with every column text (a type change follows).
pub fn table_m(columns: &[(String, DataType)], rows: &[Vec<Option<String>>]) -> String {
    use base64::Engine;
    let rows: Vec<Vec<Option<&str>>> = rows
        .iter()
        .map(|r| {
            (0..columns.len())
                .map(|i| r.get(i).and_then(|v| v.as_deref()))
                .collect()
        })
        .collect();
    let json = serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into());
    let packed = miniz_oxide::deflate::compress_to_vec(json.as_bytes(), 9);
    let text = base64::engine::general_purpose::STANDARD.encode(packed);
    format!(
        "Table.FromRows(Json.Document(Binary.Decompress(Binary.FromText({}, BinaryEncoding.Base64), Compression.Deflate)), let _t = ((type nullable text) meta [Serialized.Text = true]) in type table [{}])",
        m_string(&text),
        columns
            .iter()
            .map(|(c, _)| format!("{} = _t", m_ident(c)))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// The rows of an Enter data table from its base64 text (see `table_m`).
pub fn table_rows_from_m(text: &str) -> Result<Vec<Vec<Option<String>>>, String> {
    use base64::Engine;
    let packed = base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .map_err(|e| format!("its data isn't base64 ({e})"))?;
    let json = miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, 256 << 20)
        .map_err(|e| format!("its data doesn't decompress ({e:?})"))?;
    let rows: Vec<Vec<serde_json::Value>> =
        serde_json::from_slice(&json).map_err(|e| format!("its data isn't rows ({e})"))?;
    Ok(rows
        .into_iter()
        .map(|r| {
            r.into_iter()
                .map(|v| match v {
                    serde_json::Value::Null => None,
                    serde_json::Value::String(s) => Some(s),
                    v => Some(v.to_string()),
                })
                .collect()
        })
        .collect())
}

/// The query as an M `let … in` expression. M that charted only keeps is given as it is.
pub fn to_m(q: &Query, queries: &[Query]) -> String {
    if let Source::PowerQuery { m, partitions, .. } = &q.source {
        if !partitions.is_empty() {
            return partitions
                .iter()
                .map(|p| {
                    let body = if p.m.is_empty() { &p.properties } else { &p.m };
                    format!("// Partition {} ({})\n{body}", m_string(&p.name), p.kind)
                })
                .collect::<Vec<_>>()
                .join("\n\n");
        }
        if q.steps.is_empty() {
            return m.clone();
        }
    }
    m_document(&m_steps(q, queries))
}

pub fn m_document(steps: &[(String, String)]) -> String {
    let mut out = String::from("let\n");
    for (i, (n, e)) in steps.iter().enumerate() {
        let comma = if i + 1 < steps.len() { "," } else { "" };
        out.push_str(&format!("    {} = {e}{comma}\n", m_ident(n)));
    }
    out.push_str(&format!(
        "in\n    {}",
        m_ident(&steps.last().map(|s| s.0.clone()).unwrap_or_default())
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_paths_on_every_platform() {
        for p in [
            "/data/a.csv",
            "C:\\data\\a.csv",
            "c:/data/a.csv",
            "\\\\server\\share\\a.csv",
        ] {
            assert!(is_absolute_path(p), "{p}");
            assert_eq!(resolve_path("/project", p), p);
        }
        for p in ["data/a.csv", "data\\a.csv", "C:", "a.csv"] {
            assert!(!is_absolute_path(p), "{p}");
        }
        assert_eq!(
            resolve_path("/project/", "data/a.csv"),
            "/project/data/a.csv"
        );
    }

    /// A snapshot is a file of the project, whatever system reads the project.
    #[test]
    fn snapshots_are_paths_in_the_project() {
        for p in [
            "data/a.parquet",
            "x.parquet",
            "data\\a.parquet",
            "data/..a",
            "data/Smør_2.parquet",
        ] {
            assert!(is_project_path(p), "{p}");
        }
        for p in [
            "",
            "/etc/x",
            "\\x",
            "../x",
            "data/../../x",
            "data\\..\\..\\x",
            "..",
            "a/..",
            "data/.. /x",
            "data/.../x",
            "./x",
            "C:\\x",
            "C:x",
            "c:/x",
            "\\\\server\\share\\x",
            "//server/share/x",
            "\\\\?\\C:\\x",
            "https://example.com/x",
            "s3://b/x",
            "file:x",
            "x.parquet:stream",
            "data/*.parquet",
            "data/a?.parquet",
            "data/[a].parquet",
            "a\0b",
            "a\nb",
            "a//b",
            "a/",
        ] {
            assert!(!is_project_path(p), "{p}");
            let q = Query {
                id: "q".into(),
                name: "Q".into(),
                table: "q".into(),
                source: Source::PowerQuery {
                    m: "x".into(),
                    snapshot: Some(p.into()),
                    columns: vec![("A".into(), DataType::Int64)],
                    partitions: vec![],
                },
                steps: vec![],
                step_names: Default::default(),
                no_load: false,
                power_bi: None,
            };
            let ctx = Ctx {
                project_dir: "/p",
                queries: std::slice::from_ref(&q),
                sheets: &Default::default(),
            };
            let e = to_sql(&q, &ctx).unwrap_err().to_string();
            assert!(e.contains("isn't a file in the project"), "{p}: {e}");
        }
    }

    #[test]
    fn network_and_device_paths_by_their_text() {
        for p in [
            r"\\server\share\a.csv",
            "//server/share/a.csv",
            r"\/server\share\a.csv",
            r"/\server/share/a.csv",
            r"\\?\UNC\server\share\a.csv",
            "//?/UNC/server/share/a.csv",
            r"\\?\C:\data\a.csv",
            r"\\.\pipe\x",
            "//./PhysicalDrive0",
            r"\??\UNC\server\share\a.csv",
            "/net/server/a.csv",
        ] {
            assert!(is_network_path(p), "{p}");
        }
        for p in [
            "",
            "/",
            "/data/a.csv",
            r"\data\a.csv",
            r"C:\data\\a.csv",
            "C:/data/a.csv",
            "data//a.csv",
            "/network/a.csv",
            "https://example.com/a.csv",
        ] {
            assert!(!is_network_path(p), "{p}");
        }
    }

    fn q(steps: Vec<Step>) -> Query {
        Query {
            id: "q1".into(),
            name: "Stores".into(),
            table: "store".into(),
            source: Source::Csv {
                path: "data/it's.csv".into(),
                delimiter: Some(";".into()),
                header: true,
                encoding: None,
                decimal: None,
            },
            steps,
            step_names: Default::default(),
            no_load: false,
            power_bi: None,
        }
    }

    fn ctx<'a>(queries: &'a [Query], sheets: &'a BTreeMap<String, String>) -> Ctx<'a> {
        Ctx {
            project_dir: "/home/me/Sales",
            queries,
            sheets,
        }
    }

    #[test]
    fn compiles_sources_and_steps() {
        let query = q(vec![
            Step::RemoveColumns {
                columns: vec!["junk".into()],
            },
            Step::RenameColumns {
                renames: vec![("City Name".into(), "City".into())],
            },
        ]);
        let sheets = BTreeMap::new();
        insta::assert_snapshot!(to_sql(&query, &ctx(&[], &sheets)).unwrap(), @r#"
        WITH s0 AS (SELECT * FROM read_csv('/home/me/Sales/data/it''s.csv', header = true, delim = ';')),
        s1 AS (SELECT * EXCLUDE ("junk") FROM s0),
        s2 AS (SELECT * RENAME ("City Name" AS "City") FROM s1)
        SELECT * FROM s2
        "#);
        let p = Query {
            steps: vec![],
            source: Source::Parquet {
                path: "/abs/sales.parquet".into(),
            },
            ..query.clone()
        };
        assert_eq!(
            to_sql(&p, &ctx(&[], &sheets)).unwrap(),
            "SELECT * FROM read_parquet('/abs/sales.parquet')"
        );
        assert_eq!(
            to_sql_upto(&query, 1, &ctx(&[], &sheets))
                .unwrap()
                .lines()
                .count(),
            3
        );
    }

    #[test]
    fn merges_and_appends_inline_other_queries_and_catch_loops() {
        let store = Query {
            id: "store".into(),
            name: "Store".into(),
            ..q(vec![])
        };
        let mut raw = q(vec![Step::MergeQueries {
            query: "store".into(),
            left: vec!["Code".into()],
            right: vec!["StoreCode".into()],
            kind: JoinKind::LeftOuter,
            columns: vec!["Region".into()],
            prefix: Some("Store".into()),
        }]);
        raw.id = "raw".into();
        let all = vec![store.clone(), raw.clone()];
        let sheets = BTreeMap::new();
        let sql = to_sql(&raw, &ctx(&all, &sheets)).unwrap();
        assert!(
            sql.contains(r#"LEFT JOIN (SELECT * FROM read_csv"#),
            "{sql}"
        );
        assert!(sql.contains(r#"b."Region" AS "Store.Region""#), "{sql}");
        let m = to_m(&raw, &all);
        assert!(
            m.contains(
                "Table.NestedJoin(#\"Promoted Headers\", {\"Code\"}, Store, {\"StoreCode\"}"
            ),
            "{m}"
        );
        // A loop is an error, not a stack overflow.
        let looped = Query {
            steps: vec![Step::AppendQueries {
                queries: vec!["raw".into()],
            }],
            ..store
        };
        let all = vec![looped, raw.clone()];
        assert!(matches!(
            to_sql(&raw, &ctx(&all, &sheets)),
            Err(StepError::Cycle(_))
        ));
    }

    #[test]
    fn references_start_from_another_query() {
        let store = Query {
            id: "store".into(),
            name: "RAW Store".into(),
            ..q(vec![])
        };
        let mut copy = q(vec![Step::RemoveColumns {
            columns: vec!["junk".into()],
        }]);
        copy.id = "copy".into();
        copy.source = Source::Reference {
            query: "store".into(),
        };
        let all = vec![store.clone(), copy.clone()];
        let sheets = BTreeMap::new();
        insta::assert_snapshot!(to_sql(&copy, &ctx(&all, &sheets)).unwrap(), @r#"
        WITH s0 AS (SELECT * FROM read_csv('/home/me/Sales/data/it''s.csv', header = true, delim = ';')),
        s1 AS (SELECT * EXCLUDE ("junk") FROM s0)
        SELECT * FROM s1
        "#);
        assert_eq!(copy.references(), ["store"]);
        let m = to_m(&copy, &all);
        assert!(m.starts_with("let\n    Source = #\"RAW Store\",\n"), "{m}");
        assert!(m.contains("Table.RemoveColumns(Source, {\"junk\"})"), "{m}");
        // Referring to itself through another query is a loop.
        let looped = Query {
            source: Source::Reference {
                query: "copy".into(),
            },
            ..store
        };
        let all = vec![looped, copy.clone()];
        assert!(matches!(
            to_sql(&copy, &ctx(&all, &sheets)),
            Err(StepError::Cycle(_))
        ));
        assert!(matches!(
            to_sql(&copy, &ctx(&[], &sheets)),
            Err(StepError::UnknownQuery(_))
        ));
    }

    #[test]
    fn entered_tables_compile_to_values_and_power_bi_m() {
        let mut t = q(vec![]);
        t.source = Source::Table {
            columns: vec![
                ("Region".into(), DataType::String),
                ("Target".into(), DataType::Int64),
                ("Since".into(), DataType::Date),
            ],
            rows: vec![
                vec![
                    Some("North".into()),
                    Some("10".into()),
                    Some("2024-01-31".into()),
                ],
                vec![Some("It's".into()), None],
            ],
        };
        let sheets = BTreeMap::new();
        insta::assert_snapshot!(to_sql(&t, &ctx(&[], &sheets)).unwrap(), @r#"SELECT c0 AS "Region", CASE WHEN TRY_CAST(c1 AS DOUBLE) = round(TRY_CAST(c1 AS DOUBLE)) THEN TRY_CAST(TRY_CAST(c1 AS DOUBLE) AS BIGINT) END AS "Target", TRY_CAST(c2 AS DATE) AS "Since" FROM (VALUES (CAST('North' AS VARCHAR), CAST('10' AS VARCHAR), CAST('2024-01-31' AS VARCHAR)), (CAST('It''s' AS VARCHAR), CAST(NULL AS VARCHAR), CAST(NULL AS VARCHAR))) AS t(c0, c1, c2)"#);
        let m = to_m(&t, &[]);
        assert!(
            m.contains(
                "Source = Table.FromRows(Json.Document(Binary.Decompress(Binary.FromText(\""
            ),
            "{m}"
        );
        assert!(
            m.contains("in type table [Region = _t, Target = _t, Since = _t]),\n"),
            "{m}"
        );
        assert!(m.contains("#\"Changed Type\" = Table.TransformColumnTypes(Source, {{\"Region\", type text}, {\"Target\", Int64.Type}, {\"Since\", type date}})"), "{m}");
        let b64 = m
            .split("Binary.FromText(\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        let Source::Table { rows, .. } = &t.source else {
            unreachable!()
        };
        let mut padded = rows.clone();
        padded[1].push(None);
        assert_eq!(table_rows_from_m(b64).unwrap(), padded);
        // As zlib (and Power BI) writes [["a","1"],["b","2"]].
        assert_eq!(
            table_rows_from_m("i45WSlTSUTJUitWJVkoCsoyUYmMB").unwrap(),
            vec![
                vec![Some("a".into()), Some("1".into())],
                vec![Some("b".into()), Some("2".into())]
            ]
        );
        let empty = Source::Table {
            columns: vec![("A".into(), DataType::Double)],
            rows: vec![],
        };
        assert!(
            source_sql(&empty, &ctx(&[], &sheets))
                .unwrap()
                .ends_with("WHERE false")
        );
    }

    #[test]
    fn step_names_follow_power_query() {
        let mut query = q(vec![
            Step::ChangeTypes {
                columns: vec![("A".into(), DataType::Int64)],
            },
            Step::ChangeTypes {
                columns: vec![("B".into(), DataType::Date)],
            },
            Step::RemoveBlankRows,
        ]);
        query.step_names.insert(2, "Drop empties".into());
        assert_eq!(
            query.step_display_names(),
            ["Source", "Changed Type", "Changed Type 2", "Drop empties"]
        );
        let m = to_m(&query, &[]);
        assert!(m.contains("#\"Changed Type 2\" = Table.TransformColumnTypes(#\"Changed Type\", {{\"B\", type date}})"), "{m}");
        assert!(m.ends_with("in\n    #\"Drop empties\""), "{m}");
    }
}
