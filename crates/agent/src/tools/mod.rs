//! The tools the agent builds with. Each takes JSON arguments, reads or changes the open
//! project through the `App` (every change one commit in the request's undo group), and
//! answers in text for the agent plus a [`Step`] for the Agent pane. They run in the app's
//! own process, so what the agent may see (`Turn::data`) can't be got round.
//!
//! With that switch off there is one exception: a project where charted made up every row
//! (`App::all_made_up`). The tools that show pages, rows and values ([`SEEING`]) work there
//! too. It is checked at every call, from the rows that are loaded then, and again before an
//! answer goes out: a page takes a moment to draw, and real data can come in meanwhile.

mod model;
mod query;
mod read;
mod report;
mod schema;
mod workspace;

use charted_core::api::{App, AppState};
use charted_core::invented::Not;
use charted_model::{Change, Model};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Mutex;
use ts_rs::TS;

/// The request a tool call belongs to.
pub trait Turn: Sync {
    /// The undo group every change joins.
    fn group(&self) -> &str;
    /// The undo label ("Agent: …").
    fn label(&self) -> &str;
    /// The user lets the agent see data (rows, values).
    fn data(&self) -> bool;
    /// The user hasn't turned off showing the agent a project whose rows are all made up.
    fn made_up(&self) -> bool {
        false
    }
    /// Asks the user to allow `what` (a big delete); blocks until they answer.
    fn confirm(&self, what: &str) -> bool;
    /// A change landed: the window shows it.
    fn changed(&self, state: &AppState);
    /// Whether the open project is the one the request was made in. Asked with the app
    /// locked, so that the answer still holds for what is done next.
    fn works_in(&self, _project: &std::path::Path) -> bool {
        true
    }
    /// The queries as the agent has drafted them, if it has.
    fn draft(&self) -> Option<Vec<charted_compiler::steps::Query>>;
    /// An error (for the agent) when the draft isn't the one `draft` last gave.
    fn set_draft(&self, queries: Option<Vec<charted_compiler::steps::Query>>)
    -> Result<(), String>;
    /// A page as the window draws it, as a base64 PNG (only where a window is showing).
    /// `plain` leaves out the user's own pictures.
    fn snapshot(&self, _page: &str, _plain: bool) -> Result<String, String> {
        Err("there's no window to draw the page in here".into())
    }
}

/// One thing the agent did, for the Agent pane: `text` is English, and `op` with `args`
/// is the same as a message the UI translates (ui/src/agent/stepText.ts).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "AgentStep")]
pub struct Step {
    pub tool: String,
    pub ok: bool,
    pub op: String,
    pub args: Vec<String>,
    pub text: String,
    /// The page it happened on (the canvas follows it).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub page: Option<String>,
    /// The visuals it touched.
    #[serde(default)]
    pub visuals: Vec<String>,
    /// DAX or fields, shown when the step is expanded.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub detail: Option<String>,
}

impl Step {
    pub fn new(op: &str, args: &[&str]) -> Self {
        let mut text = op.to_string();
        for (i, a) in args.iter().enumerate() {
            text = text.replace(&format!("%{}", i + 1), a);
        }
        Self {
            tool: String::new(),
            ok: true,
            op: op.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            text,
            page: None,
            visuals: vec![],
            detail: None,
        }
    }

    pub fn page(mut self, page: &str) -> Self {
        self.page = Some(page.into());
        self
    }

    pub fn visuals(mut self, ids: Vec<String>) -> Self {
        self.visuals = ids;
        self
    }

    pub fn detail(mut self, d: impl Into<String>) -> Self {
        self.detail = Some(d.into());
        self
    }
}

/// What a tool gives back.
#[derive(Debug, Clone)]
pub struct Outcome {
    /// For the agent.
    pub text: String,
    /// A picture for the agent (a base64 PNG), from screenshot_page.
    pub image: Option<String>,
    pub is_error: bool,
    /// For the pane (reads have none).
    pub step: Option<Step>,
}

