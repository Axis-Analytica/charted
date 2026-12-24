# Handoff: where charted stands

Read this first when picking up development. Last updated 2026-12-25. It holds the
current state only. Reference material lives in the files listed under "Map of the
docs".

charted is an open-source, local-first alternative to Power BI Desktop: get and shape
data, build a semantic model with DAX, and design interactive reports, on your own
machine. It is a Tauri 2 app with a Rust core on DuckDB and a React UI, and it reads and
writes Power BI projects (PBIP, TMDL, PBIR).

## Where things stand

- **Trunk.** `main` is the only trunk. Everything below is merged into it. There are no
  long-lived feature branches to pick up.
- **Version.** 1.7.0 in `Cargo.toml`. No release has been made since v1.7.0.
- **Released** (v1.7.0, 2026-10-31, Linux only: x86_64 and aarch64 tarballs): M0 to M9.
  That is the app, the Data view, reports, modelling and DAX, the query editor, Power BI
  import and export, the in-app agent, layout profiles, fonts and markdown.
- **Merged but not released:**
  - **M10, Mac and Windows.** A universal `.dmg` (ad-hoc signed) and an `.msi` from the
    release workflow, native title bars, the system theme and language, system
    keychains, `charted_core::os`. CI runs the Rust and end-to-end tests on Linux,
    macOS and Windows. No release carries these installers yet.
  - **A macOS launch fix.** The ad-hoc signed app crashed at launch because the hardened
    runtime refused the bundled `libduckdb.dylib`. The preview now builds with
    `hardenedRuntime: false` (see GOTCHAS.md, "Platform").
  - **Most of M11, DAX checked against Power BI.** M11.0 to M11.6: the conformance
    harness, a shared library-function table, DateTime, statistical aggregates, and
    batches of math, text, date and time, information and bit functions. 222 functions
    are evaluated ([dax-support.md](dax-support.md)).
  - **JSON columns in the query editor.** *Parse JSON*, expand to columns or rows,
    extract to a new table, with M both ways.
- **Conformance.** All 3,550 queries with a recorded answer agree with the Power BI
  Service (`conformance/expected.json`), and `conformance/known.json` is empty. 650 newer
  queries have no answer yet (below).
- **Tests.** 54 end-to-end tests in `ui/e2e/`, the golden and random DAX tests, and the
  conformance test. `bin/test` runs all of it.

## What is next

