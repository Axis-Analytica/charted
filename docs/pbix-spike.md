# The `.pbix` spike: what charted can read without Microsoft's engine

Stage 17 of [LAUNCH-PLAN.md](LAUNCH-PLAN.md), done 2026-12-23. The question: what can
charted read from a `.pbix` on any system, in code it may ship, and how much work is
each layer? The decision it informs: is "open a `.pbix`: get the report and the model,
and either the embedded data or a reload from sources" for launch, after launch, or not
at all.

## The answer in short

- **Everything in a `.pbix` can be read without Microsoft's engine.** The report, the
  model (tables, columns, measures with their DAX, relationships, hierarchies, the M of
  every query) and the data itself were all decoded from nine public sample files
  saved between 2018 and 2026.
- **The report and the model are close to free.** A `.pbix` holds the same two things
  a Power BI project does, in other wrapping, and charted already imports both. The
  Rust prototype (about 1,150 lines; now `crates/pbix`) takes a `.pbix` through charted's
  existing importers in a tenth of a second.
- **The embedded data is the real work, and it is what makes the feature worth
  having.** "Reload from sources" gives almost nothing for a file someone else made:
  the sources are their databases and their local files. Of 63 queries in the samples
  only 20 could load on another machine, all of them small typed-in tables. Without
  the embedded data most real files open as a report with empty charts.
- **The licences are clean.** Microsoft publishes the one piece that looked like a
  blocker, the XPress9 decompressor, under the MIT licence. Every dependency the
  prototype uses passes charted's `deny.toml`.
