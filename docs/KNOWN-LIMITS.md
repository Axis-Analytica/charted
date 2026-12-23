# Known limits

Things charted does not do yet, or does differently from Power BI, collected from the
"deferred" lists of each milestone. Items finished since were removed on 2026-12-21
after checking the code and [dax-support.md](dax-support.md). An item marked
**(unverified)** could not be confirmed either way in that pass: check before relying
on it.

For the wider comparison with Power BI see [GAPS.md](GAPS.md). For what users should
know about import and export see [powerbi.md](powerbi.md).

## Data view

- Find compares raw values as text, not formatted text. **(unverified)**
- Columns cannot be reordered by dragging or frozen. Widths are view state and are not
  saved with the project.
- Copy caps at 1,000,000 rows. Values are formatted with the column's format string.
- A page query that has been sent runs to completion. Stale page requests are dropped
  before sending. (Visual queries are interrupted by a newer one.)

## Report

- Data reduction beyond row limits: the top 60 series are applied in the UI for the
  legend role; categories are capped by `LIMIT`.
- Field well chips cannot be reordered with the keyboard (drag works). **(unverified)**
- Page tabs cannot be dragged to reorder (Alt+← and Alt+→ on a tab work).
- There is no UI to rename a field in a visual (`displayName` exists in the model).
- Value filters are visual-level only; report and page filters take columns.
  **(unverified)**
- A selection across two fields from different tables filters by each field's values,
  so every combination of them is kept. Power BI uses the exact tuples. It is exact for
  a single point and for one field. **(unverified)**
- Slicers list a column's values without checking the facts. Power BI hides values with
  no data under the other slicers when they are on another table. Range slicers do
  narrow. There are no hierarchy slicers.
- A slicer's list is not virtualised, so thousands of values are slow to draw and to
  select (see [LAUNCH-PLAN.md](LAUNCH-PLAN.md), phase F).
- The matrix shows leaf column members and the grand total column, with no intermediate
  column subtotals. Expansion is view state and is not saved. There is no stepped or
  tabular layout switch and no drill buttons.
- Highlights apply to column, bar, pie, donut and scatter charts. Line charts filter,
  as in Power BI.
- Images are stored as data URLs in the visual's objects, with a 5 MB cap.
- Selection and expansion state is lost when switching pages. Power BI keeps them.
  **(unverified)**
