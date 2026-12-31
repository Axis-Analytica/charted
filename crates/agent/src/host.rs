//! The agent's side of the running app. It owns the control socket the agent's tools are
//! served on (`$XDG_RUNTIME_DIR/charted/<pid>.sock`, for this user only; loopback TCP on
//! Windows, see `transport`), starts the
//! desktop's agent for each request, and keeps the conversation. The desktop shell and the
//! development server each make one and pass on what it pushes to the window.

use charted_compiler::steps::Query;
use charted_core::api::{App, AppState};
use charted_core::reconcile::reconcile;
use charted_core::session::Session;
use charted_model::Model;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use ts_rs::TS;

use crate::provider::{self, Launcher, Probe, Provider, Runs, SignIn, TerminalSpec, TurnSpec};
use crate::settings::UserSettings;
use crate::stream::Event;
use crate::tools::{self, Step, Turn};
use crate::transcript::{Item, Transcript, TurnRecord, TurnStatus};
use crate::transport::{self, Listener};

/// The agent's refusals as API errors; `consent` asks the window for the user's consent.
pub fn api_error(message: String) -> charted_core::ApiError {
    charted_core::ApiError {
        code: if message == "consent" {
            "consent"
        } else {
            "agent"
        }
        .into(),
        message,
        detail: None,
    }
}

/// Steps a request may take before the agent is stopped.
pub const MAX_TURNS: u32 = 40;

/// What the host tells the window.
pub enum Push {
    State(Box<AppState>),
    Agent(AgentEvent),
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum AgentEvent {
    /// A request's record changed (a step, text, a question, the end).
    Turn { turn: TurnRecord },
    /// Everything else changed (agent, data access, a new chat).
    Status { status: AgentStatus },
    /// The agent wants to see a page: draw it and answer with `Snapshot`.
    /// `plain`: without the user's own pictures, and nothing remembered from before.
    Snapshot {
        id: String,
        page: String,
        plain: bool,
    },
}

/// One agent charted can work with (a `provider::Provider`), and what the last check of it
/// found.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentInfo {
    /// The command (claude, codex, opencode …).
    pub name: String,
    pub label: String,
    /// Runs inside the Agent pane (else in a terminal).
    pub headless: bool,
    /// Models to offer ("" is the agent's own default).
    pub models: Vec<String>,
    pub installed: bool,
    /// Where its program is.
    #[ts(optional)]
    pub path: Option<String>,
    #[ts(optional)]
    pub version: Option<String>,
    pub sign_in: SignIn,
    /// Why the check couldn't finish.
    #[ts(optional)]
    pub error: Option<String>,
    /// The version and sign-in are from a check (else only whether it is installed is
    /// known).
    pub checked: bool,
    /// Requests can be sent to it: installed, and not known to be signed out.
    pub ready: bool,
    /// The vendor's own page on installing it.
    pub install_url: String,
    /// The vendor's own sign-in, as *Sign in* runs it in a terminal.
    pub sign_in_command: String,
    /// The last *Test* of it.
    #[ts(optional)]
    pub test: Option<AgentTest>,
}

/// A *Test* of an agent: one small real request that calls one of charted's tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum AgentTest {
    Running,
    Passed,
    Failed { message: String },
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentStatus {
    /// Every agent charted can work with, installed or not.
    pub agents: Vec<AgentInfo>,
    /// A check of the agents is running (`AgentRequest::Probe`).
    pub checking: bool,
    /// The one picked (else Omarchy's default agent, else the first that is ready).
    #[ts(optional)]
    pub agent: Option<String>,
    pub model: String,
    /// The user agreed to send to the picked agent's provider.
    pub consented: bool,
    /// The agent may see rows and values in this project.
    pub data: bool,
    /// The user lets the agent see the project while charted made up all its rows. Whether
    /// that is so now is the project's `allMadeUp`.
    pub made_up: bool,
    pub running: bool,
    pub turns: Vec<TurnRecord>,
    /// Queries the agent has drafted changes to, waiting for the user to apply them.
    pub draft: Vec<String>,
    /// Which draft that is: another one as soon as anything in it changes.
    #[ts(optional)]
    pub draft_id: Option<String>,
    /// The project's instructions for the agent (agent.md).
    pub instructions: String,
}

/// What the window asks of the agent.
/// What the user has open in a view other than the report, by id.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "view", rename_all = "camelCase")]
#[ts(export)]
pub enum Looking {
    Data {
        table: Option<String>,
        column: Option<String>,
    },
    Model {
        relationship: Option<String>,
    },
    Query {
        query: Option<String>,
        /// How many of its steps are applied in the preview, when that isn't all of them.
        step: Option<usize>,
        /// The editor holds changes that aren't applied, so the tools don't see them.
        unapplied: bool,
    },
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum AgentRequest {
    Status,
    /// A request, with the page and visuals the user is looking at, and what they have
    /// open in another view.
    Send {
        text: String,
        #[serde(default)]
        page: Option<String>,
        #[serde(default)]
        visuals: Vec<String>,
        #[serde(default)]
        looking: Option<Looking>,
    },
    Stop,
    /// An answer to a question (a delete).
    Answer {
        id: String,
        allow: bool,
    },
    NewChat,
    SetData {
        on: bool,
    },
    /// Whether the agent may see this project while all its rows are made up. Never more
    /// than that: real data needs `SetData`.
    SetMadeUp {
        on: bool,
    },
    SetAgent {
        agent: String,
        model: String,
    },
    Consent,
    /// Opens the agent in a terminal with charted's tools (agents that can't run here).
    OpenTerminal {
        text: String,
    },
    /// Applies the agent's query draft: the data reloads, and undo starts afresh. `id`: the
    /// one the user was shown (`AgentStatus::draft_id`); any other is refused.
    ApplyDraft {
        id: String,
    },
    DiscardDraft {
        id: String,
    },
    /// Replaces the project's instructions for the agent (agent.md).
    SetInstructions {
        text: String,
    },
    /// A page the agent asked to see, drawn (a base64 PNG), or why it couldn't be.
    Snapshot {
        id: String,
        #[serde(default)]
        png: Option<String>,
        #[serde(default)]
        error: Option<String>,
    },
    /// Checks which agents are installed and signed in, off this request: the answer
    /// says `checking`, and a status follows when it is done. A check from the last
    /// while is kept unless `fresh` (*Check again*), which also reads PATH anew.
    Probe {
        #[serde(default)]
        fresh: bool,
    },
    /// Opens the vendor's own sign-in for `agent` in a terminal. charted sees none of it.
    SignIn {
        agent: String,
    },
    /// Sends `agent` one small real request that calls one read-only tool of charted's
    /// (nothing of the project's goes with it). The result arrives in its `AgentInfo`.
    Test {
        agent: String,
    },
}

/// Runs `cmd` in a new terminal window, in `dir`. On Linux in Omarchy's terminal for
/// agents (not Omarchy's default agent, which omarchy-agent-prompt would start), else the
/// desktop's default terminal.
#[cfg(target_os = "linux")]
fn open_terminal(cmd: &[String], dir: &Path) -> std::io::Result<()> {
    let mut launch = if charted_core::os::find_program("omarchy-launch-tui").is_some() {
        let mut c = Command::new("omarchy-launch-tui");
        c.arg("--app-id=org.omarchy.agent");
        c
    } else {
        let mut c = Command::new("xdg-terminal-exec");
        c.arg("-e");
        c
    };
    launch.args(cmd).current_dir(dir).spawn().map(drop)
}

/// On macOS in Terminal, through a script it opens (Terminal takes no command line).
#[cfg(target_os = "macos")]
fn open_terminal(cmd: &[String], dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let line: Vec<String> = cmd.iter().map(|a| quote(a)).collect();
    let script = dir.join("charted-agent.command");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\ncd {} && exec {}\n",
            quote(&dir.display().to_string()),
            line.join(" ")
        ),
    )?;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))?;
    Command::new("open")
        .args(["-a", "Terminal"])
        .arg(&script)
        .spawn()
        .map(drop)
}

/// On Windows in a console window of its own (Windows Terminal, where it is the default).
#[cfg(windows)]
fn open_terminal(cmd: &[String], dir: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let (first, rest) = cmd
        .split_first()
        .ok_or_else(|| std::io::Error::other("no command"))?;
    provider::program(first)
        .args(rest)
        .current_dir(dir)
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .map(drop)
}

