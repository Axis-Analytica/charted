# Handoff: v1.0 candidate pushed; next session starts v1.1–v1.5

Read this first when picking up development. Last updated 2026-10-26 (end of the
pre-release session). Then read docs/ROADMAP.md, which holds the scope of every
release below.

## Where things stand

*Updated 2026-10-31 (feedback session).* **v1.7.0 is released** (M9 + the feedback batch: slicer/card names once, agent layer order, markdown, fonts, demo GIF): https://github.com/Axis-Analytica/charted/releases/tag/v1.7.0. **M10 (Mac and Windows) is code-complete on the `m10` branch (draft PR #1, 2026-11-01):** CI runs the Rust tests and all 50 end-to-end tests on Linux, macOS 15 and Windows (macOS/Windows e2e retry a failing test once; Linux is strict); the release workflow builds a universal (Apple silicon + Intel) ad-hoc-signed `.dmg` and an `.msi` with DuckDB inside (`src-tauri/lib/`, copied by CI; macOS finds it via an rpath to Contents/Frameworks), also on PRs touching packaging or the agent. Platform code: `charted_core::os` (home/state dirs, PATHEXT lookup, pid checks, dunce paths, npm shim → `node script` on Windows), `steps::is_absolute_path` (C:\ paths), keyrings per OS, Terminal.app/console for agents, macOS login-shell PATH (interactive, plus usual install dirs), Finder "open with" (RunEvent::Opened → `open-file`), native title bars, system theme/language off Linux (`followsSystem()`), ⌘ labels, PDF via the system print dialog off Linux. `bin/wasm.mjs` is the portable wasm build (`pnpm build:any`); e2e start the core through `ui/e2e/server.mjs`. **Waiting on:** the user's checkpoint (Mac: agent found? Windows VM: sample, PBIP import, agent, PDF), then merging and v1.8.0 (go-ahead). Signing/notarisation is the user's decision. **After M10: M11 (the DAX real models use, with a conformance harness against real Power BI) and M12 (formatting depth, both ways through PBIR), planned in docs/PLAN.md**; the backlog and the "real projects come across" goal are in docs/GAPS.md. The AUR key still isn't on the user's AUR account (`ssh -i ~/.ssh/aur aur@aur.archlinux.org help` says permission denied), so `bin/aur-publish` waits.

