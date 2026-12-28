# charted

**The AI-native BI tool that runs on your computer.** Shape your data, model it in DAX, and
design interactive reports, on Mac, Windows and Linux. Work by hand, or with the AI agent you
already have. Free, open source, and no account.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/report-dark.png">
  <img src="docs/screenshots/report-light.png" alt="A sales report open in charted: four headline numbers beside their change on the year before, a line chart of sales by month, bars by category, a donut by region, and a table of the best-selling products">
</picture>

<sub>One of the sample reports that come with charted. Its data is made up.</sub>

> **Where it stands.** Work is under way towards the first release for Mac and Windows. The
> latest release, 1.7.0, is for Linux only and is well behind this page: to try what you see
> here, [build from source](#install). What comes next is in the
> [launch plan](docs/LAUNCH-PLAN.md).

## What it does

**From raw data to a finished report.**

- **Data:** CSV, Excel, JSON, Parquet, SQLite and PostgreSQL, cleaned in applied steps, each
  with its SQL and Power Query.
- **Model:** relationships, roles, calculation groups, date tables, and measures in DAX, with the
  SQL behind any of them.
- **Reports:** charts, tables, matrices, slicers, cross-filtering, drill-through, bookmarks and
  themes, and every row behind a visual out to CSV, Excel or Parquet. Five sample reports to
  learn from, or to use as templates.

**Three ways to start.**

- **Your data:** drop a file on the window, look at its first rows, and load it.
- **A Power BI file, on a Mac too:** `.pbix` files come in with the data they hold, and `.pbip`
  projects with their model and report. Every import ends with a list of what didn't come across
  and what to do next.
- **A schema:** no data yet, or none you may show to an AI? Paste the table definitions, and
  design on made-up rows, which charted marks as made up in every view.

**Make it yours.** Drag panes to any edge, put the model beside the page, hide the buttons you
don't use, pick one of seven themes, and save it as a layout.

**Bring your own agent.** Ask Claude Code or Codex, inside charted, for a page, a measure, a new
look or another layout. Each change appears as you watch, and one Undo takes a whole request
back. You install the agent and sign in with its own program; charted never sees a password,
key or token.

**Your work is in files you can read.** A project is a folder of text that diffs in git, with the
data beside it. New projects go in `charted` in your home folder, which OneDrive and iCloud leave
alone, or in a folder you choose. It goes back to Power BI as a Power BI project, after a list of what Power BI will
show differently.

| | |
|---|---|
| ![The model view: the sample's tables and the relationships between them](docs/screenshots/model.png) | ![The import report over a Power BI project that was just opened, listing a visual that didn't come across](docs/screenshots/import.png) |
| The model | What an import tells you |

## What your AI sees

charted has no server and no telemetry. Without an agent, your data stays where you keep it.
It looks for a new version of itself once a day at most, sends nothing to do so, and stops if
you turn that off.

When you ask an agent for something, its maker receives your request, the names in your model,
and the totals that visuals show. It gets rows and pictures
of pages only if you allow that, or while charted made up all of a project's data. If even names or totals
may not leave your company, don't use an agent on that project.
[docs/PRIVACY.md](docs/PRIVACY.md) has the full list.

## Install

**Mac and Windows:** there is no download yet. Signed installers are planned for the launch.

**From source**, on a Mac or Linux, with Rust, Node.js and pnpm:

```sh
git clone https://github.com/Axis-Analytica/charted && cd charted
bin/setup    # says what is missing, then fetches the rest
bin/dev      # builds charted and starts it
```

**Linux, release 1.7.0**, on Arch, Omarchy and other systems with `pacman`:

```sh
mkdir -p ~/src/charted-bin && cd ~/src/charted-bin
curl -L -o PKGBUILD https://raw.githubusercontent.com/Axis-Analytica/charted/v1.7.0/pkgbuild/PKGBUILD-bin
makepkg -si
```

Version 1.7.0 has security problems that are fixed in the source code
([changelog](CHANGELOG.md#unreleased)): with it, open only projects from people you trust.
Tarballs for other systems are on the
[releases page](https://github.com/Axis-Analytica/charted/releases).

## How far to trust it

- **DAX:** 4,198 of 4,200 test queries give the same answer in charted as in Power BI
  ([how](conformance/README.md)). The other two are a quirk of Power BI's that charted doesn't
  copy. Another 170 newer queries wait for Power BI's answers. charted evaluates [226 DAX functions](docs/dax-support.md).
- **Importing:** three Microsoft samples and one real report were compared with the Power BI
  service in December 2026. Nearly all the numbers compared agreed, and the ones that didn't
  were traced and fixed. The look comes close, with known differences.
- **Exporting:** in December 2026 the sample project was opened in Power BI Desktop and refreshed
  from its CSV and Parquet files, and its four headline numbers equal charted's. Six templates
  opened with their sample rows and look close to charted's pages. Reading a template's real source
  hasn't been tried.
- **Windows:** it passes the automated tests, and nobody has tried it by hand yet.

Compare a few totals before you rely on them, and keep your original file.

**Not there yet:** saving a `.pbix`, custom visuals, maps, R and Python visuals, DirectQuery and
live connections, and publishing. Many-to-many relationships filter, but that hasn't been compared
with Power BI yet. A table from a source charted can't read, such as SQL Server, has rows only if the `.pbix` held
them. More in [what comes across](docs/powerbi.md) and [known limits](docs/KNOWN-LIMITS.md).

## Contributing

A Power BI file that doesn't import well is the most useful thing you can send:
[open an import issue](https://github.com/Axis-Analytica/charted/issues/new?template=import.yml).
Bugs go in [issues](https://github.com/Axis-Analytica/charted/issues/new/choose), ideas and
questions in [Discussions](https://github.com/Axis-Analytica/charted/discussions), and
vulnerabilities [in private](SECURITY.md).

For code, start with [CONTRIBUTING.md](CONTRIBUTING.md), or [AGENTS.md](AGENTS.md) if you work
with a coding agent. charted is a Tauri app with a Rust core on DuckDB and a React UI.
[docs/HANDOFF.md](docs/HANDOFF.md) has the current state and a map of the docs.

## Licence

Apache-2.0: see [LICENSE](LICENSE). The sample data is made up, and released under CC0.

---

charted works with Power BI project files. It is not affiliated with or endorsed by Microsoft.
Power BI is a trademark of Microsoft.
