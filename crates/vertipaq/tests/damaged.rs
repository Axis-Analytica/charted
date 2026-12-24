//! Damaged and hostile files must give an error or an answer: never a panic, a hang or
//! an allocation by a size the file merely claims.

mod support;

use std::time::{Duration, Instant};

use charted_vertipaq::*;
use support::*;

const SMALL: Limits = Limits {
    max_rows: 100_000,
    max_text_bytes: 1 << 20,
};

struct Column {
    spec: ColumnSpec,
    dictionary: Option<Vec<u8>>,
    files: Partition,
}

/// Small columns of every kind.
fn columns() -> Vec<Column> {
    let mut random = Random(9);
    let mut ids = |top: u32, nulls: bool| -> Vec<Option<u32>> {
        let mut ids = Vec::new();
        while ids.len() < 400 {
            let id = 3 + random.below(top as usize) as u32;
            let run = [1, 1, 3, 70][random.below(4)];
            let id = (!nulls || random.below(4) > 0).then_some(id);
            ids.extend(vec![id; run]);
        }
        ids
    };
    let words = ["", "a", "Female", "Male", "é"].map(utf16).to_vec();
    let wide = ["日本語", "😀", "", "ab", "x"].map(utf16).to_vec();
    let texts = text_dictionary(
        &[
            (Coding::One, words.clone()),
            (Coding::Plain, wide.clone()),
            (Coding::Many, wide),
            (Coding::Plain, words),
        ],
        true,
    );
    let longs: Vec<i64> = (0..20).map(|n| n * n * n - 500).collect();
    let reals: Vec<f64> = (0..20).map(|n| 45_000.0 + f64::from(n) / 7.0).collect();
    let found = Encoding::Dictionary { flags: 3 };
    let worked_out = |base, magnitude| Encoding::Value { base, magnitude };
    let style = SegmentStyle::default();
    let mut all = Vec::new();
    for (data_type, encoding, dictionary, top) in [
        (DataType::Text, found, Some(texts), 20),
        (DataType::Int64, found, Some(long_dictionary(&longs, 4)), 20),
        (
            DataType::Decimal,
            found,
            Some(long_dictionary(&longs, 8)),
            20,
        ),
        (DataType::Double, found, Some(real_dictionary(&reals)), 20),
        (DataType::DateTime, found, Some(real_dictionary(&reals)), 20),
        (DataType::Int64, worked_out(-3, 1.0), None, 5000),
        (DataType::Double, worked_out(-300, 100.0), None, 1 << 20),
        (DataType::DateTime, worked_out(40_000, 1.0), None, 300),
        (DataType::Boolean, worked_out(-3, 1.0), None, 2),
    ] {
        for nulls in [false, true] {
            let (a, b) = (ids(top, nulls), ids(top, false));
            all.push(Column {
                spec: ColumnSpec {
                    data_type,
                    encoding,
                },
                dictionary: dictionary.clone(),
                files: partition(&[&a, &b], &style),
            });
        }
    }
    all.push(Column {
        spec: ColumnSpec {
            data_type: DataType::Int64,
            encoding: worked_out(-3, 1.0),
        },
        dictionary: None,
        files: row_numbers(&[300, 40]),
    });
    all
}

fn read(
    spec: &ColumnSpec,
    dictionary: Option<&[u8]>,
    idf: &[u8],
    meta: &[u8],
    limits: &Limits,
) -> Result<u64> {
    let decoder = ColumnDecoder::new(spec, dictionary, limits)?;
    if let Some(text) = decoder.text() {
        assert!(text.text().len() <= limits.max_text_bytes);
        assert_eq!(text.iter().map(str::len).sum::<usize>(), text.text().len());
    }
    let mut reader = decoder.partition(idf, meta, None)?;
    let mut rows = 0;
    while let Some(batch) = reader.next_batch(1000)? {
        assert!((1..=1000).contains(&batch.len()));
        rows += batch.len() as u64;
    }
    assert!(rows == reader.rows() && rows <= limits.max_rows);
    if let Err(e) = decoder.partition(idf, meta, None)?.tally(&mut Tally::new()) {
        assert!(matches!(e, Error::Unsupported(_)));
    }
    Ok(rows)
}

#[test]
fn random_damage() {
    let columns = columns();
    let (mut failed, mut slowest) = (0, Duration::ZERO);
    let runs = 40_000;
    for seed in 0..runs {
        let mut random = Random(seed);
        let c = &columns[random.below(columns.len())];
        let mut dictionary = c.dictionary.clone();
        let mut files = c.files.clone();
        match (random.below(3), &mut dictionary) {
            (0, Some(d)) => damage(d, &mut random),
            (1, _) => damage(&mut files.idf, &mut random),
            _ => damage(&mut files.meta, &mut random),
        }
        let start = Instant::now();
        let outcome = std::panic::catch_unwind(|| {
            read(
                &c.spec,
                dictionary.as_deref(),
                &files.idf,
                &files.meta,
                &SMALL,
            )
        });
        slowest = slowest.max(start.elapsed());
        failed += u64::from(outcome.unwrap_or_else(|_| panic!("seed {seed}")).is_err());
    }
    // Much of the damage lands in values, which nothing can tell from others.
    assert!(failed > runs / 4, "only {failed} of {runs} were errors");
    assert!(slowest < Duration::from_secs(5), "{slowest:?}");
}

