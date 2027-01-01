# First five minutes: test script for a Mac and for Windows

Launch stage 9: the Welcome screen, a file dropped on the window, Get data, and the
import report's next steps. It was built on Linux. The browser tests
(`ui/e2e/firstfive.spec.ts`) drive it with made-up drop events, which prove the app's
side and nothing about what Finder, Explorer or the web view really send. **The drops in
parts 2 and 3 need a person's hand**: a session that drives the GUI through accessibility
cannot drag from Finder. Everything else can be driven either way.

How it is built: [GOTCHAS.md](../GOTCHAS.md), "Platform" (`dragDropEnabled`).

## Before you start

- Run the bundled app (`bin/build`, then open it), not only `bin/dev`.
- **Start the app with its own state and documents folders,** so the run never touches
  the real Recent list, settings or the projects in `~/charted`:
  `XDG_STATE_HOME=<folder>/state XDG_DOCUMENTS_DIR=<folder>/documents <path to>/charted.app/Contents/MacOS/charted open`.
  Only an app started that way has them. Reopening charted from the Dock, Finder or
  Spotlight starts it without them, on the real folders: if the app is closed during
  the run, start it again from the terminal, and tell the person at the computer so.
- Have ready: a small CSV (a header and a few rows), an `.xlsx` with two sheets, a file
  over 256 MB of any data kind, a picture, and a Power BI project folder (the repo has
  one: `crates/core/tests/fixtures/Contoso/Contoso.pbip`).
- Write one line per numbered step: **pass**, **fail** (what happened instead) or **not
  tried** (why). Take a screenshot where a step says so.

## 1. Welcome

1. Start charted with no project. The Welcome screen shows three cards that look
   equally important: *Start from a schema…*, *Get data…* and *Open a Power BI project…*.
   Above them is a line to type an idea in
   (*Start from an idea…*). Under them are the sample, then the recent projects with *New project…* and *Open
   project…* beside the heading. Screenshot in Pine and in Evergreen (Themes is in the
   command palette, ⌘K or Ctrl+K).
2. The sample's row shows a small drawn report page (cards, a line chart, bars, a donut, a
   table) in the theme's colours, not a blank or broken picture.
3. *Open a Power BI project…* opens the system file dialog, filtered to Power BI
   projects. Choose `Contoso.pbip`: the import report opens. Every line under *Not
   imported, or only partly* has a second line with an arrow that says what to do next.
   *Open Transform data* closes the report and shows the query editor.
4. Close the project. *Documentation* at the bottom opens charted's README on GitHub in
   the default browser, and nothing else.
5. On a Mac: the **File** menu has *Get data…*, and **Help** has *Documentation*. Both
   work with no project open.
6. Switch the language to Arabic (System Settings, then restart charted). The Welcome
   screen mirrors; the sample picture does not. The times in the Recent list are in
   Arabic too.

## 2. Drop a data file (by hand)

7. Drag the CSV from Finder or Explorer over the window and hold it there. A dashed
   frame and *Drop to open* appear. Move it away without dropping: they go.
8. Drop the CSV. The window must **not** turn into the file's text. Get data opens with
   the first rows, a type under each column name, and *Copied into the project as
   data/…*. The title shows a new project named after the file. Screenshot.
9. *Load*. The report opens, a toast says *Loaded …*, and the table is open in the
   Fields pane. Tick two fields: a visual appears. That is three steps: drop, Load, tick.
10. Look in the project folder (`<folder>/documents/charted/…`): `data/` holds a copy of the CSV.
11. With that project open, drop the `.xlsx`. Get data lists its sheets; tick both, then
    *Transform first*. The query editor opens with both queries.
12. Drop the picture: a toast says charted can't open it, and nothing else changes. Drop
    it again while the toast is still there: there is still one toast, not two.
13. Drop the file over 256 MB: Get data says it is too large and to choose it with
    Browse. Then choose it with the drop zone's click: it previews without being copied.
14. Drop two CSV files at once: the first opens, and a toast says to drop one at a time.
    *Cancel*, and look in the project's `data/` folder: no copy of the cancelled file
    is left. Do it twice more: still none (no `name (2).csv`, `name (3).csv`). Then drop
    one CSV and, with its preview showing, drop another: only the second one's copy is
    in `data/`, and after *Load* it stays.
15. On Windows: repeat step 8 with charted run normally and the file dragged from an
    Explorer window, and note whether the drop is accepted at all. (A window run as
    administrator refuses drops from Explorer; that is Windows, not charted.)

## 3. Drop a project (by hand)

16. With no unsaved changes, drop `Contoso.pbip`. A dialog says the file came without
    its location and offers *Choose the file…*, which opens the file dialog.
17. Make a change, then drop `Contoso.pbip` and choose the file: charted asks about the
    unsaved changes before it opens anything.

## 4. Drags inside the app still work (by hand)

18. In the sample, drag a field from the Fields pane onto a visual, and one into a well.
    Drag a page's visual to move it. Reorder a step in the query editor by dragging.
    None of these shows *Drop to open*.
19. Drag an image file from Finder over the app while a text box is being edited, and
    drop it: the app must still be there afterwards.

## 5. Get data without a drop

20. *Get data…* on the Welcome screen, then *Excel workbook*: the file dialog shows
    workbooks only. Choose one; the preview follows the sheet you click.
21. *Cancel* and open Get data again: the workbook is **not** under *Recent files* (a
    file that was only previewed is not remembered). Choose it again and *Load*; open
    Get data once more: now it is. Search "data": *SQLite database*, *PostgreSQL
    database* and *Enter data* remain. On a Mac, no suggestion bubble from the system
    appears under the search box while typing (nor under the Fields pane's).
22. *PostgreSQL database* asks for the server and who signs in, *Connect* lists its tables
    and views; *SQLite database* opens its own dialog; *Enter data* opens the grid.

## What to send back

The step list, the screenshots, and for any failed drop: the macOS or Windows version,
and whether the window turned into the file, ignored it, or showed an error.
