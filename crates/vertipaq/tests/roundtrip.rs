//! Columns written by the encoder in `support` must come back as they were.

mod support;

use charted_vertipaq::*;
use support::*;

fn dictionary(data_type: DataType) -> ColumnSpec {
    ColumnSpec {
        data_type,
        encoding: Encoding::Dictionary { flags: 3 },
    }
}

fn value(data_type: DataType, base: i64, magnitude: f64) -> ColumnSpec {
    ColumnSpec {
        data_type,
        encoding: Encoding::Value { base, magnitude },
    }
}

fn decoder(spec: &ColumnSpec, dictionary: Option<&[u8]>) -> ColumnDecoder {
    ColumnDecoder::new(spec, dictionary, &Limits::default()).unwrap()
}

/// All rows of some partitions, in batches of `step`, as values picked by `pick`.
fn rows<T>(
    d: &ColumnDecoder,
    partitions: &[Partition],
    step: usize,
    pick: impl Fn(&Values, usize) -> T,
) -> Vec<Option<T>> {
    let mut out = Vec::new();
    for p in partitions {
        let mut reader = d.partition(&p.idf, &p.meta, Some(p.rows)).unwrap();
        assert_eq!(reader.rows(), p.rows);
        while let Some(batch) = reader.next_batch(step).unwrap() {
            assert!((1..=step).contains(&batch.len()));
            for i in 0..batch.len() {
                out.push((!batch.is_null(i)).then(|| pick(&batch.values, i)));
            }
        }
        assert_eq!(reader.next_batch(step), Ok(None));
    }
    out
}

fn long(v: &Values, i: usize) -> i64 {
    match v {
        Values::Int64(v) | Values::Decimal(v) | Values::Timestamp(v) => v[i],
        other => panic!("{other:?}"),
    }
}

fn real(v: &Values, i: usize) -> f64 {
    match v {
        Values::Double(v) => v[i],
        other => panic!("{other:?}"),
    }
}

/// Runs of random lengths, some nulls, ids up to `top`.
fn random_ids(random: &mut Random, count: usize, top: u32, nulls: bool) -> Vec<Option<u32>> {
    let mut ids = Vec::new();
    while ids.len() < count {
        let id = 3 + (random.next() % u64::from(top - 2)) as u32;
        let id = (!(nulls && random.below(5) == 0)).then_some(id);
        let run = [1, 1, 1, 2, 63, 64, 65, 300][random.below(8)];
        ids.extend(std::iter::repeat_n(id, run));
    }
    ids.truncate(count);
    ids
}

#[test]
fn every_bit_width_with_and_without_nulls() {
    let mut random = Random(1);
    let spec = value(DataType::Int64, 0, 1.0);
    let d = decoder(&spec, None);
    for width in WIDTHS {
        let top = if width >= 31 {
            i32::MAX as u32
        } else {
            (1 << width) + 1
        };
        for nulls in [false, true] {
            for (run, stale) in [(64, 0), (usize::MAX, u32::MAX), (1, 7)] {
                let ids = random_ids(&mut random, 1500, top, nulls);
                let style = SegmentStyle { run, width, stale };
                let p = partition(&[&ids], &style);
                let want: Vec<_> = ids.iter().map(|id| id.map(i64::from)).collect();
                for step in [1, 63, 64, 1000, usize::MAX] {
                    let got = rows(&d, std::slice::from_ref(&p), step, long);
                    assert!(got == want, "width {width}, nulls {nulls}, step {step}");
                }
            }
        }
    }
}

/// Each segment has its own lowest id, and its own answer to whether it has nulls. No
/// public file with several segments was at hand, so this only shows that the reading
/// follows the specification.
#[test]
fn segments_and_partitions_follow_each_other() {
    let mut random = Random(2);
    let d = decoder(&value(DataType::Int64, 10, 1.0), None);
    let segments: Vec<Vec<Option<u32>>> = (0..6)
        .map(|i| {
            random_ids(&mut random, 700, 90, i % 2 == 0)
                .into_iter()
                .map(|id| id.map(|id| id + 1000 * i))
                .collect()
        })
        .collect();
    let style = SegmentStyle::default();
    let nothing: &Ids = &[];
    let only_nulls = vec![None; 200];
    let parts = [
        partition(&[&segments[0], &segments[1], &segments[2]], &style),
        // An empty table or partition has one segment without rows, or none.
        partition(&[nothing], &style),
        partition(&[], &style),
        partition(
            &[
                &segments[3],
                &only_nulls,
                &segments[4],
                nothing,
                &segments[5],
            ],
            &style,
        ),
    ];
    let want: Vec<_> = [
        &segments[0],
        &segments[1],
        &segments[2],
        &segments[3],
        &only_nulls,
        &segments[4],
        &segments[5],
    ]
    .into_iter()
    .flatten()
    .map(|id| id.map(|id| i64::from(id) + 10))
    .collect();
    assert_eq!(rows(&d, &parts, 256, long), want);

    let mut tally = Tally::new();
    for p in &parts {
        d.partition(&p.idf, &p.meta, None)
            .unwrap()
            .tally(&mut tally)
            .unwrap();
    }
    let distinct: std::collections::HashSet<_> = want.iter().collect();
    assert_eq!(tally.rows, want.len() as u64);
    assert_eq!(
        tally.nulls,
        want.iter().filter(|v| v.is_none()).count() as u64
    );
    assert_eq!(tally.distinct(), distinct.len() as u64);
}