/// A tool's failure, in words for the agent.
#[derive(Debug, Clone)]
pub struct Fail(pub String);

impl<E: std::fmt::Display> From<E> for Fail {
    fn from(e: E) -> Self {
        Fail(e.to_string())
    }
}

pub type Res<T> = Result<T, Fail>;

pub fn fail<T>(msg: impl Into<String>) -> Res<T> {
    Err(Fail(msg.into()))
}

/// What a tool is, for `tools/list`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDef {
    pub name: &'static str,
    pub description: String,
    pub input_schema: Value,
}

pub fn list() -> Vec<ToolDef> {
    let mut v = read::defs();
    v.extend(report::defs());
    v.extend(model::defs());
    v.extend(query::defs());
    v.push(schema::def());
    v.extend(workspace::defs());
    v.push(ToolDef {
        name: "screenshot_page",
        description: "A picture of a page as the user sees it: check layout, overlap, legibility and colours after building or tidying. Needs data access, or a project where charted made up every row (it shows the numbers).".into(),
        input_schema: schema(json!({ "page": { "type": "string", "description": "Name or id" } }), &["page"]),
    });
    v
}

/// The tools only for a user who lets the agent see data, or a project of made-up rows.
pub const DATA_TOOLS: &[&str] = &["sample_rows", "distinct_values", "screenshot_page"];

/// The tools that show more of a project whose rows are all made up.
const SEEING: &[&str] = &[
    "sample_rows",
    "distinct_values",
    "screenshot_page",
    "query_visual",
    "query_fields",
];

/// Whether a request has these tools at all. They are listed before a project has tables, as
/// the list is read once and the tables can come during the request; each call is checked.
pub fn offered(turn: &dyn Turn, name: &str) -> bool {
    turn.data() || turn.made_up() || !DATA_TOOLS.contains(&name)
}

/// A request that sees this project's made-up rows for the length of one call.
struct Seeing<'a>(&'a dyn Turn);

impl Turn for Seeing<'_> {
    fn group(&self) -> &str {
        self.0.group()
    }
    fn label(&self) -> &str {
        self.0.label()
    }
    fn data(&self) -> bool {
        true
    }
    fn confirm(&self, what: &str) -> bool {
        self.0.confirm(what)
    }
    fn changed(&self, state: &AppState) {
        self.0.changed(state)
    }
    fn works_in(&self, project: &std::path::Path) -> bool {
        self.0.works_in(project)
    }
    fn draft(&self) -> Option<Vec<charted_compiler::steps::Query>> {
        self.0.draft()
    }
    fn set_draft(
        &self,
        queries: Option<Vec<charted_compiler::steps::Query>>,
    ) -> Result<(), String> {
        self.0.set_draft(queries)
    }
    /// The user's own pictures aren't made up.
    fn snapshot(&self, page: &str, _plain: bool) -> Result<String, String> {
        self.0.snapshot(page, true)
    }
}

/// The project's revision when all its rows are made up and the user lets the agent see
/// that, else why not.
fn sees_made_up(app: &Mutex<App>, turn: &dyn Turn) -> Result<u64, String> {
    if !turn.made_up() {
        return Err(
            "Rows charted made up are shown to you unless the user turns that off, and they did."
                .into(),
        );
    }
    let app = app.lock().unwrap_or_else(|p| p.into_inner());
    match app.all_made_up() {
        Ok(()) => Ok(app.revision()),
        Err(Not::Empty) => Err("The project has no tables yet. Without data access it works only while charted made up every row (start_from_schema).".into()),
        Err(Not::Real(tables)) => Err(format!(
            "Without data access it works only while charted made up every row of the project, and these have rows it didn't make up, or can't tell that it did: {}.",
            tables.join(", ")
        )),
    }
}

