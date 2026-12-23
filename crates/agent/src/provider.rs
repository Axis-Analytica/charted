//! The agents charted can work with, each behind [`Provider`]: what it is called, how to
//! tell whether it is installed and signed in, how one request to it is started and its
//! output read, and where the user installs it and signs in.
//!
//! Every provider here is the vendor's own program, installed and signed in to by the
//! user. charted starts it and reads what it prints; it never reads, keeps, shows or
//! passes on a credential. Signing in happens in the vendor's own flow, in a terminal
//! charted opens (`Provider::sign_in`), and installing on the vendor's own page
//! (`Provider::install_url`).
//!
//! Checks are passive: a version, and the program's own "am I signed in" command where
//! it has one. A check never starts a session, an MCP server or a sign-in.
//!
//! A provider that is not a program on PATH (an agent loop built into charted that takes
//! an API key) fits the same trait: its `probe` answers from the keychain rather than a
//! program, and [`Runs`] gets a variant for it that the host runs in process.

use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use ts_rs::TS;

use crate::stream::{self, Event};

/// Where a provider's requests run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runs {
    /// Inside the Agent pane, with only charted's tools.
    Pane,
    /// In a terminal of its own, with charted's tools added to its own.
    Terminal,
}

/// Whether the user is signed in to a provider, as its own program reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename = "AgentSignIn")]
pub enum SignIn {
    /// Signed in; `method` is how, in the program's own word (an account, an API key).
    SignedIn {
        #[ts(optional)]
        method: Option<String>,
    },
    SignedOut,
    /// The program has no way to ask, or its answer wasn't understood.
    Unknown,
}

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub installed: bool,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub sign_in: SignIn,
    /// Why the check couldn't finish, in charted's own words (never the program's
    /// output, which may name the account).
    pub error: Option<String>,
    /// What signs the user in, run in a terminal.
    pub sign_in_command: Vec<String>,
}

impl Probe {
    pub fn missing(p: &dyn Provider) -> Self {
        Probe {
            installed: false,
            path: None,
            version: None,
            sign_in: SignIn::Unknown,
            error: None,
            sign_in_command: p.sign_in(false),
        }
    }

    /// Installed, with nothing more known (before the first check).
    pub fn found(p: &dyn Provider, path: Option<PathBuf>) -> Self {
        Probe {
            installed: true,
            path,
            ..Probe::missing(p)
        }
    }

    /// Requests can be sent: installed, and not known to be signed out.
    pub fn ready(&self) -> bool {
        self.installed && self.sign_in != SignIn::SignedOut
    }
}

/// What a provider's sign-in check found.
pub struct Auth {
    pub sign_in: SignIn,
    pub error: Option<String>,
    /// The program has a sign-in command of its own (else it is started plainly).
    pub has_login: bool,
}

impl Auth {
    fn unknown() -> Self {
        Auth {
            sign_in: SignIn::Unknown,
            error: None,
            has_login: false,
        }
    }
}

/// What one request needs to start.
pub struct TurnSpec<'a> {
    /// charted's own program, which serves the tools (`charted mcp`).
    pub exe: &'a Path,
    pub mcp_args: &'a [String],
    /// The request's token for the control socket.
    pub token: &'a str,
    /// "" is the provider's own default.
    pub model: &'a str,
    /// The conversation to go on with.
    pub session: Option<&'a str>,
    /// charted's instructions for the agent.
    pub prompt: &'a str,
}

/// The MCP settings a terminal agent reads from its working directory.
pub struct TerminalSpec<'a> {
    pub exe: &'a Path,
    pub socket: &'a str,
    pub token: &'a str,
    pub prompt: &'a str,
}

/// A file a terminal agent reads from its working directory.
pub struct TerminalFile {
    /// Its path there.
    pub name: &'static str,
    pub text: String,
    /// It holds the request's token: written for this user only, and removed when
    /// charted closes.
    pub secret: bool,
}

impl TerminalFile {
    fn settings(name: &'static str, text: String) -> Self {
        TerminalFile {
            name,
            text,
            secret: true,
        }
    }
    fn instructions(name: &'static str, text: &str) -> Self {
        TerminalFile {
            name,
            text: text.to_string(),
            secret: false,
        }
    }
}

/// Whether a session id (read from the project's chat, which someone else may have
/// written) is an id, not an option for the agent's command line.
pub fn plain_id(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.len() <= 128
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl TerminalSpec<'_> {
    fn server(&self) -> Value {
        json!({ "command": self.exe, "args": ["mcp", "--socket", self.socket], "env": { "CHARTED_AGENT_TOKEN": self.token } })
    }
}

pub trait Provider: Sync {
    /// The provider's id, which is also its command (claude, codex, opencode …).
    fn id(&self) -> &'static str;
    /// Its name as the vendor writes it.
    fn label(&self) -> &'static str;
    fn runs(&self) -> Runs;
    /// Models to offer ("" is the provider's own default).
    fn models(&self) -> Vec<String> {
        vec![String::new()]
    }
    /// The vendor's own page on installing it (one of [`VENDOR_PAGES`]).
    fn install_url(&self) -> &'static str;
    /// What signs the user in, run in a terminal: the program's own sign-in command when
    /// it has one (`has_login`, from the check), else the program itself, which asks.
    fn sign_in(&self, has_login: bool) -> Vec<String>;
    /// Asks the program whether the user is signed in. Passive.
    fn auth(&self, _launch: &Launcher) -> Auth {
        Auth::unknown()
    }
    /// Checks whether it is installed and signed in. Passive, and bounded in time.
    fn probe(&self, launch: &Launcher) -> Probe;
    /// The environment variable that names the account's folder, where Omarchy keeps
    /// several accounts for an agent.
    fn home_env(&self) -> Option<&'static str> {
        None
    }
    /// One request's command, added to `program` (the provider's own): its flags, and
    /// its lockdown to charted's MCP tools. The request goes to its standard input.
    fn turn(&self, _program: Command, _spec: &TurnSpec) -> Result<Command, String> {
        Err(format!("{} can't run inside charted", self.id()))
    }
    /// Reads a line of what it prints during a request.
    fn parse(&self, _line: &str) -> Vec<Event> {
        vec![]
    }
    /// How it starts in a terminal with the request. No permission-skipping flags: the
    /// agent asks in its terminal as usual.
    fn terminal(&self, _prompt: &str) -> Option<Vec<String>> {
        None
    }
    /// The MCP settings and instructions it reads from the working directory (which is
    /// never the project's folder).
    fn terminal_files(&self, _spec: &TerminalSpec) -> Vec<TerminalFile> {
        vec![]
    }
}

