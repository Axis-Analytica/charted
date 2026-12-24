//! Real `.pbix` files, which are not in the repository, through the whole import: rows,
//! blanks and totals in DuckDB against the decoder's own reading of the unpacked model,
//! every measure and every visual, and the project closed, moved and exported.
//!
//! `CHARTED_PBIX_SAMPLES` is a folder of `.pbix` files. `CHARTED_VERTIPAQ_SAMPLES` is as
//! in charted-vertipaq's `tests/samples.rs`: a folder per file, by its name.
//!
//! ```sh
//! CHARTED_PBIX_SAMPLES=folder CHARTED_VERTIPAQ_SAMPLES=folder bin/heavy cargo test \
//!     --release -p charted-core --test samples -- --ignored --nocapture
//! ```

use charted_core::session::Session;
use charted_core::{App, DataRequest, Request, bundle};
use charted_model::ColumnKind;
use charted_vertipaq::{
    COLUMNS_SQL, ColumnDecoder, ColumnRow, Limits, PARTITIONS_SQL, PartitionRow, Values,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Rows, blanks, and the total of a column: a whole number, or a real.
#[derive(Debug, Clone, PartialEq)]
struct Total {
    rows: u64,
    nulls: u64,
    whole: i128,
    real: f64,
}

type Totals = BTreeMap<(String, String), Total>;

/// What the decoder reads from the unpacked files.
fn decoded(sample: &Path) -> Totals {
    let db = rusqlite::Connection::open_with_flags(
        sample.join("metadata.sqlitedb"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let file = |name: &str| std::fs::read(sample.join(name)).unwrap();
    let partitions: Vec<PartitionRow> = db
        .prepare(PARTITIONS_SQL)
        .unwrap()
        .query_map([], |r| {
            Ok(PartitionRow {
                storage_id: r.get(0)?,
                idf_file: r.get(1)?,
                idfmeta_file: r.get(2)?,
                rows: r.get(3)?,
            })
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let columns: Vec<ColumnRow> = db
        .prepare(COLUMNS_SQL)
        .unwrap()
        .query_map([], |r| {
            Ok(ColumnRow {
                table_id: r.get(0)?,
                table: r.get(1)?,
                column_id: r.get(2)?,
                name: r.get(3)?,
                kind: r.get(4)?,
                data_type: r.get(5)?,
                storage_id: r.get(6)?,
                encoding: r.get(7)?,
                stored_type: r.get(8)?,
                base_id: r.get(9)?,
                magnitude: r.get(10)?,
                dictionary_flags: r.get(11)?,
                dictionary_file: r.get(12)?,
                distinct: r.get(13)?,
                rows: r.get(14)?,
                has_nulls: r.get(15)?,
            })
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut out = Totals::new();
    for c in columns {
        let dictionary = c.dictionary_file.as_deref().map(file);
        let limits = Limits::default();
        let Ok(decoder) = ColumnDecoder::new(&c.spec().unwrap(), dictionary.as_deref(), &limits)
        else {
            continue;
        };
        let mut t = Total {
            rows: 0,
            nulls: 0,
            whole: 0,
            real: 0.0,
        };
        for p in partitions
            .iter()
            .filter(|p| Some(p.storage_id) == c.storage_id)
        {
            let idf = file(p.idf_file.as_deref().unwrap());
            let meta = file(p.idfmeta_file.as_deref().unwrap());
            let mut reader = decoder
                .partition(&idf, &meta, p.rows.map(|n| n as u64))
                .unwrap();
            while let Some(b) = reader.next_batch(50_000).unwrap() {
                t.rows += b.len() as u64;
                for i in 0..b.len() {
                    if b.is_null(i) {
                        t.nulls += 1;
                        continue;
                    }
                    match &b.values {
                        Values::Int64(v) | Values::Decimal(v) | Values::Timestamp(v) => {
                            t.whole += i128::from(v[i]);
                        }
                        Values::Double(v) => t.real += v[i],
                        Values::Boolean(v) => t.whole += i128::from(v[i]),
                        Values::Text(v) => {
                            t.whole += decoder.text().unwrap().get(v[i]).unwrap().len() as i128;
                        }
                    }
                }
            }
        }
        out.insert((c.table.clone(), c.name.clone().unwrap_or_default()), t);
    }
    out
}

/// The same from the project's tables.
fn loaded(s: &Session) -> Totals {
    let mut out = Totals::new();
    let db = s.database();
    for t in &s.project.model.tables {
        let physical: BTreeMap<String, String> = db
            .describe(&format!("\"{}\"", t.source))
            .unwrap()
            .into_iter()
            .map(|c| (c.name, c.duckdb_type))
            .collect();
        for c in &t.columns {
            let name = match &c.kind {
                ColumnKind::Data { source_column } => source_column.clone(),
                ColumnKind::Calculated { .. } => format!("__calc_{}", c.id),
            };
            let Some(kind) = physical.get(&name) else {
                continue;
            };
            let q = format!("\"{}\"", name.replace('"', "\"\""));
            let (whole, real) = match kind.as_str() {
                "VARCHAR" => (format!("strlen({q})"), "0".to_string()),
                "DOUBLE" => ("0".into(), q.clone()),
                "BLOB" => ("0".into(), "0".into()),
                "BOOLEAN" => (format!("{q}::INTEGER"), "0".into()),
                "DATE" | "TIMESTAMP" => (format!("epoch_us({q}::TIMESTAMP)"), "0".into()),
                k if k.starts_with("DECIMAL") => (format!("({q} * 10000)::HUGEINT"), "0".into()),
                _ => (q.clone(), "0".into()),
            };
            let row = db
                .json_rows(
                    &format!(
                        "SELECT count(*) AS n, count(*) - count({q}) AS z, coalesce(sum({whole})::HUGEINT, 0)::VARCHAR AS w, coalesce(fsum({real}), 0)::DOUBLE AS r FROM \"{}\"",
                        t.source
                    ),
                    None,
                )
                .unwrap();
            let v: serde_json::Value = serde_json::from_str(&row[0]).unwrap();
            out.insert(
                (t.name.clone(), c.name.clone()),
                Total {
                    rows: v["n"].as_u64().unwrap(),
                    nulls: v["z"].as_u64().unwrap(),
                    whole: v["w"].as_str().unwrap().parse().unwrap(),
                    real: v["r"].as_f64().unwrap_or(f64::NAN),
                },
            );
        }
    }
    out
}

fn same(a: &Total, b: &Total) -> bool {
    (a.rows, a.nulls, a.whole) == (b.rows, b.nulls, b.whole)
        && (a.real - b.real).abs() <= 1e-9 * a.real.abs().max(1.0)
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").chars().take(150).collect()
}

/// Everything that can be asked of the open project: (fine, no rows, failed by reason).
fn evaluate(app: &App) -> [(usize, usize, BTreeMap<String, usize>); 2] {
    let model = app.session().unwrap().project.model.clone();
    // Rows, unless the last column (the last of a visual's values) is blank in all.
    let rows = |bytes: Vec<u8>| -> usize {
        let r = arrow_ipc::reader::StreamReader::try_new(bytes.as_slice(), None).unwrap();
        let mut shown = 0;
        for b in r {
            let b = b.unwrap();
            let fields = b.schema();
            let last = (0..b.num_columns()).rev().find(|i| {
                let n = fields.field(*i).name();
                !n.starts_with("key:") && !n.starts_with("level:") && n != "order"
            });
            shown += last.map_or(0, |i| b.num_rows() - b.column(i).logical_null_count());
        }
        shown
    };
    let mut out: [(usize, usize, BTreeMap<String, usize>); 2] = Default::default();
    let mut count = |to: usize, r: Result<Vec<u8>, charted_core::ApiError>| match r {
        // A measure can well be blank over everything.
        Ok(b) if to == 1 && rows(b.clone()) == 0 => out[to].1 += 1,
        Ok(_) => out[to].0 += 1,
        Err(e) => *out[to].2.entry(first_line(&e.message)).or_default() += 1,
    };
    for t in &model.tables {
        for m in &t.measures {
            let query = serde_json::from_value(serde_json::json!({
                "values": [{ "field": { "kind": "measure", "table": t.id, "measure": m.id } }]
            }))
            .unwrap();
            count(0, app.data(DataRequest::Visual { query }));
        }
    }
    for v in model.report.pages.iter().flat_map(|p| &p.visuals) {
        if v.roles.values().all(|r| r.is_empty()) {
            let decoration = ["textbox", "shape", "image", "actionButton"];
            if !decoration.contains(&v.visual_type.as_str()) {
                println!("  without fields: {} {}", v.visual_type, v.id);
            }
            continue;
        }
        count(
            1,
            app.data(DataRequest::ReportVisual {
                visual: v.id.clone(),
                totals: false,
                filters: vec![],
                highlight: vec![],
                tag: None,
                search: None,
                roles: vec![],
            }),
        );
    }
    out
}

#[test]
#[ignore = "needs real files"]
fn real_files_keep_every_value() {
    let samples = PathBuf::from(std::env::var_os("CHARTED_PBIX_SAMPLES").expect("a folder"));
    let unpacked =
        PathBuf::from(std::env::var_os("CHARTED_VERTIPAQ_SAMPLES").expect("the unpacked models"));
    let mut files: Vec<PathBuf> = std::fs::read_dir(samples)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "pbix"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    let mut wrong = 0;
    for file in files {
        let name = file.file_stem().unwrap().to_string_lossy().to_string();
        let tmp = tempfile::tempdir().unwrap();
        let state = tmp.path().join("state");
        let start = Instant::now();
        let (dir, report) = charted_core::pbimport::import(&file, &tmp.path().join("out"))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let took = start.elapsed().as_secs_f64();
        let dates = |c: &charted_model::Table| c.name.starts_with("LocalDateTable_");
        let project = charted_core::project::Project::open(&dir).unwrap();
        println!(
            "  {} automatic date tables",
            project.model.tables.iter().filter(|t| dates(t)).count()
        );
        // Fields and filters of the report that didn't come in; where charted's own calculated tables and columns have other values.
        for s in &report.skipped {
            use charted_tmdl::read::SkipCode::*;
            if let StoredDiffers | VisualFields | FilterCondition | AutoDateTable = s.code {
                println!("  {} {}: {}", s.kind, s.name, s.reason);
            }
        }
        let open = |dir: &Path| {
            let mut app = App::new(state.clone());
            app.handle(Request::OpenProject {
                path: dir.display().to_string(),
            })
            .unwrap_or_else(|e| panic!("{name}: {}", e.message));
            app
        };
        let mut app = open(&dir);
        let got = loaded(app.session().unwrap());
        let want = decoded(&unpacked.join(&name));
        let mut checked = 0;
        for (key, g) in &got {
            match want.get(key) {
                Some(w) if same(g, w) => checked += 1,
                Some(w) => {
                    wrong += 1;
                    println!("  WRONG {key:?}: {g:?}, the file has {w:?}");
                }
                None => println!("  {key:?}: nothing to compare with, {g:?}"),
            }
        }
        println!(
            "{name}: {} of {} tables have rows, {checked} of {} columns agree, {took:.1} s",
            report.loaded,
            report.tables,
            got.len()
        );
        for (what, (fine, none, failed)) in ["measures", "visuals"].iter().zip(evaluate(&app)) {
            let n: usize = failed.values().sum();
            println!("  {what}: {fine} evaluate, {none} without rows, {n} fail");
            for (reason, n) in failed {
                println!("    {n} x {reason}");
            }
        }
        // A refresh takes nothing away; nor does losing the cache, a bundle or an export.
        let refreshed = app.handle(Request::Refresh);
        if let Err(e) = &refreshed {
            println!("  REFRESH FAILED {}", first_line(&e.message));
            wrong += 1;
        }
        let mut differs = |what: &str, app: &App| {
            let now = loaded(app.session().unwrap());
            for (key, g) in &got {
                if now.get(key).is_none_or(|n| !same(g, n)) {
                    wrong += 1;
                    println!("  {what} CHANGED {key:?}: {:?} was {g:?}", now.get(key));
                }
            }
        };
        differs("refresh", &app);
        app.handle(Request::Save).unwrap();
        let export = tmp.path().join("export");
        app.handle(Request::ExportPbip {
            dir: export.display().to_string(),
            options: None,
        })
        .unwrap_or_else(|e| panic!("{name}: export: {}", e.message));
        drop(app);
        std::fs::remove_dir_all(dir.join(".cache")).unwrap();
        differs("reopening", &open(&dir));
        let packed = tmp.path().join("p.chartedz");
        bundle::write(&dir, &packed).unwrap();
        let there = bundle::unpack(&packed, &tmp.path().join("there")).unwrap();
        differs("a bundle", &open(&there));
        let pbip = std::fs::read_dir(&export)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.extension().is_some_and(|x| x == "pbip"))
            .unwrap();
        let (_, back) = charted_core::pbimport::import(&pbip, &tmp.path().join("back"))
            .unwrap_or_else(|e| panic!("{name}: import of the export: {e}"));
        assert_eq!(
            (back.tables, back.measures, back.pages, back.visuals),
            (report.tables, report.measures, report.pages, report.visuals),
            "{name}"
        );
    }
    assert_eq!(wrong, 0);
}