The forward plan is [LAUNCH-PLAN.md](LAUNCH-PLAN.md): a staged plan to a public launch on
Mac, Windows and Linux. Its table *Where each stage stands* is the current state; section 4
has the order. In short: catch up (#40, the README, the last DAX differences), one session
in Power BI for everything that waits for it, then the new stages 23 to 28.

Still open from the old plan, with their specs kept in [PLAN.md](PLAN.md):

- M11.7 (IFERROR, ISERROR, ERROR) and M11.8 (one FORMAT engine in Rust) are built and
  wait for a conformance run in Power BI: 270 of the 650 queries in `conformance/queries.json`
  have no answers yet. KNOWN-LIMITS.md lists what is most likely to differ.
- Table variables read in another context, GENERATE, and CALCULATE filters that replace
  the row of an iterator are built and wait for the same run (210 queries).
- CROSSJOIN, DATATABLE, ROW, ISCROSSFILTERED and filters over several columns wait for it
  too (170 queries). Many-to-many and one-to-one relationships are tested only against the
  interpreter (`crates/core/tests/relationships.rs`): the conformance model has none, and
  adding one would make every recorded answer stale. They need a model of their own.
- M11.9: dynamic format strings.
- M12: formatting depth, both ways through PBIR.

LAUNCH-PLAN.md stages 15 and 16 schedule them.

## Running things

[AGENTS.md](../AGENTS.md) has the rules for coding agents and
[CONTRIBUTING.md](../CONTRIBUTING.md) has setup, tests, layout and conventions. Follow
those; they are not repeated here. Commands they do not cover:

```sh
# The UI in a browser against the real core
target/debug/charted-headless serve --port 7420 --state-dir <dir>
(cd ui && pnpm exec vite --port 1420 --strictPort)
# then open http://localhost:1420/?ws=ws://127.0.0.1:7420&open=<url-encoded project path>

# A longer random DAX differential run
CHARTED_DAX_CASES=3000 bin/heavy cargo test -p charted-core --test dax_golden random

# Update the golden snapshot, then review the .snap diff
INSTA_UPDATE=always bin/heavy cargo test -p charted-core --test dax_golden

# Regenerate the conformance files after a golden measure or the fixture changes
CHARTED_UPDATE_CONFORMANCE=1 bin/heavy cargo test -p charted-core --test conformance

# Public Power BI projects as an import test
bin/corpus && bin/heavy cargo test -p charted-core --test corpus -- --ignored --nocapture

# Real-agent checks (they call a real agent and cost a little)
bin/eval
bin/heavy cargo test -p charted-cli --test agent -- --ignored --nocapture
```

`bin/dev`, `bin/setup` and `bin/build` were changed to run on macOS as well as Linux on
2026-12-21. Those changes have not been run on a Mac yet. `bin/release`, `bin/install`,
`bin/checkpoint` and `bin/screenshots` are Linux only.

## Map of the docs

| File | What it is |
|---|---|
| [LAUNCH-PLAN.md](LAUNCH-PLAN.md) | The one forward plan: where each stage stands, the research, the stages to launch and their order. |
| [LAUNCH-IDEAS.md](LAUNCH-IDEAS.md) | The owner's ideas of 2026-12-25 (report before data, docking, brand themes, sample gallery, Fabric), what existed of each, and what was decided. The work is in the launch plan. |
| [SIGNING-SETUP.md](SIGNING-SETUP.md) | The owner's checklist for Apple and Windows signing. |
| [PLAN.md](PLAN.md) | The old plan. Superseded, but it keeps the detailed specs for M11.7 to M11.10 and M12. |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Crates, UI folders, the request flow, settled decisions, what each milestone added. |
| [GOTCHAS.md](GOTCHAS.md) | Traps by area: build, DuckDB, DAX, React, Monaco, end-to-end tests, platform. |
| [KNOWN-LIMITS.md](KNOWN-LIMITS.md) | What charted does not do yet or does differently. |
| [GAPS.md](GAPS.md) | charted against Power BI Desktop, and the backlog after M12. |
| [ROADMAP.md](ROADMAP.md) | The v1.x roadmap as it was built, and what importing real projects showed. |
| [powerbi.md](powerbi.md) | For users: what comes across on import and export. |
| [pbix-spike.md](pbix-spike.md) | What a `.pbix` holds, layer by layer, with evidence; the tiers proposed, and what is built of them. |
| [PRIVACY.md](PRIVACY.md) | For users: what leaves the machine, and when. |
| [dax-support.md](dax-support.md) | Generated: every DAX function charted evaluates or recognises. Do not edit. |
| [perf.md](perf.md) | Performance measurements. |
| [demos/](demos/) | A demo script per milestone, and the [launch video](demos/launch-video.md). |
| [../site/README.md](../site/README.md) | The website: how it is built and checked, and what changes at the next release. Not published. |
| [../conformance/README.md](../conformance/README.md) | How Power BI's answers are recorded and compared. |

## Open items only the owner can do

- **Signing enrolments.** Apple Developer (needs a D-U-N-S number) and Windows signing
  both have lead time. The checklist is SIGNING-SETUP.md. Both are in the legal
  company's name.
- **Try the Mac and Windows builds.** Install the `.dmg` and the `.msi` from a workflow
  run: the sample, a PBIP import, the agent, PDF export. Note what feels wrong. On the
  Mac, also try `bin/setup`, `bin/dev` and `bin/build`.
- **Open charted's exports in Power BI Desktop.** Nobody has. That covers the PBIP
  export as a whole, the M for Excel and Folder sources, and the M for the two JSON
  column steps.
- **Conformance runs.** Recording Power BI's answers needs the owner's Power BI sign-in
  (`bin/pbi login`). Every DAX stage ends with one.
- **Go-aheads.** Pushing, tagging and publishing need an explicit yes. The next release
  (v1.8.0, the first with Mac and Windows installers) waits for one.
- **Decisions in LAUNCH-PLAN.md stage 0:** the `.pbix` position, the design direction
  (stage 8), and the r/PowerBI research pass.
- **Linux packaging, last known state (2026-10-31, not rechecked):** the AUR key was not
  yet on the owner's AUR account, so `bin/aur-publish` had not run; the omarchy-pkgs
  pull request for `charted-bin` was waiting for a maintainer.
- **Agent checks:** the Codex checkpoint (Codex was not signed in), and one terminal
  agent run end to end.