/// Runs a tool.
pub fn call(app: &Mutex<App>, turn: &dyn Turn, name: &str, args: &Value) -> Outcome {
    let data = turn.data();
    if data || !SEEING.contains(&name) {
        let o = run(&Cx { app, turn }, name, args);
        // What only reads is asked for again without the access; a change was made, and the
        // agent has to know.
        if !data || turn.data() || !(SEEING.contains(&name) || name == "describe_queries") {
            return o;
        }
        // Turned off while it looked: this answer isn't given, nor asked for again.
        return Outcome {
            text: format!("The user turned data access off while {name} looked."),
            is_error: true,
            image: None,
            step: Some(Step {
                tool: name.into(),
                ok: false,
                ..Step::new("Needs data access: %1", &[name])
            }),
        };
    }
    let before = match sees_made_up(app, turn) {
        Ok(revision) => revision,
        Err(why) if DATA_TOOLS.contains(&name) => {
            return Outcome {
                text: format!(
                    "{name} needs data access, which is off: the user hasn't let the agent see rows or values. {why} Work from the model's names and the visuals' totals, or ask the user to turn on \"Let the agent see data\" in the Agent pane."
                ),
                is_error: true,
                image: None,
                step: Some(Step {
                    tool: name.into(),
                    ok: false,
                    ..Step::new("Needs data access: %1", &[name])
                }),
            };
        }
        // Totals, as without data access.
        Err(_) => return run(&Cx { app, turn }, name, args),
    };
    let seeing = Seeing(turn);
    let mut o = run(&Cx { app, turn: &seeing }, name, args);
    // Nothing goes out unless every row was made up all the while.
    if sees_made_up(app, turn) != Ok(before) {
        return Outcome {
            text: format!(
                "The project changed while {name} looked at it, so there is no answer. Call it again."
            ),
            is_error: true,
            image: None,
            step: Some(Step {
                tool: name.into(),
                ok: false,
                ..Step::new("Not done: %1", &["the project changed meanwhile"])
            }),
        };
    }
    if !o.is_error {
        o.text = format!(
            "(Made-up rows: charted invented every name and number here. None of it is a finding.)\n{}",
            o.text
        );
    }
    o
}

fn run(cx: &Cx, name: &str, args: &Value) -> Outcome {
    if name == "screenshot_page" {
        return screenshot(cx, args);
    }
    let result = read::call(cx, name, args)
        .or_else(|| report::call(cx, name, args))
        .or_else(|| model::call(cx, name, args))
        .or_else(|| query::call(cx, name, args))
        .or_else(|| schema::call(cx, name, args))
        .or_else(|| workspace::call(cx, name, args))
        .unwrap_or_else(|| fail(format!("there's no tool {name}")));
    match result {
        Ok(Done { text, step }) => Outcome {
            text,
            image: None,
            is_error: false,
            step: step.map(|s| Step {
                tool: name.into(),
                ..s
            }),
        },
        Err(Fail(msg)) => Outcome {
            step: Some(Step {
                tool: name.into(),
                ok: false,
                ..Step::new("Not done: %1", &[&short(&msg)])
            }),
            text: msg,
            image: None,
            is_error: true,
        },
    }
}

/// screenshot_page: the window draws the page and sends it back as a picture.
fn screenshot(cx: &Cx, args: &Value) -> Outcome {
    let page = cx.with_model(|m, _| {
        let p = crate::names::find_page(m, str_arg(args, "page")?)?;
        Ok((
            p.id.clone(),
            p.settings.name.clone(),
            p.settings.width,
            p.settings.height,
        ))
    });
    let shot = page.and_then(|(id, name, w, h)| {
        cx.turn
            .snapshot(&id, false)
            .map(|png| (id, name, w, h, png))
            .map_err(Fail)
    });
    match shot {
        Ok((id, name, w, h, png)) => Outcome {
            text: format!("The page \"{name}\" ({w}×{h} px) as the user sees it."),
            image: Some(png),
            is_error: false,
            step: Some(Step {
                tool: "screenshot_page".into(),
                ..Step::new("Looked at page \"%1\"", &[&name]).page(&id)
            }),
        },
        Err(Fail(msg)) => Outcome {
            step: Some(Step {
                tool: "screenshot_page".into(),
                ok: false,
                ..Step::new("Not done: %1", &[&short(&msg)])
            }),
            text: msg,
            image: None,
            is_error: true,
        },
    }
}