/// Runs `cmd` in a new terminal window, or hands it to `CHARTED_AGENT_TERMINAL` (the
/// tests' stand-in for a terminal). With a stand-in agent no real terminal opens.
fn launch_terminal(cmd: &[String], dir: &Path) -> std::io::Result<()> {
    let stand_in: Vec<String> = std::env::var("CHARTED_AGENT_TERMINAL")
        .map(|v| v.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();
    if let Some((first, rest)) = stand_in.split_first() {
        return Command::new(first)
            .args(rest)
            .args(cmd)
            .current_dir(dir)
            .stdin(Stdio::null())
            .spawn()
            .map(drop);
    }
    if Launcher::from_env().faked() {
        return Err(std::io::Error::other("a test doesn't open a terminal"));
    }
    open_terminal(cmd, dir)
}

/// How long a check of the agents is kept before one that isn't `fresh` runs again.
const PROBE_KEPT: Duration = Duration::from_secs(30);

/// How long a *Test* may take.
const TEST_WAIT: Duration = Duration::from_secs(120);

/// The read-only tool a *Test* calls: the visual catalog, which holds nothing of the
/// user's.
const TEST_TOOL: &str = "list_visual_types";

const TEST_PROMPT: &str = "This is a connection test from charted's AI setup. Call the tool list_visual_types once with the type \"card\", then reply with the single word OK. Do nothing else.";

/// Omarchy's default agent, when one is set.
#[cfg(target_os = "linux")]
fn omarchy_default() -> Option<String> {
    charted_core::os::find_program("omarchy-default-agent")?;
    let out = Command::new("omarchy-default-agent").output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

#[cfg(not(target_os = "linux"))]
fn omarchy_default() -> Option<String> {
    None
}

struct Running {
    turn: String,
    child: Arc<Mutex<Child>>,
    stopped: bool,
}

struct Inner {
    /// Live tokens and the turn each belongs to.
    tokens: HashMap<String, Arc<TurnCtx>>,
    running: Option<Running>,
    /// The project the transcript is for, and it.
    chat: Option<(PathBuf, Transcript)>,
    /// Files written with a terminal agent's token, removed when charted closes.
    token_files: Vec<PathBuf>,
    /// Questions waiting for the user.
    pending: HashMap<String, Sender<bool>>,
    /// Pages the agent asked to see, waiting for the window to draw them.
    snapshots: HashMap<String, Sender<Result<String, String>>>,
    /// The agent's drafted queries, by the folder of the project they're for.
    drafts: HashMap<PathBuf, Draft>,
    /// What the last check of the agents found, by provider, and when it ended.
    probes: HashMap<&'static str, Probe>,
    checked_at: Option<Instant>,
    checking: bool,
    /// The last test of each agent, and the one running.
    tests: HashMap<String, AgentTest>,
    testing: Option<Arc<Mutex<Child>>>,
}

/// Query changes the agent drafted, waiting for the user to apply them.
#[derive(Clone)]
struct Draft {
    /// Its own, and another after every change.
    id: String,
    /// The project's queries as they were when it was made.
    base: Vec<Query>,
    queries: Vec<Query>,
}

/// The user answers about a draft that isn't the one they were shown.
const CHANGED: &str = "the agent changed its draft meanwhile, so nothing was done. Look at what it holds now and choose again.";

/// The project's queries as they are now with what the draft changed in them. The user can
/// have changed queries since the draft was made: theirs stay, and a query both changed is
/// an error (its name), never one of the two.
fn rebased(d: &Draft, s: &Session) -> Result<Vec<Query>, String> {
    let p = &s.project;
    let sources: Vec<String> = p.model.tables.iter().map(|t| t.source.clone()).collect();
    reconcile(&d.base, &d.queries, &p.queries, &sources).map_err(|c| c.query)
}

pub struct Host {
    app: Arc<Mutex<App>>,
    emit: Box<dyn Fn(Push) + Send + Sync>,
    socket: String,
    inner: Mutex<Inner>,
    me: Weak<Host>,
}

/// A request's context for the tools it calls.
pub struct TurnCtx {
    host: Weak<Host>,
    turn: String,
    group: String,
    label: String,
    /// Turning "Let the agent see data" off ends it for live requests too.
    data: AtomicBool,
    /// The same for a project of made-up rows.
    made_up: AtomicBool,
    /// The project the request was made in; its tools work on no other.
    project: Option<PathBuf>,
    /// The one tool this request may use (a *Test*), and whether it has.
    only: Option<&'static str>,
    called: AtomicBool,
    /// The project's queries as a tool last read them, to draft changes to, and the draft
    /// there was then.
    read: Mutex<Option<(Vec<Query>, Option<String>)>>,
}

impl Turn for TurnCtx {
    fn group(&self) -> &str {
        &self.group
    }
    fn label(&self) -> &str {
        &self.label
    }
    fn data(&self) -> bool {
        self.data.load(Ordering::Relaxed)
    }
    fn made_up(&self) -> bool {
        self.made_up.load(Ordering::Relaxed)
    }
    fn confirm(&self, what: &str) -> bool {
        let Some(host) = self.host.upgrade() else {
            return false;
        };
        let id = uuid::Uuid::new_v4().to_string();
        let (tx, rx) = channel();
        host.lock().pending.insert(id.clone(), tx);
        host.record(
            &self.turn,
            Item::Confirm {
                id: id.clone(),
                what: what.into(),
                answer: None,
            },
        );
        let allow = rx.recv().unwrap_or(false);
        host.update_turn(&self.turn, |t| {
            for item in &mut t.items {
                if let Item::Confirm { id: i, answer, .. } = item
                    && *i == id
                {
                    *answer = Some(allow);
                }
            }
        });
        allow
    }
    fn snapshot(&self, page: &str, plain: bool) -> Result<String, String> {
        let host = self.host.upgrade().ok_or("charted is closing")?;
        let id = uuid::Uuid::new_v4().to_string();
        let (tx, rx) = channel();
        host.lock().snapshots.insert(id.clone(), tx);
        (host.emit)(Push::Agent(AgentEvent::Snapshot {
            id: id.clone(),
            page: page.into(),
            plain,
        }));
        let got = rx.recv_timeout(std::time::Duration::from_secs(30));
        host.lock().snapshots.remove(&id);
        match got {
            Ok(r) => r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                Err("the window didn't draw the page in time".into())
            }
            Err(_) => Err("the request was stopped".into()),
        }
    }
    fn changed(&self, state: &AppState) {
        if let Some(host) = self.host.upgrade() {
            (host.emit)(Push::State(Box::new(state.clone())));
        }
    }
    fn works_in(&self, project: &Path) -> bool {
        self.project.as_deref().is_none_or(|p| p == project)
    }
    fn draft(&self) -> Option<Vec<Query>> {
        let host = self.host.upgrade()?;
        let app = host.app();
        let s = app.session().filter(|s| self.works_in(&s.project.dir))?;
        let draft = host.lock().drafts.get(&s.project.dir).cloned();
        let now = s.project.queries.clone();
        let mut read = self.read.lock().unwrap_or_else(|p| p.into_inner());
        let Some(d) = draft else {
            *read = Some((now, None));
            return None;
        };
        let id = Some(d.id.clone());
        // On top of what the user applied meanwhile. Where that can't be, the draft is
        // shown as it is, and applying it says why it can't be applied.
        match rebased(&d, s) {
            Ok(q) => {
                *read = Some((now, id));
                Some(q)
            }
            Err(_) => {
                *read = Some((d.base, id));
                Some(d.queries)
            }
        }
    }
    fn set_draft(&self, queries: Option<Vec<Query>>) -> Result<(), String> {
        let host = self.host.upgrade().ok_or("charted is closing")?;
        let read = (self.read.lock().unwrap_or_else(|p| p.into_inner())).take();
        // For the project the request was made in, whatever is open by now, and on what was
        // read there: without either there is nothing to draft on.
        let dir = self.project.as_ref().ok_or("no project is open")?;
        {
            let mut inner = host.lock();
            // Stopped while the tool was at work: the user is done with it.
            if !inner.tokens.values().any(|c| c.turn == self.turn) {
                return Err("the request was stopped".into());
            }
            match queries {
                None => {
                    inner.drafts.remove(dir);
                }
                Some(queries) => {
                    let (base, on) = read.ok_or("read the queries first")?;
                    // The user discarded or applied it meanwhile, or another agent changed
                    // it: this would bring back the old one or lose the other's.
                    if inner.drafts.get(dir).map(|d| &d.id) != on.as_ref() {
                        return Err("the draft was changed, applied or discarded while you worked on it, so this change wasn't made; look at the queries again (describe_queries)".into());
                    }
                    let id = uuid::Uuid::new_v4().to_string();
                    let draft = Draft { id, base, queries };
                    inner.drafts.insert(dir.clone(), draft);
                }
            }
        }
        host.push_status();
        Ok(())
    }
}

/// The page the user is on and the visuals they selected.
fn on_page(m: &Model, page: &str, visuals: &[String]) -> Option<(String, String)> {
    let p = m.report.page(page)?;
    let shown: Vec<String> = visuals
        .iter()
        .filter_map(|id| p.visual(id))
        .map(|v| {
            format!(
                "\"{}\" ({}, id {})",
                charted_core::visualq::visual_title(m, v),
                v.visual_type,
                v.id
            )
        })
        .collect();
    let mut agent = format!(
        "The user is on the page \"{}\" (id {}).",
        p.settings.name, p.id
    );
    if !shown.is_empty() {
        agent.push_str(&format!(" Selected: {}.", shown.join(", ")));
    }
    let user = if shown.is_empty() {
        p.settings.name.clone()
    } else {
        format!("{} · {}", p.settings.name, shown.len())
    };
    Some((agent, user))
}

/// What the user has open in the Data, Model or Transform data view. Names only: this goes
/// to the agent whether or not it may see data.
fn in_view(m: &Model, queries: &[Query], looking: &Looking) -> (String, String) {
    let table = |id: &str| m.tables.iter().find(|t| t.id == id);
    match looking {
        Looking::Data { table: t, column } => {
            let Some(t) = t.as_deref().and_then(table) else {
                return ("The user is in the Data view.".into(), "Data view".into());
            };
            let c = (column.as_deref()).and_then(|id| t.columns.iter().find(|c| c.id == id));
            let mut agent = format!("The user is in the Data view, on the table '{}'.", t.name);
            let mut user = t.name.clone();
            if let Some(c) = c {
                agent.push_str(&format!(" Selected: the column '{}'[{}].", t.name, c.name));
                user.push_str(&format!(" · {}", c.name));
            }
            (agent, user)
        }
        Looking::Model { relationship } => {
            let mut agent =
                "The user is in the Model view (the diagram of tables and relationships)."
                    .to_string();
            let end = |t: &str, c: &str| {
                let t = table(t)?;
                let c = t.columns.iter().find(|x| x.id == c)?;
                Some(format!("'{}'[{}]", t.name, c.name))
            };
            let name = (relationship.as_deref())
                .and_then(|id| m.relationships.iter().find(|r| r.id == id))
                .and_then(|r| {
                    let from = end(&r.from_table, &r.from_column)?;
                    Some(format!("{from} → {}", end(&r.to_table, &r.to_column)?))
                });
            let Some(name) = name else {
                return (agent, "Model view".into());
            };
            agent.push_str(&format!(" Selected: the relationship {name}."));
            (agent, name.replace('\'', ""))
        }
        Looking::Query {
            query,
            step,
            unapplied,
        } => {
            let mut agent = "The user is in Transform data".to_string();
            let mut user = "Transform data".to_string();
            match (query.as_deref()).map(|id| queries.iter().find(|q| q.id == id)) {
                Some(Some(q)) => {
                    agent.push_str(&format!(", on the query \"{}\".", q.name));
                    user = q.name.clone();
                    match step {
                        Some(0) => agent.push_str(" Its source is selected, before any step."),
                        Some(n) if *n <= q.steps.len() => agent.push_str(&format!(
                            " Selected: step {n} of {} (index {}).",
                            q.steps.len(),
                            n - 1
                        )),
                        _ => {}
                    }
                }
                Some(None) => agent
                    .push_str(", on a new query that isn't applied, so your tools can't see it."),
                None => agent.push('.'),
            }
            if *unapplied {
                agent.push_str(" The editor has changes of theirs that aren't applied: your tools show the queries without them, and a draft of yours can be applied only after they apply (Close & Apply) or discard those.");
            }
            (agent, user)
        }
    }
}

fn runtime_dir(state_dir: &Path) -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(d) => PathBuf::from(d).join("charted"),
        None => state_dir.join("run"),
    }
}

