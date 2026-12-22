# charted

A lightweight, local-first Power BI Desktop alternative for [Omarchy](https://omarchy.org).

Load data, build a semantic model with relationships and DAX measures, explore it in a
fast data grid, and design interactive reports, all on your own machine. Models are
stored as [Apache Ossie](https://ossie.apache.org/) documents and export to Power BI
projects (PBIP/TMDL/PBIR), so your work is never locked in. Power BI projects import,
with a report of anything that doesn't come across.

> **Status:** v1.7.0. Get and shape data, model it, write DAX (time intelligence,
> calculated tables and columns, calculation groups), build interactive reports with
> drill-down, drill-through, bookmarks and parameters, preview row-level security, and
> move projects to and from Power BI. New in 1.5: an agent inside the app (Claude Code
> or Codex) that builds pages and edits the model as you watch. New in 1.6: layout
> profiles, floating and docked panes, side-by-side views, and hideable buttons. New in
> 1.7: the agent checks its pages by looking at them and follows project instructions;
> fifteen bundled fonts plus your own; markdown in text boxes. See
> [Install](#install) and what comes next in
> [docs/ROADMAP.md](docs/ROADMAP.md).

**Ask for a dashboard, get one.** One request to the in-app agent builds an in-depth
customer page on the sample: slicers, headline numbers, charts, a matrix and a
top-customers table, checked against the data as it goes (sped up while it works):

![One request in the Agent pane builds a customer analysis page with slicers, cards, charts, a matrix and a table, then a region slicer cross-filters it](docs/media/agent-build.gif)

**Restyle it in a sentence.** "Make it purple please, with Helvetica for the fonts":

![One short request turns the dashboard purple with new fonts](docs/media/agent-restyle.gif)

<sub>Videos: [building](docs/media/agent-build.mp4), [restyling](docs/media/agent-restyle.mp4). Recorded with `bin/demo` and Claude Code.</sub>

![charted's report view: a card, a column chart, a matrix of sales by category and year with Camping selected, cross-filtering a line chart and a region slicer](docs/screenshots/report.png)

| | |
|---|---|
| ![The Trends page with a TOTALYTD measure open in the formula bar](docs/screenshots/dax.png) | ![Searching the visual gallery, and the Fields pane's right-click menu](docs/screenshots/visuals.png) |
| Time intelligence and the DAX formula bar | Searching visuals; right-click a table for new measures, quick measures and columns |
| ![The model view: the sample's star schema with its relationships](docs/screenshots/model.png) | ![The query editor cleaning a messy store list, with its applied steps](docs/screenshots/query.png) |
| The model view | Transform data, with applied steps, profiles and M |
| ![Importing a Power BI project, with a report of what didn't come across](docs/screenshots/import.png) | ![The welcome screen](docs/screenshots/welcome.png) |
| Opening a Power BI project | Start from scratch, a project, or the sample |

## Install

On Omarchy or any Arch-based system (x86_64 or aarch64), install the release build as
a pacman package:

```sh
mkdir -p ~/src/charted-bin && cd ~/src/charted-bin
curl -LO https://raw.githubusercontent.com/Axis-Analytica/charted/v1.7.0/pkgbuild/PKGBUILD-bin
mv PKGBUILD-bin PKGBUILD
makepkg -si
```

Or build it yourself from a checkout (Rust, Node and pnpm needed):

```sh
git clone https://github.com/Axis-Analytica/charted && cd charted
bin/setup          # toolchains and dependencies
bin/install        # builds a release and installs it as a pacman package
```

charted then appears in the launcher (Super+Space) and opens `.charted` projects,
`.chartedz` bundles and Power BI `.pbip` files. The release tarballs and their checksums
are on the [releases page](https://github.com/Axis-Analytica/charted/releases).

### macOS and Windows (preview)

charted also runs on macOS (Apple silicon and Intel) and Windows 10/11, but **these
builds are not in a release yet**: the latest release, v1.7.0, has Linux files only. A
`.dmg` and an `.msi` will be attached to the next release. Until then the only way to
get them is to build them; the release workflow (`.github/workflows/release.yml`) shows
how.

The builds aren't signed yet, so the system will warn the first time:

- **macOS:** open the `.dmg` and drag charted into Applications. If macOS says it
  can't verify the developer, open System Settings → Privacy & Security and choose
  **Open Anyway**. If it says charted "is damaged", run
  `xattr -dr com.apple.quarantine /Applications/charted.app` in Terminal once.
- **Windows:** run the `.msi`. If SmartScreen stops it, choose **More info → Run
  anyway**.

On macOS and Windows, charted follows the system's light or dark mode and language,
and PDF export goes through the system's print dialog (choose "Save as PDF"). The
agent runs [Claude Code](https://claude.com/claude-code) or Codex, which you install and
sign in to yourself; *AI setup* (in the Agent pane, the command palette and the Welcome
screen) shows what is installed and signed in, opens the vendor's own install page and
sign-in, and picks up either as soon as it is done.

## What works today

**The app**
- A native window for Omarchy that follows your theme, corner rounding, animations
  setting and language live (English, Danish and Arabic so far, right-to-left included).
- Projects as plain folders: the model in `model.ossie.yaml`, load queries in `queries/`,
  the report in `report/` (one small JSON file per page and visual, so changes diff
  well in git), data cached in DuckDB. Atomic saves, crash recovery, unlimited undo.
- No telemetry. The network is used for database connectors (downloaded once you
  agree), the sources a project reads from the web or a server, and your agent if you
  use one: see [docs/PRIVACY.md](docs/PRIVACY.md).

**Getting and shaping data**
- Start a new project (Ctrl+N) and get data into it, or open an existing one.
- A query editor in the spirit of Power Query: applied steps you can select, rename,
  reorder, edit and delete, with each step's SQL and its Power Query M side by side.
- About 25 transforms: remove or keep rows, promote headers, change types, filter,
  replace values, split and merge columns, custom and conditional columns, group by,
  pivot and unpivot, fill down, merge and append queries, and more.
- JSON inside a column (a CSV field holding objects or lists): *Parse JSON* shows the
  fields it found, expands objects into typed columns and lists into rows, and can move
  the column out into a table of its own, linked by the keys you pick.
- Column profiles (quality and distribution) over the first 1,000 rows or all of them.
- Sources: CSV, Excel (with a sheet navigator), JSON, Parquet, a folder of files, files
  on the web, and SQLite and PostgreSQL (their connectors are downloaded only after you
  agree; passwords stay in your desktop keyring). charted notices when a source file
  changes.
- Awkward files read right: UTF-16 and Western European (Windows) text, semicolons with
  decimal commas, ragged rows, title lines above the header, and a column whose type
  changes far down a file. Each text file's delimiter, encoding and decimal separator are
  shown and can be changed.

**Data view**
- A virtual grid that scrolls 10 million rows at 60 fps: sort, filter, find, copy.
- Column properties (type, format string, summarisation, sort-by column, data category)
  and column statistics.
- Calculated columns written in DAX, with `RELATED`.

**Model view**
- The tables laid out as a star, with relationship lines showing cardinality, filter
  direction and inactive relationships.
- Drag one column onto another to relate them; charted counts the keys and suggests the
  cardinality.
- Both-direction filtering, refused (as Power BI does) where it would create two paths.
- Mark a table as a date table, or generate one (years, quarters, months, weekdays, a
  fiscal year) related to your date columns.

**DAX**
- A Monaco editor with autocomplete, parameter hints, hover help, errors as you type and
  a formatter, running in WebAssembly.
- A compiler from DAX to DuckDB SQL covering filter context, `CALCULATE` and its filter
  functions, iterators with context transition, `USERELATIONSHIP`, variables,
  `SWITCH`, text and date functions (`FORMAT`, `SUBSTITUTE`, `DATE`, `EOMONTH`,
  `DATEDIFF`…) and time intelligence (`SAMEPERIODLASTYEAR`, `DATEADD`, `PARALLELPERIOD`,
  `TOTALYTD`/`QTD`/`MTD` with fiscal years, rolling windows with `DATESINPERIOD` and
  `DATESBETWEEN`, `PREVIOUS…`/`NEXT…`). It is checked against an independent reference interpreter with hundreds of
  fixed cases and thousands of random ones. [docs/dax-support.md](docs/dax-support.md)
  lists what is supported.

**Reports**
- A page canvas with snapping, alignment, multiple pages, and report, page and visual
  filters (basic, advanced, top N).
- Search the visual gallery (type "donut", press Enter) and every slicer; a slicer's
  search finds values past the ones it lists, and *Select all* selects what you found.
- Right-click a table or field in the Fields pane: new measure, quick measure or column,
  rename, hide, delete, properties. Quick measures write the DAX for totals, averages
  and counts, per-category values, percentage of total, year-to-date and
  year-over-year, ratios and differences.
- Visuals: card, table, matrix (with subtotals), clustered and stacked column and bar,
  line, pie, donut, scatter/bubble, slicer (list, dropdown, range, relative date), text
  box, image and shape.
- Cross-filtering and highlighting between visuals, Ctrl-click to add to a selection, and
  per-visual interaction settings (filter, highlight or none).
- Drill down, up and through hierarchies (Year → Quarter → Month), drill-through pages
  that open filtered to the data point you right-clicked, and bookmarks you step through
  with the keyboard.
- Focus mode, show as a table, and export a visual's data to CSV.
- Themes: one theme restyles charted itself and your reports together. Pine (the
  default look, with Evergreen as its dark counterpart), Harbor, Paper, Graphite, Ember
  and Orchid, *Match system* for light and dark, or the Omarchy desktop theme followed
  live. A report follows the app theme until you pin one to it: a built-in theme, an
  imported Power BI theme file, or your own from the theme editor.

**Interop and scripting**
- Export to a Power BI project: PBIP with the model in TMDL (tables, measures,
  calculated columns, relationships, Power Query partitions) and the report in PBIR
  (pages, visuals, filters, drill-through, themes), checked against Microsoft's schemas.
  Optionally copy the data files into the export and set the folder Power BI reads them
  from (for opening it on Windows).
- Import Power BI projects (TMDL or `model.bim`, PBIR or the older `report.json`): the
  model, the Power Query that reads files (on disk or the web), and the report, with an
  import report of what charted can't use yet. An export imports back unchanged.
  Public Power BI projects are part of the tests (`bin/corpus`). What comes across, and
  what doesn't yet: [docs/powerbi.md](docs/powerbi.md).
- `.chartedz` bundles: a whole project in one file to share. Export or import Apache
  Ossie with a diff preview.
- **An agent inside the app.** The Agent pane (Ctrl+I) asks the agent already on your
  desktop (Claude Code or Codex, Omarchy's default) to build or change things: "Build a
  page with sales by month as a line, sales by category as a donut and a region
  slicer." Each change lands live while you watch, and a whole request undoes in one
  step. It works through charted's own tools (pages, visuals, filters, themes,
  bookmarks, measures, columns, tables, relationships, roles, calculation groups,
  parameters, and Power Query drafts you apply). It sees your model's names and the
  totals it checks, and rows only if you let it. With data access it can also look at a
  page to check the layout. Rules for a project ("always use the Date table", "titles in
  sentence case") go in its instructions (`agent.md`), which it follows on every request.
  It runs the agent's own app with your own sign-in to it, which charted never sees;
  *AI setup* shows each agent's state and lets you test it. Other agents open in a
  terminal with the same tools, and `charted mcp --project DIR` serves them to agents
  run elsewhere.
- **Make it yours.** Layout profiles (Standard, Report + model, Two report pages, and
  your own): dock panes left or right or float them, put the model (or a second report
  page) beside the report, and hide buttons and menu items you never use. Profiles export
  and import as files. Or ask the agent to do it.
- A command line for scripts and agents, all with `--json`: `charted check`,
  `charted query` (including `--visual`), `charted export pbip|ossie`, `charted import`,
  `charted import-pbip`,
  `charted sample create` and `charted skill install`.
- The "Harbor & Pine Outfitters" sample: a deterministic retail star schema at any scale
  up to 10 million rows (`charted sample create <dir> [--scale 10m]`).

## Development

```sh
bin/setup          # one-time: Rust, pnpm, wasm-bindgen and UI dependencies via mise
bin/dev            # run the app with hot reload
bin/test           # full suite: Rust, DAX differential tests, WebAssembly, TypeScript, i18n, end-to-end
bin/checkpoint m6  # milestone review: screenshots plus a live demo (docs/demos/)
bin/build          # release build; bin/install packages and installs it
```

charted is a Tauri 2 app: a Rust core (DuckDB, the semantic model, the DAX compiler) and
a React UI rendered by WebKitGTK. See `docs/` for the milestone demos, performance notes
and the DAX support list, `docs/HANDOFF.md` for the current state and
`docs/ARCHITECTURE.md` for the architecture. To contribute, see
[CONTRIBUTING.md](CONTRIBUTING.md) (and [AGENTS.md](AGENTS.md) if you work with a coding
agent). Problems go in [issues](https://github.com/Axis-Analytica/charted/issues/new/choose);
ideas and questions in [Discussions](https://github.com/Axis-Analytica/charted/discussions).
Report vulnerabilities privately, as [SECURITY.md](SECURITY.md) says. Releases are
listed in [CHANGELOG.md](CHANGELOG.md).

## Roadmap

| Milestone | Scope | Status |
|---|---|---|
| M0 | Spine: shell, project format, Ossie I/O, sample data, Omarchy integration, CLI | Done |
| M1 | Data view: virtual grid, sort/filter, column properties, statistics | Done |
| M2 | First report: canvas, visuals, measures, filters | Done |
| M3 | Real modeling: relationships, DAX language service and compiler, Power BI export | Done |
| M4 | Interactivity: cross-filter/highlight, slicers, matrix, themes | Done |
| M5 | Query editor: applied steps, transforms, profiling, more sources | Done |
| M6 | Interop and release: time intelligence, drill, bookmarks, PBIP import, packaging | Done |
| v1.x | Modelling and DAX, more visuals, report building, interop depth | [Planned](docs/ROADMAP.md) |
| M7 | An agent inside charted that builds report pages on request | Done ([demo](docs/demos/m7.md)) |
| M8 | Reshape the tool: layout profiles, docked or floating panes, side-by-side views, hidden buttons; the agent can do it too | Done ([demo](docs/demos/m8.md)) |
| M9 | A deeper agent: it sees pages, follows project instructions, formats the whole report, works without the window, and is measured | Done ([demo](docs/demos/m9.md)) |

## License

Apache-2.0. See [LICENSE](LICENSE). The sample data is synthetic and released under CC0.