/// The first sentence of a message, for a step's line.
fn short(msg: &str) -> String {
    let first = msg.split("; ").next().unwrap_or(msg);
    let mut s: String = first.chars().take(140).collect();
    if first.chars().count() > 140 {
        s.push('…');
    }
    s
}

/// A tool's answer: text for the agent and, for a change, a step.
pub struct Done {
    pub text: String,
    pub step: Option<Step>,
}

impl Done {
    pub fn read(text: impl Into<String>) -> Res<Self> {
        Ok(Self {
            text: text.into(),
            step: None,
        })
    }
}

/// A tool's context.
pub struct Cx<'a> {
    pub app: &'a Mutex<App>,
    pub turn: &'a dyn Turn,
}

impl Cx<'_> {
    pub fn lock(&self) -> std::sync::MutexGuard<'_, App> {
        self.app.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Reads the open project's model.
    pub fn with_model<T>(
        &self,
        f: impl FnOnce(&Model, &charted_core::session::Session) -> Res<T>,
    ) -> Res<T> {
        let app = self.lock();
        f(&self.session(&app)?.project.model, self.session(&app)?)
    }

    /// The open project, if it is the request's.
    pub fn session<'s>(&self, app: &'s App) -> Res<&'s charted_core::session::Session> {
        let s = app
            .session()
            .ok_or_else(|| Fail("no project is open".into()))?;
        if !self.turn.works_in(&s.project.dir) {
            return fail("The user has opened another project since this request; stop working.");
        }
        Ok(s)
    }

    /// Adds a schema's tables with made-up rows to the open project.
    pub fn add_schema(&self, schema: &charted_core::madeup::Schema) -> Res<AppState> {
        let state = {
            let mut app = self.lock();
            self.session(&app)?;
            app.add_schema(schema).map_err(|e| Fail(e.message))?
        };
        self.turn.changed(&state);
        Ok(state)
    }

    /// Builds changes from the current model and commits them in the request's group.
    /// `build` returns the changes and what to tell the agent and the pane.
    pub fn change(
        &self,
        build: impl FnOnce(&Model, &charted_core::session::Session) -> Res<(Vec<Change>, Done)>,
    ) -> Res<Done> {
        let state = {
            let mut app = self.lock();
            let s = self.session(&app)?;
            let (changes, done) = build(&s.project.model, s)?;
            if changes.is_empty() {
                return Ok(done);
            }
            let state = app
                .commit_grouped(self.turn.label(), changes, self.turn.group())
                .map_err(|e| Fail(e.message))?;
            (state, done)
        };
        self.turn.changed(&state.0);
        Ok(state.1)
    }
}

/// Argument helpers.
pub fn str_arg<'a>(args: &'a Value, key: &str) -> Res<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| Fail(format!("\"{key}\" is required (text)")))
}

pub fn opt_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

pub fn opt_bool(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(Value::as_bool)
}

pub fn str_list(args: &Value, key: &str) -> Vec<String> {
    match args.get(key) {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => vec![],
    }
}

pub fn action<'a>(args: &'a Value, allowed: &[&str]) -> Res<&'a str> {
    let a = str_arg(args, "action")?;
    if allowed.contains(&a) {
        Ok(a)
    } else {
        fail(format!("action is one of {}", allowed.join(", ")))
    }
}

/// A JSON schema for an object.
pub fn schema(props: Value, required: &[&str]) -> Value {
    serde_json::json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

/// DAX diagnostics as text, or None when there are none.
pub fn diagnostics(src: &str, ds: &[charted_dax::Diagnostic]) -> Option<String> {
    if ds.is_empty() {
        return None;
    }
    Some(
        ds.iter()
            .map(|d| {
                let at = src.get(d.span.start..d.span.end).unwrap_or("");
                if at.is_empty() {
                    d.message.clone()
                } else {
                    format!("{} (at \"{at}\")", d.message)
                }
            })
            .collect::<Vec<_>>()
            .join("; "),
    )
}
