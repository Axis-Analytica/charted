# Changelog

The format is [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/). Entries up to 1.7.0 were written
afterwards from the Git history and the docs.

## [Unreleased]

### Added

- A new Welcome screen: *Open a Power BI project* is the main action, with the sample's
  page drawn in the current theme, a place to start from a file, and a link to the
  documentation.
- Get data: one dialog with a drop zone, recent files, a searchable list of sources and
  a preview of the first rows with the detected types. *Load* brings the data in;
  *Transform first* opens the query editor on it. With no project open, the first file
  names a new one.
- Drop a CSV, Excel, JSON or Parquet file on the window to open it in Get data. A
  dropped Power BI project asks you to choose it in the file dialog (the window gets a
  dropped file without its folder).
- The import report says what to do next for every line, and offers to open Transform
  data when the next step is there.
- `.pbix` and `.pbit` files open as charted projects, with their pages, visuals, measures,
  tables, relationships and the data the `.pbix` holds, as of its last refresh in Power
  BI. The rows stay until a refresh or an edited query loads newer ones, and calculated
  columns and tables keep Power BI's values until something they read changes. The import
  is one way (charted doesn't write `.pbix` files) and has not been checked against Power
  BI itself. A file that can't be opened (encrypted, connected to a model elsewhere, or of
  an unsupported kind) says why and what to do.
- A measure can name a column of its own table without the table, as in
  `SUM ( [Amount] )`.
- Power BI imports bring bookmarks (page, filters, slicer choices, sorting), slicer
  choices, more kinds of filter conditions, and visuals inside groups. Reports in the
  older format also bring their custom theme, visual filters, sorting, renamed fields and
  tooltip and drill-through pages. Filters that can't be read are listed in the import
  report; before, they were left out without a word.
- macOS (universal `.dmg`, ad-hoc signed) and Windows (`.msi`) builds from the release
  workflow, with native title bars, the system's theme and language, and the system
  keychains. No release carries them yet.
- DAX checked against Power BI with a conformance harness, and more functions: date and
  time, statistical aggregates, math, text, information and bit functions.
- FORMAT with Power BI's format strings: the named formats, custom number formats
  (sections, scaling commas, exponents, literal text), custom date and time formats, a
  computed format string and the locale argument. The same engine formats in the
  queries and in the reference interpreter. Not yet checked against Power BI.
- IFERROR, ISERROR and ERROR. An error raised while an iterator inside IFERROR reads
  its rows is not caught and fails the visual (docs/KNOWN-LIMITS.md).
- JSON columns in the query editor: parse, expand to columns or rows, and move to a new
  table.
- A security policy, a privacy statement, a code of conduct and third-party licences.
- App themes: Pine (the new default off Omarchy), Evergreen, Harbor, Paper, Graphite,
  Ember and Orchid restyle the whole app and the reports that follow it, with a theme
  gallery that previews as you point. *Match system* follows light and dark mode.
- The sample opens on a designed *Sales overview* page, with measures that compare with
  the year before.
- Cards can show a change under the value (a second measure, up or down, good or bad),
  with the label above and the value at the start.
- macOS: charted's own menu bar (charted, File, Edit, View, Window, Help). Its items
  follow the app: Undo names the change it would undo, Save is off when nothing changed,
  and the menus are in your language. *Open recent* lists your projects.
- *Open project* (Ctrl+O, ⌘O) and *Open the sample project* work with a project open.
- The Agent pane says when the agent you chose is signed out while another one is
  ready, and offers that one.

### Changed

- Slicers with thousands of values are quick: the list draws only the rows in view, so
  5,000 values search, select and clear in well under a second instead of 5 to 13 s.
  The list follows the keyboard (arrows, Home, End, Page Up and Down, Space), and
  Shift+click or Shift+Space picks a range.
- Visuals filtered by hundreds or thousands of chosen values query several times
  faster.
- A report with no theme of its own follows the app theme. Off Omarchy that was a fixed
  dark or light palette with square corners; it is now Pine or Evergreen with round
  ones. Under Omarchy nothing changes: charted still follows the desktop.
- A visual's border shows without its background (they were tied together).
- Quitting and closing always ask about unsaved changes. Ctrl+Q, Ctrl+W and Ctrl+S (⌘ on
  a Mac) work wherever the keyboard is, including the DAX editor and text fields in the
  Format pane, and so do Ctrl+N, Ctrl+K and the view keys.
- New project, Open, a recent project and Import ask before replacing a project with
  unsaved changes. *Don't save* discards them only once the next project opens.
- Ctrl+W on the Welcome screen closes the window (not under Omarchy).
- macOS: the window's top bar no longer repeats the project's name and the File menu;
  the title bar says "— Edited" when there are changes. ⌘M is *New measure* everywhere;
  Minimize is in the Window menu.