/// Compares every byte, so the time taken says nothing about where they differ.
fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// Where the agent for `project` runs: in charted's state folder, never in the project,
/// so nothing that came with a project (an agent's settings and hooks, CLAUDE.md) is
/// picked up, and no token is written into a folder that gets shared.
fn agent_home(state_dir: &Path, project: &Path) -> PathBuf {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in crate::settings::project_key(project).bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    state_dir.join("agent-work").join(format!("{h:016x}"))
}

/// The conversation to go on with in `work`. An agent finds its conversations by the
/// folder it ran in. Where that isn't there (the project was moved, or charted's own folder
/// was) it starts a new one; asked for the old one, it would fail at every request.
fn conversation(session: Option<&String>, work: &Path) -> Option<String> {
    session
        .filter(|s| work.is_dir() && provider::plain_id(s))
        .cloned()
}

/// Writes a file only this user can read (it holds a token).
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let _ = std::fs::remove_file(path);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(text.as_bytes())
}

fn token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

impl Host {
    fn new(
        app: Arc<Mutex<App>>,
        emit: impl Fn(Push) + Send + Sync + 'static,
        socket: String,
    ) -> Arc<Host> {
        Arc::new_cyclic(|me| Host {
            app,
            emit: Box::new(emit),
            socket,
            inner: Mutex::new(Inner {
                tokens: HashMap::new(),
                running: None,
                chat: None,
                token_files: Vec::new(),
                pending: HashMap::new(),
                snapshots: HashMap::new(),
                drafts: HashMap::new(),
                probes: HashMap::new(),
                checked_at: None,
                checking: false,
                tests: HashMap::new(),
                testing: None,
            }),
            me: me.clone(),
        })
    }

