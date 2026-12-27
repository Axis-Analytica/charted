# Known limits

Things charted does not do yet, or does differently from Power BI, collected from the
"deferred" lists of each milestone. Items finished since were removed on 2026-12-21
after checking the code and [dax-support.md](dax-support.md). An item marked
**(unverified)** could not be confirmed either way in that pass: check before relying
on it.

For the wider comparison with Power BI see [GAPS.md](GAPS.md). For what users should
know about import and export see [powerbi.md](powerbi.md).

## The ones to know first

The website's *Known limits* page is made from this part (`site/build.mjs`): keep it short,
and written for someone who uses Power BI and has never seen this file. The rest of the
file is the full list.

<!-- site:limits -->
### Files

- A `.pbix` is read, never written. charted saves a project of its own, and exports Power BI projects (`.pbip`).
- An encrypted `.pbix`, one connected to a published model, or one with a model from before 2018 doesn't open. charted says which it is and what to do.
- One charted export has been opened in Power BI Desktop. It opened without errors, but no data was loaded, so its numbers and formatting haven't been checked there. The model part of an export has been published to the Power BI Service and queried there.
- A project started from a schema exports its made-up rows as ordinary data, with nothing in the files that says so. Whoever has access puts the real source in place in Power BI, table by table.
- Left out on import, and listed in the import report: custom visuals, R and Python visuals, maps, perspectives, translations and dynamic format strings.

### How it looks

- Three Microsoft samples and one real report were compared with the Power BI Service in December 2026. The look comes close; expect differences in fonts, spacing and default colours.
- Shadows, padding, analytics lines, chart colours that follow a rule and icons in table cells don't come across.
- Fonts your computer doesn't have are replaced by similar ones.

### Data

- charted only imports data. There is no DirectQuery and no live connection to a published model.
- Sources: CSV, Excel, JSON, Parquet, folders of CSV files, files on the web, SQLite and PostgreSQL. SQL Server, SharePoint, Snowflake and the rest are not there yet.
- A table whose Power Query charted can't run arrives with its columns and no rows, or with the rows the `.pbix` held. The query is kept and goes back on export.
- Nothing refreshes on a schedule, and there is nowhere to publish to: charted is an editor on your computer.

### Model and DAX

- Many-to-many and one-to-one relationships filter as Microsoft's documentation says, but the numbers have not been compared with Power BI's.
- Window functions (`OFFSET`, `INDEX`, `WINDOW`), visual calculations and `UNION` are not there yet. A measure that uses one shows an error rather than a wrong number.
- `IFERROR`, `ISERROR` and most of `FORMAT` follow Microsoft's documentation and have not been compared with Power BI's answers.

### On your computer

- The Mac and Windows installers are not signed yet, so each system asks before the first start.
- On a Mac and on Windows, PDF export goes through the system's print dialog.
- charted doesn't check for updates.
- Of the AI agents, only Claude Code has been used for real work in charted. Codex and the ones that open in a terminal have not been run from start to finish.
<!-- /site:limits -->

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
- A slicer lists a field's first 5,000 values; its search finds the others.
- The matrix shows leaf column members and the grand total column, with no intermediate
  column subtotals. An imported matrix opens as the report had it; what is opened and
  closed here is view state and is not saved. Columns past the levels an import has open
  show with *Expand all*. There is no stepped or tabular layout switch and no drill buttons.
- An imported matrix that was drilled to a lower level (its first row fields hidden) shows
  those fields too, open.
- A picture in a table or a matrix must be in the value itself (`data:image/…`, up to about
  5 MB). One at a web address is never fetched. Cards, slicers and charts show the text.
- The axis of column, bar and combo charts is always one of categories: a sort by value
  reorders numbers and dates there. Power BI may keep them in order. **(unverified)**
- Highlights apply to column, bar, pie, donut and scatter charts. Line charts filter,
  as in Power BI.
- Images are stored as data URLs in the visual's objects, with a 5 MB cap. An import
  takes 96 MB of them in all; the report lists the rest.
- Selection and expansion state is lost when switching pages. Power BI keeps them.
  **(unverified)**
