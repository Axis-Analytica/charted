# Changelog

The format is [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/). Entries up to 1.7.0 were written
afterwards from the Git history and the docs.

## [Unreleased]

### Added

- macOS (universal `.dmg`, ad-hoc signed) and Windows (`.msi`) builds from the release
  workflow, with native title bars, the system's theme and language, and the system
  keychains. No release carries them yet.
- DAX checked against Power BI with a conformance harness, and more functions: date and
  time, statistical aggregates, math, text, information and bit functions.
- FORMAT with Power BI's format strings: the named formats, custom number formats
  (sections, scaling commas, exponents, literal text), custom date and time formats, a
  computed format string and the locale argument. The same engine formats in the
  queries and in the reference interpreter. Not yet checked against Power BI.
- IFERROR, ISERROR and ERROR. An error raised while an iterator inside IFERROR reads
  its rows is not caught and fails the visual (docs/KNOWN-LIMITS.md).
- JSON columns in the query editor: parse, expand to columns or rows, and move to a new
  table.
- A security policy, a privacy statement, a code of conduct and third-party licences.
- App themes: Pine (the new default off Omarchy), Evergreen, Harbor, Paper, Graphite,
  Ember and Orchid restyle the whole app and the reports that follow it, with a theme
  gallery that previews as you point. *Match system* follows light and dark mode.
- The sample opens on a designed *Sales overview* page, with measures that compare with
  the year before.
- Cards can show a change under the value (a second measure, up or down, good or bad),
  with the label above and the value at the start.

### Changed

- A report with no theme of its own follows the app theme. Off Omarchy that was a fixed
  dark or light palette with square corners; it is now Pine or Evergreen with round
  ones. Under Omarchy nothing changes: charted still follows the desktop.
- A visual's border shows without its background (they were tied together).
- Leaving a report page stops its queries that haven't answered yet, and saving writes
  only the files that changed.
- The documentation is reorganised: a short handoff, and separate pages for the
  architecture, traps and known limits.
- "Let the agent see data" is now stored with your user settings. Turn it on again for
  projects where you had it on.
- The agent runs in a folder in charted's state folder, not inside the project. An
  agent conversation from 1.7.0 or earlier stays visible, but a follow-up starts a new
  session with the agent.

### Fixed

- Several results now match Power BI, such as TOPN ordering, gapped DATEADD and 64-bit
  integer text.

### Security

- A crafted custom column formula could run SQL, including reading files, from a project
  or from an agent's draft that had not been applied. 1.7.0 and earlier are affected.
- A `.chartedz` bundle could plant a data cache, an agent conversation, the data access
  setting or agent hooks. Unpacking leaves these out and limits what it writes.
- Importing and exporting keep file paths inside their folders, and malformed or deeply
  nested input is refused rather than crashing charted.
- Updated `calamine`, `serde_json`, `url` and `cookie` for published advisories.

## [1.7.0] - 2026-10-31

### Added

- The agent looks at pages it builds, follows project instructions (`agent.md`), formats
  the whole report in one step and sets layer order.
- `charted mcp --project DIR`: the agent's tools with no window open.
- Fifteen bundled fonts, fonts you add, and markdown in text boxes and agent replies.

## [1.6.0] - 2026-10-31

### Added

- Layout profiles, docked and floating panes, side-by-side views and hideable buttons.
  The agent can set these too.

## [1.5.0] - 2026-10-31

### Added

- An agent inside the app (Claude Code or Codex) that builds pages and edits the model
  while you watch, with data access off by default and query changes as drafts.

## [1.4.0] - 2026-10-30

### Added

- Field parameters, calculation groups, roles with *View as*, what-if parameters, a
  theme editor and more of Power BI's theme files.

[Unreleased]: https://github.com/Axis-Analytica/charted/compare/v1.7.0...HEAD
[1.7.0]: https://github.com/Axis-Analytica/charted/compare/v1.6.0...v1.7.0
[1.6.0]: https://github.com/Axis-Analytica/charted/compare/v1.5.0...v1.6.0
[1.5.0]: https://github.com/Axis-Analytica/charted/releases/tag/v1.5.0
