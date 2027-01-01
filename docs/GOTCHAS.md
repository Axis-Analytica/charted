# Gotchas

Traps found the hard way, grouped by area. Each is a rule and its reason. Read the
section for the area you are about to change. The layout of the code is in
[ARCHITECTURE.md](ARCHITECTURE.md).

## Build and tooling

- **Run builds and tests through `bin/heavy`.** Cargo, Playwright and Vitest runs are
  memory-hungry (a full `bin/test` peaks at about 3 GB plus swap). On a small Linux
  machine systemd-oomd kills the largest scope, and a run started from a terminal lives
  in that terminal's scope, so the whole terminal goes. `bin/heavy CMD` runs CMD in its
  own memory-capped scope, queued behind a machine-wide lock (limits:
  `CHARTED_HEAVY_HIGH`, `CHARTED_HEAVY_MAX`, `CHARTED_HEAVY_SWAP`). Without systemd
  (macOS, CI, containers) it just runs the command. `bin/test`, `bin/build`,
  `bin/checkpoint` and `bin/wasm` wrap themselves.
- **Never `pkill -f` or `pgrep -f` with a pattern that appears in your own command
  line.** It kills the running shell. Use pid files, `pgrep -x <name>` or
  `fuser -k <port>/tcp` (Linux; on macOS `lsof -ti tcp:<port>` finds the pid).
- **Disk.** `target/` grows past 60 GB, and a full disk breaks linking. `bin/clean`
  drops the incremental caches and agent worktrees' `target/`.
- **Two binaries.** `target/debug/charted-headless` is the CLI and the development
  server. `target/debug/charted` is the desktop app, and it is stale unless you ran
  `cargo build -p charted`.
- **Release builds need `--features custom-protocol`** (`bin/build` passes it), or the
  binary still loads the UI from the Vite dev URL. `charted-cli` is a dependency
  without default features there, so release builds have no WebSocket server.
- **wasm-bindgen-cli must match the `wasm-bindgen` crate version in Cargo.lock**
  (`bin/setup` installs it). `bin/wasm` runs before Vite, the tests and checkpoints. A
  fresh clone without it fails to import `ui/src/dax/pkg`.
- **There is no formatter for the UI.** Its code is hand-wrapped at about 200 columns.
  Prettier's defaults rewrap whole files. Rust uses `cargo fmt --all`.
- **ts-rs:** annotate `u64` fields `#[ts(type = "number")]` or they become `bigint`.
  Enums with struct variants need `rename_all_fields = "camelCase"`. Two crates
  exporting the same type name overwrite each other's file; use `#[ts(rename = …)]`.
- **`rand` 0.10:** the methods live on `RngExt` (`use rand::RngExt`).
- **The jsonschema crate can't resolve `#/definitions/DecomposedTree<…>`** in
  Microsoft's bookmark schema. The PBIR test renames that definition when loading.
- **i18n.** The string checker extracts only `t("…")`, `msg("…")` and `label: "…"`,
  and unknown catalog keys fail the check. A string shown through a variable
  (`t(role.label)`) must be marked with `msg("…")` where it is defined. Undo labels
  passed to `commit("…", …)` are not extracted; wrap them in `msg()` to translate them.
