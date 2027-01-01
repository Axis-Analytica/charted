//! The request/response API. The desktop shell, the command line and the development
//! WebSocket server all handle requests here, so they can never drift apart.

use charted_compiler::steps::Query;
use charted_compiler::visual::{QueryFilter, VisualQuery};
use charted_engine::Database;
use charted_model::{Change, Id, Projection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use ts_rs::TS;

use crate::dataview::{View, ViewSpec};
use crate::projectsdir::ProjectsFolder;
use crate::recent::{self, RecentProject};
use crate::session::{CoreError, ProjectSnapshot, Session};
use crate::turn::Turn;
use crate::visualq;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum Request {
    /// Current state: the open project (if any) and recent projects.
    State,
    OpenProject {
        path: String,
    },
    /// Creates an empty project called `name` (one blank page, no data yet) in a new
    /// folder under `dir` (the folder for new projects by default), and opens it.
    NewProject {
        name: String,
        dir: Option<String>,
    },
    /// Creates an empty project for a file the user starts from (Get data with no
    /// project open) and opens it: called `name` in the default folder, or "name 2",
    /// "name 3"… when that folder is taken.
    StartProject {
        name: String,
    },
    /// Creates a project from a schema (see [`crate::madeup`]), its tables filled with
    /// made-up rows, in a new folder under `dir` (the folder for new projects by default), and opens
    /// it.
    StartFromSchema {
        name: String,
        dir: Option<String>,
        schema: charted_schema::Schema,
        /// A report of the sample gallery whose measures and page go on these tables
        /// (`gallery::template`).
        #[serde(default)]
        #[ts(optional = nullable)]
        template: Option<String>,
    },
    /// Opens the sample project, generating it first if needed. Without `dir` it lives
    /// in the folder for new projects.
    OpenSample {
        dir: Option<String>,
    },
    /// Opens a report of the sample gallery (`gallery::SAMPLES`), made first if it isn't
    /// there yet.
    OpenFromGallery {
        sample: String,
        /// Where to put it; the default projects folder when absent.
        #[ts(optional = nullable)]
        dir: Option<String>,
    },
    CloseProject,
    /// Closes the project without its unsaved changes (no recovery is offered later).
    DiscardAndClose,
    Commit {
        label: String,
        changes: Vec<Change>,
    },
    Undo,
    Redo,
    /// Undoes an agent request's entries, when they are still the latest.
    UndoGroup {
        group: String,
    },
    /// Lays charted out differently (the active profile's layout); undoable on its own.
    SetLayout {
        layout: crate::workspace::Layout,
    },
    /// Moves a report pane to `place`, or beside another pane (`near`, which then says the
    /// place); a layout change.
    MovePane {
        pane: String,
        place: crate::workspace::Place,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        near: Option<crate::workspace::Near>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        float: Option<crate::workspace::FloatRect>,
    },
    /// Opens a pane where it was last, or brings its tab to the front.
    ShowPane {
        pane: String,
    },
    UndoLayout,
    RedoLayout,
    /// Keeps the folder new projects go in (per user); none goes back to the usual one
    /// (`crate::projectsdir`). Projects already made stay where they are.
    SetProjectsDir {
        dir: Option<String>,
    },
    /// Changes the app theme (per user, not the project): "system", "omarchy" or a named
    /// theme (`crate::apptheme::NAMED`); none puts the desktop's default back.
    SetAppTheme {
        #[serde(default)]
        theme: Option<String>,
    },
    /// How large charted draws itself, in percent (per user and computer): the nearest of
    /// `crate::interfacesize::SIZES`.
    SetInterfaceSize {
        percent: u16,
    },
    SwitchProfile {
        profile: String,
    },
    /// A new profile, a copy of `from` (else the active one), made active.
    AddProfile {
        name: String,
        #[serde(default)]
        from: Option<String>,
    },
    RenameProfile {
        profile: String,
        name: String,
    },
    DeleteProfile {
        profile: String,
    },
    /// Puts a built-in profile back as it ships.
    ResetProfile {
        profile: String,
    },
    /// Saves a profile to a `.charted-workspace` file, to share or keep.
    ExportProfile {
        profile: String,
        path: String,
    },
    /// Adds the profile in a `.charted-workspace` file and switches to it.
    ImportProfile {
        path: String,
    },
    /// Copies a font file (TTF, OTF or WOFF2) into the user's font library.
    AddFont {
        path: String,
    },
    /// Takes a font file out of the library (a project's own copy stays).
    RemoveFont {
        file: String,
    },
    /// The commands the UI can hide, and how often each was used (for the agent).
    SetCommands {
        commands: Vec<crate::workspace::CommandInfo>,
    },
    Save,
    RestoreRecovery,
    DiscardRecovery,
    ForgetRecent {
        path: String,
    },
    /// Writes a Power BI project (PBIP with TMDL) into a folder.
    ExportPbip {
        dir: String,
        #[serde(default)]
        #[ts(optional)]
        options: Option<crate::interop::PbipOptions>,
    },
    /// Writes the model as an Apache Ossie document.
    ExportOssie {
        path: String,
    },
    /// Replaces the model with an Ossie document's (one undoable step).
    ImportOssie {
        path: String,
    },
    /// Imports a Power BI project (.pbip, or a model.bim) as a new project in a new
    /// folder under `dir` (the folder for new projects by default), and opens it with its
    /// import report.
    ImportPowerBi {
        path: String,
        dir: Option<String>,
    },
    /// Hides the import report.
    DismissImportReport,
    /// Marks the last crash as seen.
    DismissCrash,
    /// Writes the project as a .chartedz bundle (saved first if needed).
    SaveBundle {
        path: String,
    },
    /// Replaces the project's queries with the query editor's (Close & Apply): loads
    /// what changed and brings the model's tables in line. Clears undo.
    ApplyQueries {
        queries: Vec<Query>,
        /// The project's queries when the changes were begun. What the project got since
        /// is kept, and a query changed on both sides is refused (see `reconcile`).
        /// Without it `queries` are all there is to be.
        #[serde(default)]
        #[ts(optional = nullable)]
        base: Option<Vec<Query>>,
    },
    /// Loads every query again from its sources. Clears undo.
    Refresh,
    /// The date table wizard (see `Session::create_date_table`). Clears undo.
    CreateDateTable {
        name: String,
        /// ISO dates (YYYY-MM-DD).
        start: String,
        end: String,
        /// The month the fiscal year starts in (1: calendar years).
        fiscal_start: u32,
        /// Date columns to relate to it: (table id, column id).
        relate: Vec<(Id, Id)>,
    },
    /// Records the user's agreement to download a DuckDB extension (and downloads it).
    AllowExtension {
        name: String,
    },
    /// Stores a PostgreSQL password in the desktop keyring.
    SetPassword {
        host: String,
        port: u16,
        database: String,
        user: String,
        password: String,
    },
    /// Sets the report theme from a Power BI theme file (one undoable step).
    ImportTheme {
        path: String,
    },
    /// Writes a theme as a Power BI theme file (the theme editor's export).
    ExportTheme {
        path: String,
        theme: charted_model::ReportTheme,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AppState {
    pub project: Option<ProjectSnapshot>,
    pub recent: Vec<RecentProject>,
    pub version: String,
    /// Where new projects go unless another folder is named.
    pub projects_folder: ProjectsFolder,
    /// charted crashed last time (until dismissed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crash: Option<crate::crash::CrashInfo>,
    /// Counts the changes made; a state pushed by the agent and a reply to the UI's own
    /// request can arrive in either order, and the UI keeps the newer.
    #[ts(type = "number")]
    pub revision: u64,
    /// How charted is laid out: the user's profiles and the active one.
    pub workspace: crate::workspace::Workspace,
    pub layout_undo: bool,
    pub layout_redo: bool,
    /// The app theme the user chose ("system", "omarchy" or a named theme); none means
    /// the desktop's default (Omarchy's theme there, "system" elsewhere).
    #[serde(default)]
    pub app_theme: Option<String>,
    /// How large charted draws itself, in percent.
    pub interface_size: u16,
    /// Fonts the user added, and the open project's own.
    pub fonts: Vec<crate::fonts::FontFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ApiError {
    pub code: String,
    pub message: String,
    /// What the error is about, when the UI can offer a fix (see `CoreError::detail`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl From<CoreError> for ApiError {
    fn from(e: CoreError) -> Self {
        Self {
            code: e.code().into(),
            detail: e.detail(),
            message: e.to_string(),
        }
    }
}

/// Requests that read data, kept apart from `Request` so large results skip JSON and
/// slow queries never hold up model edits. `Rows` answers with Arrow IPC; the others
/// answer with JSON bytes (`ViewCount`, `DistinctValues`, `ColumnStats`,
/// `FindResult | null`).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum DataRequest {
    Rows {
        view: ViewSpec,
        /// Only these columns (all when omitted).
        #[serde(default)]
        columns: Option<Vec<Id>>,
        #[ts(type = "number")]
        offset: u64,
        limit: u32,
    },
    Count {
        view: ViewSpec,
        #[serde(default)]
        column: Option<Id>,
    },
    Distinct {
        view: ViewSpec,
        column: Id,
        #[serde(default)]
        search: Option<String>,
        limit: u32,
    },
    Stats {
        view: ViewSpec,
        column: Id,
    },
    Find {
        view: ViewSpec,
        text: String,
        #[serde(default)]
        columns: Option<Vec<Id>>,
        /// Search after this row (before it when `backwards`); from the start if omitted.
        #[serde(default)]
        #[ts(type = "number | null")]
        after: Option<u64>,
        #[serde(default)]
        backwards: bool,
    },
    /// A visual query's data (Arrow): groups `g0…` then values `v0…`.
    Visual {
        query: VisualQuery,
    },
    /// A report visual's data (Arrow); see `visualq::report_visual_sql` for its
    /// columns. `totals` drops the grouping (a table's total row); `filters` are added
    /// and `highlight` computes highlighted values (a selection in another visual). A
    /// new request with the same `tag` cancels one still running.
    ReportVisual {
        visual: Id,
        #[serde(default)]
        totals: bool,
        #[serde(default)]
        filters: Vec<QueryFilter>,
        #[serde(default)]
        highlight: Vec<QueryFilter>,
        #[serde(default)]
        tag: Option<String>,
        /// A slicer's search text.
        #[serde(default)]
        #[ts(optional)]
        search: Option<String>,
        /// The roles the report is viewed as: only the rows they see count.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        roles: Vec<Id>,
    },
    /// Writes every row of a report visual to a file (JSON `ExportedFile`), filtered as it
    /// is drawn: `filters` and `highlight` as for `ReportVisual`. `Cancel` with its `tag`
    /// stops it, and then or after an error no file is left. See `charted_engine::export`
    /// for what each format does.
    ExportVisual {
        visual: Id,
        path: String,
        format: ExportFormat,
        /// CSV: put an apostrophe before text that a spreadsheet would run as a formula.
        guard: bool,
        #[serde(default)]
        filters: Vec<QueryFilter>,
        #[serde(default)]
        highlight: Vec<QueryFilter>,
        /// The roles the report is viewed as: the file has only the rows they see.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        roles: Vec<Id>,
        /// Its own. Closing the project stops it too.
        tag: String,
    },
    /// *Show SQL*: the SQL behind a measure, its value and that of each of its variables,
    /// in the filter context of a visual or of one point of it (JSON `Explained`).
    Explain {
        #[serde(flatten)]
        what: crate::explain::ExplainRequest,
        tag: String,
    },
    /// Which cloud service uploads what is in a folder, if one does
    /// (`crate::synced::Synced`). No project has to be open.
    FolderSync {
        path: String,
    },
    /// Reads tables, columns and relationships from pasted text, which is never run
    /// (`charted_schema::SchemaRead`). No project has to be open.
    ReadSchema {
        text: String,
    },
    /// Checks a schema after a correction (`crate::madeup::SchemaCheck`).
    CheckSchema {
        schema: charted_schema::Schema,
    },
    /// The tables of a gallery sample as `CREATE TABLE` statements (a JSON string), to
    /// start from as a template. No project has to be open.
    TemplateSchema {
        sample: String,
    },
    /// What a gallery sample would keep on a schema (`crate::gallery::template::TemplateFit`).
    CheckTemplate {
        sample: String,
        schema: charted_schema::Schema,
    },
    /// Stops the tagged queries nobody is waiting for any more (the visuals of a page the
    /// user left): running ones are interrupted, and ones not started yet don't start.
    /// They answer with the error code "cancelled".
    Cancel {
        tags: Vec<String>,
    },
    /// Values of a column for a filter card, under the other filters (JSON
    /// `DistinctValues`, counts are zero).
    FieldValues {
        field: Projection,
        #[serde(default)]
        filters: Vec<QueryFilter>,
        #[serde(default)]
        search: Option<String>,
        limit: u32,
        /// The roles the report is viewed as.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        roles: Vec<Id>,
    },
    /// Checks a role's filter on `table` (JSON `DaxCheck`, without SQL).
    CheckRoleFilter {
        table: Id,
        expression: String,
    },
    /// Checks a measure expression (JSON `DaxCheck`). `measure` is the measure being
    /// edited, if it exists.
    CheckDax {
        expression: String,
        #[serde(default)]
        measure: Option<Id>,
    },
    /// What importing an Ossie document would change (JSON `ModelDiff`).
    OssieDiff {
        path: String,
    },
    /// What Power BI will show differently, leave out or refuse once the project is
    /// exported (a list of `ExportNote`). `themed`: the app's theme goes along for a
    /// report that has none.
    ExportCheck {
        themed: bool,
    },
    /// What a Power BI template of the project would hold and ask (JSON `TemplateCheck`).
    TemplateCheck {
        tag: String,
    },
    /// Writes the project as a Power BI template (`.pbit`), and answers with what it holds
    /// (a list of `TemplateTable`). `Cancel` with its tag stops it; so does closing the
    /// project.
    ExportTemplate {
        path: String,
        options: crate::pbit::PbitOptions,
        tag: String,
    },
    /// The bytes of an image file to place on a report page (PNG, JPEG, GIF, WebP or
    /// SVG, at most 5 MB).
    ReadImage {
        path: String,
    },
    /// The bytes of a font in the library or the project (`AppState.fonts`).
    ReadFont {
        file: String,
    },
    /// The query editor's preview of a query at a step (Arrow, at most `limit` rows).
    /// `queries` is the editor's draft set (merges and appends read them).
    QueryPreview {
        query: Query,
        #[serde(default)]
        queries: Vec<Query>,
        upto: usize,
        limit: u32,
    },
    /// Columns, SQL and M of a query at a step (JSON `QueryInfo`).
    QueryInfo {
        query: Query,
        #[serde(default)]
        queries: Vec<Query>,
        upto: usize,
    },
    /// Column quality and distribution at a step (JSON `QueryProfile`): the first 1,000
    /// rows, or all of them with `full`.
    QueryProfile {
        query: Query,
        #[serde(default)]
        queries: Vec<Query>,
        upto: usize,
        #[serde(default)]
        full: bool,
    },
    /// A lookup made while adding a step (JSON; see `Analysis`).
    QueryAnalyze {
        query: Query,
        #[serde(default)]
        queries: Vec<Query>,
        upto: usize,
        analysis: crate::queryedit::Analysis,
    },
    /// The sheets of an Excel workbook (JSON list of names).
    ExcelSheets {
        path: String,
    },
    /// Connects to a PostgreSQL database with the password in the keyring and lists what
    /// can be read there (JSON `PostgresTable[]`).
    PostgresTables {
        host: String,
        port: u16,
        database: String,
        user: String,
    },
    /// A text file's encoding and decimal separator, as far as its start shows (JSON
    /// `{ encoding, decimal }`, null for UTF-8 and a decimal point).
    DetectCsv {
        path: String,
    },
    /// Each file source compared with when it was loaded (JSON `SourceStatus[]`).
    SourceStatus,
    /// Key counts and a suggested cardinality for a prospective relationship (JSON
    /// `RelationshipCheck`).
    CheckRelationship {
        from_table: Id,
        from_column: Id,
        to_table: Id,
        to_column: Id,
    },
    /// Part of a file dropped on the window. On macOS and Windows a dropped file reaches
    /// the page as bytes without its path, so the page sends them here and the project
    /// keeps a copy in its `data` folder. Parts come in order; the last one answers with
    /// the copy's project-relative path (JSON `{ path }`, null before that). See
    /// `sources::put_file` for what is accepted.
    ///
    /// A `.pbix` or `.pbit` needs no open project: it goes to charted's own folder, the
    /// answer is its whole path, and importing it deletes the copy.
    PutFile {
        /// The file's own name, e.g. "orders.csv".
        name: String,
        /// One id per dropped file, chosen by the page.
        upload: String,
        /// Where this part starts in the file.
        #[ts(type = "number")]
        offset: u64,
        /// This part's bytes, in base64.
        data: String,
        last: bool,
    },
    /// Get data was cancelled, or moved on to another source, before anything was
    /// loaded from a dropped file: removes the copy that upload left in the `data`
    /// folder. Answers JSON `{ removed }`. Only the upload's id is given, never a file
    /// name; see `sources::discard_file` for what is kept.
    DiscardFile {
        /// The id the file was sent under (`PutFile`).
        upload: String,
    },
}

fn json<T: Serialize>(value: Result<T, CoreError>) -> Result<Vec<u8>, ApiError> {
    Ok(serde_json::to_vec(&value?).unwrap_or_default())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ExportFormat {
    Csv,
    Excel,
    Parquet,
}

/// What an export wrote.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportedFile {
    pub path: String,
    #[ts(type = "number")]
    pub rows: u64,
    /// Sheets of an Excel file: a sheet holds 1,048,576 rows.
    pub sheets: u32,
    /// CSV texts with an apostrophe put in front.
    #[ts(type = "number")]
    pub guarded: u64,
    /// Numbers and dates that an Excel cell can't hold, written as text.
    #[ts(type = "number")]
    pub as_text: u64,
}

/// An export ready to run: see `DataRequest::ExportVisual`.
pub struct ExportJob {
    sql: String,
    columns: Vec<charted_engine::export::FileColumn>,
    format: charted_engine::export::FileFormat,
    path: PathBuf,
    spill: PathBuf,
}

/// A data request resolved against the open project, runnable without the `App`.
pub enum DataJob {
    View(Box<View>, Box<DataRequest>),
    Arrow(Database, String),
    /// Query editor work on a prepared query.
    Query(Box<QueryJob>),
    /// A query that a later one with the same tag cancels, and `DataRequest::Cancel`
    /// too. The number orders it among the tagged queries.
    Tagged(Database, String, Running, String, u64),
    /// Cancelled as a tagged query is.
    Export(Database, Box<ExportJob>, Running, String, u64),
    /// A template to write, or without a file to look at. Cancelled as a tagged query is.
    Template(
        Box<crate::pbit::Work>,
        Option<(PathBuf, crate::pbit::PbitOptions)>,
        Running,
        String,
        u64,
    ),
    Explain(Database, Box<crate::explain::Plan>, Running, String, u64),
    FieldValues(Database, String),
    Relationship(Database, String),
    /// A pasted schema to read.
    Schema(String),
    Ready(Vec<u8>),
}

pub enum QueryJob {
    Preview(crate::queryedit::Prepared, u32),
    Info(crate::queryedit::Prepared, Box<Query>, Vec<Query>),
    Profile(crate::queryedit::Prepared, bool),
    Analyze(crate::queryedit::Prepared, crate::queryedit::Analysis),
}

/// Data jobs running now, in every `App` (see `shutdown`).
static IN_FLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Tagged queries of every `App` in the process, so `shutdown` can interrupt them.
static RUNNING: std::sync::LazyLock<Running> = std::sync::LazyLock::new(Running::default);

/// Prepares the process to exit: interrupts running tagged queries and waits (up to
/// `timeout`) for every data job to finish. DuckDB's static data is destroyed when the
/// process exits, so a query still binding on another thread at that moment crashes.
pub fn shutdown(timeout: std::time::Duration) {
    SHUTTING_DOWN.store(true, std::sync::atomic::Ordering::SeqCst);
    let start = std::time::Instant::now();
    while IN_FLIGHT.load(std::sync::atomic::Ordering::SeqCst) > 0 && start.elapsed() < timeout {
        // Every time round: a query may only now have registered, or not have started
        // executing at the last interrupt (see `RunningQuery::stop`).
        for query in RUNNING.lock().values() {
            query.handle.interrupt();
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Set by `shutdown`: no new data jobs start.
static SHUTTING_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Counts a data job (or a write of the recovery file) as in flight while it lives.
pub(crate) struct InFlight;

impl InFlight {
    pub(crate) fn new() -> Self {
        IN_FLIGHT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Self
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

impl DataJob {
    pub fn run(self) -> Result<Vec<u8>, ApiError> {
        let _in_flight = InFlight::new();
        if SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(ApiError {
                code: "cancelled".into(),
                message: "charted is closing".into(),
                detail: None,
            });
        }
        let (v, request) = match self {
            DataJob::View(v, r) => (v, r),
            DataJob::Arrow(db, sql) => return Ok(db.arrow(&sql).map_err(CoreError::from)?),
            DataJob::Tagged(db, sql, running, tag, id) => {
                return running.run(&db, &tag, id, |conn, _| {
                    charted_engine::query_arrow_ipc(conn, &sql)
                        .map_err(|e| CoreError::from(charted_engine::DbError::from(e)))
                });
            }
            DataJob::Export(db, job, running, tag, id) => {
                return running.run(&db, &tag, id, |conn, cancelled| {
                    let w = charted_engine::export::write(
                        conn,
                        &job.sql,
                        &job.columns,
                        job.format,
                        &job.path,
                        &job.spill,
                        cancelled,
                    )?;
                    let file = ExportedFile {
                        path: job.path.display().to_string(),
                        rows: w.rows,
                        sheets: w.sheets,
                        guarded: w.guarded,
                        as_text: w.as_text,
                    };
                    Ok(serde_json::to_vec(&file).unwrap_or_default())
                });
            }
            DataJob::Template(work, file, running, tag, id) => {
                return running.run_on(&work.conn, &tag, id, |_, cancelled| {
                    let done = match &file {
                        Some((path, options)) => {
                            serde_json::to_vec(&crate::pbit::run(&work, path, options, cancelled)?)
                        }
                        None => serde_json::to_vec(&crate::pbit::check(&work, cancelled)?),
                    };
                    Ok(done.unwrap_or_default())
                });
            }
            DataJob::Explain(db, plan, running, tag, id) => {
                return running.run(&db, &tag, id, |conn, cancelled| {
                    let found = plan.run(conn, cancelled)?;
                    Ok(serde_json::to_vec(&found).unwrap_or_default())
                });
            }
            DataJob::FieldValues(db, sql) => return json(visualq::run_field_values(&db, &sql)),
            DataJob::Relationship(db, sql) => return json(crate::relcheck::run(&db, &sql)),
            DataJob::Schema(text) => return json(Ok::<_, CoreError>(crate::madeup::read(&text))),
            DataJob::Ready(bytes) => return Ok(bytes),
            DataJob::Query(job) => {
                use crate::queryedit as qe;
                return match *job {
                    QueryJob::Preview(p, limit) => {
                        Ok(qe::preview(&p, limit).map_err(|e| p.postgres.explain(e))?)
                    }
                    QueryJob::Info(p, q, all) => {
                        json(qe::info(&p, &q, &all).map_err(|e| p.postgres.explain(e)))
                    }
                    QueryJob::Profile(p, full) => {
                        json(qe::profile(&p, full).map_err(|e| p.postgres.explain(e)))
                    }
                    QueryJob::Analyze(p, a) => {
                        json(qe::analyze(&p, &a).map_err(|e| p.postgres.explain(e)))
                    }
                };
            }
        };
        let v = &*v;
        match *request {
            DataRequest::Rows {
                columns,
                offset,
                limit,
                ..
            } => Ok(v.rows(columns.as_deref(), offset, limit)?),
            DataRequest::Count { column, .. } => json(v.count(column.as_deref())),
            DataRequest::Distinct {
                column,
                search,
                limit,
                ..
            } => json(v.distinct(&column, search.as_deref(), limit)),
            DataRequest::Stats { column, .. } => json(v.stats(&column)),
            DataRequest::Find {
                text,
                columns,
                after,
                backwards,
                ..
            } => json(v.find(&text, columns.as_deref(), after, backwards)),
            _ => unreachable!("only view requests reach a view"),
        }
    }
}

pub struct App {
    session: Option<Session>,
    state_dir: PathBuf,
    /// Where it is kept which rows charted made up (`crate::invented`).
    made_up_dir: PathBuf,
    running: Running,
    /// Tags of the exports started since the project was opened, for `close` to stop.
    exports: Mutex<Vec<String>>,
    revision: u64,
    /// Taken by a request that works on the disk without the app's lock (see [`handle`]).
    turn: Turn,
    layouts: crate::workspace::Layouts,
    commands: Vec<crate::workspace::CommandInfo>,
    app_theme: Option<String>,
    interface_size: u16,
    projects: ProjectsFolder,
}

/// A tagged query that has registered itself; DuckDB may not be executing it yet.
struct RunningQuery {
    id: u64,
    handle: Arc<charted_engine::InterruptHandle>,
    /// Upgradable until the query's job has ended.
    alive: std::sync::Weak<()>,
}

impl RunningQuery {
    /// Stops the query, without waiting for it. DuckDB clears its interrupt flag when a
    /// statement starts, so one interrupt is lost on a query still being prepared: a
    /// thread repeats it until the job has ended. (The connection is the query's own,
    /// so nothing else can be hit.)
    fn stop(self) {
        self.handle.interrupt();
        let repeat = move || {
            while self.alive.strong_count() > 0 {
                self.handle.interrupt();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        // Without a thread to spare, the interrupt above has to do.
        let _ = std::thread::Builder::new()
            .name("charted-cancel".into())
            .spawn(repeat);
    }
}

type RunningMap = HashMap<String, RunningQuery>;

/// Tagged queries still running, with the handle that interrupts each.
#[derive(Clone, Default)]
pub struct Running {
    queries: Arc<Mutex<RunningMap>>,
    next: Arc<std::sync::atomic::AtomicU64>,
    /// By tag: queries numbered below this were cancelled (they may not have started).
    cancelled: Arc<Mutex<HashMap<String, u64>>>,
}

impl Running {
    fn lock(&self) -> MutexGuard<'_, RunningMap> {
        self.queries.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The number of the next tagged query.
    fn number(&self) -> u64 {
        self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    }

    /// A query under `tag`: a later one with the same tag cancels it, and so does
    /// `cancel`.
    pub fn job(&self, db: Database, sql: String, tag: &str) -> DataJob {
        DataJob::Tagged(db, sql, self.clone(), tag.to_string(), self.number())
    }

    /// Runs `f` on a connection of its own as the query numbered `id` under `tag`: a
    /// later one or `cancel` interrupts it, and `f` can ask whether that happened. The
    /// error is then "cancelled".
    fn run<T>(
        &self,
        db: &Database,
        tag: &str,
        id: u64,
        f: impl FnOnce(&charted_engine::Connection, &(dyn Fn() -> bool + Sync)) -> Result<T, CoreError>,
    ) -> Result<T, ApiError> {
        let conn = db.connection().map_err(CoreError::from)?;
        self.run_on(&conn, tag, id, f)
    }

    /// `run`, on a connection that nothing else uses meanwhile.
    fn run_on<T>(
        &self,
        conn: &charted_engine::Connection,
        tag: &str,
        id: u64,
        f: impl FnOnce(&charted_engine::Connection, &(dyn Fn() -> bool + Sync)) -> Result<T, CoreError>,
    ) -> Result<T, ApiError> {
        let cancelled = || ApiError {
            code: "cancelled".into(),
            message: "the request was cancelled, or a newer one replaced it".into(),
            detail: None,
        };
        if self.is_cancelled(tag, id) {
            return Err(cancelled());
        }
        let stopping = || SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst);
        // Dropped when this job ends, which ends `RunningQuery::stop`.
        let alive = Arc::new(());
        let result = charted_engine::interruptible(
            conn,
            |handle| {
                let mut m = self.lock();
                // A newer query with this tag got here first.
                if m.get(tag).is_some_and(|q| q.id > id) {
                    return false;
                }
                let query = RunningQuery {
                    id,
                    handle,
                    alive: Arc::downgrade(&alive),
                };
                if let Some(old) = m.insert(tag.to_string(), query) {
                    old.stop();
                }
                drop(m);
                // Cancelled between the check above and here?
                !self.is_cancelled(tag, id)
            },
            |conn| f(conn, &|| stopping() || self.is_cancelled(tag, id)),
        );
        drop(alive);
        let mut m = self.lock();
        if m.get(tag).is_some_and(|q| q.id == id) {
            m.remove(tag);
        }
        drop(m);
        match result {
            Ok(Some(done)) => Ok(done),
            Ok(None) | Err(CoreError::Db(charted_engine::DbError::Cancelled)) => Err(cancelled()),
            Err(e) if e.to_string().contains("INTERRUPT") => Err(cancelled()),
            Err(e) => Err(e.into()),
        }
    }

    /// `cancel`, waiting (up to two seconds) until the queries have ended.
    fn stop(&self, tags: &[String]) {
        let running: Vec<_> = {
            let m = self.lock();
            tags.iter()
                .filter_map(|t| Some(m.get(t)?.alive.clone()))
                .collect()
        };
        self.cancel(tags);
        let start = std::time::Instant::now();
        while running.iter().any(|alive| alive.strong_count() > 0)
            && start.elapsed() < std::time::Duration::from_secs(2)
        {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Stops every query with one of these tags that was asked for before now.
    pub fn cancel(&self, tags: &[String]) {
        let mark = self.next.load(std::sync::atomic::Ordering::SeqCst);
        let mut c = self.cancelled.lock().unwrap_or_else(|p| p.into_inner());
        for t in tags {
            c.insert(t.clone(), mark);
        }
        drop(c);
        let mut m = self.lock();
        for t in tags {
            if let Some(query) = m.remove(t) {
                query.stop();
            }
        }
    }

    fn is_cancelled(&self, tag: &str, id: u64) -> bool {
        self.cancelled
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(tag)
            .is_some_and(|mark| id < *mark)
    }

    /// Whether a query with this tag is running now.
    pub fn has(&self, tag: &str) -> bool {
        self.lock().contains_key(tag)
    }
}

/// What is left of a request once the app isn't needed for it: work on the disk, and the
/// project it made, if any, which is then opened.
type Work = Box<dyn FnOnce() -> Result<Option<Made>, CoreError> + Send>;

struct Made {
    dir: PathBuf,
    report: Option<crate::pbimport::ImportReport>,
}

/// Work that makes a project.
fn making(
    f: impl FnOnce() -> Result<PathBuf, CoreError> + Send + 'static,
) -> Result<Option<Work>, CoreError> {
    Ok(Some(Box::new(move || {
        let dir = f()?;
        Ok(Some(Made { dir, report: None }))
    })))
}

impl Request {
    /// Whether this waits for a save, an export or an import that is under way: it works on
    /// the disk itself, or takes the project away. Everything else goes on meanwhile.
    pub fn waits(&self) -> bool {
        use Request::*;
        matches!(
            self,
            OpenProject { .. }
                | OpenSample { .. }
                | OpenFromGallery { .. }
                | NewProject { .. }
                | StartProject { .. }
                | StartFromSchema { .. }
                | CloseProject
                | DiscardAndClose
                | Save
                | SaveBundle { .. }
                | ExportPbip { .. }
                | ExportOssie { .. }
                | ImportPowerBi { .. }
        )
    }
}

/// Handles a request for an app that several threads use. The app is only locked for what
/// needs it: while a save, an export or an import works on the disk, edits and queries go
/// on, and the project can be neither closed nor saved again.
pub fn handle(app: &Mutex<App>, request: Request) -> Result<AppState, ApiError> {
    let lock = || app.lock().unwrap_or_else(|p| p.into_inner());
    let (held, work) = loop {
        let mut a = lock();
        a.take_in_save();
        if request.waits()
            && let Some(turn) = a.busy()
        {
            drop(a);
            turn.wait();
            continue;
        }
        if !matches!(request, Request::State) {
            a.revision += 1;
        }
        match a.apply(request)? {
            None => return Ok(a.state()?),
            Some(work) => break (a.turn.take(), work),
        }
    };
    let in_flight = InFlight::new();
    let made = work();
    drop((held, in_flight));
    let mut a = lock();
    a.revision += 1;
    a.finish(made)?;
    Ok(a.state()?)
}

impl App {
    /// `state_dir` holds per-user state such as the recent-projects list.
    pub fn new(state_dir: PathBuf) -> Self {
        let layouts = crate::workspace::Layouts::read(&state_dir);
        let app_theme = crate::apptheme::read(&state_dir);
        Self {
            app_theme,
            interface_size: crate::interfacesize::read(&state_dir),
            projects: ProjectsFolder::read(&state_dir),
            session: None,
            made_up_dir: state_dir.clone(),
            state_dir,
            running: RUNNING.clone(),
            exports: Default::default(),
            revision: 0,
            turn: Turn::default(),
            layouts,
            commands: Vec::new(),
        }
    }

    pub fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    pub fn session_mut(&mut self) -> Result<&mut Session, CoreError> {
        self.session.as_mut().ok_or(CoreError::NoProject)
    }

    pub fn is_dirty(&self) -> bool {
        self.session.as_ref().is_some_and(Session::is_dirty)
    }

    pub fn open(&mut self, path: &Path) -> Result<(), CoreError> {
        // Release the current project's lock before taking the next one.
        self.close();
        let session = Session::open_with(path, crate::sources::Consent::read(&self.state_dir))?;
        recent::remember(
            &self.state_dir,
            &session.project.manifest.name,
            &session.project.manifest_path,
        );
        self.session = Some(session);
        Ok(())
    }

    /// Closes the project. An export still running reads its database, so it stops first.
    fn close(&mut self) -> Option<Session> {
        let exports = std::mem::take(&mut *self.exports.lock().unwrap_or_else(|p| p.into_inner()));
        self.running.stop(&exports);
        self.session.take()
    }

    /// Imports a Power BI project or file as a new project under `parent`, to be opened
    /// with its import report.
    fn import_powerbi(&self, path: PathBuf, parent: PathBuf) -> Work {
        let state_dir = self.state_dir.clone();
        Box::new(move || {
            let imported = crate::pbimport::import_for(&path, &parent, Some(&state_dir));
            // A copy made of a dropped file has served its purpose, whatever came of it.
            let dropped = crate::sources::forget_dropped(&state_dir, &path);
            let (dir, mut report) = imported?;
            if dropped && let Some(name) = path.file_name() {
                // The file's own name: the copy is gone.
                report.source = name.to_string_lossy().into_owned();
            }
            Ok(Some(Made {
                dir,
                report: Some(report),
            }))
        })
    }

    pub fn state(&self) -> Result<AppState, CoreError> {
        let mut project = self.session.as_ref().map(Session::snapshot).transpose()?;
        if let (Some(p), Some(s)) = (&mut project, &self.session) {
            p.all_made_up = crate::invented::shown(s, &self.made_up_dir);
        }
        Ok(AppState {
            project,
            recent: recent::list(&self.state_dir),
            version: env!("CARGO_PKG_VERSION").into(),
            crash: crate::crash::pending(&self.state_dir),
            projects_folder: self.projects.clone(),
            revision: self.revision,
            workspace: self.layouts.workspace.clone(),
            layout_undo: self.layouts.can_undo(),
            layout_redo: self.layouts.can_redo(),
            app_theme: self.app_theme.clone(),
            interface_size: self.interface_size,
            fonts: crate::fonts::list(
                &self.state_dir,
                self.session.as_ref().map(|s| s.project.dir.as_path()),
            ),
        })
    }

    /// Where new projects go unless the request names a folder.
    fn projects_dir(&self) -> PathBuf {
        PathBuf::from(&self.projects.path)
    }

    pub fn state_dir(&self) -> &Path {
        &self.state_dir
    }

    /// Handles a request, all of it before anything else. An app that several threads use
    /// goes through [`handle`], which doesn't hold it while the disk works.
    pub fn handle(&mut self, request: Request) -> Result<AppState, ApiError> {
        if request.waits() {
            self.turn.wait();
        }
        self.take_in_save();
        if !matches!(request, Request::State) {
            self.revision += 1;
        }
        if let Some(work) = self.apply(request)? {
            let made = work();
            self.finish(made)?;
        }
        Ok(self.state()?)
    }

    /// Takes in how a save that ran without the app's lock went, if its own request hasn't
    /// yet.
    pub fn take_in_save(&mut self) {
        if let Some(s) = self.session.as_mut() {
            s.end_save();
        }
    }

    /// What is left to do in the app once a request's work on the disk is done.
    fn finish(&mut self, made: Result<Option<Made>, CoreError>) -> Result<(), CoreError> {
        self.take_in_save();
        if let Some(made) = made? {
            self.open(&made.dir)?;
            if let Some(s) = self.session.as_mut() {
                s.import_report = made.report;
            }
        }
        Ok(())
    }

    /// The save, export or import that is under way without the app's lock, to wait for.
    pub fn working(&self) -> Option<Turn> {
        self.turn.is_taken().then(|| self.turn.clone())
    }

    /// What a request that waits has to wait for: the work under way, and the disk having
    /// the last save.
    fn busy(&self) -> Option<Turn> {
        let save = self.session.as_ref().map(|s| s.turn());
        (std::iter::once(&self.turn).chain(save))
            .find(|t| t.is_taken())
            .cloned()
    }

    /// Commits an agent's changes in its request's undo group.
    pub fn commit_grouped(
        &mut self,
        label: &str,
        changes: Vec<Change>,
        group: &str,
    ) -> Result<AppState, ApiError> {
        self.revision += 1;
        self.session_mut()?
            .commit_grouped(label, changes, Some(group))?;
        Ok(self.state()?)
    }

    /// Adds a schema's tables with made-up rows to the open project, for an agent.
    pub fn add_schema(&mut self, schema: &charted_schema::Schema) -> Result<AppState, ApiError> {
        self.revision += 1;
        let prints = self.session_mut()?.add_schema(schema)?;
        crate::invented::remember(&self.made_up_dir, &prints);
        Ok(self.state()?)
    }

    /// Whether everything in the open project is rows charted made up, going by the rows
    /// loaded at this moment ([`crate::invented`]). Never from memory: what an agent may see
    /// hangs on it.
    pub fn all_made_up(&self) -> Result<(), crate::invented::Not> {
        match &self.session {
            Some(s) => crate::invented::check(s, &self.made_up_dir),
            None => Err(crate::invented::Not::Empty),
        }
    }

    /// Keeps which rows are made up somewhere else than the other settings: a run without a
    /// window has settings of its own that go when it ends.
    pub fn keep_made_up_in(&mut self, dir: PathBuf) {
        self.made_up_dir = dir;
    }

    /// Goes up with every change, whoever makes it.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Changes the layout for an agent request (its changes undo as one).
    pub fn set_layout_grouped(
        &mut self,
        layout: crate::workspace::Layout,
        group: &str,
    ) -> Result<AppState, ApiError> {
        self.revision += 1;
        self.layouts.set(layout, Some(group));
        self.layouts.workspace.write(&self.state_dir);
        Ok(self.state()?)
    }

    pub fn layouts(&self) -> &crate::workspace::Layouts {
        &self.layouts
    }

    /// Runs a profile change for the agent (as the matching requests do).
    pub fn layouts_mut(&mut self) -> &mut crate::workspace::Layouts {
        self.revision += 1;
        &mut self.layouts
    }

    /// The tagged queries running now (for `shutdown`, and to cancel them).
    pub fn running(&self) -> &Running {
        &self.running
    }

    /// The app theme the user chose, if any.
    pub fn app_theme(&self) -> Option<&str> {
        self.app_theme.as_deref()
    }

    /// Sets the app theme and keeps it for next time. An unknown name is an error.
    pub fn set_app_theme(&mut self, theme: Option<&str>) -> Result<(), CoreError> {
        let theme = crate::apptheme::parse(theme).map_err(CoreError::Invalid)?;
        if theme != self.app_theme {
            self.revision += 1;
            crate::apptheme::write(&self.state_dir, theme.as_deref());
            self.app_theme = theme;
        }
        Ok(())
    }

    /// How large charted draws itself, in percent.
    pub fn interface_size(&self) -> u16 {
        self.interface_size
    }

    fn set_interface_size(&mut self, percent: u16) -> Result<(), CoreError> {
        let size = crate::interfacesize::nearest(percent);
        if size != self.interface_size {
            crate::interfacesize::write(&self.state_dir, size)
                .map_err(|e| CoreError::CantWrite(self.state_dir.join("settings.json"), e))?;
            self.revision += 1;
            self.interface_size = size;
        }
        Ok(())
    }

    pub fn save_workspace(&self) {
        self.layouts.workspace.write(&self.state_dir);
    }

    /// The commands the UI said it can hide.
    pub fn commands(&self) -> &[crate::workspace::CommandInfo] {
        &self.commands
    }

    /// Marks a change made outside `handle` (see `commit_grouped`).
    pub fn touch(&mut self) {
        self.revision += 1;
    }

    /// Does what needs the app, and gives back what is left to do on the disk.
    fn apply(&mut self, request: Request) -> Result<Option<Work>, CoreError> {
        match request {
            Request::State => {}
            Request::OpenProject { path } => {
                // A bundle opens as a new folder; a Power BI project is imported.
                let p = Path::new(&path);
                match p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase)
                    .as_deref()
                {
                    Some(crate::bundle::EXTENSION) => {
                        let (bundle, parent) = (p.to_path_buf(), self.projects_dir());
                        return making(move || crate::bundle::unpack(&bundle, &parent));
                    }
                    Some("pbip" | "bim" | "pbix" | "pbit") => {
                        let parent = self.projects_dir();
                        return Ok(Some(self.import_powerbi(p.to_path_buf(), parent)));
                    }
                    _ => self.open(p)?,
                }
            }
            Request::OpenSample { dir } => {
                let dir = dir
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.projects_dir().join(crate::sample::SAMPLE_NAME));
                if crate::project::locate(&dir).is_err() {
                    return making(move || {
                        crate::sample::create(&dir, charted_samplegen::Scale::Demo)?;
                        Ok(dir)
                    });
                }
                self.open(&dir)?;
            }
            Request::OpenFromGallery { sample, dir } => {
                if sample == crate::gallery::HARBOR {
                    return self.apply(Request::OpenSample { dir });
                }
                let name = crate::gallery::sample(&sample)?.name;
                let dir = dir.map_or_else(|| self.projects_dir().join(name), PathBuf::from);
                if crate::project::locate(&dir).is_err() {
                    return making(move || {
                        crate::gallery::create(&dir, &sample)?;
                        Ok(dir)
                    });
                }
                self.open(&dir)?;
            }
            Request::NewProject { name, dir } => {
                let parent = dir
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.projects_dir());
                return making(move || crate::project::create_empty(&parent, &name));
            }
            Request::StartProject { name } => {
                let parent = self.projects_dir();
                return making(move || crate::project::create_unique(&parent, &name));
            }
            Request::StartFromSchema {
                name,
                dir,
                schema,
                template,
            } => {
                let parent = dir
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.projects_dir());
                let made_up = self.made_up_dir.clone();
                return making(move || match template {
                    Some(id) => {
                        crate::gallery::template::create(&parent, &name, &id, &schema, &made_up)
                    }
                    None => crate::madeup::create(&parent, &name, &schema, &made_up),
                });
            }
            Request::CloseProject => drop(self.close()),
            Request::DiscardAndClose => {
                if let Some(s) = self.close() {
                    s.discard_changes();
                }
            }
            Request::Commit { label, changes } => self.session_mut()?.commit(&label, changes)?,
            Request::Undo => self.session_mut()?.undo()?,
            Request::Redo => self.session_mut()?.redo()?,
            Request::SetLayout { layout } => {
                self.layouts.set(layout, None);
                self.layouts.workspace.write(&self.state_dir);
            }
            Request::MovePane {
                pane,
                place,
                near,
                float,
            } => {
                let l = &self.layouts.workspace.active().layout;
                let l = crate::workspace::move_pane(l, &pane, place, near.as_ref(), float)
                    .map_err(CoreError::Invalid)?;
                self.layouts.set(l, None);
                self.layouts.workspace.write(&self.state_dir);
            }
            Request::ShowPane { pane } => {
                let l = &self.layouts.workspace.active().layout;
                let l = crate::workspace::show_pane(l, &pane).map_err(CoreError::Invalid)?;
                self.layouts.set(l, None);
                self.layouts.workspace.write(&self.state_dir);
            }
            Request::UndoLayout => {
                self.layouts.undo();
                self.layouts.workspace.write(&self.state_dir);
            }
            Request::RedoLayout => {
                self.layouts.redo();
                self.layouts.workspace.write(&self.state_dir);
            }
            Request::SetProjectsDir { dir } => {
                crate::projectsdir::choose(&self.state_dir, dir.as_deref().map(Path::new))?;
                self.projects = ProjectsFolder::read(&self.state_dir);
            }
            Request::SetAppTheme { theme } => self.set_app_theme(theme.as_deref())?,
            Request::SetInterfaceSize { percent } => self.set_interface_size(percent)?,
            Request::SwitchProfile { profile } => self.profile(|l| l.switch(&profile))?,
            Request::AddProfile { name, from } => {
                self.profile(|l| l.add(&name, from.as_deref()).map(|_| ()))?
            }
            Request::RenameProfile { profile, name } => {
                self.profile(|l| l.rename(&profile, &name))?
            }
            Request::DeleteProfile { profile } => self.profile(|l| l.delete(&profile))?,
            Request::ResetProfile { profile } => self.profile(|l| l.reset(&profile))?,
            Request::ExportProfile { profile, path } => self
                .layouts
                .export(&profile, Path::new(&path))
                .map_err(CoreError::Invalid)?,
            Request::ImportProfile { path } => {
                self.profile(|l| l.import(Path::new(&path)).map(|_| ()))?
            }
            Request::SetCommands { commands } => self.commands = commands,
            Request::UndoGroup { group } => {
                if !self.session_mut()?.undo_group(&group)? {
                    return Err(CoreError::Invalid(
                        "the agent's changes aren't the latest any more; undo step by step".into(),
                    ));
                }
            }
            Request::AddFont { path } => {
                crate::fonts::add(&self.state_dir, Path::new(&path))?;
            }
            Request::RemoveFont { file } => crate::fonts::remove(&self.state_dir, &file)?,
            Request::Save => {
                let fonts = self.state_dir.clone();
                let save = self.session_mut()?.begin_save(Some(fonts));
                return Ok(Some(Box::new(move || save.run().map(|()| None))));
            }
            Request::RestoreRecovery => self.session_mut()?.restore_recovery()?,
            Request::DiscardRecovery => self.session_mut()?.discard_recovery(),
            Request::ForgetRecent { path } => recent::forget(&self.state_dir, Path::new(&path)),
            Request::ExportPbip { dir, options } => {
                let s = self.session_mut()?;
                let project = s.project.clone();
                let (schema, db) = (s.schema().clone(), s.database().clone());
                return Ok(Some(Box::new(move || {
                    let seen = crate::shown::seen_in(&project.model, &schema, &db, &|| false);
                    let options = options.unwrap_or_default();
                    crate::interop::export_pbip(&project, Path::new(&dir), &options, &seen)?;
                    Ok(None)
                })));
            }
            Request::ExportOssie { path } => {
                let model = self.session_mut()?.project.model.clone();
                return Ok(Some(Box::new(move || {
                    crate::interop::export_ossie(&model, Path::new(&path))?;
                    Ok(None)
                })));
            }
            Request::ImportOssie { path } => self.session_mut()?.import_ossie(Path::new(&path))?,
            Request::ImportPowerBi { path, dir } => {
                let parent = dir
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.projects_dir());
                return Ok(Some(self.import_powerbi(path.into(), parent)));
            }
            Request::DismissImportReport => self.session_mut()?.import_report = None,
            Request::DismissCrash => crate::crash::dismiss(&self.state_dir),
            Request::SaveBundle { path } => {
                let s = self.session_mut()?;
                let dir = s.project.dir.clone();
                let save = s.begin_save(None);
                return Ok(Some(Box::new(move || {
                    save.run()?;
                    crate::bundle::write(&dir, Path::new(&path))?;
                    Ok(None)
                })));
            }
            Request::ApplyQueries { queries, base } => match base {
                Some(base) => self.session_mut()?.apply_draft(&base, &queries)?,
                None => self.session_mut()?.apply_queries(queries)?,
            },
            Request::Refresh => self.session_mut()?.refresh()?,
            Request::CreateDateTable {
                name,
                start,
                end,
                fiscal_start,
                relate,
            } => {
                self.session_mut()?
                    .create_date_table(&name, &start, &end, fiscal_start, &relate)?
            }
            Request::AllowExtension { name } => {
                let consent = crate::sources::Consent::allow(&self.state_dir, &name)?;
                if let Ok(s) = self.session_mut() {
                    s.consent = consent;
                    s.database()
                        .execute(&format!("INSTALL {}", charted_engine::sql::ident(&name)))
                        .map_err(|e| {
                            CoreError::Invalid(format!(
                                "couldn't download DuckDB's {name} extension: {e}"
                            ))
                        })?;
                }
            }
            Request::SetPassword {
                host,
                port,
                database,
                user,
                password,
            } => {
                let c = crate::postgres::Connection {
                    host,
                    port,
                    database,
                    user,
                };
                c.set_password(&password)?;
                // A connection made with the old password is let go.
                if let Some(s) = self.session() {
                    c.detach(s.database());
                }
            }
            Request::ImportTheme { path } => {
                let theme = crate::reporttheme::read(Path::new(&path))?;
                self.session_mut()?.commit(
                    "Import theme",
                    vec![charted_model::Change::SetTheme { theme: Some(theme) }],
                )?;
            }
            Request::ExportTheme { path, theme } => {
                crate::reporttheme::write(Path::new(&path), &theme)?
            }
        }
        Ok(None)
    }

    fn profile(
        &mut self,
        f: impl FnOnce(&mut crate::workspace::Layouts) -> Result<(), String>,
    ) -> Result<(), CoreError> {
        f(&mut self.layouts).map_err(CoreError::Invalid)?;
        self.layouts.workspace.write(&self.state_dir);
        Ok(())
    }

    /// Resolves a data request; run the job after releasing any lock on the `App`.
    /// A template to make, from the project as it is now.
    fn template(
        &self,
        s: &Session,
        file: Option<(PathBuf, crate::pbit::PbitOptions)>,
        tag: &str,
    ) -> Result<DataJob, ApiError> {
        let work = crate::pbit::Work::of(s)?;
        if file.is_some() {
            let mut exports = self.exports.lock().unwrap_or_else(|p| p.into_inner());
            exports.push(tag.to_string());
        }
        let running = self.running.clone();
        let id = running.number();
        Ok(DataJob::Template(
            Box::new(work),
            file,
            running,
            tag.to_string(),
            id,
        ))
    }

    pub fn data_job(&self, request: DataRequest) -> Result<DataJob, ApiError> {
        if let DataRequest::Cancel { tags } = &request {
            self.running.cancel(tags);
            return Ok(DataJob::Ready(Vec::new()));
        }
        if let DataRequest::ReadFont { file } = &request {
            let project = self.session.as_ref().map(|s| s.project.dir.as_path());
            return Ok(DataJob::Ready(crate::fonts::read(
                &self.state_dir,
                project,
                file,
            )?));
        }
        // A schema starts a project, so none has to be open.
        match &request {
            DataRequest::FolderSync { path } => {
                let found = crate::synced::by(Path::new(path));
                return Ok(DataJob::Ready(json(Ok::<_, CoreError>(found))?));
            }
            DataRequest::ReadSchema { text } => return Ok(DataJob::Schema(text.clone())),
            DataRequest::CheckSchema { schema } => {
                let found = crate::madeup::check(schema.clone());
                return Ok(DataJob::Ready(json(Ok::<_, CoreError>(found))?));
            }
            DataRequest::TemplateSchema { sample } => {
                let text = crate::gallery::template::schema_text(sample);
                return Ok(DataJob::Ready(json(text)?));
            }
            DataRequest::CheckTemplate { sample, schema } => {
                let found = crate::gallery::template::check(sample, schema);
                return Ok(DataJob::Ready(json(found)?));
            }
            _ => {}
        }
        // A report of Power BI Desktop's becomes a project, so none has to be open.
        if let DataRequest::PutFile {
            name,
            upload,
            offset,
            data,
            last,
        } = &request
            && crate::pbix::is_desktop_file(Path::new(name))
        {
            let path =
                crate::sources::put_report(&self.state_dir, name, upload, *offset, data, *last);
            return Ok(DataJob::Ready(json(
                path.map(|path| serde_json::json!({ "path": path })),
            )?));
        }
        let s = self.session.as_ref().ok_or(CoreError::NoProject)?;
        let model = &s.project.model;
        let view = match &request {
            DataRequest::Rows { view, .. }
            | DataRequest::Count { view, .. }
            | DataRequest::Distinct { view, .. }
            | DataRequest::Stats { view, .. }
            | DataRequest::Find { view, .. } => s.view(view)?,
            DataRequest::Visual { query } => {
                let c = visualq::compile(model, s.schema(), query)?;
                return Ok(DataJob::Arrow(s.database().clone(), c.sql));
            }
            DataRequest::ReportVisual {
                visual,
                totals,
                filters,
                highlight,
                tag,
                search,
                roles,
            } => {
                let security = crate::roles::security(model, roles);
                let sql = visualq::report_visual_sql(
                    model,
                    s.schema(),
                    visual,
                    &visualq::VisualSqlOptions {
                        totals: *totals,
                        filters,
                        highlight,
                        captions: false,
                        search: search.as_deref(),
                        security: &security,
                    },
                )?;
                let db = s.database().clone();
                return Ok(match tag {
                    Some(tag) => self.running.job(db, sql, tag),
                    None => DataJob::Arrow(db, sql),
                });
            }
            DataRequest::ExportVisual {
                visual,
                path,
                format,
                guard,
                filters,
                highlight,
                roles,
                tag,
            } => {
                use charted_engine::export::FileFormat;
                let security = crate::roles::strict_security(model, roles)?;
                let (sql, columns) = visualq::export_query(
                    model,
                    s.schema(),
                    visual,
                    filters,
                    highlight,
                    &security,
                )?;
                let job = ExportJob {
                    sql,
                    columns,
                    format: match format {
                        ExportFormat::Csv => FileFormat::Csv { guard: *guard },
                        ExportFormat::Excel => FileFormat::Excel,
                        ExportFormat::Parquet => FileFormat::Parquet,
                    },
                    path: PathBuf::from(path),
                    spill: s.project.cache_dir().join("spill"),
                };
                self.exports
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .push(tag.clone());
                let running = self.running.clone();
                let id = running.number();
                return Ok(DataJob::Export(
                    s.database().clone(),
                    Box::new(job),
                    running,
                    tag.clone(),
                    id,
                ));
            }
            DataRequest::Explain { what, tag } => {
                let plan = crate::explain::plan(model, s.schema(), what)?;
                let running = self.running.clone();
                let id = running.number();
                return Ok(DataJob::Explain(
                    s.database().clone(),
                    Box::new(plan),
                    running,
                    tag.clone(),
                    id,
                ));
            }
            DataRequest::FieldValues {
                field,
                filters,
                search,
                limit,
                roles,
            } => {
                let sql = visualq::field_values_sql(
                    model,
                    s.schema(),
                    field,
                    filters,
                    &crate::roles::security(model, roles),
                    search.as_deref(),
                    *limit,
                )?;
                return Ok(DataJob::FieldValues(s.database().clone(), sql));
            }
            DataRequest::CheckRelationship {
                from_table,
                from_column,
                to_table,
                to_column,
            } => {
                let sql =
                    crate::relcheck::plan(model, from_table, from_column, to_table, to_column)?;
                return Ok(DataJob::Relationship(s.database().clone(), sql));
            }
            DataRequest::ReadImage { path } => return Ok(DataJob::Ready(read_image(path)?)),
            DataRequest::ReadFont { .. }
            | DataRequest::Cancel { .. }
            | DataRequest::FolderSync { .. }
            | DataRequest::ReadSchema { .. }
            | DataRequest::CheckSchema { .. }
            | DataRequest::TemplateSchema { .. }
            | DataRequest::CheckTemplate { .. } => {
                unreachable!("answered before the session is needed")
            }
            DataRequest::QueryPreview {
                query,
                queries,
                upto,
                limit,
            } => {
                let p = s.prepared(query, queries, *upto)?;
                return Ok(DataJob::Query(Box::new(QueryJob::Preview(p, *limit))));
            }
            DataRequest::QueryInfo {
                query,
                queries,
                upto,
            } => {
                let p = s.prepared(query, queries, *upto)?;
                return Ok(DataJob::Query(Box::new(QueryJob::Info(
                    p,
                    Box::new(query.clone()),
                    queries.clone(),
                ))));
            }
            DataRequest::QueryProfile {
                query,
                queries,
                upto,
                full,
            } => {
                let p = s.prepared(query, queries, *upto)?;
                return Ok(DataJob::Query(Box::new(QueryJob::Profile(p, *full))));
            }
            DataRequest::QueryAnalyze {
                query,
                queries,
                upto,
                analysis,
            } => {
                let p = s.prepared(query, queries, *upto)?;
                return Ok(DataJob::Query(Box::new(QueryJob::Analyze(
                    p,
                    analysis.clone(),
                ))));
            }
            DataRequest::ExcelSheets { path } => {
                let p = charted_compiler::steps::resolve_path(&s.project.dir_str(), path);
                return Ok(DataJob::Ready(json(crate::sources::excel_sheets(
                    Path::new(&p),
                ))?));
            }
            DataRequest::PostgresTables {
                host,
                port,
                database,
                user,
            } => {
                let c = crate::postgres::Connection {
                    host: host.clone(),
                    port: *port,
                    database: database.clone(),
                    user: user.clone(),
                };
                return Ok(DataJob::Ready(json(s.postgres_tables(&c))?));
            }
            DataRequest::DetectCsv { path } => {
                let p = charted_compiler::steps::resolve_path(&s.project.dir_str(), path);
                let found = crate::sources::detect_csv(Path::new(&p));
                return Ok(DataJob::Ready(json(Ok::<_, CoreError>(
                    serde_json::json!({
                        "encoding": found.encoding,
                        "decimal": found.decimal,
                    }),
                ))?));
            }
            DataRequest::PutFile {
                name,
                upload,
                offset,
                data,
                last,
            } => {
                let path =
                    crate::sources::put_file(&s.project.dir, name, upload, *offset, data, *last);
                return Ok(DataJob::Ready(json(
                    path.map(|path| serde_json::json!({ "path": path })),
                )?));
            }
            DataRequest::DiscardFile { upload } => {
                let removed =
                    crate::sources::discard_file(&s.project.dir, upload, &s.project.queries);
                return Ok(DataJob::Ready(json(
                    removed.map(|removed| serde_json::json!({ "removed": removed })),
                )?));
            }
            DataRequest::SourceStatus => {
                return Ok(DataJob::Ready(json(Ok::<_, CoreError>(s.source_status()))?));
            }
            DataRequest::ExportCheck { themed } => {
                let queries = &s.project.queries;
                let notes = crate::interop::export_report(model, queries, *themed);
                return Ok(DataJob::Ready(json(Ok(notes))?));
            }
            DataRequest::TemplateCheck { tag } => return self.template(s, None, tag),
            DataRequest::ExportTemplate { path, options, tag } => {
                let file = (PathBuf::from(path), options.clone());
                return self.template(s, Some(file), tag);
            }
            DataRequest::OssieDiff { path } => {
                let d = crate::interop::import_diff(model, Path::new(path))
                    .map(|(_, d)| d)
                    .map_err(CoreError::from);
                return Ok(DataJob::Ready(json(d)?));
            }
            DataRequest::CheckRoleFilter { table, expression } => {
                let check = visualq::DaxCheck {
                    diagnostics: crate::roles::check_filter(model, table, expression),
                    sql: None,
                };
                return Ok(DataJob::Ready(json(Ok::<_, CoreError>(check))?));
            }
            DataRequest::CheckDax {
                expression,
                measure,
            } => {
                let check = visualq::check_dax(model, s.schema(), expression, measure.as_deref());
                return Ok(DataJob::Ready(json(Ok::<_, CoreError>(check))?));
            }
        };
        Ok(DataJob::View(Box::new(view), Box::new(request)))
    }

    pub fn data(&self, request: DataRequest) -> Result<Vec<u8>, ApiError> {
        self.data_job(request)?.run()
    }
}

/// Images placed on report pages are stored in the report, so they are kept small.
const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;

fn read_image(path: &str) -> Result<Vec<u8>, CoreError> {
    let p = Path::new(path);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg"
    ) {
        return Err(CoreError::Invalid(
            "choose a PNG, JPEG, GIF, WebP or SVG image".into(),
        ));
    }
    let size = std::fs::metadata(p)
        .map_err(|e| CoreError::Invalid(format!("couldn't read {path}: {e}")))?
        .len();
    if size > MAX_IMAGE_BYTES {
        return Err(CoreError::Invalid(format!(
            "the image is {:.1} MB; images on a page can be at most 5 MB",
            size as f64 / 1_048_576.0
        )));
    }
    std::fs::read(p).map_err(|e| CoreError::Invalid(format!("couldn't read {path}: {e}")))
}