- Drill works on charts' axes, the pie legend and a scatter chart's values; the matrix keeps expand and collapse.
  Drill state is saved with the visual and is undoable (Power BI doesn't undo it).
  There is no cross-report drill-through. Drill-through filters are view state.
- Bookmarks keep data state only: no visibility, spotlight, selection or "current
  page" options. Showing one is an undoable edit.
- Area charts filter like line charts and can't show a highlight. A 100% stacked area
  chart cuts negative values off at 0, as the 100% stacked columns do.
- The Format pane is thin compared with Power BI's (see GAPS.md, "Report formatting").

- *Export data*:
  - A matrix is written flat: its row and column fields to the last level, one row for
    each combination, whatever is expanded. Totals and subtotals are left out, of tables
    too, so that the rows can be summed again.
  - Values are raw, not formatted. Fields used only for conditional formatting are not in
    the file. A highlight adds a column for the highlighted part of each value.
  - CSV is UTF-8 without a byte order mark, with commas and decimal points. Excel on a
    computer with a decimal comma may need *Data > From Text/CSV*.
  - The guard against formulas changes text that starts with `=`, `+`, `-`, `@`, a tab or
    a line break (an apostrophe in front), unless it is a plain number. The message says
    how many. Without the guard the text is exact.
  - Excel holds 15 digits and dates from 1900: longer numbers and older dates are written
    as text and counted in the message. More than 16,384 columns, or a text over 32,767
    characters, is refused.
  - The memory used is that of the visual's own query: grouping 10 million rows took 2 GB
    (see [perf.md](perf.md)).
- Column widths: a matrix has one width per value, for all its column groups, and one for
  its row headers. A text column can be made too narrow for its text; a number, date or
  time can't.
- *Show SQL*:
  - A variable inside an iterator or CALCULATE has no single value and is listed as such.
    A table variable shows its number of rows.
  - Calculation items change the value but are not applied to the variables; a note says
    so.
  - The list of rows and points has the first 200; right-click any other.
  - The query is the one charted runs on DuckDB. With *View as* it holds the roles'
    filters, so it shows how a role is defined.

## Model and DAX

- Many-to-many relationships **(all unverified)**: Microsoft documents that they join by
  matching keys, add no blank row and are not part of the expanded table. charted takes a
  blank key to match nothing, not even another blank. Grouping by a column across one leaves
  out rows without a match, which the total has. A model where such a relationship gives
  filters two paths to a table shows an error in the visuals that need it.
- Row-level security follows the single direction of a relationship, also where it filters
  both ways.
- The relationship dialog has no "Assume referential integrity" or "Apply security
  filter in both directions" options.
- Model view cards cannot be moved with the keyboard. **(unverified)**
- Time intelligence: no OPENINGBALANCE or CLOSINGBALANCE functions, no STARTOF or
  ENDOF functions, no week family. PREVIOUSYEAR takes no year-end argument.
- SAMEPERIODLASTYEAR and its kin on DateTime columns that carry times.
  **(unverified since M11.4 added DateTime)**
- IFERROR and ISERROR catch an error in the value's own expression (a failed VALUE or
  DATEVALUE, FIND that finds nothing, ERROR, an invalid argument, a date shift over a
  selection with gaps), in the measures it refers to, and row by row inside an
  iterator. They do not catch an error raised while an iterator or aggregate inside
  the value reads its rows (`IFERROR ( SUMX ( t, VALUE ( t[c] ) ), 0 )`), or inside a
  percentile: the visual shows the error where Power BI shows the alternate. It is
  never a wrong value. A few shapes are refused when the measure is saved ("IFERROR or
  ISERROR around this expression"): a value with an IN over a table expression.
- FORMAT's third argument takes eleven locales (dax-support.md); another is an error.
  Without it FORMAT uses en-US, where Power BI uses the model's culture.
- CROSSFILTER is recognised but not evaluated. UNION,
  CONVERT, HASONEFILTER and CALENDARAUTO are not recognised.
  NETWORKDAYS takes no holidays table.
- FIRSTNONBLANK and LASTNONBLANK of a column with blanks, or whose table has the blank
  row, count the blank as its first value. **(unverified)**
- Calculation items apply to the measures a visual shows, not to measures those
  measures use (Power BI applies them to every measure reference). An item's format
  string applies only when it is the one item picked for the visual.
- A measure that is never blank: dax-support.md says it shows a row only where the
  visual's tables have data, while the M11.2 notes say result rows now follow Power BI
  (every combination of the grouped values). **(unverified which is current)**
- TOPN ordered by a measure alone keeps every row when a slicer, a filter or CALCULATE
  filters another column of the same table: "top 3 brands" lists all brands under a filter on
  the category. It follows one answer recorded from Power BI (July 2025 of *Top 2 Products
  Qty*, by month, camping) and may be the wrong reading of it: 1.7.0 gave three. An
  expression around the measure (`[Sales] + 0`) ranks each row.
- CONCATENATEX with an order expression leaves tied rows where Power BI does in every
  recorded answer, which cover lists of up to nine values, descending. For longer lists
  and ascending order the same rule is assumed.

### Table variables, filters over several columns and new functions, not yet checked in Power BI

These follow the documented semantics: a variable is evaluated once, where it is defined.
380 queries in `conformance/queries.json` wait for Power BI's answers. **(all unverified)**

- Inside another CALCULATE or iterator, a variable holding whole rows of a table on the many
  side of a relationship (`FILTER ( Sales, … )`) can be iterated but not used as a filter:
  the measure says so. Power BI filters by the expanded table, which would replace filters on
  the related tables as well. An automatic date table counts as a related table.
- A filter over several columns loses only those that another filter or a row replaces; the
  others keep the values they had, no longer tied together. It is how DAX is described, and
  no recorded answer contradicts it.
- After context transition, ISFILTERED is true for the key column of a related table, not for
  its other columns; Power BI may say so for all (the golden measure *Filtered By A Row* asks
  it).
- SUMMARIZE can't group by a column its table has no many-to-one relationship to; the measure
  says so.
- DATATABLE takes dates written year first only, and needs at least one row.
- In the context that defines them, whole rows of a fact table as a filter
  (`CALCULATE ( [Sales], FILTER ( Sales, … ) )`) narrow the related tables' filters. In a row
  context Power BI is expected to replace those (the golden measure *Row Then Sales Rows*
  asks it).
- A current row becomes a filter once: the filters of a CALCULATE replace it for the
  measures inside too. The recorded answers neither confirm nor contradict this.
- `IN` a table compares as `IN` a list does (blank equals 0 and ""); TREATAS is strict.
- DISTINCT of a table expression that may repeat rows is refused.
- A date shift over a selection with gaps is an error only where its value is used. Inside
  RANKX, TOPN or CONCATENATEX it is one even in an IF branch that isn't taken. When DIVIDE's
  denominator is blank or zero its numerator isn't computed, so an error there doesn't show; the
  documentation doesn't say what Power BI does.

### FORMAT and errors, not yet checked in Power BI

FORMAT, IFERROR, ISERROR and ERROR follow Microsoft's documentation and have not been
through the conformance run (270 of the queries in `conformance/queries.json` wait for it).
Where the documentation is silent charted made these choices. **(all unverified)**

- A value that rounds to zero under its format uses the zero section, or the first
  section without a minus sign (`FORMAT ( -0.001, "0.00" )` is `0.00`).
- A number is rounded to 15 significant digits and then half away from zero, so
  `FORMAT ( 1.005, "0.00" )` is `1.01` and `FORMAT ( 2.5, "0" )` is `3`.
- No decimal separator is written when no decimals follow (`FORMAT ( 5, "#.##" )` is
  `5`, where Visual Basic writes `5.`).
- A fourth section is used for a blank value; with fewer sections blank is empty text.
- Text passes through unchanged under any format; it is not read as a number or date.
- `Currency` is `$#,0.00` with a leading minus for negatives; `Scientific` is
  `0.00E+00`; `Medium Date` is the same as `Long Date`; `Medium Time` is `hh:nn AM/PM`
  and `Short Time` is `hh:nn`.
- `General Date` of a whole date has no time, and of a time alone has no date.
- TRUE and FALSE under a number format are 1 and 0 (Power BI may use -1).
- A number under a date format is a day count from 30 December 1899; outside years 1
  to 9999 it is an error. A date under a number format is that day count.
- `w` and `ww` count weeks from Sunday with week 1 holding 1 January; `c` is the
  general date; `ttttt` is the long time; `AMPM` follows the locale. Parts of a second
  are cut, not rounded.
- Infinity and NaN under a custom number format are written as General Number writes
  them.
- Locales other than en-US (separators, month and day names, date order, currency) are
  from general knowledge of those cultures, not from Power BI.
- `IFERROR ( 1 / 0, x )` is Infinity, since division by zero is not an error in a
  measure. Power BI may raise errors charted does not (text plus a number, overflow),
  and the reverse.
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
- SQLite tables are typed in, not listed. Folder combines CSV files only. Excel from the
  web is not read.
- PostgreSQL has been tried on versions 15 and 18, and CI tests it on 14, 17 and 18. Its
  limits:
  - It signs in with a user name and password only: no client certificates, Kerberos or
    cloud identities. The connection is encrypted when the server offers it, but the
    server's certificate is not checked, and there is no setting for it in the window;
    start charted with `PGSSLMODE=verify-full` (and `PGSSLROOTCERT`) to insist on both.
  - A step that filters rows (by comparing, not by "contains"), picks columns or keeps the
    first rows runs on the server. Everything else, grouping and merging included, runs
    in charted on the rows that are left.
  - `numeric` without a size, or with more than 38 digits, loads as a decimal number of
    about 15 digits. Arrays and composite types load as JSON text; enums, UUIDs, intervals
    and times with a zone as text. `infinity` dates load as blank. Columns whose names
    differ only in capitals get a number added. A `bigint` above 9,007,199,254,740,992 is
    stored exactly but shown rounded, as from any source.
  - A load or refresh can't be cancelled, as with every source. While charted waits for a
    server that doesn't answer (10 seconds at most), the window waits too.
  - A PostgreSQL query in an imported Power BI project isn't connected: its table arrives
    with its columns and no rows, and the query goes back on export.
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
  shapes in `crates/tmdl/src/mquery.rs` are reported, not imported. A table whose M
  charted can't run comes in with its columns and no data; the M is kept and exported
  unchanged.
- Kept Power Query is checked by reading charted's own export back. No export with it
  has been opened or refreshed in Power BI Desktop. **(unverified)**
- M that charted runs is exported as charted writes it, not as it was.
- From a `model.bim`, partitions that aren't M, data sources and refresh policies are
  turned into TMDL from its documentation: no sample project has them. **(unverified)**
  A setting that is a list of objects (other than annotations) isn't kept; the report
  names it.
- Kept M whose first line is just ``` doesn't survive an export (it isn't valid M).
- A query that kept M uses can't be renamed or removed. charted looks at the names in
  the M and, when unsure, counts one as used. Names built as text
  (`Expression.Evaluate`, `#shared`) aren't seen.
- Not all of Power BI's formatting comes across (powerbi.md, "Formatting"). What doesn't:
  - Shadows, dividers and padding, and small multiples' own settings.
  - A legend's title; an axis that is logarithmic, inverted or on the other side; a
    chart's analytics lines; labels set for one series, or with a detail line.
  - Colours for a pair of values, and chart colours that follow a rule.
  - In tables: colours taken from a field, rules on text or percent, icons, values shown
    on rows, totals of one level, and a data bar's axis colour or direction.
  - In the new card: labels when values have different numbers of them, a label's look when
    they aren't all alike, cards for each value of a field, and the values' share of the
    height.
  - A line's style or colour for one series, and a colour that changes along the line.
  - A button's padding and its look when disabled; pictures larger than 5 MB.
- The range of an axis is ignored on a 100% stacked chart, which always runs from 0 to 100%.
- How imported formatting looks has not been compared with Power BI. That covers its
  default colours, borders and axis titles by a file's age, and how a picture fits.
  **(unverified)**
- Theme colours become plain colours on import.
- Fonts that aren't installed are replaced. Imported text boxes, card values, button text
  and titles are then drawn smaller where they would overflow; text in tables and charts is
  not. Segoe UI's, Tahoma's, Georgia's and Times New Roman's stand-ins are scaled to the
  published average widths of those fonts, so one line can still be wider or narrower. The
  widths of DIN and Cambria aren't published; theirs aren't scaled. **(unverified)**
- A title or subtitle with a text but nothing on whether it is shown is taken as shown,
  and a table without a title's text as having no title. **(unverified)**
- An export's words for formatting are checked against Microsoft's theme schema, and its
  filters, slicer choices, bookmarks and analytics lines have the shapes of Microsoft's
  sample files. How Power BI draws them hasn't been compared. Least sure: the rounding of
  buttons and shapes (Power BI has two settings for it), the grid of small multiples, and
  lines over a measure's values on bars and columns, which the samples have on a line chart
  only. **(unverified)**
- An export of a report made in charted says charted's defaults on each visual, so that
  Power BI's own don't show. In Power BI's Format pane those settings look as if someone
  had set them.
- Filters with *ends with*, *this* or *next* date periods, and Top N on a page or the report
  don't filter in an exported report. The export report names each.
- **Opening a `.pbix` is a one-way import**, and it has not been checked against Power BI
  itself. The data was checked against the file's own statistics and for being complete,
  on eight public samples; totals and visuals were not compared with Power BI's. Encrypted
  files, reports connected to a model elsewhere, models compressed by several threads and
  models with metadata from before 2018 are refused, with what to do instead. Dynamic
  format strings, linguistic schemas and custom visuals' code are not read.
  [pbix-spike.md](pbix-spike.md) has the format.
- The data of a `.pbix` is a copy, as of the file's last refresh in Power BI (some files
  don't say when that was). It has every row, whatever the security roles say. A
  *Refresh* that finds the table's source replaces them, and so does editing the query.
- Binary columns of a `.pbix` stay empty, and so does a column whose values can't be read
  or don't agree with the file's statistics. The import report names each.
- Calculated columns and tables of a `.pbix` keep Power BI's stored values until their
  formula, or something it reads, is edited or refreshed. The import report lists those
  where charted's own result differs. Dates are kept to the microsecond, so a formula
  that turns a time into milliseconds can differ in the third decimal. A formula charted
  can't compute keeps its stored values only until then. The comparison stops after a
  minute, and a formula it didn't reach isn't listed.
- Automatic date tables come only from a Power BI file: a date column made in charted
  has no `.[Month]`. Use *New date table*.
- Rows with no date have no (Blank) on a date hierarchy, as with any relationship whose key
  is blank. Power BI may show one. **(unverified)**
- A slicer on a date hierarchy shows only its first level. A visual drilled into one value
  opens at that level with every value; the file doesn't always say which it was.
  **(unverified)**
- Projects imported before automatic date tables were read don't get them; import the file
  again.
- Importing a `.pbix` shows no progress and can't be cancelled. The largest sample (1.3
  million rows) takes about two seconds. An import stops with a message at a thousand
  million rows or 32 GB on disk.