- Drill works on charts' axes and the pie legend; the matrix keeps expand and collapse.
  Drill state is saved with the visual and is undoable (Power BI doesn't undo it).
  There is no cross-report drill-through. Drill-through filters are view state.
- Bookmarks keep data state only: no visibility, spotlight, selection or "current
  page" options. Showing one is an undoable edit.
- Area charts do not exist; import turns them into line charts.
- The Format pane is thin compared with Power BI's (see GAPS.md, "Report formatting").

## Model and DAX

- Many-to-many relationships are stored but do not filter.
- The relationship dialog has no "Assume referential integrity" or "Apply security
  filter in both directions" options.
- Model view cards cannot be moved with the keyboard. **(unverified)**
- Time intelligence: no OPENINGBALANCE or CLOSINGBALANCE functions, no STARTOF or
  ENDOF functions, no week family. PREVIOUSYEAR takes no year-end argument.
- SAMEPERIODLASTYEAR and its kin on DateTime columns that carry times.
  **(unverified since M11.4 added DateTime)**
- FORMAT takes a fixed set of format strings written out as text (M11.8 replaces this).
- IFERROR, ISERROR, CROSSFILTER, FIRSTNONBLANK, LASTNONBLANK and GENERATE are
  recognised but not evaluated. ERROR, DATATABLE, CROSSJOIN, ROW, UNION, CONVERT,
  HASONEFILTER and CALENDARAUTO are not recognised. NETWORKDAYS takes no holidays
  table.
- Calculation items apply to the measures a visual shows, not to measures those
  measures use (Power BI applies them to every measure reference). An item's format
  string applies only when it is the one item picked for the visual.
- A measure that is never blank: dax-support.md says it shows a row only where the
  visual's tables have data, while the M11.2 notes say result rows now follow Power BI
  (every combination of the grouped values). **(unverified which is current)**
- Three CONCATENATEX tie orders differ from Power BI (`conformance/known.json`).
- New measures get no format string (Power BI shows General too). Undo labels are not
  translated. **(unverified)**
- Window-function rewrites for EARLIER ranks are not done. They are the follow-up if
  tables of 100,000 rows or more need ranks ([perf.md](perf.md)).

## Query editor and sources

- Type-change errors are counted only when the selected step is the type change. Cells
  that didn't convert show as null; Power Query shows error cells and has Keep and
  Remove errors. There is no locale for types.
- No "Detect data type" button except on a new CSV. **(unverified)**
- No query groups, M parameters or custom functions. No fuzzy merge. Merge expands the
  chosen columns directly (no nested-table column).
- SQLite tables are typed in, not listed. PostgreSQL has not been tested against a real
  server (its SQL, M, consent and keyring flow are tested). Folder combines CSV files
  only. Excel from the web is not read.
- M that charted writes but nobody has opened in Power BI Desktop: Excel and Folder
  sources, and the JSON column steps. SQLite exports through ODBC.
- Close & Apply shows one progress message, not per-table progress. Apply clears the
  undo history (the data can't be un-loaded), as in Power BI.
- Source files are polled every 3 s while a project is open.
- A file dropped on the window on macOS or Windows is copied into the project's `data`
  folder (at most 256 MB), and Refresh reads that copy, not the original. A file chosen
  with the file dialog is read where it is. On Linux a dropped file is read where it is.
  The copy stays if Get data is then cancelled.
- One file per drop: of several, charted takes the first it can open. Folders can't be
  dropped. A dropped `.pbip`, `.bim`, `.charted` or `.chartedz` only opens the file
  dialog on macOS and Windows.
- Get data started with no project open makes the project when a file or source is
  chosen; cancelling after that leaves the new, empty project open.
- Get data's Load applies queries like Close & Apply, so it clears the undo history.
- Real drops from Finder and Explorer, and from a Linux file manager, have not been
  tried by hand; the browser tests use made-up drop events. **(unverified)**
- JSON columns: no XML, no split-column-into-rows, no key-value text yet
  (LAUNCH-PLAN.md lists these as follow-ups).

## Power BI import and export

- Perspectives, translations, measures' dynamic format strings and M beyond the file
  shapes in `crates/tmdl/src/mquery.rs` are reported, not imported. A table whose M is
  not understood comes in with its columns and no data.
- Visual formatting from Power BI is limited to titles and text boxes.
- PBIR export writes `themeCollection: {}` unless the report has a custom theme.
- `.pbix` files are not handled.
- charted's exports have not been opened in Power BI Desktop. They are checked against
  Microsoft's schemas and round-trip through charted. The .NET TOM check
  (`TmdlSerializer`) was never run either.

## Agent

- Terminal agents (OpenCode, Cursor CLI, GitHub Copilot, Gemini CLI) are offered but
  none has been run end to end.
- Codex: only its output parser is tested; the real-agent checkpoint has not been run
  with it.
- `screenshot_page` was checked in Chromium. It has not been seen working in the
  WebKitGTK desktop app, nor in the Mac and Windows web views. **(unverified)**
- Links in markdown show their address but don't open.

## App and platform

- One window per project is not enforced by `tauri-plugin-single-instance`; the lock
  file prevents double editing.
- No tauri-driver smoke test in CI, and no nightly jobs (Ossie schema drift, converter
  cross-check).
- Live corner rounding on Hyprland is verified by hand only.
- Mac and Windows builds are unsigned previews. PDF export there goes through the
  system print dialog. The Mac and Windows basics still missing are listed in
  LAUNCH-PLAN.md (section 1 and phase B).
- macOS: Quit from the Dock menu, and logging out, end charted without the question
  about unsaved changes (the changes are offered for recovery at the next start). Quit
  from the menu bar, ⌘Q and the close button do ask. The window keeps its native title
  bar; there is no overlay title bar yet. The native menu bar is untried on a Mac
  **(unverified)**; [demos/native-menu.md](demos/native-menu.md) is its test script.
- Idle memory is about 234 MB in the charted process (DuckDB's cache) plus the web
  view's own process, measured on Linux (perf.md).
