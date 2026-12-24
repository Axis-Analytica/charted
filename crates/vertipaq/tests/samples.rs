//! Checks real files, which are not in the repository.
//!
//! `CHARTED_VERTIPAQ_SAMPLES` names a folder with one folder per `.pbix`. Each holds the
//! files of its unpacked model under the names the metadata gives them
//! (`StorageFile.FileName`), and `metadata.sqlitedb`.
//!
//! ```sh
//! CHARTED_VERTIPAQ_SAMPLES=folder bin/heavy cargo test --release -p charted-vertipaq \
//!     --test samples -- --ignored --nocapture agrees
//! ```

mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use charted_vertipaq::*;
use support::{Random, damage};

fn samples() -> Vec<PathBuf> {
    let root = std::env::var_os("CHARTED_VERTIPAQ_SAMPLES").expect("CHARTED_VERTIPAQ_SAMPLES");
    let mut found: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("metadata.sqlitedb").exists())
        .collect();
    found.sort();
    assert!(!found.is_empty(), "no samples in that folder");
    found
}

struct Column {
    row: ColumnRow,
    dictionary: Option<Vec<u8>>,
    partitions: Vec<(PartitionRow, Vec<u8>, Vec<u8>)>,
}

fn load(sample: &Path) -> (rusqlite::Connection, Vec<Column>) {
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
        .map(|row| row.unwrap())
        .collect();
    let columns = db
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
        .map(|row| {
            let row = row.unwrap();
            Column {
                dictionary: row.dictionary_file.as_deref().map(file),
                partitions: partitions
                    .iter()
                    .filter(|p| Some(p.storage_id) == row.storage_id)
                    .map(|p| {
                        let idf = file(p.idf_file.as_deref().unwrap());
                        (p.clone(), idf, file(p.idfmeta_file.as_deref().unwrap()))
                    })
                    .collect(),
                row,
            }
        })
        .collect();
    (db, columns)
}

/// Every column decodes, and has the rows, nulls and distinct values the engine recorded.
#[test]
#[ignore = "needs real files"]
fn agrees_with_the_engines_statistics() {
    for sample in samples() {
        let (db, columns) = load(&sample);
        let (mut read, mut binary, mut row_numbers, mut cells) = (0, 0, 0, 0);
        for c in &columns {
            let name = format!("{:?} {}[{:?}]", sample, c.row.table, c.row.name);
            let spec = c.row.spec().unwrap();
            if spec.data_type == DataType::Binary {
                let e = ColumnDecoder::new(&spec, c.dictionary.as_deref(), &Limits::default());
                assert!(matches!(e.err(), Some(Error::Unsupported(_))), "{name}");
                binary += 1;
                continue;
            }
            let limits = Limits::default();
            let decoder = ColumnDecoder::new(&spec, c.dictionary.as_deref(), &limits)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let is_row_number = ColumnKind::from_number(c.row.kind) == Some(ColumnKind::RowNumber);
            let mut tally = Tally::new();
            let (mut rows, mut nulls) = (0u64, 0u64);
            for (p, idf, meta) in &c.partitions {
                let open = || {
                    decoder
                        .partition(idf, meta, p.rows.map(|n| n as u64))
                        .unwrap_or_else(|e| panic!("{name}: {e}"))
                };
                let mut reader = open();
                while let Some(b) = reader.next_batch(50_000).unwrap() {
                    if let (true, Values::Int64(v)) = (is_row_number, &b.values) {
                        assert!(v.iter().zip(rows..).all(|(v, n)| *v == n as i64), "{name}");
                    }
                    rows += b.len() as u64;
                    nulls += (0..b.len()).filter(|i| b.is_null(*i)).count() as u64;
                }
                if !is_row_number {
                    open().tally(&mut tally).unwrap();
                }
            }
            assert_eq!(Some(rows as i64), c.row.rows, "{name}");
            if is_row_number {
                row_numbers += 1;
                continue;
            }
            assert_eq!((tally.rows, tally.nulls), (rows, nulls), "{name}");
            c.row
                .check(&tally)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            if let Some(t) = decoder.text() {
                assert_eq!(t.replaced(), 0, "{name}");
            }
            read += 1;
            cells += rows;
        }
        let sorted = sorted_order(&sample, &db, &columns);
        println!(
            "{}: {read} columns read ({cells} values), {row_numbers} row number columns, \
             {binary} binary; {sorted} in the engine's sort order",
            sample.file_name().unwrap().display()
        );
    }
}