/// Newer files put the segment list behind the ids, in one `.idfx` file.
#[test]
fn a_combined_file_splits_into_its_parts() {
    let mut random = Random(7);
    let a = random_ids(&mut random, 700, 90, true);
    let b = random_ids(&mut random, 300, 90, false);
    let style = SegmentStyle::default();
    for p in [
        partition(&[&a], &style),
        partition(&[&a, &b], &style),
        partition(&[], &style),
    ] {
        let mut file = p.idf.clone();
        file.extend(&p.meta);
        file.extend([0u8; 92]);
        let (idf, meta) = split_idfx(&file).unwrap();
        assert_eq!(idf, p.idf);
        assert!(meta.starts_with(&p.meta));
        let d = decoder(&value(DataType::Int64, 10, 1.0), None);
        d.partition(idf, meta, None).unwrap();
        // Without the list, or cut inside the ids, it is an error and not a loop.
        assert!(split_idfx(&p.idf).is_err());
        assert!(split_idfx(&file[..p.idf.len() / 2]).is_err());
    }
    let mut endless = u64::MAX.to_le_bytes().to_vec();
    endless.extend([0u8; 64]);
    assert!(split_idfx(&endless).is_err());
}

#[test]
fn row_numbers_count_across_segments() {
    let d = decoder(&value(DataType::Int64, -3, 1.0), None);
    let want: Vec<_> = (0..1200).map(Some).collect();
    assert_eq!(rows(&d, &[row_numbers(&[1000, 200])], 300, long), want);
    assert_eq!(rows(&d, &[row_numbers(&[0])], 300, long), vec![]);
}

#[test]
fn whole_numbers_keep_all_their_digits() {
    let values = [i64::MIN, -(1 << 53) - 1, -1, 0, 1, (1 << 53) + 1, i64::MAX];
    let ids: Vec<_> = (3..10).map(Some).collect();
    let p = [partition(&[&ids], &SegmentStyle::default())];
    let want: Vec<_> = values.iter().map(|v| Some(*v)).collect();
    let file = long_dictionary(&values, 8);
    for data_type in [DataType::Int64, DataType::Decimal] {
        let d = decoder(&dictionary(data_type), Some(&file));
        assert_eq!(rows(&d, &p, 100, long), want);
    }
    // As a real they would not.
    let spec = dictionary(DataType::Double);
    assert!(ColumnDecoder::new(&spec, Some(&file), &Limits::default()).is_err());

    let small = [i32::MIN as i64, -1, 0, i32::MAX as i64];
    let p = [partition(&[&ids[..4]], &SegmentStyle::default())];
    let d = decoder(
        &dictionary(DataType::Int64),
        Some(&long_dictionary(&small, 4)),
    );
    assert_eq!(rows(&d, &p, 100, long), small.map(Some));
}