- macOS and Windows: the top bar's *Close project* button is gone (it sat under the
  window's own close button on Windows). Use the File menu or Ctrl+W.
- Leaving a report page stops its queries that haven't answered yet, and saving writes
  only the files that changed.
- The documentation is reorganised: a short handoff, and separate pages for the
  architecture, traps and known limits.
- "Let the agent see data" is now stored with your user settings. Turn it on again for
  projects where you had it on.
- The agent runs in a folder in charted's state folder, not inside the project. An
  agent conversation from 1.7.0 or earlier stays visible, but a follow-up starts a new
  session with the agent.

### Fixed

- Importing a Power BI project and exporting it again no longer loses queries. Power
  Query charted can't run is kept word for word and exported unchanged, and so are a
  table's partitions when it has several or one that isn't M, functions, parameters,
  staging queries, query groups, data sources and refresh policies. The import report
  lists them as kept, Transform data shows their M, and a query they use by name can't
  be renamed or removed. Nobody has opened such an export in Power BI Desktop yet.
- macOS: ⌘Q from the DAX editor, from a text field in the Format pane, or from the menu
  quit without asking about unsaved changes, and ⌘W from a text field asked about
  quitting instead of closing the project.
- Several results now match Power BI, such as TOPN ordering, gapped DATEADD and 64-bit
  integer text.
- Projects with a table that has only measures (no columns) can be refreshed, and such a
  table imports.
- A matrix without column fields showed no values.
- A calculated column that subtracts dates was blank when its type was a number.
- A file dropped on the window and then cancelled in Get data no longer leaves its copy
  in the project's `data` folder (repeated tries piled up `orders (2).csv`,
  `orders (3).csv`). The copy stays only when something is loaded from it.
- A message that repeats one already on screen replaces it; the same refusal twice no
  longer stacks two identical messages.
- macOS: View > *Enter full screen* reads *Exit full screen* while the window is in full
  screen, however it got there.
- macOS: Quit from the Dock menu, logging out and restarting ask about unsaved changes
  before charted goes, as ⌘Q does.
- macOS: in a text field, Edit > *Redo* is enabled only when there is typing to redo.
- The times in the Recent list ("4 minutes ago") follow the app's language; in Arabic
  they stayed English.
- macOS: search boxes no longer get the system's typing-suggestion bubble under them.
- A visual's query that was cancelled or replaced just as it started could run to its end
  in the background. It now always stops.

### Security

- Importing a Power BI project or file no longer looks for data files on network paths it
  names (`\\server\share`): on Windows, looking is enough to contact that server and offer
  it your sign-in. The tables come in empty until you locate the file or refresh. Opening
  a project waits in the same way until you have done so for that project on this
  computer. That is kept outside the project, so a project someone sends can't claim it.
  Projects that already load files from a network path ask for one *Refresh* after the
  update.
- Data that came with a Power BI import is only read from the project's own folder.
  Cached data that holds views or macros, which charted never makes, is thrown away and
  loaded again.
- A crafted custom column formula could run SQL, including reading files, from a project
  or from an agent's draft that had not been applied. 1.7.0 and earlier are affected.
- A `.chartedz` bundle could plant a data cache, an agent conversation, the data access
  setting or agent hooks. Unpacking leaves these out and limits what it writes.
- Importing and exporting keep file paths inside their folders, and malformed or deeply
  nested input is refused rather than crashing charted.
- Updated `calamine`, `serde_json`, `url` and `cookie` for published advisories.

## [1.7.0] - 2026-10-31

### Added

- The agent looks at pages it builds, follows project instructions (`agent.md`), formats
  the whole report in one step and sets layer order.
- `charted mcp --project DIR`: the agent's tools with no window open.
- Fifteen bundled fonts, fonts you add, and markdown in text boxes and agent replies.

## [1.6.0] - 2026-10-31

### Added

- Layout profiles, docked and floating panes, side-by-side views and hideable buttons.
  The agent can set these too.

## [1.5.0] - 2026-10-31

### Added

- An agent inside the app (Claude Code or Codex) that builds pages and edits the model
  while you watch, with data access off by default and query changes as drafts.

## [1.4.0] - 2026-10-30

### Added

- Field parameters, calculation groups, roles with *View as*, what-if parameters, a
  theme editor and more of Power BI's theme files.

[Unreleased]: https://github.com/Axis-Analytica/charted/compare/v1.7.0...HEAD
[1.7.0]: https://github.com/Axis-Analytica/charted/compare/v1.6.0...v1.7.0
[1.6.0]: https://github.com/Axis-Analytica/charted/compare/v1.5.0...v1.6.0
[1.5.0]: https://github.com/Axis-Analytica/charted/releases/tag/v1.5.0
