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
- Three Microsoft samples and one real report were compared with the Power BI Service in
  December 2026. Nearly all the numbers compared agreed, and the ones that didn't were traced
  and fixed. Compare a few totals of your own before you rely on them.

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
| Measures and their DAX, formats and data categories | Measures that use DAX charted doesn't evaluate yet still come across; the report lists them ([what's supported](dax-support.md)). |
| Calculated columns and tables | |
| Relationships (cardinality, cross-filter direction, active or inactive) | |
| Hierarchies | |
| Automatic date tables: `Sales[Date].[Month]` in formulas, and date hierarchies in visuals, filters, slicers and bookmarks | The hidden tables aren't listed; a date column has its hierarchy under it in the Fields pane. One that is missing or isn't what Power BI makes is left out, and the report lists the date column. |
| Roles with DAX row filters | |
| Calculation groups, field parameters and what-if parameters | |
| Power Query that loads files: CSV, Excel, Parquet and JSON, on disk or on the web | Covers promoted headers, type changes, removed, selected and renamed columns, skipped and kept rows, sorted rows, distinct rows and grouped rows (`Table.Group` with sum, average, minimum, maximum and count). A file that has moved is reported; locate it in *Transform data*. Web files load when you *Refresh*, after asking. |
| Queries that start from another query (*Reference*), tables typed in with *Enter data*, and calendars built with `List.Dates` | |
| JSON columns: *Parse → JSON* (`Table.TransformColumns` with `Json.Document`), then `Table.ExpandRecordColumn` and `Table.ExpandListColumn` on the parsed column | They become charted's *Expanded JSON* and *Expanded JSON to Rows* steps. The new columns are text until a type change (as they are untyped in Power Query), and come after the other columns rather than in the parsed column's place. |
| Report pages and visuals of the types charted has, with their fields, position, sort and title | From PBIR and the older format alike. Visuals in a group come out of it, in the same place. |
| Filters on the report, pages and visuals, and what slicers have chosen | Lists of values, comparisons (of a measure or a total too), contains, starts with, two conditions with and/or, Top N, and *is in the last* … with today included. |
| Edited interactions between visuals | From PBIR. |
| Bookmarks | The page, its filters, slicer choices and sorting. |
| The report's theme | Its custom theme, else the base theme it names, else Power BI's default colours of that time. |
| Formatting: titles, backgrounds (of pages too) and borders, text boxes, buttons and shapes, colours of series and points, cards, tables and matrices with column widths and conditional formatting, axes, legend, data labels, slicers | See [Formatting](#formatting). |
| Pictures the file holds (PNG, JPEG, GIF, WebP, SVG), up to 5 MB each | A picture on the web is not fetched; the report lists it. |
| Area charts, stacked and 100% stacked too | |

| Doesn't come across yet | What happens |
|---|---|
| Other M (databases, APIs, custom functions, steps charted doesn't know) | The table comes in with its columns but no data (from a `.pbix`, with the rows it holds), and the M is [kept for the export](#power-query-charted-cant-run). The report names the M function. |
| Tables with several partitions, or one that isn't M (an entity, a policy range, a query on a data source) | The same: no data here, and the partitions are kept for the export. |
| Visual types charted doesn't have (custom visuals, R and Python visuals, and others) | Left out; the report lists each one by page. |
| Other formatting: shadows, padding, analytics lines, a legend's title, settings for one series' labels, chart colours by rule, colours taken from a field, icons in cells | charted's own look; the report counts the settings by kind. |
| The new card and the button and list slicers | They come in as a multi-row card and a slicer (the button slicer as tiles); the report says how many. The card's reference labels come along when each value has as many. They go back as the older card and slicer, without the labels. |
| Power BI's maps: Azure, filled, shape and the older map | They come in as charted's map, with the location, coordinates, value and a filled map's two outer colours; the report says how many. Streets, a legend, heat maps, layers and a shape map's own shapes stay behind. They go back as an Azure map. |
| Fields a visual uses that aren't in the model, have no matching role in charted (tooltips), or are worked out by the visual itself (*Show value as*, visual calculations) | Left out of that visual; the report names them and says which it is. |
| Relative dates that leave today out or count from another day, and the choices of a slicer with several fields | The filter comes in without filtering; the report lists each one. |
| Bookmarks that show or hide visuals | The bookmark comes in without that part; the report lists them. |
| Binary columns inside a `.pbix` | The column is empty; the report names it. |
| Dynamic format strings | The measure keeps its static format. A calculation item's own format shows only when it is the one item picked. |
| Perspectives and translations | Left out. |
| DirectQuery, composite models and live connections | charted is import-only (DuckDB). The file has no rows of a DirectQuery table: it is empty here, which the report says first. Its partition is kept for the export; a report connected to a published dataset can't be imported. |

### Formatting

- **Colours** that point to the theme (with how much lighter or darker) become the colour
  they stood for, because charted's settings hold no theme references. Picking another
  theme later doesn't change them.
- **Text sizes** are points in Power BI and pixels in charted: 12 pt comes in as 16. Sizes
  in a theme file are points too.
- **Conditional formatting** of cells comes across as gradients, rules by number and data
  bars. A rule in percent is kept only for charted's own import of an export.
- **A text box** has the size, colour and font of most of its text, and what differs keeps
  its own, written in the text: `[by region]{color=#777777 size=16 font="Segoe UI"}` (sizes
  in pixels). Bold, italic and links stay where they were. A text box has one alignment, and
  underlines aren't read. A heading (`# …`) goes to Power BI as a larger bold line.
- **Open levels.** A matrix opens with the rows open that were open in Power BI, and with
  as many column levels. Charts, scatter charts too, show the levels that were shown. All
  of it goes back on export.
- **Pictures from a measure or a column** (data category *Image URL*) are drawn in tables,
  matrices and images when the value holds the picture (`data:image/…`). charted fetches none from
  the web: the address shows instead, and the report says so.
- **The order of a line or area chart** over numbers or dates is theirs, whatever the sort,
  unless its axis is set to *Categorical*, as in Power BI.
- **Fonts** this computer doesn't have are replaced by similar ones, so text can be wider
  than it was in Power BI. An imported text box that would overflow is drawn smaller, to
  60% at the least, and scrolls after that. The setting is *Shrink text that doesn't fit*;
  the text size itself doesn't change, and an export has the size Power BI gave.
- **Column widths** stay as set, but a column is drawn wider where a number or date in it
  wouldn't fit. Text is cut with an ellipsis.
- **Colours by a rule** on bars, columns and points aren't read. Those charts have the
  theme's colour, and the report counts the rule.
- **What isn't set** in the file looks as Power BI's defaults of that file's time do,
  worked out from its base theme: borders, axis titles and the background's colour.
- **The report counts only settings someone made**: not Power BI's defaults, nor settings of
  something that is switched off.

An export writes the same settings the way Power BI does, beside charted's annotation. If
a setting was changed in Power BI afterwards, the change wins when the report is
imported again; settings Power BI didn't touch come back from the annotation. The same goes
for filters, a visual's fields, sort, place, kind and choice, a page's name, size and
drill-through, interactions and bookmarks: where Power BI's part of the file no longer says
what charted wrote, it is what counts. Two things can't be told apart: a theme chosen in Power
BI for a report that had none of its own in charted, and changes to an export of version 1.7
or before.

The mapping follows the files Power BI writes, Microsoft's 59 sample reports and its schemas
([how each part is known](pbir-shapes.md)).
Four reports were compared with the Power BI Service on screen in December 2026: the look
comes close, with known differences ([KNOWN-LIMITS.md](KNOWN-LIMITS.md#how-it-looks)).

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
- **Automatic date tables** go back as they came, with a new template beside them and
  *Auto date/time* on. A project without any has it off, as before.
- **The report as PBIR:** written to Microsoft's published schemas, which the tests
  check.

### The export report

Before anything is written, the export dialog lists what Power BI will show differently or
not at all, by page and visual, with what to do about it. It also names what makes Power BI
refuse the whole model, such as a measure with the name of a column of its table, in
capitals or not. It names the tables with
made-up rows, since nothing in the exported files marks them. An export with nothing to say
shows nothing extra.

On the command line, `charted export pbip` prints the same list, and `--check` prints it
without writing files.

**Settings.** A test exports every visual with every setting the Format pane has. Of the 1606 settings on 31 types of visual, 1549 are carried, 2 are carried but for some of their values, and 55 are named in the export report.
Carried means written in Power BI's own terms, in words Microsoft's theme schema has;
charted's annotations don't count. It doesn't mean compared on screen: see
[how far the export has been checked](#how-far-the-export-has-been-checked).

Named, not carried:

| In charted | In Power BI |
|---|---|
| A card's value on the left, its label above the value, or a second measure as the change | The value in the middle, its label below it, and no change |
| A multi-row card's columns, display units, decimals, bar at the right, or values under each value | As many side by side as fit, in the measure's format, with the bar at the left |
| Small charts with an axis each | One shared axis |
| The size of a scatter chart's points, a gauge's text size | Power BI's own |
| A waterfall chart with gridlines on its category axis, or without its total | The other way round |
| Average, min and max lines with a series, or on stacked and combined charts; a trend line over text, or on lines over stacked columns | No line |
| Icons in cells, and colour rules in percent | Left out |
| Filters with *ends with*, *this* or *next* date periods, and Top N on a page or the report | The filter is there and filters nothing |
| A visual drilled into one value | That level for every value |
| Text that shrinks to fit, and pictures at their own size | Text at its size, and the picture fitted |
| Text higher than its box | A scroll bar beside it. The report counts lines, not where long ones wrap |
| Button icons for a page and for drill-through | A right arrow |
| Fonts Power BI doesn't come with | Another font, where they aren't installed |

**What nobody set.** charted's defaults differ from Power BI's: text sizes, gridlines, axis
titles. So an export says them on each visual made in charted, unless the report's theme
does. Colours stay with the theme, so another theme can still be picked in Power BI.
Units and decimals on automatic, and the rows of small charts, are chosen by the data here and
there, not always alike. An export looks at the data and says charted's choice where Power BI's
would be another; after a large change in the data, set them again
([when, and what it costs](pbir-shapes.md#seen-in-power-bi-desktop-26-and-27-december-2026)).
Columns that wouldn't fit in their table there are made a little narrower. charted's own
widths stay, and come back on import.
Visuals that came from Power BI go back with what they said and nothing else.

**The theme.** A report without a theme of its own follows charted's, and is exported in the
theme it is seen in. The command line can't know which that is: it uses Pine, and says so.
With a dark theme, Power BI's filter pane is dark too. Under it the export names one of Power
BI's base themes: its own for a report that came from Power BI, a plain one (`CY24SU10`) for one
made in charted.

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
brings everything back exactly. Power BI ignores those annotations: what only they hold is
what the [export report](#the-export-report) names. A filter on a visual's total (*Sum of
Amount is greater than 100*) is one there too; Power BI has none on a page or a report.

Optionally the export copies the data files and sets the folder Power BI reads them from,
for opening it on another machine.

### A template (`.pbit`)

*File → Export Power BI template (.pbit)…* (also in the *Export* menu and the command palette),
or `charted export pbit <project> <file>.pbit`, writes the report and its model as one file, to
hand to someone with Power BI Desktop. It opens such files with their sample rows: the six
samples were tried in December 2026. *Real source* hasn't been tried there.

Before anything is written, the dialog says what looks different in Power BI, whose rows the
file holds, what Power BI asks whoever opens it, and what else goes along.

- **Your rows stay out unless you say so.** A template is made to be handed to others, and
  everyone who gets the file can read every row in it. Rows that were made up to begin with
  (*Start from a schema*) go in as they are. For tables with real rows, typed-in ones too, and
  made-up ones with real rows merged or appended to them, the dialog names each with how many
  rows would fit, and offers:
  - **Made-up rows instead** (the default). charted makes them from the tables' names, types and
    relationships, and none of your rows are read for it. Values that a filter or a formula
    names, such as `"Bikes"`, are among them, and dates end in the year the report asks about, so
    most visuals draw. In seven of Microsoft's sample reports 84 of 95 did; those that ask
    for something charted can't foresee (a relative month, a value of a calculated column) are
    empty.
  - **No rows for these tables.** Their visuals are empty until the real source is read.
  - **The real rows.** This needs the choice, a tick that everyone who gets the file may read
    them, and its own button. It is asked again for every export and never remembered.
- **On the command line** the same choices are `--rows made-up` and `--rows none`. Without
  either, a project with real rows gives no file. `--include-real-rows` asks for the project's
  name at a terminal, so that a script or an agent can't say yes for you.
- **The agent can't make one.** It has no tool that writes a file for others, and tells you
  where the menu is.
- **What else is in the file**, whatever you choose: values picked in filters, slicers,
  bookmarks and colors; the folders outside the project, web addresses and servers that
  queries name; the text of measures and of Power Query. The dialog lists the first two.
- **Rows to draw from.** The file holds about 10,000 rows at most. Small tables and the date
  table are whole; larger ones are thinned, and a table that others look up keeps the rows
  they need.
- **Sample or real.** Power BI asks for *Data* on opening: *Sample data*, or *Real
  source*, which reads what the project's queries read. Tables from a schema, with made-up
  rows, read the table they stand for, under the schema and name it was pasted with, from a
  SQL Server whose *Server* and *Database* are asked for too. The steps of their queries
  follow. Files are read from a folder that is asked for (*SourceFolder*, which has to end in a
  `\`). Typed-in tables have only their rows: without those they are empty on the real source.
- **A card** under the first page says when the data is a sample, made up or left out.
- charted opens its own templates with their rows. Where the real ones are read isn't kept
  then: the project the template came from has that. Their rows count as real there, since
  nothing in a file proves that they are made up.

### How far the export has been checked

The model export is used by charted's own
conformance run: a test model is exported as a PBIP, published to the Power BI Service,
refreshed and queried there (see [the conformance notes](../conformance/README.md)).
The report export is checked against Microsoft's schemas, its formatting against
Microsoft's theme schema, and a whole export round-trips through charted. Filters, slicer
choices, bookmarks and analytics lines have the shapes found in Microsoft's sample files. Which
parts are known that well and which aren't is in [pbir-shapes.md](pbir-shapes.md).

**In Power BI Desktop**, in December 2026: one exported project, Harbor & Pine, was refreshed from
its CSV and Parquet files, and its headline numbers equal charted's ($13.7M in sales, 36.7K orders, a margin of 49.1% and $374.55 an order). Six templates opened
with their sample rows, and their pages come close to charted's;
[what differed](pbir-shapes.md#seen-in-power-bi-desktop-26-and-27-december-2026) is written down.
The real source of a template hasn't been tried.
The M charted writes for Excel, Folder and other file sources and for the two JSON column steps
is unchecked.

## DAX

charted evaluates DAX with its own engine, and checks it two ways. Every supported
function is tested case by case, and with thousands of random measures, against a
reference implementation. The fixed cases are also run in Power BI and compared with its own
answers, 3,550 of them from the Power BI Service and 650 newer ones from Power BI Desktop
(December 2026). 4,198 of 4,200 give the same answer. In the other two Power BI adds up more rows than
`TOPN` gives, in one shape of visual, and charted doesn't copy that. Another 170 newer queries wait
for Power BI's answers.

Power BI refuses many names for a variable: `VAR top`, `VAR key`, `VAR ytd`, or any with a
letter outside a to z. charted computes them, warns in the formula editor with a name Power BI
accepts (`_top`), and lists them in the export report, since the measure would show an error in
Power BI.

[dax-support.md](dax-support.md) lists the 226 functions that are evaluated and the few
that are recognised but not yet evaluated. Not every evaluated function was in the
queries compared with Power BI; [the website's list](../site/pages/dax.html) says which were. The commonest gaps today are UNION, window functions and dynamic format strings.