- **File watching.** Shared folders (a VM's host folder, some network mounts) deliver no
  file-change events. Vite needs `CHARTED_POLL=1` there (`bin/dev` and `bin/checkpoint`
  set it on Linux when the filesystem is not a local one). Source files are polled
  every 3 s for the same reason. Any new watcher of project files needs a polling
  fallback.
- **The `notify` watcher:** watch stable parent directories once and only re-arm a
  replaced directory. Re-watching the same path races with inotify's `IN_IGNORED` and
  drops later events. Ignore `Access` events, or your own reads cause an event loop.
- **The Power BI Service allows 8 refreshes a day per dataset.** If
  `conformance/service.py` gets a 429 on refresh, delete `charted-conformance` in My
  workspace and run it again: a new dataset has a fresh allowance. `executeQueries`
  allows 120 queries a minute, so pace one-off probes (0.5 s apart) or 429s look like
  errors. A long run can be resumed: `service.py --no-publish` continues from
  `expected.json.progress`.
- **`bin/heavy` must set `CHARTED_HEAVY` on every path.** `bin/wasm`, `bin/build`,
  `bin/test` and `bin/checkpoint` re-run themselves through it until
  they see the variable. Without systemd (macOS, containers) it used to run the command
  without setting it, so the two scripts ran each other forever and `bin/dev` hung.
- **macOS drops `DYLD_*` variables when `/bin/bash` starts**, so one can't be passed
  through `bin/heavy` or any bash script; export it inside the script. `cargo test`
  needs none (cargo supplies the library path), but a test binary run directly does.
- **Building on macOS rewrites `src-tauri/gen/schemas/`** (`acl-manifests.json` changes
  and `macOS-schema.json` appears). Don't commit those by accident.

## DuckDB

- **Reading SQL takes 200 to 400 times the memory of its text**, and DuckDB's `memory_limit` doesn't
  count it. SQL built from a formula, a query or a table goes through `db::fits` before DuckDB sees it.
- **One file, one database.** DuckDB lets one process open a file twice, and the two then write over
  each other: the file can't be read later (`field id mismatch, expected: 100`), or gives wrong rows.
  `Database::open` joins a file that is open and waits for one that is closing. Open files only
  through it, and hold a `Conn`, never a bare `Connection` cloned from one: a query that outlives its
  project keeps the file open.
- **DuckDB is linked as the official prebuilt library** (`charted-engine` feature
  `duckdb-download`, the default). The bundled C++ build takes hours on a small
  machine, and its plain `bundled` feature omits Parquet and JSON. Binaries find the
  library through rpaths in `.cargo/config.toml`. The Linux package installs
  `libduckdb.so` to `/usr/lib/charted/`.
- **Test binaries live in `target/debug/deps`, away from the app's rpath.** On macOS
  and Windows CI points the loader at the library (`DYLD_FALLBACK_LIBRARY_PATH`, or
  `PATH` on Windows) before `cargo test`.
- **Never let the process exit while a DuckDB query runs on another thread.** `exit()`
  runs libduckdb's static destructors, and a query still binding then calls into freed
  memory (SIGBUS or SIGSEGV). The app calls `charted_core::api::shutdown` on
  `RunEvent::Exit`: no new data jobs, running ones interrupted and waited for. Any new
  binary that runs queries on threads must do the same.
- **One interrupt does not stop a query.** DuckDB clears the interrupt flag when a
  statement starts, so an interrupt that lands while the query is still being prepared is
  lost and the query runs to its end. Repeat it until the query has returned, as
  `RunningQuery::stop` and `shutdown` in `crates/core/src/api.rs` do.
- **Behaviour the DAX work relies on** is asserted in
  `crates/engine/tests/duckdb_behaviour.rs`:
  - `TRY(CAST('a' AS INT))` and bad dates give NULL. `TRY(error('x'))` is refused at
    bind time ("TRY can not be used in combination with a volatile function"), and so
    is a TRY around a scalar subquery. Under IFERROR and ISERROR the compiler writes
    `error(…)` as a cast that fails (`RAISE` in `visual.rs`) and computes subqueries
    outside the TRY (`try_sql`). An error in a CTE (an iterator's rows) can't be caught.
  - FORMAT in SQL is a scalar function from `charted_engine::Database::open`. A
    connection opened any other way doesn't have it.
  - `ieee_floating_point_ops` is on by default: `1/0` is `inf`, `-1.0/0` is `-inf`,
    and `0.0/0`, `sqrt(-1)` and `ln(-1)` are NaN. Integer `//` by zero errors.
  - NaN prints as `nan` on arm and macOS and as `-nan` on x86_64 Linux and Windows.
    Accept both spellings in tests.
  - `now()`, `current_timestamp` and `current_date` work with extension autoload off.
  - The workspace `duckdb` dependency has the `vscalar` and `vscalar-arrow` features.
    An arrow UDF registered on the main connection is seen by every `try_clone()` of
    it, but not by another database. Register once in `Db::open`.
  - `quantile_cont` doesn't accept a list; use `list_aggregate(l, 'quantile_cont', k)`.
- **SQL dialect:** DuckDB 2.0 rejects `x -> f(x)` lambdas; write `lambda x: f(x)`.
  `COLUMNS(*)` is not allowed in a window's PARTITION BY (remove duplicates uses
  `GROUP BY ALL`), and in WHERE it expands with AND (blank rows use
  `concat_ws('', *COLUMNS(*))`). `/` is float division; use `//` for integers.
- **`'2.5'::BIGINT` rounds to 3.** Type detection checks a value is integral before
  calling it whole.
- **Row order.** Steps that depend on it (remove top rows, promote headers, fill down,
  index, remove duplicates) number rows with `row_number() OVER ()`, which follows file
  order.
- **CSV detection** (`sources::detect_csv`):
  - UTF-16 is found by its BOM, Western European text by invalid UTF-8.
  - The decimal comma is detected only in semicolon files with no decimal points.
  - Ragged bodies get `null_padding` and `parallel = false`. Padding every file breaks
    DuckDB's title-row skipping, and it can't combine with quoted line breaks when
    parallel.
  - Whole-file typing (`sample_size = -1`) is only a retry after a conversion error; it
    is 20 times slower on large files.
- **Web files** (`https://` paths) need the httpfs extension, behind the same consent
  as SQLite and PostgreSQL. Import doesn't load them; the first Refresh asks.
- **PostgreSQL** (`postgres.rs`):
  - DuckDB's extension remembers a table's columns from its first use. After a column
    changed type on the server it read the new bytes as the old type: wrong values, no
    error. `postgres::prepare` clears that memory before every use; keep it so.
  - It gives `money` and every domain as text. `read_as` turns them into numbers and dates,
    in the select list `Ctx::sheets` carries to the compiler.
  - Casts on a column stop its filters from running on the server. That is why `infinity`
    dates are blanked around the finished query (`finite_dates`), not at the source.
  - The errors are recognised by libpq's and the server's English words. A server set to
    another language gets the general message, with its own words in it.
  - Tests: `CHARTED_TEST_POSTGRES=postgresql://postgres:PASSWORD@127.0.0.1:5432` with
    `cargo test -p charted-core --test postgres -- --ignored`, or Playwright's
    `postgres.spec.ts`. Only on a server they may make databases and users on. Set
    `CHARTED_PASSWORDS=memory` to keep a run of charted away from the keyring.
- **Arrow JS decodes DECIMAL poorly.** `Session::preview` casts DECIMAL and HUGEINT to
  DOUBLE for display only. Do the same in any display query.
- **Tags of data jobs are shared by the whole process**, not by one `App`. Tests in one
  binary that cancel by tag need tags of their own, or they stop each other's queries.
- **Locks.** The project lock is per process, and DuckDB allows one writer. A running
  `charted-headless serve` that opened a project makes `charted open` of it fail with
  "already open", and the command line cannot open a project the app has open. Tests
  that call the CLI close the `App` first.

## DAX compiler

- **SQL that is pasted where a value is used doubles at every step.** Arithmetic writes its
  operands twice, so 14 variables that build on one another once came to about 290 MB of SQL and
  took a computer with 24 GB down. `Compiler::scalar` makes a CTE (`once…`) of any value over
  `SHARED_SQL`; keep new lowering behind it. To try a change to it, set `SHARED_SQL` to 60 and run the
  formula suites: only two may fail, on the wording of an error (a shared value says "A part of this
  formula can't be worked out").
- **DuckDB can lose an error.** It takes an expression with no type of its own (`error(…)`, a CASE of
  NULLs) for NULL in `coalesce(…, 0)` and as an argument, and doesn't look at the second argument of
  `*`, `/` or `power` on a row where the first is NULL. Hence the lambdas in `RAISE` and `binary_sql`.
- **Change the SQL compiler and the interpreter together.** The reference interpreter
  pins the semantics for the random tests. Run a long differential run before
  committing (`CHARTED_DAX_CASES=3000 bin/heavy cargo test -p charted-core --test
  dax_golden random`).
- **Power BI is the final word.** When Power BI disagrees with the interpreter, fix the
  interpreter first, then the SQL. A difference that has to wait goes in
  `conformance/known.json` with its reason. That file should only shrink.
- **After changing a golden measure or the fixture**
  (`crates/core/tests/golden/mod.rs`), run
  `CHARTED_UPDATE_CONFORMANCE=1 bin/heavy cargo test -p charted-core --test conformance`,
  or `conformance_files_are_current` fails. The changed queries then report as needing
  a new run against Power BI.
- **Adding a plain function** (one of its arguments alone: no filter context, no
  tables) goes through the `library!` table in `crates/dax/src/library.rs`: name,
  argument kinds and return type.
  - Check its blank, rounding and error behaviour against the Power BI Service first.
    The argument kinds follow what it answered.
  - The build then fails until there is an arm in `lib_template`
    (`crates/compiler/src/visual.rs`), `lib_fn` (`interp.rs`) and `lib` (`ossie.rs`;
    return None when there is no portable SQL).
  - `lib_template` may use an argument several times. `lib_sql` computes it once
    through `list_transform([struct_pack(a0 := …)], lambda _l: …)[1]`.
  - Its placeholders are `\u{2}libN\u{2}`, because `\u{1}N\u{1}` already stands for
    measure CTE values.
  - Remove the name from `KNOWN` in `bind.rs`. The catalog test fails on duplicates.
  - Add a golden measure, regenerate the conformance files, regenerate
    `docs/dax-support.md` (`CHARTED_UPDATE_DOCS=1 bin/heavy cargo test -p charted-dax`)
    and rebuild the editor's wasm (`bin/wasm`).
- **Dates and date-times.** The SQL compiler types expressions (`ValueType::Date` is
  DATE, `DateTime` is TIMESTAMP). The interpreter has no types: dates are ISO text
  there, and `Interp::dated` decides from the expression whether `+` or `-` is date
  arithmetic (a blank date plus 3 is 1900-01-02 in Power BI, so it can't be decided
  from the values). Keep `dated` in step with the SQL typing when adding date
  functions. Both engines add in whole microseconds since 1899-12-30. Tests fix NOW
  and TODAY with `charted_compiler::clock::fix`.
- **A SQL date set is computed even in SWITCH or IF branches that aren't taken.** An
  error that belongs to a date shift (a gapped DATEADD) is therefore raised by the
  CALCULATE that uses the shift, so an untaken branch stays quiet.
- **Table variables** are bound again as their definition where the context is the one that
  defines them (`Binder::table_var`), which keeps the simpler SQL, and are read by name
  (`Bound::LetTable`, `TableExpr::Var`) in any other. Anything that binds an expression in a
  changed context must go through `Binder::nested`, or a variable in it is evaluated in the
  wrong one.
- **A frame's keys must tell its rows apart.** Aggregates over an inner frame are grouped by
  them. Rows without a key column, of only new columns, or alike in every column need
  `RowBinding::apart`; without it their totals double.
- **CALCULATE uses its rows up.** Its expression can read the current rows (`spent`) but they
  don't become filters again, or `CALCULATE ( [m], ALL ( T[c] ) )` in a row would give the
  row's value.
- **Filters hold columns, not tables.** Take one off with `take_off`, never by dropping the
  whole filter: the other columns stay. A `CFilter` of `FILTER ( T, condition )` is only the
  condition while the context it was read in lasts; `settle` computes its rows once a key or
  filter of that context is gone. New code that removes keys or filters must end with it.
- **A graph hop is not always a lookup.** `Reach::with` is where filters come from,
  `Reach::expanded` what a row has one row of (RELATED, ALL ( T )), `Reach::secured` where
  role filters come from. Many-to-many hops are only in the first and the last.
- **What Power BI does, and charted matches.** Probe before assuming otherwise:
  - Result rows are every combination of the grouped columns' values (existing ones
    within a table, crossed between tables), minus rows where every value is blank.
  - Text functions give blank for blank text. MOD by zero, `LEFT ( x, -1 )`,
    `MID ( x, 0, … )`, `DATE ( y, m, 0 )` and years past 9999 are errors. Whole-number
    arguments round (`RIGHT ( "abc", 1.9 )` is "bc"). Two-value MAX and MIN return the
    blank when it wins.
  - Numbers become text with 15 significant digits
    (`charted_dax::format::general_number`), rounded from the exact decimal of the
    double. Whole-number literals and `+`, `-`, `*` of them stay 64-bit integers, so
    their text is the full decimal.
  - `1/0` is Infinity, `-1/0` is -Infinity, `0/0` and `0/BLANK()` are NaN, and
    `BLANK()/0` is blank. DIVIDE still gives blank. Comparisons with NaN are false
    (only `<>` holds). SUMX propagates NaN. ROUND and INT of Infinity are errors.
  - LOOKUPVALUE ignores every filter and searches only real rows with strict
    equality: blank matches a blank cell, not "" or 0, and never the blank row.
  - Context transition filters the row's expanded table: a Targets row also filters
    Date and Store to the related rows, replacing their filters. Whole rows as a CALCULATE
    filter do the same (`Lookups` in `visual.rs`), and all columns of those tables then count
    as filtered (`Ctx::expanded`).
  - FIRSTNONBLANK and LASTNONBLANK pass over the column's blank value.
  - IFERROR and ISERROR take Infinity and NaN for errors, and don't catch a date shift over a
    selection with gaps, or an error raised while an iterator reads its rows.
  - FORMAT writes TRUE as -1 under a number format, keeps the decimal point of `#.##`, ignores
    commas after it, and reads `mm:ss` as month and seconds. A visual's own format string
    is another matter (`ui/src/format`).
  - `VALUES ( table )`, `ALL ( table )` and `ALLSELECTED ( table )` include the blank
    row. The table itself and `DISTINCT ( table )` don't.
  - MEDIAN and PERCENTILE leave out a column's blanks. MEDIANX and PERCENTILEX keep blanks in
    the sorted list, first, also those of a column. STDEV, VAR, GEOMEAN, PRODUCT and AVERAGEA ignore blanks. STDEV.S and
    VAR.S of a single value are NaN, of none blank.
  - Math functions: a blank first argument is 0, and a result of 0 is then blank
    (`ArgKind::NumBlank`), so `SQRT ( BLANK () )` is blank but `EXP ( BLANK () )` is 1.
    `LN ( BLANK () )` is -Infinity where `LN ( 0 )` is an error. GCD and LCM round
    their arguments. MIN and MAX of numbers with a NaN are NaN, of NaNs alone blank.
    The SQL and the interpreter use the same formulas so that they agree exactly.
  - DATEADD and SAMEPERIODLASTYEAR move the visible range, not each date. A range that
    ends on a month end and has more than one date extends to the target month's last
    day. A selection with gaps is an error. A DATESINPERIOD anchor before the column's
    first date starts at that date. A row of a marked date table in an iterator
    replaces every filter on the table.
  - TOPN sorts a blank number between zero and the negatives. *Top 2 Products Qty* by month
    in 2025 is the sum of every product in Power BI: a quirk of SUMX over TOPN there, not a
    rule of TOPN (`known.json`). A rule was once made of it, and gave wrong top lists.
  - CONCATENATEX with no order follows the text column's storage order: a blank
    stored in the column first, then first appearance, and a relationship-only blank
    last. An order expression's sort starts from that order but moves ties once there
    are eight rows or more: Power BI uses an unstable quicksort, reproduced in
    `crates/dax/src/ties.rs` for the interpreter and the SQL (`dax_concat_sorted`).
    Seen in Power BI: up to nine values of one text column, ordered by a measure,
    descending. Longer lists and ascending order are assumed to work alike.
- **Reserved names.** Power BI refuses an unquoted table named like one of its
  reserved functions (`Date[Date]`) and a variable with such a name (`VAR all`). The
  parser refuses those variables (`RESERVED_VARS`), and the PBIP export quotes those
  table names (`charted_dax::lexer::quote_tables`). Power BI also refuses variables named like
  words of MDX (`top`, `key`, `ytd`, `name`) or with letters outside a to z. charted computes
  those, warns in the editor and names them in the export report (`varnames.rs`).
- **A date table's date column must be `isKey` in the export,** or Power BI ignores
  the marking.

## Power BI files

- TMDL expressions are read as raw lines. The text after `… =` is everything indented two
  levels deeper than the object, or between ``` lines; `///`, `annotation` and the like
  inside it are M or DAX, not TMDL. `parse_tree` used to trim every line, which changed
  M with spaces that matter.
- An expression on the `=` line can be mistaken for the start of a longer one when it
  ends in `=` or in ```. `kept::expression` puts those on lines of their own.
- M can end in a `//` comment, so whatever wraps it (`let Source = (…)`) closes on a new
  line.
- `Source::PowerQuery` holds M that can't be loaded again. Refresh and Apply must not
  replace its table's rows; `load_into_model` skips it, and `query_sql` treats a missing
  snapshot as no rows so that a project still opens.
- Power BI knows a table's query by the table's name. Anything that names queries in an
  export goes through `charted_tmdl::exported_names`.
- Kept queries carry no `chartedQuery` annotation in an export: their M is the truth.
  When a query charted runs reads one, `chartedQueryId` keeps the link.
- **Read `.pbix` files through `charted-pbix` only.** It checks every size, count and
  offset from the file against `Limits`. Never open `SecurityBindings` or the Power Query
  package's permission bindings, and never put a path from the backup's log in an error or
  a log line: it has the author's Windows user name.
- **Never query the metadata database by a name from the file without
  `Metadata::has`.** Only plain tables count. A view or a virtual table would run what the
  file says. `DataSource` is left out on purpose: it can hold credentials.
- **The unpacked model has no name on disk where the system allows it**, so nothing stays
  behind after a crash. It goes to the projects folder, not `/tmp`, which is often memory.
- **A `.pbix` read by hand: names repeat.** A copied page keeps its visuals' names, so the
  same id is on several pages. `parts::Ids` gives each its own; look visuals up through it
  when reading bookmarks.
- **Never touch a network path an imported file names.** On Windows even `exists()` on
  `\\server\share` contacts the server and offers it the user's sign-in. `sources::is_held`
  says which queries wait: a path `steps::is_network_path` recognises that
  `sources::Network` doesn't allow for the project. Import, `Session::open`, the source
  watcher, previews and `charted check` skip those; Locate or Refresh allows them. New
  code that opens a query's file by itself must ask `is_held` first.
- **Nothing in a project's folder is evidence of what the user did here**, `.cache`
  included: it can come from someone else. That is why `Network` lives in the state folder,
  and why `open_cache` throws away a database that holds a view or a macro.
- **Snapshots are read from the project's folder only.** `steps::is_project_path` refuses
  anything but a plain relative path, on every system alike, and `sources::has_snapshot`
  also follows links. Don't pass a snapshot to `resolve_path`.
- **`Manifest.stored` says whose rows a table has.** While a table is in it, its rows are
  the `.pbix`'s; `stored::stand_in` gives the queries to read meanwhile. A load that
  succeeds removes the entry. Marks (DuckDB comments) on the table and its calculated
  columns tell a cache with stored values from one with newer ones.
- **DuckDB has no table without columns, and Power BI does** (for measures). Load queries
  through `session::fill`, which gives such a table the column `__no_columns`.
- **Positions inside a visual group are relative to the group**, in both report formats.
- **Newer `.pbix` files keep a column in one `.idfx`**, with no `.idfmeta` name in the
  metadata: `charted_vertipaq::split_idfx` gives the two parts. A column that can't be read
  is imported as nulls, so a layout charted doesn't know looks like a file without data.
- **Visuals on a page can share a `z`.** Power BI then draws from the top of the page down,
  and from left to right. `page_visuals` gives each a layer of its own.
- **A drill-through field can have a value**, which filters its page until something is
  drilled to it. charted has it as a page filter on that field; `visualq` leaves it out
  when the field is drilled to, and the export writes the two as one filter.
- **The marks for text with a look of its own are read in two places** that must agree:
  `parseInline` in `ui/src/kit/Markdown.tsx` and `inline_runs` in
  `crates/tmdl/src/pbir/text.rs`. The heading sizes too (`HEADINGS` in both, and
  `report.css`).
- **Whether a chart's axis is a scale is decided twice**: `is_continuous` in
  `crates/core/src/visualq.rs` (the order) and `continuousAxis` in `ui/src/state/drill.ts`
  (labels, and what sorting does).
- **A measure's data category is in its `extras`** (`powerbi.dataCategory`, as Ossie
  documents have it): use `Measure::data_category`.