- Rows replaced by a refresh leave their Parquet file in the project's `data` folder.
- A data file on a network path (`\\server\share`) isn't loaded by an import or by opening
  a project, until you have used *Locate…* or *Refresh* for it in that project on this
  computer. Moving the project's folder asks again. A mapped drive letter looks like any other
  folder and is read.
- `charted export pbit` is an experiment: no Power BI Desktop has opened such a file. The
  parts follow two of Microsoft's sample files, but the newer report format inside a
  template wasn't among them. Whether Power BI asks for the parameters before it needs a
  sign-in for the real source isn't known either. Tables with several partitions keep them,
  and have no sample rows. **(unverified)**
- charted never writes a `.pbix`: it saves its own project and exports Power BI projects.
- Of a report's filters, lists of values, comparisons, *contains*, *starts with* and two
  conditions with and/or are read. Top N, relative dates and conditions on totals come in
  as filters that don't filter yet, and the import report lists each.
- Bookmarks bring the page, filters, slicer choices and sorting. Showing and hiding
  visuals, spotlight and "stay on this page" are not part of charted's bookmarks.
- Visual groups are taken apart: members keep their places, layers and visibility.
- One of charted's exports has been opened in Power BI Desktop, without its data. They are checked against
  Microsoft's schemas and round-trip through charted. The .NET TOM check
  (`TmdlSerializer`) was never run either.

