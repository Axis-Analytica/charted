# Architecture

How charted is put together: the crates, the UI folders, how a request flows, the
decisions that are settled, and what each milestone added. For the current state and
what is next, read [HANDOFF.md](HANDOFF.md). For traps, read [GOTCHAS.md](GOTCHAS.md).

charted is a Tauri 2 app. A Rust core holds the semantic model, compiles DAX and Power
Query steps to SQL, and runs them on an embedded DuckDB 2.0. A React 19 UI draws it in
the system web view (WebKitGTK on Linux, WKWebView on macOS, WebView2 on Windows).

## Request flow

1. The UI sends a `Request` through `transport.rpc` (`ui/src/bridge/transport.ts`). The
   transport is Tauri's IPC in the desktop app, or a WebSocket to
   `charted-headless serve` in a browser (development and end-to-end tests).
2. `api::handle` (`crates/core/src/api.rs`) applies it and returns the whole `AppState`.
   It holds the `App`'s lock for that, except while a save, an export, an import or a new
   project works on the disk: edits and queries go on then, and requests that need the
   project whole (`Request::waits`: another save, closing, opening) wait for it
   (`turn.rs`). `App::handle` is the same for a caller that has the app to itself.
   Rust is the source of truth; the UI replaces its mirror. `AppState.revision` lets
   the UI keep the newer of a reply and a pushed state.
3. Data travels separately: `transport.data(DataRequest)` returns Arrow IPC bytes (rows)
   or JSON bytes. Data jobs are resolved under the `App` lock and run without it
   (`App::data_job`, then `DataJob::run`), so pages load in parallel. A newer visual
   query with the same tag interrupts the running one, and `DataRequest::Cancel` stops
   the queries of visuals that left the screen.
4. Every change to the model or the report is a typed `Change` committed through
   `Session::commit`. Each has an exact inverse, so undo and redo come for free. The
   report lives in `Model.report`, so the model and the report share one history.
5. TypeScript types in `ui/src/bridge/generated/` are written by ts-rs when `cargo test`
   runs. They are committed.

## Crates