- **A template's TMSL is made from the TMDL text** (`charted_tmdl::tmsl`), so the two can't
  drift. A line the TMDL writer learns to write that TMSL has another shape for fails there
  with "a line that isn't known", or in the tests, which read both back
  (`crates/tmdl/tests/both`).
- **A query that says its rows are made up doesn't prove it.** The cache database keeps a table
  as it was last loaded, also when the change of its query was never saved. The template export
  compares the table with the query's files (`is_so` in `crates/core/src/pbit.rs`), and counts
  it as real when they differ.
- **Rows can be in a query's text**, in M, or in charted's own note on a query (`chartedQuery`),
  and not only in its table. `rows_left` looks through the finished model for all three; a new
  place for rows has to be added there and to `nothing_with_rows_gets_past_the_last_look`.
- **Words for formatting come from Microsoft's theme schema**, never from Power BI's menus:
  the two differ (`Fit` is "Stretch" in the menu, `Normal` is "Fit", `Data` is "Data
  value"), and case matters (`Left` in tables, `left` in titles). A wrong one imports
  without complaint. `crates/tmdl/schema/theme/visuals.json` has the words, and
  `tests/export_check.rs` checks every one an export writes.
- **A name in the schema can still do nothing.** [pbir-shapes.md](pbir-shapes.md) has where
  each shape an export writes was seen, and what was tried and does nothing. Look there first,
  and add a row for a new one.
- **A table in Power BI has less room and more colours than here.** Of its visual's width 22
  pixels aren't for columns, and headers, rows and totals always have a colour, so an export
  narrows the one and says the other (`narrower` in `pbir/fields.rs`, `ground` in
  `pbir/drawn.rs`).
- **What an export says because of the data goes stale with it.** Units, decimals and the rows
  of small charts come from `crates/core/src/shown.rs`, and `pbir/seen.rs` says as few of them
  as it can. Tests that export without data don't see them.
- **The conformance project is an export of an empty report**, and its files' hash decides
  whether the recorded answers hold. Something new in every report's files makes all of them
  stale: write it only where there are visuals.
- **Which entry of an object a property is in matters.** A button's `show` counts only in the
  entry without a selector, its colours in one for a state; a line's colour only in one for
  its measure.
- **A new setting or visual must be exported or named.** `tests/export_check.rs` tries all of
  the registry's and fails for one that is neither: give it a row in `ROWS`
  (`pbir/format.rs`), or a line in `LOST` (`pbir/check.rs`) with its translations. It also
  counts them, and `docs/powerbi.md` has the count.
- **An export says charted's defaults only on visuals made in charted** (`pbir/drawn.rs`),
  which it tells by their ids: UUIDs, where an import keeps Power BI's names. Don't give an
  imported visual a UUID, or a new one another kind of id.
- **Never commit a sample or anything from one.** Tests make their files in code
  (`crates/pbix/tests/common`).

## UI and React

- **A toast that repeats one on screen replaces it** (`ui/src/state/toasts.ts`: same
  kind, title and detail). Error toasts stay until dismissed, so the same refusal
  twice used to stack. A test that expects two identical toasts will find one.
- **Search boxes use `SearchInput`** (`ui/src/kit/misc.tsx`), which turns the system's
  typing help off (completion, correction, capitals, spelling). A plain `<input>` gets
  macOS's inline suggestion bubble under it, over the list being searched.
- **Times in words follow the app's language,** not the format locale: use
  `relativeTime` from `ui/src/i18n`. `env.language.formatLocale` is the region numbers
  and dates are written for, and can be another language than the app's (Arabic chosen
  for charted on an English-region Mac showed "minutes ago 4").