/// The provider `CHARTED_AGENT_CMD` (the tests' stand-in) stands in for.
pub const STAND_IN: &str = "claude";

static CLAUDE: Claude = Claude;
static CODEX: Codex = Codex;

// These open in a terminal: only agents whose MCP set-up from a working directory is
// known, so they start with charted's tools.
static OPENCODE: TerminalAgent = TerminalAgent {
    id: "opencode",
    label: "OpenCode",
    install_url: VENDOR_PAGES[2],
    login: &["opencode", "auth", "login"],
};
static CURSOR: TerminalAgent = TerminalAgent {
    id: "cursor-agent",
    label: "Cursor CLI",
    install_url: VENDOR_PAGES[3],
    login: &["cursor-agent", "login"],
};
static COPILOT: TerminalAgent = TerminalAgent {
    id: "copilot",
    label: "GitHub Copilot",
    install_url: VENDOR_PAGES[4],
    login: &["copilot"],
};
static GEMINI: TerminalAgent = TerminalAgent {
    id: "gemini",
    label: "Gemini CLI",
    install_url: VENDOR_PAGES[5],
    login: &["gemini"],
};

/// The vendors' own pages on installing their agents: the only pages outside charted's
/// own GitHub project that the app opens in the browser. Exact addresses, https only;
/// nothing is matched by prefix or host.
pub const VENDOR_PAGES: [&str; 6] = [
    "https://code.claude.com/docs/en/setup",
    "https://developers.openai.com/codex/cli",
    "https://opencode.ai/docs/",
    "https://cursor.com/cli",
    "https://docs.github.com/en/copilot/how-tos/copilot-cli/set-up-copilot-cli/install-copilot-cli",
    "https://geminicli.com/docs/get-started/installation/",
];

/// Whether `url` is one of the vendors' install pages (the whole address, exactly).
pub fn is_vendor_page(url: &str) -> bool {
    VENDOR_PAGES.contains(&url)
}

/// Every provider, in the order they are offered.
pub fn all() -> [&'static dyn Provider; 6] {
    [&CLAUDE, &CODEX, &OPENCODE, &CURSOR, &COPILOT, &GEMINI]
}

pub fn get(id: &str) -> Option<&'static dyn Provider> {
    all().into_iter().find(|p| p.id() == id)
}

/// The check for a provider that is a program on PATH: found, its version, then its own
/// sign-in check.
fn probe_program(p: &dyn Provider, launch: &Launcher) -> Probe {
    let Some(path) = launch.find(p.id()) else {
        return Probe::missing(p);
    };
    let path = launch.shown(path);
    let version = match launch.run(p, &["--version"]) {
        Ran::Missing => return Probe::missing(p),
        Ran::Failed(e) => {
            return Probe {
                error: Some(format!("{} couldn't be started: {e}", p.label())),
                ..Probe::found(p, path)
            };
        }
        Ran::TimedOut => {
            return Probe {
                error: Some(launch.slow(p, "--version")),
                ..Probe::found(p, path)
            };
        }
        Ran::Done { out, .. } => version(&out),
    };
    let auth = p.auth(launch);
    Probe {
        installed: true,
        path,
        version,
        sign_in: auth.sign_in,
        error: auth.error,
        sign_in_command: p.sign_in(auth.has_login),
    }
}

/// The first thing that looks like a version in what `--version` printed
/// ("2.1.34 (Claude Code)", "codex-cli 0.98.0").
pub fn version(out: &str) -> Option<String> {
    out.split(|c: char| c.is_whitespace() || c == ',')
        .map(|w| w.trim_start_matches('v'))
        .find(|w| {
            w.starts_with(|c: char| c.is_ascii_digit())
                && w.contains('.')
                && w.len() <= 40
                && w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
        })
        .map(str::to_string)
}

