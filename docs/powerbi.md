# charted and Power BI: what comes across

charted reads and writes Power BI projects (PBIP), so you can bring existing work in and
take it back out. What it can't use is never dropped silently: an import ends with an
**import report** listing each thing that didn't come across and why. You can see the
report again from the banner in the app, or on the command line with
`charted import-pbip <file> --json`.

Found something that should come across and doesn't? Please
[open an import issue](https://github.com/Axis-Analytica/charted/issues/new?template=import.yml).
Attach the import report, and the project if you can share it.

## Importing (Power BI → charted)

**Formats.** A `.pbip` folder with its semantic model in TMDL (a `definition/` folder)
or TMSL (`model.bim`), and its report in PBIR or the older `report.json`. You can also
import a `model.bim` on its own. Use *File → Import Power BI project…* in the app, or
`charted import-pbip <file>`.

**`.pbix` and `.pbit` files** open directly: open or import one, drop it on the window, or
run `charted import-pbip <file>`. You get a charted project with the file's pages,
visuals, measures, tables and relationships.

**The data comes with it**, as of the file's last refresh in Power BI. charted copies each
table to a Parquet file in the project's `data` folder, and the first lines of the import
report say when that refresh was, if the file does.

- **It is a one-way import.** The file itself is never changed, and charted never writes a
  `.pbix`: it saves a charted project, and exports a Power BI project. The export has the
  original queries, not the copied rows.
- **Every row is in the project**, whatever the file's security roles say. Think of that
  before you pass a project on.
- **The rows stay until newer ones replace them.** Where charted can read the source (a
  CSV or Excel file, for instance), *Locate…* or a *Refresh* that finds it loads it.
  Otherwise a *Refresh* leaves the table as it is.
- **Calculated columns and tables show the values Power BI stored** until you edit or
  refresh something they read. Then charted computes them. The import report lists those
  where the two differ.
- The import has not been checked against Power BI itself. Compare a few totals before you
  rely on them.

Some files can't be opened, and charted says which kind it is and what to do:

- **Encrypted by a sensitivity label.** Only Power BI can open it, for the people it was
  shared with.
- **Connected to a model that isn't in the file**, such as a published one.
- **A model stored in a way charted doesn't read** (compressed by several threads at once,
  or from before 2018), or a damaged file. Open it in Power BI Desktop, choose *File →
  Save as*, pick *Power BI project files (\*.pbip)*, and import the `.pbip`.

| Comes across | Notes |
|---|---|
| Tables, columns (types, formats, summarisation, sort by, data categories, display folders, hidden) | |
| Measures and their DAX | Measures that use DAX charted doesn't evaluate yet still come across; the report lists them ([what's supported](dax-support.md)). |
| Calculated columns and tables | |
| Relationships (cardinality, cross-filter direction, active or inactive) | |
| Hierarchies | |
| Roles with DAX row filters | |
| Calculation groups, field parameters and what-if parameters | |
| Power Query that loads files: CSV, Excel, Parquet and JSON, on disk or on the web | Covers promoted headers, type changes, removed, selected and renamed columns, skipped and kept rows, sorted rows, distinct rows and grouped rows (`Table.Group` with sum, average, minimum, maximum and count). A file that has moved is reported; locate it in *Transform data*. Web files load when you *Refresh*, after asking. |
| Queries that start from another query (*Reference*), tables typed in with *Enter data*, and calendars built with `List.Dates` | |
| JSON columns: *Parse → JSON* (`Table.TransformColumns` with `Json.Document`), then `Table.ExpandRecordColumn` and `Table.ExpandListColumn` on the parsed column | They become charted's *Expanded JSON* and *Expanded JSON to Rows* steps. The new columns are text until a type change (as they are untyped in Power Query), and come after the other columns rather than in the parsed column's place. |
| Report pages and visuals of the types charted has, with their fields, position, sort and title | From PBIR and the older format alike. Visuals in a group come out of it, in the same place. |
| Filters on the report, pages and visuals, and what slicers have chosen | Lists of values, comparisons, contains, starts with, and two conditions with and/or. |
| Bookmarks | The page, its filters, slicer choices and sorting. |
| The report's custom theme | |