- **A visual's query stops when nobody waits for it.** Results are shared by key
  (`ui/src/report/data.ts`), and `inflight.ts` counts who is waiting: when the last view
  goes away before the answer (a page or the report view was left), it sends
  `DataRequest::Cancel` for the visual's tags. Anything new that reads a visual's data
  should go through `useVisualData`, or its queries run on after their page is gone and
  slow the commits that write to the database.
- **Edits that depend on current state go through `useApp().edit(label, model =>
  changes)`,** not `commit`. It queues behind earlier edits and builds from the latest
  model. With plain `commit`, ticking two fields quickly lost the first one.
- **A zustand selector must return stable references** (a shared empty array, not a
  new one), or React re-renders forever.
- **A hook keyed on an object built during render loops forever** if the object gets a
  fresh random id each render. Build such objects with `useMemo` and stable ids.
  `m5.spec.ts` fails on "Maximum update depth exceeded".
- **React StrictMode double-mounts in development.** Effects run, clean up and run
  again with the same memoised objects. Anything closed in a cleanup must be
  reopenable (`BlockCache.open`).
- **The sample's ids are deterministic,** so two sample projects share table ids. Key
  per-table UI by project path too.
- **The snapshot's `path` is the project's `.charted` file,** not its folder
  (`projectDir()` in `ui/src/query/NewSource.tsx`). Split paths on both `/` and `\`.
- **Layout:** use flex columns, not grid row templates, for containers with optional
  children (banners), or rows shift and the main area collapses.
- **A control that stops `keydown` from bubbling hides the key from a bubble-phase
  window listener.** Most text inputs here do (`onKeyDown={(e) => e.stopPropagation()}`),
  and so does the DAX editor's host. Until stage 5 the app's shortcuts were all
  bubble-phase, so Ctrl+S did nothing there, and on a Mac ⌘Q fell through to the menu
  bar and quit without asking. Shortcuts that must work from any focus are `global`
  and run in the capture phase (`ui/src/app/shortcuts.ts`). A capture-phase shortcut
  runs before the control and ends the event, so don't make a key `global` if a text
  field or the editor needs it (Ctrl+Z, Ctrl+A, Enter, Escape, arrows).
- **Keyboard handlers that `preventDefault` on plain arrows** swallow global shortcuts
  such as `Alt+ArrowDown`. Let modified keys through.
- **A spread `DOMRect` is empty.** Its numbers are getters on the prototype, so
  `{ ...el.getBoundingClientRect(), left: 0 }` has only `left`. Copy the fields.
- **A pane can be open and hidden**, behind another tab. All tabs of a place stay mounted
  so that searches, drafts and scrolling survive. Ask `paneInView`, not the pane's place.
- **Pointer drags on canvases must `preventDefault` on pointerdown,** and the area
  needs `user-select: none`. Otherwise a text selection left by an earlier drag turns
  the next drag into a native drag, which fires `pointercancel`.
- **Moveable takes any movement for a drag.** One pixel between press and release and it
  swallows the click that follows. `useSteadyClicks` (`report/steady.ts`) keeps movements
  under four pixels from it and from the marquee.
- **Moveable must live inside the scaled `.page`** with `zoom={1 / scale}`, and needs
  `updateRect()` after positions change through the model. Its `bounds` option
  misbehaves under the transform, so positions are clamped when committed.
- **Charts under the zoomed canvas** render with `devicePixelRatio × scale` and are
  remounted on zoom changes, to stay sharp. So they are when `devicePixelRatio` changes
  (the size of the interface, another screen): `useScreenRatio`. WebKit tells of a page zoom
  by a `resize` only: a `(resolution: …)` media query doesn't change there.
- **WebKit on a Mac draws a layer of its own at the screen's pixels, before any transform.**
  A page under `transform: scale(4)` becomes such a layer as soon as something on it is one
  (a canvas, a scrolling list, Moveable's frame, a fade), and is then a stretched picture.
  So there a page over 100% is laid out at its size (`layoutScale` in `report/scale.ts`):
  visuals' frames are multiplied, what is in them has CSS `zoom`, and the transform only
  covers the steps of a pinch. `?layout=zoom` turns it on in any browser. In CSS, a length
  on `.page` or `.visual` itself needs `* var(--laid)`; anything inside a visual doesn't.
  Screenshots by Playwright's WebKit are drawn afresh and look sharp either way.
- **Two scroll bars that only need each other stay.** Each takes the room that makes the
  other necessary, and an element's own padding counts as something to scroll to. Tables
  and matrices go in a `TableBox`, which decides the bars itself (`visuals/tableFit.ts`).
  `e2e/gallerybars.spec.ts` runs with bars that take room.
- **elkjs:** don't import `elk.bundled.js` inside your own worker; it detects the
  worker scope and installs its own message handler. Use `elk-api.js` with
  `workerFactory: () => new Worker(elkWorkerUrl)`.
- **Glide Data Grid 6.0.3 declares React 18 as its newest peer.** It works with
  React 19.
- **In a table or matrix, `.table-visual th button` styles apply to every button in a
  header cell.** Scope new buttons more specifically.
- **A slicer's list draws only the rows in view** (`report/visuals/windowing.ts`), so
  its rows must all be one height, and a test can't count rows to count values: the
  listbox says how many it holds and how many are chosen (`data-count`,
  `data-chosen`), and each option its place (`aria-posinset`, `aria-setsize`). Look
  membership up in a `Set`: scanning the selection once per row made a redraw of
  thousands of chosen values take seconds.
- **A pinch on a trackpad is a wheel event with `ctrlKey`** in Chromium and WebView2, and
  `gesturestart`/`gesturechange` in WebKit on a Mac. The wheel listener must not be
  passive, or the web view zooms the window.
- **Scroll bars appear just after a zoom** and make the canvas smaller, so the point that
  was kept still has to be kept once more. Headless Chromium hides scroll bars: to see
  it, pass `ignoreDefaultArgs: ["--hide-scrollbars"]`.
- **A click on the canvas must take the keyboard off the page tabs**, or Delete deletes
  the page instead of the visual.
- **A menu inside the page is scaled with it.** `ContextMenu` is drawn on the body.
- **A request's round trip, timed in the browser, includes the page's own work.** The
  answer waits until the main thread is free, so a slow redraw looks like a slow core
  (a slicer's 40 ms commit read as 4 to 9 s). Time the core in the core
  (`crates/core/tests/large_slicer.rs` prints its timings).

## Monaco

- **Imports use the export map:** `monaco-editor/editor/editor.api` and
  `monaco-editor/editor/editor.worker?worker`.
- **The bare API has no editor features.** Import
  `monaco-editor/features/<name>/register` for each (see `ui/src/dax/monaco.ts`). The
  suggest widget also needs
  `monaco-editor/editor/contrib/suggest/browser/suggestController`; no feature module
  imports it.
- **Create editors with `editContext: false`.** WebKitGTK has no EditContext, and
  Chromium's EditContext input breaks Playwright's `fill`.
- **In tests, set a formula like a paste.** Typed text mixes with the editor's bracket
  closing and starting text.

## End-to-end tests

- **The specs share one sample project and one server.** A spec that changes the
  project must undo the change, or later specs must avoid what it touches. Don't assume
  page names: earlier specs rename and add pages. The layout persists too, so specs
  that open panes close them in `afterEach`. Filters starts behind the Visualizations
  tab: `paneTab` (`e2e/sample.ts`) brings it forward, and Visualizations back after.
- **Wait for the data, never retry on Linux.** Flakes have always been a read before
  the data arrived: wait for the chart's data, the table's numbers or the slicer's
  results. On CI's slower macOS and Windows machines a failing test gets one retry
  (`CHARTED_E2E_RETRIES`); Linux stays strict.
- **A retry runs in the project the failed try left.** Two pages can't have one name, so a
  spec that names a page uses `newPage` of `e2e/sample.ts`, which takes the old one away
  first. A request the core took two seconds or more for is in the log (`[WebServer] a commit
  request took…`).
- **Presses can be lost to settling focus** on slow machines (Ctrl+Z, Ctrl+F, a save).
  Use the button where there is one, or press again once the view is ready.
- **Playwright runs `target/debug/charted-headless` as built.** After changing Rust, or
  adding a `Request` variant, run `bin/heavy cargo build -p charted-cli` before running
  one spec on its own, or the UI gets "unknown variant". `bin/test` builds it.
- **Start Vite with `node node_modules/vite/bin/vite.js`, not `npx vite`.** In
  Playwright's `webServer`, npx's shim resolved to a path that doesn't exist on CI's
  Windows machines, and the server never started.
- **The core is started by `ui/e2e/server.mjs`,** a node script, not POSIX shell, so it
  runs on Windows. It makes a throwaway home, documents and state folder. On Linux the
  home holds a copy of the desktop's Omarchy theme, so a test can rewrite `colors.toml`
  and watch the UI follow; that test runs on Linux only.
- **The gallery's samples** (`crates/core/src/gallery`) may use only what Power BI shows the
  same: `tests/gallery.rs` wants an empty export report of each. Titles that state a fact are
  checked against the data there too, so changing a generator can fail them. After a change,
  take the pictures again: `tools/gallery-pictures.mjs`. A page is drawn for a sample and for
  a template (`For`): titles, names and colours about the made-up company are for the first.
- **Made-up rows depend on the month** (`rows::last_day`), so a template's numbers can be
  fine today and not in February. `madeup::on_day` makes them as of another day; the bands in
  `tests/gallery.rs` hold for several. Numbers that are compared are tied together in
  `crates/schema/src/rows/agree.rs`, by name and relationship, never by sample.
  `CHARTED_SHOW_GALLERY=1` prints what every visual of a sample and of its template gets.
- **The sample opens on its designed page** (*Sales overview*: twelve visuals, sixteen
  queries), and the specs build on the blank page after it. Drawing the overview at
  every start of every test cost seconds each on CI's slower machines and starved the
  commits that followed, so the test server starts reports on their second page
  (`VITE_CHARTED_START_PAGE=2` in `ui/playwright.config.ts`; `?page=2` in the address
  does the same when developing). A spec about the overview clicks its tab
  (`overviewPage` in `ui/e2e/sample.ts`); `workPage` goes back. Match page tabs with
  `exact: true`: "Overview" is also the end of "Sales overview".
- **The app theme is per server, not per project,** so it outlives a spec.
  `appthemes.spec.ts` puts the default back in `afterEach`. On a machine without
  Omarchy the specs run in Pine; `m4.spec.ts` writes an Omarchy theme for one test and
  removes it again.
- **Glide's off-screen accessibility table is not rendered,** so tests cannot read grid
  cells from the DOM. Read values through Copy (clipboard permission is granted) and
  open column menus with `Alt+↓`.
- **Click chart marks through the chart.** Every ECharts container carries its instance
  as `.chart`, so a test can `convertToPixel` a data point (multiply by the canvas
  zoom: bounding width ÷ offsetWidth).
- **Drag and drop:** `locator.dragTo` works, but drops land after the commit round
  trip, so assert with auto-waiting expectations. Controlled checkboxes that commit to
  the core change after a round trip: use `click()`, not `check()`.
- **Shortcuts in specs use `ControlOrMeta`,** so they press ⌘ on macOS. Read files
  allowing for Windows line endings.
- **A spec that runs before `m0`** (`fromschema.spec.ts`, `jsoncolumns.spec.ts`, by name order) makes its own
  project, then closes and forgets it.
- **Kill a stray server with `fuser -k 7420/tcp`** (the development port; Playwright
  uses 7421 and 1421) before opening the same project in the desktop app.

## Platform

- **An edit must not wait for the disk.** A flush took a tenth of a second here and up to
  0.6 s on a quiet Mac, with the app locked, so the recovery file is written on a thread of
  its own (`crates/core/src/autosave.rs`). Read or delete it only through that.
- **The number of flushes decides how long a write takes, not its size.** On a disk image on
  an external disk one flush took from 0.1 s to 6 s while other programs wrote, and an
  `F_BARRIERFSYNC` as long as an `F_FULLFSYNC`. Write files first and flush them together
  (`atomic::flush`); never call `sync_all` or `atomic::write` in a loop.
- **A project's files are only written by `Project::save` and `Session::save`** (`saving.rs`).
  A file written past them isn't in the journal, so a crash can leave it newer or older than
  the rest. `saving/tests.rs` stops a save at every step; a new step needs to go through its
  `Disk`, or those tests don't see it.
- **What kept a file from being written has one set of words**, in a save, an export and a
  template: `atomic::explain` and `remedy` in English, `ui/src/app/fileTrouble.ts` in the
  user's language, by the codes of `atomic::trouble`. Don't write such a message anew.
- **Nothing may hold the app's lock and wait for its turn on the disk** while the work it waits
  for needs the lock to end. `api::handle` lets go of the lock first; a save leaves its outcome
  in the session for whoever has the lock (`Session::end_save`).
- **Tauri's default macOS menu exits behind the app's back.** Its Quit item calls
  `terminate:`, which ends the process without `CloseRequested` or `ExitRequested`, so
  ⌘Q with unsaved changes just quit whenever the page had not taken the key. Never add
  `PredefinedMenuItem::quit` or `close_window`: charted's menu has its own Quit item,
  which goes through `QuitGuard` (`crates/core/src/shell.rs` cannot even name the
  system's).
- **The Dock menu's Quit, logging out and restarting call `terminate:` too,** and Tauri
  2.12 has nothing to stop it: tao 0.37's application delegate (`TaoAppDelegateParent`)
  has no `applicationShouldTerminate:`, and its `applicationWillTerminate:` only tells
  Tauri that the loop is gone (`RunEvent::Exit`), so `ExitRequested` and
  `prevent_exit()` never see these. `src-tauri/src/leaving.rs` (`terminate`) adds the
  missing method to the delegate's class at start-up (`class_addMethod`) and answers
  from `QuitGuard::on_terminate`. Three things keep that from making an app that can't
  be quit: nothing unsaved goes straight through, the request after a refused one
  always goes through, and the app quits by itself when the UI doesn't acknowledge
  within five seconds (`quit_question`). The handler runs inside AppKit, possibly under
  a file dialog's event loop, so it only reads the guard; anything that goes through
  Tauri happens on another thread. **It has not run on a Mac** (only type-checked): it
  rests on AppKit asking the delegate at the time of the quit, not when the delegate
  was set. If a later tao brings its own `applicationShouldTerminate:`, `class_addMethod`
  leaves it alone and charted's is not used: move to Tauri's hook then.
- **The menu toolkit turns off macOS's menu validation** (muda sets
  `autoenablesItems` to false on every menu). So nothing rewords or disables a system
  item by itself: *Enter full screen* stayed that in full screen. The shell reports the
  state (`fullscreen-changed`, read from the window at every `Resized`, which is how
  the green button and the system's shortcut show up too) and the UI sends the wording.
  The item already has ⌃⌘F (muda gives the full-screen item that accelerator); macOS
  draws it as 🌐F on a keyboard with a globe key. Setting it again changes nothing.
- **A disabled menu item's key is dead.** In a text field ⌘Z and ⇧⌘Z work through
  the Edit menu's items (below), so turning Redo off there turns ⇧⌘Z off. Redo is
  disabled in a field only when the web view says there is nothing to redo
  (`queryCommandEnabled`, or the DAX editor's model), and the menu is sent again after
  every menu item and every `input` event, because no `keyup` follows a key pressed
  with ⌘ held. Undo stays enabled in a field always.
- **A native menu item's accelerator fires only for keys the page left alone.**
  WKWebView gives the page the key first; `preventDefault` there stops the menu. A
  shortcut handler that runs a command without `preventDefault` would run it twice on
  a Mac, once in the page and once through the menu.
- **Copy and Paste in text fields need the system's Edit items.** In WKWebView ⌘C, ⌘V,
  ⌘X and ⌘A reach a text field through the menu's Cut, Copy, Paste and Select All.
  Replace them with items of charted's own and typing loses its clipboard. Undo and
  Redo are charted's own items (so the label can name the change), and the UI undoes
  the typing itself when the keyboard is in a field.
- **A ticked menu item flips itself when chosen** (muda's `CheckMenuItem`), whether or
  not the app's state changed: choosing the view that is already open would untick it.
  `src-tauri/src/menu.rs` puts the tick back to the model's value on every menu event.
- **A menu label reads `&` as a mnemonic marker.** `shell::menu_label` doubles it, or
  "Harbor & Pine" under Open recent becomes "Harbor  Pine".
- **`src-tauri` can be type-checked for macOS and Windows from Linux** (not built or
  run): `cargo clippy --target aarch64-apple-darwin -p charted` works once
  `CC_aarch64_apple_darwin` and `AR_aarch64_apple_darwin` point at stand-ins that write
  an empty file (one dependency compiles an Objective-C helper, and nothing is linked)
  and an empty `src-tauri/lib/libduckdb.dylib` exists (`duckdb.dll` for
  `x86_64-pc-windows-msvc`). It rewrites `src-tauri/gen/schemas/`; put that back.
  For Windows the stand-in for `AR` must write the file after `-out:`. Check first that a
  wrong `const` behind that target's `cfg` makes it fail.

- **`dragDropEnabled` is off for the macOS and Windows windows.** With Tauri's own
  file-drop handler on, HTML drag and drop never reaches the page: dragging a field
  onto a visual did nothing on a Mac (Tauri's documentation says the same of Windows;
  not tried there). With the handler off, a file dropped from the file manager replaced
  the whole app with the file's contents, so `ui/src/app/dropFiles.ts` refuses the
  default of every drag that carries "Files", and handles the drop itself. The page
  gets `File` objects: names and bytes, never paths. So a dropped data file is sent to
  the core in parts (`DataRequest::PutFile`, `sources::put_file`) and kept in the
  project's `data` folder, and a dropped `.pbip` can only open the file dialog. The copy
  is made before the preview, so Get data takes it away again when nothing is loaded
  from it (Cancel, or another source readied instead): `DataRequest::DiscardFile` names
  the upload, never a file, and `sources::discard_file` removes only what that upload
  made since the app started, and not when a query reads it. On
  Linux the handler is still on, so the same module listens for `tauri://drag-drop`
  and gets real paths. Drags that start in the app are told apart by a `dragstart` seen
  in the window, not by their types. Synthetic drag events don't exercise the web
  view's side of this; it takes a real drop from Finder or Explorer
  (`docs/demos/first-five-minutes.md`). Real paths on macOS and Windows would need the
  handler back on and every in-app drag moved to pointer events.