/// A sign-in method as the program names it, kept only if it is a plain word (it is
/// shown to the user, and nothing else of the program's answer is).
fn method(m: &str) -> Option<String> {
    let m = m.trim();
    (!m.is_empty()
        && m.len() <= 40
        && m.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._- ".contains(c)))
    .then(|| m.to_string())
}

/// Reads `claude auth status`: JSON with `loggedIn` and `authMethod` where it prints it,
/// else its exit code (0 signed in, 1 not).
pub fn claude_auth(ran: &Ran) -> (SignIn, Option<String>) {
    let (code, out) = match ran {
        Ran::Done { code, out, .. } => (*code, out.as_str()),
        Ran::TimedOut => {
            return (
                SignIn::Unknown,
                Some("Claude Code didn't say whether it is signed in (no answer in time)".into()),
            );
        }
        Ran::Missing | Ran::Failed(_) => {
            return (
                SignIn::Unknown,
                Some("Claude Code's sign-in check couldn't be started".into()),
            );
        }
    };
    let parsed = out
        .find('{')
        .zip(out.rfind('}'))
        .filter(|(a, b)| a < b)
        .and_then(|(a, b)| serde_json::from_str::<Value>(&out[a..=b]).ok());
    if let Some(v) = parsed {
        let how = v["authMethod"].as_str();
        let signed_in = v["loggedIn"].as_bool().or_else(|| how.map(|m| m != "none"));
        match signed_in {
            Some(true) => {
                return (
                    SignIn::SignedIn {
                        method: how.filter(|m| *m != "none").and_then(method),
                    },
                    None,
                );
            }
            Some(false) => return (SignIn::SignedOut, None),
            None => {}
        }
    }
    match code {
        Some(0) => (SignIn::SignedIn { method: None }, None),
        Some(1) => (SignIn::SignedOut, None),
        _ => (
            SignIn::Unknown,
            Some("Claude Code's sign-in check ended without an answer".into()),
        ),
    }
}

/// Reads `codex login status`. Only its words are trusted ("Logged in using …", "Not
/// logged in"): an answer that isn't understood is unknown, not signed out.
pub fn codex_auth(ran: &Ran) -> (SignIn, Option<String>) {
    let text = match ran {
        Ran::Done { out, err, .. } => format!("{out}\n{err}").to_lowercase(),
        Ran::TimedOut => {
            return (
                SignIn::Unknown,
                Some("Codex didn't say whether it is signed in (no answer in time)".into()),
            );
        }
        Ran::Missing | Ran::Failed(_) => {
            return (
                SignIn::Unknown,
                Some("Codex's sign-in check couldn't be started".into()),
            );
        }
    };
    if text.contains("not logged in") || text.contains("not signed in") {
        (SignIn::SignedOut, None)
    } else if text.contains("logged in") || text.contains("signed in") {
        let method = if text.contains("chatgpt") {
            Some("chatgpt".to_string())
        } else if text.contains("api key") {
            Some("api_key".to_string())
        } else {
            None
        };
        (SignIn::SignedIn { method }, None)
    } else {
        (SignIn::Unknown, None)
    }
}

/// Whether a subcommand's help lists `word` as a command of its own.
fn help_lists(ran: &Ran, word: &str) -> bool {
    match ran {
        Ran::Done { out, err, .. } => out
            .lines()
            .chain(err.lines())
            .any(|l| l.split_whitespace().next() == Some(word)),
        _ => false,
    }
}

pub struct Claude;

impl Provider for Claude {
    fn probe(&self, launch: &Launcher) -> Probe {
        probe_program(self, launch)
    }
    fn id(&self) -> &'static str {
        "claude"
    }
    fn label(&self) -> &'static str {
        "Claude Code"
    }
    fn runs(&self) -> Runs {
        Runs::Pane
    }
    fn models(&self) -> Vec<String> {
        ["", "opus", "sonnet", "haiku"].map(String::from).to_vec()
    }
    fn install_url(&self) -> &'static str {
        VENDOR_PAGES[0]
    }
    fn sign_in(&self, has_login: bool) -> Vec<String> {
        if has_login {
            ["claude", "auth", "login"].map(String::from).to_vec()
        } else {
            vec!["claude".into()]
        }
    }
    fn auth(&self, launch: &Launcher) -> Auth {
        // Asked for its help first: a Claude Code from before `claude auth` would take
        // "auth status" as a request and start a session.
        let help = launch.run(self, &["auth", "--help"]);
        let has_login = help_lists(&help, "login");
        if !help_lists(&help, "status") {
            return Auth {
                has_login,
                ..Auth::unknown()
            };
        }
        let (sign_in, error) = claude_auth(&launch.run(self, &["auth", "status"]));
        Auth {
            sign_in,
            error,
            has_login,
        }
    }
    fn home_env(&self) -> Option<&'static str> {
        Some("CLAUDE_CONFIG_DIR")
    }
    fn turn(&self, mut c: Command, spec: &TurnSpec) -> Result<Command, String> {
        let config = json!({ "mcpServers": { "charted": { "command": spec.exe, "args": spec.mcp_args, "env": { "CHARTED_AGENT_TOKEN": spec.token } } } });
        c.args(["-p", "--output-format", "stream-json", "--verbose"])
            .arg("--mcp-config")
            .arg(config.to_string())
            .args([
                "--strict-mcp-config",
                "--tools",
                "",
                "--allowedTools",
                "mcp__charted__*",
            ])
            .args([
                "--permission-mode",
                "dontAsk",
                "--setting-sources",
                "project",
            ])
            .arg("--max-turns")
            .arg(crate::host::MAX_TURNS.to_string())
            .arg("--append-system-prompt")
            .arg(spec.prompt);
        if !spec.model.is_empty() {
            c.args(["--model", spec.model]);
        }
        match spec.session.filter(|s| plain_id(s)) {
            Some(s) => c.args(["--resume", s]),
            None => c.args(["--session-id", &uuid::Uuid::new_v4().to_string()]),
        };
        Ok(c)
    }
    fn parse(&self, line: &str) -> Vec<Event> {
        stream::claude(line)
    }
}

pub struct Codex;

/// Codex's own tools, switched off for a request.
const CODEX_OFF: [&str; 11] = [
    "shell_tool",
    "unified_exec",
    "view_image",
    "apps",
    "plugins",
    "browser_use",
    "browser_use_external",
    "computer_use",
    "image_generation",
    "multi_agent",
    "in_app_browser",
];

impl Provider for Codex {
    fn probe(&self, launch: &Launcher) -> Probe {
        probe_program(self, launch)
    }
    fn id(&self) -> &'static str {
        "codex"
    }
    fn label(&self) -> &'static str {
        "Codex"
    }
    fn runs(&self) -> Runs {
        Runs::Pane
    }
    fn install_url(&self) -> &'static str {
        VENDOR_PAGES[1]
    }
    fn sign_in(&self, _has_login: bool) -> Vec<String> {
        ["codex", "login"].map(String::from).to_vec()
    }
    fn auth(&self, launch: &Launcher) -> Auth {
        if !help_lists(&launch.run(self, &["login", "--help"]), "status") {
            return Auth::unknown();
        }
        let (sign_in, error) = codex_auth(&launch.run(self, &["login", "status"]));
        Auth {
            sign_in,
            error,
            has_login: true,
        }
    }
    fn home_env(&self) -> Option<&'static str> {
        Some("CODEX_HOME")
    }
    fn turn(&self, mut c: Command, spec: &TurnSpec) -> Result<Command, String> {
        c.arg("exec");
        if let Some(s) = spec.session.filter(|s| plain_id(s)) {
            c.args(["resume", s]);
        }
        c.args(["--json", "--skip-git-repo-check", "-s", "read-only"]);
        for f in CODEX_OFF {
            c.args(["--disable", f]);
        }
        let toml = |v: &str| serde_json::to_string(v).expect("a string");
        c.arg("-c").arg("approval_policy=\"never\"");
        c.arg("-c").arg(format!(
            "mcp_servers.charted.command={}",
            toml(&spec.exe.display().to_string())
        ));
        c.arg("-c").arg(format!(
            "mcp_servers.charted.args=[{}]",
            spec.mcp_args
                .iter()
                .map(|a| toml(a))
                .collect::<Vec<_>>()
                .join(",")
        ));
        c.arg("-c").arg(format!(
            "mcp_servers.charted.env={{CHARTED_AGENT_TOKEN={}}}",
            toml(spec.token)
        ));
        // Codex asks before each call to an MCP tool, and with nobody to ask (approval
        // policy "never") refuses it: "MCP tool call requires approval, but approval
        // policy is never" (seen with codex-cli 0.170, on a Mac). Only charted's own
        // server is approved; its tools ask the user themselves where that is needed.
        c.arg("-c")
            .arg("mcp_servers.charted.default_tools_approval_mode=\"approve\"");
        c.arg("-c")
            .arg(format!("developer_instructions={}", toml(spec.prompt)));
        if !spec.model.is_empty() {
            c.args(["-m", spec.model]);
        }
        c.arg("-");
        Ok(c)
    }
    fn parse(&self, line: &str) -> Vec<Event> {
        stream::codex(line)
    }
}

