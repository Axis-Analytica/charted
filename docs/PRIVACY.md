# Privacy

charted runs on your computer. It has no account, no telemetry and no update check, and
it has no server of its own. This page lists what can leave your machine, and when.
The HTML comments name the code behind each statement, for checking it again.

## Nothing on its own

<!-- crates/*/Cargo.toml and src-tauri/Cargo.toml: no HTTP client at run time (ureq is a build dependency of libduckdb-sys). src-tauri/tauri.conf.json: CSP connect-src is 'self' and ipc. -->
charted's own code has no web client. The window may only connect to the app itself.

## DuckDB extensions

<!-- crates/core/src/sources.rs: Consent, load_extensions; crates/compiler/src/steps.rs: Source::extension; crates/core/src/session.rs: CoreError::Consent; crates/engine/src/db.rs: autoinstall and autoload off. -->
Files on the web, SQLite and PostgreSQL need DuckDB extensions (`httpfs`, `sqlite`,
`postgres`). charted asks before downloading one from `extensions.duckdb.org`. The
answer is remembered for your user account, for all projects. If DuckDB already has the
extension installed, charted uses it without asking.

## Data sources you or a project name

<!-- crates/core/src/sources.rs: prepare; crates/core/src/postgres.rs: Connection::attach; crates/core/src/session.rs: open_with loads tables with no cached data, refresh, apply_queries, prepared; crates/core/src/pbimport.rs: web sources are not loaded on import. -->
A query that reads a web address requests that address, and a PostgreSQL query connects
to that server with the password from your keyring. The connection only reads. It is
encrypted when the server offers that; charted does not check the server's certificate. A
server you have never given charted a password for is not contacted. This happens when the data loads:
opening a project that has no cached data yet, Refresh, editing queries and applying
them. Importing a Power BI project does not fetch web files; the first Refresh does.

A project written by someone else chooses these addresses and file paths. A path can be
on a network share, which your system contacts to read it.

## The agent

<!-- crates/agent/src/host.rs: send, command; provider.rs: Provider::turn; ui/src/agent/AgentConsent.tsx. -->
The agent is off until you send it a request, and charted asks once for each agent
before the first one. charted then starts the agent's command line tool on your
computer. That tool sends what it is given, and what it reads from charted, to the AI
provider you are signed in to, under that provider's terms. charted uses your account
there.

If your Codex settings add MCP servers of their own, Codex can use them too.

With each request charted sends:

<!-- crates/agent/src/host.rs: send, context; crates/agent/src/settings.rs: instructions; crates/agent/src/prompt.md. -->
- what you typed, the page you are on and the visuals you selected;
- charted's standing instructions to the agent;
- the project's instructions in `agent.md`, if it has any (the first 8,000 characters).

As the agent uses charted's tools it can read:

<!-- crates/agent/src/tools/read.rs: describe_model (made-up rows: charted_core::madeup::tables), describe_report, list_visual_types, check_dax. -->
- your model: table names and row counts, whether a table's rows are made up, column names, types and formats, measures and
  calculated columns and tables with their DAX, hierarchies, relationships,
  descriptions, and roles with their filter rules;
- your report: pages, visuals, titles, text boxes, formatting and filters, including the
  values filtered on;

<!-- crates/agent/src/tools/query.rs: describe, draft. -->
- your queries: the file paths, web addresses or database names they read, their steps
  (which can hold values you typed, such as filter values), and the columns and errors
  of a drafted change;

<!-- crates/agent/src/tools/read.rs: query_visual, query_fields, limit; tools/mod.rs: DATA_TOOLS. -->
- the totals that visuals show, or that it asks for, **with their category labels**, up
  to 50 rows at a time. This is so even with data access off, so labels taken from your
  data, such as customer names, can be among them;

<!-- crates/agent/src/tools/workspace.rs: describe_workspace, list_commands. -->
- your window layout, and how often you have used each button charted can hide;
- error messages from the tools, which can quote names and values.

<!-- crates/agent/src/tools/mod.rs: DATA_TOOLS; read.rs: sample_rows, distinct_values, limit. -->
Only with **Let the agent see data** on, for that project:

- rows of your tables (up to 50 at a time) and lists of a column's values (up to 100);
- totals up to 100 rows, and visuals that list rows;
- pictures of report pages, as you see them.

<!-- crates/agent/src/settings.rs: UserSettings::data_projects; host.rs: SetData. -->
That switch is stored with your user settings, not in the project, so a project someone
sends you cannot turn it on.

### Agents in a terminal

<!-- crates/agent/src/host.rs: open_terminal, start_terminal; provider.rs: Provider::terminal, terminal_files. -->
Agents that open in a terminal have their own tools and permissions too. They can read
files and run commands as that agent allows, and what they send is up to them. charted
does not show its consent dialog for these.

### AI setup

<!-- crates/agent/src/provider.rs: probe_program, claude_auth, codex_auth; host.rs: probe, sign_in, test. -->
To show whether an agent is installed and signed in, charted runs the agent's own
program on your computer and asks for its version and its sign-in status. Of the answer
it reads whether you are signed in and how (an account or an API key, as a word); it
keeps nothing else, and never reads, stores or sends a password, key or token. *Sign in*
opens the agent's own sign-in in a terminal, and *Install…* opens the vendor's own page
in your browser: what you do there is between you and the vendor.

*Test* sends the agent one fixed request, which reads charted's list of visual types.
Nothing from a project goes with it, so it is sent without the consent dialog.

### `charted mcp --project`

<!-- crates/cli/src/mcp.rs: serve_project. -->
This serves the same tools to an agent you run yourself. Data tools are included only
if you ask for them when starting it.

## Kept on your computer

<!-- crates/agent/src/transcript.rs; crates/core/src/project.rs: CACHE_DIR; crates/core/src/bundle.rs: write and unpack; .gitignore written by Project::save. -->
- The agent conversation is stored in the project, in `.cache/agent/chat.json`, with
  loaded data and recovery files elsewhere in `.cache`. Bundles leave `.cache` out, and
  the `.gitignore` charted writes ignores it. A copy of the whole folder includes it.

<!-- crates/core/src/postgres.rs: Connection::set_password, problem; crates/core/tests/postgres.rs: the_password_is_never_written_down. -->
- Database passwords are stored in your system's keyring, not in the project. They are not
  in bundles, exports, error messages or anything the agent can read. The project does
  hold the server's name, the database and your user name.

<!-- crates/core/src/crash.rs; src-tauri/src/main.rs: open_issue. -->
- After a crash charted can open a GitHub issue in your browser with the crash report
  filled in (the error, a backtrace and the version). The report is in the address of
  that page, so GitHub receives it when the page opens. It opens only when you choose
  to report it.
