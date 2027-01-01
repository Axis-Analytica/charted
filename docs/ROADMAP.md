# Roadmap after v1.0

**Status on 2026-12-21:** everything on this page from v1.1 to v1.5, M7 and M9 is built
and released (v1.7.0). The page is kept as the record of that scope. What is next is in
[LAUNCH-PLAN.md](LAUNCH-PLAN.md). [GAPS.md](GAPS.md) compares charted with Power BI
Desktop (DAX, formatting, visuals, data) and holds the backlog.

The releases below, in the order they were built. Each ended like the milestones did,
with a checkpoint (`bin/checkpoint`) and a demo script. The order comes from three places: what analysts
use most in Power BI Desktop, what real public Power BI projects needed when imported
(`bin/corpus`, `crates/core/tests/corpus.rs`), and the commonest complaints about
Power BI.

## What importing real projects showed

The corpus is seven public PBIP repositories. Every project imports, its pages and
visuals come across, and charted's export of it imports again. The import reports point
at what to build next:

- **DAX:**
  - The commonest missing functions were SUBSTITUTE, FORMAT, DATE, EOMONTH, DATEDIFF,
    DATESINPERIOD and DATESBETWEEN. They're now evaluated, with other text functions.
  - LOOKUPVALUE, CONCATENATEX, ADDCOLUMNS, CALCULATETABLE, TIME, and date sets
    iterated by AVERAGEX and similar came later (v1.1 and M11). What is still missing
    is in [dax-support.md](dax-support.md) and GAPS.md.
- **Power Query** (all three were then built in v1.1):
  - Queries that start from another query (`Source = #"RAW-Customer"`, Power BI's
    *Reference*).
  - Tables typed in with *Enter data* (`#table`, or compressed JSON).
  - Calendars built with `List.Dates` and `each` columns.
  - The others came in once files on the web were supported.
- **Model:** hierarchies, calculated tables, calculation groups, field parameters and
  row-level security roles appear in most projects. All were built in v1.1 and v1.4.
- **Visuals:** the new card and the button slicer map. Action buttons and KPIs were
  built in v1.2 and v1.3. Maps followed after v1.7 (see the changelog).

## v1.1: modelling and DAX (done)

- **DAX patterns:**
  - Running totals: `FILTER(ALLSELECTED(col), col <= MAX(col))` as a CALCULATE
    filter.
  - RANKX and TOPN.
  - Iterating date sets (`AVERAGEX(DATESINPERIOD(…), …)`), and DATESINPERIOD ends
    computed from other expressions (`EOMONTH(MAX(…), -1)`, `TODAY()`).
  - SQL and the reference interpreter disagree on the blank-member row for measures
    that are never blank (`UPPER(SELECTEDVALUE(…))`). Under a Both relationship, SQL is
    right.
  - LOOKUPVALUE, CONCATENATEX, ADDCOLUMNS, SUMMARIZECOLUMNS and CALCULATETABLE.
- **Query editor:**
  - Reference queries and *Enter data* tables, with the M to match.
  - A Calendar from `List.Dates`, recognised on import.
- **Field list:**
  - Sort by column chosen from the Fields pane.
  - Hierarchies: create, drill with them, import and export.
  - Display folders.
  - A measure's description and format string edited in the Fields pane.
- **Groups and bins.**
- **Calculated tables** (`SUMMARIZECOLUMNS`, `ADDCOLUMNS`, `CALENDAR`).

## v1.2: visuals (done)

- **New chart types:**
  - Line and clustered column combo.
  - Waterfall, treemap, gauge, KPI and funnel.
  - 100% stacked bar and column.
  - The multi-row / new card.
- **Filtering:** a Top N filter.
- **Conditional formatting:** background, font colour, data bars and icons, from
  rules or a field's value.
- **Report-page tooltips.**
- **Small multiples.**
- **Analytics lines:** constant, average and trend.

## v1.3: report building (done)

- **Formatting:**
  - A format painter that applies to several visuals at once.
  - Editing several selected visuals' shared options together.
- **Layout and pages:**
  - A selection pane (layers, visibility, tab order).
  - Copy and paste visuals between pages.
  - Sync slicers across pages.
  - Buttons and a page navigator.
- **Export to PDF.**

## v1.4: interop depth (done, except the Power BI Desktop check)

- **Model features:** field parameters, calculation groups, roles with *View as*, and
  what-if parameters.
- **Themes:** a theme editor with a live preview, plus all of a theme file's visual
  styles.
- **Round trips:** CSV culture (`"de-DE"`) is read on import. Excel and Folder queries
  have **not** been verified in Power BI Desktop; that check is still open.

## v1.5: aggregations in calculated columns (done)

Before v1.5 calculated columns were row expressions: arithmetic, scalar functions and
`RELATED`. Since v1.5 they aggregate, as in Power BI:

- **Aggregates over related rows:**
  - `CALCULATE ( SUM ( Sales[Amount] ) )` in a Customer column: context transition
    turns the row into a filter, so the column holds each customer's total sales.
  - `SUMX`, `COUNTROWS` and `RELATEDTABLE` over the rows related to this one.
- **Aggregates over the whole table:**
  - `SUM ( Sales[Amount] )` gives the grand total on every row.
  - `ALL`/`ALLEXCEPT` patterns, such as each row's share of its category.
- **Earlier-row patterns:** `EARLIER` and variables, for row ranks and running values
  within a table.
- **Measures in columns:** they evaluate per row with context transition.
- **How it's built:**
  - Computed once on load and refresh, as set-based DuckDB SQL (window functions and
    grouped joins), not row by row.
  - Checked against the reference interpreter like measures are.

## Better than Power BI

These are the things people complain about most in Power BI Desktop, and where charted
stands on each.

**Already in charted:**

- **Linux, Mac and offline.** Power BI Desktop is Windows-only; charted runs on Linux,
  and on macOS and Windows as an unsigned preview that is not in a release yet. It
  sends nothing anywhere.
- **Search.** The visual gallery, slicers, fields and the command palette are all
  searchable.
- **Slicer search that behaves.** It's on by default, *Select all* selects the
  results, and it searches past the values listed.
- **One undo history** for the model and the report, kept across saves. The query
  editor's draft has its own.
- **Fast loading.** DuckDB loads 5M CSV rows in about 0.5 s, and Close & Apply reloads
  only the queries that changed.
- **Awkward files just work.**
  - UTF-16 and Western European encodings, semicolons and decimal commas.
  - Ragged rows, title lines and late type changes.
  - Each file's settings are visible and editable.
- **Version-tolerant PBIP.** charted reads PBIR and the legacy report, and TMDL and
  model.bim, and writes conservative schemas.

**To do:**

- A search box in the format pane.
- A test proving that renames don't break visuals (fields are bound by id, not by
  name) for every kind of field.
- The field list keeps what you expanded across views.
- Smart guides that can be turned off, and a grid size setting.

## M9: a deeper agent

**Done (2026-10-31).** The agent can look at a page (`screenshot_page`, with data access),
follows the project's instructions (`agent.md`, edited in the pane or added to with
`remember`), applies report-wide formatting in one step (`format_visuals`), works on a
project with no window (`charted mcp --project DIR`), and is measured by evaluations
(`bin/eval`). See `docs/demos/m9.md`.

## M7: an agent that builds reports inside charted

**Done (2026-10-31).** Built as below, with these changes: the socket serves charted's
tools (not the raw request API), so what the agent may do and see is decided in the
app; one undo step per request (not per tool call); the scope grew to the model and to
Power Query (as drafts the user applies); big deletes ask first; the conversation is
kept per project. The tools, the pane and the tests are described in
`docs/demos/m7.md`; the code is `crates/agent` and `ui/src/agent`.

Microsoft's Copilot can draft a report page only with paid capacity and an admin
switched on, and its modelling MCP server can't touch report pages. charted can let
the agent already on the desktop build pages, live, in the open window:

> Build a page with sales by month as a line, sales by category as a donut and a
> region slicer.

**How it fits together:**

1. **A control socket in the running app.**
   - It lives at `$XDG_RUNTIME_DIR/charted/<pid>.sock`, readable only by the user.
   - It speaks the dev server's protocol (`{id, method, params}`, `rpc` and `data`)
     against the window's own project.
   - Every change goes through `Commit`. The UI updates as it happens, and *Undo*
     takes back any step ("Agent: add donut chart").
2. **`charted mcp`, an MCP server over stdio.** It attaches to the socket, or opens a
   project without a window when none is running. Its tools:
   - `describe_model`
   - `list_pages`, `get_page`, `add_page`
   - `add_visual`, `update_visual`, `remove_visual`, with fields named
     `'Table'[Column]` and positions laid out automatically
   - `add_measure`, checked with charted's DAX checker first
   - `query_visual`, which returns the visual's rows so the agent can check its own
     work
   - `set_theme` and `arrange_page`

   The `charted skill` instructions describe the tools.
3. **An Agent pane in the report view.**
   - It runs the user's default Omarchy agent (`omarchy-default-agent`: Claude Code,
     OpenCode, Codex and others) without a terminal, with charted's MCP server added.
   - It shows the agent's steps as they happen, with a Stop button.
   - Agents charted can't run that way open in a terminal through
     `omarchy agent prompt`.
4. **Privacy as the rest of charted.**
   - The first use says what the agent's provider will see. By default that's the
     model's names and types, and the numbers on the page the agent built.
   - Sending data values needs *Let the agent see data*.
   - Nothing runs until the user types a request.
5. **Tests:**
   - MCP tool tests on the sample.
   - An end-to-end test where a scripted stand-in for the agent builds a page through
     the socket.
   - A checkpoint with Claude Code itself.