- **Recommendation:** ship the message and guide at launch (built on this branch).
  Build "open a `.pbix` with its data" as the first large feature after launch, model
  and data together. Details under [The plan](#the-plan).

What is verified and what is not is marked throughout. "Verified" means it was done on
the sample files in this spike. "Read, not verified" means it comes from documentation
or someone else's code and was not exercised here.

## The samples

All from Microsoft's public `powerbi-desktop-samples` repository. None is committed.

| Short name | File in the repository | Saved by | What is inside |
|---|---|---|---|
| hr | Sample Reports/Human Resources Sample PBIX.pbix | Desktop 2.109 (2022) | `Report/Layout`, `DataModel` 8.6 MB, no `DataMashup` |
| old2018 | Monthly Desktop Blog Samples/2018/2018SU04 Blog Demo - April.pbix | Desktop 2.57 (2018) | `Report/Layout`, `DataModel`, `DataMashup`, 3 custom visuals |
| nov2020 | Monthly Desktop Blog Samples/2020/2020SU11 Blog Demo - November.pbix | Desktop 2.88 (2020) | `Report/Layout`, `DataModel` 9.1 MB |
| sales2019 | Sample Reports/Sales & Returns Sample v201912.pbix | Desktop 2.109 | `Report/Layout` 1.9 MB, 4 custom visuals |
| perf | Performance Analyzer/PerformanceAnalyzerExportReport.pbix | Desktop 2.109 | small |
| covid | powerbi-service-samples/COVID-19 US Tracking Sample.pbit | a template | `DataModelSchema`, `DataMashup`, `Report/Layout`, no data |
| corp2026 | 2026 Power BI Samples Revamp/Corporate Spend.pbix | 2026 | the report as PBIR (`Report/definition/…`), `DataModel` |
| rev2026 | 2026 Power BI Samples Revamp/Revenue Opportunities.pbix | 2026 | PBIR, `DataModel` |
| store2026 | 2026 Power BI Samples Revamp/Store Sales.pbix | 2026 | PBIR, `DataModel` 9.7 MB |

A `.pbix` is a zip. Its parts, from the samples:

| Part | What it is | Encoding |
|---|---|---|
| `Version` | the format version, `1.12` (2018) to `1.33` (2026) | UTF-16LE text |
| `Report/Layout` | the report, older format | UTF-16LE JSON |
| `Report/definition/…` | the report, newer format: the same PBIR files a project has | UTF-8 JSON |
| `Report/StaticResources/…` | images and themes | files |
| `Report/CustomVisuals/…` | custom visuals' packages (JavaScript) | files |
| `DataModel` | the model and its data: an Analysis Services backup | XPress9, stored uncompressed in the zip |
| `DataModelSchema` | `.pbit` only: the model as TMSL JSON, no data | UTF-16LE JSON |
| `DataMashup` | older files and templates: the Power Query package | binary, holds a zip |
| `Connections` | a remote model's id, for reports connected to the service | UTF-8 JSON |
| `Settings`, `Metadata`, `DiagramLayout`, `DiagramState`, `Report/LinguisticSchema` | Desktop's settings, the model diagram, Q&A synonyms | UTF-16LE JSON or XML |
| `SecurityBindings` | a Windows data-protection blob (see [Other parts](#5-other-parts)) | binary |
| `docProps/custom.xml` | a sensitivity label's name, when the file has one | XML |

## The layers

### 1. The report

**Verified. Done already, except for gaps in the older format's reader.**

- Six of the nine samples hold `Report/Layout`: UTF-16LE JSON, with JSON nested in
  strings (`config`, `filters`, and per visual `config`, `query`, `dataTransforms`).
  It is the same document as the `report.json` of an older Power BI project, which
  charted already reads (`charted_tmdl::pbir::read_legacy`). The prototype only decodes
  UTF-16 and calls it.
- The three 2026 samples hold `Report/definition/…` instead: PBIR, file for file what a
  project has. charted's `read_pbir` reads it unchanged. So the newest `.pbix` files
  are the easiest.
- A visual's fields are in `config.singleVisual`: `projections` (role to query
  reference) and `prototypeQuery` (what each reference means). `query` and
  `dataTransforms` repeat that for Desktop's own use and are not needed.

What came across, through charted's importers, with the model read from the same file:

| Sample | Format | Pages | Visuals imported | Data visuals with their fields | Field bindings |
|---|---|---|---|---|---|
| hr | Layout | 5 | 36 of 36 | 23 of 23 | 61 of 65 |
| old2018 | Layout | 7 | 74 of 74 | 24 of 32 | 41 of 55 |
| nov2020 | Layout | 5 | 51 of 55 | 19 of 22 | 38 of 50 |
| sales2019 | Layout | 18 | 135 of 166 | 43 of 71 | 68 of 145 |
| perf | Layout | 6 | 26 of 26 | 19 of 19 | 48 of 48 |
| covid (.pbit) | Layout | 2 | 54 of 67 | 12 of 16 | 28 of 44 |
| corp2026 | PBIR | 3 | 18 of 20 | 13 | 27 |
| rev2026 | PBIR | 3 | 11 of 12 | 9 | 23 |
| store2026 | PBIR | 3 | 12 of 14 | 11 | 33 |

Older format in total: 376 of 424 visuals (89%), 140 of 183 data visuals with fields,
284 of 407 field bindings (70%). The losses are the ones a Power BI project import has
today, not new ones: visual types charted lacks (maps, Q&A, key influencers,
decomposition tree, custom visuals), and fields with no place in charted's version of
a visual or that point at an automatic date table.

What the older format's reader does **not** map, counted in the six samples. The PBIR
reader handles the first three already, so this is bringing `read_legacy` level with
`read_pbir`:

- Bookmarks: 47, in `config.bookmarks`.
- Custom themes: 3 files name one (`config.themeCollection.customTheme`, the JSON is in
  `Report/StaticResources/RegisteredResources`). Base themes are named, not included.
- Filters on a single visual: 32.
- Visual groups: 10 containers.
- Sort order, drill state, mobile layouts, tooltip and drill-through page settings,
  conditional formatting, and all formatting beyond titles (the same limit as PBIP
  import; LAUNCH-PLAN stage 16).

### 2. The model

**Verified on all eight `.pbix` files and the `.pbit`.**

**The container.** `DataModel` starts with 102 bytes of UTF-16LE: `This backup was
created using XPress9 compression.` Then chunks of `u32 uncompressed size, u32
compressed size, data`, all one XPress9 stream. Unpacked (hr: 8,619,561 bytes to
15,044,608) it is an Analysis Services backup (ABF): the text
`STREAM_STORAGE_SIGNATURE_)!@#$%^&*(`, a one-page XML header, the files end to end,
and at the end an XML directory and an XML log that map file names to offsets. hr's
backup holds 708 files: 309 `.idf`, 309 `.idfmeta`, 79 `.dictionary`, 8 `.hidx` (the
column store, layer 3), and `metadata.sqlitedb` (395,264 bytes).

Two variants were **read about, not seen**: a multithreaded one (`This backup was
created using multithreaded XPrs9.`, several independent streams; the prototype has
the code, untested) and an uncompressed one. All eight samples are single-stream.

**XPress9.** The decompressor exists under a licence charted can ship:

- Microsoft publishes the XPress9 source in `microsoft/Extensible-Storage-Engine`
  under `dev/ese/src/_xpress9/`. The repository's `LICENSE` is MIT and each file says
  `Copyright (c) Microsoft Corporation. Licensed under the MIT License.` Verified by
  fetching `LICENSE`, `xpress9.h` and two `.c` files at commit `7030fe74`.
- `xpress9` on PyPI (MIT) is a port of that code to GCC and Clang, used by pbixray.
- `ripbi-xpress9` on crates.io (MIT OR Apache-2.0) compiles the same C code
  statically behind a safe Rust API. Its notice records one fix: fuzzing found corrupt
  input that made Microsoft's decoder loop forever. The prototype uses this crate.
- The decoder is about 2,500 lines of C (`Xpress9DecLz77.c`, `Xpress9DecHuffman.c`,
  `Xpress9Lz77Dec.i`, `Xpress9Misc.c`). A pure Rust port is possible and was not
  attempted in this spike. It has been made since: `crates/xpress9`.

**The metadata.** `metadata.sqlitedb` is an ordinary SQLite database with one table
per kind of object: `Table`, `Column`, `Measure`, `Relationship`, `Hierarchy`,
`Level`, `Partition`, `Role`, `TablePermission`, `Expression`, `CalculationGroup`,
`Annotation` and more, with the same properties TMSL and TMDL have (the numbers for
data types and the like are the documented enum values). The oldest sample (2018)
already has it. Files from before that are **read to be** XML based; none was found
to test.

From hr, straight from SQLite:

```text
Employee  EmpCount  CALCULATE(COUNT([EmplID]), FILTER(ALL('Date'[PeriodNumber]), 'Date'[PeriodNumber] = MAX('Date'[PeriodNumber])))  #,0
Employee  Seps      CALCULATE(COUNT([EmplID]), FILTER(Employee, NOT(ISBLANK(Employee[TermDate]))))   #,0
Employee  Actives   CALCULATE([EmpCount], FILTER(Employee, ISBLANK(Employee[TermDate])))            #,0
… 30 measures in all

Employee[date]        -> Date[Date]                           many to one, active
Employee[BU]          -> BU[BU]                               many to one, active
Employee[AgeGroupID]  -> AgeGroup[AgeGroupID]                 many to one, active
Employee[TermReason]  -> SeparationReason[SeparationTypeID]   many to one, active
… 13 relationships in all, 5 of them to automatic date tables
```

Each table's partition holds its M in full, for example
`let Source = Sql.Database(".", "IP", [Query="select distinct market BU, …"]), …`.

**Mapping to charted's model.** The prototype turns the database into TMSL JSON (the
`model.bim` shape) and hands it to `charted_tmdl::read::from_bim`, so a `.pbix` model
goes down the same path as a project's. A `.pbit` needs no conversion at all: its
`DataModelSchema` is TMSL already. Results:

| Sample | In the file (tables, columns, measures, relationships) | In charted (tables, measures, relationships) |
|---|---|---|
| hr | 15, 102, 30, 13 | 9, 30, 8 |
| old2018 | 3, 40, 1, 1 | 1, 1, 0 |
| nov2020 | 10, 114, 5, 8 | 10, 5, 8 |
| sales2019 | 18, 104, 58, 9 | 16, 58, 8 |
| perf | 5, 60, 7, 4 | 5, 7, 4 |
| covid (.pbit) | 6, 30, 10, 2 | 4, 10, 1 |
| corp2026 | 10, 46, 19, 7 | 10, 19, 7 |
| rev2026 | 9, 78, 6, 6 | 9, 6, 6 |
| store2026 | 7, 76, 32, 5 | 7, 32, 5 |

Every measure comes across. The tables and relationships that drop out are Power BI's
automatic date tables, which charted leaves out on purpose.

Not exercised, because no sample has them: roles, calculation groups, perspectives,
translations, incremental refresh policies, DirectQuery and composite partitions. The
prototype maps roles and calculation groups; that code has not met real data.

SQLite itself: charted has no SQLite reader today. The prototype uses `rusqlite` with
its bundled SQLite (MIT, and SQLite is public domain). DuckDB's sqlite extension would
also work but has to be downloaded with consent, which is wrong for opening a file.

### 3. The embedded data (VertiPaq)

**Verified in Python with pbixray. Not ported to Rust.** This is the honest limit of
the spike: the data layer is proven possible, and its Rust cost is an estimate.

- Every table of all eight `.pbix` samples decoded, with no errors: 75 tables,
  3,297,105 rows. hr's 15 tables (1,322,086 rows, 1,290,259 of them in `Employee`)
  took 1.6 s.
- Checked for correctness on hr, beyond "no error": the distinct count of all 87
  columns matches the count the engine stored for the column; every `Employee[BU]`
  and `Employee[AgeGroupID]` value exists in its lookup table; dates, ages and tenures
  are in sensible ranges.
- The store, per column: an `.idf` file (the values as ids: run-length runs mixed with
  bit-packed stretches, in segments), an `.idfmeta` file (per segment: rows, lowest
  id, bit width), and for most columns a `.dictionary` (id to value: a vector of
  integers or reals, or pages of text, where a page may be Huffman compressed).
  Columns without a dictionary store `(id + base) / magnitude`. `.hidx` files are hash
  indexes and are not needed to read. The SQLite metadata says which file belongs to
  which column.
- Documentation: Microsoft's open specification [MS-XLDM] (Spreadsheet Data Model File
  Format) describes this column store for Excel's data model; pbixray's code cites
  its sections. pbixray (MIT) is a complete reference: about 1,450 lines of Python for
  the column store, plus a small C kernel for the Huffman pages (`xmhuffman`, MIT).

