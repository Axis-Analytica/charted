# Launch plan: charted for Mac, Windows and Linux (2026-12-21)

A review of where charted stands and a staged plan to a public launch. Written after
seven weeks away from the project, from five research passes: an engineering audit, a
UI audit, AI sign-in research, distribution and competitor research, and Power BI
community pain points.

**This is the one plan.** On 2026-12-25 the owner's new direction was merged into it: stages
23 to 28 are new, some old stages changed, and the rest carry on. The reasons and the
owner's decisions are in [LAUNCH-IDEAS.md](LAUNCH-IDEAS.md). Start with
[where each stage stands](#where-each-stage-stands). Sections 1 and 2 are the review of
2026-12-21, kept as it was apart from its notes on what has changed.

The launch headline: **the AI-native BI tool that runs on your computer.** Editing Power BI
work on a Mac, which was the headline before, is now one of the features under it.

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

Conformance is 4,198 of 4,200 queries, all with an answer from Power BI. Power BI Desktop answered
the newest, for FORMAT, errors, table variables and GENERATE, on 2026-12-27; the two that
differ are a quirk of Power BI's. That number, measured against Microsoft's own
engine, is the strongest credibility claim the project has.

Found and fixed on the way: the Mac preview crashed at launch. The hardened runtime
refused the bundled DuckDB library, because an ad-hoc signature has no team. The
preview now builds without the hardened runtime; it comes back with Developer ID
signing (stage 6). Installers built before that fix do not open on a Mac.

Still open from the old plan: M11.7 (IFERROR and DAX errors), M11.8 (one FORMAT engine),
M11.9 (dynamic format strings), and all of M12
(formatting depth). Their specs are in [PLAN.md](PLAN.md).

### What is strong

- A real DAX engine on DuckDB, checked against Power BI itself.
- PBIP, TMDL and PBIR import and export, with an honest import report.
- The agent: one request builds a page, undoes in one step, and it is restricted to
  charted's own tools (no shell, no file writes).
- Tight security basics: minimal Tauri capabilities, a strict content policy, no
  telemetry, no HTTP client in the app.
- Clean code hygiene: one TODO, almost no panics on request paths, 4,200 conformance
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
- Looked at again on 2026-12-27, from the projects' own pages, none of them run. VetroBI
  (open source, started in November 2026, Linux and Windows, no Mac) is close: Tauri, Rust and
  DuckDB, `.pbip` and `.pbix`, DAX and Power Query. So don't claim to be the first or the only
  one. What sets charted apart is the Mac, answers checked against Power BI's own, and an agent
  that builds with charted's tools.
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

### Where each stage stands

As of 2026-12-25. *Checked on a Mac* means the owner's Mac runs of 22 to 24 December. **No stage
has had a run by hand on Windows** (stage 28).

| Stage | State | Left before launch |
|---|---|---|
| 0 Accounts and checks | Started | Signing applications (owner). A look at r/PowerBI if wanted |
| 1 One trunk, 2 Conformance fixes | **Done** | |
| 3 Docs | **Done**, kept up as things change | |
| 4 Platform basics, 5 Native chrome | Built, checked on a Mac | Windows |
| 6 Signed releases and updates | Built 2026-12-27: the updater, signing on both systems when the secrets are there, `.deb` and AppImage, cask and winget files | The owner's keys and certificates (stage 0), a first run of the workflow, the release itself |
| 7 Loose platform ends | After launch, unless there is room | |
| 8 A designed look | Themes checked on a Mac; the toolbar is in | The toolbar in the real Mac app |
| 9 First five minutes | Built, checked on a Mac | Windows |
| 10 Pickers, 11 Canvas | Launch parts in | Trackpad pinch, sharpness when zoomed and the menus, on a Mac. The rest is after launch |
| 12 AI setup | Built, checked on a Mac | Windows |
| 13 Agent with an API key | If there is room, else first after launch | |
| 14 Local models | After launch | |
| 15 DAX | FORMAT, IFERROR and table variables built and checked against Power BI Desktop; many-to-many relationships built | Relationships need a second model |
| 16 Formatting on import | Built, compared with Power BI, faults fixed | A second look beside Power BI |
| 17 `.pbix` | Built, checked on a Mac against Power BI | Opening one from the Finder in a built app |
| 18 Data sources | After launch | |
| 18a JSON columns | Built | One export with the JSON steps opened in Power BI Desktop. The rest is after launch |
| 19 Small wins | Launch parts in | The rest is after launch |
| 19a Large slicers | **Done** | |
| 20 Security and hygiene | Mostly done | Confirm the audits in its last line |
| 21 The front door | README and site lead with the whole tool, not published | The owner's eye on the new order; videos; where it is published; the repository's description and topics |
| 22 Beta | **Changed** | Testers come from a public call |
| 23 `.pbit` export | `charted export pbit` writes one, and Power BI Desktop opens it with its sample rows (2026-12-27) | *Real source* tried in Power BI; then a button in the app |
| 24 Start from a schema | Built | A check on a Mac and Windows, and Claude Code and Codex starting this way (stage 28). The export is stages 23 and 25 |
| 25 Export that survives | The export report and its test are built: 1526 of 1574 settings carried, the rest named | Compare the pages in Power BI (agents, then the owner) |
| 26 Draggable panes | Built, tested in Chrome only | Dragging tried by hand in the Mac app and on Windows; the owner's eye on the new default |
| 27 Sample gallery | Built: five reports, each openable and usable as a template | The owner's eye on the pages; the exports opened in Power BI |
| 28 Deep testing | The agents' part is done: Codex 5 of 5, and Claude Code 3 of 5, then 4 of the 4 that finished once charted's faults were fixed ([agent-trial.md](agent-trial.md)) | The owner's eye on the reports; Windows by hand; the ten `.pbix` files |

Twenty-two stages in seven phases, two added since (18a and 19a), and six from
2026-12-25 (23 to 28, phase H). Each stage ends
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

**Stage 3. Docs an agent can start from.** *Mostly done. Launch. S. Light.*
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

*Built 2026-12-22, checked on a Mac 2026-12-23 and 24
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
- Windows: a signed NSIS installer as the main download, the MSI kept for IT teams. *Built
  2026-12-25, unsigned: the release workflow installs it, runs it and uninstalls it. charted no
  longer claims `.pbip` files on Windows, where they belong to Power BI Desktop.*
- An updater (Tauri's plugin with GitHub Releases); package-manager installs show a
  notice instead.
- **Progress (2026-12-27).** The updater is built, and stays off until the app has the public
  key: rules in `crates/core/src/updates.rs`, the network in `src-tauri/src/updates.rs`. The
  release workflow signs and notarises when the secrets of the GitHub environment `release`
  are there, and builds as before when they aren't. It also builds the `.deb` and AppImage,
  and fills in the Homebrew cask and winget manifests (`packaging/`). Not seen working yet:
  anything that needs a certificate, the Linux packages and the Windows changes (no run of
  the workflow since). The owner's steps are in [SIGNING-SETUP.md](SIGNING-SETUP.md), Parts 3
  to 5.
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
- **Still to do in this stage:** the labelled, grouped toolbar and the layout of the
  top bar and panes (nothing was restructured, only restyled); subtitles and spacing
  options on charts; a per-series line style (the mock-up's dashed "last year" line);
  a look at the real Mac and Windows web views. The colour and font pickers are stage
  10.
- **Progress (2026-12-24, #40).** Built, waiting for the owner's sign-off
  on the look and a try on a Mac: one toolbar component for every view with labelled
  groups, a middle that follows the selection, an overflow menu and pane toggles; the
  top bar (Export, Help, the palette by name); names under the view icons; a close
  button on panes; Insert and Arrange in the Mac's menu bar; one catalog of commands
  behind all of them ([demos/toolbar.md](demos/toolbar.md)). The end of the page tabs'
  row is kept free for stage 11's zoom. This covers the toolbar, top bar and panes in the
  line above.

**Stage 9. First five minutes.** *Built 2026-12-23, checked on a Mac; waiting for
its try on Windows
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
- **Progress (2026-12-24, #40).** The launch parts are built, waiting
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
- **Progress (2026-12-24, #40).** The launch parts are built and tested
  in Chromium, waiting for a try on a Mac (the trackpad's pinch above all): zoom and pan,
  the right-click menus, moving page tabs ([demos/design-tools.md](demos/design-tools.md)).
  Not handled: a pinch on a touchscreen. The two other lines are still to do.

### Phase D: AI for everyone

**Stage 12. AI setup screen.** *Built 2026-12-22, tried on a Mac with Claude Code
and Codex; Windows still to be tried. Launch. M. Standard.*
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
- M11.8: one FORMAT engine (the most used function in real projects). **Built, and checked
  against Power BI Desktop on 2026-12-27.** One engine in `crates/dax/src/format.rs` behind the SQL and
  the interpreter: named formats, custom number and date formats, sections, computed
  format strings and the locale argument.
- M11.7: IFERROR, ISERROR, ERROR. **Built, and checked likewise.** The SQL
  catches errors in the value's own expression, not ones raised while an iterator or
  aggregate inside it reads its rows (those fail the visual; KNOWN-LIMITS.md).
- **Done 2026-12-27:** Power BI Desktop 2.154.956.0 answered the 650 queries that had no
  answer. charted gave 497 of its answers as it was. The rest had ten causes, all in charted
  but two: FORMAT (negative currency, scaling commas after the point, a bare point, blank and a
  fourth section, medium dates, `mm:ss`, `tt`, TRUE as a number, Spanish days, infinity as a
  date), `1 / 0` under IFERROR, a gapped date shift that IFERROR must not catch, a column's
  blanks in MEDIAN and PERCENTILE, FIRSTNONBLANK's blank, and whole rows of a table, which
  filter the tables they look up. The other two: a variable called `top`, which Power BI
  refuses (the editor and the export report say so now), and the quirk in `known.json`. A
  rule for TOPN that had been made of that quirk is gone: it gave wrong top lists.
- **Done 2026-12-25:** the last three known differences, the order of tied items in
  CONCATENATEX. Power BI's order comes from one sorting algorithm, which charted now uses
  (`crates/dax/src/ties.rs`). It is checked for lists of up to nine items.
- **Built 2026-12-25, checked 2026-12-27:** a table variable used inside CALCULATE
  or an iterator, with the rows it had where it was defined; `IN` a table; GENERATE;
  ISCROSSFILTERED; M11.10 (DATATABLE, CROSSJOIN, and ROW); filters with columns of several
  tables. A variable that holds whole rows of a fact table filters in another context too.
- **Built 2026-12-25, not yet checked in Power BI:** many-to-many relationships filter;
  one-to-one relationships no longer count as two paths. On the way,
  filters over several columns were found to be kept or dropped whole when one column was
  replaced, and `FILTER ( ALL ( T ), … )` not to replace the filters on T: wrong numbers,
  now fixed. Relationships need a conformance model of their own.
- Open: M11.9: dynamic format strings.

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
- **Fixed**, from the comparison with the Power BI service on 2026-12-24: which levels of a
  hierarchy are open (scatter charts, matrices' rows and columns); an area chart sorted by
  value, which ran backwards; pictures made by a measure; text boxes with several colours,
  sizes and fonts, and headings on export; made-up matrix titles, thick dividers, cut
  category labels and full dates on a month axis. Not looked at beside Power BI again since.
- Left after that: effects (shadows, padding), analytics lines, settings of one series, colours by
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
- Done: PostgreSQL checked against real servers, and tested on them in CI.
- MySQL; SQL Server through a Rust driver.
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
Standard.*
- Uncapped export of any visual to CSV, Excel and Parquet.
- Matrix and table column widths saved with the report.
- "Show SQL": the generated query and variable values for a measure, as a lightweight
  DAX debugger.
- Drag to reorder a custom sort, with no helper column.
- A readable "what changed since the last save" view with restore.
- Stretch: a self-contained HTML export for sharing without a service.
- **Progress (2026-12-24, #40).** The first three are built, waiting for a try on a Mac
  ([demos/small-wins.md](demos/small-wins.md)): export of any visual without a row limit,
  with measurements in [perf.md](perf.md); column widths saved with the report; and *Show
  SQL*. No export has been opened in Excel yet.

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
- **Progress (2026-12-25), read in the code.** Unpacking leaves out `.cache`, Git's folder and
  agents' settings, and stops at 8 GB and 100,000 entries (`core/src/bundle.rs`: `left_out`,
  `extract`). A query draft changes steps only, never a source, and custom columns are parsed
  (`agent/src/tools/query.rs`: `draft`; the test `drafts_cannot_reach_files_or_the_web`). Token
  files are made for the user alone on macOS and Linux (`agent/src/host.rs`:
  `write_private`); on Windows they have the permissions of the user's own AppData folder, which
  nobody has looked at on a Windows machine. The PBIP readers refuse absolute paths between a
  project's parts, follow no link that leads out, don't look at network paths and bound sizes
  (`core/src/pbimport.rs`: `locate`, `read_tree`). A bundle refuses links that
  lead out of the project, and says which.

**Stage 21. The front door.** *Launch. M. Light for docs; owner for approval. Changed
2026-12-25.*
- The README first, without waiting for the site: the new headline, what works today, and
  current pictures. The videos of the old look go.
- The website (in #40) is split off and rewritten for the new headline. Its first page leads
  with the whole tool on Mac, Windows and Linux, as the README does (owner, 2026-12-25, after
  seeing a first version that led with the schema): what it is, data to model to report, the
  samples, three ways to start, making it yours, your own agent and what it sees, open files,
  and how far to trust it. The schema demo has a page of its own.
- New videos, once the toolbar is approved. `bin/demo` records the agent at work in a hidden
  browser; the launch video is separate.
- Repo description and topics updated.
- Say plainly what a cloud AI sees: names, and the totals visuals show, by default.
- The trademark footer: works with Power BI project files; not affiliated with Microsoft.
- **Progress (2026-12-25).** The notice about Microsoft is in the README and, with #40, in
  *About charted*. The website's tables are made from the repo's sources, with a check that
  they are current, and its pictures by `ui/demo/site.shots.ts` and the sample gallery's own.
  Nothing is published. When Power BI has opened a `.pbit` export, step 3 of
  `site/pages/schema.html` and the last list on *What opens* change. Left: videos, where it is published, and
  the repo's description and topics.

**Stage 22. Beta, then the post.** *Launch. Owner. Changed 2026-12-25.*
- A public call finds five to ten people who build Power BI reports, use Claude Code or
  Codex, can't show company data to an AI, and have Power BI Desktop. A week on a signed
  build, with their own schemas. Fix what they hit.
- The LinkedIn post and a follow-up series: the report before the data, the conformance
  number, the agent on your own subscription, how it was built.

### Phase H: the report before the data (added 2026-12-25)

The lead demo: an agent gets table names and relationships, builds a polished report on
made-up data, and it opens in Power BI Desktop. The decisions behind each stage are in
[LAUNCH-IDEAS.md](LAUNCH-IDEAS.md#decisions).

**Stage 23. Export a `.pbit` template.** *Launch. M. Strong. Trial started.*
- One file with the report and the model. On opening, Power BI asks for sample data or the
  real source, with its server and database.
- The trial decides: if Power BI Desktop refuses such a file, the handover is the PBIP
  export, and the choice of sample or real is looked at again.
- PBIP stays, for teams using git.
- **Built:** the package, the model as TMSL made from
  the same TMDL as the PBIP, up to about 10,000 rows with matching keys, *Sample data* or
  *Real source*, and a card that says which. charted opens its own files with the rows.
  Power BI Desktop opened six of them with their sample rows (2026-12-27).
- **In the app** since 2026-12-28: File menu, Export menu and command palette, with a dialog
  that says whose rows go along and what Power BI will ask. Real rows are replaced by made-up
  ones unless a person chooses otherwise, twice. The agent has no tool for it.
- **Left:** *Real source* in Power BI Desktop, from a SQL Server and from a folder, and a
  template without rows.

**Stage 24. Start from a schema.** *Launch. M. Standard.*
- Paste `CREATE TABLE` statements or a list of tables and columns, check the result, add
  relationships. One screen for people and agents.
- Made-up rows that fit the types and relationships, always marked as made up.
- The Welcome screen gives it the same weight as a file and a Power BI project.
- Built 2026-12-25: the screen, the agent's tool `start_from_schema` and the command
  `charted start-from-schema`. For the exports: `charted_core::madeup::tables` says which
  tables have made-up rows, `madeup::origin` where each is in its database, and the rows are
  in `data/made-up` (at most about 300,000 values in all).

**Stage 25. An export that survives.** *Launch. L. Strong.*
- The bar: every visual and setting charted offers looks the same in Power BI, small
  rendering differences aside, or a warning names it before the export.
- A test report with all of them. Agents compare its pages through the Power BI service; the
  owner judges in Power BI Desktop twice, at the trial and before launch.
- **Built:** the export report, in the export dialog and `charted export pbip`; a test that
  tries every setting of the registry and fails for one that is neither carried nor named;
  formatting checked against Microsoft's theme schema; filters, slicer choices, bookmarks,
  interactions, tooltip pages and analytics lines in Power BI's own terms.
- **Left:** seeing it in Power BI. Look first at the rounding of buttons and shapes, small
  multiples, average lines on columns, and charted's defaults beside Power BI's.

**Stage 26. Draggable panes.** *Launch. M. Standard. After #40's app part.*
- Drag a pane to the left, the right or the bottom, with a preview of where it lands. A
  calmer default layout, with fewer panes open.
- Built 2026-12-25: tabs, an order at each edge, sizes, the same moves from a menu and the
  keyboard, right to left, the agent's tools, and old layouts carried over. By default
  Filters and Visualizations are tabs beside Fields: the page has 60% of a 1440 window
  (46% before). All three as tabs gives 77%, but then a field can't be dragged from Fields
  to a visual's wells; Fields on the left gives the same 60% and is a drag away.
- Not in it: moving the canvas, and the Data and Transform views as panes.

**Stage 27. A sample gallery.** *Launch. M. Strong for design. After stage 25.*
- Four to six designed reports that also serve as templates, using only what an export keeps.
- Built: executive summary, sales against target, budget variance, support desk, and Harbor &
  Pine's sales page. Not yet seen in Power BI: the export check, not a comparison, says they
  come across whole.

**Stage 28. Deep testing.** *Launch. M. Owner and agents.*
- Agents: Claude Code and Codex each build 5 reports from 5 schemas they haven't seen; the
  owner would show at least 4 of each 5 to a client after small edits. Done 2026-12-27, for the
  owner to judge: [agent-trial.md](agent-trial.md).
- Windows: one full session by hand, with no crash, no lost work and no blocked step.
- 10 real `.pbix` files: every total matches Power BI, or the import report says why not.
  charted's part, 2026-12-28: 18 public files from 2018 to 2026 open, with every row and value
  another decoder reads. 178 questions with charted's answers wait for Power BI Desktop. Where
  Microsoft publishes pictures of the answers (two of the files), charted gives the same.

**After launch, from the same ideas:** a theme from a logo or a style guide; published Power
BI models, cloud files and more databases (with stage 18); schemas from diagrams, dbt and
data dictionaries.

## 4. Order and what can run side by side

An agent's reading of the owner's decisions. The target is late February 2027. The bar
decides, not the date.

1. **One session in Power BI** settles several things: the `.pbit` trial (23), how an export looks
   (25), an export with the JSON steps (18a) and a conformance model with many-to-many relationships (15).
2. **A run by hand** of what was built on 25 December: in the real Mac app, then on Windows. The
   scripts are in [demos/](demos/).
3. **The owner's applications** for signing (0), then signed releases, the updater and the
   package lists (6).
4. **An agent from a schema:** Claude Code and Codex each build a report that way (24, 28), and
   the videos show it (21).
5. **End of January: scope review.** What is behind is cut; the bar stays.
6. **Deep testing** (28), then the beta on signed builds (22), then the launch.

**What launch needs:** stages 0 to 6, 8, 9, 12, 17, 19a, 20 to 28, and the launch-marked parts of
10, 11, 15, 16, 18a and 19. Stage 13 is the first thing to add if there is room.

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
