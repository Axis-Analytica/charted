//! The rows inside a `.pbix`: decoded on import, there until something newer replaces
//! them. The files are made in code, by the encoders the format crates test with.
#[path = "../../pbix/tests/common/mod.rs"]
mod common;
#[path = "../../vertipaq/tests/support/mod.rs"]
mod vertipaq;

use charted_core::pbimport::{ImportReport, import};
use charted_core::session::Session;
use charted_core::stored::{self, DataLimits};
use charted_model::{Change, ColumnKind, ColumnProperty, DataType};
use charted_tmdl::read::SkipCode;
use common::*;
use std::collections::BTreeMap;
use std::path::PathBuf;
use vertipaq::{Coding, SegmentStyle, long_dictionary, partition, real_dictionary, utf16};

const DAY: f64 = 1.0;

#[derive(Clone)]
enum Values {
    Text(Vec<Option<String>>),
    /// Whole numbers, decimals (in ten-thousandths) and booleans.
    Long(Vec<Option<i64>>),
    /// Reals, and dates as days since 1899-12-30.
    Real(Vec<Option<f64>>),
}

fn text(v: &[Option<&str>]) -> Values {
    Values::Text(v.iter().map(|v| v.map(str::to_string)).collect())
}

fn long(v: &[i64]) -> Values {
    Values::Long(v.iter().copied().map(Some).collect())
}

#[derive(Clone)]
struct Col {
    name: String,
    /// The tabular object model's number.
    ty: i64,
    format: Option<&'static str>,
    expression: Option<&'static str>,
    /// Column of a calculated table.
    of_table: bool,
    values: Values,
    /// Changes the finished `.idf` file.
    damage: bool,
}

fn col(name: &str, ty: i64, values: Values) -> Col {
    Col {
        name: name.into(),
        ty,
        format: None,
        expression: None,
        of_table: false,
        values,
        damage: false,
    }
}

fn dax(name: &str, ty: i64, expression: &'static str, values: Values) -> Col {
    Col {
        expression: Some(expression),
        ..col(name, ty, values)
    }
}

struct Tab {
    name: String,
    /// Rows of each partition, each a list of segments.
    parts: Vec<Vec<usize>>,
    /// M, or the DAX of a calculated table.
    source: String,
    calculated: bool,
    columns: Vec<Col>,
}

fn table(name: &str, source: &str, columns: Vec<Col>) -> Tab {
    let rows = columns.first().map_or(0, |c| len(&c.values));
    Tab {
        name: name.into(),
        parts: vec![vec![rows]],
        source: source.into(),
        calculated: false,
        columns,
    }
}

fn len(v: &Values) -> usize {
    match v {
        Values::Text(v) => v.len(),
        Values::Long(v) => v.len(),
        Values::Real(v) => v.len(),
    }
}

/// Each row's id and the dictionary file they look up.
fn encode(v: &Values) -> (Vec<Option<u32>>, Vec<u8>) {
    fn ids<T: Clone, K: Ord>(v: &[Option<T>], key: impl Fn(&T) -> K) -> (Vec<Option<u32>>, Vec<T>) {
        let mut seen: BTreeMap<K, u32> = BTreeMap::new();
        let mut list = Vec::new();
        let ids = v
            .iter()
            .map(|v| {
                v.as_ref().map(|v| {
                    *seen.entry(key(v)).or_insert_with(|| {
                        list.push(v.clone());
                        list.len() as u32 + 2
                    })
                })
            })
            .collect();
        (ids, list)
    }
    match v {
        Values::Text(v) => {
            let (ids, list) = ids(v, String::clone);
            let page = list.iter().map(|s| utf16(s)).collect();
            (
                ids,
                vertipaq::text_dictionary(&[(Coding::Plain, page)], true),
            )
        }
        Values::Long(v) => {
            let (ids, list) = ids(v, |v| *v);
            (ids, long_dictionary(&list, 8))
        }
        Values::Real(v) => {
            let (ids, list) = ids(v, |v| v.to_bits());
            (ids, real_dictionary(&list))
        }
    }
}

const STORAGE: &str = "
DROP TABLE [ColumnStorage];
ALTER TABLE [Column] ADD COLUMN [ColumnStorageID] INTEGER;
ALTER TABLE [Partition] ADD COLUMN [RefreshedTime] INTEGER;
CREATE TABLE [ColumnStorage] ([ID] INTEGER PRIMARY KEY, [DictionaryStorageID] INTEGER, [StoragePosition] INTEGER, [Statistics_DistinctStates] INTEGER, [Statistics_RowCount] INTEGER, [Statistics_HasNulls] INTEGER);
CREATE TABLE [DictionaryStorage] ([ID] INTEGER PRIMARY KEY, [Type] INTEGER, [DataType] INTEGER, [BaseId] INTEGER, [Magnitude] REAL, [DictionaryFlags] INTEGER, [StorageFileID] INTEGER);
CREATE TABLE [StorageFile] ([ID] INTEGER PRIMARY KEY, [FileName] TEXT);
CREATE TABLE [ColumnPartitionStorage] ([ID] INTEGER PRIMARY KEY, [ColumnStorageID] INTEGER, [PartitionStorageID] INTEGER, [StorageFileID] INTEGER, [SegmentStorageID] INTEGER);
CREATE TABLE [PartitionStorage] ([ID] INTEGER PRIMARY KEY, [StoragePosition] INTEGER, [SegmentMapStorageID] INTEGER);
CREATE TABLE [SegmentStorage] ([ID] INTEGER PRIMARY KEY, [StorageFileID] INTEGER);
CREATE TABLE [SegmentMapStorage] ([ID] INTEGER PRIMARY KEY, [RecordCount] INTEGER);
INSERT INTO [Model] VALUES (1, 'Model', 'en-GB', NULL);
";

fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// A `.pbix` with these tables and their rows. `sql` runs last, on the metadata.
fn file_with(tables: &[Tab], sql: &str) -> Vec<u8> {
    let mut db = SCHEMA.split("INSERT INTO").next().unwrap().to_string();
    db.push_str(STORAGE);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut id = 100i64;
    let mut next = || {
        id += 1;
        id
    };
    for (n, t) in tables.iter().enumerate() {
        let table = next();
        db.push_str(&format!(
            "INSERT INTO [Table] ([ID], [Name], [SystemFlags]) VALUES ({table}, {}, 0);",
            quoted(&t.name)
        ));
        let several = t.parts.len() > 1;
        let mut parts = Vec::new();
        for (k, segments) in t.parts.iter().enumerate() {
            let (part, map) = (next(), next());
            let name = if several {
                format!("{}-{k}", t.name)
            } else {
                t.name.clone()
            };
            db.push_str(&format!(
                "INSERT INTO [Partition] VALUES ({part}, {table}, {}, {}, 0, {}, 132495179416020184);\
                 INSERT INTO [SegmentMapStorage] VALUES ({map}, {});\
                 INSERT INTO [PartitionStorage] VALUES ({part}, {k}, {map});",
                quoted(&name),
                if t.calculated { 2 } else { 4 },
                quoted(&t.source),
                segments.iter().sum::<usize>(),
            ));
            parts.push(part);
        }
        for (c, column) in t.columns.iter().enumerate() {
            let cid = next();
            let kind = match (column.expression, t.calculated || column.of_table) {
                (Some(_), _) => 2,
                (None, true) => 4,
                (None, false) => 1,
            };
            let source = if t.calculated {
                format!("[{}]", column.name)
            } else {
                column.name.clone()
            };
            db.push_str(&format!(
                "INSERT INTO [Column] ([ID], [TableID], [ExplicitName], [Type], [ExplicitDataType], [InferredDataType], [SourceColumn], [Expression], [FormatString], [ColumnStorageID]) \
                 VALUES ({cid}, {table}, {}, {kind}, {ty}, {ty}, {}, {}, {}, {cid});",
                quoted(&column.name),
                if kind == 2 { "NULL".into() } else { quoted(&source) },
                column.expression.map_or("NULL".into(), quoted),
                column.format.map_or("NULL".into(), quoted),
                ty = column.ty,
            ));
            let (ids, dictionary) = encode(&column.values);
            let distinct = ids
                .iter()
                .flatten()
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            let nulls = ids.contains(&None);
            let stored = match column.values {
                Values::Text(_) => 2,
                Values::Long(_) => 6,
                Values::Real(_) => 8,
            };
            let mut put = |name: String, bytes: Vec<u8>| {
                let f = next();
                db.push_str(&format!(
                    "INSERT INTO [StorageFile] VALUES ({f}, {});",
                    quoted(&name)
                ));
                files.push((format!("T{n}.tbl\\0.prt\\{name}"), bytes));
                f
            };
            let dict = put(format!("{n}.{c}.dictionary"), dictionary);
            let mut at = 0;
            let mut storage = String::new();
            for (k, segments) in t.parts.iter().enumerate() {
                let slices: Vec<&[Option<u32>]> = segments
                    .iter()
                    .map(|n| {
                        at += n;
                        &ids[at - n..at]
                    })
                    .collect();
                let mut p = partition(&slices, &SegmentStyle::default());
                if column.damage {
                    let half = p.idf.len() / 2;
                    p.idf.truncate(half);
                }
                let idf = put(format!("{n}.{c}.{k}.idf"), p.idf);
                let meta = put(format!("{n}.{c}.{k}.idfmeta"), p.meta);
                storage.push_str(&format!(
                    "INSERT INTO [SegmentStorage] VALUES ({meta}, {meta});\
                     INSERT INTO [ColumnPartitionStorage] VALUES ({idf}, {cid}, {}, {idf}, {meta});",
                    parts[k]
                ));
            }
            db.push_str(&storage);
            db.push_str(&format!(
                "INSERT INTO [DictionaryStorage] VALUES ({cid}, 1, {stored}, 2, 0, 3, {dict});\
                 INSERT INTO [ColumnStorage] VALUES ({cid}, {cid}, {c}, {}, {}, {});",
                distinct.max(1),
                ids.len(),
                i32::from(nulls)
            ));
        }
    }
    db.push_str(sql);
    let db = database(&db);
    let mut all: Vec<(&str, &[u8])> = vec![("metadata.sqlitedb", &db)];
    all.extend(files.iter().map(|(n, b)| (n.as_str(), b.as_slice())));
    zip_of(&[
        ("Version", &wide("1.30")),
        ("DataModel", &packed(&Shape::of(&all).build(), 64 << 10)),
    ])
}

struct Made {
    tmp: tempfile::TempDir,
    dir: PathBuf,
    report: ImportReport,
}

fn bring(name: &str, tables: &[Tab]) -> Made {
    let tmp = tempfile::tempdir().unwrap();
    let file = write(tmp.path(), &format!("{name}.pbix"), &file_with(tables, ""));
    let (dir, report) = import(&file, &tmp.path().join("out")).unwrap();
    Made { tmp, dir, report }
}