#[test]
fn every_cut_is_noticed() {
    for c in columns() {
        let whole = |dictionary: Option<&[u8]>, idf: &[u8], meta: &[u8]| {
            read(&c.spec, dictionary, idf, meta, &SMALL)
        };
        let (d, idf, meta) = (c.dictionary.as_deref(), &c.files.idf[..], &c.files.meta[..]);
        assert_eq!(whole(d, idf, meta), Ok(c.files.rows));
        for cut in 0..idf.len() {
            assert!(whole(d, &idf[..cut], meta).is_err(), "{:?} {cut}", c.spec);
        }
        for cut in 0..meta.len() {
            assert!(whole(d, idf, &meta[..cut]).is_err(), "{:?} {cut}", c.spec);
        }
        for cut in 0..d.map_or(0, <[u8]>::len) {
            let d = d.map(|d| &d[..cut]);
            assert!(whole(d, idf, meta).is_err(), "{:?} {cut}", c.spec);
        }
        // Zeros after the end are allowed ([MS-XLDM] 2.3.1.1, 2.3.2.1.1.2, 2.3.2.1.2.5).
        let padded = |b: &[u8]| [b, &[0; 9]].concat();
        let d = d.map(padded);
        assert_eq!(whole(d.as_deref(), &padded(idf), meta), Ok(c.files.rows));
    }
}

const NUMBERS: ColumnSpec = ColumnSpec {
    data_type: DataType::Int64,
    encoding: Encoding::Value {
        base: 0,
        magnitude: 1.0,
    },
};

/// 300 bytes that claim `rows` rows, honestly as the format goes.
fn one_run(rows: u32, class: u32, id: u32) -> Partition {
    let mut p = Partition {
        rows: rows.into(),
        ..Default::default()
    };
    p.meta.extend(b"<1:CP\0");
    put64(&mut p.meta, 1);
    let stats = Stats {
        rows: rows.into(),
        class,
        words: 2,
        min: 3,
        max: i32::MAX as u32,
        nulls: false,
        packed: if id > i32::MAX as u32 { rows.into() } else { 0 },
    };
    stats.write(&mut p.meta);
    p.meta.extend(b"CP:1>\0");
    put64(&mut p.idf, 1);
    put32(&mut p.idf, id);
    put32(&mut p.idf, rows);
    put64(&mut p.idf, 0);
    p
}

#[test]
fn a_claim_of_billions_of_rows() {
    let decoder = ColumnDecoder::new(&NUMBERS, None, &SMALL).unwrap();
    let all = Limits::default();
    let willing = ColumnDecoder::new(&NUMBERS, None, &all).unwrap();
    for (class, id) in [(703_031, 7), (703_067, u32::MAX)] {
        let p = one_run(2_000_000_000, class, id);
        let refused = decoder.partition(&p.idf, &p.meta, None);
        assert!(matches!(refused.err(), Some(Error::Limit(_))));
        // The caller who allows it still gets no more at once than a batch.
        let mut reader = willing.partition(&p.idf, &p.meta, Some(p.rows)).unwrap();
        let batch = reader.next_batch(usize::MAX).unwrap().unwrap();
        assert_eq!(batch.len(), MAX_BATCH);
        // The table has another row count.
        assert!(willing.partition(&p.idf, &p.meta, Some(5)).is_err());
    }
    // Packed rows that aren't there.
    let p = one_run(1000, 703_031, u32::MAX);
    assert!(decoder.partition(&p.idf, &p.meta, None).is_err());
}

/// Row counts that only add up when the sum overflows.
#[test]
fn row_counts_that_overflow() {
    let mut meta = b"<1:CP\0".to_vec();
    put64(&mut meta, 2);
    for rows in [u64::MAX, 2] {
        let stats = Stats {
            rows,
            class: 703_031,
            words: 0,
            min: 3,
            max: 3,
            nulls: false,
            packed: 0,
        };
        stats.write(&mut meta);
    }
    meta.extend(b"CP:1>\0");
    let decoder = ColumnDecoder::new(&NUMBERS, None, &Limits::default()).unwrap();
    let r = decoder.partition(&[0; 32], &meta, None);
    assert!(matches!(r.err(), Some(Error::Limit(_))));
}

#[test]
fn ids_outside_their_range() {
    let decoder = ColumnDecoder::new(&NUMBERS, None, &SMALL).unwrap();
    // 2 is null, but the segment says it has none.
    for id in [0, 1, 2] {
        let p = one_run(100, 703_031, id);
        assert!(decoder.partition(&p.idf, &p.meta, None).is_err(), "{id}");
    }
}

#[test]
fn text_beyond_the_limit() {
    let page = (Coding::One, vec![vec![0x61; 5000]; 10]);
    let file = text_dictionary(&[page], true);
    let spec = ColumnSpec {
        data_type: DataType::Text,
        encoding: Encoding::Dictionary { flags: 3 },
    };
    for (max_text_bytes, fits) in [(50_000, true), (49_999, false), (0, false)] {
        let limits = Limits {
            max_text_bytes,
            ..SMALL
        };
        let d = ColumnDecoder::new(&spec, Some(&file), &limits);
        assert_eq!(d.is_ok(), fits);
        assert!(fits || matches!(d.err(), Some(Error::Limit(_))));
    }
}