/// An agent that opens in a terminal, reading charted's MCP settings from the working
/// directory. Its sign-in is its own: there is no check for it.
pub struct TerminalAgent {
    id: &'static str,
    label: &'static str,
    install_url: &'static str,
    login: &'static [&'static str],
}

impl Provider for TerminalAgent {
    fn probe(&self, launch: &Launcher) -> Probe {
        probe_program(self, launch)
    }
    fn id(&self) -> &'static str {
        self.id
    }
    fn label(&self) -> &'static str {
        self.label
    }
    fn runs(&self) -> Runs {
        Runs::Terminal
    }
    fn install_url(&self) -> &'static str {
        self.install_url
    }
    fn sign_in(&self, _has_login: bool) -> Vec<String> {
        self.login.iter().map(|s| s.to_string()).collect()
    }
    fn terminal(&self, prompt: &str) -> Option<Vec<String>> {
        let p = prompt.to_string();
        Some(match self.id {
            // opencode.json in the working directory.
            "opencode" => vec!["opencode".into(), "--prompt".into(), p],
            // .cursor/mcp.json.
            "cursor-agent" => vec!["cursor-agent".into(), "agent".into(), "--".into(), p],
            // A workspace .mcp.json loads only once the folder is trusted, so it's named.
            "copilot" => vec![
                "copilot".into(),
                "--additional-mcp-config".into(),
                "@.mcp.json".into(),
                "--interactive".into(),
                p,
            ],
            // .gemini/settings.json.
            "gemini" => vec!["gemini".into(), "--prompt-interactive".into(), p],
            _ => return None,
        })
    }
    fn terminal_files(&self, spec: &TerminalSpec) -> Vec<TerminalFile> {
        let servers = json!({ "mcpServers": { "charted": spec.server() } }).to_string();
        let mut files = vec![TerminalFile::instructions("AGENTS.md", spec.prompt)];
        match self.id {
            "opencode" => files.push(TerminalFile::settings(
                "opencode.json",
                json!({ "mcp": { "charted": { "type": "local", "command": [spec.exe, "mcp", "--socket", spec.socket], "environment": { "CHARTED_AGENT_TOKEN": spec.token } } } }).to_string(),
            )),
            "cursor-agent" => files.push(TerminalFile::settings(".cursor/mcp.json", servers)),
            "copilot" => files.push(TerminalFile::settings(".mcp.json", servers)),
            "gemini" => {
                files.push(TerminalFile::settings(".gemini/settings.json", servers));
                files.push(TerminalFile::instructions("GEMINI.md", spec.prompt));
            }
            _ => {}
        }
        files
    }
}

/// How a program ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ran {
    /// There is no such program.
    Missing,
    /// It couldn't be started.
    Failed(String),
    /// It was still running when its time was up, and was ended.
    TimedOut,
    Done {
        code: Option<i32>,
        out: String,
        err: String,
    },
}

/// The most of a program's output that is kept.
const OUTPUT_MAX: u64 = 64 * 1024;

/// How long a check's command may take.
pub const PROBE_WAIT: Duration = Duration::from_secs(6);

/// Starts the providers' programs: from the search path, or the tests' stand-ins.
#[derive(Debug, Clone)]
pub struct Launcher {
    /// `CHARTED_AGENT_CMD`: the stand-in for [`STAND_IN`]'s requests. With it nothing
    /// real is found or started: a test never reaches a real agent.
    pub stand_in: Option<Vec<String>>,
    /// `CHARTED_AGENT_PROBE`: a stand-in for every provider's checks, run as
    /// `<stand-in> <id> <arguments>`; exit code 127 for `--version` is "not installed".
    pub probe: Option<Vec<String>>,
    /// Where programs are looked for (else `charted_core::os::search_path`).
    pub path: Option<std::ffi::OsString>,
    pub wait: Duration,
}

fn words(var: &str) -> Option<Vec<String>> {
    let v = std::env::var(var).ok()?;
    let w: Vec<String> = v.split_whitespace().map(str::to_string).collect();
    (!w.is_empty()).then_some(w)
}

impl Launcher {
    pub fn from_env() -> Self {
        Launcher {
            stand_in: words("CHARTED_AGENT_CMD"),
            probe: words("CHARTED_AGENT_PROBE"),
            path: None,
            wait: PROBE_WAIT,
        }
    }

    /// No real agent may be found or started.
    pub fn faked(&self) -> bool {
        self.stand_in.is_some() || self.probe.is_some()
    }

    /// Where `id`'s program is. With stand-ins nothing real is looked for: [`STAND_IN`]
    /// exists, and with a stand-in for checks every other provider is asked of it too
    /// (it answers "not installed" itself, with exit code 127).
    pub fn find(&self, id: &str) -> Option<PathBuf> {
        if self.faked() {
            return (id == STAND_IN || self.probe.is_some()).then(|| PathBuf::from(id));
        }
        match &self.path {
            Some(p) => charted_core::os::find_program_in(p, id),
            None => charted_core::os::find_program(id),
        }
    }

    /// The path to show (a stand-in has none).
    fn shown(&self, path: PathBuf) -> Option<PathBuf> {
        (!self.faked()).then_some(path)
    }

    fn slow(&self, p: &dyn Provider, args: &str) -> String {
        format!(
            "{} didn't answer `{} {args}` within {} seconds",
            p.label(),
            p.id(),
            self.wait.as_secs().max(1)
        )
    }

    /// `p`'s own program, as a request starts it: by its full path, with the search path
    /// as its PATH, without an inherited agent session, and on the account Omarchy has
    /// active.
    pub fn program(&self, p: &dyn Provider) -> Command {
        let mut c = match &self.path {
            Some(path) => match charted_core::os::find_program_in(path, p.id()) {
                Some(found) => Command::new(found),
                None => Command::new(p.id()),
            },
            None => program(p.id()),
        };
        prepare(&mut c, p);
        c
    }

    /// Runs `p`'s program with `args` for a check, for at most `wait`.
    pub fn run(&self, p: &dyn Provider, args: &[&str]) -> Ran {
        let mut c = match (&self.probe, &self.stand_in) {
            (Some(probe), _) => {
                let mut c = Command::new(&probe[0]);
                c.args(&probe[1..]).arg(p.id());
                c
            }
            // A stand-in agent with no stand-in for checks: nothing is run.
            (None, Some(_)) => {
                return Ran::Done {
                    code: None,
                    out: String::new(),
                    err: String::new(),
                };
            }
            (None, None) => self.program(p),
        };
        c.args(args);
        match run(c, self.wait) {
            Ran::Done {
                code: Some(127), ..
            } if self.probe.is_some() && args == ["--version"] => Ran::Missing,
            ran => ran,
        }
    }
}

