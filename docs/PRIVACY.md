# Privacy

charted runs on your computer. It has no account and no telemetry, and it has no server of
its own. It asks GitHub once a day at most whether there is a newer version, which you can
turn off. This page lists what can leave your machine, and when.
The HTML comments name the code behind each statement, for checking it again.

## Nothing else on its own

<!-- crates/*/Cargo.toml: no HTTP client at run time (ureq is a build dependency of libduckdb-sys); src-tauri/Cargo.toml: tauri-plugin-updater brings the only one, used by src-tauri/src/updates.rs alone. src-tauri/tauri.conf.json: CSP connect-src is 'self' and ipc. -->
Looking for updates is the only thing charted's own code does on the web, and the only
thing charted does without being asked. The window may only connect to the app itself.

## Updates

<!-- crates/core/src/updates.rs: DAY, tick, check, download; src-tauri/src/updates.rs: ask, fetch; src-tauri/tauri.conf.json: plugins.updater. What is sent is tested in src-tauri/src/updates/tests.rs: a_signed_version_is_found_and_downloaded. -->
At most once a day while it is open, charted fetches one small file from GitHub, the same
for everybody:

`https://github.com/Axis-Analytica/charted/releases/latest/download/latest.json`

GitHub passes the request on to its own download servers (`githubusercontent.com`). The
request says nothing about you, your projects, your system or even your version of charted:
it names the software that asks (`tauri-plugin-updater` and that library's version), and
charted compares the version numbers on your computer. As with any web request, GitHub sees
your internet address; its own privacy statement covers what it does with that.

- **To turn it off:** *Help* (on a Mac, the *charted* menu) > *Check for updates…*, and clear
  *Check for updates automatically*. charted then asks only when you press *Check now* or
  choose that command.
- **Nothing is downloaded until you press *Download*.** That fetches the new version from the
  same place on GitHub. charted checks that it was signed by charted's makers, and throws it
  away if not. It is put in place only when you press *Restart and update*.
- **Copies from a package manager** (Homebrew, winget, pacman, a `.deb` or `.msi`) ask in the
  same way, and only tell you that there is a new version. They download nothing.
- **When there is no answer**, the daily check says nothing and waits for the next day.
- **A build with no signing key in it never asks**, and shows nothing about updates. That is
  every build until charted's makers have made their key, and always a development build.

What charted keeps about this, on your computer (`updates.json` among its settings): whether
the check is on, when it last asked, and the version it found.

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
- what you typed, the page you are on and the visuals you selected, or outside a report the
  names of the table, column, relationship or query you have open;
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
  of a drafted change. Of a query that charted only keeps from Power BI, it reads that it is
  there and not its text, which can have rows written in it;

<!-- crates/agent/src/tools/query.rs: columns, elsewhere; crates/core/src/session.rs: columns_only; crates/agent/tests/drafts.rs: a_draft_never_contacts_another_computer. -->
  Reading these, or drafting a change to one, contacts no web address, database or network
  share, and downloads nothing: the columns are those of the data that is loaded. Where that
  can't tell (a query never loaded, or a step changed before its last), charted reads a
  file on this computer to find out, also when its folder is one your system has connected from
  another computer, and leaves the columns of any other source unknown. A draft loads its data
  when you press *Apply*, and an agent can't press it;

<!-- crates/agent/src/tools/read.rs: query_visual, query_fields, limit; tools/mod.rs: DATA_TOOLS. -->
- the totals that visuals show, or that it asks for, **with their category labels**, up
  to 50 rows at a time. This is so even with data access off, so labels taken from your
  data, such as customer names, can be among them, and so can the one text a measure gives,
  such as the name of the best customer. A formula that joins values into one text
  (`CONCATENATEX`, `PATH`), and whatever uses it, is refused: that can be a whole column;

<!-- crates/agent/src/tools/workspace.rs: describe_workspace, list_commands. -->
- your window layout, and how often you have used each button charted can hide;
- error messages from the tools, which can quote names and values.

<!-- crates/agent/src/tools/mod.rs: DATA_TOOLS; read.rs: sample_rows, distinct_values, limit. -->
Only with **Let the agent see data** on, for that project:

- rows of your tables (up to 50 at a time) and lists of a column's values (up to 100);
- totals up to 100 rows, visuals that list rows, and formulas that join values into a text;
- the Power Query text that charted keeps from Power BI (its first 8,000 characters);
- pictures of report pages, as you see them.

<!-- crates/core/src/invented.rs: check; crates/agent/src/tools/mod.rs: call, sees_made_up; ui/src/report/plainShot.ts. -->
There is one exception, for projects that hold nothing real: **while charted made up every
row in a project**, the agent sees the same with the switch off. The Agent pane says so, with
a button to turn it off for that project. charted looks at the rows themselves before every
answer, and compares them with what it made up on this computer. So this stops at once,
also during a request, when anything else is there: a file or a database, typed rows, a date
table that charted didn't make as part of the schema, a changed value, or a project from
someone else. Pictures you put on a page are left out of what it sees then, and so are slicer
choices that aren't among the made-up values.

<!-- crates/agent/src/settings.rs: UserSettings::data_projects, hidden_made_up; host.rs: SetData, SetMadeUp. -->
Both are stored with your user settings, not in the project, and so is which rows charted
made up. A project someone sends you cannot turn either on.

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
This serves the same tools to an agent you run yourself. It gets rows and values only if you
start it with `--data`, or while charted made up every row in the project on this computer;
`--hide-made-up` turns that exception off. It gets no pictures of pages.

## Kept on your computer

<!-- crates/core/src/projectsdir.rs, synced.rs; crates/agent/src/transcript.rs; crates/core/src/project.rs: CACHE_DIR; crates/core/src/bundle.rs: write and unpack; .gitignore written by Project::save. -->
- New projects, with their data, go in a folder named `charted` in your home folder, and
  not in Documents, which OneDrive or iCloud may upload. You can choose another folder in
  *New project* or with *Folder for new projects…*. When that folder is one that OneDrive,
  iCloud Drive, Dropbox or Google Drive uploads, charted says so, as far as it can tell from
  the folder's name and place, the computer's settings and Dropbox's own list of its folders.
  It doesn't move projects you already have: one in a folder that is uploaded stays there.
- The agent conversation is stored in the project, in `.cache/agent/chat.json`, with
  loaded data and recovery files elsewhere in `.cache`. Bundles leave `.cache` out, and
  the `.gitignore` charted writes ignores it. A copy of the whole folder includes it.

<!-- crates/core/src/postgres.rs: Connection::set_password, problem; crates/core/tests/postgres.rs: the_password_is_never_written_down. -->
- Database passwords are stored in your system's keyring, not in the project. They are not
  in bundles, exports, error messages or anything the agent can read. The project does
  hold the server's name, the database and your user name.

<!-- crates/core/src/os.rs: state_dir; statemove.rs. -->
- Your settings, the list of recent projects, crash reports and the fonts you added are in
  `~/Library/Application Support/charted` on a Mac,
  `%LOCALAPPDATA%\io.github.axisanalytica.charted\state` on Windows and
  `~/.local/state/charted` on Linux. Uninstalling leaves them, except on
  Windows when you tick *Delete the application data* in the setup program's uninstaller. Projects are never deleted.

<!-- crates/core/src/crash.rs; src-tauri/src/main.rs: open_issue. -->
- After a crash charted can open a GitHub issue in your browser with the crash report
  filled in (the error, a backtrace and the version). The report is in the address of
  that page, so GitHub receives it when the page opens. It opens only when you choose
  to report it.