- **Codex needs charted's MCP tools pre-approved.** Under `approval_policy="never"`
  codex-cli 0.170 refuses every MCP tool call ("requires approval, but approval policy
  is never") and still answers, so the request looks as if it ran. charted passes
  `mcp_servers.charted.default_tools_approval_mode="approve"`. The key came from the
  0.170 binary, not from documentation; older versions were not tried.
- **macOS: no hardened runtime on an ad-hoc signed build.** With the hardened runtime,
  macOS only loads libraries signed by the same team. An ad-hoc signature has no team,
  so the bundled `libduckdb.dylib` in `Contents/Frameworks` was refused and the app
  failed at launch ("cannot be opened because of a problem"). The preview build sets
  `hardenedRuntime: false` in `src-tauri/tauri.macos.conf.json`. Turn it back on only
  with Developer ID signing, and sign the library with the same identity.
- **macOS: DuckDB's extensions and the hardened runtime.** Signed builds turn the hardened
  runtime on, which also refuses libraries of other teams at run time: DuckDB's downloaded
  extensions (httpfs, sqlite, postgres). `packaging/macos.entitlements` allows them.
  Without it the app starts and every web file fails.
- **An unset GitHub secret is an empty variable, not none**, and Tauri takes an empty
  `APPLE_CERTIFICATE` or `TAURI_SIGNING_PRIVATE_KEY` for a real one. The release workflow
  unsets the empty ones before `tauri bundle`.
- **Compile first, then bundle with the secrets.** `tauri build` would run every
  dependency's build script with the signing keys in its environment. The workflow runs
  `tauri build --no-bundle`, then `tauri bundle` with them.
- **The updater's `configured` is off in development builds and without a public key.** To
  see its screens, write the development server's script (`CHARTED_DEV_UPDATES`,
  `ScriptedFeed` in `crates/core/src/updates.rs`), as `ui/e2e/updates.spec.ts` does.