fn ask(s: &Session, sql: &str) -> Vec<String> {
    s.database().json_rows(sql, None).unwrap()
}

const UNREAD: &str = "let Source = Sql.Database(\"server\", \"shop\") in Source";

/// Whole numbers past what a real holds, all in one partition.
fn sales() -> Tab {
    let v = [Some("a"), Some(""), None, Some("a"), Some("æ\"b")];
    table(
        "Sales",
        UNREAD,
        vec![
            col("Name", 2, text(&v)),
            col(
                "Big",
                6,
                Values::Long(vec![Some(i64::MAX), None, Some(-3), Some(0), Some(1 << 60)]),
            ),
            // 0.0001 apart, which a real can't tell at this size.
            col(
                "Price",
                10,
                long(&[9_007_199_254_740_993, -1, 0, 12_3400, 5]),
            ),
            col(
                "Ratio",
                8,
                Values::Real(vec![Some(0.1), Some(-1e300), None, Some(0.2), Some(0.1)]),
            ),
            col(
                "Yes",
                11,
                Values::Long(vec![Some(1), Some(0), None, Some(1), Some(0)]),
            ),
            Col {
                format: Some("Short Date"),
                ..col(
                    "Day",
                    9,
                    Values::Real(vec![
                        Some(44_000.0 * DAY),
                        None,
                        Some(1.0),
                        Some(-1.0),
                        Some(44_001.0),
                    ]),
                )
            },
            // The format shows a day; the values have times.
            Col {
                format: Some("Short Date"),
                ..col(
                    "Moment",
                    9,
                    Values::Real(vec![
                        Some(44_000.5),
                        None,
                        Some(1.25),
                        Some(2.0),
                        Some(44_001.0),
                    ]),
                )
            },
            Col {
                format: Some("Long Time"),
                ..col(
                    "Clock",
                    9,
                    Values::Real(vec![Some(0.5), None, Some(0.25), Some(0.0), Some(0.75)]),
                )
            },
            Col {
                format: Some("Long Time"),
                ..col(
                    "Clock and day",
                    9,
                    Values::Real(vec![
                        Some(0.5),
                        None,
                        Some(40_000.25),
                        Some(0.0),
                        Some(0.75),
                    ]),
                )
            },
        ],
    )
}

#[test]
fn every_type_arrives_whole() {
    let m = bring("Types", &[sales()]);
    assert_eq!((m.report.tables, m.report.loaded), (1, 1));
    let bad: Vec<_> = m
        .report
        .skipped
        .iter()
        .filter(|s| !s.code.is_kept())
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
    let kept = &m.report.skipped[0].reason;
    assert!(kept.contains("keeps the rows the file holds"), "{kept}");
    assert!(
        m.report.notes[0].contains("2020-11-10"),
        "{:?}",
        m.report.notes
    );

    let s = Session::open(&m.dir).unwrap();
    let t = &s.project.model.tables[0];
    let types: Vec<_> = t.columns.iter().map(|c| c.data_type).collect();
    use DataType::*;
    assert_eq!(
        types,
        [
            String, Int64, Decimal, Double, Boolean, Date, DateTime, DateTime, DateTime
        ]
    );
    assert_eq!(
        ask(&s, "SELECT * FROM \"Sales\""),
        [
            r#"{"Name":"a","Big":9223372036854775807,"Price":900719925474.0993,"Ratio":0.1,"Yes":true,"Day":"2020-06-18","Moment":"2020-06-18 12:00:00","Clock":"1899-12-30 12:00:00","Clock and day":"1899-12-30 12:00:00"}"#,
            r#"{"Name":"","Big":null,"Price":-0.0001,"Ratio":-1e300,"Yes":false,"Day":null,"Moment":null,"Clock":null,"Clock and day":null}"#,
            r#"{"Name":null,"Big":-3,"Price":0.0000,"Ratio":null,"Yes":null,"Day":"1899-12-31","Moment":"1899-12-31 06:00:00","Clock":"1899-12-30 06:00:00","Clock and day":"2009-07-06 06:00:00"}"#,
            r#"{"Name":"a","Big":0,"Price":12.3400,"Ratio":0.2,"Yes":true,"Day":"1899-12-29","Moment":"1900-01-01 00:00:00","Clock":"1899-12-30 00:00:00","Clock and day":"1899-12-30 00:00:00"}"#,
            r#"{"Name":"æ\"b","Big":1152921504606846976,"Price":0.0005,"Ratio":0.1,"Yes":false,"Day":"2020-06-19","Moment":"2020-06-19 00:00:00","Clock":"1899-12-30 18:00:00","Clock and day":"1899-12-30 18:00:00"}"#,
        ]
    );
}