#[test]
fn reals_dates_currency_and_booleans() {
    let ids = [Some(3), Some(4), None, Some(5)];
    let p = [partition(&[&ids], &SegmentStyle::default())];

    let d = decoder(
        &dictionary(DataType::Double),
        Some(&real_dictionary(&[0.1, -2.5, 1e300])),
    );
    assert_eq!(
        rows(&d, &p, 9, real),
        [Some(0.1), Some(-2.5), None, Some(1e300)]
    );

    // Midnight, a second to midnight, and a time before 1970.
    let dates = [45_351.0, 45_351.0 + 86_399.0 / 86_400.0, 1.25];
    let d = decoder(
        &dictionary(DataType::DateTime),
        Some(&real_dictionary(&dates)),
    );
    let day = 86_400_000_000;
    let want = [
        Some(19_782 * day),
        Some(19_783 * day - 1_000_000),
        None,
        Some(-25_568 * day + day / 4),
    ];
    assert_eq!(rows(&d, &p, 9, long), want);
    let d = decoder(&value(DataType::DateTime, 45_348, 1.0), None);
    let want = [
        Some(19_782 * day),
        Some(19_783 * day),
        None,
        Some(19_784 * day),
    ];
    assert_eq!(rows(&d, &p, 9, long), want);

    // Stored in ten-thousandths: 0.5000, 0.6000 and 0.7000.
    let d = decoder(&value(DataType::Decimal, 2, 0.001), None);
    assert_eq!(
        rows(&d, &p, 9, long),
        [Some(5000), Some(6000), None, Some(7000)]
    );

    let d = decoder(&value(DataType::Double, -10_849, 100.0), None);
    let want = [Some(-108.46), Some(-108.45), None, Some(-108.44)];
    assert_eq!(rows(&d, &p, 9, real), want);

    let d = decoder(&value(DataType::Boolean, -3, 1.0), None);
    let flags = partition(&[&ids[..3]], &SegmentStyle::default());
    let got = rows(
        &d,
        &[flags],
        9,
        |v, i| matches!(v, Values::Boolean(v) if v[i]),
    );
    assert_eq!(got, [Some(false), Some(true), None]);
    // The third value would be 2.
    let mut r = d.partition(&p[0].idf, &p[0].meta, None).unwrap();
    assert!(r.next_batch(9).is_err());
}

fn texts(d: &ColumnDecoder, p: &Partition) -> Vec<Option<String>> {
    rows(d, std::slice::from_ref(p), 100, |v, i| match v {
        Values::Text(v) => d.text().unwrap().get(v[i]).unwrap().to_string(),
        other => panic!("{other:?}"),
    })
}

#[test]
fn text_of_every_kind() {
    let latin: Vec<_> = ["", "b", "Female", "Male", "é ÿ", ""].map(utf16).to_vec();
    let greek: Vec<_> = ["αβγ", "", "ωωω"].map(utf16).to_vec();
    let mixed: Vec<_> = ["日本語", "😀 a 👩‍👩‍👧", "", "ab", "العربية"]
        .map(utf16)
        .to_vec();
    let one = vec![utf16("aaaa"), utf16("a")];
    let pages = [
        (Coding::One, latin.clone()),
        (Coding::Plain, mixed.clone()),
        (Coding::Many, mixed),
        (Coding::One, greek.clone()),
        (Coding::Plain, vec![]),
        (Coding::Many, greek),
        (Coding::One, one),
        (Coding::Plain, latin),
    ];
    let want: Vec<String> = pages
        .iter()
        .flat_map(|p| &p.1)
        .map(|s| String::from_utf16(s).unwrap())
        .collect();
    let ids: Vec<_> = (3..3 + want.len() as u32).map(Some).collect();
    // A null and an empty string stay two things.
    let ids = [&ids[..], &[None]].concat();
    let p = partition(&[&ids], &SegmentStyle::default());
    for hash in [true, false] {
        let file = text_dictionary(&pages, hash);
        let spec = ColumnSpec {
            data_type: DataType::Text,
            encoding: Encoding::Dictionary {
                flags: 2 + i64::from(hash),
            },
        };
        let d = decoder(&spec, Some(&file));
        let t = d.text().unwrap();
        assert_eq!(t.iter().collect::<Vec<_>>(), want);
        assert_eq!((t.len(), t.replaced()), (want.len(), 0));
        assert_eq!(t.get(want.len() as u32), None);
        let got = texts(&d, &p);
        assert_eq!(
            got[..want.len()],
            want.iter().cloned().map(Some).collect::<Vec<_>>()
        );
        assert_eq!(got[want.len()], None);
    }
}

#[test]
fn half_a_surrogate_pair_is_replaced_and_counted() {
    let strings = vec![vec![0x61, 0xD83D], vec![0xDE00, 0xD83D, 0xDE00]];
    for coding in [Coding::Plain, Coding::Many] {
        let file = text_dictionary(&[(coding, strings.clone())], true);
        let d = decoder(&dictionary(DataType::Text), Some(&file));
        let t = d.text().unwrap();
        assert_eq!(t.iter().collect::<Vec<_>>(), ["a\u{FFFD}", "\u{FFFD}😀"]);
        assert_eq!(t.replaced(), 2);
    }
}

