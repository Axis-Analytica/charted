# Contributing to charted

Thanks for helping. charted is a local-first BI tool for Linux, macOS and Windows. Bug
reports, Power BI files that don't import, ideas, and code are all welcome.

- **Bugs and import problems:** [open an issue](https://github.com/Axis-Analytica/charted/issues/new/choose).
  For an import problem, the import report and a small sample project help most.
- **Ideas, questions, what you love or hate:** [Discussions](https://github.com/Axis-Analytica/charted/discussions).
- **Code:** open a pull request against `main`. For anything bigger than a fix, start a
  discussion first, so we agree on the shape before you build it.

Using a coding agent? Point it at [AGENTS.md](AGENTS.md); it has the same rules in the
form an agent needs.

## Setup

```sh
bin/setup   # wasm-bindgen, the wasm target and the UI's dependencies
. bin/env   # in each new shell: puts the toolchain on PATH
bin/dev     # the app with hot reload
```

`bin/setup` installs Rust and pnpm through [mise](https://mise.jdx.dev) when it is
there (Omarchy ships it). Without mise, install Rust with rustup, Node.js and pnpm
yourself first; on macOS you also need the Xcode command line tools. Development
happens on Linux and macOS. The scripts are bash, so on Windows use the commands CI
runs (`.github/workflows/ci.yml`).

On a shared folder without file events (a VM's host folder), run with `CHARTED_POLL=1`.

## Tests

`bin/test` runs everything CI runs: formatting, clippy, the Rust tests (including the
DAX tests against a reference implementation), the WebAssembly check, TypeScript, the i18n
catalogs, Vitest and the Playwright end-to-end tests. Run it before you open a pull
request.

Builds and tests are memory-hungry. Run them through `bin/heavy` (as `bin/test` does), so
that on a small Linux machine they queue instead of getting the terminal killed:
`bin/heavy cargo test -p charted-core`. Without systemd it just runs the command.

Focused runs:
- **Rust:** `bin/heavy cargo test -p <crate> [--test <file>] [name]`.
- **End-to-end:** `cd ui && CHROMIUM_PATH=$(command -v chromium) ../bin/heavy pnpm exec playwright test <spec>`.
  Leave `CHROMIUM_PATH` out to use Playwright's own Chromium
  (`pnpm exec playwright install chromium` once).
  The specs share one sample project, so a spec that changes it must undo the change.
- **PostgreSQL:** needs a server the tests may make databases and users on, so they are
  ignored without one. Give it as
  `CHARTED_TEST_POSTGRES=postgresql://postgres:PASSWORD@127.0.0.1:5432`, then
  `bin/heavy cargo test -p charted-core --test postgres -- --ignored` and the
  `postgres.spec.ts` end-to-end spec.

## How the code is laid out

| Path | What it is |
|---|---|
| `crates/model` | The semantic model, report types, changes and undo history |
| `crates/dax` | The DAX parser, binder, language service and catalog |
| `crates/compiler` | DAX and Power Query steps compiled to DuckDB SQL |
| `crates/core` | Projects, sessions, the request API, Power BI import |
| `crates/engine` | The DuckDB wrapper |
| `conformance/` | DAX checked against Power BI's own answers |
| `crates/tmdl`, `crates/ossie` | Power BI (TMDL, PBIR) and Apache Ossie formats |
| `crates/vertipaq` | The data inside a `.pbix`: the column store, decoded |
| `crates/xpress9` | The decoder for the data in `.pbix` files, ported from Microsoft's |
| `crates/agent` | The in-app agent's tools, control socket and runner |
| `crates/cli` | The command line, `charted mcp` and the development server |
| `src-tauri` | The desktop shell |
| `ui/` | The React UI |

[docs/HANDOFF.md](docs/HANDOFF.md) has the current state and a map of the docs,
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) has the architecture,
[docs/GOTCHAS.md](docs/GOTCHAS.md) has the traps, and
[docs/LAUNCH-PLAN.md](docs/LAUNCH-PLAN.md) has what's next.

## Conventions

- **Changes to the model go through `Change` and one commit.** That gives every edit
  undo for free; don't mutate the model anywhere else.
- **TypeScript bindings are generated.** After changing a Rust type the UI uses, run
  `bin/heavy cargo test -p <crate>` to rewrite `ui/src/bridge/generated/`. Don't edit
  those files by hand.
- **User-facing strings** go through `t()`, `tn()` or `msg()`. Add their Danish and
  Arabic translations to `i18n/*.json` at the end of each file (don't re-sort), and check
  with `node tools/i18n-strings.mjs --check`.
- **The UI isn't run through a formatter.** Match the surrounding style; lines are
  hand-wrapped at about 200 columns. Rust uses `cargo fmt`.
- **Write commit messages that say what changed and why**, in plain sentences.
- **No telemetry, ever.** The network is used only for what the user asks for,
  and for the daily look for a newer version, which sends nothing and can be turned off
  ([docs/PRIVACY.md](docs/PRIVACY.md)). Nothing may be added to that request.

## Where knowledge of Power BI comes from

Work from public sources, the files Power BI writes and tests of your own, and say which in
the code or the pull request. Contributions made with decompiled or disassembled Microsoft
code, or with notes made from it, can't be accepted. [AGENTS.md](AGENTS.md) has the details.

## Licence

charted is Apache-2.0. By contributing you agree that your contribution is licensed the
same way.
