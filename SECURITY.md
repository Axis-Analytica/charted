# Security

## Supported versions

Only the latest release gets security fixes. Please check a problem against it, or
against `main`, before reporting.

## Reporting a vulnerability

Report it privately, not in an issue or a discussion. On the repository's
[Security tab](https://github.com/Axis-Analytica/charted/security), choose **Report a
vulnerability** (GitHub's private vulnerability reporting).

Please include:

- the version or commit, and the operating system;
- what an attacker needs (for example: the user opens a bundle, imports a project, or
  sends a request to the agent);
- the steps to reproduce it, and the smallest file that shows it;
- what the attacker gets.

Leave out real data and credentials.

## Scope

In scope:

- the desktop app and the `charted` command line;
- the importers (Power BI projects, `model.bim`, Apache Ossie) and the exports;
- `.chartedz` bundles and opening a project someone else wrote;
- the agent's tool surface: the tools, the control socket and its tokens, and what each
  setting lets an agent see or change.

Out of scope:

- your AI provider and its command line tool (Claude Code, Codex and others);
- Power BI itself;
- reports that need an attacker who already controls your user account.

## The security model

What charted sets out to do. A way around any of these is worth reporting.

- **Local first.** The data is loaded and queried on your computer. charted has no
  account and no telemetry. [docs/PRIVACY.md](docs/PRIVACY.md) says what does leave the
  machine.
- **Few window permissions.** The window has Tauri's `core:default` permissions and
  charted's own commands, and a content security policy that loads scripts, images and
  connections from the app only. The only web pages it opens are charted's own GitHub
  issues, discussions and README (the Documentation link), and the AI agents' install
  pages.
- **The in-app agent works through charted's tools.** Claude Code is started with its
  own tools switched off and only charted's MCP server. Codex is started with its shell
  and other built-in tools switched off in a read-only sandbox, but MCP servers set up
  in your own Codex settings stay on. charted stops a request if it sees Claude Code
  offer another tool, or Codex run a command, change a file or search the web. The agent
  runs in a folder in charted's state folder, not in the project. Each request has its
  own token, which ends with the request.
- **Agents opened in a terminal are not restricted.** They have their own tools and
  permissions as well as charted's. Their token lasts until charted closes.
- **Data access is off until you turn it on**, for each project. Without it the agent
  can't list rows or values or see pages, but it does see totals with their labels (see
  the privacy statement). The one exception is a project where charted made up every row.
  That is checked at each call, from the loaded rows and a list in your own settings, never
  from what the project says about itself; what can't be checked counts as real. A way
  around it is a vulnerability: please report it.
- **Changes need you** where they cannot be undone: the agent drafts Power Query changes
  and you apply them, and it asks before deletes.
- **Downloads need you.** DuckDB's extensions (web files, SQLite, PostgreSQL) are
  downloaded only after you agree.

On Windows the control channel is a TCP port on the local machine, so the token is the
only barrier. A program running as you can read a token from the agent's command line or
settings files.

## Opening files from other people

A project says which files, web addresses and databases it reads. Opening it can read
them, because that is how its data loads. Consent for a DuckDB extension is remembered
for your user, not for one project: after you have agreed once, another project can use
it without asking. A project's `agent.md` is sent to your agent as instructions.

Treat a project, bundle or Power BI project from someone you don't trust as you would a
program from them.

A `.chartedz` bundle is unpacked without its cache, without Git's folder and without
coding agents' settings. A project folder you copy or clone yourself is opened as it
is, including its `.cache` folder.