Risks, all **unverified** here:

- Types. Integers, reals, dates and text decoded. Currency is stored scaled by 10,000.
  Binary columns and odd types were not met.
- Size. The prototype holds the unpacked backup in memory (15 MB for hr). A 1 GB
  `.pbix` unpacks to several GB, so real code must stream to a temporary file and
  decode column by column.
- Calculated columns and tables are stored like any other data (hr's `isNewHire` and
  its automatic date tables decoded). The import must decide per column whether to
  take the stored values or recompute with charted's DAX.
- Tables with several partitions (incremental refresh) have one set of files per
  partition; pbixray handles them, no sample has them.
- DirectQuery and composite tables have no data in the file. Reports connected to a
  model in the service have no `DataModel` at all: only the report can be read.
- Correctness was checked by consistency, not against Power BI's own answers. Before
  shipping, a sample's row counts and sums should be compared with Power BI's.

### 4. Power Query (the M)

**Verified: the M is always recoverable. Mostly useless for getting data.**

- Files from about 2020 on keep each table's M in the model (`Partition.QueryDefinition`
  in SQLite). Seven of the eight `.pbix` samples do.
- Older files and templates keep it in `DataMashup`, the format of Microsoft's open
  specification [MS-QDEFF]: a version, then four length-prefixed sections. The first is
  a zip with `Formulas/Section1.m` (every query as `shared Name = …;`), then
  permissions, metadata, and permission bindings. Verified on old2018 (1 query) and
  covid (9 queries, 199,318 bytes of M). The prototype reads it and gives each table
  its query.