/// Nulls and sums over many rows, in several partitions of several segments, before and
/// after: loading casts each column to its type, and a cast that fails is a blank.
#[test]
fn partitions_and_segments_come_in_order_with_nothing_lost() {
    let parts = vec![vec![70_000, 3], vec![], vec![0], vec![1, 90_000, 5_000]];
    let n: usize = parts.iter().flatten().sum();
    let number = |i: usize| (!i.is_multiple_of(7)).then_some((i as i64 * 7919) % 100_003 - 50_000);
    let numbers: Vec<_> = (0..n).map(number).collect();
    let words: Vec<_> = (0..n)
        .map(|i| (!i.is_multiple_of(5)).then(|| format!("w{}", i / 100)))
        .collect();
    let mut t = table(
        "Rows",
        UNREAD,
        vec![
            col("At", 6, Values::Long((0..n as i64).map(Some).collect())),
            col("Money", 10, Values::Long(numbers.clone())),
            col("Word", 2, Values::Text(words)),
        ],
    );
    t.parts = parts;
    let m = bring("Rows", &[t]);
    let s = Session::open(&m.dir).unwrap();
    let nulls = numbers.iter().filter(|v| v.is_none()).count();
    let sum: i64 = numbers.iter().flatten().sum();
    assert_eq!(
        ask(
            &s,
            "SELECT count(*) AS n, count(*) FILTER (WHERE \"Money\" IS NULL) AS nulls, (sum(\"Money\") * 10000)::BIGINT AS s, \
             count(*) FILTER (WHERE \"At\" != rowid) AS moved, count(*) FILTER (WHERE \"Word\" IS DISTINCT FROM CASE WHEN rowid % 5 != 0 THEN 'w' || (rowid // 100) END) AS wrong FROM \"Rows\""
        ),
        [format!(
            r#"{{"n":{n},"nulls":{nulls},"s":{sum},"moved":0,"wrong":0}}"#
        )]
    );
    // It stays several partitions for Power BI.
    assert!(
        m.report
            .skipped
            .iter()
            .any(|s| s.code == SkipCode::PartitionsKept)
    );
}

#[test]
fn a_column_that_cannot_be_read_does_not_sink_its_table() {
    let mut t = table(
        "T",
        UNREAD,
        vec![
            col("Good", 6, long(&[1, 2, 3])),
            Col {
                damage: true,
                ..col("Broken", 6, long(&[4, 5, 6]))
            },
            col("Picture", 17, text(&[Some("x"), Some("y"), None])),
            dax("Twice", 6, "T[Good] * 2", long(&[2, 4, 6])),
        ],
    );
    t.columns[3].damage = true;
    let m = bring("Bad", &[t]);
    let named: Vec<_> = (m.report.skipped.iter())
        .filter(|s| s.code == SkipCode::ValuesNotRead)
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(named, ["T[Broken]", "T[Picture]", "T[Twice]"]);
    let s = Session::open(&m.dir).unwrap();
    let twice = &s.project.model.tables[0].columns[3].id;
    assert_eq!(
        ask(
            &s,
            &format!(
                "SELECT count(*) AS n, sum(\"Good\") AS g, count(\"Broken\") AS b, count(\"Picture\") AS p, sum(\"__calc_{twice}\") AS t FROM \"T\""
            )
        ),
        [r#"{"n":3,"g":6,"b":0,"p":0,"t":12}"#]
    );
}

#[test]
fn table_names_never_become_paths() {
    let names = [
        "..",
        "../../../etc/x",
        "C:\\x",
        "CON",
        "nul",
        "a/b",
        "a_b",
        "Same",
        "SAME",
        "same",
        "",
        " ",
        "Smør",
        "a\u{202e}b",
        "~",
        "-rf",
        "COM1",
        "x.parquet",
    ];
    let long = "y".repeat(400);
    let tables: Vec<Tab> = names
        .iter()
        .copied()
        .chain([long.as_str()])
        .map(|n| table(n, UNREAD, vec![col("A", 6, long_one())]))
        .collect();
    let m = bring("Names [v2]", &tables);
    assert_eq!(m.report.loaded, tables.len());
    let s = Session::open(&m.dir).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    let stored = &s.project.manifest.stored;
    assert_eq!(stored.len(), tables.len());
    for t in stored.values() {
        let name = t.file.strip_prefix("data/").unwrap();
        assert!(
            name.strip_suffix(".parquet")
                .unwrap()
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-'),
            "{name}"
        );
        assert!(name.len() < 200 && !name.starts_with('-'), "{name}");
        let stem = name.split('.').next().unwrap().to_lowercase();
        assert!(!["con", "nul", "com1"].contains(&stem.as_str()), "{name}");
        assert!(seen.insert(name.to_lowercase()), "{name} twice");
        assert!(m.dir.join(&t.file).is_file());
    }
    // Nothing next to the project, and nothing else in its data folder.
    assert_eq!(
        std::fs::read_dir(m.dir.parent().unwrap()).unwrap().count(),
        1
    );
    assert_eq!(
        std::fs::read_dir(m.dir.join("data")).unwrap().count(),
        tables.len()
    );
}

fn long_one() -> Values {
    long(&[1])
}

#[test]
fn a_file_that_asks_for_too_much_leaves_nothing_behind() {
    let tmp = tempfile::tempdir().unwrap();
    // The metadata claims more rows than an import takes.
    let bytes = file_with(
        &[sales()],
        "UPDATE [SegmentMapStorage] SET [RecordCount] = 1000000001;",
    );
    let file = write(tmp.path(), "Huge.pbix", &bytes);
    let out = tmp.path().join("out");
    let e = import(&file, &out).unwrap_err().to_string();
    assert!(e.contains("too large"), "{e}");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);

    // Each limit by itself, on a file that is fine.
    let file = write(tmp.path(), "Fine.pbix", &file_with(&[sales()], ""));
    let pbix = charted_pbix::open(&file, tmp.path(), &Default::default()).unwrap();
    let read = charted_tmdl::read::from_bim(pbix.model.as_deref().unwrap(), "Fine").unwrap();
    let data = pbix.data.unwrap();
    let limits = |f: &dyn Fn(&mut DataLimits)| {
        let mut l = DataLimits::default();
        f(&mut l);
        l
    };
    let attempt = |l: &DataLimits, name: &str| {
        let dir = tmp.path().join(name);
        std::fs::create_dir(&dir).unwrap();
        let (mut model, mut queries) = (read.model.clone(), read.queries.clone());
        let r = stored::write(&data, &mut model, &mut queries, &dir, l);
        // The rows on their way are gone either way.
        assert_eq!(std::fs::read_dir(dir.join(".cache")).unwrap().count(), 0);
        r.map(|w| w.counts)
    };
    let all = attempt(&DataLimits::default(), "all").unwrap();
    for (name, l) in [
        ("rows", limits(&|l| l.max_rows = 4)),
        ("values", limits(&|l| l.max_values = 100)),
        ("disk", limits(&|l| l.max_disk = 100)),
        ("files", limits(&|l| l.max_table_files = 100)),
    ] {
        let e = attempt(&l, name).unwrap_err().to_string();
        assert!(e.contains("too large"), "{name}: {e}");
    }
    // Batches as small as they get give the same.
    let small = limits(&|l| (l.batch_rows, l.batch_text) = (2, 1));
    assert_eq!(attempt(&small, "small").unwrap(), all);
}

