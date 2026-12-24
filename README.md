# charted

**Open and edit Power BI reports on a Mac.** charted is a free, open-source report editor for
Mac, Windows and Linux. It opens Power BI files, tells you what didn't come across, and
runs on your own computer: no account, no telemetry, no server.

<!-- RETAKE ON MAC: shots 1 and 2 in docs/demos/launch-video.md -->
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="site/public/img/report-dark.webp">
  <img src="site/public/img/report-light.webp" alt="A sales report open in charted: four headline numbers, a line chart of sales by month against the year before, bars by category and region, and a table of the best-selling products">
</picture>

<sub>The sample project, with made-up data. Taken on Linux.</sub>

> **Where it stands.** The latest release, 1.7.0, is for Linux. The Mac and Windows apps
> are built and tested in CI but **not released yet**. Everything marked *(next)* below is in the
> source code and comes with that release. See the [changelog](CHANGELOG.md).

## What it does

- **Opens Power BI work:** `.pbip` projects, and `.pbix` files with the data they hold
  *(next)*.
- **Shapes data** from CSV, Excel, JSON, Parquet, SQLite and PostgreSQL in applied steps,
  each with its SQL and Power Query.
- **Models it:** relationships, roles, calculation groups, date tables, and measures in DAX.
- **Builds reports:** charts, tables, matrices, slicers, cross-filtering, drill-through,
  bookmarks and themes.
- **Works with an AI agent you already have,** such as Claude Code or Codex. You install it
  and sign in with its own program; charted never sees a password, key or token.
- **Gives it back:** exports a Power BI project, as text files that diff in git.

## Install

**Mac** and **Windows**: there is no download yet. The first `.dmg` (Apple silicon and Intel)
and `.msi` are planned for the next release. Until then, build from source (below).
They won't be signed at first, so each system will ask before it starts charted:

- **Mac:** choose *Done* on the first message, then *Open Anyway* next to charted in
  System Settings, Privacy & Security. If macOS says the app is damaged, delete it and
  download it again.
- **Windows:** choose *More info*, then *Run anyway*. If there is no *Run anyway*, leave the
  protection on and wait for the signed installer.

**Linux** (x86_64 and aarch64), on Arch, Omarchy and other systems with `pacman`:

```sh
mkdir -p ~/src/charted-bin && cd ~/src/charted-bin
curl -L -o PKGBUILD https://raw.githubusercontent.com/Axis-Analytica/charted/v1.7.0/pkgbuild/PKGBUILD-bin
makepkg -si
```

Version 1.7.0 has security problems that are fixed for the next release
([changelog](CHANGELOG.md#unreleased)): until then, open only projects from people you trust.

Other systems: tarballs and checksums are on the
[releases page](https://github.com/Axis-Analytica/charted/releases).

**From source**, on a Mac or Linux, with Rust, Node.js and pnpm:

```sh
git clone https://github.com/Axis-Analytica/charted && cd charted
bin/setup    # says what is missing, then fetches the rest
bin/dev      # builds charted and starts it
```

## What opens, and what doesn't

| Comes across | Comes in part | Doesn't |
|---|---|---|
| Tables, relationships, roles, measures | Power Query: charted runs the steps that read files and keeps the rest unchanged *(next)* | Saving a `.pbix`: it is read, never written |
| Pages, visuals, filters, slicers | Bookmarks, without showing and hiding | Custom visuals, maps, R and Python |
| Themes, and much of the formatting *(next)* | Conditional formatting, in tables and matrices only *(next)* | DirectQuery and live connections |
| The rows inside a `.pbix` *(next)* | Fonts you don't have, replaced by similar ones | Publishing and scheduled refresh |

Every import ends with a list of what was left out and what to do next.
[docs/powerbi.md](docs/powerbi.md) has the full tables.

**How it has been checked.** 3,547 of 3,550 DAX queries on a test model give the same
answer in charted and in the Power BI Service (Power BI's answers as of 3 November 2026;
[how](conformance/README.md)). charted evaluates [217 DAX functions](docs/dax-support.md),
not all of which were in those queries. No imported report has been put side by side with
Power BI yet, and nobody has opened an export in Power BI Desktop. Compare a few totals,
and keep your original.

## Known limits

- A `.pbix` that is encrypted, connected to a published model, or from before 2018 doesn't
  open.
- A table from a source charted can't read (SQL Server, SharePoint and most others) arrives
  with its columns, and with rows only when a `.pbix` held them.
- Many-to-many relationships don't filter, so numbers that cross one differ from Power BI's.
- Window functions, visual calculations, `DATATABLE` and `CROSSJOIN` are not there yet.
- Claude Code is the only agent used for real work in charted so far.

More, in plain words: [the ones to know first](docs/KNOWN-LIMITS.md#the-ones-to-know-first).

## Contributing

Power BI files that don't import well are the most useful thing you can send:
[open an import issue](https://github.com/Axis-Analytica/charted/issues/new?template=import.yml).
Bugs go in [issues](https://github.com/Axis-Analytica/charted/issues/new/choose), ideas and
questions in [Discussions](https://github.com/Axis-Analytica/charted/discussions), and
vulnerabilities [in private](SECURITY.md).

For code, start with [CONTRIBUTING.md](CONTRIBUTING.md), or [AGENTS.md](AGENTS.md) for a
coding agent. charted is a Tauri app with a Rust core on DuckDB and a React UI;
[docs/HANDOFF.md](docs/HANDOFF.md) has the state and a map of the docs, and
[docs/PRIVACY.md](docs/PRIVACY.md) what leaves your computer, and when.

## Licence

Apache-2.0: see [LICENSE](LICENSE). The sample data is made up, and released under CC0.

---

charted works with Power BI project files. It is not affiliated with or endorsed by Microsoft. Power BI is a trademark of Microsoft.