- charted reads M in `crates/tmdl/src/mquery.rs` (the shapes it can load) and
  `crates/compiler/src/mformula.rs` (custom-column formulas). Between them they know about 80 M
  functions: files (CSV, Excel sheets, Parquet, JSON), typed-in tables, the common
  shaping steps, and text, number and date formulas.

How the samples' 63 table queries fared in charted's M reader:

| Outcome | Queries | Notes |
|---|---|---|
| Understood: a typed-in table (*Enter data*) | 20 | these load anywhere |
| Understood: an Excel or CSV file | 10 | at a path on the author's machine, so no data here |
| Not understood: `Sql.Database` | 18 | a SQL Server the reader cannot reach either |
| Not understood: other | 15 | `Table.NestedJoin`, `Table.ReplaceValue`, `Table.Combine`, custom functions, formulas with lists, an Excel named range, and so on |

So about half of typical M is understood, and about a third can actually produce rows
on another machine, all of it trivial tables. "Open the report and model, reload the
data" does not work for a file someone else built. It works only for an analyst opening
their own file with their own sources at hand, and then only for file sources.

One more finding: when charted does not understand a table's M, the M is dropped, not
kept. A `.pbix` opened in charted and exported as a project would lose those queries,
and the project would not refresh in Power BI. Keeping unread M verbatim for export is
needed for the headline ("edit Power BI projects on a Mac") whether or not `.pbix`
import is built.