/// Starts `cmd` from the search path, by its full path. On Windows an npm `.cmd` shim is
/// skipped for the node script it runs, since cmd.exe mangles arguments with line breaks
/// (the agent's instructions).
pub fn program(cmd: &str) -> Command {
    let mut c = resolve(cmd);
    // What it starts in turn (node, for one installed with npm) is found the same way.
    if let Some(path) = charted_core::os::search_path() {
        c.env("PATH", path);
    }
    c
}

fn resolve(cmd: &str) -> Command {
    let Some(path) = charted_core::os::find_program(cmd) else {
        return Command::new(cmd);
    };
    if cfg!(windows)
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd"))
        && let Some(dir) = path.parent()
        && let Ok(shim) = std::fs::read_to_string(&path)
        && let Some(script) = charted_core::os::npm_shim_script(&shim, dir)
        && script.is_file()
    {
        let node = Some(dir.join("node.exe"))
            .filter(|n| n.is_file())
            .or_else(|| charted_core::os::find_program("node"));
        if let Some(node) = node {
            let mut c = Command::new(node);
            c.arg(script);
            return c;
        }
    }
    Command::new(path)
}

/// The environment a provider's program gets, for a request and a check alike (so a
/// check answers for the account a request would use).
pub fn prepare(cmd: &mut Command, p: &dyn Provider) {
    // A charted started from an agent's terminal mustn't pass that agent's session on.
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy().to_string();
        if k == "CLAUDECODE"
            || k == "CLAUDE_PID"
            || k == "CLAUDE_EFFORT"
            || k.starts_with("CLAUDE_CODE_")
        {
            cmd.env_remove(&k);
        }
    }
    // The account Omarchy has active for the agent.
    if cfg!(target_os = "linux")
        && let Some(home_env) = p.home_env()
        && std::env::var_os(home_env).is_none()
        && charted_core::os::find_program("omarchy-agent-account-home").is_some()
        && let Ok(out) = Command::new("omarchy-agent-account-home")
            .arg(p.id())
            .output()
    {
        let home = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !home.is_empty() {
            cmd.env(home_env, home);
        }
    }
}