| Doesn't come across yet | What happens |
|---|---|
| Other M (databases, APIs, custom functions, steps charted doesn't know) | The table comes in with its columns but no data (from a `.pbix`, with the rows it holds), and the M is [kept for the export](#power-query-charted-cant-run). The report names the M function. |
| Tables with several partitions, or one that isn't M (an entity, a policy range, a query on a data source) | The same: no data here, and the partitions are kept for the export. |
| Visual types charted doesn't have (custom visuals, R and Python visuals, maps, and others) | Left out; the report lists each one by page. |
| Fields a visual uses that aren't in the model, or have no matching role in charted | Left out of that visual; the report counts them. |
| Top N and relative date filters, and conditions on totals | The filter comes in without filtering; the report lists each one. |
| Bookmarks that show or hide visuals | The bookmark comes in without that part; the report lists them. |
| Binary columns inside a `.pbix` | The column is empty; the report names it. |
| Dynamic format strings | The measure keeps its static format. |
| Perspectives and translations | Left out. |
| DirectQuery, composite models and live connections | charted is import-only (DuckDB). A DirectQuery table's partition is kept for the export; a report connected to a published dataset can't be imported. |

### Power Query charted can't run

charted keeps it as it is, and an export gives it back word for word:

- **Tables:** the M, the partition's name, mode, query group, annotations and other
  properties, and the table's refresh policy (incremental refresh).
- **Shared queries:** functions, parameters with their `meta [...]`, staging queries and
  their query groups. Text parameters charted reads are kept too.
- **Data sources** of older models, and the compatibility level when it is above the one
  charted writes.

In charted such a table has its columns and no rows, and *Refresh* leaves it as it is.
*Transform data* shows the M, read only. Steps can't be added, because there are no rows
to work on.

Kept M finds other queries by name. charted therefore refuses to rename or remove a
query, or a table, that kept M uses, and says which query uses it.

Two things do change:

- **M that charted runs is written anew.** It gives the same columns, but its text is
  charted's: files are read relative to charted's `SourceFolder` parameter. If the
  project already has a parameter of that name, charted's is called `SourceFolder 2`.
- Line breaks inside the M follow the exported file (`\n`).

**Data files on a network.** An import never contacts a server that the file names
(`\\server\share\…`), since that would tell the server who you are. Those tables come in
empty (or with the rows of the `.pbix`); choose *Locate…*, or *Refresh* to read the file
where it is. charted remembers that for the project on your computer, not in the project.

## Exporting (charted → Power BI)

Use *File → Export Power BI project…*, or `charted export pbip`. This writes a PBIP that
Power BI Desktop opens:

- **The model as TMDL:** tables, columns, measures, relationships, hierarchies, roles and
  calculation groups, with an M partition per table generated from its load
  steps, or [the original M](#power-query-charted-cant-run) where charted only keeps it.
- **The report as PBIR:** written to Microsoft's published schemas, which the tests
  check.

### JSON columns

charted keeps JSON as text between steps and parses it in the step that expands it; Power
Query parses once and passes records and lists along. So that both give the same table,
each JSON step is exported as one M step holding a small `let`:

| charted step | The M it exports as |
|---|---|
| Expanded JSON (objects into columns) | `Table.TransformColumns(prev, {{"col", each … Json.Document(_) …}})` (only objects are kept; anything else becomes null), `Table.ExpandRecordColumn(…, "col", {keys}, {new names})`, each new column's values written back as text (`Json.FromValue` for nested objects and lists, so a later step can parse them again), `Table.TransformColumnTypes(…, {types}, "en-US")`, and `Table.ReorderColumns` to put the new columns last, where charted has them. With *Keep the original column*, a copy (`Table.DuplicateColumn`) is expanded instead. |
| Expanded JSON to Rows (lists into rows) | The same parse keeping only non-empty lists, each item written back as text, then `Table.ExpandListColumn(…, "col")` and the column typed as text. A row with no list, an empty list or text that isn't JSON stays as one row with null, in both. |

A chain (rows, then columns, then a nested field's columns) is valid M in any order,
because every step takes text and leaves text. Importing charted's own export gives the
same steps back.

Where the two differ:

- A value that doesn't convert to a field's type is blank in charted and an error cell
  in Power Query, as with *Changed Type*.
- Numbers pass through text: charted keeps a number as the JSON wrote it (`1.50` reads
  as `1.5`); Power Query writes it from its own number (`1E+21` for very large ones).
  Typed columns hold the same values.
- An object with the same key twice gives its first value in charted; Power Query
  refuses such an object, so the row is blank there.
- A column from a JSON *file* that already holds nested values is expanded as it is in
  both, without parsing.

What PBIR has no place for is carried in annotations, so importing charted's own export
brings everything back exactly. That covers advanced and Top N filters, slicer choices,
drill state, bookmark states and charted's own formatting. Power BI ignores those
annotations, so those parts don't show there.

Optionally the export copies the data files and sets the folder Power BI reads them from,
for opening it on another machine.

**How far the export has been checked.** The model export is used by charted's own
conformance run: a test model is exported as a PBIP, published to the Power BI Service,
refreshed and queried there (see [the conformance notes](../conformance/README.md)).
The report export is checked against Microsoft's schemas, and a whole export
round-trips through charted.

**Not verified yet:** opening an export in Power BI Desktop itself. That leaves the
report (PBIR) as Power BI draws it, and the M charted writes for Excel, Folder and
other file sources and for the two JSON column steps, unchecked in Power BI.

## DAX

charted evaluates DAX with its own engine, and checks it two ways. Every supported
function is tested case by case, and with thousands of random measures, against a
reference implementation. The fixed cases are also run through the Power BI Service and
compared with Power BI's own answers: 3,547 of 3,550 queries agree, and the three that
differ (the order of tied items in CONCATENATEX) are listed in
`conformance/known.json`.

[dax-support.md](dax-support.md) lists the 215 functions that are evaluated and the few
that are recognised but not yet evaluated. The commonest gaps today are DATATABLE,
CROSSJOIN and dynamic format strings. FORMAT and IFERROR are not yet checked against
Power BI.