**Done since.** Unread M is kept as `Source::PowerQuery` and exported unchanged
([powerbi.md](powerbi.md#power-query-charted-cant-run)). Its `snapshot` is the place for
a `.pbix` table's rows: a Parquet file under the project's `data` folder.

### 5. Other parts

- **Themes and images** (`Report/StaticResources`): plain files. PBIR import reads a
  custom theme already; the older format's reader does not yet.
- **Custom visuals** (`Report/CustomVisuals`): JavaScript packages written against
  Power BI's visual API. Not usable in charted. Listed in the import report, as now.
- **Bookmarks**: see layer 1.
- **Row-level security roles**: in the model metadata, mapped by the prototype,
  untested (no sample has one). Note that a `.pbix` with data holds all rows whatever
  the roles say. That is how the format works, in Power BI Desktop too.
- **`SecurityBindings`**: in all nine samples, 242 to 1,702 bytes, starting with the
  header of a Windows data-protection (DPAPI) blob (`01 00 00 00 d0 8c 9d df 01 15 d1
  11 8c 7a 00 c0 4f c2 97 eb`). Such a blob can only be opened by the Windows user who
  made it. The `DataMashup` permission bindings start the same way. Nothing else in the
  file is encrypted with it: everything above was read without it. What it protects is
  not established here; nothing in this spike tried to open it, and charted should
  never try. It is ignored.
- **Sensitivity labels.** hr carries one: `docProps/custom.xml` names the label
  `Personal` (`MSIP_Label_…_Name`) and the file is still an ordinary zip, read as
  above. So a label that only marks a file does not stop anything. A label that
  encrypts makes the whole file unreadable without Microsoft's rights management.
  **Read, not verified** (no such sample): an encrypted file is an OLE compound file,
  not a zip, so its first bytes are `d0 cf 11 e0 a1 b1 1a e1` instead of `PK`. charted
  detects that and says the file is protected. It must not go further.
- **Privacy.** The backup's log holds the author's local Windows path, user name
  included. Import code should not log or show it.

### 6. Licences and other facts

Not legal advice. Facts, and where they are uncertain.

| What | Licence | How checked |
|---|---|---|
| Microsoft's XPress9 source | MIT | file headers and `LICENSE` in `microsoft/Extensible-Storage-Engine`, fetched |
| `ripbi-xpress9` (Rust wrapper over that C code) | MIT OR Apache-2.0 | crate metadata and its `NOTICE.md` |
| `xpress9`, `xmhuffman` (Python) | MIT | package licence files |
| pbixray (the Python reference) | MIT | package licence file |
| `rusqlite` and its bundled SQLite | MIT; SQLite is public domain | crate metadata |
| `zip`, `roxmltree` | MIT; MIT OR Apache-2.0 | crate metadata. `zip` is already in charted's lockfile. |

- `cargo deny check licenses bans sources` with charted's `deny.toml` passes on the
  prototype's whole dependency tree.
- The formats: [MS-XLDM], [MS-QDEFF] and [MS-SSAS-T] are Microsoft Open
  Specifications. Their notice lets anyone copy the documentation "in order to develop
  implementations of the technologies", claims no trade secrets, and grants no patent
  licence by itself, adding that a document "might be covered by the Microsoft Open
  Specifications Promise or the Microsoft Community Promise". Whether these three are
  on the promise's list was not checked.
- The `.pbix` container as a whole has no specification that this spike found.
  Microsoft's own page on projects says a `.pbix` can be converted to a project only
  with Power BI Desktop's *File > Save as*. That is a statement about their tools, not
  a prohibition.
- charted would read files the user already has. It would use no Microsoft binary and
  no Microsoft service, and would not open anything protected (the DPAPI blobs,
  encrypted files).
- Other open tools already read `.pbix` (pbixray, ripbi). That shows it is done, not
  that it is safe.
- Uncertain, and worth a lawyer's hour before shipping tier 1: whether any licence
  term the *user* accepted for Power BI Desktop bears on third-party readers of its
  files, and the patent position on the column store.
- "Power BI" is Microsoft's trademark. "Opens Power BI files" describes; the name
  must not suggest endorsement.
- charted never writes a `.pbix`. Export stays a Power BI project.

## Feasibility by layer

Effort is S, M, L or XL as in the launch plan. "Done" means charted's importers already
do it once the bytes are unwrapped.

| Layer | Feasible | Effort | Risk | Licence |
|---|---|---|---|---|
| Message and guide for `.pbix` and `.pbit` | yes, built | S | none | none needed |
| `.pbit`: report and model, no data | yes | S | low: zip, UTF-16, existing importers | none needed (`zip` is in the lockfile) |
| Report, older format (`Report/Layout`) | yes | done; M to add bookmarks, themes, visual filters, groups | low | none needed |
| Report, newer format (PBIR inside) | yes | done | low | none needed |
| Model: XPress9 | yes | S with the C code, M as a Rust port | medium: C decoder on untrusted input | MIT (Microsoft) |
| Model: backup directory | yes | S | low | own code |
| Model: metadata to charted | yes | M: productise the prototype, tests, old XML variant | low | MIT (`rusqlite`), public domain (SQLite) |
| M from `DataMashup` | yes | S | low | own code |
| Reload from sources | partly | L and open-ended | high: it is "implement Power Query"; a third of queries load today | n/a |
| Embedded data | yes, shown in Python | L to port, plus M to harden | medium: large files, types, partitions; checked by consistency only | MIT reference, open specification |
| Custom visuals, encrypted files, live-connected models | no | n/a | n/a | n/a |

## The plan

**Tier 0: say so. Launch. Built on this branch.**
Opening, importing or (once file drop lands) dropping a `.pbix` or `.pbit` answers
with what to do: save it as a Power BI project in Power BI Desktop. A file encrypted by
a sensitivity label gets its own message.

**Tier 1: `.pbit`. S. Optional for launch.**
A template opens like a project: model and report, tables without data unless their M
is one charted loads. It needs no new dependency. It is worth little on its own, since
whoever can make a `.pbit` can as easily save a project, but it is nearly free and
removes one "can't open" answer.

**Tier 2: `.pbix` with its data. L to XL. The first large feature after launch.**
Build the model and the data together, because the model alone shows empty charts for
most files.

1. A `charted-pbix` crate from the prototype: container, backup, metadata to TMSL,
   `DataMashup`. Size limits, streaming to disk, fuzzing. (M)
2. XPress9: start with the MIT C decoder, built in. Decide on a Rust port before the
   feature leaves "experimental", since a C decoder reading untrusted files is the one
   memory-safety risk this adds. (S, then M)
3. The column store in Rust, from [MS-XLDM] and pbixray: `.idf`, `.idfmeta`,
   dictionaries, Huffman pages. Write each table to a Parquet file in the project, which
   charted loads already. (L)
4. Bring the older report format's reader level with PBIR's: bookmarks, themes, visual
   filters, groups. (M)
5. Keep M that charted does not understand, verbatim, so an exported project still
   refreshes in Power BI. (M; wanted for PBIP import too)
6. Check against Power BI: row counts and a few totals per sample, through the
   conformance harness. (S, needs the owner's sign-in)
7. The import report says plainly: this is the data as of the file's last refresh;
   charted cannot refresh it unless the query is one it loads.

**Not planned:** "reload from sources" as the way to get data. It grows with M support
over time (stage 18) and helps people opening their own files. It is not a substitute
for the embedded data.

**For the launch:** tier 0. The headline should not promise `.pbix` until tier 2
exists. Honest wording for now: "opens Power BI projects; `.pbix` files are saved as
projects in Power BI Desktop first".

## What was built

- **The message** (`crates/core/src/pbix.rs`, `ui/src/app/pbixGuide.ts`), at first for
  every `.pbix` and `.pbit`. It is now only for the files that can't be opened.
- **The prototype**, which took a file through charted's importers. It became the crate
  `charted-pbix` (`crates/pbix`) and is gone; the Git history has it.

Built since, from tier 2: step 1 (the crate, with limits and tests that damage files at
every layer), step 2 (in Rust, `crates/xpress9`), step 3 (`crates/vertipaq`, and
`crates/core/src/stored.rs` for the Parquet files), step 4 (the older report format),
step 5 and step 7. Left is step 6, the check against Power BI. The samples have their own
tests; the first prints the counts to compare with the tables above, the second compares
every column's rows, blanks and total, and evaluates every measure and visual:

```sh
CHARTED_PBIX_SAMPLES=/folder bin/heavy cargo test -p charted-pbix --test samples -- --ignored --nocapture
CHARTED_PBIX_SAMPLES=/folder CHARTED_VERTIPAQ_SAMPLES=/unpacked bin/heavy cargo test -p charted-core --test samples -- --ignored --nocapture
```

- **Not committed:** the samples, anything extracted from them, and the Python
  experiments (pbixray in a virtual environment: reading every table, the distinct
  count check, the metadata queries, the layout counts).

## Open questions

1. Is tier 2 wanted before launch after all? It is the only thing that makes the Mac
   headline true for an analyst with only `.pbix` files. It is also the largest single
   item found so far.
2. C decoder or Rust port for XPress9, and when.
3. `rusqlite` with bundled SQLite (SQLite's C code in the binary) or a small read-only
   SQLite reader of our own.
4. After import, is a table's data a snapshot in the project (Parquet), and what M
   does an exported project carry for it: the original, or one that reads the snapshot?
5. Stored calculated columns: load the values, or recompute with charted's DAX and
   compare?
6. Files from before 2018 (XML metadata), multithreaded XPress9, encrypted files,
   incremental-refresh partitions and composite models: find samples of each.
7. A lawyer's view on the two uncertain points in layer 6.
