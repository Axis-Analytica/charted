# Handoff: where charted stands

Read this first when picking up development. Last updated 2026-12-27. It holds the
current state only. Reference material lives in the files listed under "Map of the
docs".

charted is the AI-native BI tool that runs on your computer: get and shape data, or start from
a schema alone; build a semantic model with DAX; design interactive reports, by hand or with
Claude Code or Codex. It is a Tauri 2 app with a Rust core on DuckDB and a React UI. It opens
Power BI files (`.pbix`, `.pbit`, PBIP) and exports Power BI projects.

## Where things stand

- **Trunk.** `main` is the only trunk. Everything below is merged into it. There are no
  long-lived feature branches to pick up.
- **Version.** 1.7.0 in `Cargo.toml`. No release has been made since v1.7.0.
- **Released** (v1.7.0, 2026-10-31, Linux only: x86_64 and aarch64 tarballs): M0 to M9.
  That is the app, the Data view, reports, modelling and DAX, the query editor, Power BI
  import and export, the in-app agent, layout profiles, fonts and markdown.
- **Merged but not released** (the changelog's *Unreleased* section has it all):
  - **Mac and Windows.** A universal `.dmg` (ad-hoc signed), a Windows setup program and an
    `.msi`, from the release workflow, which installs and runs the Windows one. A macOS menu
    bar, themes, the Welcome screen, *Get data*, and AI setup.
  - **Power BI files.** `.pbix` and `.pbit` open with their data. Formatting comes across both
    ways, and an export first lists what Power BI will do differently. A report also exports
    as one template file (`.pbit`), which Power BI Desktop opens with its sample rows; real
    rows go into it only when a person says so ([powerbi.md](powerbi.md#a-template-pbit)).
  - **Start from a schema** (`crates/schema`, `crates/core/src/madeup.rs`): pasted table
    definitions become a model with made-up rows, marked as such. **Start from an idea**
    (`crates/core/src/gallery/ideas.rs`, `ui/src/ideas/`) does it from a few words, by way of a
    ready-made model or the agent.
  - **The app.** A labelled toolbar with one catalog of commands, draggable panes, zoom,
    right-click menus, a colour picker, *Show SQL*, and full export of a visual's rows.
  - **DAX.** 226 functions, FORMAT and IFERROR, tables in variables, many-to-many
    relationships ([dax-support.md](dax-support.md)).
  - **Updates and packages** (stage 6): charted looks for a newer version once a day at most
    and updates itself when told to. It is off until `tauri.conf.json` has a public key. The
    release workflow signs when the secrets are there, and also makes a `.deb`, an AppImage,
    a Homebrew cask and winget manifests.
  - **The website** in `site/`, built and checked in CI, not published.
- **Conformance.** 4,198 of the 4,200 queries agree with Power BI
  (`conformance/expected.json`: 3,550 answers of the Service, 650 of Power BI Desktop
  2.154.956.0, 27 December 2026). The other two are a quirk of Power BI's that charted doesn't
  copy (`conformance/known.json`).
- **Tests.** About 115 end-to-end tests in `ui/e2e/`, the golden and random DAX tests, and the
  conformance test. `bin/test` runs all of it.
- **What hasn't been tried.** The release workflow since 27 December (Linux packages, signing,
  the update list): run it by hand first. Windows by hand. On a Mac, everything since 24 December has run
  in a headless browser and in tests only, not in the real app. Claude Code or Codex starting
  from a schema or an idea. Any export since then in Power BI.

## What is next

The forward plan is [LAUNCH-PLAN.md](LAUNCH-PLAN.md): a staged plan to a public launch on
Mac, Windows and Linux. Its table *Where each stage stands* is the current state; section 4
has the order. In short: one session in Power BI for everything that waits for it, a run by
hand on a Mac and on Windows, signed releases, then the deep testing of stage 28.

Still open from the old plan, with their specs kept in [PLAN.md](PLAN.md):

- Many-to-many and one-to-one relationships are tested only against the interpreter
  (`crates/core/tests/relationships.rs`): the conformance model has none, and adding one
  would make every recorded answer stale. They need a model of their own.
- What Power BI hasn't been asked about the rest is listed in KNOWN-LIMITS.md under that
  name: most locales of FORMAT, among others.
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
2026-12-21. Those changes have not been run on a Mac yet. `bin/release`, `bin/install`
and `bin/checkpoint` are Linux only.

## Map of the docs

| File | What it is |
|---|---|
| [LAUNCH-PLAN.md](LAUNCH-PLAN.md) | The one forward plan: where each stage stands, the research, the stages to launch and their order. |
| [LAUNCH-IDEAS.md](LAUNCH-IDEAS.md) | The owner's ideas of 2026-12-25 (report before data, docking, brand themes, sample gallery, Fabric), what existed of each, and what was decided. The work is in the launch plan. |
| [SIGNING-SETUP.md](SIGNING-SETUP.md) | The owner's checklist: Apple and Windows signing, the updater's key, where the secrets go, and how a release is made. |
| [PLAN.md](PLAN.md) | The old plan. Superseded, but it keeps the detailed specs for M11.7 to M11.10 and M12. |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Crates, UI folders, the request flow, settled decisions, what each milestone added. |
| [GOTCHAS.md](GOTCHAS.md) | Traps by area: build, DuckDB, DAX, React, Monaco, end-to-end tests, platform. |
| [KNOWN-LIMITS.md](KNOWN-LIMITS.md) | What charted does not do yet or does differently. |
| [GAPS.md](GAPS.md) | charted against Power BI Desktop, and the backlog after M12. |
| [ROADMAP.md](ROADMAP.md) | The v1.x roadmap as it was built, and what importing real projects showed. |
| [powerbi.md](powerbi.md) | For users: what comes across on import and export. |
| [pbir-shapes.md](pbir-shapes.md) | Each shape an export writes and how it is known: drawn by Power BI, in its files, in the schema only, or a guess. |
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
- **The updater's key** (SIGNING-SETUP.md, Part 3): make it before v1.8.0. Copies released
  without it can only be replaced by hand.
- **Try the Mac and Windows builds.** Install the `.dmg` and the setup program from a workflow
  run: the sample, a PBIP import, the agent, PDF export. Note what feels wrong. On the
  Mac, also try `bin/setup`, `bin/dev` and `bin/build`.
- **Open charted's exports in Power BI Desktop.** One PBIP was refreshed there from CSV
  and Parquet, with the same headline numbers, and six `.pbit`
  templates opened with their sample rows; [pbir-shapes.md](pbir-shapes.md) has what differed.
  Still to see: a template's *Real source*, the M for Excel and Folder sources, and the M for the
  two JSON column steps.
- **Conformance runs.** Recording Power BI's answers needs the owner's Power BI sign-in
  (`bin/pbi login`). Every DAX stage ends with one.
- **Go-aheads.** Pushing, tagging and publishing need an explicit yes. The next release
  (v1.8.0, the first with Mac and Windows installers) waits for one.
- **Linux packaging, last known state (2026-10-31, not rechecked):** the AUR key was not
  yet on the owner's AUR account, so `bin/aur-publish` had not run; the omarchy-pkgs
  pull request for `charted-bin` was waiting for a maintainer.
- **Agent checks:** the Codex checkpoint (Codex was not signed in), and one terminal
  agent run end to end.
