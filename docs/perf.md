# Performance notes

## M0 WebKitGTK spike (2026-10-25)

Machine: aarch64 (8 cores, 7 GB RAM), Omarchy, Hyprland, WebKitGTK 2.54.1, HiDPI (scale 2),
full-height tiled window (1800×2060 device pixels). Debug build of the Rust side.

| Check | Result |
|---|---|
| Glide Data Grid, 1M rows × 8 columns, continuous programmatic scrolling | frame p50 7 ms, p95 18 ms, 1/240 frames over 33 ms |
| ECharts, 100k-point scatter + 100k-point line (LTTB), first render | 42 ms; idle frames p95 8 ms |
| Monaco editor + WebAssembly module in a module worker | works; `instantiateStreaming` succeeds (correct `application/wasm` MIME) |
| DuckDB → Arrow IPC → webview, 1M rows (41.8 MiB) | 857 ms query + transfer (debug), 52 ms decode + scan |

Conclusion: WebKitGTK on aarch64 is fast enough for the planned UI stack. Large results
should stay server-side and travel as aggregates or row blocks; a full 1M-row transfer is
an upper bound, not a pattern.

Reproduce: `VITE_SPIKE=1 VITE_SPIKE_AUTO=1 VITE_SPIKE_TAB=<grid|chart|editor|arrow> pnpm --dir ui exec vite`
then `CHARTED_SCREENSHOT_DELAY_MS=16000 target/debug/charted open --screenshot out.png`.

## v1.0 quality bars (M6, 2026-10-26)

Release build (`bin/build`), aarch64, 7 GB RAM, Hyprland.

| Bar | Target | Measured |
|---|---|---|
| Startup to a painted project window | < 1 s | ~0.35 s (`charted open <project> --screenshot` with a 1.5 s delay took 1.86 s in all) |
| Initial JS | < 1.2 MB gzipped | 473 KB gzipped (Monaco, the Data, Model and Query views load on first use: 861 KB, 168 KB, 9 KB, 7 KB) |
| Cross-filter query, 10M rows | < 250 ms | 20 ms filtered line, 49 ms highlighted column (p50; p95 21 / 50 ms) |
| Visual query p95, 10M rows | < 800 ms | 22–168 ms typical visuals; 369 ms for a 1,000-row product table |
| Idle memory | < 300 MB | 234 MB private (anonymous) in the charted process; RSS 393 MB counts 158 MB of shared libraries (100 MB is libduckdb). WebKit's web process adds ~300 MB RSS of its own. |

Visual queries: `cargo run --release -p charted-core --example visualbench -- "Harbor & Pine 10M" 5`.
Memory: `/proc/<pid>/status` (RssAnon, RssFile) 10 s after opening the demo sample.

## Calculated columns that read other rows (v1.5 step 12, 2026-10-30)

Release build, aarch64, 10M sample (Customer 20,000 rows, Date 731 rows); p50 of 5
(`cargo run --release -p charted-core --example calcbench -- "Harbor & Pine 10M" 5`).
Budget: a 10,000-row EARLIER rank in < 2 s.

| Column | p50 |
|---|---|
| Rank: `COUNTROWS ( FILTER ( Customer, [CustomerKey] < EARLIER ( [CustomerKey] ) ) ) + 1` | 564 ms |
| Same city: `… [City] = EARLIER ( [City] )` | 33 ms |
| Older in city: `= ` and `<` together | 448 ms |
| `SUMX` over the same country | 74 ms |
| Inner condition only (`[Segment] = "Consumer"`) | 1 ms |
| Running count of days (`<=`, 731 rows) | 16 ms |
| `CALCULATE ( SUM ( Sales[Amount] ) )` per customer (10M sales) | 161 ms |

The frame path is within budget at twice the rows: DuckDB plans equality conditions as
hash joins and inner-only ones as filters, so splitting FILTER into conjuncts gains
nothing measurable. Inequalities against the outer row stay quadratic (a rank over
100,000 rows would take ~15 s); rewriting them as window functions
(`COUNT(*) OVER (PARTITION BY … ORDER BY x)`) is the follow-up if such tables appear.

## Large slicers (launch stage 19a, 2026-12-23)

A slicer of `Sales[OrderNumber]` on the sample (5,000 values listed), alone on a page.
x86_64 container, 4 cores, other work running beside it, so read the UI times as
ranges.

**The UI**, timed by a Playwright script in Chromium against `charted-headless serve`
and the Vite development server: from the click or keystroke to the slicer settled and
two frames drawn. The times were the same against a debug and a release core.

| Step | Before | After |
|---|---|---|
| Draw the 5,000 values | 1.2 to 1.6 s | 0.5 to 0.65 s |
| Search "77" (4,548 matches) | 5.1 to 6.2 s | 0.3 to 0.36 s |
| Select all results (4,548 values) | 7.2 to 13.5 s | 0.2 to 0.5 s |
| Clear the selection | 4.5 to 11.5 s | 0.25 to 0.35 s |
| Rows in the page | 5,000 | 14 |

Before, the list drew every row and looked each one up by scanning the selection, so a
redraw with thousands chosen was quadratic. It now draws the rows in view and eight
either side, and looks them up in a set.

**The core**, timed inside the server around `App::handle` and by
`crates/core/tests/large_slicer.rs` (`timings`, see the file for the commands). The
commit includes the state sent back, as JSON.

| | Debug | Release |
|---|---|---|
| Commit a selection of 1 value | 29 to 45 ms | 33 to 36 ms |
| Commit a selection of 5,000 values | 36 to 47 ms | 27 to 29 ms |
| Clear it | 33 to 42 ms | 31 to 34 ms |
| A card's query under 5,000 chosen values, before | 71 to 79 ms | 69 ms |
| The same, after | 19 ms | 15 ms |
| The same card with 1 value chosen | 5 to 9 ms | 5 to 12 ms |

The commit does not grow with the selection, and forty more such commits in the undo
history change nothing. The round trip a browser reports for it (4 to 10 s before) is
the page's own redraw: the answer is read when the main thread is free. The query grew
because DuckDB parses and plans an IN list literal by literal; a basic filter of more
than 100 values is now `x IN (SELECT unnest(from_json('[…]', '["VARCHAR"]')))`, one
literal. For 1,000 values that is 8 ms against 24 ms, and it is no slower for 10.

## Exporting a visual's data (launch stage 19, 2026-12-24)

Release build, x86_64 container with 4 cores. A table of OrderNumber, LineNumber, Channel
and Total Sales over all the sample's sales
(`cargo run --release -p charted-core --example exportbench -- PROJECT csv DIR`). Memory is
the process's peak; it was 68 MB before the export.

| Rows | Format | Time | File | Peak memory |
|---|---|---|---|---|
| 986,582 | CSV | 0.4 s | 23 MB | 298 MB |
| 986,582 | Parquet | 0.3 s | 4 MB | 293 MB |
| 986,582 | Excel, 1 sheet | 3.1 s | 18 MB | 290 MB |
| 9,842,922 | CSV | 3.4 s | 244 MB | 2,005 MB |
| 9,842,922 | Parquet | 3.5 s | 44 MB | 2,001 MB |
| 9,842,922 | Excel, 10 sheets | 30.8 s | 182 MB | 2,004 MB |

The peak is the same for each format because it is the query's own grouping, not the
writing. The files were read back: row counts and distinct keys equal the source's, and
the sums agree to within floating-point addition in a different order (7 parts in 10^11).
