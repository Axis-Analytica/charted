# charted

**The AI-native BI tool that runs on your computer.** Shape your data, model it in DAX, and
design interactive reports, on Mac, Windows and Linux. Work by hand, or with the AI agent you
already have. Free, open source, and no account.

<img src="site/public/img/summary-light.webp" alt="An executive summary open in charted: revenue, gross profit and gross margin beside their change on the year before, a line chart of profit by month, bars of what each product line gained or lost, and a table of every product line">

<sub>One of the five sample reports that come with charted. The data in every picture here is made up.</sub>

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

<table>
  <tr>
    <td width="50%"><img src="site/public/img/transform-light.webp" alt="The query editor: a messy list of stores cleaned in seven applied steps, the profile of each column, and the same query written in Power Query's M"><br><b>Shape:</b> applied steps, column profiles, and the SQL and M behind them</td>
    <td width="50%"><img src="site/public/img/model-light.webp" alt="The model view: six tables of a sales model and the relationships between them"><br><b>Model:</b> tables, relationships and measures</td>
  </tr>
  <tr>
    <td width="50%"><img src="site/public/img/design-light.webp" alt="A report page with one bar chosen: the other visuals follow it, and the Format pane is open beside the page"><br><b>Design:</b> choose a bar, and the rest of the page follows</td>
    <td width="50%"><img src="site/public/img/own-light.webp" alt="The same report in another theme, with the fields on the left and the model beside the page"><br><b>Arrange:</b> your panes, your theme, the model beside the page</td>
  </tr>
</table>

**Three ways to start.**

- **Your data:** drop a file on the window, look at its first rows, and load it.
- **A Power BI file, on a Mac too:** `.pbix` files come in with the data they hold, and `.pbip`
  projects with their model and report. Every import ends with a list of what didn't come across
  and what to do next.
- **A schema:** no data yet, or none you may show to an AI? Paste the table definitions, and
  design on made-up rows, which charted marks as made up in every view.

<table>
  <tr>
    <td width="50%"><img src="site/public/img/schema-light.webp" alt="Start from a schema: pasted table definitions on the left, and the tables, types and relationships charted read from them on the right"><br>Table definitions in, a model with made-up rows out</td>
    <td width="50%"><img src="site/public/img/import-light.webp" alt="The report after opening a Power BI project: what came across, the one visual that did not, and what to do about it"><br>What an import tells you</td>
  </tr>
</table>

**Make it yours.** Drag panes to any edge, put the model beside the page, hide the buttons you
don't use, pick one of 15 themes, and save it as a layout.

<table>
  <tr>
    <td width="33%"><img src="docs/screenshots/theme-orchid.webp" alt="The sample sales report in Orchid, a light theme in purple"><br>Orchid</td>
    <td width="33%"><img src="docs/screenshots/theme-paper.webp" alt="The sample sales report in Paper, a light theme in white and blue"><br>Paper</td>
    <td width="33%"><img src="docs/screenshots/theme-evergreen.webp" alt="The sample sales report in Evergreen, a dark theme in green"><br>Evergreen</td>
  </tr>
  <tr>
    <td width="33%"><img src="docs/screenshots/theme-harbor.webp" alt="The sample sales report in Harbor, a dark theme in navy and teal"><br>Harbor</td>
    <td width="33%"><img src="docs/screenshots/theme-graphite.webp" alt="The sample sales report in Graphite, a dark theme in grey and blue"><br>Graphite</td>
    <td width="33%"><img src="docs/screenshots/theme-ember.webp" alt="The sample sales report in Ember, a dark theme in brown and orange"><br>Ember</td>
  </tr>
</table>

<sub>The other pictures are in Pine, or Paper. charted can also follow your system's light and dark.</sub>

**Bring your own agent.** Ask Claude Code or Codex, inside charted, for a page, a measure, a new
look or another layout. Each change appears as you watch, and one Undo takes a whole request
back. You install the agent and sign in with its own program; charted never sees a password,
key or token.

![A report on rented flats with the Agent pane open below it: the end of Claude Code's answer, what the request cost, and a button that undoes all of it](docs/screenshots/agent.webp)

<sub>What Claude Code made of one request: a few sentences and a pasted schema, in about three and
a half minutes. Nothing was edited afterwards. [All the trial's results](docs/agent-trial.md), the failures too.</sub>

**Your work is in files you can read.** A project is a folder of text that diffs in git, with the
data beside it. New projects go in `charted` in your home folder, which OneDrive and iCloud leave
alone, or in a folder you choose. If a save is cut short, by a power cut say, charted finishes it
when you next open the project.

**And back to Power BI.** Export a Power BI project (`.pbip`), or a template (`.pbit`) to hand over
as one file. Either way charted first lists what Power BI will show differently. Your own rows stay
out of a template unless you choose to put them in.

## What your AI sees

charted has no server and no telemetry. Without an agent, your data stays where you keep it.
From the next release on, it looks for a new version of itself once a day at most, sends nothing
about you to do so, and stops if you turn that off.

When you ask an agent for something, its maker receives your request, the names in your model,
and the totals that visuals show. It gets rows and pictures of pages only
if you allow that, or while charted made up all of a project's data. If even names or totals may
not leave your company, don't use an agent on that project.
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
- **Reading `.pbix` files:** 18 public files, made between 2018 and 2026, all open. A second,
  independent decoder counts the same rows in every stored table, and agrees on all 2,175 columns
  compared. The answers of their measures haven't been compared with Power BI Desktop yet: 178
  questions are ready for it.
- **Importing reports:** three Microsoft samples and one real report were compared with the Power BI
  service in December 2026. Nearly all the numbers compared agreed, and the ones that didn't
  were traced and fixed. The look comes close, with known differences.
- **Exporting:** in December 2026 the sample project was opened in Power BI Desktop and refreshed
  from its CSV and Parquet files, and its four headline numbers equal charted's. Six templates
  opened with their sample rows and look close to charted's pages. Reading a template's real source
  hasn't been tried.
- **Mac, Windows and Linux:** every change is tested on all three. By hand, charted has been used
  most on a Mac, and once on Windows 11: setting it up, designing, saving and removing it worked.
  A full working session on Windows is still to come.

Compare a few totals before you rely on them, and keep your original file.

**Not there yet:** saving a `.pbix`, custom visuals, street-level maps, R and Python visuals, DirectQuery and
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
