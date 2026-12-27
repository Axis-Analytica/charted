# The old plan (superseded)

**This plan is superseded by [LAUNCH-PLAN.md](LAUNCH-PLAN.md).** It was written on
2026-10-31 and 2026-11-01, and most of it has been built. It is kept for one reason:
the detailed specs for the work that is still open, which LAUNCH-PLAN.md refers to
(stage 15 for M11.7 to M11.10, stage 16 for M12).

Read [HANDOFF.md](HANDOFF.md) for the current state. The full text of the finished
stages is in git history (`git log -- docs/PLAN.md`).

## Finished: do not pick these up

| Stage | What it was | State |
|---|---|---|
| L | Launch readiness: release, issue templates, Discussions, docs/powerbi.md, contributor files | Done 2026-10-31 |
| M8 | Reshape the tool: layout profiles, docked and floating panes, split views, hideable commands | Done, released in v1.6.0 |
| M9 | A deeper agent: page screenshots, project instructions, report-wide formatting, `charted mcp --project`, evaluations | Done, released in v1.7.0 |
| v1.7.0 batch | Slicer names once, layer order, markdown, fonts, the demo recordings | Done, released in v1.7.0 |
| M10 | Mac and Windows | Done, merged to `main` on 2026-12-21, not released. Signing is in LAUNCH-PLAN.md stage 6 |
| M11.0 | DuckDB behaviour spike | Done (`crates/engine/tests/duckdb_behaviour.rs`) |
| M11.1 | Conformance harness against Power BI | Done (`conformance/`) |
| M11.2 | Fix what the harness finds | Done: 4,178 of the 4,180 queries with a recorded answer agree |
| M11.3 | A shared library-function table | Done (`crates/dax/src/library.rs`) |
| M11.4 | DateTime | Done |
| M11.5 | Statistical aggregates | Done |
| M11.6 | Function batches: math, text, date and time, information | Done, except CONVERT, CALENDARAUTO, HASONEFILTER and a holidays table for NETWORKDAYS |

Not finished from the finished stages' own lists: more headless agents in the pane
(M9), and running a terminal agent and the Codex checkpoint end to end.

## Still open

Everything below is **not built**. The specs are as written on 2026-11-01. File and
line references (`visual.rs:3664`) were correct then and have moved since: search for
the name instead. Releases are no longer tied to these milestones; LAUNCH-PLAN.md sets
the order.

How each stage is checked:

- `bin/test` green. DAX stages add golden and random cases, so the interpreter and the
  SQL agree. Formatting stages add Vitest for the mapping and codecs, end-to-end
  `getOption()` checks and PBIR round-trip tests.
- DAX stages end with a conformance run against Power BI (`conformance/README.md`),
  which needs the owner's Power BI sign-in.
- M12: each mapping batch exported and opened in Power BI Desktop, and a Power
  BI-formatted report imported. That needs the owner and a Windows machine.
- `bin/corpus` and the corpus test before and after. The count of unsupported items
  must fall.

### M11: the DAX real models use (remaining stages)

#### M11.7 Errors (M)

*Built (LAUNCH-PLAN.md stage 15), differently from the notes below: `TRY` around the
value instead of error flags, so errors inside an iterator's rows are not caught.*

- Errors stay **aborting by default**: a measure that errors fails the visual, as in
  Power BI. This keeps the existing `error()` path (LOOKUPVALUE, `visual.rs:3664`).
- A lazy `err_sql(&Bound) -> Option<String>` is called only under IFERROR and ISERROR:
  - Error sources: conversion (VALUE, DATEVALUE, text → number), FIND/SEARCH not
    found, ERROR(), LOOKUPVALUE multiples, GEOMEAN and .EXC domain errors.
  - Iterators use `bool_or` of the row flags; referenced measures expand theirs.
  - DuckDB `TRY()` is used only for conversions if the spike shows it handles them.
- Interp: `Value::Error(String)` propagates.
- Functions: IFERROR, ISERROR, ERROR.

#### M11.8 FORMAT, one engine (L)

*Built (LAUNCH-PLAN.md stage 15). The engine was written from Microsoft's FORMAT
documentation rather than ported from the TS one; SQL has one scalar per kind of value
instead of a single `dax_format`. The Power BI check is still due.*

- Port the full TS grammar (`ui/src/format/index.ts`: sections, scaling commas,
  quoted literals, time codes, named formats) to Rust, replacing
  `crates/dax/src/format.rs`.