/// Runs `cmd` to its end or for `wait`, whichever is first, keeping what it printed. It
/// gets no input and no window.
pub fn run(mut cmd: Command, wait: Duration) -> Ran {
    use std::io::Read;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Its own process group, so ending it reaches what it started.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console window flashes up.
        cmd.creation_flags(0x0800_0000);
    }
    // "Text file busy": the program's file is still open for writing somewhere, for a
    // moment (an agent updating itself; in the tests, another thread's fork holding a
    // script just written). It is tried again briefly before that counts as a failure.
    let mut busy = 0;
    let mut child = loop {
        match cmd.spawn() {
            Ok(c) => break c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ran::Missing,
            Err(e) if cfg!(unix) && e.raw_os_error() == Some(26) && busy < 20 => {
                busy += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Ran::Failed(e.to_string()),
        }
    };
    // Read on threads of their own: a full pipe would stall the program.
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.by_ref().take(OUTPUT_MAX).read_to_end(&mut text);
                let _ = std::io::copy(&mut pipe, &mut std::io::sink());
            }
            let _ = tx.send(String::from_utf8_lossy(&text).to_string());
        });
        rx
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as _));
    let err = read(child.stderr.take().map(|p| Box::new(p) as _));
    let start = Instant::now();
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if start.elapsed() < wait => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                #[cfg(unix)]
                // SAFETY: signals the program's own process group.
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Ran::TimedOut;
            }
        }
    };
    // Something it started may still hold the pipes: don't wait on that for long.
    let rest = Duration::from_secs(1);
    Ran::Done {
        code,
        out: out.recv_timeout(rest).unwrap_or_default(),
        err: err.recv_timeout(rest).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(code: i32, out: &str) -> Ran {
        Ran::Done {
            code: Some(code),
            out: out.into(),
            err: String::new(),
        }
    }

    #[test]
    fn versions_are_read() {
        assert_eq!(version("2.1.34 (Claude Code)\n").as_deref(), Some("2.1.34"));
        assert_eq!(version("codex-cli 0.98.0").as_deref(), Some("0.98.0"));
        assert_eq!(version("v1.2.3-beta.1").as_deref(), Some("1.2.3-beta.1"));
        assert_eq!(version("no version here"), None);
        assert_eq!(version(""), None);
    }

    #[test]
    fn claude_code_says_whether_it_is_signed_in() {
        let signed_in = r#"{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","email":"someone@example.com"}"#;
        assert_eq!(
            claude_auth(&done(0, signed_in)),
            (
                SignIn::SignedIn {
                    method: Some("claude.ai".into())
                },
                None
            )
        );
        let signed_out = "{\n  \"loggedIn\": false,\n  \"authMethod\": \"none\"\n}\n";
        assert_eq!(claude_auth(&done(1, signed_out)), (SignIn::SignedOut, None));
        // Only the method: "none" is signed out, whatever the exit code.
        assert_eq!(
            claude_auth(&done(0, r#"{"authMethod":"none"}"#)).0,
            SignIn::SignedOut
        );
        assert_eq!(
            claude_auth(&done(0, r#"{"authMethod":"api_key"}"#)).0,
            SignIn::SignedIn {
                method: Some("api_key".into())
            }
        );
        // A method that isn't a plain word is not shown.
        assert_eq!(
            claude_auth(&done(0, r#"{"loggedIn":true,"authMethod":"<b>x</b>"}"#)).0,
            SignIn::SignedIn { method: None }
        );
    }

    #[test]
    fn claude_codes_exit_code_stands_in_for_json() {
        assert_eq!(
            claude_auth(&done(0, "Logged in\n")).0,
            SignIn::SignedIn { method: None }
        );
        assert_eq!(claude_auth(&done(1, "")).0, SignIn::SignedOut);
        // Garbage with an exit code that says nothing: unknown, with a reason that
        // doesn't repeat the output.
        let (state, error) = claude_auth(&done(2, "%%% {not json} someone@example.com"));
        assert_eq!(state, SignIn::Unknown);
        assert!(!error.unwrap().contains("example.com"));
        assert_eq!(
            claude_auth(&done(0, "{broken")).0,
            SignIn::SignedIn { method: None }
        );
        let (state, error) = claude_auth(&Ran::TimedOut);
        assert_eq!(state, SignIn::Unknown);
        assert!(error.unwrap().contains("in time"));
        assert_eq!(claude_auth(&Ran::Missing).0, SignIn::Unknown);
    }

    #[test]
    fn codex_is_unknown_unless_it_says() {
        assert_eq!(
            codex_auth(&done(0, "Logged in using ChatGPT\n")).0,
            SignIn::SignedIn {
                method: Some("chatgpt".into())
            }
        );
        assert_eq!(
            codex_auth(&done(0, "Logged in using an API key - sk-***\n")).0,
            SignIn::SignedIn {
                method: Some("api_key".into())
            }
        );
        // It prints to standard error.
        let on_err = Ran::Done {
            code: Some(1),
            out: String::new(),
            err: "Not logged in\n".into(),
        };
        assert_eq!(codex_auth(&on_err).0, SignIn::SignedOut);
        // An exit code alone says nothing either way.
        assert_eq!(codex_auth(&done(1, "error: unexpected")).0, SignIn::Unknown);
        assert_eq!(codex_auth(&done(0, "")).0, SignIn::Unknown);
        assert_eq!(codex_auth(&Ran::TimedOut).0, SignIn::Unknown);
    }

    #[test]
    fn only_the_vendors_install_pages_open() {
        for p in all() {
            assert!(is_vendor_page(p.install_url()), "{}", p.id());
            assert!(p.install_url().starts_with("https://"));
        }
        assert!(!is_vendor_page(
            "https://code.claude.com/docs/en/setup/../x"
        ));
        assert!(!is_vendor_page("https://code.claude.com/"));
        assert!(!is_vendor_page("http://opencode.ai/docs/"));
        assert!(!is_vendor_page("https://opencode.ai/docs/?next=evil"));
    }

    #[test]
    fn providers_are_as_they_were() {
        let ids: Vec<_> = all().iter().map(|p| p.id()).collect();
        assert_eq!(
            ids,
            [
                "claude",
                "codex",
                "opencode",
                "cursor-agent",
                "copilot",
                "gemini"
            ]
        );
        assert_eq!(
            get("claude").unwrap().models(),
            ["", "opus", "sonnet", "haiku"]
        );
        assert_eq!(get("codex").unwrap().models(), [""]);
        for p in all() {
            let pane = p.runs() == Runs::Pane;
            assert_eq!(pane, matches!(p.id(), "claude" | "codex"));
            assert_eq!(p.terminal("hi").is_some(), !pane);
            // A sign-in is the vendor's own program, never a token command.
            let login = p.sign_in(true);
            assert_eq!(login[0], p.id());
            assert!(!login.iter().any(|w| w.contains("token")));
        }
        assert!(get("nothing").is_none());
    }

    fn args(c: &Command) -> Vec<String> {
        c.get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect()
    }

    #[test]
    fn requests_start_locked_to_charteds_tools() {
        let mcp = ["mcp".to_string(), "--socket".to_string(), "/s".to_string()];
        let spec = TurnSpec {
            exe: Path::new("/bin/charted"),
            mcp_args: &mcp,
            token: "tok",
            model: "sonnet",
            session: Some("abc"),
            prompt: "PROMPT",
        };
        let a = args(&Claude.turn(Command::new("claude"), &spec).unwrap());
        assert_eq!(
            a[..4],
            ["-p", "--output-format", "stream-json", "--verbose"]
        );
        assert_eq!(a[4], "--mcp-config");
        let config: Value = serde_json::from_str(&a[5]).unwrap();
        assert_eq!(config["mcpServers"]["charted"]["command"], "/bin/charted");
        assert_eq!(
            config["mcpServers"]["charted"]["env"]["CHARTED_AGENT_TOKEN"],
            "tok"
        );
        assert_eq!(
            a[6..],
            [
                "--strict-mcp-config",
                "--tools",
                "",
                "--allowedTools",
                "mcp__charted__*",
                "--permission-mode",
                "dontAsk",
                "--setting-sources",
                "project",
                "--max-turns",
                "40",
                "--append-system-prompt",
                "PROMPT",
                "--model",
                "sonnet",
                "--resume",
                "abc"
            ]
        );
        let fresh = TurnSpec {
            model: "",
            session: None,
            ..spec
        };
        let a = args(&Claude.turn(Command::new("claude"), &fresh).unwrap());
        assert!(!a.contains(&"--model".to_string()));
        assert_eq!(a[a.len() - 2], "--session-id");

        let spec = TurnSpec {
            session: Some("abc"),
            model: "gpt",
            ..fresh
        };
        let a = args(&Codex.turn(Command::new("codex"), &spec).unwrap());
        assert_eq!(
            a[..7],
            [
                "exec",
                "resume",
                "abc",
                "--json",
                "--skip-git-repo-check",
                "-s",
                "read-only"
            ]
        );
        assert_eq!(a.iter().filter(|x| *x == "--disable").count(), 11);
        assert!(a.contains(&"approval_policy=\"never\"".to_string()));
        assert!(
            a.contains(&"mcp_servers.charted.default_tools_approval_mode=\"approve\"".to_string())
        );
        assert!(a.contains(&"mcp_servers.charted.command=\"/bin/charted\"".to_string()));
        assert!(a.contains(&"mcp_servers.charted.args=[\"mcp\",\"--socket\",\"/s\"]".to_string()));
        assert!(a.contains(&"mcp_servers.charted.env={CHARTED_AGENT_TOKEN=\"tok\"}".to_string()));
        assert!(a.contains(&"developer_instructions=\"PROMPT\"".to_string()));
        assert_eq!(a[a.len() - 3..], ["-m", "gpt", "-"]);
        assert!(OPENCODE.turn(Command::new("opencode"), &spec).is_err());
    }

    #[test]
    fn a_session_id_is_never_an_option() {
        for ok in [
            "fake-session",
            "0199a213-81c0-7800-8aa1-bbab2a035a53",
            "a_b",
        ] {
            assert!(plain_id(ok), "{ok}");
        }
        let long = "a".repeat(129);
        for bad in [
            "",
            "--dangerously-skip-permissions",
            "-c",
            "a b",
            "a;b",
            "a/b",
            "a\nb",
            &long,
        ] {
            assert!(!plain_id(bad), "{bad}");
        }
        let mcp = ["mcp".to_string()];
        let spec = TurnSpec {
            exe: Path::new("/bin/charted"),
            mcp_args: &mcp,
            token: "tok",
            model: "",
            session: Some("--dangerously-skip-permissions"),
            prompt: "PROMPT",
        };
        // Whatever the caller checked, neither agent is handed it.
        let a = args(&Claude.turn(Command::new("claude"), &spec).unwrap());
        assert!(!a.iter().any(|x| x.contains("dangerously")) && !a.contains(&"--resume".into()));
        assert_eq!(a[a.len() - 2], "--session-id");
        let a = args(&Codex.turn(Command::new("codex"), &spec).unwrap());
        assert!(!a.iter().any(|x| x.contains("dangerously")) && !a.contains(&"resume".into()));
    }

    #[test]
    fn terminal_agents_get_their_own_settings() {
        let spec = TerminalSpec {
            exe: Path::new("/bin/charted"),
            socket: "/s",
            token: "tok",
            prompt: "PROMPT",
        };
        let names = |p: &TerminalAgent| -> Vec<&str> {
            p.terminal_files(&spec).iter().map(|f| f.name).collect()
        };
        assert_eq!(names(&OPENCODE), ["AGENTS.md", "opencode.json"]);
        assert_eq!(names(&CURSOR), ["AGENTS.md", ".cursor/mcp.json"]);
        assert_eq!(names(&COPILOT), ["AGENTS.md", ".mcp.json"]);
        assert_eq!(
            names(&GEMINI),
            ["AGENTS.md", ".gemini/settings.json", "GEMINI.md"]
        );
        // Whatever holds the token is marked, so the host keeps it private and removes it.
        for p in [&OPENCODE, &CURSOR, &COPILOT, &GEMINI] {
            for f in p.terminal_files(&spec) {
                assert_eq!(f.secret, f.text.contains("tok"), "{} {}", p.id, f.name);
                assert_eq!(f.secret, !f.name.ends_with(".md"), "{} {}", p.id, f.name);
            }
        }
        let files = COPILOT.terminal_files(&spec);
        let v: Value = serde_json::from_str(&files[1].text).unwrap();
        assert_eq!(
            v["mcpServers"]["charted"]["args"],
            json!(["mcp", "--socket", "/s"])
        );
        assert_eq!(
            COPILOT.terminal("go").unwrap(),
            [
                "copilot",
                "--additional-mcp-config",
                "@.mcp.json",
                "--interactive",
                "go"
            ]
        );
        assert!(Claude.terminal("go").is_none());
    }

    /// Fake programs in a folder of their own, found through a launcher's path.
    #[cfg(unix)]
    mod fakes {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        fn launcher(dir: &Path, wait: Duration) -> Launcher {
            // /usr/bin and /bin for the shell the fakes are written in.
            let path = std::env::join_paths([dir, Path::new("/usr/bin"), Path::new("/bin")]);
            Launcher {
                stand_in: None,
                probe: None,
                path: Some(path.unwrap()),
                wait,
            }
        }

        fn fake(dir: &Path, name: &str, script: &str) {
            let path = dir.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        const CLAUDE_HELP: &str = r#"if [ "$1 $2" = "auth --help" ]; then printf 'Commands:\n  login [options]   Sign in\n  status [options]  Show\n'; exit 0; fi"#;
        const WAIT: Duration = Duration::from_secs(20);

        #[test]
        fn a_missing_program_is_not_installed() {
            let dir = tempfile::tempdir().unwrap();
            let p = Claude.probe(&launcher(dir.path(), WAIT));
            assert!(!p.installed && !p.ready());
            assert_eq!((p.path, p.version, p.error), (None, None, None));
            assert_eq!(p.sign_in, SignIn::Unknown);
        }

        #[test]
        fn a_signed_in_claude_code_is_ready() {
            let dir = tempfile::tempdir().unwrap();
            fake(
                dir.path(),
                "claude",
                &format!(
                    r#"if [ "$1" = "--version" ]; then echo "2.1.34 (Claude Code)"; exit 0; fi
{CLAUDE_HELP}
if [ "$1 $2" = "auth status" ]; then echo '{{"loggedIn":true,"authMethod":"claude.ai","email":"someone@example.com"}}'; exit 0; fi
exit 9"#
                ),
            );
            let p = Claude.probe(&launcher(dir.path(), WAIT));
            assert!(p.installed && p.ready());
            assert_eq!(p.path, Some(dir.path().join("claude")));
            assert_eq!(p.version.as_deref(), Some("2.1.34"));
            assert_eq!(
                p.sign_in,
                SignIn::SignedIn {
                    method: Some("claude.ai".into())
                }
            );
            assert_eq!(p.error, None);
            assert_eq!(p.sign_in_command, ["claude", "auth", "login"]);
        }

        #[test]
        fn a_signed_out_claude_code_is_not_ready() {
            let dir = tempfile::tempdir().unwrap();
            fake(
                dir.path(),
                "claude",
                &format!(
                    r#"if [ "$1" = "--version" ]; then echo "2.1.34 (Claude Code)"; exit 0; fi
{CLAUDE_HELP}
echo '{{"loggedIn":false,"authMethod":"none"}}'; exit 1"#
                ),
            );
            let p = Claude.probe(&launcher(dir.path(), WAIT));
            assert!(p.installed && !p.ready());
            assert_eq!(p.sign_in, SignIn::SignedOut);
        }

        #[test]
        fn an_old_claude_code_is_never_asked_for_its_status() {
            let dir = tempfile::tempdir().unwrap();
            let asked = dir.path().join("asked");
            // No `auth` command: its help is the program's own, and "auth status" would
            // be taken as a request.
            fake(
                dir.path(),
                "claude",
                &format!(
                    r#"if [ "$1" = "--version" ]; then echo "1.0.0 (Claude Code)"; exit 0; fi
if [ "$2" = "--help" ]; then printf 'Usage: claude [options] [prompt]\n'; exit 0; fi
touch {}"#,
                    asked.display()
                ),
            );
            let p = Claude.probe(&launcher(dir.path(), WAIT));
            assert!(p.installed && p.ready());
            assert_eq!(p.sign_in, SignIn::Unknown);
            assert_eq!(p.sign_in_command, ["claude"]);
            assert!(!asked.exists());
        }

        #[test]
        fn garbage_is_unknown() {
            let dir = tempfile::tempdir().unwrap();
            fake(
                dir.path(),
                "claude",
                &format!(
                    r#"if [ "$1" = "--version" ]; then echo "nonsense"; exit 0; fi
{CLAUDE_HELP}
echo '<<<>>> %%'; exit 3"#
                ),
            );
            let p = Claude.probe(&launcher(dir.path(), WAIT));
            assert!(p.installed && p.ready());
            assert_eq!(p.version, None);
            assert_eq!(p.sign_in, SignIn::Unknown);
            assert!(p.error.is_some());
        }

        #[test]
        fn a_program_that_hangs_is_given_up_on() {
            let dir = tempfile::tempdir().unwrap();
            fake(dir.path(), "claude", "sleep 30");
            let started = Instant::now();
            let p = Claude.probe(&launcher(dir.path(), Duration::from_millis(300)));
            assert!(started.elapsed() < Duration::from_secs(10));
            assert!(p.installed);
            assert_eq!(p.sign_in, SignIn::Unknown);
            assert!(p.error.unwrap().contains("didn't answer"));

            // Only its sign-in check hangs.
            fake(
                dir.path(),
                "claude",
                &format!(
                    r#"if [ "$1" = "--version" ]; then echo "2.1.34"; exit 0; fi
{CLAUDE_HELP}
sleep 30"#
                ),
            );
            let p = Claude.probe(&launcher(dir.path(), Duration::from_secs(3)));
            assert_eq!(p.version.as_deref(), Some("2.1.34"));
            assert_eq!(p.sign_in, SignIn::Unknown);
            assert!(p.error.unwrap().contains("in time"));
        }

        #[test]
        fn codex_is_checked_through_its_own_command() {
            let dir = tempfile::tempdir().unwrap();
            fake(
                dir.path(),
                "codex",
                r#"if [ "$1" = "--version" ]; then echo "codex-cli 0.98.0"; exit 0; fi
if [ "$1 $2" = "login --help" ]; then printf 'Commands:\n  status  Show login status\n'; exit 0; fi
if [ "$1 $2" = "login status" ]; then echo "Not logged in" >&2; exit 1; fi"#,
            );
            let p = Codex.probe(&launcher(dir.path(), WAIT));
            assert_eq!(p.version.as_deref(), Some("0.98.0"));
            assert_eq!(p.sign_in, SignIn::SignedOut);
            assert_eq!(p.sign_in_command, ["codex", "login"]);

            // One without `login status`: unknown, not signed out.
            fake(
                dir.path(),
                "codex",
                r#"if [ "$1" = "--version" ]; then echo "codex-cli 0.1.0"; exit 0; fi
exit 2"#,
            );
            let p = Codex.probe(&launcher(dir.path(), WAIT));
            assert!(p.ready());
            assert_eq!(p.sign_in, SignIn::Unknown);
        }

        #[test]
        fn a_terminal_agent_has_a_version_and_no_sign_in_check() {
            let dir = tempfile::tempdir().unwrap();
            let asked = dir.path().join("asked");
            fake(
                dir.path(),
                "gemini",
                &format!(
                    r#"if [ "$1" = "--version" ]; then echo "0.30.1"; exit 0; fi
touch {}"#,
                    asked.display()
                ),
            );
            let p = GEMINI.probe(&launcher(dir.path(), WAIT));
            assert!(p.ready());
            assert_eq!(p.version.as_deref(), Some("0.30.1"));
            assert_eq!(p.sign_in, SignIn::Unknown);
            assert!(!asked.exists());
            assert!(!OPENCODE.probe(&launcher(dir.path(), WAIT)).installed);
        }

        #[test]
        fn a_stand_in_answers_checks_and_hides_real_programs() {
            let dir = tempfile::tempdir().unwrap();
            // A real program on the path, which a test must never reach.
            let reached = dir.path().join("reached");
            fake(dir.path(), "codex", &format!("touch {}", reached.display()));
            fake(
                dir.path(),
                "stand-in",
                &format!(
                    r#"[ "$1" = "claude" ] || exit 127
shift
if [ "$1" = "--version" ]; then echo "9.9.9 (stand-in)"; exit 0; fi
{CLAUDE_HELP}
echo '{{"loggedIn":false}}'; exit 1"#
                ),
            );
            let l = Launcher {
                probe: Some(vec![dir.path().join("stand-in").display().to_string()]),
                ..launcher(dir.path(), WAIT)
            };
            let p = Claude.probe(&l);
            assert_eq!(p.version.as_deref(), Some("9.9.9"));
            assert_eq!(p.sign_in, SignIn::SignedOut);
            assert_eq!(p.path, None);
            assert!(!Codex.probe(&l).installed);
            assert!(!reached.exists());

            // A stand-in that answers for Codex as well: it is installed and signed in
            // by the stand-in's word, and the real program is still not reached.
            fake(
                dir.path(),
                "stand-in-both",
                r#"[ "$1" = "codex" ] || exit 127
shift
if [ "$1" = "--version" ]; then echo "codex-cli 0.98.0"; exit 0; fi
if [ "$1 $2" = "login --help" ]; then printf 'Commands:\n  status  Show login status\n'; exit 0; fi
if [ "$1 $2" = "login status" ]; then echo "Logged in using ChatGPT"; exit 0; fi
exit 64"#,
            );
            let both = Launcher {
                probe: Some(vec![dir.path().join("stand-in-both").display().to_string()]),
                ..launcher(dir.path(), WAIT)
            };
            let p = Codex.probe(&both);
            assert!(p.installed && p.ready());
            assert!(matches!(p.sign_in, SignIn::SignedIn { .. }));
            assert_eq!(p.path, None);
            assert!(!Claude.probe(&both).installed);
            assert!(!reached.exists());

            // A stand-in agent alone: Claude Code is there, and nothing is run.
            let l = Launcher {
                stand_in: Some(vec!["node".into(), "fake-agent.mjs".into()]),
                ..launcher(dir.path(), WAIT)
            };
            let p = Claude.probe(&l);
            assert!(p.ready());
            assert_eq!((p.version, p.sign_in), (None, SignIn::Unknown));
            assert!(!Codex.probe(&l).installed);
            assert!(!reached.exists());
        }

        #[test]
        fn output_is_kept_and_a_full_pipe_does_not_stall() {
            let mut c = Command::new("/bin/sh");
            c.args([
                "-c",
                "head -c 300000 /dev/zero | tr '\\0' 'x'; echo end >&2; exit 4",
            ]);
            let Ran::Done { code, out, err } = run(c, WAIT) else {
                panic!("didn't finish");
            };
            assert_eq!(code, Some(4));
            assert_eq!(out.len() as u64, OUTPUT_MAX);
            assert_eq!(err, "end\n");
            assert_eq!(run(Command::new("/no/such/program"), WAIT), Ran::Missing);
        }
    }
}