## Start from a schema

- It always makes a new project; tables can't be added to an open one from the window. The
  agent's tool works only in a project without tables, because loading clears undo.
- A relationship has one column, so a foreign key of several columns is left out, and so is
  one to its own table. The reader names each.
- Only a schema that gives no relationships at all gets suggestions from the names.
- Made-up rows end with the last whole month (in January, with November), so a report of
  the last few days or of this month is empty on them. Budgets and targets go on to the end
  of the year: compared without a date filter, they are ahead by the months to come.
- What a made-up number should be near is taken from the columns' names, which are read in
  English, and from the relationships.
- Made-up rows ignore defaults, computed columns and checks other than a list of values.
- *Export Power BI project* writes made-up rows as ordinary data. The export report names
  the tables; the exported files don't mark them. Nor does a page exported to PDF.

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
- macOS: Quit from the Dock menu, and logging out, are meant to ask about unsaved
  changes like ⌘Q does, but that part has not run on a Mac yet **(unverified)**; until
  it has, expect them to end charted without the question (the changes are offered for
  recovery at the next start). Asked a second time in a row, they always quit. Quit
  from the menu bar, ⌘Q and the close button do ask. The window keeps its native title
  bar; there is no overlay title bar yet. The native menu bar is untried on a Mac
  **(unverified)**; [demos/native-menu.md](demos/native-menu.md) is its test script.
- Idle memory is about 234 MB in the charted process (DuckDB's cache) plus the web
  view's own process, measured on Linux (perf.md).