/// The engine keeps, for most columns, the ids in the order of their values
/// (`H$...POS_TO_ID`, 32 bits each). The decoded values must be in that order too, which
/// a shifted or shuffled dictionary would not be. Text is left out: it sorts by the
/// rules of a Windows language.
fn sorted_order(sample: &Path, db: &rusqlite::Connection, columns: &[Column]) -> usize {
    let mut query = db
        .prepare(
            "SELECT h.ColumnID, f.FileName
             FROM AttributeHierarchy h
             JOIN AttributeHierarchyStorage s ON s.ID = h.AttributeHierarchyStorageID
             JOIN [Column] c ON c.TableID = s.SystemTableID
                AND COALESCE(c.ExplicitName, c.InferredName) = 'POS_TO_ID'
             JOIN ColumnPartitionStorage p ON p.ColumnStorageID = c.ColumnStorageID
             JOIN StorageFile f ON f.ID = p.StorageFileID",
        )
        .unwrap();
    let mut checked = 0;
    let mut rows = query.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        let id: i64 = row.get(0).unwrap();
        let Some(c) = columns.iter().find(|c| c.row.column_id == id) else {
            continue;
        };
        let spec = c.row.spec().unwrap();
        if matches!(spec.data_type, DataType::Text | DataType::Binary) {
            continue;
        }
        let file = std::fs::read(sample.join(row.get::<_, String>(1).unwrap())).unwrap();
        let ids: Vec<Option<u32>> = file[8..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .take(c.row.distinct.unwrap() as usize)
            .filter(|id| *id > support::NULL)
            .map(Some)
            .collect();
        // Look the ids up by putting them in a column of their own.
        let style = support::SegmentStyle::default();
        let p = support::partition(&[&ids], &style);
        let decoder =
            ColumnDecoder::new(&spec, c.dictionary.as_deref(), &Limits::default()).unwrap();
        let mut reader = decoder.partition(&p.idf, &p.meta, None).unwrap();
        let mut last = f64::NEG_INFINITY;
        let mut last_long = i64::MIN;
        while let Some(b) = reader.next_batch(MAX_BATCH).unwrap() {
            for i in 0..b.len() {
                let ordered = match &b.values {
                    Values::Int64(v) | Values::Decimal(v) | Values::Timestamp(v) => {
                        let ordered = v[i] > last_long || (i == 0 && v[i] == last_long);
                        last_long = v[i];
                        ordered
                    }
                    Values::Double(v) => {
                        let ordered = v[i] > last;
                        last = v[i];
                        ordered
                    }
                    other => panic!("{other:?}"),
                };
                assert!(ordered, "{}[{:?}] at {i}", c.row.table, c.row.name);
            }
        }
        checked += 1;
    }
    checked
}

/// Damages real files for `CHARTED_VERTIPAQ_MINUTES` (20) with seeds from
/// `CHARTED_VERTIPAQ_SEED` (1) on. Each must give an answer or an error, quickly.
#[test]
#[ignore = "needs real files, and takes 20 minutes"]
fn survives_damage_to_real_files() {
    let number =
        |name: &str, default: u64| std::env::var(name).map_or(default, |v| v.parse().unwrap());
    let end = Instant::now() + Duration::from_secs(60 * number("CHARTED_VERTIPAQ_MINUTES", 20));
    let first = number("CHARTED_VERTIPAQ_SEED", 1);
    let columns: Vec<Column> = samples().iter().flat_map(|s| load(s).1).collect();
    let limits = Limits {
        max_rows: 3_000_000,
        max_text_bytes: 50_000_000,
    };
    let (mut runs, mut errors, mut slowest) = (0u64, [0u64; 4], Duration::ZERO);
    for seed in first.. {
        if Instant::now() > end {
            break;
        }
        let mut random = Random(seed);
        let c = &columns[random.below(columns.len())];
        let Ok(spec) = c.row.spec() else { continue };
        let mut dictionary = c.dictionary.clone();
        let (p, idf, meta) = &c.partitions[0];
        let (mut idf, mut meta) = (idf.clone(), meta.clone());
        match (random.below(3), &mut dictionary) {
            (0, Some(d)) => damage(d, &mut random),
            (1, _) => damage(&mut idf, &mut random),
            _ => damage(&mut meta, &mut random),
        }
        let start = Instant::now();
        // A panic names its seed.
        let outcome = std::panic::catch_unwind(|| {
            let decoder = ColumnDecoder::new(&spec, dictionary.as_deref(), &limits)?;
            let rows = (seed % 2 == 0).then_some(p.rows.unwrap() as u64);
            let mut reader = decoder.partition(&idf, &meta, rows)?;
            let mut rows = 0;
            while let Some(batch) = reader.next_batch(10_000)? {
                rows += batch.len() as u64;
            }
            assert!(rows == reader.rows() && rows <= limits.max_rows);
            Ok(())
        });
        let took = start.elapsed();
        assert!(took < Duration::from_secs(20), "seed {seed} took {took:?}");
        slowest = slowest.max(took);
        runs += 1;
        match outcome {
            Err(_) => panic!("seed {seed} panicked"),
            Ok(Ok(())) => {}
            Ok(Err(Error::Truncated(_))) => errors[0] += 1,
            Ok(Err(Error::Corrupt(_))) => errors[1] += 1,
            Ok(Err(Error::Unsupported(_))) => errors[2] += 1,
            Ok(Err(Error::Limit(_))) => errors[3] += 1,
        }
    }
    println!(
        "{runs} damaged columns: {} truncated, {} corrupt, {} unsupported, {} over a limit, \
         {} read; slowest {slowest:?}",
        errors[0],
        errors[1],
        errors[2],
        errors[3],
        runs - errors.iter().sum::<u64>()
    );
}