    /// Starts the control socket. `emit` passes what the host pushes to the window.
    pub fn start(
        app: Arc<Mutex<App>>,
        emit: impl Fn(Push) + Send + Sync + 'static,
    ) -> std::io::Result<Arc<Host>> {
        let state_dir = app
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .state_dir()
            .to_path_buf();
        let listener = Listener::bind(&runtime_dir(&state_dir))?;
        let socket = listener.address.clone();
        let host = Self::new(app, emit, socket);
        let weak = Arc::downgrade(&host);
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                let Some(h) = weak.upgrade() else { break };
                std::thread::spawn(move || h.serve(conn));
            }
        });
        Ok(host)
    }

    /// Where `charted mcp --socket` connects: a socket path, or `127.0.0.1:port`.
    pub fn socket(&self) -> &str {
        &self.socket
    }

    /// Stops the agent and removes the socket (the app is closing).
    pub fn shutdown(&self) {
        self.stop();
        let testing = self.lock().testing.take();
        if let Some(child) = testing {
            self.kill(&child);
        }
        {
            let mut inner = self.lock();
            inner.tokens.clear();
            for f in inner.token_files.drain(..) {
                let _ = std::fs::remove_file(f);
            }
        }
        transport::remove(&self.socket);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn app(&self) -> std::sync::MutexGuard<'_, App> {
        self.app.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn project_dir(&self) -> Option<PathBuf> {
        self.app().session().map(|s| s.project.dir.clone())
    }

    fn state_dir(&self) -> PathBuf {
        self.app().state_dir().to_path_buf()
    }

    /// Runs `f` on the open project's transcript (loaded when the project changed).
    fn with_chat<T>(&self, f: impl FnOnce(&mut Transcript) -> T) -> Option<T> {
        let dir = self.project_dir()?;
        let mut inner = self.lock();
        if inner.chat.as_ref().is_none_or(|(d, _)| *d != dir) {
            inner.chat = Some((dir.clone(), Transcript::load(&dir)));
        }
        let (d, chat) = inner.chat.as_mut().expect("loaded");
        let out = f(chat);
        chat.save(d);
        Some(out)
    }

    fn update_turn(&self, turn: &str, f: impl FnOnce(&mut TurnRecord)) {
        let record = self
            .with_chat(|c| {
                let t = c.turns.iter_mut().find(|t| t.id == turn)?;
                f(t);
                Some(t.clone())
            })
            .flatten();
        if let Some(turn) = record {
            (self.emit)(Push::Agent(AgentEvent::Turn { turn }));
        }
    }

    fn record(&self, turn: &str, item: Item) {
        self.update_turn(turn, |t| t.items.push(item));
    }

    /// Every agent, with what is known of it. Whether a program is there is looked up
    /// each time (so one installed a moment ago shows); its version and sign-in are the
    /// last check's, while that was of the same program.
    fn agents(&self) -> Vec<AgentInfo> {
        let launch = Launcher::from_env();
        let (probes, tests) = {
            let inner = self.lock();
            (inner.probes.clone(), inner.tests.clone())
        };
        provider::all()
            .into_iter()
            .map(|p| {
                let cached = probes.get(p.id());
                let found = launch.find(p.id());
                let (probe, checked) = match (found, cached) {
                    // A stand-in's check says what is installed.
                    (_, Some(c)) if launch.faked() => (c.clone(), true),
                    // Before a stand-in's first check, only the stand-in agent is there.
                    (Some(_), None) if launch.faked() && p.id() != provider::STAND_IN => {
                        (Probe::missing(p), false)
                    }
                    (None, _) => (Probe::missing(p), cached.is_some()),
                    (Some(path), Some(c)) if c.path.as_ref() == Some(&path) => (c.clone(), true),
                    (Some(path), _) => {
                        let path = (!launch.faked()).then_some(path);
                        (Probe::found(p, path), false)
                    }
                };
                AgentInfo {
                    name: p.id().into(),
                    label: p.label().into(),
                    headless: p.runs() == Runs::Pane,
                    models: p.models(),
                    ready: probe.ready(),
                    installed: probe.installed,
                    path: probe.path.map(|p| p.display().to_string()),
                    version: probe.version,
                    sign_in: probe.sign_in,
                    error: probe.error,
                    checked,
                    install_url: p.install_url().into(),
                    sign_in_command: probe.sign_in_command.join(" "),
                    test: tests.get(p.id()).cloned(),
                }
            })
            .collect()
    }

    pub fn status(&self) -> AgentStatus {
        let user = UserSettings::load(&self.state_dir());
        // Read before the agents: a check that ends between the two must not leave
        // "not checking" beside what was known before it (a status saying it is still
        // checking, beside the new results, is followed by another).
        let (running, checking) = {
            let inner = self.lock();
            (inner.running.is_some(), inner.checking)
        };
        let agents = self.agents();
        let installed = |a: &String| agents.iter().any(|x| &x.name == a && x.installed);
        let agent = user
            .agent
            .clone()
            .filter(installed)
            .or_else(|| omarchy_default().filter(installed))
            .or_else(|| agents.iter().find(|a| a.ready).map(|a| a.name.clone()))
            .or_else(|| agents.iter().find(|a| a.installed).map(|a| a.name.clone()));
        let data = self.project_dir().is_some_and(|d| user.sees_data(&d));
        let made_up = self.project_dir().is_some_and(|d| user.sees_made_up(&d));
        let (draft, draft_id) = self.drafted().unzip();
        let instructions = self
            .project_dir()
            .map(|d| crate::settings::instructions(&d))
            .unwrap_or_default();
        let turns = self.with_chat(|c| c.turns.clone()).unwrap_or_default();
        AgentStatus {
            model: agent
                .as_ref()
                .and_then(|a| user.models.get(a).cloned())
                .unwrap_or_default(),
            consented: agent.as_ref().is_some_and(|a| user.consent.contains_key(a)),
            agent,
            agents,
            checking,
            data,
            made_up,
            running,
            turns,
            draft: draft.unwrap_or_default(),
            draft_id,
            instructions,
        }
    }

    /// The names of the queries the open project's draft changes, and which draft it is.
    fn drafted(&self) -> Option<(Vec<String>, String)> {
        let (dir, now) = self.queries()?;
        let d = self.lock().drafts.get(&dir).cloned()?;
        let names = (d.queries.iter())
            .filter(|q| !d.base.contains(q) && !now.contains(q))
            .map(|q| q.name.clone())
            .collect();
        Some((names, d.id))
    }

    /// Forgets that very draft, and no newer one. False when it isn't there any more.
    fn drop_draft(&self, dir: &Path, id: &str) -> bool {
        let mut inner = self.lock();
        let there = inner.drafts.get(dir).is_some_and(|d| d.id == id);
        if there {
            inner.drafts.remove(dir);
        }
        there
    }

    /// The open project's folder and queries.
    fn queries(&self) -> Option<(PathBuf, Vec<Query>)> {
        let app = self.app();
        let p = &app.session()?.project;
        Some((p.dir.clone(), p.queries.clone()))
    }
    fn push_status(&self) -> AgentStatus {
        let s = self.status();
        (self.emit)(Push::Agent(AgentEvent::Status { status: s.clone() }));
        s
    }

    /// Handles a request from the window.
    pub fn handle(&self, req: AgentRequest) -> Result<AgentStatus, String> {
        match req {
            AgentRequest::Status => {}
            AgentRequest::Send {
                text,
                page,
                visuals,
                looking,
            } => self.send(&text, page.as_deref(), &visuals, looking.as_ref())?,
            AgentRequest::Stop => self.stop(),
            AgentRequest::Answer { id, allow } => {
                if let Some(tx) = self.lock().pending.remove(&id) {
                    let _ = tx.send(allow);
                }
            }
            AgentRequest::NewChat => {
                if self.lock().running.is_some() {
                    return Err("stop the agent first".into());
                }
                self.with_chat(|c| *c = Transcript::default());
            }
            AgentRequest::SetData { on } => {
                let dir = self.project_dir().ok_or("no project is open")?;
                let sd = self.state_dir();
                let mut u = UserSettings::load(&sd);
                u.set_data(&dir, on);
                u.save(&sd);
                if !on {
                    for c in self.lock().tokens.values() {
                        c.data.store(false, Ordering::Relaxed);
                    }
                }
            }
            AgentRequest::SetMadeUp { on } => {
                let dir = self.project_dir().ok_or("no project is open")?;
                let sd = self.state_dir();
                let mut u = UserSettings::load(&sd);
                u.set_made_up(&dir, on);
                u.save(&sd);
                if !on {
                    for c in self.lock().tokens.values() {
                        c.made_up.store(false, Ordering::Relaxed);
                    }
                }
            }
            AgentRequest::SetAgent { agent, model } => {
                let sd = self.state_dir();
                let mut u = UserSettings::load(&sd);
                if model.is_empty() {
                    u.models.remove(&agent);
                } else {
                    u.models.insert(agent.clone(), model);
                }
                u.agent = Some(agent);
                u.save(&sd);
            }
            AgentRequest::Consent => {
                let sd = self.state_dir();
                let mut u = UserSettings::load(&sd);
                let agent = self.status().agent.ok_or("no agent is installed")?;
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                u.consent.insert(agent, now);
                u.save(&sd);
            }
            AgentRequest::OpenTerminal { text } => self.open_terminal(&text)?,
            AgentRequest::ApplyDraft { id } => {
                if self.lock().running.is_some() {
                    return Err("wait for the agent to finish".into());
                }
                // One lock from reading the project's queries until they are replaced.
                let mut app = self.app();
                let s = app.session().ok_or("no project is open")?;
                let dir = s.project.dir.clone();
                let d =
                    (self.lock().drafts.get(&dir).cloned()).ok_or("there's no draft to apply")?;
                if d.id != id {
                    return Err(CHANGED.into());
                }
                let queries = rebased(&d, s).map_err(|name| {
                    format!("\"{name}\" has changed since the agent drafted its changes. Discard them and ask again.")
                })?;
                let state = app
                    .handle(charted_core::Request::ApplyQueries {
                        queries,
                        base: None,
                    })
                    .map_err(|e| e.message)?;
                drop(app);
                self.drop_draft(&dir, &id);
                (self.emit)(Push::State(Box::new(state)));
            }
            AgentRequest::DiscardDraft { id } => {
                let dir = self.project_dir().ok_or("no project is open")?;
                if !self.drop_draft(&dir, &id) {
                    return Err(CHANGED.into());
                }
            }
            AgentRequest::Snapshot { id, png, error } => {
                if let Some(tx) = self.lock().snapshots.remove(&id) {
                    let _ = tx.send(png.ok_or_else(|| {
                        error.unwrap_or_else(|| "the page couldn't be drawn".into())
                    }));
                }
            }
            AgentRequest::SetInstructions { text } => {
                let dir = self.project_dir().ok_or("open a project first")?;
                crate::settings::set_instructions(&dir, &text)?;
            }
            AgentRequest::Probe { fresh } => self.probe(fresh),
            AgentRequest::SignIn { agent } => self.sign_in(&agent)?,
            AgentRequest::Test { agent } => self.test(&agent)?,
        }
        Ok(self.push_status())
    }

    fn new_turn(&self, label: &str, data: bool, turn: &str) -> (String, Arc<TurnCtx>) {
        self.new_turn_with(label, data, turn, None)
    }

    fn new_turn_with(
        &self,
        label: &str,
        data: bool,
        turn: &str,
        only: Option<&'static str>,
    ) -> (String, Arc<TurnCtx>) {
        let t = token();
        let project = self.project_dir();
        let made_up = (project.as_ref())
            .is_some_and(|d| UserSettings::load(&self.state_dir()).sees_made_up(d));
        let ctx = Arc::new(TurnCtx {
            host: self.me.clone(),
            turn: turn.into(),
            group: turn.into(),
            label: label.into(),
            data: AtomicBool::new(data),
            made_up: AtomicBool::new(made_up),
            project,
            only,
            called: AtomicBool::new(false),
            read: Mutex::new(None),
        });
        self.lock().tokens.insert(t.clone(), ctx.clone());
        (t, ctx)
    }

    /// What the user is looking at, in words for the agent and in short for the pane.
    fn context(
        &self,
        page: Option<&str>,
        visuals: &[String],
        looking: Option<&Looking>,
    ) -> Option<(String, String)> {
        let app = self.app();
        let project = &app.session()?.project;
        let page = page.and_then(|p| on_page(&project.model, p, visuals));
        let open = looking.map(|l| in_view(&project.model, &project.queries, l));
        match (page, open) {
            (Some(p), Some(o)) => Some((
                format!("{} Beside the report: {}", p.0, o.0),
                format!("{} · {}", p.1, o.1),
            )),
            (p, o) => p.or(o),
        }
    }

    fn send(
        &self,
        text: &str,
        page: Option<&str>,
        visuals: &[String],
        looking: Option<&Looking>,
    ) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("type a request".into());
        }
        let dir = self.project_dir().ok_or("open a project first")?;
        if self.lock().running.is_some() {
            return Err("the agent is still working on the last request".into());
        }
        let status = self.status();
        let agent = status.agent.clone().ok_or("no agent is installed")?;
        if !status.consented {
            return Err("consent".into());
        }
        let p = provider::get(&agent)
            .filter(|p| {
                status
                    .agents
                    .iter()
                    .any(|a| a.name == p.id() && a.installed)
            })
            .ok_or("that agent isn't installed")?;
        if p.runs() != Runs::Pane {
            return Err(format!(
                "{} runs in a terminal; use Open in terminal",
                p.label()
            ));
        }
        let first = text.lines().next().unwrap_or(text);
        let short: String = first.chars().take(48).collect();
        let label = format!(
            "Agent: {}{}",
            short,
            if first.chars().count() > 48 {
                "…"
            } else {
                ""
            }
        );
        let turn_id = uuid::Uuid::new_v4().to_string();
        let ctx = self.context(page, visuals, looking);
        let record = TurnRecord {
            id: turn_id.clone(),
            group: turn_id.clone(),
            request: text.into(),
            context: ctx.as_ref().map(|c| c.1.clone()),
            agent: agent.clone(),
            model: (!status.model.is_empty()).then(|| status.model.clone()),
            status: TurnStatus::Running,
            cost_usd: None,
            items: vec![],
        };
        let work = agent_home(&self.state_dir(), &dir).join("work");
        let session = self.with_chat(|c| {
            c.turns.push(record.clone());
            conversation(c.sessions.get(&agent), &work)
        });
        let (tok, _) = self.new_turn(&label, status.data, &turn_id);
        let mut prompt = match &ctx {
            Some((c, _)) => format!("{text}\n\n({c})"),
            None => text.to_string(),
        };
        // Read every request, so edits apply to a resumed conversation too.
        let instructions = crate::settings::instructions(&dir);
        if !instructions.trim().is_empty() {
            prompt.push_str(&format!(
                "\n\nThe project's instructions (agent.md, from the user; follow them):\n{}",
                instructions.trim()
            ));
        }
        let started = self
            .command(p, &status.model, session.flatten(), &tok, &work)
            .and_then(|mut cmd| {
                cmd.stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .map_err(|e| format!("couldn't start {agent}: {e}"))
            });
        let mut child = match started {
            Ok(c) => c,
            Err(e) => {
                self.lock().tokens.remove(&tok);
                return Err(e);
            }
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(prompt.as_bytes());
        }
        let stdout = child.stdout.take().expect("piped");
        let stderr = child.stderr.take().expect("piped");
        let child = Arc::new(Mutex::new(child));
        self.lock().running = Some(Running {
            turn: turn_id.clone(),
            child: child.clone(),
            stopped: false,
        });
        (self.emit)(Push::Agent(AgentEvent::Turn { turn: record }));
        let me = self.me.clone();
        let err_tail = Arc::new(Mutex::new(String::new()));
        {
            let tail = err_tail.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    let mut t = tail.lock().unwrap_or_else(|p| p.into_inner());
                    t.push_str(&line);
                    t.push('\n');
                    if t.len() > 4000 {
                        let cut = t.len() - 2000;
                        let at = t.ceil_char_boundary(cut);
                        *t = t[at..].to_string();
                    }
                }
            });
        }
        std::thread::spawn(move || {
            let mut finished: Option<(bool, Option<String>)> = None;
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Some(h) = me.upgrade() else { return };
                for ev in p.parse(&line) {
                    match ev {
                        Event::Session(s) => {
                            h.with_chat(|c| c.sessions.insert(agent.clone(), s));
                        }
                        Event::Text(t) => h.record(&turn_id, Item::Text { text: t }),
                        Event::Cost(c) => h.update_turn(&turn_id, |t| t.cost_usd = Some(c)),
                        Event::Forbidden(tool) => {
                            h.record(
                                &turn_id,
                                Item::Error {
                                    message: format!("{agent} offered its own tool {tool}, which could read files; charted stopped it."),
                                },
                            );
                            h.kill(&child);
                        }
                        Event::Finished { ok, message } => finished = Some((ok, message)),
                    }
                }
            }
            let code = child.lock().unwrap_or_else(|p| p.into_inner()).wait().ok();
            let Some(h) = me.upgrade() else { return };
            let stopped = {
                let mut inner = h.lock();
                inner.tokens.retain(|_, c| c.turn != turn_id);
                let stopped = inner.running.as_ref().is_some_and(|r| r.stopped);
                inner.running = None;
                stopped
            };
            let status = match (&finished, stopped) {
                (_, true) => TurnStatus::Stopped,
                (Some((true, _)), _) => TurnStatus::Done,
                _ => TurnStatus::Failed,
            };
            let message = match (&finished, status) {
                (Some((false, Some(m))), TurnStatus::Failed) => Some(m.clone()),
                (None, TurnStatus::Failed) => {
                    let tail = err_tail
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .trim()
                        .to_string();
                    Some(match tail.lines().last() {
                        Some(l) => format!("{agent} stopped: {l}"),
                        None => format!(
                            "{agent} stopped ({})",
                            code.map_or("no exit code".into(), |c| c.to_string())
                        ),
                    })
                }
                _ => None,
            };
            h.update_turn(&turn_id, |t| {
                t.status = status;
                if let Some(m) = message {
                    t.items.push(Item::Error { message: m });
                }
            });
            h.push_status();
        });
        Ok(())
    }

    /// The command that runs `p` for one request, in `work`.
    fn command(
        &self,
        p: &dyn Provider,
        model: &str,
        session: Option<String>,
        tok: &str,
        work: &Path,
    ) -> Result<Command, String> {
        std::fs::create_dir_all(work).map_err(|e| e.to_string())?;
        let exe = std::env::var_os("CHARTED_AGENT_MCP")
            .map(PathBuf::from)
            .or_else(|| std::env::current_exe().ok())
            .ok_or("can't find charted's own program")?;
        let mcp_args = vec![
            "mcp".to_string(),
            "--socket".to_string(),
            self.socket.clone(),
        ];
        let launch = Launcher::from_env();
        let program = match &launch.stand_in {
            Some(words) if p.id() == provider::STAND_IN => {
                let mut c = Command::new(&words[0]);
                c.args(&words[1..]);
                provider::prepare(&mut c, p);
                c
            }
            // With a stand-in, nothing real starts.
            _ if launch.faked() => return Err(format!("{} can't run in a test", p.label())),
            _ => launch.program(p),
        };
        let mut cmd = p.turn(
            program,
            &TurnSpec {
                exe: &exe,
                mcp_args: &mcp_args,
                token: tok,
                model,
                // Only an id goes on the command line, never an option in its place.
                session: session.as_deref().filter(|s| provider::plain_id(s)),
                prompt: include_str!("prompt.md"),
            },
        )?;
        cmd.current_dir(work);
        // Its own process group, so Stop reaches everything it started.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW: no console window flashes up.
            cmd.creation_flags(0x0000_0200 | 0x0800_0000);
        }
        Ok(cmd)
    }

    #[cfg(windows)]
    fn kill(&self, child: &Arc<Mutex<Child>>) {
        use std::os::windows::process::CommandExt;
        let pid = child.lock().unwrap_or_else(|p| p.into_inner()).id();
        // The whole tree: the agent and the tools it started.
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(0x0800_0000)
            .status();
    }

    #[cfg(unix)]
    fn kill(&self, child: &Arc<Mutex<Child>>) {
        let pid = child.lock().unwrap_or_else(|p| p.into_inner()).id() as i32;
        // SAFETY: signals the agent's own process group.
        unsafe { libc::kill(-pid, libc::SIGTERM) };
        let child = child.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(3));
            if let Ok(None) = child.lock().unwrap_or_else(|p| p.into_inner()).try_wait() {
                // SAFETY: as above.
                unsafe { libc::kill(-pid, libc::SIGKILL) };
            }
        });
    }

    /// Stops the running request: its tools stop answering, questions are answered no,
    /// and the agent is ended.
    pub fn stop(&self) {
        let child = {
            let mut inner = self.lock();
            let Some(r) = inner.running.as_mut() else {
                return;
            };
            r.stopped = true;
            let turn = r.turn.clone();
            let child = r.child.clone();
            inner.tokens.retain(|_, c| c.turn != turn);
            for (_, tx) in inner.pending.drain() {
                let _ = tx.send(false);
            }
            inner.snapshots.clear();
            child
        };
        self.kill(&child);
    }

    fn open_terminal(&self, text: &str) -> Result<(), String> {
        let status = self.status();
        let agent = status.agent.clone().ok_or("no agent is installed")?;
        let dir = self.project_dir().ok_or("open a project first")?;
        let turn = uuid::Uuid::new_v4().to_string();
        let (tok, _) = self.new_turn("Agent (terminal)", status.data, &turn);
        let opened = self.start_terminal(text, &agent, &dir, &turn, &tok);
        if opened.is_err() {
            self.lock().tokens.remove(&tok);
        }
        opened
    }

    fn start_terminal(
        &self,
        text: &str,
        agent: &str,
        dir: &Path,
        turn: &str,
        tok: &str,
    ) -> Result<(), String> {
        self.with_chat(|c| {
            c.turns.push(TurnRecord {
                id: turn.into(),
                group: turn.into(),
                request: text.into(),
                context: None,
                agent: agent.into(),
                model: None,
                status: TurnStatus::Running,
                cost_usd: None,
                items: vec![],
            })
        });
        let p =
            provider::get(agent).ok_or_else(|| format!("{agent} isn't an agent charted knows"))?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // Outside the project, like a request's folder.
        let work = agent_home(&self.state_dir(), dir).join("terminal");
        std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        // MCP settings and instructions, in the form the agent reads. The settings hold
        // the token: private to this user, and removed when charted closes.
        let spec = TerminalSpec {
            exe: &exe,
            socket: &self.socket,
            token: tok,
            prompt: include_str!("prompt.md"),
        };
        for file in p.terminal_files(&spec) {
            let path = work.join(file.name);
            if let Some(d) = path.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            if file.secret {
                let _ = write_private(&path, &file.text);
                let mut inner = self.lock();
                if !inner.token_files.contains(&path) {
                    inner.token_files.push(path);
                }
            } else {
                let _ = std::fs::write(&path, &file.text);
            }
        }
        let prompt = if text.trim().is_empty() {
            "Use charted's tools to help me with my report.".to_string()
        } else {
            text.to_string()
        };
        let cmd = p
            .terminal(&prompt)
            .ok_or_else(|| format!("{agent} can't be opened from charted"))?;
        launch_terminal(&cmd, &work).map_err(|e| format!("couldn't open a terminal: {e}"))
    }

    /// Checks every agent, on a thread of its own (each check on its own, with a time
    /// limit): the window gets a status when it is done.
    fn probe(&self, fresh: bool) {
        {
            let mut inner = self.lock();
            let kept = inner.checked_at.is_some_and(|t| t.elapsed() < PROBE_KEPT);
            if inner.checking || (kept && !fresh) {
                return;
            }
            inner.checking = true;
        }
        let me = self.me.clone();
        std::thread::spawn(move || {
            if fresh {
                charted_core::os::refresh_search_path();
            }
            let launch = Launcher::from_env();
            let probes: Vec<(&'static str, Probe)> = std::thread::scope(|s| {
                let checks: Vec<_> = provider::all()
                    .into_iter()
                    .map(|p| {
                        let launch = &launch;
                        s.spawn(move || (p.id(), p.probe(launch)))
                    })
                    .collect();
                checks.into_iter().filter_map(|c| c.join().ok()).collect()
            });
            let Some(h) = me.upgrade() else { return };
            {
                let mut inner = h.lock();
                inner.probes = probes.into_iter().collect();
                inner.checked_at = Some(Instant::now());
                inner.checking = false;
            }
            h.push_status();
        });
    }

    /// Opens the vendor's own sign-in in a terminal. What is typed there, and what the
    /// program keeps, is between the user and the vendor.
    fn sign_in(&self, agent: &str) -> Result<(), String> {
        let p = provider::get(agent).ok_or("there's no such agent")?;
        let cmd = {
            let mut inner = self.lock();
            // The next check runs anew: the user is about to change what it finds.
            inner.checked_at = None;
            inner.tests.remove(p.id());
            inner.probes.get(p.id()).map(|c| c.sign_in_command.clone())
        }
        .unwrap_or_else(|| p.sign_in(false));
        let dir = self.state_dir().join("agent-setup");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        launch_terminal(&cmd, &dir).map_err(|e| format!("couldn't open a terminal: {e}"))
    }

    /// Tries `agent` for real: one request through the usual runner, which may call one
    /// read-only tool and nothing else. No project is needed, and none of it is sent.
    fn test(&self, agent: &str) -> Result<(), String> {
        let p = provider::get(agent).ok_or("there's no such agent")?;
        if p.runs() != Runs::Pane {
            return Err(format!("{} runs in a terminal; try it there", p.label()));
        }
        let info = self.agents().into_iter().find(|a| a.name == p.id());
        let info = info.filter(|a| a.installed);
        let info = info.ok_or_else(|| format!("{} isn't installed", p.label()))?;
        if info.sign_in == SignIn::SignedOut {
            return Err(format!("sign in to {} first", p.label()));
        }
        if self.lock().testing.is_some() {
            return Err("a test is already running".into());
        }
        let sd = self.state_dir();
        let model = UserSettings::load(&sd)
            .models
            .get(p.id())
            .cloned()
            .unwrap_or_default();
        let turn = uuid::Uuid::new_v4().to_string();
        let (tok, ctx) = self.new_turn_with("Agent (test)", false, &turn, Some(TEST_TOOL));
        let fail = |h: &Host, message: String| {
            let mut inner = h.lock();
            inner.tokens.retain(|_, c| c.turn != turn);
            inner.testing = None;
            inner
                .tests
                .insert(p.id().into(), AgentTest::Failed { message });
        };
        let mut cmd = match self.command(p, &model, None, &tok, &sd.join("agent-test")) {
            Ok(c) => c,
            Err(e) => {
                fail(self, e);
                return Ok(());
            }
        };
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                fail(self, format!("couldn't start {}: {e}", p.label()));
                return Ok(());
            }
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(TEST_PROMPT.as_bytes());
        }
        let stdout = child.stdout.take().expect("piped");
        let stderr = child.stderr.take().expect("piped");
        let child = Arc::new(Mutex::new(child));
        {
            let mut inner = self.lock();
            inner.testing = Some(child.clone());
            inner.tests.insert(p.id().into(), AgentTest::Running);
        }
        let err_last = Arc::new(Mutex::new(None::<String>));
        {
            let last = err_last.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if !line.trim().is_empty() {
                        *last.lock().unwrap_or_else(|p| p.into_inner()) = Some(line);
                    }
                }
            });
        }
        // Ended when its time is up.
        let (done, wait) = channel::<()>();
        let late = Arc::new(AtomicBool::new(false));
        {
            let (me, child, late) = (self.me.clone(), child.clone(), late.clone());
            std::thread::spawn(move || {
                if wait.recv_timeout(TEST_WAIT).is_err()
                    && let Some(h) = me.upgrade()
                {
                    late.store(true, Ordering::SeqCst);
                    h.kill(&child);
                }
            });
        }
        let me = self.me.clone();
        std::thread::spawn(move || {
            let mut finished: Option<(bool, Option<String>)> = None;
            let mut forbidden = None;
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Some(h) = me.upgrade() else { return };
                for ev in p.parse(&line) {
                    match ev {
                        Event::Forbidden(tool) => {
                            forbidden = Some(tool);
                            h.kill(&child);
                        }
                        Event::Finished { ok, message } => finished = Some((ok, message)),
                        Event::Session(_) | Event::Text(_) | Event::Cost(_) => {}
                    }
                }
            }
            let code = child.lock().unwrap_or_else(|p| p.into_inner()).wait().ok();
            let _ = done.send(());
            let Some(h) = me.upgrade() else { return };
            let called = ctx.called.load(Ordering::SeqCst);
            let label = p.label();
            let result = match (forbidden, finished) {
                (Some(tool), _) => Err(format!(
                    "{label} offered its own tool {tool}, which could read files; charted stopped it."
                )),
                _ if late.load(Ordering::SeqCst) => Err(format!(
                    "{label} didn't finish within {} seconds",
                    TEST_WAIT.as_secs()
                )),
                (None, Some((true, _))) if called => Ok(()),
                (None, Some((true, _))) => Err(format!(
                    "{label} answered, but didn't reach charted's tools"
                )),
                (None, Some((false, Some(m)))) => Err(m),
                (None, _) => {
                    let last = err_last.lock().unwrap_or_else(|p| p.into_inner()).clone();
                    Err(match last {
                        Some(l) => format!("{label} stopped: {l}"),
                        None => format!(
                            "{label} stopped ({})",
                            code.map_or("no exit code".into(), |c| c.to_string())
                        ),
                    })
                }
            };
            {
                let mut inner = h.lock();
                inner.tokens.retain(|_, c| c.turn != ctx.turn);
                inner.testing = None;
                inner.tests.insert(
                    p.id().into(),
                    match result {
                        Ok(()) => AgentTest::Passed,
                        Err(message) => AgentTest::Failed { message },
                    },
                );
            }
            h.push_status();
        });
        Ok(())
    }

    /// Serves one connection of `charted mcp`: `{"hello": token}`, then tool calls.
    fn serve(self: Arc<Self>, conn: transport::Stream) {
        let Ok(read) = conn.try_clone() else { return };
        let mut out = conn;
        let mut lines = BufReader::new(read).lines();
        let Some(Ok(hello)) = lines.next() else {
            return;
        };
        let tok = serde_json::from_str::<Value>(&hello)
            .ok()
            .and_then(|v| v["hello"].as_str().map(str::to_string));
        let ctx = tok.and_then(|t| {
            let mut found = None;
            for (live, c) in &self.lock().tokens {
                if same_token(live, &t) {
                    found = Some(c.clone());
                }
            }
            found
        });
        let Some(ctx) = ctx else {
            let _ = writeln!(
                out,
                "{}",
                json!({ "error": "charted didn't recognise this agent; start it from charted's Agent pane" })
            );
            return;
        };
        let _ = writeln!(out, "{}", json!({ "ok": true }));
        for line in lines.map_while(Result::ok) {
            let Ok(req) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let id = req["id"].clone();
            let live = self.lock().tokens.values().any(|c| Arc::ptr_eq(c, &ctx));
            let elsewhere = ctx.project.is_some() && ctx.project != self.project_dir();
            let result = match req["method"].as_str() {
                _ if !live => {
                    json!({ "content": [{ "type": "text", "text": "The user stopped this request; stop working." }], "isError": true })
                }
                Some("tools/call") if elsewhere => {
                    json!({ "content": [{ "type": "text", "text": "The user has opened another project since this request; stop working." }], "isError": true })
                }
                Some("tools/list") => {
                    let list: Vec<Value> = tools::list()
                        .into_iter()
                        .filter(|t| tools::offered(&*ctx, t.name))
                        .filter(|t| ctx.only.is_none_or(|only| only == t.name))
                        .map(|t| json!({ "name": t.name, "description": t.description, "inputSchema": t.input_schema }))
                        .collect();
                    json!({ "tools": list })
                }
                Some("tools/call") => {
                    let name = req["params"]["name"].as_str().unwrap_or("");
                    let args = req["params"]["arguments"].clone();
                    let args = if args.is_null() { json!({}) } else { args };
                    if let Some(only) = ctx.only.filter(|only| *only != name) {
                        let text = format!("This is a connection test: only {only} can be called.");
                        let result = json!({ "content": [{ "type": "text", "text": text }], "isError": true });
                        if writeln!(out, "{}", json!({ "id": id, "result": result })).is_err() {
                            break;
                        }
                        continue;
                    }
                    ctx.called.store(true, Ordering::SeqCst);
                    let mut o = tools::call(&self.app, &*ctx, name, &args);
                    // Opened as the tool looked: what it saw may be the other project's.
                    if ctx.project.is_some() && ctx.project != self.project_dir() {
                        o.text =
                            "The user has opened another project since this request; stop working."
                                .into();
                        o.is_error = true;
                        o.image = None;
                    }
                    if let Some(step) = o.step {
                        self.record(
                            &ctx.turn,
                            Item::Step {
                                step: Step {
                                    tool: name.into(),
                                    ..step
                                },
                            },
                        );
                    }
                    let mut content = vec![json!({ "type": "text", "text": o.text })];
                    if let Some(png) = o.image {
                        content
                            .push(json!({ "type": "image", "data": png, "mimeType": "image/png" }));
                    }
                    json!({ "content": content, "isError": o.is_error })
                }
                _ => {
                    json!({ "content": [{ "type": "text", "text": "unknown method" }], "isError": true })
                }
            };
            if writeln!(out, "{}", json!({ "id": id, "result": result })).is_err() {
                break;
            }
        }
    }

    /// A token for driving the tools by hand (tests, and a terminal agent pointed at a
    /// running charted while developing).
    pub fn test_token(&self, label: &str, data: bool) -> String {
        let turn = uuid::Uuid::new_v4().to_string();
        self.new_turn(label, data, &turn).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_goes_on_only_where_it_was_held() {
        let tmp = tempfile::tempdir().unwrap();
        let id = "0f8fad5b-d9cb-469f-a165-70867728950e".to_string();
        assert_eq!(conversation(Some(&id), tmp.path()), Some(id.clone()));
        assert_eq!(conversation(Some(&id), &tmp.path().join("work")), None);
        let odd = "--dangerously".to_string();
        assert_eq!(conversation(Some(&odd), tmp.path()), None);
        assert_eq!(conversation(None, tmp.path()), None);
    }

    fn query(id: &str, steps: usize) -> Query {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": id, "table": id,
            "source": { "kind": "reference", "query": "x" },
            "steps": vec![serde_json::json!({ "op": "removeColumns", "columns": ["a"] }); steps],
        }))
        .unwrap()
    }

    fn rebased(base: &[Query], drafted: &[Query], now: &[Query]) -> Result<Vec<Query>, String> {
        reconcile(base, drafted, now, &[]).map_err(|c| c.query)
    }

    /// Between a tool reading the draft and writing it, the user discards or applies it,
    /// stops the request, or another agent changes it. The old draft doesn't come back, and
    /// nobody's work is written over.
    #[test]
    fn a_change_to_a_draft_that_is_no_longer_there_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let app = Arc::new(Mutex::new(App::new(tmp.path().join("state"))));
        let host = Host::new(app.clone(), |_| {}, String::new());
        let new = charted_core::Request::NewProject {
            name: "P".into(),
            dir: Some(tmp.path().display().to_string()),
        };
        app.lock().unwrap().handle(new).unwrap();
        let made = |ids: &[&str]| Some(ids.iter().map(|i| query(i, 0)).collect::<Vec<_>>());
        let names = || host.drafted().map(|d| d.0).unwrap_or_default();
        let id = || host.drafted().unwrap().1;
        let discard = || {
            host.handle(AgentRequest::DiscardDraft { id: id() })
                .unwrap()
        };
        let (_, one) = host.new_turn("Agent", false, "one");
        let (_, two) = host.new_turn("Agent (terminal)", false, "two");

        assert!(one.draft().is_none());
        one.set_draft(made(&["a"])).unwrap();
        let first = id();
        // Discarded.
        assert!(one.draft().is_some());
        discard();
        assert!(one.set_draft(made(&["a", "b"])).is_err());
        assert!(names().is_empty());
        // Another's meanwhile, whether there was one before or not.
        for before in [false, true] {
            if before {
                assert_ne!(id(), first);
            }
            one.draft();
            two.draft();
            two.set_draft(made(&["theirs"])).unwrap();
            assert!(one.set_draft(made(&["mine"])).is_err());
            assert_eq!(names(), ["theirs"]);
        }
        // Looked at again, it goes on from there.
        assert_eq!(one.draft(), made(&["theirs"]));
        one.set_draft(made(&["theirs", "mine"])).unwrap();
        assert_eq!(names(), ["theirs", "mine"]);
        // Stopped.
        one.draft();
        host.lock().tokens.retain(|_, c| c.turn != "one");
        assert!(one.set_draft(made(&["late"])).is_err());
        assert!(one.set_draft(None).is_err());
        assert_eq!(names(), ["theirs", "mine"]);
    }

    /// The draft holds every query as it was when the agent made it: applying it must not
    /// bring back a query the user has changed since.
    #[test]
    fn a_draft_keeps_what_the_user_changed_since() {
        let base = [query("a", 0), query("b", 0)];
        let drafted = [query("a", 1), query("b", 0)];
        // The user changed b and added c.
        let now = [query("a", 0), query("b", 2), query("c", 0)];
        assert_eq!(
            rebased(&base, &drafted, &now).unwrap(),
            [query("a", 1), query("b", 2), query("c", 0)]
        );
        // They changed the query the draft is about, or deleted it: neither wins.
        let both = [query("a", 3), query("b", 0)];
        assert_eq!(rebased(&base, &drafted, &both), Err("a".to_string()));
        assert_eq!(rebased(&base, &drafted, &[query("b", 0)]), Err("a".into()));
        // A query the agent made comes with it, after theirs.
        let made = [query("a", 0), query("b", 0), query("new", 1)];
        assert_eq!(
            rebased(&base, &made, &now).unwrap(),
            [query("a", 0), query("b", 2), query("c", 0), query("new", 1)]
        );
        // They made the same change themselves.
        assert_eq!(rebased(&base, &drafted, &drafted).unwrap(), drafted);
    }

    #[test]
    fn the_agent_is_told_which_view_the_user_is_in() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = App::new(tmp.path().join("state"));
        app.handle(charted_core::Request::OpenSample {
            dir: Some(tmp.path().join("p").display().to_string()),
        })
        .unwrap();
        let p = &app.session().unwrap().project;
        let say = |l: Looking| in_view(&p.model, &p.queries, &l);
        let store = p.model.tables.iter().find(|t| t.name == "Store").unwrap();
        let region = store.columns.iter().find(|c| c.name == "Region").unwrap();
        let (agent, user) = say(Looking::Data {
            table: Some(store.id.clone()),
            column: Some(region.id.clone()),
        });
        assert_eq!(
            agent,
            "The user is in the Data view, on the table 'Store'. Selected: the column 'Store'[Region]."
        );
        assert_eq!(user, "Store · Region");
        let r = &p.model.relationships[0];
        let (agent, _) = say(Looking::Model {
            relationship: Some(r.id.clone()),
        });
        assert!(agent.contains("Selected: the relationship '") && agent.contains("] → '"));
        assert_eq!(say(Looking::Model { relationship: None }).1, "Model view");
        let q = &p.queries[0];
        let (agent, user) = say(Looking::Query {
            query: Some(q.id.clone()),
            step: Some(0),
            unapplied: false,
        });
        assert!(agent.contains(&format!("on the query \"{}\"", q.name)));
        assert!(agent.contains("source is selected") && !agent.contains("aren't applied"));
        assert_eq!(user, q.name);
        let (agent, _) = say(Looking::Query {
            query: Some("new".into()),
            step: None,
            unapplied: true,
        });
        assert!(agent.contains("a new query") && agent.contains("Close & Apply"));
    }

    #[test]
    fn tokens_are_compared_whole() {
        assert!(same_token("abc", "abc"));
        assert!(!same_token("abc", "abd"));
        assert!(!same_token("abc", "ab"));
        assert!(!same_token("", "a"));
    }

    #[test]
    fn the_agents_folder_is_never_in_the_project() {
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let home = agent_home(&state, &a);
        assert!(home.starts_with(state.join("agent-work")));
        assert!(!home.starts_with(&a));
        // One folder for a project however it is named, and its own for each.
        assert_eq!(home, agent_home(&state, &a.join("../a")));
        assert_ne!(home, agent_home(&state, &b));
    }

    /// A terminal agent's settings hold its token: they are written outside the
    /// project, for this user only, and go when charted closes or the start fails.
    #[cfg(unix)]
    #[test]
    fn a_terminal_agents_settings_are_private_and_outside_the_project() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let project = tmp.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        // SAFETY: only this test reads these, and it is the only one that starts a host.
        unsafe {
            std::env::set_var("XDG_RUNTIME_DIR", tmp.path().join("run"));
            // A stand-in for the terminal: nothing opens.
            std::env::set_var("CHARTED_AGENT_TERMINAL", "true");
        }
        let app = Arc::new(Mutex::new(App::new(state.clone())));
        let host = Host::start(app, |_| {}).unwrap();
        let work = agent_home(&state, &project).join("terminal");
        for (agent, settings) in [
            ("gemini", ".gemini/settings.json"),
            ("copilot", ".mcp.json"),
            ("cursor-agent", ".cursor/mcp.json"),
            ("opencode", "opencode.json"),
        ] {
            let (tok, _) = host.new_turn("Agent (terminal)", false, "turn");
            host.start_terminal("hi", agent, &project, "turn", &tok)
                .unwrap();
            let file = work.join(settings);
            let text = std::fs::read_to_string(&file).unwrap();
            assert!(text.contains(&tok), "{agent}");
            let mode = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{agent}");
            assert!(host.lock().token_files.contains(&file), "{agent}");
            // Instructions hold no token.
            assert!(
                !std::fs::read_to_string(work.join("AGENTS.md"))
                    .unwrap()
                    .contains(&tok)
            );
        }
        // Nothing was written into the project.
        assert_eq!(std::fs::read_dir(&project).unwrap().count(), 0);
        // An agent that can't be opened leaves no token behind.
        let before = host.lock().tokens.len();
        assert!(host.open_terminal("hi").is_err());
        assert_eq!(host.lock().tokens.len(), before);
        host.shutdown();
        for settings in [
            ".gemini/settings.json",
            ".mcp.json",
            ".cursor/mcp.json",
            "opencode.json",
        ] {
            assert!(!work.join(settings).exists(), "{settings}");
        }
        assert!(host.lock().tokens.is_empty());
    }
}