fn csv(path: &str) -> String {
    format!(
        "let\n    Source = Csv.Document(File.Contents(\"{path}\"), [Delimiter = \",\", Encoding = 65001]),\n    #\"Promoted Headers\" = Table.PromoteHeaders(Source, [PromoteAllScalars = true]),\n    #\"Changed Type\" = Table.TransformColumnTypes(#\"Promoted Headers\", {{{{\"Id\", Int64.Type}}, {{\"City\", type text}}}})\nin\n    #\"Changed Type\""
    )
}

#[test]
fn a_query_charted_understands_has_the_stored_rows_until_its_file_is_found() {
    let shops = || {
        table(
            "Shops",
            &csv("C:\\nowhere\\shops.csv"),
            vec![
                col("Id", 6, long(&[1, 2])),
                col("City", 2, text(&[Some("Aarhus"), Some("Odense")])),
                dax(
                    "Label",
                    2,
                    "Shops[City] & \"!\"",
                    text(&[Some("Aarhus!"), Some("Odense!")]),
                ),
            ],
        )
    };
    let m = bring("Shop", &[shops()]);
    assert_eq!(m.report.loaded, 1);
    let line = (m.report.skipped.iter())
        .find(|s| s.code == SkipCode::DataNotFound)
        .unwrap();
    assert!(
        line.reason.contains("until you locate it"),
        "{}",
        line.reason
    );

    let rows = |s: &Session| ask(s, "SELECT \"Id\", \"City\" FROM \"Shops\"");
    let old = [r#"{"Id":1,"City":"Aarhus"}"#, r#"{"Id":2,"City":"Odense"}"#];
    let mut s = Session::open(&m.dir).unwrap();
    assert_eq!(rows(&s), old);
    // It is still a CSV query with its steps, here and in an export.
    let q = s.project.queries[0].clone();
    assert!(q.source.path().ends_with("shops.csv") && !q.steps.is_empty());
    let files = charted_tmdl::pbip("Shop", &s.project.model, &s.project.queries, "");
    let all: String = files.iter().map(|(_, text)| text.as_str()).collect();
    assert!(
        all.contains("Csv.Document") && !all.contains(".parquet"),
        "{all}"
    );

    // Refresh has nothing to read, and takes nothing away.
    s.refresh().unwrap();
    assert_eq!(rows(&s), old);
    // A query that starts from it works too.
    let mut queries = s.project.queries.clone();
    queries.push(
        serde_json::from_value(serde_json::json!({
            "id": "copy", "name": "Copy", "table": "Copy",
            "source": {"kind": "reference", "query": q.id}, "steps": []
        }))
        .unwrap(),
    );
    s.apply_queries(queries).unwrap();
    assert_eq!(ask(&s, "SELECT * FROM \"Copy\""), old);
    assert_eq!(rows(&s), old);
    s.save().unwrap();
    drop(s);

    // Everything is there again without the cache, and in a bundle on another computer.
    std::fs::remove_dir_all(m.dir.join(".cache")).unwrap();
    let bundle = m.tmp.path().join("Shop.chartedz");
    charted_core::bundle::write(&m.dir, &bundle).unwrap();
    let there = charted_core::bundle::unpack(&bundle, &m.tmp.path().join("there")).unwrap();
    for dir in [&m.dir, &there] {
        let s = Session::open(dir).unwrap();
        assert_eq!(rows(&s), old);
        assert_eq!(ask(&s, "SELECT * FROM \"Copy\""), old);
    }

    // Locating the file loads it, and the stored rows are done with.
    let found = write(m.tmp.path(), "shops.csv", b"Id,City\n7,Ribe\n");
    let mut s = Session::open(&m.dir).unwrap();
    let mut queries = s.project.queries.clone();
    for q in &mut queries {
        if let charted_compiler::steps::Source::Csv { path, .. } = &mut q.source {
            *path = found.display().to_string();
        }
    }
    s.apply_queries(queries).unwrap();
    let new = [r#"{"Id":7,"City":"Ribe"}"#];
    assert_eq!(rows(&s), new);
    assert_eq!(ask(&s, "SELECT * FROM \"Copy\""), new);
    assert!(s.project.manifest.stored.is_empty());
    let label = &s.project.model.tables[0].columns[2].id;
    assert_eq!(
        ask(
            &s,
            &format!("SELECT \"__calc_{label}\" AS l FROM \"Shops\"")
        ),
        [r#"{"l":"Ribe!"}"#]
    );
    s.save().unwrap();
    drop(s);
    std::fs::remove_dir_all(m.dir.join(".cache")).unwrap();
    assert_eq!(rows(&Session::open(&m.dir).unwrap()), new);
}

/// Rows loaded by a query that was changed and never saved don't go with the query that
/// is: the stored ones do, until the change is restored.
#[test]
fn rows_of_a_query_that_was_not_saved_come_back_with_it() {
    let m = bring(
        "Shop",
        &[table(
            "Shops",
            &csv("shops.csv"),
            vec![col("Id", 6, long(&[1])), col("City", 2, text(&[Some("x")]))],
        )],
    );
    let mut s = Session::open(&m.dir).unwrap();
    let mut queries = s.project.queries.clone();
    let found = write(m.tmp.path(), "found.csv", b"Id,City\n7,Ribe\n");
    if let charted_compiler::steps::Source::Csv { path, .. } = &mut queries[0].source {
        *path = found.display().to_string();
    }
    s.apply_queries(queries).unwrap();
    drop(s);
    let mut s = Session::open(&m.dir).unwrap();
    assert_eq!(ask(&s, "SELECT \"Id\" FROM \"Shops\""), [r#"{"Id":1}"#]);
    assert_eq!(s.project.manifest.stored.len(), 1);
    s.restore_recovery().unwrap();
    assert_eq!(ask(&s, "SELECT \"Id\" FROM \"Shops\""), [r#"{"Id":7}"#]);
    assert!(s.project.manifest.stored.is_empty());
}

#[test]
fn typed_in_tables_stay_queries() {
    let m = bring(
        "Typed",
        &[table(
            "T",
            "let Source = #table(type table [A = Int64.Type], {{1}, {2}}) in Source",
            vec![col("A", 6, long(&[2, 1]))],
        )],
    );
    let mut s = Session::open(&m.dir).unwrap();
    let mut queries = s.project.queries.clone();
    let charted_compiler::steps::Source::Table { rows, .. } = &mut queries[0].source else {
        panic!("{:?}", queries[0].source);
    };
    rows.push(vec![Some("5".into())]);
    s.apply_queries(queries).unwrap();
    assert_eq!(ask(&s, "SELECT sum(\"A\") AS s FROM \"T\""), [r#"{"s":8}"#]);
}

#[test]
fn stored_calculations_stand_until_something_they_read_changes() {
    let t = table(
        "T",
        UNREAD,
        vec![
            col("A", 6, long(&[1, 2, 3])),
            dax("Right", 6, "T[A] + 1", long(&[2, 3, 4])),
            // Not what charted gets (a clock, say).
            dax("Other", 6, "T[A] * 10", long(&[10, 20, 31])),
            // Not something charted computes.
            dax("Unknown", 6, "NOSUCHFUNCTION ( T[A] )", long(&[7, 8, 9])),
        ],
    );
    let mut top = table(
        "Top",
        "NOSUCHTABLE ( T )",
        vec![
            col("X", 6, long(&[5, 6])),
            dax("Y", 6, "Top[X] * 2", long(&[10, 12])),
        ],
    );
    top.calculated = true;
    let mut plain = table("Plain", "{ 4 }", vec![col("Value", 6, long(&[3]))]);
    plain.calculated = true;
    let m = bring("Calc", &[t, top, plain]);
    assert_eq!(m.report.loaded, 3);
    let of = |code| {
        let lines = m.report.skipped.iter().filter(move |s| s.code == code);
        lines
            .map(|s| format!("{}: {}", s.name, s.reason))
            .collect::<Vec<_>>()
    };
    let differs = of(SkipCode::StoredDiffers);
    assert_eq!(differs.len(), 2, "{:#?}", m.report.skipped);
    assert!(
        differs
            .iter()
            .any(|l| l.contains("Other") && l.contains("1 of 3")),
        "{differs:?}"
    );
    assert!(differs.iter().any(|l| l.contains("Plain")), "{differs:?}");
    let cannot = of(SkipCode::ColumnUnsupported);
    assert_eq!(cannot.len(), 2, "{cannot:?}");

    let mut s = Session::open(&m.dir).unwrap();
    let id = |s: &Session, t: &str, c: &str| {
        let t = s.project.model.table_by_name(t).unwrap();
        (
            t.id.clone(),
            t.column_by_name(c).unwrap().id.clone(),
            t.source.clone(),
        )
    };
    let values = |s: &Session, t: &str, c: &str| {
        let (_, column, source) = id(s, t, c);
        let name = match &s
            .project
            .model
            .table_by_name(t)
            .unwrap()
            .column(&column)
            .unwrap()
            .kind
        {
            ColumnKind::Data { source_column } => source_column.clone(),
            _ => format!("__calc_{column}"),
        };
        let got = ask(
            s,
            &format!("SELECT string_agg(\"{name}\", ' ' ORDER BY rowid) AS v FROM \"{source}\""),
        );
        got[0]
            .trim_start_matches("{\"v\":")
            .trim_matches(['"', '}'])
            .to_string()
    };
    let as_stored = |s: &Session| {
        assert_eq!(values(s, "T", "Right"), "2 3 4");
        assert_eq!(values(s, "T", "Other"), "10 20 31");
        assert_eq!(values(s, "T", "Unknown"), "7 8 9");
        assert_eq!(values(s, "Top", "X"), "5 6");
        assert_eq!(values(s, "Top", "Y"), "10 12");
        assert_eq!(values(s, "Plain", "Value"), "3");
    };
    as_stored(&s);
    assert!(s.snapshot().unwrap().calc_errors.is_empty());
    // Nothing to load again: what was stored stays.
    s.refresh().unwrap();
    as_stored(&s);

    // An edit computes, undoing it brings the stored values back.
    let (table, other, _) = id(&s, "T", "Other");
    let edit = |s: &mut Session, column: &str, dax: &str| {
        s.commit(
            "Edit",
            vec![Change::SetColumn {
                table: table.clone(),
                column: column.into(),
                property: ColumnProperty::Expression(dax.into()),
            }],
        )
        .unwrap();
    };
    edit(&mut s, &other, "T[A] * 100");
    assert_eq!(values(&s, "T", "Other"), "100 200 300");
    assert_eq!(values(&s, "T", "Unknown"), "7 8 9");
    s.undo().unwrap();
    as_stored(&s);
    // One charted can't compute as well, once its expression is one it can.
    let (_, unknown, _) = id(&s, "T", "Unknown");
    edit(&mut s, &unknown, "T[A] + 5");
    assert_eq!(values(&s, "T", "Unknown"), "6 7 8");
    s.undo().unwrap();
    as_stored(&s);
    edit(&mut s, &other, "T[A] * 100");
    s.save().unwrap();
    drop(s);
    std::fs::remove_dir_all(m.dir.join(".cache")).unwrap();
    let s = Session::open(&m.dir).unwrap();
    assert_eq!(values(&s, "T", "Other"), "100 200 300");
    assert_eq!(values(&s, "T", "Unknown"), "7 8 9");
    assert_eq!(values(&s, "Top", "X"), "5 6");
}

/// DAX makes a date minus a date a date; its column can hold it as days, and back.
#[test]
fn dates_and_numbers_turn_into_each_other() {
    let real = |v: &[f64]| Values::Real(v.iter().copied().map(Some).collect());
    let time = |c: Col| Col {
        format: Some("General Date"),
        ..c
    };
    let days = "IF ( T[End] - T[Start] < 0, T[Start] - T[End], T[End] - T[Start] )";
    let t = table(
        "T",
        UNREAD,
        vec![
            time(col("Start", 9, real(&[44_000.0, 44_003.0]))),
            time(col("End", 9, real(&[44_001.5, 44_001.0]))),
            dax("Days", 8, days, real(&[1.5, 2.0])),
            dax("Whole", 6, days, long(&[2, 2])),
            time(dax(
                "Next",
                9,
                "INT ( T[End] ) + 1",
                real(&[44_002.0, 44_002.0]),
            )),
        ],
    );
    let m = bring("Dates", &[t]);
    let lines: Vec<_> = (m.report.skipped.iter())
        .filter(|s| !s.code.is_kept())
        .collect();
    assert!(lines.is_empty(), "{lines:?}");
    // Computed again after an edit, they still have values.
    let mut s = Session::open(&m.dir).unwrap();
    let t = s.project.model.tables[0].clone();
    for name in ["Days", "Whole", "Next"] {
        let c = t.column_by_name(name).unwrap();
        let ColumnKind::Calculated { expression, .. } = &c.kind else {
            panic!("{c:?}");
        };
        let got = || format!("SELECT \"__calc_{}\" AS v FROM \"{}\"", c.id, t.source);
        let before = ask(&s, &got());
        s.commit(
            "Edit",
            vec![Change::SetColumn {
                table: t.id.clone(),
                column: c.id.clone(),
                property: ColumnProperty::Expression(format!("{expression} + 0")),
            }],
        )
        .unwrap();
        assert_eq!(ask(&s, &got()), before, "{name}");
    }
}

/// A project whose stored rows were deleted still opens.
#[test]
fn lost_rows_leave_an_empty_table() {
    let m = bring(
        "Lost",
        &[
            sales(),
            table(
                "Shops",
                &csv("C:\\nowhere\\shops.csv"),
                vec![col("Id", 6, long(&[1])), col("City", 2, text(&[None]))],
            ),
        ],
    );
    std::fs::remove_dir_all(m.dir.join("data")).unwrap();
    // With the cache nothing is missing yet.
    let s = Session::open(&m.dir).unwrap();
    assert_eq!(
        ask(&s, "SELECT count(*) AS n FROM \"Sales\""),
        [r#"{"n":5}"#]
    );
    drop(s);
    std::fs::remove_dir_all(m.dir.join(".cache")).unwrap();
    let s = Session::open(&m.dir).unwrap();
    for t in ["Sales", "Shops"] {
        assert_eq!(
            ask(&s, &format!("SELECT count(*) AS n FROM \"{t}\"")),
            [r#"{"n":0}"#]
        );
        assert!(
            s.project.warnings.iter().any(|w| w.starts_with(t)),
            "{:?}",
            s.project.warnings
        );
    }
}

/// A project can be someone else's: where it says its rows are is held to its folder.
#[test]
fn stored_rows_are_only_read_from_the_project() {
    let m = bring("Mine", &[sales()]);
    let outside = m.tmp.path().join("outside.parquet");
    let mut s = Session::open(&m.dir).unwrap();
    let file = s.project.manifest.stored["sales"].file.clone();
    std::fs::copy(m.dir.join(&file), &outside).unwrap();
    s.save().unwrap();
    let manifest = s.project.manifest_path.clone();
    drop(s);
    let text = std::fs::read_to_string(&manifest).unwrap();
    let query = m.dir.join("queries/sales.json");
    let definition = std::fs::read_to_string(&query).unwrap();
    for path in [
        "../../outside.parquet".to_string(),
        "data/../../../outside.parquet".into(),
        outside.display().to_string().replace('\\', "/"),
        "//server/share/x.parquet".into(),
        "https://example.com/x.parquet".into(),
        "data/*.parquet".into(),
    ] {
        let _ = std::fs::remove_dir_all(m.dir.join(".cache"));
        std::fs::write(&manifest, text.replace(&file, &path)).unwrap();
        std::fs::write(&query, definition.replace(&file, &path)).unwrap();
        let s = Session::open(&m.dir).unwrap();
        assert_eq!(
            ask(&s, "SELECT count(*) AS n FROM \"Sales\""),
            [r#"{"n":0}"#],
            "{path}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_link_does_not_lead_out_of_the_project() {
    let m = bring("Mine", &[sales()]);
    let s = Session::open(&m.dir).unwrap();
    let file = m.dir.join(&s.project.manifest.stored["sales"].file);
    drop(s);
    let outside = m.tmp.path().join("outside.parquet");
    std::fs::rename(&file, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &file).unwrap();
    std::fs::remove_dir_all(m.dir.join(".cache")).unwrap();
    let s = Session::open(&m.dir).unwrap();
    assert_eq!(
        ask(&s, "SELECT count(*) AS n FROM \"Sales\""),
        [r#"{"n":0}"#]
    );
}

/// Power BI's usual home for measures: a typed-in table whose only column was removed.
fn measures_only() -> Vec<u8> {
    let m = "let Source = #table(type table [Column1 = text], {}), Removed = Table.RemoveColumns(Source, {\"Column1\"}) in Removed";
    let sql = "INSERT INTO [Measure] SELECT 9000, [ID], 'Total', 'SUM ( Sales[Price] )', '#,0', 0, NULL, NULL FROM [Table] WHERE [Name] = 'Numbers';";
    file_with(&[sales(), table("Numbers", m, vec![])], sql)
}

#[test]
fn a_table_with_only_measures_imports_opens_and_refreshes() {
    let tmp = tempfile::tempdir().unwrap();
    let file = write(tmp.path(), "M.pbix", &measures_only());
    let (dir, report) = import(&file, &tmp.path().join("out")).unwrap();
    let lines: Vec<_> = report
        .skipped
        .iter()
        .filter(|s| !s.code.is_kept())
        .collect();
    assert!(lines.is_empty(), "{lines:?}");
    let check = |s: &Session| {
        let t = s.project.model.table_by_name("Numbers").unwrap();
        assert!(t.columns.is_empty(), "{:?}", t.columns);
        assert_eq!(t.measures.len(), 1);
    };
    let mut s = Session::open(&dir).unwrap();
    check(&s);
    s.refresh().unwrap();
    check(&s);
    s.save().unwrap();
    drop(s);
    std::fs::remove_dir_all(dir.join(".cache")).unwrap();
    let mut s = Session::open(&dir).unwrap();
    check(&s);
    // Its query is an ordinary one: with a column again, the table has it.
    let mut queries = s.project.queries.clone();
    let q = queries.iter_mut().find(|q| q.name == "Numbers").unwrap();
    q.steps.clear();
    s.apply_queries(queries).unwrap();
    let t = s.project.model.table_by_name("Numbers").unwrap();
    assert_eq!(t.columns.len(), 1);
}

/// Tables without rows: Power BI counts one distinct value in their columns, which isn't
/// damage. The report says which are read from their database each time (DirectQuery), and
/// that the others have none.
#[test]
fn tables_without_rows_are_told_apart_from_damaged_ones() {
    let empty = |name: &str| {
        table(
            name,
            UNREAD,
            vec![col("Item", 2, text(&[])), col("Amount", 6, long(&[]))],
        )
    };
    let tmp = tempfile::tempdir().unwrap();
    let sql = "UPDATE [Partition] SET [Mode] = 1 WHERE [Name] = 'Live';";
    let bytes = file_with(&[sales(), empty("Live"), empty("Nothing yet")], sql);
    let file = write(tmp.path(), "D.pbix", &bytes);
    let (dir, report) = import(&file, &tmp.path().join("out")).unwrap();
    let of =
        |code: SkipCode| -> Vec<_> { report.skipped.iter().filter(|s| s.code == code).collect() };
    assert!(
        of(SkipCode::ValuesNotRead).is_empty(),
        "{:?}",
        report.skipped
    );
    let direct = of(SkipCode::EmbeddedData);
    assert_eq!(direct.len(), 1, "{direct:?}");
    assert_eq!(direct[0].name, "Live");
    assert!(direct[0].reason.contains("DirectQuery"), "{direct:?}");
    let kept = |name: &str| {
        let all = of(SkipCode::QueryKept);
        all.iter().find(|s| s.name == name).unwrap().reason.clone()
    };
    assert!(kept("Nothing yet").contains("the file has no rows of the table"));
    assert!(kept("Sales").contains("keeps the rows the file holds"));
    let s = Session::open(&dir).unwrap();
    assert_eq!(
        ask(&s, "SELECT count(*) AS n FROM \"Live\""),
        [r#"{"n":0}"#]
    );
}
