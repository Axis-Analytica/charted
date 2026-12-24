# Launch plan: charted for Mac, Windows and Linux (2026-12-21)

A review of where charted stands and a staged plan to a public launch. Written after
seven weeks away from the project, from five research passes: an engineering audit, a
UI audit, AI sign-in research, distribution and competitor research, and Power BI
community pain points. This is the design and planning phase; nothing here is built yet.

*Updated later on 2026-12-21:* stages 1 and 2 are done and stage 3 is in progress.
Section 1 and the stage list say what changed.

The launch headline: **edit Power BI projects on a Mac, natively, locally, with the AI
subscription you already have.**

## 1. Where things stand

### One trunk

When this plan was written the code was ahead of `main` on three sets of branches.
All of it is now merged, and `main` is the only trunk.

| What | State |
|---|---|
| v1.7.0, Linux only | Released 2026-10-31. Still the latest release |
| M10 (PR #1): Mac and Windows, universal `.dmg`, `.msi`, native title bars, system theme, keychain | Merged 2026-12-21. Not in a release |
| M11 (PR #10): conformance against the real Power BI Service, 212 DAX functions evaluated | Merged 2026-12-21. The `nan` against `-nan` test failure on x86 Linux and Windows is fixed |
| Eight conformance fixes (PRs #2 to #9) | Landed through M11. #8 was rewritten on top of #6 |
| JSON columns (PR #11): *Parse JSON*, expand to columns or rows, extract to a new table | Merged 2026-12-21. Not in the plan when it was written |

Conformance is 3,547 of 3,550 queries. The three known differences are CONCATENATEX
tie orders (`conformance/known.json`). That number, measured against Microsoft's own
engine, is the strongest credibility claim the project has.

Found and fixed on the way: the Mac preview crashed at launch. The hardened runtime
refused the bundled DuckDB library, because an ad-hoc signature has no team. The
preview now builds without the hardened runtime; it comes back with Developer ID
signing (stage 6). Installers built before that fix do not open on a Mac.

Still open from the old plan: M11.7 (IFERROR and DAX errors), M11.8 (one FORMAT engine),
M11.9 (dynamic format strings), M11.10 (DATATABLE, CROSSJOIN), and all of M12
(formatting depth). Their specs are in [PLAN.md](PLAN.md).

### What is strong

- A real DAX engine on DuckDB, checked against Power BI itself.
- PBIP, TMDL and PBIR import and export, with an honest import report.
- The agent: one request builds a page, undoes in one step, and it is restricted to
  charted's own tools (no shell, no file writes).
- Tight security basics: minimal Tauri capabilities, a strict content policy, no
  telemetry, no HTTP client in the app.
- Clean code hygiene: one TODO, almost no panics on request paths, 3,550 conformance
  queries, 53 end-to-end tests on three systems.

### What blocks a public launch

1. **Trust on first run.** Builds are unsigned. On macOS 15 and later the user must go
   into System Settings to open the app, and some see "damaged". The README tells Mac
   users to run a Terminal command.
2. **It looks like a Linux tiling-desktop tool.** Corner radius comes from Hyprland, so
   on Mac and Windows every corner is square. The default palette is a fallback, not a
   design. New reports are dark with orange bars; Power BI users expect a white page.
3. **Mac basics are wrong.** The Mac delete key does nothing. A bare `Q` quits the app.
   There is no native menu bar. The title bar is doubled. Closing a changed project
   shows a toast, not a Save prompt. There is no zoom, and no right-click menu on a
   visual.
4. **First chart takes about nine steps** through the query editor. Power BI takes
   three.
5. **The agent assumes a terminal.** With no CLI found, the pane shows one sentence. No
   install help, no sign-in status, no API key, no local model.
6. **The repo says "for Omarchy".** README, description, topics, screenshots and the
   theme menu all say so. (The README's Mac download link pointed at a release with no
   Mac file; stage 3 corrected the text. There is still no release with a Mac file.)
7. **`.pbix` is not handled at all.** An analyst on a Mac has only `.pbix` files, and
   converting to PBIP needs Power BI Desktop on Windows. This undercuts the headline
   more than anything else on this list.
8. **Real projects lose their look** (mostly fixed in stage 16). Formatting from Power
   BI was dropped on import apart from titles and text boxes; area charts became lines;
   tables fed by a database arrive with columns and no data (a `.pbix` brings its rows).
9. **Large slicers were slow** (fixed in stage 19a). A slicer with thousands of values
   took seconds to draw, search and select, because its list drew every row and
   scanned the selection once per row.

## 2. What the research says

### The Mac position is open, with one caution

- Microsoft has declined a native Mac client. Its answer is the browser: web modelling
  went generally available in September 2025, and it needs a work account, a tenant, a
  workspace and a licence. It cannot open a local project folder or work offline.
- A September 2026 preview adds a hosted authoring service for AI agents that works
  from a Mac, again tied to a tenant.
- No Mac-native editor with a report canvas and a DAX engine was found.
- **Do not claim** "the only way to use Power BI on a Mac", "Power BI Desktop for Mac",
  "full compatibility" or anything implying Microsoft's endorsement.
- **Do claim:** native, local, offline, no account, no licence, open formats that round
  trip through git to Power BI, a published function-by-function DAX table, and your
  own AI.

### AI sign-in: charted already does what T3 Code does

- T3 Code has no Claude sign-in of its own. It drives the Claude Code and Codex CLIs
  the user installed and uses their sign-in. charted does the same today.
- Anthropic's terms forbid third-party apps offering Claude.ai login or handling
  subscription tokens. A user signing in to the unmodified Claude Code binary is
  allowed. OpenCode removed its built-in Claude subscription sign-in in March 2026 after
  a legal request. charted must never touch a token or label anything "Sign in with
  Claude".
- Google moved consumer Gemini plans to a different CLI in June 2026, and the terms for
  third-party use are unclear. A Gemini API key is the safe route.
- The Agent Client Protocol cannot stop an agent using its own shell and file tools, so
  it cannot be the core without giving up charted's tools-only guarantee.
- **Conclusion:** keep the CLI routes, add a setup screen, and add a small built-in
  agent loop that takes an API key. That one loop covers Anthropic, OpenAI, Gemini,
  OpenRouter, Ollama and LM Studio, needs no CLI, and is a hedge against subscription
  policy changes (Anthropic changed billing for this kind of use twice in 2026).

### Signing has lead time

- Apple organisation enrolment needs a D-U-N-S number: up to about four weeks end to
  end. US$99 a year.
- Windows: Azure Artifact Signing, organisation validation, 1 to 30 business days,
  about US$10 a month. Fallbacks: an OV certificate, SignPath Foundation, or the
  Microsoft Store.
- Both use the legal company name, Axis Intelligence Pty Ltd, not "Axis Analytica".
- The company has been registered since February 2026. A three-year trading history
  requirement for Azure Artifact Signing was reported but not confirmed; if it is real,
  Windows signing falls back to an OV certificate, SignPath Foundation or the Store.
- Total running cost is roughly A$350 a year.

### What Power BI users complain about

Evidence caveat: Reddit was blocked in this session, so this list rests on search
snippets, Microsoft's community forum and trade press. A proper r/PowerBI pass is still
owed (stage 0).

| Pain | charted today | Cheap win |
|---|---|---|
| No Mac or Linux client | Solved once signed builds ship | The headline |
| Copilot needs paid capacity and disappoints | Solved: your own subscription | Second headline |
| Price rises in 2025, sign-in friction | Solved for authoring: free, no account | Positioning |
| Desktop is slow and freezes | Fast on DuckDB | Publish benchmarks |
| Binary files, no version history | Text files that diff | A "what changed" view |
| Format pane: too many clicks | Thin but simple | Search, pinned, format painter (exists) |
| Alignment: no equal spacing, no guides | Align and distribute exist | Smart guides, exact size fields |
| Matrix widths reset | Widths are not saved | Save them |
| Custom sort needs a helper column | Same | Drag to reorder |
| DAX is hard to debug | Compiles to SQL | "Show SQL" and variable values |
| Export capped at 150,000 rows | CSV export exists | Uncapped CSV, Excel, Parquet |
| Sharing needs a licence per viewer | No sharing | Static HTML export (stretch) |

## 3. The plan

Twenty-two stages in seven phases, plus two added since (18a and 19a). Each stage ends
green on `bin/test` on all three systems and is committed. **Launch** marks what must
be done before the public post; the rest can follow it.

Suggested agent strength per stage: **strong** for compiler, DAX, architecture and
design direction; **standard** for well-scoped UI, CI and platform work; **light** for
docs and mechanical changes. Size: S is a day or less, M a few days, L a week or more.

### Phase 0: owner actions, start now (they have lead time)

**Stage 0. Accounts, checks and decisions.** *Launch. Owner only.*
- Request a D-U-N-S number for the Pty Ltd, then enrol in the Apple Developer Program
  as an organisation.
- Open an Azure Artifact Signing account and start organisation validation. Check the
  eligibility page for Australia before paying.
- Install the Mac and Windows builds: the sample, a PBIP import, the agent, PDF
  export. Note everything that feels wrong. Use installers from a workflow run that
  includes the Mac launch fix; older ones do not open on a Mac.
- Decide the `.pbix` position (stage 17).
- Allow `www.reddit.com` in the cloud environment's network settings, or run the
  r/PowerBI pass from a local session, so the pain-point list rests on real threads.
- List the issues raised in earlier sessions that are not in the repo's docs.

### Phase A: one trunk

**Stage 1. Merge the stack.** *Done 2026-12-21.*
- Put the `nan`/`-nan` fix on `m11` alone and open a PR so it runs in CI.
- Merge PR #1 (`m10`), then `m11`.

**Stage 2. Land the conformance fixes.** *Done 2026-12-21: 3,547 of 3,550.*
- Order: #2, #5, #3 (rerun macOS), #9, #7, #4 (careful review: it touches the lexer and
  parser), then #6 once its failing end-to-end test is explained, then #8 rewritten on
  top of #6.
- Rebase each after the last; regenerate the golden snapshot and `docs/dax-support.md`.
- Target: 3,547 of 3,550.

**Stage 3. Docs an agent can start from.** *In progress. Launch. S. Light.*
- Replace `docs/HANDOFF.md` (944 lines, opens with "v1.0 candidate") with a short
  current-state page plus an architecture and gotchas reference.
- Refresh `docs/powerbi.md`, `GAPS.md` and `ROADMAP.md` to match `m11`.
- Mac developer scripts: `bin/dev`, `bin/build` and `bin/setup` assume Linux. They are
  changed to run on macOS too, but the owner still has to try them on a Mac.

### Phase B: at home on Mac and Windows

**Stage 4. Platform basics.** *Launch. M. Standard.*
- Backspace deletes; remove the bare `Q` quit; add Ctrl+Y; honour ⌘ on the canvas.
- Save / Don't save / Cancel when closing a changed project.
- Window title is the project name; window size and position are restored; a default
  size that fits a 13-inch screen.
- An app-level error boundary; fix the re-render on every pointer move.
- Remove "Omarchy" from the UI, the agent's tool text and "Ctrl" inside sentences.

**Stage 5. Native chrome.** *Launch. M. Standard. Verify on a real Mac.*
- A native macOS menu bar (File, Edit, View, Window, Help) driven by the command
  registry; check ⌘Z, C, V, W and Q end to end.
- One title bar: an overlay title bar on Mac, and no second close button on Windows.

*Built 2026-12-22, waiting for its try on a Mac
([demos/native-menu.md](demos/native-menu.md)).* What is in:
- The menu bar: charted, File, Edit, View, Window, Help, built as data in the UI from
  the command registry and drawn by the shell; labels, states and ticks follow the app
  and the language. Quit is charted's own item.
- Quit and close are owned in one place and always ask: ⌘Q and ⌘W from any focus
  (global shortcuts now run in the capture phase, which also makes ⌘S work in the DAX
  editor and the Format pane), the Quit item, the window's close button, Alt+F4.
- ⌘W closes the project from any focus; on Welcome it closes the window, which quits.
  New, Open, a recent project and Import ask before replacing a changed project.
- The title area: the native title bar is kept, and the window's top bar drops the
  name and the File menu on macOS. The overlay title bar was left for later: its insets
  for the traffic lights, the drag region and full screen can't be tried without a Mac.
  Neither macOS nor Windows has the *Close project* X in the top bar any more.

Measured on a Mac before this stage (2026-12-22): ⌘Q quit without asking from the DAX
editor, from Format text fields and from the menu; ⌘W from a text field asked the quit
question instead of the close one. Not covered: the Dock menu's Quit and logging out
cannot be asked about with Tauri 2.12 (see GOTCHAS.md, "Platform").

**Stage 6. Signed releases and updates.** *Launch. M. Standard for CI; owner for
certificates.*
- Developer ID signing and notarisation; sign the bundled DuckDB library with the same
  identity, and turn the hardened runtime back on (it is off for the ad-hoc preview).
- Windows: a signed NSIS installer as the main download, the MSI kept for IT teams.
- An updater (Tauri's plugin with GitHub Releases); package-manager installs show a
  notice instead.
- Generate and bundle `THIRD_PARTY_LICENSES` (fonts, DuckDB, crates, npm).
- A Homebrew tap, a winget manifest, an AppImage and `.deb`.
- Release v1.8.0 with installers attached; update the README's install section.

**Stage 7. Loose platform ends.** *Should. S to M. Standard.*
- `charted` on the PATH on macOS; console output for the CLI on Windows.
- Native PDF export through WKWebView and WebView2 instead of the print dialog.

### Phase C: beautiful

**Stage 8. A designed default look.** *Launch. M. Strong for direction, standard to
build. Owner signs off the direction.*
- Two or three mock-up directions first, then pick one.
- Light and dark themes for Mac and Windows: rounded corners, a surface hierarchy, a
  neutral accent option. Omarchy keeps following its desktop.
- New reports off Omarchy start on a light page; "Match system" replaces the Omarchy
  item.
- A labelled, grouped toolbar in place of twenty bare icons.
- Chart defaults worth screenshotting: titles, subtitles, spacing, palette.
- **Progress (2026-12-22, branch `app-themes`).** The direction is chosen: Pine, a
  warm cream with a forest green accent, with Evergreen as its dark counterpart; the
  owner picked it to stand apart from Power BI's blues. Built: app themes as a per-user
  setting (Pine, Evergreen, Harbor, Paper, Graphite, Ember, Orchid, *Match system*,
  and Omarchy under Omarchy), tokens supplied by the theme with round corners off
  Omarchy, reports that follow the app theme or pin one, a theme gallery with live
  preview, the agent's `set_theme` and `set_app_theme`, contrast and palette tests, and
  a designed *Sales overview* page as the sample's opening page
  ([demos/app-themes.md](demos/app-themes.md)).
- **Progress (2026-12-24, branch `toolbar`).** Built, waiting for the owner's sign-off
  on the look and a try on a Mac: one toolbar component for every view with labelled
  groups, a middle that follows the selection, an overflow menu and pane toggles; the
  top bar (Export, Help, the palette by name); names under the view icons; a close
  button on panes; Insert and Arrange in the Mac's menu bar; one catalog of commands
  behind all of them ([demos/toolbar.md](demos/toolbar.md)). The end of the page tabs'
  row is kept free for stage 11's zoom.
- **Still to do in this stage:** subtitles and spacing options on charts; a per-series
  line style (the mock-up's dashed "last year" line); a look at the real Mac and
  Windows web views. The colour and font pickers are stage 10.

**Stage 9. First five minutes.** *Built 2026-12-23 on Linux and in the browser tests;
waiting for its try on a Mac and on Windows
([demos/first-five-minutes.md](demos/first-five-minutes.md)).*
- Welcome: "Open a Power BI project" as the main action, sample thumbnails, an agent
  callout, a docs link.
- Drag a `.pbip`, `.csv` or `.xlsx` onto the window.
- One Get Data dialog: drop zone, recent files, searchable sources, a live preview, and
  "Load" or "Transform first". A simple file reaches the canvas in three steps.
- The import report says what to do next for each line.
- Built: the Welcome screen (the sample's page is drawn from the theme, no image), Get
  data (`ui/src/query/GetData.tsx`), file drop (`ui/src/app/dropFiles.ts`) and a next step
  for every import-report reason (`SkipCode`, `ui/src/app/importAdvice.ts`). Decided on
  the way: on macOS and Windows a dropped data file is copied into the project's `data`
  folder, because the web view gives the page a file's bytes and not its path, and a
  dropped `.pbip` can only open the file dialog. Sample "thumbnails" is one drawn
  miniature, since there is one sample. The docs link opens the README on GitHub. Follow-
  ups: drop a folder, drop several files at once, native paths for drops on macOS and
  Windows (needs every in-app drag moved to pointer events first).

**Stage 10. Pickers that beat Power BI's.** *Launch for colour and theme; the rest
should. M to L. Standard.*
- Colour: theme tints, hex, recents, eyedropper, contrast warning.
- Theme gallery with live preview; fonts drawn in their own typeface, with search.
- Visual gallery with names, previews from the selected fields and a suggested row.
- A "+" on each field well with field search; a chip menu for aggregation and rename.
- Command palette: fuzzy match over commands, fields, measures, pages and recent files.
- Database navigator: list tables, test the connection.
- **Progress (2026-12-24, branch `design-tools`).** The launch parts are built, waiting
  for a try on a Mac: one colour picker for the Format pane, the theme editor and
  conditional formatting ([demos/design-tools.md](demos/design-tools.md)). The theme
  gallery already had live preview. A colour chosen from the theme is stored as its hex
  value and doesn't follow a later theme; only "Theme default" does, because the report
  format holds no references to theme colours (imported ones are resolved too). The
  eyedropper shows only where the web view has one. Fonts in their own typeface with
  search, and the rest of the list, are still to do.

**Stage 11. A canvas that feels like a design tool.** *Launch for zoom and context
menus; the rest should. M to L. Standard.*
- Zoom and pan (⌘+, ⌘−, pinch, space-drag).
- Right-click menus on visuals, the canvas and page tabs; drag page tabs to reorder.
- Smart guides with equal spacing; exact position and size fields.
- Multi-select resize, Alt-drag duplicate, groups and lock, rename in the Selection
  pane.
- **Progress (2026-12-24, branch `design-tools`).** The launch parts are built and tested
  in Chromium, waiting for a try on a Mac (the trackpad's pinch above all): zoom and pan,
  the right-click menus, moving page tabs ([demos/design-tools.md](demos/design-tools.md)).
  Not handled: a pinch on a touchscreen. The two other lines are still to do.

### Phase D: AI for everyone

**Stage 12. AI setup screen.** *Built 2026-12-22, on stand-ins and Linux; real agents
on Mac and Windows still to be tried. Launch. M. Standard.*
- [x] A provider layer in `crates/agent` (`provider.rs`) replacing the hard-wired
  Claude and Codex branches, with a seam for stage 13.
- [x] Cards for each provider: not installed, installed but not signed in, signed in,
  unknown. Passive checks only (`claude auth status`, `codex login status`).
- [x] *Install…* opens the vendor's own page and *Sign in* the vendor's own sign-in in a
  terminal; charted never sees a credential. *Check again* and a *Test* button.
- [x] Entry points: the Agent pane (header, picker, empty state), the command palette
  and the Welcome screen.
- What remains:
  - Try it with the real programs on a Mac and on Windows
    ([demos/agent-setup.md](demos/agent-setup.md) is the script). Checked so far: Claude
    Code 2.1.354 on Linux, signed in. Not checked anywhere: a signed-out Claude Code,
    and Codex in any state (`codex login status` is read by its words; its exit code
    is not trusted).
  - The src-tauri changes (the opener's allow-list, `login_path`) are compiled only by
    CI: this stage was built where the desktop crate does not build.
  - *Sign in* on Windows opens a console that closes when the sign-in ends, so an
    error there flashes past. On macOS it goes through Terminal.app.
  - "Update available" on a card, and running the vendor's installer from charted, were
    left out: install commands change, so *Install…* links to the vendor's page.
  - No entry point on the empty canvas or the toolbar beyond the Agent pane's button.

**Stage 13. Built-in agent with an API key.** *Launch if time allows; otherwise first
after. L. Strong.*
- A small agent loop in Rust calling charted's tools in process: Anthropic and
  OpenAI-compatible formats first, then Gemini.
- Keys in the system keychain; a model picker; the same consent and data switch.
- Run the existing evaluations (`bin/eval`) against each provider.

**Stage 14. Local models.** *After launch. M. Standard.*
- Detect Ollama and LM Studio, list only models that support tools.
- A reduced tool set and larger context for small models; publish which models pass
  the evaluations. Promise nothing before testing.

### Phase E: real projects come across

**Stage 15. Finish M11.** *Launch for FORMAT and IFERROR; the rest should. L. Strong.
Conformance runs need the owner's Power BI sign-in.*
- M11.8: one FORMAT engine (the most used function in real projects). **Built, not yet
  checked in Power BI.** One engine in `crates/dax/src/format.rs` behind the SQL and
  the interpreter: named formats, custom number and date formats, sections, computed
  format strings and the locale argument.
- M11.7: IFERROR, ISERROR, ERROR. **Built, not yet checked in Power BI.** The SQL
  catches errors in the value's own expression, not ones raised while an iterator or
  aggregate inside it reads its rows (those fail the visual; KNOWN-LIMITS.md).
- Both wait for one conformance run: 200 new queries (20 measures) are in
  `conformance/queries.json` without answers. The points most likely to differ are
  listed in KNOWN-LIMITS.md under "FORMAT and errors, not yet checked in Power BI".
- Open: M11.9: dynamic format strings. M11.10: DATATABLE, CROSSJOIN. Many-to-many
  filtering, or a clear warning where it is ignored.

**Stage 16. Formatting that survives import (M12).** *Should; area charts are launch.
L. Strong for the mapping, standard for settings.*
- Area and stacked area charts.
- One mapping file, both directions, so Power BI formatting is kept on import and
  written on export; anything unmapped is listed in the import report.
- Axes, labels, legend, title and effects settings; per-series colours; a search box in
  the Format pane.
- Built: area charts; the mapping (`crates/tmdl/src/pbir/format.rs`, one table for import,
  export and both report formats; `fields.rs` beside it for what is set for one field or
  value) with titles, backgrounds, borders, page backgrounds, text boxes, buttons and
  shapes, pictures, colours of series and points, cards, tables and matrices with column
  widths and conditional formatting, axes, legend, data labels and slicers, subtitles,
  the new card's reference labels, button slicers, gauges and line styles; Power BI's
  default colours; text that shrinks where a missing font would cut it off; the count of unmapped settings in the import report. On nine samples
  about 74% of the settings a reader can see come across (15% before), averaged per
  report. The three newest files, closest to what users bring, have 28%, 52% and 66%.
  Nothing has been compared with Power BI itself: [demos/pbix.md](demos/pbix.md), part 5,
  does that on a Mac against the Power BI service.
- Left: effects (shadows, padding), analytics lines, settings of one series, colours by
  rule in charts, titles from a measure, the rest of the new card (layout, small
  multiples), and a matrix's outline and subtotal levels. Then the search box.

**Stage 17. The `.pbix` question.** *Launch for the minimum. Strong for the spike.*
- Minimum: opening a `.pbix` gives a clear message and a short guide to saving as PBIP.
  Built, and since then only for files that can't be opened (`crates/core/src/pbix.rs`).
- Spike (two days): what can be read from a `.pbix` without Microsoft's engine. Done:
  [pbix-spike.md](pbix-spike.md). The report, the model and the embedded data can all
  be read with code charted may ship. The report and model reuse the PBIP importers;
  the embedded data is the large part, and reloading from sources is no substitute for
  it. The owner decides between the tiers proposed there.
- Tier 2. Built: `.pbix` and `.pbit` open with their report, model and data (`crates/pbix`,
  `crates/xpress9`, `crates/vertipaq`). Left: the check against Power BI itself, and a run
  on a Mac ([demos/pbix.md](demos/pbix.md)).

**Stage 18. Data sources.** *After launch, unless testers hit it. L. Standard.*
- PostgreSQL checked against a real server; MySQL; SQL Server through a Rust driver.
- M parameters, since server and database names live there.

**Stage 18a. JSON columns, the follow-ups.** *Should; the Power BI check is launch. M.
Standard. The check needs the owner and Power BI Desktop.*
- Open an export with the two JSON steps in Power BI Desktop. The M is tested by
  reading it back into charted, but it has never run in Power Query.
- XML in a column: parse it with a Rust parser and convert it to the same shape, so the
  JSON steps and dialog are reused.
- Split a column into rows by a delimiter.
- Key-value text (`a=1; b=2`) into columns.

### Phase F: answers to community pain

**Stage 19. Small wins.** *Launch for the first three; the rest should. S each.
Standard. First three built 2026-12-24, not merged; test script in
[demos/small-wins.md](demos/small-wins.md).*
- **Done:** uncapped export of any visual to CSV, Excel and Parquet. Measurements in
  [perf.md](perf.md).
- **Done:** matrix and table column widths saved with the report.
- **Done:** "Show SQL": the generated query and variable values for a measure, as a
  lightweight DAX debugger.
- Drag to reorder a custom sort, with no helper column.
- A readable "what changed since the last save" view with restore.
- Stretch: a self-contained HTML export for sharing without a service.

**Stage 19a. Large slicers.** *Done 2026-12-23. Measurements in [perf.md](perf.md).*
- The slicer's list (and its dropdown) draws only the rows in view: 5,000 values draw
  in about 0.5 s instead of 1.2 to 1.6 s, a search over them in 0.3 s instead of 5 to
  6 s, and choosing or clearing 4,500 of them in 0.3 to 0.5 s instead of 4.5 to 13 s.
  The list also follows the keyboard now, and Shift picks a range.
- The 4 to 6 s "in the core" was never in the core. `Session::commit` takes 30 to 45 ms
  for a selection of any size, debug or release; the time was the page redrawing the
  whole list before it read the answer. What did grow in the core was each visual's
  query under the selection (DuckDB parsing a 5,000-value IN list: 70 ms a query), now
  15 to 19 ms with the values in one JSON literal.
- The end-to-end waits for these redraws went from 30 s to 10 s.

### Phase G: launch

**Stage 20. Security and hygiene.** *Launch. S to M. Standard.*
- `SECURITY.md`, a code of conduct, a privacy statement saying exactly what each AI
  provider receives, a changelog, a PR template.
- Dependency checks in CI (cargo-deny, pnpm audit, dependabot).
- Strip `.cache` when unpacking a bundle and bound the copy; audit whether an agent's
  query draft can read arbitrary paths or URLs; check token file permissions on Windows;
  audit path handling in the PBIP readers.

**Stage 21. The front door.** *Launch. M. Light for docs; owner for recordings.*
- README rewritten Mac-first; repo description and topics updated.
- Screenshots and a 60 to 90 second demo recorded on a Mac, in the new look.
- A small site: install per system, "coming from Power BI", the compatibility and DAX
  tables with the conformance number, agent setup per provider, known limits.
- The trademark footer: works with Power BI project files; not affiliated with
  Microsoft.
- **Progress (2026-12-24, branch `front-door`).** Built: the README; the site
  ([site/README.md](../site/README.md)), with its tables made from the repo's sources and a
  check in CI that they are current; the notice in the README, the site and a new *About
  charted* dialog; the shot list and script for the video
  ([demos/launch-video.md](demos/launch-video.md)). Left for the owner: where the site is
  published and under which address, the Mac pictures and the video, and the repo's
  description and topics.

**Stage 22. Beta, then the post.** *Launch. Owner.*
- Five to ten Power BI analysts on Macs use a signed build for a week on their own
  projects. Fix what they hit.
- The LinkedIn post and a follow-up series: the Mac story, the conformance number, the
  agent on your own subscription, how it was built.

## 4. Order and what can run side by side

- **Start today:** stage 0 (lead times). Stages 1 and 2 are done; stage 3 is in
  progress.
- **Now, in parallel:** stage 15 (DAX), stages 4 to 7 (platform), stage 8 (design
  direction), stage 12 (agent setup), stage 20 (hygiene).
- **After stage 8:** stages 9, 10, 11 and 21 depend on the new look.
- **After stage 6:** stage 22 needs signed builds.
- Stages 15 and 16 edit the same two large compiler files, so they should not run at
  the same time as each other. Stage 19a's core part touches the same area.

**The smallest launch that keeps the headline honest:** stages 0 to 6, 8, 9, 12, the
launch-marked parts of 10, 11, 15, 16, 17, 18a and 19, stage 19a, then 20 to 22.
Stage 13 is the first thing to add if there is room.

## 5. What is not verified

- Reddit threads (blocked). The pain-point ranking is a judgement from snippets and
  Microsoft's forum.
- Signing prices and eligibility came from search extracts; vendor pages were blocked.
- OpenAI's terms for third-party sign-in and the Antigravity CLI's terms.
- Which local models handle charted's roughly 35 tools.
- Whether the default macOS menu intercepts ⌘ shortcuts, and how light mode, fonts and
  drag and drop behave in the Mac and Windows web views. These need a real Mac.
- The M that charted exports for the JSON column steps has not been run in Power BI.
- The Mac changes to `bin/dev`, `bin/build` and `bin/setup` have not been run on a Mac.
- Nothing was built or run in the review itself. The conformance count has since been
  checked by the conformance test in CI.