- **What the program knows of its own package is patched into it by the bundler**
  (`tauri::utils::platform::bundle_type`): a `charted` run from `target/` or unpacked from
  the tarball has none, and one binary can't be put in two packages by hand.
- **macOS: ad-hoc sign the app** (`signingIdentity: "-"`). An entirely unsigned download
  is reported as "damaged"; an ad-hoc signed one gets the "unverified developer" prompt
  with *Open Anyway*.
- **Tauri's build checks that bundled files exist.** On macOS and Windows the bundle
  settings name DuckDB's library in `src-tauri/lib/`. Build `charted-engine` first
  (its build downloads the library) and copy it there. CI does this, and fetches it
  again when the Rust cache dropped the library but kept the build script's result.
- **The universal macOS build needs a universal `libduckdb.dylib`.** The release
  workflow checks it with `lipo`.
- **Windows paths.** `C:\data` is absolute: use `steps::is_absolute_path`, not a check
  for a leading slash. Store project-relative paths with forward slashes. Canonical
  paths go through `charted_core::os::canonicalize`, which drops the `\\?\` prefix.
- **Windows: `%LOCALAPPDATA%\charted` is the program's folder,** where the NSIS setup
  installs (Tauri's per-user default, by product name). Up to 1.7 the settings were in there
  too. They are now in `state` in `%LOCALAPPDATA%\<identifier>`, Tauri's own data folder (the
  web view's `EBWebView` is beside it), which the uninstaller deletes when its box is ticked
  and never otherwise. `statemove.rs` brings the old ones over by name: a file that joins the
  state folder from now on doesn't belong in its list. Get the folder from `os::state_dir`,
  never by hand.
- **An agent finds its conversations by the folder it ran in.** Resuming one from another
  folder fails at every request, so the host only resumes where that project's `work` folder
  is already there (`host.rs`, `conversation`).
- **The setup programs' pictures are BMP files** (24-bit, the exact sizes NSIS and WiX name),
  made by `bin/icons` (`tools/render-installer.mjs`). The pages write black text over all of
  the `.msi`'s dialog picture but its left third.
- **Windows: npm-installed programs are `.cmd` shims.** Find programs with
  `charted_core::os::find_program` (it honours PATHEXT). An agent's shim is run as
  `node <script>` instead, so instructions with line breaks reach it intact.
- **Windows line endings.** `.gitattributes` keeps LF in Windows checkouts so the
  generated-file checks match.
- **macOS GUI apps don't inherit the shell's PATH.** The app reads an interactive login
  shell's PATH, plus the usual install folders, to find agents
  (`charted_core::os::login_shell_path`). *Check again* in AI setup reads it anew into
  `search_path()`; the environment itself is never changed after start-up, so find and
  start agents through `provider::Launcher`, not `Command::new("claude")`.
- **A new way to load rows is a way for real rows to reach an agent.** Nothing has to be told
  about it: `invented::check` compares the loaded rows themselves. But add it to
  `crates/agent/tests/made_up.rs`. A new thing that draws on a page and isn't from the rows
  (a picture, a value kept from before) needs `ShotContext` to leave it out.
- **A visual's cached answer is for the rows it was read from.** Its key has the project's
  `loaded` number: the model is the same after a Refresh, the rows aren't.
- **A check of an agent must stay passive.** No session, no MCP server, no sign-in, no
  token: `--version` and the program's own status command only, and only after its
  help lists that command. Never echo a program's output into an error (it can name
  the account).
- **The project lock checks whether a pid is alive** through `charted_core::os`, not
  `/proc`.
- **Linux desktop integration is gated.** GTK, the portal file picker, WebKitGTK PDF and
  screenshots, Hyprland and `omarchy-*` lookups are Linux only. Elsewhere Tauri's
  dialog and opener plugins are used, and PDF export shows the system print dialog.
- **Linux keyring links libdbus:** CI installs `libdbus-1-dev`.
- **Hyprland 0.56 has a Lua config:** `hyprctl dispatch` takes Lua, so old-style
  dispatch strings fail. README screenshots are taken in Chromium at 1600×1000
  (`ui/demo/site.shots.ts`), not by resizing the real window.
- **WebKitGTK screenshots:** the first load can race Vite's dependency optimisation.
  Warm Vite first and allow a delay of 5 to 7 s.
- **`makepkg` can't set permissions on some shared folders.** `bin/install` builds in a
  temporary folder.