- **Code:** v1.0 (M0–M6 and the pre-release batch) was pushed at `332c6bb`. Since then
  `main` has about 55 local commits, **not pushed**, carrying most of v1.1–v1.5. The
  plan is `~/.claude/plans/sparkling-scribbling-canyon.md` (Tracks A–E).
  - **v1.4.0 is released** (2026-10-30; the first public release, tag `v1.4.0`,
    https://github.com/Axis-Analytica/charted/releases/tag/v1.4.0), with x86_64 and
    aarch64 tarballs; install with `pkgbuild/PKGBUILD-bin` (see README). The user
    skipped the VM checks for it. Not done: AUR (no AUR key on this machine) and the
    omarchy-pkgs PR; each needs the user's go-ahead, as does pushing. CI is green.
  - `bin/test` is green on `main` with everything merged (2026-10-30).
- **Done:**
  - Track A (DAX), steps 0–11: RowSet, ALLSELECTED, running totals, iterated date
    sets, RANKX, TOPN, CONCATENATEX, CALCULATETABLE, RELATEDTABLE, LOOKUPVALUE,
    ADDCOLUMNS/SELECTCOLUMNS/SUMMARIZE/SUMMARIZECOLUMNS, CALENDAR/GENERATESERIES,
    WEEKDAY, MOD, table variables, the calculated-item dependency graph
    (`crates/core/src/calcgraph.rs`), and calculated tables. Calculated tables work in
    the model, Ossie, TMDL/model.bim and the UI (*New table* in the Fields pane opens
    the formula bar). v1.5 aggregating calculated columns are also done.
  - Track B (v1.2 visuals) and Track C (v1.3 report building).
  - Track D: hierarchies, groups and bins, display folders, Power Query references
    and *Enter data*.
  - Track E (v1.4): roles with DAX row filters, *Manage roles*, *View as* (every
    report query carries the role filters), the theme editor, what-if parameters and
    field parameters (*New parameter…* in the Fields pane;
    `crates/core/src/fieldparams.rs` expands a visual's roles to the fields picked, and
    the snapshot's `expandedRoles` carries them to the UI), and calculation groups
    (*New calculation group…*; `Table.calculationGroup` beside a derived calculated
    table of Name/Ordinal rows; `crates/core/src/calcgroups.rs` rewrites a visual's
    measures to `SWITCH ( SELECTEDVALUE ( group[Name] ), item, … )` when the group is on
    an axis or one item is filtered; `charted_dax::calcitem` substitutes
    SELECTEDMEASURE and its kin). DAX table constructors `{ ( … ) }` and NAMEOF came
    with them. Demo script: `docs/demos/v1.4.md`.
- **Open, in order:**
  1. Release checks: the corpus rerun (baseline Contoso 7/7, sales-sample 32/33,
     AurumJet 65/96; `bin/corpus && bin/heavy cargo test -p charted-core --test corpus
     -- --ignored --nocapture`), checkpoints and demo notes per release, the 3000-case DAX
     golden run (`CHARTED_DAX_CASES=3000 bin/heavy cargo test -p charted-core --test
     dax_golden random`), and the Excel/Folder M check in the user's Windows VM. Every
     DAX feature gets golden cases; regenerate `docs/dax-support.md` with
     `CHARTED_UPDATE_DOCS=1 bin/heavy cargo test -p charted-dax`.
  2. M7 is done and released in v1.5.0 (see below). Next: docs/PLAN.md (launch readiness, then M8 and on). Later: the
     Power BI Desktop check in the VM (`~/Work/charted-checkpoints/pbi-roundtrip/`),
     AUR and omarchy-pkgs on the go-ahead.
- **Step 12 (v1.5 speed) measured, rewrites not needed yet:** `calcbench` on the 10M
  sample puts a 20,000-row EARLIER rank at 564 ms (budget: 10,000 rows in 2 s); see
  docs/perf.md. Window-function rewrites for inequalities are the follow-up if tables of
  100,000+ rows need ranks.
- **Worktrees:** `.claude/worktrees/agent-*` (a035c, a0df, a8147) are all merged into
  `main`. They can be removed (`git worktree remove`); each holds its own `target/`.
- **e2e specs share one sample project.** A spec that changes it must undo the change,
  or later specs must avoid what it touches: v11pq renames North America to Americas
  in Store, so v14roles filters Asia Pacific.

## M7: the in-app agent (done 2026-10-31, released in v1.5.0)

- **Code:** `crates/agent` (`charted-agent`):
  - `names.rs`: `'Table'[Column]` / `[Measure]` / `SUM(…)` parsing, resolution and
    nearest-name suggestions.
  - `layout.rs`: first-free-spot placement and whole-page arrangements.
  - `catalog.json`: the visual types, generated from the UI registry by
    `ui/src/report/catalog.test.ts`. After registry changes, regenerate it with
    `CHARTED_UPDATE_CATALOG=1 bin/heavy pnpm -C ui exec vitest run catalog`.
  - `builders.rs`: ports of the parameter dialogs' tables.
  - `tools/`: about 30 tools.
  - `host.rs`: the control socket, runner, consent and drafts.
  - `stream.rs`: Claude and Codex output parsing.
  - `transcript.rs`: chat history, kept in `<project>/.cache/agent/chat.json`.
  - `prompt.md`: the system prompt.
  - `charted mcp` (`crates/cli/src/mcp.rs`) is a stateless stdio proxy to the socket.
  - The UI side is `ui/src/agent/` and `ui/src/state/agent.ts`.
- **Undo:** `History::commit_grouped` merges an agent request's commits while they are
  the latest entry. `Request::UndoGroup` undoes them, and `ProjectSnapshot.undoGroup`
  names the group only while it is undoable as one. `AppState.revision` lets the UI keep
  the newer of a reply and a pushed state (`state-changed` / `{event:"state"}`).
- **Runner:**
  - Claude runs as `claude -p --output-format stream-json --verbose --mcp-config …
    --strict-mcp-config --tools "" --allowedTools mcp__charted__* --permission-mode
    dontAsk --setting-sources project --max-turns 40`, with `--resume` for follow-ups.
  - Codex runs as `codex exec --json -s read-only` with its shell, browser, apps and
    plugin features disabled and the MCP server given through `-c`. Codex isn't signed
    in on this machine, so only its parser is tested.
  - Inherited `CLAUDE_CODE_*` variables are removed before either starts.
  - A turn stops if the agent offers any tool of its own.
- **Tests:**
  - `cargo test -p charted-agent`: names, layout, catalog and builders, plus the tools on
    the sample.
  - `crates/cli/tests/agent.rs`: the stand-in agent `ui/e2e/fake-agent.mjs` runs end to
    end through the socket.
  - `ui/e2e/m7agent.spec.ts`: the pane, with the stand-in. Playwright sets
    `CHARTED_AGENT_CMD`; with it set, only the stand-in is offered.
  - The Claude Code checkpoint is `bin/heavy cargo test -p charted-cli --test agent --
    --ignored --nocapture`. On 2026-10-31 it built the roadmap page in 17 s for $0.07
    with sonnet, and the follow-up worked.
- **Next:**
  - Terminal mode starts the agent picked in the pane itself (`terminal_command` in
    `host.rs`), not `omarchy-agent-prompt` (which always starts Omarchy's default agent
    with its permission-skipping flags). Offered: OpenCode, Cursor CLI, GitHub Copilot,
    Gemini CLI. None has been run end to end yet; Copilot's `--additional-mcp-config`
    flag is checked against its `--help`.
  - Run the Codex checkpoint once it is signed in.
  - Possibly: agent-made screenshots of a page (vision) for layout checks.
  - Possibly: a `charted mcp --project DIR` mode for agents run outside the app.

## M8: reshape the tool (done 2026-10-31)

- **Layout in the core.** `crates/core/src/workspace.rs` keeps the user's layout
  profiles in `<state dir>/workspace.json`. `AppState.workspace` carries them to the UI,
  `layoutUndo`/`layoutRedo` report whether layout undo or redo is possible, and they are
  changed through the `SetLayout`, `UndoLayout`, `RedoLayout` and
  `Switch/Add/Rename/Delete/ResetProfile` requests.
- **Persistence is per server.** The layout persists across reloads and tests, so specs
  that open panes close them in `afterEach` (m6, v13, m7agent). m8layout resets the
  Standard profile after each test.
- **UI.**
  - Pane places come from the layout (`app/layout.ts`), not `useReport`.
  - `report/PaneHost.tsx` docks or floats each pane.
  - The second report view is `ReportSlot` 1 (`report/slot.ts`). It keeps its own page
    (`useReport.page2`). `useReport.slot` is the report view last used (pointer or
    keyboard focus in its canvas): the panes, shortcuts, drill through, bookmarks, page
    buttons, Back and the agent's follow act on it, through `showPage`/`shownPage`
    (`state/report.ts`). The panes live in the first report view, or the second when
    the first is another view.
  - Everything hideable is listed in `app/commands.ts` (report toolbar, File menu, the
    Data, Model and Transform data toolbars). Toolbar buttons are wrapped in
    `[data-command]` (`app/Hideable.tsx` outside the report), which is what hides them
    and counts their clicks (localStorage); menu entries take `command`.
  - The UI sends that list (`SetCommands`) before each agent request.
  - Profiles export to and import from `.charted-workspace` files (`Export/ImportProfile`).
  - Pane places are the reading start ("left") and end ("right"); in right-to-left
    languages the menu labels say where the pane will actually show.
- **Disk.** `target/` grows past 60 GB, and `/mnt/mac` (the Mac's disk) ran out once,
  which broke linking. `bin/clean` drops the incremental caches and agent worktrees'
  `target/` (about 10–20 GB) and lists the worktrees that could go.

## M9: a deeper agent (done 2026-10-31, not released)

- **Seeing the page.** `screenshot_page` (data tool: needs *Let the agent see data*).
  The host emits `AgentEvent::Snapshot {id, page}` and blocks up to 30 s;
  `ui/src/agent/PageSnapshot.tsx` (mounted in ProjectView) draws the page off screen at
  its own size (≤1280 px wide), waits for every visual (`useAllLoaded`), captures it with
  `html-to-image`, and answers `AgentRequest::Snapshot`. The image goes back as MCP image
  content (`Outcome.image`). Checked in Chromium (e2e); **not yet seen in the WebKitGTK
  desktop app**: try it there.
- **Project instructions.** `agent.md` in the project folder (`settings::instructions`),
  appended to every request; the pane's notebook button edits it
  (`SetInstructions`); the `remember` tool adds a line after asking.
- **Formatting standards.** `format_visuals`: format merged into many visuals at once
  (objects a type lacks are skipped and reported), `title_case` recases titles (keeping
  acronyms). One step.
- **`charted mcp --project DIR`** (`crates/cli/src/mcp.rs`): the tools with no window.
  Holds the project lock, saves after each change, refuses deletes needing an OK unless
  `--allow-deletes`, data tools only with `--data`, no screenshots or query drafts.
  `charted-agent` is now a normal dependency of the CLI.
- **Evaluations.** `bin/eval` runs `crates/cli/tests/eval.rs` (ignored): five requests
  on the sample, scored by checks on the model; `CHARTED_EVAL`, `CHARTED_EVAL_MODEL`,
  `CHARTED_EVAL_AGENT`; results append to `target/evals.jsonl`. First run (sonnet):
  5/5, 7–12 s and about $0.04 each.
- **Not done:** more headless agents in the pane (OpenCode isn't installed here).

## v1.7.0 feedback batch (done 2026-10-31)

From the user's first real use of the agent (docs/PLAN.md "v1.7.0: feedback batch").

- **Slicer names once.** A slicer's name is its header (`objects.header.text`, plus
  `fontSize`/`fontFamily`); the agent's `set_title` writes there for slicers and leaves
  the container title off. A slicer with its container title on drops the repeated
  header text (`Slicer.tsx`). Header round-trips with PBIR (`visual.objects.header`).
  `arrange_page` makes list slicers dropdowns (the slicer band is 72 px) and puts them
  on top; an open dropdown lies over everything (`report.css`).
- **Layer order for the agent.** `update_visual layer: front|back|forward|backward`;
  `describe_report` prints each visual's layer.
- **Markdown.** `ui/src/kit/Markdown.tsx`: a small parser that builds React nodes (no
  HTML), used for the agent's replies and text boxes (`text.content` is markdown; the
  Format pane's field is a textarea). Links show their address but don't open (charted
  opens no pages but its own GitHub). PBIR: markdown ⇄ text runs with `textStyle`
  (bold, italic, line-through, url), headings export as bold runs.
- **Fonts.** 15 bundled OFL fonts (`ui/src/design/fonts.ts`, fontsource packages) and
  Power BI names with bundled stand-ins (`fontNames.ts`, `fontStack`). The user's fonts:
  `crates/core/src/fonts.rs`, a library in `<state>/fonts` (`AddFont`, `RemoveFont`,
  `ReadFont`, `AppState.fonts`), copied into `<project>/fonts/` on save when the report
  uses them; the UI registers them as `@font-face` data URLs (so agent screenshots carry
  them). `fontFamily` on title, slicer header, text box and card callout; theme text
  classes (title, label, callout); charts use the theme's label font. The agent:
  `set_theme fonts:{title,label,callout}` (alone, on a desktop-following report, makes a
  `followDesktop` theme that keeps the desktop colours), and `list_visual_types` lists
  fonts, the user's included.
- **Demo.** `bin/demo` records `ui/demo/agent.demo.ts` (real Claude Code, throwaway
  state) and writes `docs/media/agent-build.{gif,mp4}` (an in-depth customer page) and `agent-restyle.{gif,mp4}` ("make it purple"); `CHARTED_DEMO_FAKE=1` tries
  it with the stand-in for free; `bin/demo --encode-only` re-encodes. The demo writes
  `clips.json` (stretches, speeds, zooms, captions) and `bin/demo-cut.mjs` turns it into the
  ffmpeg edit: zoom in on the request as it's typed, pull out as the agent works, captions
  in Poppins.
- **Fixed on the way:** after "Agree and send" the request stayed in the box.

## Decisions already made (do not re-litigate)

- Name `charted`, Apache-2.0, repo `github.com/Axis-Analytica/charted` (public, `main`).
- Tauri 2 + Rust core + React 19 UI rendered by WebKitGTK. DuckDB 2.0 embedded.
- Semantic model on disk is Apache Ossie YAML (`model.ossie.yaml`, spec `0.2.0.dev0`,
  schema vendored at `crates/ossie/schema/` with the upstream commit in `UPSTREAM`).
  Power BI properties go in `POWER_BI` `_v:2` blobs exactly as the official converter
  (`apache/ossie-converters/microsoft`) writes them; measures are root-level metrics
  with the home table in the blob (the converter ignores dataset-scoped metrics).
  charted-only data goes in a `CHARTED` vendor blob; unknown content is preserved in
  each model object's `extras`.
- Report pages follow the Omarchy theme live by default.
- Network: only opt-in, consented DuckDB extension downloads (Postgres/SQLite, M5).
  No telemetry ever.
- Distribution: omarchy-pkgs + AUR (`charted`, `charted-bin`) + GitHub release tarballs.
- Push only when the user asks. Commit messages: short, imperative, with the
  `Co-Authored-By` / `Claude-Session` trailer lines.

## What exists (M0)

```
crates/model      types, typed Change + exact inverse, History (undo/redo, saved marker)  [wasm-clean]
crates/ossie      Ossie document types, model<->Ossie mapping, POWER_BI/CHARTED stash, schema validation [wasm-clean]
crates/compiler   steps.rs: Query{source, steps} -> one SELECT with CTEs; quote.rs     [wasm-clean]
crates/engine     DuckDB Database wrapper, Arrow IPC encoding, json/csv output, sql quoting
crates/samplegen  deterministic "Harbor & Pine" star schema (ChaCha8 seed 42), CC0
crates/core       project folder format, Session (history, recovery, lock), App + Request API,
                  env/ (Omarchy theme, Hyprland rounding/animations, language, live watcher), check, sample
crates/cli        clap CLI (check/query/sample/skill/serve) + `charted-headless` bin; devserver.rs (WebSocket)
src-tauri         the `charted` binary: commands rpc/data/env/pick/initial_path/quit, portal file picker
                  (ashpd), env-changed events, close guard, `open --screenshot`
ui/               Vite + React: bridge/ (Transport: Tauri | WebSocket), design/ (tokens from Omarchy),
                  i18n/, kit/, app/ (App, shortcuts registry, overlays, kit gallery), views/ (Welcome,
                  ProjectView, TablesPanel, TablePreview, StatusBar), format/ (format strings), spike/
i18n/             da.json, ar.json (English-keyed); tools/i18n-strings.mjs extracts/checks strings
bin/              env, setup, dev, test, checkpoint, wasm (M3)
docs/             perf.md (WebKitGTK spike numbers), demos/m0.md, demos/m1.md, this file
.github/workflows/ci.yml   x86_64 + arm64 Rust, UI + Playwright e2e
```

M1 added:

```
crates/core/src/dataview.rs   ViewSpec {table, sort, filters} -> View: rows (Arrow), count,
                              distinct values, column stats, find; type-change and sort-by
                              checks against the data (Session::commit runs them)
crates/core/tests/dataview.rs integration tests on the demo sample
crates/engine/examples/sqltime.rs   `sqltime DB "SQL"…` timing tool (release build;
                              LD_LIBRARY_PATH=target/duckdb-download/<arch>/v2.0.0)
ui/src/state/dataview.ts      view state per table (sort, filters, widths, selection);
                              reset when the project path changes
ui/src/views/data/            DataView (orchestrator, copy, shortcuts), DataGrid (Glide,
                              custom header drawing, Lucide header sprites), blocks.ts
                              (block LRU), FilterMenu, ColumnProperties, StatsDrawer,
                              FindBar, data.css
ui/src/format/                hardened engine + format.test.ts (Vitest, `pnpm test`)
ui/src/app/FrameMeter.tsx     FrameHud (Ctrl+Alt+P): fps, p50/p95, first-rows time
ui/e2e/m1.spec.ts
```

**Paging (deviation from the plan, better):** no OFFSET and no keyset paging. An
unsorted, unfiltered table is read by rowid range (rowids of a materialised table are
dense; checked once per table). Any sort or filter materialises the row order once as
an "index" table of source rowids in an attached in-memory database `charted_view`
(LRU of 8); a page is the index's rowid range joined back to the source. Measured on
9.8M rows (aarch64 VM): index build 60–360 ms, any page ~10 ms at any offset; in the
UI first rows paint in ~100 ms unsorted, ~170 ms after a one-key sort, 60 fps scroll.
`DataRequest` jobs are resolved under the `App` lock and run without it
(`App::data_job` → `DataJob::run`), so pages load in parallel. Non-`Rows` data requests
reply with JSON bytes (`dataJson` in the UI).

M2 added:

```
crates/model/src/report.rs    Report > Page > Visual (roles of Projections by model id,
                              filters, sort, format objects), ReportFilter/FilterKind;
                              report Changes (Add/Remove/Set/MovePage, Add/Remove/Update
                              Visual, SetReportFilters). The report lives in Model.report
                              (one undo history); the Ossie mapping ignores it.
crates/dax                    lexer, error-tolerant Pratt parser, binder (names → ids,
                              supported-function checks with plain-English diagnostics)
crates/compiler/src/graph.rs  active many-to-one reachability, ambiguity detection
crates/compiler/src/visual.rs VisualQuery → SQL (see the module doc: one CTE per
                              aggregated table, null-safe key joins, DAX blank rules,
                              Top N via subquery, sort-by columns as hidden keys)
crates/compiler/src/ossie.rs  OSSIE_SQL_2026 generation (written on save)
crates/core/src/visualq.rs    Schema (physical types), report visual → query (roles →
                              groups/values, report+page+visual filters, default sort and
                              limits by type), field values, DAX checks, titles
crates/core/src/reportfile.rs report/report.json, pages/<id>/page.json, visuals/<id>.json
crates/core/examples/visualbench.rs   visual query timings on a project
crates/core/examples/calcbench.rs     calculated columns that read other rows (EARLIER ranks)
crates/cli                    `charted query --visual <title|id>` (+ tests/query_visual.rs)
ui/src/report/                ReportView (toolbar, page tabs, shortcuts), Canvas
                              (Moveable + Selecto), VisualContainer, registry.ts
                              (capabilities: roles, format objects, sizes), data.ts
                              (per-visual query cache), visuals/ (Card, Cartesian via
                              ECharts, TableVisual), FieldsPane, VisualizationsPane (wells,
                              generated format pane, page settings), FiltersPane,
                              FormulaBar (+ quick measures), report.css
ui/src/state/report.ts        view state (page, selection, panes, formula bar, pointer)
                              and helpers that build Changes; `edit()` in state/app.ts
```

Measured (aarch64 VM, release): visual queries p95 17–43 ms on the 10M sample (a
distinct count by Product: 386 ms), at most 43 ms on 1M. Budgets: 800 / 200 ms.

M3 added:

```
crates/dax/src/bind.rs        full binder: Bound (scalar), TableExpr, FilterArg, VAR/RETURN,
                              SWITCH, IN, info functions, row contexts; bind_in for
                              calculated columns (row context on their table)
crates/dax/src/catalog.rs     signatures + descriptions of 129 functions (42 evaluated);
                              generates docs/dax-support.md (a test keeps it current)
crates/dax/src/ide.rs         completion, signature help, hover, formatter (keeps comments)
crates/wasm                   wasm-bindgen wrapper (UTF-16 offsets, JSON results); built by
                              bin/wasm into ui/src/dax/pkg (gitignored). 170 KB gz
crates/compiler/src/visual.rs filter context per aggregate (keys, filters, USERELATIONSHIP),
                              one CTE per context; frames for context transition; VALUES
                              sets; blank member; key domains for auto-exist; Both hops
                              counted once per base row; calculated_column() SQL
crates/compiler/src/interp.rs reference interpreter (test oracle)
crates/compiler/src/graph.rs  Both-direction hops (flagged `expands`), ambiguities()
crates/tmdl                   PBIP/TMDL writer: tables, measures, calculated columns,
                              relationships, M partitions from steps, SourceFolder parameter
crates/core/src/interop.rs    export PBIP / Ossie, import Ossie, model diff
crates/core/src/relcheck.rs   key counts + suggested cardinality for a relationship
crates/core/src/session.rs    commit: prepare (infer calculated column types), check_model
                              (no new ambiguous paths; calculated columns compile);
                              refresh_calculated() materialises `__calc_<id>` columns
                              (ALTER + UPDATE … FROM by rowid) on open/commit/undo/redo
crates/core/tests/dax_golden.rs  71 measures × 7 shapes golden snapshot, random
                              differential tests (CHARTED_DAX_CASES, CHARTED_DAX_SEED),
                              Both-direction differential test
ui/src/model/                 ModelView (pan/zoom canvas, cards, SVG relationships,
                              drag-to-relate, card drag → SetDiagram), layout.ts (elkjs
                              in its own worker, star arrangement), RelationshipDialog
ui/src/dax/                   DaxEditor (Monaco), monaco.ts (language, providers, theme
                              from tokens), service.ts + dax.worker.ts (WASM client)
ui/src/views/data/ColumnFormulaBar.tsx   calculated columns in the Data view
ui/src/app/FileMenu.tsx       File menu: export PBIP / Ossie, import Ossie with diff preview
ui/src/kit/Menu.tsx           menu button (react-aria)
```

M4 added:

```
crates/model/src/report.rs    Page.interactions (source → target: filter/highlight/none,
                              only where it differs from the default), Page::interaction,
                              Visual.selection (a slicer's choice, a FilterKind),
                              FilterKind::RelativeDate, Report.theme (Power BI theme JSON,
                              kept whole), Change::SetTheme
crates/compiler/src/visual.rs VisualQuery.keys (each group's value as text, `k0…`, as
                              filters compare it), relative_range() for relative dates
crates/core/src/visualq.rs    report_visual_sql(): slicer filters from the page (through its
                              interactions), `key:role:i` columns, highlight (`hl:role:i`:
                              the same query with the selection's filters, LEFT JOINed on
                              the groups, in one statement), matrix (one compiled query per
                              row × column level, UNION ALL with `level:rows`,
                              `level:columns`, `order`), slicer values or min/max,
                              `captions` names (CSV, CLI)
crates/core/src/reporttheme.rs  Power BI theme file checks
crates/core/src/api.rs        ReportVisual {highlight, tag}: a newer request with the same
                              tag interrupts the running one (DataJob::Tagged, `Running`;
                              the UI ignores code "cancelled"); ReadImage; ImportTheme,
                              ExportVisualCsv (written to `.part`, then renamed)
crates/core/tests/interactivity.rs  slicers + interactions, highlight, matrix subtotals,
                              relative dates, cancellation, themes, CSV
crates/cli/src/devserver.rs   data requests run on threads (like Tauri) and desktop theme
                              changes are pushed as `env` events (polled every 400 ms)
ui/src/state/selection.ts     the data selection (page, source visual, fields, tuples of
                              keys), Ctrl-click union, interaction defaults (mirror the
                              core), selection → filters or highlight per target
ui/src/report/visuals/        Cartesian (clustered/stacked column and bar, line; highlight
                              drawn as solid part + faded rest in one stack), Pie (pie and
                              donut), Scatter, Matrix (+ useExpansion view state), Slicer
                              (list, dropdown, between, relative date), Decor (text box,
                              image, shape), interact.ts
ui/src/report/themes.ts       built-in themes, Power BI theme JSON → page tokens
ui/src/report/VisualContainer.tsx  interaction picker (edit interactions), focus mode,
                              Show as a table (DataTable), Export data, matrix menu
ui/src/report/ReportView.tsx  Edit interactions toggle, Themes menu, FocusView
ui/e2e/m4.spec.ts
```

M5 added:

```
crates/compiler/src/steps.rs  Query {source, steps, step_names, no_load}; Source: Csv, Parquet,
                              Json, Excel {sheet}, Folder {pattern}, Sqlite, Postgres; 25 Steps,
                              each with SQL (one CTE per step) and M (m_steps / to_m, also
                              used by the PBIP export); Ctx {project_dir, queries, sheets};
                              merges/appends inline other queries (cycles are errors)
crates/compiler/src/mformula.rs  custom column formulas: an M subset parsed to SQL and M
crates/core/src/sources.rs    Excel → cached CSV (calamine; dates by hand), extension
                              consent (state_dir/extensions.json; code "consent"), Postgres
                              ATTACH with a secret from the keyring (code "password"),
                              source stamps (cache/sources.json) and status
crates/core/src/queryedit.rs  preview (Arrow), info (columns, SQL, M), profile (quality,
                              distribution, type-change errors), analyses (first row, split
                              parts, distinct values, detect types)
crates/core/src/session.rs    open_with (consent), prepared(), apply_queries (staging tables,
                              swap, model_sync, History::forget), refresh, source_status
crates/samplegen              data/stores_raw.csv (messy) and data/targets.xlsx (sheets per year)
crates/core/tests/queries.rs  every step, the cleaning flow, Excel, merge, apply, refresh
ui/src/query/                 QueryEditor (ribbon menus, queries, SQL/M strip, preview, steps),
                              transforms.ts (every transform: fields + build; also step names),
                              StepDialog, PreviewTable (profiles), NewSource (Get Data, Excel
                              navigator, consent and password dialogs), SourceBanner (polls
                              SourceStatus every 3 s: Refresh / Locate…), state.ts (draft +
                              its own undo), data.ts
ui/e2e/m5.spec.ts             (fails on React render loops)
```

JSON columns (branch `json-columns`, after M11): `Step::ExpandJsonColumns {column, fields,
keep}` and `Step::ExpandJsonRows {column}` expand JSON held as text (DuckDB's JSON
functions, built in; fields are read by JSON Pointer, so any key works; text that isn't
JSON gives blanks, never an error). JSON stays text between steps, so each step's M
(`steps::json_step_m`, a nested `let`) parses, expands and writes nested values back as
text; `mquery.rs` reads that shape back by regenerating it, and Power BI's own
`Json.Document` + `Table.ExpandRecordColumn` / `Table.ExpandListColumn`.
`Analysis::Structure {column, format, all}` → `StructureInfo` (shape, counts, the objects'
fields with a kind, sample and share) is what the *Parse JSON* dialog shows
(`ui/src/query/json.ts`, the `structure` field kind in StepDialog); `format` is there for
a second format. *Extract to a new table* copies the source and the steps up to the
selected one into a new query (a reference can't see a column the first query then
removes). Tests: `crates/core/tests/jsoncolumns.rs`, `ui/src/query/json.test.ts`,
`ui/e2e/jsoncolumns.spec.ts` (it runs before m0, so it makes its own project and closes
and forgets it afterwards). Demo: docs/demos/json-columns.md.

New requests: `ApplyQueries`, `Refresh`, `AllowExtension`, `SetPassword`; data requests
`QueryPreview`, `QueryInfo`, `QueryProfile`, `QueryAnalyze`, `ExcelSheets`,
`SourceStatus`. `ApiError` gained `detail` (the extension or connection a fix needs).
The snapshot's `queries[].definition` is the full query. View "query" (Ctrl+4).

Measured (aarch64 VM, release, 10M rows): matrix Category/Subcategory × Year with all
subtotals 131 ms p50; a highlighted column chart 30 ms; a cross-filtered line 12 ms; a
Region slicer 94 ms (`cargo run --release -p charted-core --example visualbench`).

Report gains `diagram` (model view card positions; saved in report/report.json, kept by
an Ossie import). New Changes: `SetDiagram`, `ColumnProperty::Expression`. New
requests: `ExportPbip`, `ExportOssie`, `ImportOssie`; data requests `OssieDiff`,
`CheckRelationship`. CLI: `export pbip|ossie`, `import [--dry-run]`.

Request flow: UI → `transport.rpc(Request)` → `App::handle` → returns full `AppState`
(Rust is the source of truth; the UI replaces its mirror). Data (Arrow IPC bytes) goes
through `transport.data(DataRequest)` separately. TypeScript types in
`ui/src/bridge/generated/` are written by ts-rs when `cargo test` runs; commit them.

M6 added:

```
crates/dax/src/bind.rs        TableExpr::Dates {table, column, op: DateOp} (Shift, Parallel, Previous,
                              Next, ToDate with a fiscal year end); TOTALxTD bind to CALCULATE;
                              FIRSTDATE/LASTDATE as MIN/MAX; YEAR/MONTH/DAY/QUARTER scalars
crates/compiler/src/visual.rs date_set: a value-set CTE of dates per outer key (joined to the
                              column's own dates); on a date table (marked, or joined on the
                              column) CALCULATE clears the table's other filters and keys
crates/compiler/src/interp.rs the same in the reference interpreter (mod cal: civil-day maths)
crates/model/src/report.rs    Visual.drill: Vec<DrillStep> (Into{keys}|Next|Expand), drill_role(),
                              Visual::drill_levels(); PageSettings.drillthrough + keep_all_filters;
                              Report.bookmarks: Vec<Bookmark{page, filters, visuals: VisualState}>;
                              Change::SetBookmarks
crates/core/src/visualq.rs    drilled hierarchies show levels start..=depth, filtered to members
crates/core/src/session.rs    create_date_table (Source::Calendar query, marked, sorted, related)
crates/tmdl/src/read.rs       TMDL tree parser + model.bim (TMSL) → Model, queries, Skipped list
crates/tmdl/src/mquery.rs     M recogniser: Csv/Excel/Parquet/Json + PromoteHeaders, TransformColumnTypes,
                              Remove/Select/RenameColumns, Skip, FirstN, Distinct; else reported
crates/tmdl/src/pbir.rs       PBIR export (schemas vendored in crates/tmdl/schema/pbir, validated in
                              tests) and import of PBIR and legacy report.json; chartedVisual /
                              chartedPage / chartedReport annotations make charted's exports exact
crates/core/src/pbimport.rs   import(): locate .pbip/.bim, read, rebase SourceFolder paths, find data
                              files next to the project, load, empty tables for the rest, DAX check
crates/core/src/bundle.rs     .chartedz zip (no .cache); OpenProject unpacks bundles, imports .pbip
crates/core/src/crash.rs      panic hook → crash-<t>.log; AppState.crash; prefilled issue URL
crates/core/tests/fixtures/Contoso   a Power BI Desktop-style PBIP with things charted skips
ui/src/state/drill.ts, drillthrough.ts; ui/src/report/BookmarksPane.tsx, VisualBoundary.tsx
ui/src/model/DateTableDialog.tsx; ui/src/app/ImportReport.tsx, CrashNotice.tsx, regions.ts (F6)
ui/src/dax/LazyDaxEditor.tsx  Monaco and the Data/Model/Query views load lazily (473 KB initial JS)
bin/build, bin/install, bin/release; pkgbuild/{PKGBUILD,PKGBUILD-bin,local/PKGBUILD,charted.desktop,
charted.xml,icons}; .github/workflows/release.yml (tag v* → draft release with tarballs)
```

## Commands

```sh
. bin/env                 # puts mise tools and ~/.cargo/bin on PATH (needed in every shell)
bin/test                  # fmt, clippy -D warnings, tests, wasm32 check, i18n, tsc, e2e
bin/dev                   # vite + debug app
bin/checkpoint m1         # screenshots to ~/Work/charted-checkpoints/m1 + live demo
CHARTED_CHECKPOINT_NO_OPEN=1 bin/checkpoint m1   # non-interactive (for the agent)
bin/wasm                  # builds the DAX language service into ui/src/dax/pkg (skips if current)
target/debug/charted open <project> --screenshot out.png   # WebKitGTK snapshot; delay via CHARTED_SCREENSHOT_DELAY_MS,
                          # CHARTED_SCREENSHOT_SCRIPT runs JS first (then CHARTED_SCREENSHOT_AFTER_MS)
target/debug/charted-headless export pbip|ossie <project> <out>; import <project> <file> [--dry-run]
CHARTED_DAX_CASES=3000 cargo test -p charted-core --test dax_golden random   # longer differential run
CHARTED_UPDATE_DOCS=1 cargo test -p charted-dax   # regenerate docs/dax-support.md
INSTA_UPDATE=always cargo test -p charted-core --test dax_golden   # then review the .snap diff
target/debug/charted-headless serve --port 7420 --state-dir <dir>   # dev WebSocket server
```

UI in a browser against the real core: start the dev server, start Vite, open
`http://localhost:1420/?ws=ws://127.0.0.1:7420&open=<url-encoded project path>`.
Playwright (`ui/playwright.config.ts`) does this automatically on ports 7421/1421 with
a throwaway `XDG_DOCUMENTS_DIR`; use `CHROMIUM_PATH=/usr/bin/chromium` locally.

## Gotchas learned the hard way

- **Adding a plain DAX function (M11.3):** functions of their arguments alone (no
  filter context, no tables) go in the `library!` table in `crates/dax/src/library.rs`:
  name, argument kinds (`Num`, `NumOrBlank`, `Int`, `Text`, `TextOrBlank`) and
  return type. Check each new function's blank, rounding and error behaviour against
  the Power BI Service first (below): the kinds follow what it answered. The build
  then fails until there's an arm in `lib_template` (`crates/compiler/src/visual.rs`),
  `lib_fn` (`interp.rs`) and `lib` (`ossie.rs`; return None when there's no portable
  SQL). Both sides read arguments by kind before the arm sees them (`lib_arg` and
  `lib_args`), so blanks are handled the same way in each.
  - `lib_template` may use an argument several times. `lib_sql` then computes it once
    through `list_transform([struct_pack(a0 := …)], lambda _l: …)[1]`.
  - Its placeholders are `\u{2}libN\u{2}`, because `\u{1}N\u{1}` already stands for
    measure CTE values.
  - Remove the name from `KNOWN` in `bind.rs`. The catalog test fails on duplicates.
  - Add a golden measure, regenerate the conformance files, and run
    `CHARTED_UPDATE_DOCS=1 bin/heavy cargo test -p charted-dax`.
- **Dates and date/times (M11.4).** The SQL compiler types expressions (`ValueType::Date`
  is DATE, `DateTime` TIMESTAMP); the reference interpreter has no types, so dates are
  ISO text there (`2024-01-02`, `2024-01-02 03:04:05.5`, as DuckDB writes them) and
  `Interp::dated` decides from the expression whether `+`/`-` is date arithmetic (a
  blank date plus 3 is 1900-01-02 in Power BI, so it can't be decided from the values).
  Keep `dated` in step with the SQL typing when adding date functions. Both engines add
  in whole microseconds since 1899-12-30 (`micros_sql`, `cal::micros`), so results
  don't drift by a microsecond. Tests fix NOW and TODAY with
  `charted_compiler::clock::fix` (the golden fixture does).
  - The Service allows 8 refreshes a day per dataset. If `service.py` hits 429 on
    refresh, delete `charted-conformance` in My workspace and run it again: a new
    dataset has a fresh allowance.
- **The Power BI conformance harness (M11.1)** is in `conformance/` (see its README) and
  `crates/core/tests/conformance.rs`. The golden fixture, measures and shapes moved to
  `crates/core/tests/golden/mod.rs`, which both test files share. After changing a golden
  measure or the fixture, run
  `CHARTED_UPDATE_CONFORMANCE=1 bin/heavy cargo test -p charted-core --test conformance`.
  Otherwise `conformance_files_are_current` fails.
- **Recording Power BI's answers through the Service (M11.2, 2026-11-02).** `bin/pbi login`
  (device code; the user's Pro account), then `python3 conformance/service.py`: it
  publishes `golden/` to My workspace as `charted-conformance` through the Fabric items
  API, refreshes it and runs every query through `executeQueries` (120 a minute, about 17
  minutes). Background shells here lose the network after a minute, so run it in the
  foreground in chunks: `timeout 570 python3 conformance/service.py --no-publish`
  resumes from `expected.json.progress`. For one-off questions, POST any DAX to
  `datasets/<id>/executeQueries` the same way (`EVALUATE { UPPER ( BLANK () ) }`); pace
  them (0.5 s) or 429s look like errors.
  - First run: 1703 of 2010 agreed. After the fixes below: 1931 of 2020, and the other 89
    are in `known.json` with their causes (expanded-table context transition, LOOKUPVALUE
    ignoring filters, CONCATENATEX storage order, integer arithmetic, ALLSELECTED on a
    single column, time intelligence on the fixture's month-end Date table).
  - What Power BI does, and charted now does too: result rows are every combination of
    the grouped columns' values (existing ones within a table, crossed between tables),
    minus rows where every value is blank, so `IF ( [Qty] > 10, "High", "Low" )` shows
    "Low" for months with no sales; text functions give blank for blank text; MOD by
    zero, `LEFT ( x, -1 )`, `MID ( x, 0, … )`, `DATE ( y, m, 0 )` and years past 9999
    are errors; whole-number arguments round (`RIGHT ( "abc", 1.9 )` is "bc"); two-value
    MAX/MIN return the blank when it wins (`MAX ( BLANK (), -1 )`); numbers become text
    with 15 significant digits (`charted_dax::format::general_number`, E-notation past
    15 digits either side of the point); measures that error fail in both the golden tests
    and Power BI.
  - Power BI refuses an unquoted table named like one of its reserved functions
    (`Date[Date]`) and a variable with such a name (`VAR all`). The parser refuses those
    variables (`RESERVED_VARS`, 94 names probed from the Service), and the PBIP export
    quotes those table names (`charted_dax::lexer::quote_tables`). The export also marks
    a date table's date column `isKey`, without which Power BI ignores the marking.
  - Second round (1957 of 2020, 63 known): LOOKUPVALUE ignores every filter (its own
    table's, related tables', a CALCULATE around it) and searches only real rows with
    strict equality: blank matches a blank cell, not "" or 0, and never the blank row.
    Context transition filters the row's expanded table: a Targets row also filters
    Date and Store to the related rows, replacing their filters (an unmatched key gives
    the blank row). VALUES ( table ), ALL ( table ) and ALLSELECTED ( table ) include
    the blank row; the table itself and DISTINCT ( table ) don't.
  - Not worth matching: CONCATENATEX with no order follows VertiPaq's storage order
    (categories in first-seen order with blank last, colours with blank first, numbers
    sorted, table rows regrouped by colour); Int64 arithmetic only shows when an integer
    of 10^15 or more becomes text.
  - x/0 in Power BI: `1/0` is Infinity, `-1/0` -Infinity, `0/0` and `0/BLANK()` NaN,
    `BLANK()/0` blank (DIVIDE still gives blank). As text: "inf", "-inf", "-nan(ind)".
    Comparisons with NaN are false, SUMX propagates it, ROUND and INT of Infinity error.
    Charted now matches (`/` in `visual.rs` and `interp.rs`; DIVIDE unchanged). The UI
    formatter shows ∞ and NaN.
  - Statistical aggregates in Power BI (M11.5): MEDIAN(X) and PERCENTILE(X) keep blank
    values in the sorted list, first: landing exactly on one gives blank, between a
    blank and a value the blank is 0 (the 75th percentile of [blank, blank, 3] is 1.5,
    the median blank). STDEV(X), VAR(X), GEOMEAN(X), PRODUCT(X) and AVERAGEA ignore
    blanks. STDEV.S and VAR.S of a single value are NaN, of none blank.
  - Math functions in Power BI (M11.6): a blank first argument is 0, and a result of 0
    is then blank (`ArgKind::NumBlank`), so SQRT ( BLANK () ) is blank but
    EXP ( BLANK () ) is 1; LN of a blank is -Infinity where LN ( 0 ) is an error. GCD and
    LCM round their arguments. MIN/MAX(X) of numbers with a NaN are NaN, of NaNs alone
    blank. The SQL and interpreter math use the same formulas (hyperbolics through
    `exp`, ratios snapped to 9 decimals before CEILING/ROUNDUP…) so they agree exactly.
  - Time intelligence, checked on a marked daily calendar too (a probe model
    `charted-probe` in My workspace): DATEADD and SAMEPERIODLASTYEAR move the visible
    range, not each date: the first date by n units (day clamped), the last too, or to
    the target month's last day when the range ends on a month end and has more than
    one date (one date never extends: SPLY of 28 Feb 2025 is 28 Feb 2024 only). A
    selection with gaps (March across two years) errors in Power BI; charted gives no
    dates, because the SQL set is computed even in SWITCH branches that aren't taken.
    A DATESINPERIOD anchor before the column's first date starts at that date. A row of
    a marked date table in an iterator (MAXX ( DATESYTD … )) replaces every filter on
    the table, like a CALCULATE filter on its date column.

- **DuckDB 2.0 behaviour the DAX work relies on (M11.0 spike, 2026-11-02).** These are
  asserted in `crates/engine/tests/duckdb_behaviour.rs`.
  - `TRY(CAST('a' AS INT))` and bad dates give NULL. `TRY(error('x'))` is refused at
    bind time ("TRY can not be used in combination with a volatile function"), so
    IFERROR can't wrap ERROR() or LOOKUPVALUE's `error()` in TRY. Those need their own
    error flags (M11.7).
  - `ieee_floating_point_ops` is on by default, so `1/0` gives `inf`, `-1.0/0` gives
    `-inf`, and `0.0/0`, `sqrt(-1)` and `ln(-1)` give `nan`. Integer `//` by zero
    errors. Charted's `/` currently wraps the divisor in `nullif(…, 0)` (blank); the
    harness decides whether that changes (M11.2).
  - `now()`, `current_timestamp` and `current_date` work with extension autoload off.
  - The workspace `duckdb` dependency has `vscalar` and `vscalar-arrow` features. An
    arrow UDF registered on the `Db`'s main connection is seen by every `try_clone()`
    of it, but not by another database. So register once in `Db::open`.
  - `quantile_cont` doesn't accept a list; use `list_aggregate(l, 'quantile_cont', k)`.

- **Run builds and tests through `bin/heavy`.** On this 8 GB machine systemd-oomd kills the
  largest app.slice scope once RAM and swap both pass 90%. A cargo or Playwright run
  started from a terminal lives in that terminal's scope, so oomd killed the whole terminal
  (every Claude session in it) four times on 2026-10-27/29. `bin/heavy CMD` runs CMD in its
  own scope (MemoryHigh 3G, MemoryMax 4G, swap 2G; `CHARTED_HEAVY_HIGH/MAX/SWAP`), queued
  behind a machine-wide lock. bin/test, build, checkpoint, screenshots and wasm wrap
  themselves; a full `bin/test` peaks at about 3.1 GB plus 0.8 GB swap (7.5 min). Agents in
  worktrees use `/mnt/mac/charted/bin/heavy`. A local Claude hook blocks unwrapped runs.

- **`~/Work` is `/mnt/mac`, a host shared folder with no inotify events.** Vite needs
  `CHARTED_POLL=1` there (bin/dev and bin/checkpoint set it automatically). Any future
  file watching of project files (M5 source refresh, external-edit reload) needs a
  `notify::PollWatcher` fallback on such filesystems.
- **Never `pkill -f`/`pgrep -f` with a pattern that appears in your own command line**;
  it kills the running shell (exit 144). Use pid files, `pgrep -x <name>`, or
  `fuser -k <port>/tcp`.
- **DuckDB is linked as the official prebuilt library** (`charted-engine` feature
  `duckdb-download`, the default). The bundled C++ build takes hours on this 7 GB
  aarch64 machine and its plain `bundled` feature omits Parquet/JSON. Binaries find
  `libduckdb.so` via rpaths in `.cargo/config.toml` (`$ORIGIN/../duckdb-download/...`
  for dev, `$ORIGIN/../lib/charted` for the package). Packaging must install
  `libduckdb.so` to `/usr/lib/charted/`.
- `rand` 0.10: methods live on `RngExt` (import `rand::RngExt`).
- ts-rs: annotate `u64` fields `#[ts(type = "number")]` or they become `bigint`; enums
  with struct variants need `rename_all_fields = "camelCase"`.
- Monaco imports use the export map: `monaco-editor/editor/editor.api`,
  `monaco-editor/editor/editor.worker?worker`. **The bare API has no editor features**:
  import `monaco-editor/features/<name>/register` for each (see ui/src/dax/monaco.ts),
  and the suggest widget needs `monaco-editor/editor/contrib/suggest/browser/suggestController`
  too (no feature module imports it). Create editors with `editContext: false`:
  WebKitGTK has no EditContext, and Chromium's EditContext input breaks Playwright `fill`.
- Glide Data Grid 6.0.3 declares React ≤18 as a peer; it works with React 19 (verified).
- notify watcher: watch stable parent dirs once; only re-arm the replaced theme dir.
  Re-watching the same path races with inotify's IN_IGNORED and drops later events.
  Ignore `Access` events or your own reads cause an event loop.
- Layout: use flex columns (not grid row templates) for containers with optional
  children (banners), or rows shift and the main area collapses.
- **The CLI binary is `target/debug/charted-headless`**; `target/debug/charted` is the
  GUI app (stale unless `cargo build -p charted`). Playwright starts charted-headless.
- **There is no formatter for the UI.** Its code is hand-wrapped at about 200 columns;
  don't run prettier on it (its defaults rewrap whole files). Rust uses `cargo fmt`.
- **Hyprland 0.56 has a Lua config:** `hyprctl dispatch` takes Lua (`hl.dispatch(...)`),
  so old-style dispatch strings fail. README screenshots are therefore taken in
  Chromium at 1600×1000 (`bin/screenshots`), not by resizing the real window.
- **CSV detection** (`sources::detect_csv`, stored in `Ctx::sheets` under `csv_key`):
  - UTF-16 is found by its BOM, Western European by invalid UTF-8.
  - The decimal comma is detected only in semicolon files with no decimal points.
  - Ragged bodies get `null_padding` and `parallel = false`. Padding every file breaks
    DuckDB's title-row skipping, and it can't combine with quoted line breaks when
    parallel.
  - Whole-file typing (`sample_size = -1`) is only a retry after a conversion error,
    because it is 20× slower on large files.
- DuckDB rounds `'2.5'::BIGINT` to 3: type detection checks a value is integral
  before calling it whole.
- **Web files** (`https://` paths) need DuckDB's httpfs extension, behind the same
  consent as sqlite/postgres. Import doesn't load them; the first Refresh asks.
- Arrow JS decodes DECIMAL poorly; `Session::preview` casts DECIMAL/HUGEINT to DOUBLE
  for display only. Do the same for any display query.
- WebKit's first load can race Vite's dependency optimisation; screenshots need a
  warm Vite (curl `/src/main.tsx` first) and a delay of 5–7 s.

- **React StrictMode double-mounts in dev**: effects run cleanup then run again with the
  same memoised objects. Anything closed in a cleanup must be reopenable (BlockCache.open).
- Glide's offscreen accessibility table is not rendered here, so e2e tests cannot read
  grid cells from the DOM. Read values through Copy (clipboard permission granted in
  m1.spec.ts) and open column menus with `Alt+↓` (selected column) instead of clicking
  canvas coordinates.
- Keyboard handlers that `preventDefault` on plain arrows (the Tables tree) swallow
  global shortcuts such as `Alt+ArrowDown`: let modified keys through.
- The sample's ids are deterministic, so two sample projects share table ids. Key any
  per-table UI by project path too (DataView is keyed `${project.path}\n${table.id}`).
- The project lock is per process: a running `charted-headless serve` that opened a
  project makes `charted open` of the same project fail with "already open". Kill it
  with `fuser -k 7420/tcp` before WebKit screenshots.
- Commit labels (`commit("Change format", …)`) are not in the i18n catalogs: the string
  checker only extracts `t("…")`, `msg("…")` and `label: "…"`, and unknown catalog keys
  fail the check. Wrap undo labels in `msg()` to translate them.
- Strings shown through a variable (`t(role.label)`) must be marked where defined with
  `msg("…")` (ui/src/i18n) or `label: "…"`, or the extractor misses them.
- **Edits that depend on current state go through `useApp().edit(label, model => changes)`**,
  not `commit`. It queues behind earlier edits and builds from the latest model; with
  plain `commit`, ticking two fields quickly lost the first one.
- **Moveable must live inside the scaled `.page`** with `zoom={1 / scale}`, and needs
  `updateRect()` after positions change through the model. Outside the scaled element
  its offsets were wildly wrong; its `bounds` option misbehaves under the transform, so
  positions are clamped to the page when committed instead.
- Charts under the zoomed canvas render with `devicePixelRatio × scale` (remounted on
  zoom changes) to stay sharp.
- HTML5 drag and drop in Playwright: `locator.dragTo` works; drops land asynchronously
  (the commit round trip), so assert with auto-waiting expectations. Controlled
  checkboxes that commit to the core change state after a round trip: use `click()`,
  not `check()`.
- The command line cannot open a project the app has open (DuckDB's single-writer
  lock and charted's lock file). Tests that call the CLI close the `App` first.
- **elkjs:** don't import `elk.bundled.js` inside your own worker: it detects the worker
  scope and installs its own message handler. Use `elk-api.js` with
  `workerFactory: () => new Worker(elkWorkerUrl)` (`elk-worker.min.js?url`).
- **Pointer drags on canvases must `preventDefault` on pointerdown** (and the area needs
  `user-select: none`): otherwise a text selection left by an earlier drag turns the
  next drag into a native drag, which fires `pointercancel` and ends the pointer stream.
- wasm-bindgen-cli must match the `wasm-bindgen` crate version in Cargo.lock (0.2.129;
  `bin/setup` installs it). `bin/wasm` runs before vite (pnpm dev/build), tests and
  checkpoints; a fresh clone without it fails to import `ui/src/dax/pkg`.
- DAX semantics are pinned by the reference interpreter: change the compiler and the
  interpreter together, and run a long random differential run before committing.

- Playwright runs `target/debug/charted-headless` as built: after changing Rust, run
  `cargo build -p charted-cli` before running one spec on its own (`bin/test` builds it).
- e2e tests click chart marks through the chart itself: every ECharts container element
  (`.cartesian`) carries its instance as `.chart`, so a test can `convertToPixel` a data
  point (multiply by the canvas zoom: bounding width ÷ offsetWidth).
- e2e runs the dev server with `HOME=$CHARTED_E2E_TMP/home` holding a copy of the
  desktop's Omarchy theme, so a test can rewrite `colors.toml` and watch the UI follow.
- In a table or matrix, `.table-visual th button` styles apply to every button in a
  header cell; scope new buttons more specifically (`.table-visual th .matrix-toggle`).

- **Never let the process exit while a DuckDB query is running on another thread.**
  `exit()` runs libduckdb's static destructors, and a query still binding then calls
  into freed memory (SIGBUS/SIGSEGV in `TryGetMaxLogicalTypeInternal`, seen when a
  screenshot exited right after a click). The app calls `charted_core::api::shutdown`
  on `RunEvent::Exit`: no new data jobs, running ones interrupted and waited for. Any new
  binary that runs queries on threads must do the same before exiting.

- **A React hook keyed on an object built during render loops forever** if the object
  gets a fresh random id each render (the Excel navigator made its preview query with
  `newQuery()`): build such objects with `useMemo` and stable ids. m5.spec fails on
  "Maximum update depth exceeded".
- The snapshot's `path` is the project's `.charted` file, not its folder (`projectDir()`
  in ui/src/query/NewSource.tsx).
- DuckDB 2.0 rejects `x -> f(x)` lambdas: write `lambda x: f(x)`. `COLUMNS(*)` is not
  allowed in a window's PARTITION BY (remove duplicates uses `GROUP BY ALL` instead), and
  in WHERE it expands with AND (blank rows use `concat_ws('', *COLUMNS(*))`). `/` is
  float division; use `//` for integers.
- keyring (Secret Service) links libdbus: `libdbus-1-dev` on CI; `bin/setup` machines have it.
- Row order: steps that depend on it (remove top rows, promote headers, fill down, index,
  remove duplicates) number rows with `row_number() OVER ()`, which follows file order.

- (M6) e2e runs `target/debug/charted-headless serve`: rebuild it (`cargo build -p
  charted-cli`) after adding a Request variant, or the UI gets "unknown variant".
- (M6) Release builds need `--features custom-protocol` (bin/build does it), or the
  binary still loads the UI from the Vite dev URL. `charted-cli` is a dependency without
  default features there, so release builds have no WebSocket server.
- (M6) makepkg can't set permissions on /mnt/mac: bin/install builds in a temp dir
  (BUILDDIR/PKGDEST). Installing asks for the user's sudo password: they run it.
- (M6) The jsonschema crate can't resolve `#/definitions/DecomposedTree<…>` in the
  bookmark schema; the PBIR test renames that definition when loading.
- (M6) A zustand selector must return stable references (drillFilters returns a shared
  empty array), or React re-renders forever.

## Deferred from M0 (do these when relevant)

- Visual query IR → SQL with many-to-one star joins (`crates/compiler`): start of M2.
- `tauri-plugin-single-instance` (one window per project; the lock file already prevents
  double editing).
- tauri-driver smoke test in CI; nightly jobs (Ossie schema drift, converter cross-check).
- Live rounding is verified manually only (watch.rs polls Hyprland's socket every 1.5 s).
- CI: green on the M0 push (Rust on x86_64 and arm64, UI + e2e). Check `gh run list
  -R Axis-Analytica/charted` after each push.

## Deferred from M1

- Find compares raw values (as text), not formatted text.
- Column order changes (drag) and freezing are not implemented; widths are view state
  and not saved with the project.
- Copy caps at 1,000,000 rows; formatted with the column's format string.
- Server-side query cancellation: stale page requests are dropped before sending, but a
  sent query runs to completion (DuckDB `interrupt_handle` exists if needed).

## Deferred from M2

- Visual-level data reduction beyond row limits (Power BI's top 60 series is applied
  client-side for the legend role; categories are capped by `LIMIT`).
- Keyboard reordering of chips in field wells (drag works; Enter/Space add fields).
- Copy/paste of visuals between pages; page reordering by drag (Alt+←/→ on a tab works).
- Display names for projections (`displayName` exists; no UI to rename yet).
- Measure properties beyond name/expression/format (description, folder, home table).
- Value filters are visual-level only; report/page filters take columns.
- Cross-filtering, highlighting, slicers, matrix and the other M4 visuals.

## Deferred from M3

- Calculated columns: row expressions with RELATED and scalar functions only (no
  aggregates, measures or CALCULATE; no EARLIER). Recomputed whole on change.
- FILTER over measures as a CALCULATE filter argument; many-to-many relationships do not
  filter; time intelligence functions (recognised, not evaluated).
- Measures that are never blank follow "rows with data" (Power BI shows all
  combinations for some).
- Relationship dialog: no "Assume referential integrity" or "Apply security filter in
  both directions" options yet.
- Model view: no keyboard moving of cards; relationships are editable from the list
  (Enter) and the diagram (double-click).
- PBIP export writes an empty report shell (pages only); visuals map to PBIR in M6.
- New measures get no format string (Power BI shows General too); undo labels are not
  translated (see the gotcha on commit labels).

## Deferred from M4

Deviations from the plan (better, keep them): highlights are the same compiled query
with the selection's filters added, LEFT JOINed to the full result on the groups, in
one statement, instead of `agg FILTER (WHERE sel)`, which only works for plain
aggregates, not for DAX measures with their own filter context. Matrix subtotals are one
compiled query per level stacked with UNION ALL, instead of GROUPING SETS, so every
level gets DAX semantics (a distinct count or a ratio is recomputed, never summed). The
checkpoint's "the line highlights": line charts are filtered, not highlighted, as in
Power BI.


- Selections across two fields from different tables (a stacked segment, Ctrl-clicked
  several times) filter by each field's values, so every combination of them is kept
  (Power BI uses the exact tuples). Exact for a single point and for one field.
- Slicers list a column's values without checking the facts (Power BI hides values with
  no data under the other slicers when they are on another table); range slicers do
  narrow. No hierarchy slicers, tiles, or "Sync slicers" across pages.
- The matrix shows leaf column members and the grand total column (no intermediate
  column subtotals); expansion is view state (not saved); no stepped/tabular layout
  switch, no conditional formatting, no drill up/down buttons.
- Highlights only on column/bar/pie/donut/scatter; line charts filter (as Power BI).
- Theme JSON: only dataColors, background, foreground and tableAccent are applied
  (`visualStyles`, text classes and the sentiment colours are kept but unused); no theme
  editor. PBIP export does not write the theme yet (M6).
- Text box is plain text (no rich text runs); images are stored as data URLs in the
  visual's objects (5 MB cap).
- Selection and expansion state is lost when switching pages (Power BI keeps them).

## Deferred from M5

- Type-change errors are counted only when the selected step is the type change; cells
  that didn't convert show as null (Power Query shows Error cells and has Keep/Remove
  errors). No "Detect data type" button (only on a new CSV), no locale for types.
- No query groups, parameters, or "Reference" (duplicate copies the steps); no fuzzy
  merge; Merge expands chosen columns directly (no nested-table column).
- SQLite tables are typed in, not listed; PostgreSQL isn't tested against a server
  (SQL, M and the consent/keyring flow are). Folder combines CSV only.
- The M for Excel and Folder sources is written to work in Power BI but is unverified
  there; SQLite exports through ODBC.
- Close & Apply shows one progress message, not per-table progress. Apply clears the
  undo history (the data can't be un-loaded), like Power BI.
- Source watching polls every 3 s while a project is open (no inotify on /mnt/mac).

## Deferred from M6

- Time intelligence: OPENING/CLOSINGBALANCE,
  STARTOF…/ENDOF…, SAMEPERIOD on DateTime columns with times; date sets only as
  CALCULATE filters (not iterated). PREVIOUSYEAR takes no year-end argument.
- Drill: charts' axis and pie legend only (the matrix keeps expand/collapse); drill state
  is saved with the visual and undoable (Power BI doesn't undo it). No cross-report
  drill-through; drill-through filters are view state.
- Bookmarks keep data state only (no visibility/spotlight, selection or "current page"
  options); showing one is an undoable edit.
- Import: perspectives, translations, measures' dynamic format strings and M beyond
  the file shapes in mquery.rs are reported, not imported. Calculation items apply to
  the measures a visual shows, not to measures those use (Power BI applies them to
  every measure reference); an item's format string applies only when it is the one
  item picked for the visual. Visual formatting from Power BI is
  limited to titles and text boxes; PBIR export writes `themeCollection: {}` unless the
  report has a custom theme. Power BI Desktop itself: the round-trip folder is ready
  (`~/Work/charted-checkpoints/pbi-roundtrip/`), awaiting the user's VM check.

## Deferred from the pre-release batch

- **Quick measures:** no running total. `FILTER(ALLSELECTED(col), col <= MAX(col))`
  as a CALCULATE filter isn't compiled yet (v1.1).
- **Power Query:**
  - Not yet: reference queries (`Source = #"Other query"`), *Enter data* tables
    (`#table`, compressed JSON), and M beyond the file shapes.
  - Excel from the web isn't read.
  - A CSV's decimal comma goes to Power BI as the `"de-DE"` culture on Changed Type,
    but isn't read back from M on import.
- **The .NET TOM check** (`TmdlSerializer`) on exports was blocked: installing the
  .NET SDK from a downloaded script needs the user's permission. Power BI Desktop in
  the VM is the check instead.
- Idle memory: 234 MB private in the charted process (DuckDB's cache) plus WebKit's own
  process; see docs/perf.md.

## Milestone 3: Real modeling (done; kept for reference)

From the plan: Model view (elkjs in a worker; drag to create relationships;
cardinality/cross-filter/active dialog; mark as date table); Monaco DAX editor powered
by WASM (crates/wasm wrapping crates/dax: completion, signatures, hover, diagnostics,
formatter); compiler: filter context and semi-join propagation, both directions where
set, ambiguity errors; CALCULATE/FILTER/ALL*/REMOVEFILTERS/KEEPFILTERS/VALUES/
SELECTEDVALUE/HASONEVALUE/ISINSCOPE/USERELATIONSHIP/RELATED, X iterators with context
transition, IF/SWITCH/VAR; one CTE per context-changing measure; explicit diagnostics
for unsupported functions linking a generated `docs/dax-support.md`; calculated
columns; Ossie export/import round trip; TMDL/PBIP export (CLI + File → Export).
The plan asks for ~150 DAX golden cases written before the compiler work and a
reference interpreter for differential tests.

Checkpoint: the star in the model view (ShipDate relationship dashed as inactive);
create the Targets relationship, set Both; autocomplete + error squiggle;
`USERELATIONSHIP` and `ALL` share measures in a table; a RELATED calculated column;
export PBIP and view the `.tmdl`; `export ossie → import` shows 0 differences.

## Milestone 4: Interactivity (done; kept for reference)

From the plan: cross-filter store (scope-identity tuples, Ctrl-click union, an
interaction matrix, cancellation of stale queries); highlight via
`agg FILTER (WHERE sel)` in the same query; edit-interactions mode; slicers
(list/dropdown/between/relative date); matrix with GROUPING SETS subtotals and
expand/collapse; pie/donut, stacked bar/column, scatter, text/image/shape; themes
(Omarchy live by default, Power BI theme JSON import, gallery); focus mode, show as
table, export CSV.

Checkpoint: click a column → the line highlights, the matrix filters, the card updates;
Ctrl-click; slicers; set an interaction to "none"; expand the matrix; switch themes,
including a live Omarchy switch; import a Power BI theme JSON.

## Milestone 5: Query editor (done; kept for reference)

Plan: queries list, preview, applied steps (rename/reorder/delete/gear/insert), read-only
SQL strip, Close & Apply; ~22 transforms each with SQL + M + dialog; profiling bars;
Excel sheet picker, JSON, folder combine, consented SQLite/Postgres with keyring
credentials; source watching with Refresh / Locate…. Checkpoint: clean stores_raw.csv;
split + conditional column; merge with Store; reorder/delete/undo steps; Close & Apply
updates the report slicer; Get Data → Excel.

## Milestone 6: Interop, polish, release v1.0.0 (built; kept for reference)

From the plan: time intelligence (TOTALYTD, DATESYTD, SAMEPERIODLASTYEAR, DATEADD,
PARALLELPERIOD, a date table wizard); drill-down and drill-through; bookmarks;
PBIP/TMDL/model.bim/Ossie import with a skip report; full PBIR export (visuals, themes);
a `.chartedz` bundle; packaging (PKGBUILD, mime type, translated `.desktop`, icon,
`bin/install` with `makepkg -fsi` so it appears in Super+Space; README hero screenshot;
tag v1.0.0, then omarchy-pkgs PR and AUR `charted`/`charted-bin`).

Checkpoint: launch from the launcher; a Trends page with LY/YTD; drill and drill-through;
switch bookmarks with the keyboard; import a PBIP fixture and see the import report;
export → re-import with no differences; open a bundle.

The plan's quality bars apply at release (startup under 1 s, cross-filter under 250 ms,
idle memory under 300 MB, initial JS under 1.2 MB gzipped, F6 region cycling, per-visual
error boundaries, crash logs in `$XDG_STATE_HOME/charted/`): measure them in M6.