/// Skewed text makes codes of up to 15 bits.
#[test]
fn long_huffman_codes() {
    let mut random = Random(3);
    let mut strings: Vec<Vec<u16>> = Vec::new();
    for symbol in 0..200u16 {
        let count = 1usize << (15 - symbol.min(14));
        strings.extend(vec![vec![symbol + 33]; count / 4 + 1]);
    }
    for i in (1..strings.len()).rev() {
        strings.swap(i, random.below(i + 1));
    }
    let strings: Vec<Vec<u16>> = strings.chunks(23).map(<[_]>::concat).collect();
    for coding in [Coding::One, Coding::Many] {
        let file = text_dictionary(&[(coding, strings.clone())], true);
        let lengths = 103 + usize::from(coding == Coding::One);
        let lengths = &file[lengths..lengths + 128];
        assert_eq!(lengths.iter().map(|b| (b & 15).max(b >> 4)).max(), Some(15));
        let d = decoder(&dictionary(DataType::Text), Some(&file));
        let got: Vec<Vec<u16>> = d.text().unwrap().iter().map(utf16).collect();
        assert!(got == strings, "{coding:?}");
    }
}

/// The example in [MS-XLDM] 2.7.4.2: "Female" and "Male" in 25 bits.
#[test]
fn the_specifications_huffman_example() {
    let mut page = Vec::new();
    put32(&mut page, 25);
    put32(&mut page, 703_121);
    let bits: Vec<bool> = "1000011111001001011100100"
        .chars()
        .map(|c| c == '1')
        .collect();
    let stream = pack_bits(&bits);
    put64(&mut page, stream.len() as u64);
    page.push(0);
    put32(&mut page, 3);
    let mut lengths = [0u8; 128];
    for (symbol, length) in [(70, 3), (77, 3), (97, 3), (101, 2), (108, 2), (109, 3)] {
        lengths[symbol / 2] |= length << (4 * (symbol % 2));
    }
    page.extend(lengths);
    put64(&mut page, stream.len() as u64);
    page.extend(stream);

    // An ordinary dictionary of two strings, with its page's store exchanged.
    let file = text_dictionary(
        &[(Coding::One, ["Female", "Male"].map(utf16).to_vec())],
        true,
    );
    let store = 28 + 25 + 30;
    let tail = file.len() - 32;
    let mut file = [&file[..store], &page, &file[tail..]].concat();
    let handles = file.len() - 16;
    file[handles + 8..handles + 12].copy_from_slice(&15u32.to_le_bytes());
    let d = decoder(&dictionary(DataType::Text), Some(&file));
    assert_eq!(
        d.text().unwrap().iter().collect::<Vec<_>>(),
        ["Female", "Male"]
    );
}

#[test]
fn a_dictionary_column_without_a_file_has_only_nulls() {
    let p = [partition(&[&[None; 117]], &SegmentStyle::default())];
    for data_type in [DataType::Int64, DataType::DateTime, DataType::Decimal] {
        let d = decoder(&dictionary(data_type), None);
        assert_eq!(rows(&d, &p, 50, long), vec![None; 117]);
    }
    let d = decoder(&dictionary(DataType::Text), None);
    assert_eq!(texts(&d, &p[0]), vec![None; 117]);
    // A row with a value then has nowhere to get it.
    let p = partition(&[&[Some(3)]], &SegmentStyle::default());
    let mut r = d.partition(&p.idf, &p.meta, None).unwrap();
    assert!(matches!(r.next_batch(9), Err(Error::Corrupt(_))));
}

#[test]
fn types_that_cannot_be_read_say_so() {
    let file = text_dictionary(&[(Coding::Plain, vec![utf16("AAAA")])], true);
    for data_type in [DataType::Binary, DataType::Other] {
        let d = ColumnDecoder::new(&dictionary(data_type), Some(&file), &Limits::default());
        assert!(matches!(d.err(), Some(Error::Unsupported(_))));
    }
    // Text where numbers should be, and the reverse.
    for (data_type, file) in [
        (DataType::Int64, &file),
        (DataType::Text, &long_dictionary(&[1], 8)),
        (DataType::Int64, &real_dictionary(&[1.0])),
    ] {
        let d = ColumnDecoder::new(&dictionary(data_type), Some(file), &Limits::default());
        assert!(matches!(d.err(), Some(Error::Unsupported(_))));
    }

    let row = ColumnRow {
        data_type: Some(17),
        ..Default::default()
    };
    assert!(matches!(row.spec(), Err(Error::Unsupported(_))));
}