| Crate | What it does |
|---|---|
| `crates/model` | Model and report types (`types.rs`, `report.rs`), `Change` with its inverse (`change.rs`), `History` with undo, redo, grouped commits and a saved marker (`history.rs`). Builds for wasm. |
| `crates/ossie` | Apache Ossie document types, the model to Ossie mapping, the `POWER_BI` and `CHARTED` vendor blobs (`stash.rs`), schema validation. Builds for wasm. |
| `crates/dax` | Lexer, error-tolerant Pratt parser, binder (`bind.rs`: names to ids, table expressions, filter arguments, row contexts), the shared library-function table (`library.rs`), the catalog that generates `docs/dax-support.md` (`catalog.rs`), calculation-item substitution (`calcitem.rs`), FORMAT and number-to-text rules (`format.rs`), and the editor services (`ide.rs`). Builds for wasm. |
| `crates/compiler` | `steps.rs`: a `Query {source, steps}` to one SELECT with a CTE per step, and to Power Query M. `mrefs.rs`: the names a piece of M uses. `mformula.rs`: custom-column formulas. `visual.rs`: a visual's measures to one SQL query. `interp.rs`: the reference interpreter used as the test oracle. `graph.rs`: relationship paths and ambiguity. `ossie.rs`: portable SQL written on save. `clock.rs`: a clock tests can fix. Builds for wasm. |
| `crates/engine` | The DuckDB wrapper (`db.rs`), Arrow IPC encoding, JSON and CSV output, SQL quoting. `tests/duckdb_behaviour.rs` pins the DuckDB behaviour the DAX work relies on. |
| `crates/tmdl` | Power BI formats. `lib.rs` writes PBIP and TMDL. `read.rs` reads TMDL and `model.bim`. `kept.rs` writes back what charted keeps without using it (M it can't run, partitions, refresh policies). `mquery.rs` recognises the M charted can load. `pbir.rs` exports and imports PBIR and reads the older `report.json`; `pbir/parts.rs` has what both formats share (filters, groups, bookmarks, themes), `pbir/format.rs` the table that maps formatting both ways, and `pbir/look.rs` the theme behind it (every colour is read there). `pbir/conditions.rs` writes filters, slicer choices and bookmarks, `pbir/lines.rs` analytics lines, `pbir/drawn.rs` what charted draws where nothing is set, and `pbir/check.rs` finds what an export can't carry (the export report). `tmsl.rs` turns the TMDL into a template's JSON model. `images.rs` checks pictures. Microsoft's PBIR schemas are vendored in `schema/pbir`, and the words of its theme schema in `schema/theme`. |
| `crates/pbix` | Unwraps `.pbix` and `.pbit` files into what `crates/tmdl` reads: the zip (`package.rs`), the model's XPress9 backup, streamed to a temporary file (`xpress9.rs`, `backup.rs`), its SQLite metadata (`metadata.rs`) as TMSL (`tmsl.rs`), and the older files' Power Query package (`mashup.rs`). `template.rs` writes a `.pbit`, as an experiment. Treats every file as hostile: all sizes and counts are held to `Limits`. Native only. |
| `crates/xpress9` | The decoder for the XPress9 compression of a `.pbix` model. Native only, no unsafe code. |
| `crates/vertipaq` | Decodes the column store inside a `.pbix`: dictionaries and segments to batches of values, checked against the file's own statistics. Reads slices, opens nothing. |
| `crates/core` | Everything with state. The project folder format (`project.rs`, `reportfile.rs`, `atomic.rs`), `Session` (history, recovery, lock, apply and refresh), the `App` and its request API (`api.rs`), and the feature modules listed below. |
| `crates/agent` | The in-app agent: its tools (`tools/`), field-name parsing (`names.rs`), page layout (`layout.rs`), the visual catalog (`catalog.rs`, `catalog.json`), dialog builders (`builders.rs`), the control socket and runner (`host.rs`, `transport.rs`), the agents themselves as providers (`provider.rs`), output parsing for Claude Code and Codex (`stream.rs`), chat history (`transcript.rs`), per-project instructions (`settings.rs`) and the system prompt (`prompt.md`). |
| `crates/cli` | The `charted-headless` binary: `check`, `query`, `export`, `import`, `import-pbip`, `start-from-schema`, `sample`, `skill`, `serve` (the development WebSocket server, `devserver.rs`) and `mcp` (`mcp.rs`). |
| `crates/schema` | *Start from a schema*: reads `CREATE TABLE` statements (`token.rs`, `sql.rs`, `sqltypes.rs`) or a plain list of tables and columns (`list.rs`) into a `Schema` with messages naming their lines, marks what it took from names (`guess.rs`), and makes up rows that fit and agree (`rows.rs`, `rows/agree.rs`, ChaCha8). Runs nothing and opens nothing. |
| `crates/samplegen` | The deterministic "Harbor & Pine" sample (ChaCha8, seed 42) and the gallery's four companies (`gallery/`), CC0. |
| `crates/wasm` | A wasm-bindgen wrapper around `crates/dax` for the editor. Built by `bin/wasm` into `ui/src/dax/pkg` (not tracked). |
| `src-tauri` | The `charted` desktop binary: commands, file pickers (`pick.rs`: the portal on Linux, Tauri's dialog plugin elsewhere), PDF and screenshots on Linux (`pdf.rs`, `screenshot.rs`), the close guard, and per-system bundle settings (`tauri.macos.conf.json`, `tauri.windows.conf.json`). |

### Modules of `crates/core`

| Module | What it does |
|---|---|
| `api.rs` | `Request`, `DataRequest`, `AppState`, tagged and interruptible data jobs, `shutdown`. |
| `session.rs` | Open, commit (type inference and model checks), undo and redo, calculated columns (`__calc_<id>` columns), apply queries, refresh, the date table wizard. |
| `dataview.rs` | The Data view: pages by rowid range, sorted or filtered order as an index table, distinct values, statistics, find. |
| `visualq.rs` | A report visual to a query: roles to groups and values, filters from the report, page, visual and slicers, highlight, matrix levels, drill. |
| `queryedit.rs` | Query editor previews, step info (SQL and M), profiles, and analyses (first row, split parts, types, JSON structure). |
| `sources.rs` | Excel to cached CSV, CSV detection, extension consent, source stamps. |
| `postgres.rs` | PostgreSQL: passwords in the system keyring, the read-only connection, the list of tables, how each column is read, and errors as what to do. |
| `madeup.rs` | A schema to tables with made-up rows: writes them as Parquet, says which tables have such rows now and where each table is in its database. |
| `stored.rs` | The rows inside a `.pbix`: each table to a Parquet file in the project (in batches, through a temporary DuckDB, with limits), which tables still show them, and Power BI's stored results of calculated columns and tables. |
| `pbit.rs`, `pbit/standins.rs` | The `.pbit` export: which rows it holds, what a person has to agree to first (`TemplateRows`), a last look for real rows in what is about to be written (`rows_left`), and the choice between the sample and the real source. `standins.rs` makes up rows for any model in a database of its own, so none of the project's can come along. |
| `interop.rs`, `pbimport.rs`, `bundle.rs` | Export PBIP and Ossie, import Ossie with a diff; import a Power BI project or a `.pbix` (both read into one `Content`, then one path makes the project); `.chartedz` bundles. |
| `calcgraph.rs`, `calcgroups.rs`, `fieldparams.rs`, `roles.rs` | The calculated-item dependency graph; calculation groups; field parameters; roles and *View as*. |
| `workspace.rs` | Layout profiles, kept per user in `<state dir>/workspace.json`, with their own undo. |
| `fonts.rs` | The user's font library, copied into a project when the report uses a font. |
| `os.rs` | Per-system helpers: home and state folders, canonical paths, program lookup with PATHEXT, npm shim to `node script` on Windows, process checks. |
| `projectsdir.rs`, `synced.rs` | Where new projects go (`charted` in the home folder, or the user's choice in `settings.json`), and which cloud service uploads a folder. |
| `saving.rs`, `atomic.rs`, `turn.rs` | How a save reaches the disk whole (see *A save*), files written safely and flushed together, and whose turn it is on the disk. |
| `autosave.rs` | Writes the recovery file behind the edits, the newest only; a save, a discard and closing wait for it. |
| `statemove.rs` | Windows: brings the settings out of the folder the program is installed in, once (see *GOTCHAS*, Platform). |
| `env/` | The desktop's theme, language and live watcher (Omarchy and Hyprland on Linux). |
| `apptheme.rs` | The app theme the user chose, kept in `<state dir>/settings.json` (the colours live in the UI). |
| `interfacesize.rs` | How large charted draws itself, kept in the same file. |
| `shell.rs` | What the desktop shell decides without a window toolkit, so it is tested where the app can't be built: the native menu bar as data and the smallest update to it, and whether a close or an exit may go ahead (`QuitGuard`). |
| `updates.rs` | Updates of charted itself: how this copy was installed, when to look, and what may happen next. The shell brings the network; the development server a script. |
| `relcheck.rs`, `reporttheme.rs`, `check.rs`, `crash.rs`, `recent.rs`, `sample.rs` | Relationship key counts; Power BI theme checks; `charted check`; the panic hook and crash log; recent projects; sample creation (the model, and its designed *Sales overview* page). |
| `gallery/` | The sample gallery: each sample's model and page are built without its data (`draft.rs` is what they are written with), so that `template.rs` can put them on the tables of a schema, by name. What the gallery says of each is `ui/src/gallery/samples.ts`. `ideas.rs` has the ready-made models of *Start from an idea*, each a schema, its measures and its page's fields, which go through the same template code; they aren't in the gallery. |

## The UI (`ui/src`)

| Folder | What it holds |
|---|---|
| `bridge/` | The transport (Tauri or WebSocket) and the generated types. |
| `state/` | zustand stores: the app mirror and `edit()` (`app.ts`), report view state (`report.ts`), the data selection for cross-filtering (`selection.ts`), drill, drill-through, slicer search, the agent, the theme draft, *View as*. |
| `app/` | The shell: `App.tsx`, the shortcuts and command registries, the layout model (`layout.ts`, `layoutModel.ts`, `LayoutMenu.tsx`), the File menu, the native menu bar (`nativeMenu.ts`, `menuSync.ts`), leaving a changed project (`leave.ts`, `projects.ts`), what frames the window (`platform.ts`), import report, crash notice, F6 regions. |
| `views/` | Welcome, `ProjectView` (the views and the split), the tables panel, the status bar, and `data/` (the Data view on Glide Data Grid). |
| `report/` | The report view: canvas (Moveable and Selecto), `VisualContainer`, the visual registry (`registry.ts`, `moreVisuals.ts`), the Fields, Visualizations, Filters, Bookmarks, Selection and Sync slicers panes, `PaneHost`, the formula bar, quick measures, themes and the theme editor, conditional formatting, parameters, calculation groups, roles, and `visuals/`. |
| `report/visuals/` | Card, multi-row card, Cartesian charts (ECharts), pie, scatter, waterfall, funnel, treemap, gauge, KPI, table, matrix, slicer, buttons, and text box, image and shape (`Decor.tsx`). |
| `model/` | The model view: pan and zoom canvas, elkjs layout in a worker, relationship and date table dialogs. |
| `schema/` | *Start from a schema*: the dialog, corrections kept apart from what was read (`edits.ts`), and the reader's messages for translation (`messages.ts`). |
| `ideas/` | *Start from an idea*: the words that lead to each ready-made model (`ideas.ts`), and the dialog, which opens one in *Start from a schema* or gives the words to the agent in a new, empty project (`state.ts`). |
| `query/` | The query editor: `QueryEditor`, `transforms.ts` (every transform's fields and step), `StepDialog`, `PreviewTable`, Get Data (`NewSource.tsx`), *Enter data*, CSV options, JSON columns (`json.ts`), the source banner. |
| `dax/` | The Monaco DAX editor and the wasm language service in a worker. Loaded lazily. |
| `agent/` | The Agent pane, consent, AI setup, and the off-screen page snapshot. While a report is on screen the pane is one of the report's; otherwise `AgentBeside` shows it beside the Data, Model or Transform data view, and `state/looking.ts` says what is open there. |
| `design/`, `kit/`, `format/`, `i18n/` | Theme tokens and fonts; shared components (dialogs, menus, markdown); the display format-string engine; translations. |

End-to-end specs are in `ui/e2e/` (Playwright, Chromium against the real core). The demo
recording script is in `ui/demo/`.

## Themes

Two things are themed, and one setting usually drives both.

- **The app theme** is per user: `AppState.appTheme`, changed by
  `Request::SetAppTheme`, kept in `<state dir>/settings.json`
  (`crates/core/src/apptheme.rs`). Its values are `system`, `omarchy` and the named
  themes; none stored means the desktop's default (`omarchy` there, `system`
  elsewhere). The core keeps only the choice.
- **The colours** are in `ui/src/design/appThemes.ts`: each named theme gives its
  surfaces (app, panel, page, card), line, text, muted text, accent and on-accent, a
  chart palette of eight, and its colours for better and worse. `appTokens` turns one
  into the CSS custom properties every stylesheet reads, deriving only the secondary
  states (hover, pressed, selection, strong borders) and setting the radii (8 px
  controls, 12 px panels and cards, 14 px page). `appThemes.test.ts` pins the contrast
  and the palette checks.
- **Omarchy** keeps the older path: `deriveTokens` in `ui/src/design/theme.ts` derives
  the same custom properties from the desktop's `colors.toml`, with Hyprland's
  rounding.
- **Applying it**: `useEnvironment` in `ui/src/app/App.tsx` resolves the choice (the
  stored one, or the one the gallery is previewing, with the system's light or dark
  mode), sets the properties on the root and `data-theme` on `<html>`, and puts the
  result in `useApp().look`. Charts, the data grid and the DAX editor redraw because
  `useApp().env` changes with it.
- **A report's theme** (`Model.report.theme`) is Power BI theme JSON or nothing.
  `effectiveTheme` in `ui/src/report/themes.ts` gives the theme a page draws with: the
  report's own, else the app theme as a report theme (`reportThemeOf`), else nothing
  under Omarchy, where the page simply inherits the app's properties. `themeTokens`
  turns it into the page's own properties, reading Power BI's secondary colours when
  the theme has them (`backgroundLight` for cards, `backgroundNeutral` for lines,
  `foregroundNeutralSecondary` for muted text, `good` and `bad`). So a report that
  follows Pine and one that pins Pine draw the same.
- **The gallery** is `ui/src/report/ThemeGallery.tsx`, opened from the report toolbar,
  the status bar and the command palette. Pointing at a card previews it through
  `ui/src/state/themedraft.ts`.
- **The agent**: `set_theme` takes the named themes (they are in `catalog.json`), and
  `set_app_theme` changes the app theme.

## A project on disk

A project is a plain folder:

- `<name>.charted`: the manifest, and the file you open.
- `model.ossie.yaml`: the semantic model as Apache Ossie.
- `queries/`: one load query per table (source and steps).
- `report/`: `report.json`, then `pages/<id>/page.json` and `visuals/<id>.json`, so
  changes diff well in git. A save writes only the files whose contents changed.
- `data/made-up/`: rows charted made up from a schema. A table counts as made up for as
  long as its query reads a file there, itself or through another query
  (`madeup::tables`, `ProjectSnapshot.madeUp`), so replacing the source takes the mark
  off and nothing else has to. Where the table is in its own database is on the table,
  as `charted.origin` in its extras (`madeup::origin`), and stays when the source changes.
- `fonts/`: the user's fonts the report uses.
- `agent.md`: the project's instructions for the agent.
- The agent does not run in the project: its working folders are under
  `<state dir>/agent-work/`, the data access switches are in
  `<state dir>/agent.json`, and which rows charted made up in `<state dir>/made-up.json`.
- `.cache/`: the DuckDB database, the lock, recovery, source stamps and the agent's
  chat. Never shared; a `.chartedz` bundle leaves it out.

### A save

All of a save reaches the disk or none of it, and the disk is waited for once
(`saving.rs`). In order:

1. `Project::plan_save` compares the files with what they are to hold. Nothing new: nothing
   is written, the manifest included.
2. The new files go to `.cache/saving`. A full disk shows here, before the project is touched.
3. The journal, `.cache/save.journal`, gets every new text and a mark of every old one, and is
   flushed. **This is the moment of the save.**
4. The new files are renamed over the old, the manifest last. The user's request is answered.
5. In the background, the files are flushed together and the journal is deleted.

Whatever stops charted before step 3 leaves the old project; after it, the next open finishes
the save from the journal (`saving::recover`). A file that can't be replaced in step 4 is tried
again for two seconds, and then the others are put back. When files have changed since the
interruption (another commit checked out), they are left alone and the project says so.

A save deletes only files the project was read from or wrote (`Project::known`), and neither it
nor a recovery follows a link out of the folder. A project whose `report.json` is missing while
its pages are there isn't opened: it would be saved as an empty report.

The rows of an applied query are in `.cache` at once, and the query only with the next save.
`.cache/ahead.json` names those tables; when charted ends in between, they are loaded again from
the saved queries, and the recovery file has the new ones.

Apply and Refresh load into staging tables, work out and check what the model becomes from
those, and only then swap the tables, in one transaction (`Session::load_into_model`). Nothing
after the swap may refuse.

Unsaved work found when a project opens is moved to a file of its own (`.cache/recovery-N.json`)
until the user restores or discards it, as this session's edits write `recovery.json`. Several
are offered one after the other, the newest first. Saving ends the offers.

Edits made during a save count as unsaved after it (`History::begin_save` and `end_save`). The
recovery file they write names both generations, so it holds before and after the save.

An export to Power BI writes the files Power BI opens (`.pbip`, `definition.pbir`,
`definition.pbism`) last, after a flush of the rest, and takes an earlier export's away first.
It keeps a record of what it wrote (`.charted-export.json`). The next export to that folder takes
away what it no longer has, only where the record knows the file and nobody changed it. Anything
else that would be read with the export, or data that was to be left out, makes it refuse.
A bundle gets its name once it is flushed, and is unpacked under another name.

## Keys, menus and leaving

### Who owns a key

Every shortcut is declared once, in the registry (`ui/src/app/shortcuts.ts`); the
keyboard handler, the `?` overlay, the command palette and the native menu bar all read
it. A key has one owner:

| Key | Owner | How |
|---|---|---|
| A `global` shortcut: Ctrl+Q, Ctrl+W, Ctrl+S, Ctrl+N, Ctrl+O, Ctrl+K, Ctrl+1 to 4, Ctrl+F, F6 (⌘ on a Mac) | The page, in the capture phase | The window sees the key on its way down, before the focused control. No input, dialog or editor can swallow it, and the handler ends the event (`preventDefault` and `stopPropagation`). |
| Any other shortcut (Ctrl+Z, Delete, arrows, Ctrl+C on the canvas…) | The page, in the bubble phase | The focused control goes first. The handler skips the key while typing (a text field, the DAX editor) or when a control called it handled. |
| Cut, Copy, Paste, Select All in a text field or the editor | The web view (and on macOS the system's Edit items) | The page leaves these keys alone there. |
| ⌘Z and ⌘⇧Z in a plain text field, on macOS | The native Edit > Undo and Redo items | The page leaves the key alone, the item's accelerator fires, and the UI undoes the typing (`document.execCommand`). The DAX editor handles its own undo keys. |
| ⌘H, ⌥⌘H, ⌃⌘F | macOS (Hide, Hide Others, Enter Full Screen) | System items; charted binds none of these. |

On macOS a key reaches the page before the menu bar, and a native item's accelerator
only fires when the page did not call `preventDefault`. The handler always does when it
runs a shortcut, so a key never runs both the page's shortcut and a menu item. The
accelerators the menu shows are read from the registry, so they are the keys the page
handles. A shortcut that is not `global`, pressed in a text field, is left alone by the
page and then runs through its menu item on macOS: once, but there it also works while
typing. ⌘M is *New measure*, so charted's Window > Minimize has no accelerator.

### The canvas's zoom

`state/zoom.ts` holds the size (`"fit"` or a number) of each side of a split window. It is
a view state: never in the model, never a `Change`. `report/canvasZoom.ts` draws the page
with a CSS `scale()` in a scroller with half a window of room around it, and scrolls so
that the point under the pointer (or the middle) stays. Positions, the grid and snapping
are in page units, so they are the same at every zoom. Charts redraw their canvas for the
new size when a pinch ends (`chartScale`); until then the old one is stretched. What must
keep its size on screen uses `--unzoom`.

### The size of the interface

Another thing than the canvas's zoom: the whole window, in percent, kept per user
(`crates/core/src/interfacesize.rs`). The desktop shell draws at it with the web view's own
zoom (`draw_interface` in `src-tauri`), so CSS pixels, media queries and `devicePixelRatio`
all follow, and nothing in the UI has to know. In a browser it changes nothing but the
number. ⌘+, ⌘− and ⌘0 are bound to both: `zoomTarget` (`ui/src/app/interfaceSize.ts`) says
what the keyboard is on, and each command's `key` asks it. A command at its limit keeps its
key. While a PDF is made the window is drawn at 100%.

### Commands, toolbars and menus

What a command is called and looks like (name, short name, icon, key, the id people hide
it by) is one entry in `ui/src/app/catalog.ts`. What it does and when is registered by
the component that owns it, `useShortcut(cmd("save", { run, enabled }))`. The toolbars,
the top bar's menus, the native menu bar, the palette and the `?` overlay read both.

- **Contents.** `app/toolbars.ts` says what each view's toolbar holds and the steps by
  which it gives way: a group loses its words, folds into one menu, or an item moves to
  *More*. The report's middle group follows the selection. The query editor builds its
  own from its transforms.
- **Fitting.** `app/toolbarModel.ts` places the items at a step (pure; unit tests check
  that every command is in exactly one place at every step). `kit/useFit.ts` measures
  the row before paint and picks the first step that fits. `app/Toolbar.tsx` draws it.
- **Keyboard.** `kit/roving.ts` makes a row one Tab stop; F6 stops at each row.
- A component that follows the registry (`useCommands`) draws again whenever anything
  registers, so it must not register commands itself, nor may a child that isn't a
  `memo`: that loops ("Maximum update depth exceeded").
- To add a command: a catalog entry, `cmd(…)` in its owner, its place in `toolbars.ts`
  if it is used often, and a line in `nativeMenu.ts` (a unit test fails without it).

### The native menu bar (macOS)

The UI builds the menu bar as data (`ui/src/app/nativeMenu.ts`, pure and unit-tested)
from the registry, the app state, the language and the commands a layout profile hides,
and sends it whole (`set_menu`, types in `crates/core/src/shell.rs`). It is built in
the UI because all of that lives there; building it with `@tauri-apps/api/menu` would
have needed the menu permissions in the capability file and a resource to free per
item, where one custom command needs neither. `menuSync.ts` rebuilds the data when a
store, the focus or the selection may have changed, and sends it only when it differs.

The shell (`src-tauri/src/menu.rs`) draws it with `tauri::menu`. `shell::menu_update`
compares it with the bar on screen: the same items in the same places are changed in
place (label, enabled, accelerator, tick, and a system item's wording), so "Undo Move
visual" does not rebuild the menus; items that came or went rebuild the bar. The shell
tells the UI when the window enters or leaves full screen (`fullscreen-changed`, read
at every resize), and the UI words the item *Exit full screen* or *Enter full screen*. Choosing an item emits `menu-command`
with its id, and the UI runs the registered command (`menuAction`). The shell keeps two
ids to itself: `quit` and `window-minimize`. A tick shows the app's state: the toolkit
flips a ticked item when it is chosen, and the shell puts it back to what the UI last
sent (`shell::menu_checked`) until the next bar arrives.

The model cannot name the system's Quit or Close Window items (`SystemItem` has neither),
and the shell shows a small menu of its own from the first moment (`shell::startup_menu`),
so Tauri's default menu, whose Quit exits without asking, never appears. Windows and
Linux have no native menu bar; their menus stay in the window.

### Closing and quitting

One guard decides (`charted_core::shell::QuitGuard`, wired in
`src-tauri/src/leaving.rs`), and one dialog asks (`ui/src/app/leave.ts`, drawn by
`App.tsx`): Save, Don't save, Cancel.

- **Quit** (⌘Q or Ctrl+Q from any focus, the Quit menu item): the UI asks first when it
  knows of changes; otherwise it calls the `quit` command. The shell reads the core
  under its lock, once no save, export or import is under way, and exits only when nothing
  is unsaved. If something is, it emits
  `close-requested`, the UI reads the state again and asks, saves or discards, and
  calls `quit` again.
- **The window's close button, Alt+F4, the window manager:** `CloseRequested` goes to
  the guard. Unsaved changes, or a core too busy to say (work on the disk counts), stop the close and emit
  `close-requested`.
- **Any other exit** (`RunEvent::ExitRequested` with a code): stopped unless the guard
  confirmed it or nothing is unsaved. An exit with no window left is always let through,
  as nobody could answer.
- **macOS's own quit** (the Dock menu's Quit, logging out, restarting): AppKit calls
  `terminate:`, which reaches neither of the two above. `leaving::terminate` adds
  `applicationShouldTerminate:` to tao's application delegate and answers from
  `QuitGuard::on_terminate`: refused once while something is unsaved (the window comes
  forward and `close-requested` is emitted), let through on the next request, and the
  app quits by itself if the UI doesn't say within five seconds that it heard
  (`quit_question`). **Unverified on a Mac.**
- **Changes in Transform data that weren't applied** live only in the UI (`query/state.ts`),
  so the UI tells the guard when there are any (`unapplied`, `QuitGuard::set_unapplied`),
  and every way out above counts them. `leave.ts` asks about them first (apply and save,
  leave without them, cancel), then about saving if there is still something to save. The
  guard is told they may go right before `quit` or `install`, and that they are back if
  charted stays.
- **Close project** (⌘W or Ctrl+W from any focus, the File menu): back to Welcome,
  asking first. With no project open the same key closes the window, which quits
  (charted has one window). Under Omarchy it does nothing there, as before.
- **Replacing the project** (New, Open, a recent project, the sample, a Power BI
  import, a file from the Finder): asks first, with the closing wording. *Don't save*
  discards only when the next project really takes its place (`dropUnsaved`), so
  backing out of the file dialog loses nothing.

`RunEvent::Exit` still stops the agent and calls `charted_core::api::shutdown` before
the process ends. Screenshot and PDF runs confirm their exit up front; the UI's error
screen quits with `force`.

### One title area

`ui/src/app/platform.ts` says what frames the window. On macOS the native title bar
names the project ("Sales — Edited" with changes) and the system menu bar has File, so
the window's top bar leaves out the logo, the name, the unsaved dot and the File menu.
On Windows the native title bar has the only close button: the top bar's *Close project*
X is gone there and on macOS (the File menu and Ctrl+W remain). Linux and a browser keep
the full top bar. `?chrome=mac` or `?chrome=windows` in the address shows either in a
browser.

## Decisions already made

Do not reopen these without the owner.

- The name is `charted`. Apache-2.0. The repository is
  `github.com/Axis-Analytica/charted`, public, with `main` as the only trunk.
- Tauri 2, a Rust core, a React 19 UI in the system web view, DuckDB 2.0 embedded.
- The model on disk is Apache Ossie YAML (`model.ossie.yaml`, spec `0.2.0.dev0`). The
  schema is vendored at `crates/ossie/schema/` with the upstream commit in `UPSTREAM`.
- Power BI properties go in `POWER_BI` `_v:2` blobs exactly as the official converter
  (`apache/ossie-converters/microsoft`) writes them. Measures are root-level metrics
  with the home table in the blob. charted-only data goes in a `CHARTED` vendor blob.
  Unknown content is kept in each model object's `extras`.
- DuckDB is linked as the official prebuilt library (feature `duckdb-download`), not
  built from source.
- DAX semantics are pinned twice: by the reference interpreter (`interp.rs`) for the
  golden and random tests, and by Power BI itself through `conformance/`. When the two
  disagree, Power BI wins and the interpreter is fixed first.
- Errors abort by default: a measure that errors fails its visual, as in Power BI.
- The app theme is the user's, not the project's: one theme restyles charted and every
  report that has no theme of its own. Under Omarchy the default follows the desktop
  theme and Hyprland's rounding live. Elsewhere the default is *Match system*: Pine in
  light mode, Evergreen in dark. Pine is the lead identity.
- A report's own theme is always Power BI theme JSON, so a pinned theme exports and
  imports like any other.
- Network: only opt-in, consented DuckDB extension downloads (SQLite, PostgreSQL,
  httpfs for web files), what the user's own agent does, and the look for a newer version:
  at most once a day, one fixed file on GitHub, nothing sent, a switch to turn it off. No
  telemetry, ever.
- Updates: the rules (when to ask, what to remember, who may be replaced) are in
  `crates/core/src/updates.rs`, with no network in it; `src-tauri/src/updates.rs` is its feed,
  on Tauri's updater plugin, whose own commands the page can't reach. A copy that a package
  manager installed is only told. A release's files are worked out by
  `packaging/release.mjs`, the same on any machine ([SIGNING-SETUP.md](SIGNING-SETUP.md)).
- The agent works only through charted's own tools. It gets no shell and no file
  access. charted never handles an AI provider's credentials.
- **What an agent sees without the switch.** While every row in a project is one charted made
  up, an agent sees rows, values and pages (the owner's decision, 2026-12-28). The project's
  own mark (`data/made-up`) proves nothing, since it comes with the project. When charted
  makes a table up, `invented::remember` keeps a fingerprint of all its values in
  `<state dir>/made-up.json`, and `App::all_made_up` takes the fingerprint of what is loaded
  now. `tools::call` asks before each answer and again after it (also that nothing changed
  between), so nothing that comes in meanwhile gets out. It fails closed. The picture is then
  drawn plain (`plainShot.ts`): no pictures of the user's, no slicer choice from other data.
  `ProjectSnapshot::all_made_up` is for the Agent pane only and decides nothing.
- Layouts are per user, as named profiles. There are no per-project layouts. Floating
  panes stay inside the window. The canvas doesn't move; panes move around it.
- Linux distribution: GitHub release tarballs, AUR (`charted`, `charted-bin`) and
  omarchy-pkgs. Mac and Windows: a universal `.dmg` and an `.msi` from the release
  workflow.
- Pushing, tagging and publishing need the owner's go-ahead. Commit messages are short
  and imperative, with the `Co-Authored-By` and `Claude-Session` trailer lines when an
  agent writes them.

## What exists, by milestone

Condensed. File names were checked against the tree on 2026-12-21.

### M0: the spine

The shell, the project folder format, Ossie reading and writing, the sample, the CLI,
desktop integration (`crates/core/src/env/`), i18n (`i18n/da.json`, `i18n/ar.json`,
checked by `tools/i18n-strings.mjs`), and CI.

### M1: the Data view

- `crates/core/src/dataview.rs`: `ViewSpec {table, sort, filters}` to rows, count,
  distinct values, column statistics and find.
- Paging uses no OFFSET. An unsorted, unfiltered table is read by rowid range. A sort or
  filter materialises the row order once as an index table of source rowids in an
  attached in-memory database (`charted_view`, an LRU of 8). A page is a rowid range of
  the index joined back to the source.
- `ui/src/views/data/`: `DataView`, `DataGrid` (Glide), `blocks.ts` (a block LRU), the
  filter menu, column properties, statistics drawer and find bar.
- `crates/engine/examples/sqltime.rs` times SQL on a database.

### M2: the first report

- `crates/model/src/report.rs`: Report, Page, Visual (roles of projections by model id,
  filters, sort, format objects) and the report changes.
- `crates/dax`: lexer, parser, binder.
- `crates/compiler/src/visual.rs`: one CTE per aggregated table, null-safe key joins,
  DAX blank rules, Top N by subquery, sort-by columns as hidden keys.
- `crates/core/src/visualq.rs` and `reportfile.rs`.
- `ui/src/report/`: the canvas, containers, registry, panes and formula bar.
- `crates/core/examples/visualbench.rs` and `calcbench.rs` time visual queries and
  calculated columns.

### M3: real modelling

- The full binder (VAR and RETURN, SWITCH, IN, row contexts, calculated columns).
- `crates/dax/src/catalog.rs` generates `docs/dax-support.md`; a test keeps it current.
- `crates/dax/src/ide.rs` and `crates/wasm`: completion, signature help, hover and a
  formatter in the editor.
- The compiler gained filter context per aggregate, context transition, VALUES sets,
  the blank member and both-direction hops. `interp.rs` is the reference interpreter.
- `crates/tmdl` writes PBIP and TMDL. `crates/core/src/interop.rs` and `relcheck.rs`.
- `crates/core/tests/dax_golden.rs`: golden measures in several shapes, plus random
  differential tests (`CHARTED_DAX_CASES`, `CHARTED_DAX_SEED`).
- `ui/src/model/` and `ui/src/dax/`.

### M4: interactivity

- Page interactions, slicer selections, relative dates and the report theme in
  `report.rs`.
- `visualq.rs`: slicer filters, highlight, matrix, key columns.
- Highlight is the same compiled query with the selection's filters added, LEFT JOINed
  to the full result on the groups, in one statement. `agg FILTER (WHERE …)` would only
  work for plain aggregates, not for measures with their own filter context.
- Matrix subtotals are one compiled query per level stacked with UNION ALL, not
  GROUPING SETS, so every level gets DAX semantics (a distinct count or a ratio is
  recomputed, never summed).
- Line charts are filtered by a selection, not highlighted, as in Power BI.
- `ui/src/state/selection.ts`, the M4 visuals, `themes.ts`, focus mode, show as a
  table, CSV export. `crates/core/tests/interactivity.rs`.

### M5: the query editor

- `steps.rs`: sources (CSV, Parquet, JSON, Excel, Folder, SQLite, PostgreSQL, Calendar,
  Reference, typed-in Table) and 27 steps, each with SQL and M.
- `mformula.rs`, `sources.rs`, `queryedit.rs`; `Session::apply_queries` (staging
  tables, swap, model sync) and refresh.
- Requests `ApplyQueries`, `Refresh`, `AllowExtension`, `SetPassword`; data requests
  `QueryPreview`, `QueryInfo`, `QueryProfile`, `QueryAnalyze`, `ExcelSheets`,
  `SourceStatus`. `ApiError.detail` names the extension or connection a fix needs.
- `ui/src/query/`. `crates/core/tests/queries.rs`.

### M6: interop and the first release

- Time intelligence: `TableExpr::Dates` with shift, parallel, previous, next and
  to-date operations; date sets as value-set CTEs.
- Drill, drill-through and bookmarks in `report.rs`; `ui/src/state/drill.ts`,
  `drillthrough.ts`, `ui/src/report/BookmarksPane.tsx`.
- `crates/tmdl/src/read.rs`, `mquery.rs`, `pbir.rs`; `crates/core/src/pbimport.rs`,
  `bundle.rs`, `crash.rs`. The `chartedVisual`, `chartedPage` and `chartedReport`
  annotations make charted's own exports import back exactly.
- Packaging: `bin/build`, `bin/install`, `bin/release`, `pkgbuild/`,
  `.github/workflows/release.yml`.

### v1.1 to v1.5

- DAX: ALLSELECTED, running totals, iterated date sets, RANKX, TOPN, CONCATENATEX,
  CALCULATETABLE, RELATEDTABLE, LOOKUPVALUE, ADDCOLUMNS, SELECTCOLUMNS, SUMMARIZE,
  SUMMARIZECOLUMNS, CALENDAR, GENERATESERIES, table variables, calculated tables, and
  calculated columns that aggregate.
- Visuals (v1.2): combo, waterfall, treemap, gauge, KPI, funnel, 100% stacked, the
  multi-row card, conditional formatting, report-page tooltips, analytics lines.
- Report building (v1.3): format painter, selection pane, copy and paste, sync
  slicers, buttons, a page navigator, PDF export.
- Model (v1.1, v1.4): hierarchies, groups and bins, display folders, reference queries,
  *Enter data*, roles with *View as*, the theme editor, what-if and field parameters
  (`fieldparams.rs`), calculation groups (`calcgroups.rs`, `charted_dax::calcitem`).

### M7: the in-app agent (v1.5.0)

- `crates/agent` as in the crate table. The tools are served on a control socket in the
  running app; `charted mcp` is a stateless stdio proxy to it.
- One undo step per request: `History::commit_grouped` merges an agent request's
  commits, and `Request::UndoGroup` takes them back together.
- Claude Code and Codex run headless with their own tools switched off and only
  charted's MCP tools allowed. A turn stops if the agent offers any tool of its own.
  Inherited `CLAUDE_CODE_*` variables are removed before either starts.
- Other agents (OpenCode, Cursor CLI, GitHub Copilot, Gemini CLI) open in a terminal
  with the same tools. None of these has been run end to end.
- Tests: `cargo test -p charted-agent`; `crates/cli/tests/agent.rs` with the stand-in
  agent `ui/e2e/fake-agent.mjs`; `ui/e2e/m7agent.spec.ts`. Playwright sets
  `CHARTED_AGENT_CMD`, so only the stand-in is offered.

### AI setup: providers, checks and sign-in (launch stage 12, merged, not released)

- **Providers.** Every agent is a `Provider` (`crates/agent/src/provider.rs`): its id
  (also its command) and name, where it runs (`Runs::Pane` or `Runs::Terminal`), its
  models, `probe`, `turn` (the command for one request, with its flags and its lockdown
  to charted's tools), `parse` (its output), `home_env` (the account folder Omarchy
  sets), `sign_in` (what to run in a terminal), `install_url`, and for terminal agents
  `terminal` and `terminal_files`. `provider::all()` lists them; the host has no
  agent names of its own. Claude Code and Codex start exactly as before.
- **The seam for an agent built into charted** (stage 13, an API key and no program):
  a provider whose `probe` answers from the keychain, and a third `Runs` variant that
  the host runs in process instead of starting a program. Nothing else in the host or
  the UI names a program.
- **Credentials.** charted never reads, stores, shows or passes on a credential, and
  never runs a command that prints one. Of `claude auth status` it reads two fields
  (`loggedIn`, `authMethod`) and keeps nothing else; errors are charted's own words,
  never the program's output. Nothing is labelled as signing in "with" a vendor.
- **Checks are passive** and bounded (six seconds a command, `provider::run`):
  `--version`, then the program's own check where its help lists one (`claude auth
  --help` before `claude auth status`, `codex login --help` before `codex login
  status`), so an old Claude Code is never handed "auth status" as a request. Codex is
  signed out only if it says so; anything else is unknown. Terminal agents have no
  check. Unknown counts as ready: charted doesn't block on a guess.
- **Flow.** `AgentRequest::Probe` starts the checks on a thread (one per provider) and
  answers at once with `checking`; a status event follows. Results are kept thirty
  seconds unless `fresh` (*Check again*), which also reads PATH anew
  (`charted_core::os::refresh_search_path`: the login shell's on macOS). Whether a
  program is there is looked up on every status, so nothing needs a restart.
  `charted_core::os::search_path` is the process's PATH plus the usual install folders,
  and is what agents are found on and started with.
- **Sign in** (`AgentRequest::SignIn`) opens the provider's own sign-in in a terminal,
  the same way terminal agents open. **Install…** opens the provider's `install_url`
  through the shell's `open_issue`, which allows charted's GitHub pages (issues,
  discussions and exactly `…/charted#readme`, the Documentation link:
  `crash::is_project_page`) and exactly the six addresses in `provider::VENDOR_PAGES`. **Test** (`AgentRequest::Test`) sends one
  small request through the usual command and parser with a token that allows one
  read-only tool (`list_visual_types`), with no project needed and none of it sent.
- **UI.** `ui/src/agent/AgentSetup.tsx` (a dialog mounted in `App`, opened from the
  pane's header, its picker, its empty state, the command palette and the Welcome
  screen) and `ui/src/agent/setup.ts` (what a card shows, pure and unit-tested).
- **Tests.** `provider.rs` checks fake programs written as shell scripts;
  `crates/cli/tests/agentsetup.rs` and `ui/e2e/agentsetup.spec.ts` use stand-ins:
  `CHARTED_AGENT_PROBE` (`ui/e2e/fake-probe.mjs`, the agents' programs for checks),
  `CHARTED_AGENT_TERMINAL` (`fake-terminal.mjs`, the terminal) and the existing
  `CHARTED_AGENT_CMD`. With any of them set, no real agent is found or started.

### M8: reshape the tool (v1.6.0)

- `crates/core/src/workspace.rs`: profiles in `<state dir>/workspace.json`, changed
  through `SetLayout`, `UndoLayout`, `RedoLayout` and the profile requests.
- A pane has a place (left, right, bottom, float, hidden) and a `slot` in it; panes of one
  place with the same slot are tabs. `move_pane` and `show_pane` do every move, for the UI
  (`MovePane`, `ShowPane`) and the agent (`set_pane`); the UI only reads slots
  (`layoutModel.ts`). Which tab is in front is saved, but isn't an undo step. Files from
  before version 2 are read by `carry`, which spells out what they meant.
- `ui/src/report/PaneHost.tsx` draws a slot. `paneDrop.ts` is the pure geometry of a drag,
  `paneDrag.tsx` draws the preview, and `app/followPointer.ts` follows the pointer (also for a view
  dragged from the left bar onto the page: `app/viewDrag.tsx`, `app/viewDrop.ts`). In a narrow window the sides
  become one tabbed column (`columnAt`), which is the window's, not the layout's.
- The second report view is
  `ReportSlot` 1 (`ui/src/report/slot.ts`) with its own page.
- Everything hideable is listed in `ui/src/app/commands.ts`. Toolbar buttons and menu
  items carry their id in `data-command`.
- Profiles export and import as `.charted-workspace` files. The agent has layout tools
  (`crates/agent/src/tools/workspace.rs`).

### M9 and the v1.7.0 batch

- `screenshot_page`: the host emits a snapshot event, `ui/src/agent/PageSnapshot.tsx`
  draws the page off screen and captures it with `html-to-image`. It needs *Let the
  agent see data*, or a project of made-up rows (below).
- `agent.md` project instructions, the `remember` and `format_visuals` tools,
  `charted mcp --project DIR` (the tools with no window), and `bin/eval`.
- Slicer names shown once (`objects.header.text`), layer order for the agent, markdown
  (`ui/src/kit/Markdown.tsx`, React nodes and no HTML), fifteen bundled fonts
  (`ui/src/design/fonts.ts`, `fontNames.ts`) and the user's own (`fonts.rs`).
- `bin/demo` records `ui/demo/agent.demo.ts` and `bin/demo-cut.mjs` cuts it.

### M10: Mac and Windows (merged, not released)

- `crates/core/src/os.rs`: home and state folders (XDG on Linux, the local app data
  folder on macOS, the app's own folder in it on Windows), canonical paths without Windows' `\\?\` prefix, program lookup
  with PATHEXT, process checks for the project lock.
- `steps::is_absolute_path` treats `C:\data` as absolute. The UI splits paths on either
  slash. Relative source paths are stored with forward slashes.
- The agent's control socket goes through a transport (`crates/agent/src/transport.rs`):
  a Unix socket, or loopback TCP with the per-request token on Windows. Stop kills the
  process tree on Windows. Agents installed with npm run as `node <script>` there,
  skipping the `.cmd` shim.
- On macOS the app reads the login shell's PATH to find agents, opens Terminal.app for
  terminal agents, and takes Finder's "open with" (`RunEvent::Opened`, then an
  `open-file` event).
- Native title bars, the system's light or dark theme and language
  (`followsSystem()` in `ui/src/design/theme.ts`), ⌘ labels, and PDF through the
  system print dialog off Linux.
- Keyrings per system (Secret Service, Apple, Windows).
- Packaging: the release workflow builds a universal (Apple silicon and Intel) ad-hoc
  signed `.dmg` and an `.msi`, with DuckDB's library inside (copied to `src-tauri/lib/`;
  `Contents/Frameworks` on macOS, next to `charted.exe` on Windows).
- CI runs the Rust tests and the end-to-end tests on Linux, macOS 15 and Windows. On
  macOS and Windows a failing end-to-end test gets one retry; Linux is strict.
  `bin/wasm.mjs` is the portable wasm build (`pnpm build:any`), and the end-to-end
  tests start the core through `ui/e2e/server.mjs`.

### M11: DAX checked against Power BI (merged, not released; M11.0 to M11.6)

- `conformance/`: the golden fixture as a PBIP, every golden measure in every shape as
  a DAX query (`queries.json`), Power BI's answers (`expected.json`, recorded by
  `service.py` through the Power BI Service or `run.ps1` on Windows), and
  `known.json`. `crates/core/tests/conformance.rs` compares. The fixture, measures and
  shapes are in `crates/core/tests/golden/mod.rs`, shared with `dax_golden.rs`.
  `bin/pbi` signs in.
- 4,198 of the 4,200 queries agree; `known.json` has the other two.
- `crates/dax/src/varnames.rs`: the names Power BI refuses for a variable. The editor (through
  `crates/wasm`) and the export report (`crates/tmdl/src/pbir/check.rs`) warn of them.
- `crates/dax/src/ties.rs`: the order Power BI's sort leaves tied CONCATENATEX rows in,
  shared by the interpreter and the SQL (`dax_concat_sorted` in `crates/engine/src/db.rs`).
- `crates/dax/src/library.rs`: one table of plain functions (name, argument kinds,
  return type) shared by the binder, the SQL compiler (`lib_template` in `visual.rs`),
  the interpreter (`lib_fn`) and the Ossie SQL (`lib` in `ossie.rs`).
- DateTime (`ValueType::DateTime`), date arithmetic in whole microseconds, a fixable
  clock (`clock.rs`).
- Statistical aggregates (MEDIAN, PERCENTILE, STDEV, VAR, GEOMEAN, PRODUCT and their X
  forms), and batches of math, text, date and time, information and bit functions.
- From a real model: PATH and its kin, TREATAS as a CALCULATE filter, and
  `Table.Sort`, `Table.Distinct` with columns and `Table.Group` read from M.
- x/0 follows IEEE as Power BI does. LOOKUPVALUE, expanded-table context transition and
  the blank row match Power BI. 64-bit integer arithmetic keeps its text.
- 222 functions are evaluated and 1 more is recognised ([dax-support.md](dax-support.md)).
- M11.8: FORMAT is one engine, `charted_dax::format`. The interpreter calls it; SQL
  calls it through four scalars registered in `Database::open` (`dax_format_number`,
  `dax_format_datetime`, `dax_format_bool`, `dax_format_blank`), one per kind of value.
- M11.7: IFERROR and ISERROR compile to `TRY` around the value (`try_sql` in
  `visual.rs`), with its subqueries computed outside the TRY. Not checked in Power BI.
- Not done: M11.9 and M11.10 (see [PLAN.md](PLAN.md)).

### Automatic date tables (merged, not released)

With *Auto date/time* on, Power BI Desktop makes a hidden calculated table for each date
column: `LocalDateTable_<guid>`, a `CALENDAR` over the full years the column spans, with
Year, Quarter, Month and Day columns and a hierarchy of them. The column points at it with
a "variation", and `Sales[Date].[Month]` in a formula or a date hierarchy in a visual means
"that column of the table behind `Sales[Date]`".

**What charted does.** Each one comes in as an ordinary calculated table with an ordinary
relationship, marked by `showAsVariationsOnly` in its `powerbi` extras
(`Table::is_auto_date`). It is last in the model, hidden, and left out of every list of
tables. A date column shows its hierarchy under itself in the Fields pane.

- `Table[Date].[Month]` is syntax only. `charted_dax::parse_for` turns it into a reference
  to the hidden table's column before binding (`variation.rs`), so the compiler, the
  interpreter and the calculation graph have nothing new to know. In a row of the date's
  own table it becomes RELATED.
- A visual's or filter's hierarchy level becomes the same column (`date_part` in
  `tmdl/src/pbir.rs`), so axes, matrices, slicers, bookmarks and drilling work as for any
  other field, and it is written back through the date column.
- A relationship to an automatic date table joins on the day: a date with a time finds it.
- Which variation belongs to which column isn't stored: the relationship says it.
  Removing the date column removes its table.
- The template (`DateTableTemplate_<guid>`) is dropped on import and made again on export.
- Month names are in the file's language: `FORMAT ( [Date], "MMMM" )` gets the model's
  culture as its third argument while in charted.

**Why not work the parts out from the date** (`Sales[Date].[Month]` as
`FORMAT ( Sales[Date], "MMMM" )`), which would leave no tables behind? The hidden table is
what gives Power BI's results. A filter on `.[Year]` is a filter on another table, so
`ALL ( Sales[Date] )` doesn't remove it and `ALL ( Sales[Date].[Year] )` does; months
without a sale are still there for `COUNTROWS` or a running total; time intelligence over
`.[Date]` has every day of the year to shift to; Month sorts by MonthNo; and names and
languages come from the file. Expressions would need a rule of their own for each of those,
in two engines. The tables also bring values Power BI computed, which the import compares
with charted's own, and go back to Power BI as they came. The price is a small table per
date column in the project's files (one TMDL file of about 80 lines, 365 rows a year) and
one join.

**Limits on what a file can ask for** (it is untrusted). Only a formula that starts as a
`CALENDAR` is accepted. A calendar of more than 400 years keeps only the years the column
has dates in, so one mistyped year 9999 doesn't make three million rows; past 200,000 days
the table is empty with an error. A model brings at most 300. What isn't the shape Desktop
makes is left out and named in the import report.

### JSON columns (merged, not released)

- `Step::ExpandJsonColumns {column, fields, keep}` and `Step::ExpandJsonRows {column}`
  expand JSON held as text, with DuckDB's built-in JSON functions. Fields are read by
  JSON Pointer, so any key works. Text that is not JSON gives blanks, never an error.
- JSON stays text between steps. Each step's M (`steps::json_step_m`, a nested `let`)
  parses, expands and writes nested values back as text. `mquery.rs` reads that shape
  back, and Power BI's own `Json.Document` with `Table.ExpandRecordColumn` or
  `Table.ExpandListColumn`.
- `Analysis::Structure {column, format, all}` returns what a column holds; the *Parse
  JSON* dialog shows it (`ui/src/query/json.ts`). `format` is there for a second
  format.
- *Extract to a new table* copies the source and the steps up to the selected one into
  a new query. A reference could not see a column the first query then removes.
- Tests: `crates/core/tests/jsoncolumns.rs`, `ui/src/query/json.test.ts`,
  `ui/e2e/jsoncolumns.spec.ts`. Demo: [demos/json-columns.md](demos/json-columns.md).

### Small wins (launch stage 19, not merged)

- **Export.** `DataRequest::ExportVisual` compiles the visual with no limits
  (`visualq::export_query`) under the same filters, highlight and roles as the one on
  screen; an unknown role is refused. `crates/engine/src/export.rs` runs it into a
  temporary table, writes a `.part` file beside the target and renames it at the end, so a
  cancelled or failed export leaves nothing. The UI holds no rows
  (`ui/src/report/ExportDialog.tsx`).
- **Column widths** are `objects.columnFormats[key].width`, the setting the import of
  Power BI's `columnWidth` fills. `ui/src/report/visuals/columnWidths.tsx` moves the edge
  with a style sheet while dragging and commits once at the end.
- **Show SQL.** `crates/dax/src/vars.rs` turns each `VAR` into a formula of its own, with
  the variables before it. `crates/core/src/explain.rs` adds these as measures to the
  visual's own query and picks the chosen point's row out of the result, so ALLSELECTED
  sees what it does in the visual. `ui/src/report/SqlDialog.tsx` shows them.
- Tests: `crates/core/tests/interactivity.rs`, `ui/e2e/v19wins.spec.ts`. Demo:
  [demos/small-wins.md](demos/small-wins.md).

## Performance numbers

Measured on an aarch64 Linux VM, release builds, on the 10-million-row sample. More in
[perf.md](perf.md).

- Data view: index build 60 to 360 ms, any page about 10 ms at any offset, 60 fps
  scroll.
- Visual queries: p95 17 to 43 ms (a distinct count by Product: 386 ms). A matrix of
  Category and Subcategory by Year with all subtotals: 131 ms p50.
- A 20,000-row EARLIER rank in a calculated column: 564 ms.
- Initial JavaScript: 473 KB; Monaco and the Data, Model and Query views load lazily.