- It's used by the interp, and by SQL as a `vscalar` UDF `dax_format(value, fmt,
  culture)` registered on every connection: app, CLI/headless, samplegen, tests.
- `ossie.rs` returns None for it. Non-literal format strings become possible. The
  locale (third) argument is supported.
- Shared test vectors `crates/dax/tests/format_vectors.json` are run by both cargo test
  and vitest (the TS display engine stays for now), and checked once in Power BI
  through the harness (FORMAT measures).

#### M11.9 Dynamic format strings (M; checked in Power BI)

- `Measure.format_string_expression` (`crates/model/src/types.rs:239`).
- The visual query adds a `fmt:<measure>` column only for measures that have one.
- `common.ts` `fmt` uses the per-row format.
- Charts use the total's (or first row's) format for an axis.
- The same path replaces the constant-only calc-item formats
  (`crates/core/src/calcgroups.rs:155`).
- Import and export `formatStringDefinition` (`tmdl/src/read.rs:423,780,1129`; write
  in `lib.rs`).
- Edited in the Fields pane next to the static format.
- Bridge types and the agent's tools (`add_measure`) learn about it.

#### M11.10 DATATABLE and CROSSJOIN (S)

- DATATABLE lowers to `TableExpr::List` with declared names and types; ROW does the
  same.
- CROSSJOIN as an iterated or calculated table.
- The corpus's DATATABLE uses must import.

**M11 checkpoint:**
- The corpus re-imported with no unsupported-DAX lines for these functions.
- The harness green apart from `known.json`.
- The agent writing a measure with PERCENTILEX.INC and IFERROR.

### M12: formatting depth

#### M12.1 One mapping, both directions (M; every row checked in Power BI)

- `crates/tmdl/src/formatting.json`: rows keyed by (Power BI visual type or `*`,
  object, property) ↔ charted (object, prop). Each row has a flag for `objects` vs
  `visualContainerObjects` and a codec name.
  - Codecs, written in both Rust and TS with shared vectors: `bool`, `int` (`1L`),
    `double` (`12D`), `text` (`'x'`), `color` (solid or `ThemeDataColor`), `enum`.
- **Rust** (`pbir.rs` export ~431, import ~894):
  - Writes the mapped properties natively.
  - On import, **loads the `chartedVisual` annotation first, then overlays the native
    properties**, so edits made in Power BI aren't lost (today `pbir.rs:900` returns
    the annotation as is).
  - Unmapped Power BI formatting is listed in the import report (today it's silent).
- **TS:** `themeStyles.ts` replaces COMMON/BY_TYPE with the same file, so themes,
  visuals and the agent agree.
- **Checks:**
  - The vendored schema checks structure only, so each mapping row is confirmed once by
    opening an export in Power BI Desktop (on Windows).
  - A round-trip test per row in `crates/tmdl/tests/pbir_report.rs`.

#### M12.2 Shared chart option helpers (M; no behaviour change)

- `axisOption`, `legendOption`, `labelOption` and `seriesStyle` in
  `ui/src/report/visuals/common.ts`.
- Adopted by `Cartesian.tsx` first, then Pie, Scatter, Waterfall, Funnel, Treemap and
  Gauge.
- Title and effects are done once in `VisualContainer.tsx`.
- The existing e2e (`v12.spec.ts` `getOption()` checks) must pass unchanged.

#### M12.3 Settings, object by object (L; each batch with its mapping rows, catalog regen and a Power BI round trip)

1. **Axes:**
   - Range min and max; log scale.
   - Display units and decimals, through a shared `withUnits` extension
     (`ui/src/format`).
   - Label size, colour and rotation.
   - Title text.
   - Gridline colour, width and style.
   - Continuous or categorical for dates.
2. **Data labels:** position, display units, decimals, colour, font, background.
3. **Legend:** all of Power BI's positions, title, font size, colour.
4. **Title:** bold, italic, underline, colour, background.
5. **Effects:** background colour and transparency; border colour, width and radius;
   padding.
6. **Lines:** width, dashed or dotted, markers.
7. **Area charts:** area, stacked area and 100% stacked area. These are a variant in
   `Cartesian.tsx` `variant()` :57, `lineSeries` :519 with `areaStyle`/`stack`, and the
   type lists in `VisualContainer.tsx:76`, `drill.ts:14`, `moreVisuals.ts`,
   `themeStyles.ts:12` and `visualq.rs:352`. The `areaChart` aliases in `pbir.rs:160`
   become real types.

The agent's `check_format` (`crates/agent/src/catalog.rs:158`) learns each new prop
type.

#### M12.4 Per-series and per-point colours (M–L; selector encoding checked in Power BI)

- **Storage:** generic scoped entries on `Visual`:
  `scoped: [{object, selector: {field: id, value?: typed}, props}]` (Rust
  `crates/model/src/report.rs`, through `Change::UpdateVisual`).
  - Keyed by measure or column id, so renames survive.
  - Values are matched by the query's text keys.
  - Colours may be `{theme: i, percent}` as well as hex, so they keep following the
    live theme.
- **Rendering:** `seriesStyle` uses the scoped entries before the palette.
- **Format pane:** a Colors section listing the current series, or the points of a
  single-series chart, each with the colour picker.
- **PBIR:** `dataPoint` with `{"metadata": queryRef}` for measures and
  `{"data":[{"scopeId":{"Comparison":…}}]}` for values (typed literals as
  `literal_for`), plus `showAllDataPoints`.
- **Agent:** `update_visual` accepts series colours ("make Consumer purple").

#### M12.5 Finishing pieces (S each)

- A free colour picker (hex input plus theme colours) for every `color` prop. Today
  it's swatches only (`VisualizationsPane.tsx:371`).
- Chart colour fx, by gradient or rules on a value or field:
  - reuses `conditional.ts` (`gradientColor`, `ruleFor`, `stats`) and the hidden-column
    path (`crates/core/src/visualq.rs:467`);
  - goes to PBIR with the `dataViewWildcard` selector.
- A search box in the Format pane.

**M12 checkpoint:**
- A heavily formatted report made in Power BI Desktop (by the owner, on Windows) imports into
  charted looking the same.
- Charted's export of it opens in Power BI looking the same.
- A screenshot pair for each.
