# What Power BI has that charted doesn't (2026-11-01)

*The DAX section and the milestone list were brought up to date on 2026-12-21, after M10
and most of M11 were merged. The formatting, visuals and data sections are as written
on 2026-11-01 and were not rechecked.*

A gap analysis against Power BI Desktop as of its August 2026 release, from three
sources: an audit of charted's code (report side, and data/model/DAX side), Microsoft
Learn's DAX reference and monthly release notes, and the DAX the public projects in
`bin/corpus` actually use. The Power BI service (publishing, sharing, scheduled refresh,
apps) is left out on purpose: it is a separate, later goal.

## The goal: real projects come across

Not parity. Microsoft ships every month and has hundreds of engineers; a function count
is a race charted can't win and doesn't need to. The goal is that **the reports people
really build come across and work**: a Power BI project imports, loads its data,
computes the same numbers and looks right. That is finite, measurable and worth doing.

- **The measure:** the share of real PBIP projects that import with their data, agree
  with Power BI's numbers (the conformance run below) and render without gaps. Grow the
  corpus beyond the five public demos (they use only CSV, Parquet, OData and web files;
  real organisations' projects mostly use databases) and ask users for theirs through
  the import issue template.
- **Where charted wins instead:** the agent, Mac and Linux, offline, open files, no
  Microsoft account. Keep investing there; that's why someone chooses charted.
- **Not planned** (unless users show they need it): financial and INFO functions, the
  statistical distributions, R/Python and custom visuals, DirectQuery and composite
  models, most of the advanced analytics pane (anomalies, symmetry shading), the Power
  BI service (a separate, later project). The rest of this file is a menu, not a
  commitment.

The milestones at the end turn this into work. M10 (Mac and Windows) and most of M11
are merged. [LAUNCH-PLAN.md](LAUNCH-PLAN.md) sets the order of what is left.

## DAX

### Coverage by category

Leaving out the financial (51) and INFO (71) functions, Power BI has about 341 DAX
functions. charted evaluates 215 and recognises 4 more (`docs/dax-support.md`, which is
generated and is the authority). The categories below are the ones that file uses; the
counts per Microsoft category were not redone.

| Category | Evaluated | Still missing (not even recognised, unless noted) |
|---|---|---|
| Aggregation | 28 | None of note. MEDIAN, PERCENTILE and PRODUCT and their X forms are counted here |
| Bitwise | 5 | None |
| Date and time | 22 | CALENDARAUTO. NETWORKDAYS takes no holidays table |
| Filter | 10 | ALLCROSSFILTERED, ALLNOBLANKROW, EARLIEST |
| Window | 0 | INDEX, OFFSET, WINDOW, RANK, ROWNUMBER, ORDERBY, PARTITIONBY, MATCHBY |
| Visual calculations | 0 | RUNNINGSUM, MOVINGAVERAGE, PREVIOUS, NEXT, FIRST, LAST, LOOKUP, LOOKUPWITHTOTALS, RANGE, COLLAPSE(ALL), EXPAND(ALL), ISATLEVEL |
| Information | 19 | ISERROR (recognised), CONTAINS, CONTAINSROW, HASONEFILTER, ISCROSSFILTERED, ISSUBTOTAL, USERNAME, USERPRINCIPALNAME, USERCULTURE, TABLEOF, NONVISUAL… |
| Logical | 8 | IFERROR (recognised), IF.EAGER |
| Math | 47 | CONVERT |
| Other | 1 | ERROR, EVALUATEANDLOG, TOCSV, TOJSON, EXTERNALMEASURE |
| Parent and child | 5 | None |
| Relationships | 3 | CROSSFILTER (recognised) |
| Statistical | 11 | RANK.EQ, NORM/T/CHISQ/BETA/POISSON/EXPON distributions, LINEST(X), SAMPLE, COMBIN, PERMUT, CONFIDENCE |
| Table | 9 | GENERATE (recognised), DATATABLE, ROW, UNION, INTERSECT, EXCEPT, CROSSJOIN, NATURALINNERJOIN, NATURALLEFTOUTERJOIN, GENERATEALL, GROUPBY, CURRENTGROUP, ADDMISSINGITEMS, ROLLUP…, FILTERS, DETAILROWS, SUBSTITUTEWITHINDEX |
| Text | 23 | None of note |
| Time intelligence | 21 | FIRSTNONBLANK and LASTNONBLANK (recognised), STARTOF/ENDOF Month/Quarter/Year/Week, OPENING/CLOSINGBALANCE…, the week family (DATESWTD, TOTALWTD, NEXTWEEK, PREVIOUSWEEK) |

By how much each function is used, coverage is far better than 215 of 341 suggests.
Of the ~44 functions practitioners use most, charted lacks only CALENDARAUTO and
USERPRINCIPALNAME (TREATAS works as a CALCULATE filter). The corpus's misses on
2026-11-01 were DATATABLE (10 uses), PERCENTILEX.INC (4), WEEKNUM (3), UNICODE (3),
HOUR (2), and UNION, TIME, RAND, ISEMPTY, IFERROR and CEILING once each. Of those, only
DATATABLE, UNION and IFERROR are still not evaluated. The corpus has not been rerun
since.

### Beyond single functions

- **FORMAT strings** (M11.8, built). FORMAT is the most used function in the corpus (242
  uses). Named formats, custom number formats (sections `#,0;(#,0);-`, `0.0,,"M"`),
  date and time codes and the locale argument work; a conformance run is still due.
- **Dynamic format strings** (GA October 2024; M11.9, open): imported measures keep
  their static format.
- **Error handling** (M11.7, built): IFERROR, ISERROR and ERROR. A measure that errors
  fails its visual, as in Power BI. In SQL an error inside an iterator under IFERROR is
  not caught (KNOWN-LIMITS.md).
- **Many-to-many relationships** are stored but don't filter (`compiler/src/graph.rs`).
- **Time intelligence edges:** the year-end argument of PREVIOUSYEAR (DATESYTD and
  TOTALYTD take one), FIRSTNONBLANK/LASTNONBLANK. DateTime values and date arithmetic
  came with M11.4.
- **Window functions** (GA 2023): OFFSET, INDEX, WINDOW, RANK, ROWNUMBER. They map well
  onto DuckDB window functions.
- **Visual calculations** (GA May 2026): calculations on a visual's own grid
  (RUNNINGSUM, MOVINGAVERAGE, PREVIOUS…), with their own editor.
- **DAX user-defined functions** (GA June 2026): `FUNCTION Name = (p : Scalar) => …`,
  stored in `functions.tmdl`. Projects using them will start to fail to import.
- **Calendar-based time intelligence** (preview): named calendars, fiscal and 4-4-5
  weeks. Wait for GA.
- **DAX query view:** EVALUATE / DEFINE queries with a result grid. It's useful to power
  users, and to the agent for checking its work.
- **USERNAME / USERPRINCIPALNAME:** needed for dynamic row-level security (*View as* a
  user).

### Checked against Power BI itself

Done in M11. Every golden measure in every golden shape is written as the DAX query a
Power BI visual sends, run through the Power BI Service, and compared with charted's
answer (`conformance/`, see its README). 3,547 of 3,550 queries agree. The three that
differ are CONCATENATEX tie orders, listed in `conformance/known.json`. The reference
interpreter still checks the random tests, and it is corrected whenever Power BI
disagrees with it. The run is repeated whenever a function family is added; it needs a
Power BI Pro sign-in.

## Report formatting (thin today)

A column chart's Format pane has about 15 settings in charted and well over 100 in
Power BI. `ui/src/report/registry.ts` has, for every chart:

- **Title:** show, text, size, font, alignment.
  - Missing: bold, italic and underline; colour; background; subtitle; divider;
    spacing.
- **Legend:** show, and three positions.
  - Missing: eight positions, title, font, colour and size.
- **Axes:** show, title, gridlines.
  - Missing: range min/max, log scale, display units, decimal places, label font,
    colour and rotation, continuous or categorical type, invert, concatenate labels,
    and gridline colour, width and style.
- **Data labels:** show and size.
  - Missing: position, display units, decimals, colour, font, background, series name
    and detail, and per-series settings.
- **Colours:** one default fill.
  - Missing: colour per series and per data point; conditional colour (fx) by rules,
    gradient or field value; spacing, border and transparency.
- **Effects:** background and border on/off.
  - Missing: background colour and transparency; border colour, radius and width;
    shadow; padding.
- **Missing everywhere:** tooltip styling, visual header icons, alt text on data
  visuals, the zoom slider, responsive layout, and conditional formatting on titles.

Each setting is mostly a `PropDef` plus the chart reading it, and should come across in
PBIR import and export at the same time (Power BI files with these settings lose them on
import today).

## Visuals and interactions

- **Missing visuals:**
  - Area and stacked area. Import turns them into line charts.
  - Ribbon chart.
  - Maps. Offline, a filled or shape map from bundled GeoJSON is possible; tile maps
    need the network.
  - Decomposition tree.
  - Key influencers.
  - Smart narrative (the agent can write it).
  - Scatter play axis.
  - R and Python visuals; custom visuals.
- **Matrix:**
  - Tabular and outline layouts.
  - Drill on rows.
  - Saved expand/collapse state.
  - Intermediate column subtotals.
  - Custom totals (GA May 2026).
  - Column resize.
  - Web URL and image cells.
- **Slicers:**
  - Hierarchy slicer.
  - Tile and button slicers with images.
  - List slicer.
  - Date-picker slicer (GA August 2026).
  - Input (text) slicer (GA February 2026).
  - Hiding values with no data across tables.
- **Analytics pane:**
  - Median and percentile lines.
  - Forecast.
  - Error bars.
  - Anomalies.
  - Symmetry shading.
  - X-axis constant lines.
  - Lines on scatter and on 100% charts.
- **Filters pane:**
  - Relative date and relative time filters in the pane itself.
  - Locking and hiding filters.
  - Formatting the pane.
- **Bookmarks:**
  - Visibility, spotlight and the current page (they keep only data state now).
  - A bookmark navigator.
- **Other:**
  - Grouping visuals.
  - Spotlight.
  - See records.
  - Report-page tooltips on scatter, treemap and the other chart types.
  - Cross-report drill-through.
  - Mobile layout.
- **Export:** PowerPoint and Excel (CSV and PDF exist).

## Data and model

- **Connectors.** Have: CSV, Excel, Parquet, JSON, folders of CSV, SQLite, PostgreSQL
  (never tested against a real server), web files. An imported project whose M uses
  another source comes in with its columns but no data, so connectors are the first
  thing between a real project and "it works". By what organisations use and what it
  costs:
  - **SQL Server / Azure SQL** (by far the commonest Power BI source). No official
    DuckDB extension: a Rust TDS driver (`tiberius`) into DuckDB. SQL logins first;
    Windows and Entra ID sign-in later. Difficulty 6.
  - **PostgreSQL (verified) and MySQL / MariaDB** through DuckDB's own extensions. 3.
  - **Cloud files and lake formats** DuckDB reads natively: S3, Azure Blob/ADLS, GCS,
    Delta and Iceberg tables. 3.
  - **ODBC**, which covers many databases in one go (Oracle, Snowflake, Databricks,
    Redshift through their ODBC drivers). 4.
  - **Snowflake, BigQuery, Databricks** natively (ADBC drivers or their REST APIs). 5
    each; after ODBC, only where ODBC isn't good enough.
  - **SharePoint / OneDrive Excel and CSV** (very common in Power BI projects): needs a
    Microsoft sign-in (OAuth) from a desktop app. 7.
  - **OData and REST APIs** (OData appears in the corpus). 4.
  - Excel from the web, and folders of Excel or Parquet files. 2.
  - With each: the M recognised on import (`Sql.Database`, `MySQL.Database`,
    `Odbc.Query`, `SharePoint.Files`…), written on export, credentials in the keyring,
    and the agent able to use it.
- **Power Query:**
  - M parameters.
  - Query groups.
  - Custom functions.
  - An editable Advanced Editor (M is read-only).
  - Error cells, with keep and remove errors (type errors become nulls now).
  - Fill up.
  - Transpose.
  - Keep bottom and remove alternate rows.
  - Date and time transforms.
  - Column from examples (the agent could do it).
  - Fuzzy merge.
  - Locale for types.
- **Model:**
  - Auto date/time.
  - Object-level security.
  - Perspectives.
  - Translations.
  - Assume referential integrity.
  - A TMDL view (a text editor over the model's TMDL, with apply).
  - Several diagram layouts.
- **Out of scope** (service, or a different engine): incremental refresh, aggregations,
  DirectQuery and composite models, Direct Lake, scheduled refresh, translytical task
  flows.

## Milestones (after M10)

**M11 is mostly done and M12 is not started; the specs for what is left of both are in
docs/PLAN.md. M13 onwards is the backlog, in priority order. docs/LAUNCH-PLAN.md decides
what happens before the public launch.**

Each is measured by what real projects need, and checked against Power BI where it can
be. Difficulty out of 10 in brackets.

1. **M11: DAX that real models use (4).** Done: the cheap families (math, text, date
   and time, the IS-type tests), the statistics people use (MEDIAN(X), PERCENTILE(X),
   STDEV(X), VAR(X), PRODUCT(X), the "A" aggregations), and the conformance run against
   Power BI. IFERROR / ISERROR / ERROR and the full FORMAT string language are built
   and wait for a conformance run. Still open: DATATABLE and ROW, CROSSJOIN and dynamic
   format strings.
2. **M12: formatting depth (4).** Not started. The Format pane settings above for every chart,
   per-series and per-point colours, conditional colour (fx), area and stacked area,
   all through PBIR both ways.
3. **M13: data sources (5).** SQL Server, PostgreSQL verified, MySQL, cloud files and
   Delta/Iceberg, ODBC, OData, Excel and Parquet folders and Excel from the web; then
   SharePoint/OneDrive and native Snowflake/BigQuery/Databricks as users ask. Plus the
   Power Query pieces real projects lean on: M parameters (server and database names
   live there), query groups, error cells.
4. **M14: DAX semantics (8).** TREATAS beyond a CALCULATE filter, CROSSFILTER,
   many-to-many filtering, HASONEFILTER, ISCROSSFILTERED, CONTAINS(ROW), UNION /
   INTERSECT / EXCEPT, FIRSTNONBLANK / LASTNONBLANK, the rest of time intelligence
   (STARTOF / ENDOF, balances), window functions, USERPRINCIPALNAME. The conformance
   run it depended on exists now. (TREATAS as a CALCULATE filter, ISEMPTY and DateTime
   came with M11.)
5. **M15: report depth (6), in two or three releases.** Matrix layouts and drill,
   hierarchy and other slicers, median/percentile/forecast lines, relative date
   filters in the pane, lock and hide filters, full bookmarks, grouping, a filled map
   from bundled shapes, PowerPoint and Excel export.
6. **M16: modern DAX (7).** DAX user-defined functions (before projects depend on
   them), a DAX query view, a TMDL view, then visual calculations.

Then the Power BI service equivalent, as its own project.
