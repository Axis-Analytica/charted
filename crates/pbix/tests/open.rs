//! Opening made-up files: what comes out, what is refused, and that limits hold.
mod common;

use charted_pbix::{Cell, Error, Limits, Pbix, Report, Variant, open};
use common::*;
use serde_json::Value;

fn opened(bytes: &[u8]) -> Result<Pbix, Error> {
    opened_within(bytes, &Limits::default())
}

fn opened_within(bytes: &[u8], limits: &Limits) -> Result<Pbix, Error> {
    let tmp = tempfile::tempdir().unwrap();
    let path = write(tmp.path(), "Shop.pbix", bytes);
    let work = tmp.path().join("work");
    std::fs::create_dir(&work).unwrap();
    open(&path, &work, limits)
}

/// A `.pbix` whose metadata database is this one.
fn with_database(db: &[u8]) -> Vec<u8> {
    let files: &[(&str, &[u8])] = &[("metadata.sqlitedb", db)];
    pbix_with(&packed(&Shape::of(files).build(), 1 << 20))
}

#[test]
fn a_pbix_gives_its_report_model_and_files() {
    let p = opened(&pbix()).unwrap();
    let Report::Layout { layout, files } = &p.report else {
        panic!("{:?}", p.report)
    };
    assert_eq!(layout, LAYOUT);
    assert!(files.contains_key("StaticResources/RegisteredResources/My theme.json"));

    let model = p.model.as_deref().unwrap();
    let v: Value = serde_json::from_str(model).unwrap();
    let tables = v["model"]["tables"].as_array().unwrap();
    // The engine's own table isn't the model's.
    assert_eq!(tables.len(), 2);
    assert_eq!(tables[0]["columns"][1]["dataType"], "double");
    assert_eq!(tables[0]["annotations"][0]["value"], "kept");
    assert_eq!(tables[1]["columns"][1]["sortByColumn"], "Name");
    // The query kept outside the model came to its table, the other one is shared.
    assert_eq!(tables[1]["partitions"][0]["source"]["type"], "m");
    assert_eq!(v["model"]["expressions"][0]["name"], "Helper");
    // Credentials stay in the file.
    assert!(!model.contains("hunter2") && !model.contains("Server=example"));

    // And it is a model charted imports.
    let i = charted_tmdl::read::from_bim(model, "Shop").unwrap();
    assert_eq!(i.model.tables.len(), 2);
    assert_eq!(i.model.relationships.len(), 1);
    assert_eq!(i.model.roles.len(), 1);
    assert_eq!(i.model.tables[0].measures[0].name, "Total");
    assert_eq!(
        i.model.tables[0].measures[0].data_category(),
        Some("ImageUrl")
    );
    assert_eq!(i.model.tables[1].hierarchies[0].levels.len(), 2);

    let data = p.data.unwrap();
    let name = r"Sales (10).tbl\1.prt\0.Sales (10).Shop (100).0.idf";
    assert_eq!(data.backup.size(name), Some(20_000));
    let whole = data.backup.file(name).unwrap();
    assert_eq!(whole[..4], 0u32.to_le_bytes());
    assert_eq!(data.backup.range(name, 400, 8).unwrap(), whole[400..408]);
    assert!(data.backup.range(name, 19_999, 2).is_err());
    assert!(data.backup.range(name, u64::MAX, 2).is_err());
    assert!(data.backup.file("nothing").is_err());
    let storage = data.metadata.rows("ColumnStorage").unwrap();
    assert_eq!(
        storage[0].get("Name"),
        Some(&Cell::Text("Shop (100)".into()))
    );
    assert_eq!(storage[0].int("DictionaryStorageID"), Some(900));
    let some = data
        .metadata
        .select("ColumnStorage", &["ID", "Nope"])
        .unwrap();
    assert_eq!((some[0].int("ID"), some[0].get("Name")), (Some(800), None));
    assert!(data.metadata.rows("SegmentStorage").unwrap().is_empty());
    assert!(data.metadata.rows("DataSource").unwrap().is_empty());
}

#[test]
fn a_backups_names_say_nothing_about_its_author() {
    let data = opened(&pbix()).unwrap().data.unwrap();
    for f in data.backup.files() {
        assert!(
            !f.name.contains("SomeAuthor") && !f.name.contains("C:"),
            "{}",
            f.name
        );
    }
    assert!(!format!("{data:?}").contains("Shop"));
}

#[test]
fn checksums_after_each_file_are_left_out() {
    let db = database(SCHEMA);
    let files: &[(&str, &[u8])] = &[("metadata.sqlitedb", &db), ("a.idf", b"abcdef")];
    let shape = Shape {
        checksums: true,
        ..Shape::of(files)
    };
    let p = opened(&pbix_with(&packed(&shape.build(), 1 << 20))).unwrap();
    assert_eq!(p.data.unwrap().backup.file("a.idf").unwrap(), b"abcdef");
}

#[test]
fn a_template_gives_its_model_and_no_data() {
    let model = r#"{"model":{"tables":[{"name":"T","columns":[{"name":"A","dataType":"int64"}],"partitions":[]}]}}"#;
    let parts: &[(&str, &[u8])] = &[
        ("DataModelSchema", &wide(model)),
        ("Report/Layout", &wide(LAYOUT)),
    ];
    let p = opened(&zip_of(parts)).unwrap();
    assert!(p.data.is_none());
    let i = charted_tmdl::read::from_bim(&p.model.unwrap(), "T").unwrap();
    assert_eq!(i.model.tables[0].name, "T");
}

#[test]
fn the_newer_report_format() {
    let parts: &[(&str, &[u8])] = &[
        ("Report/definition/report.json", b"{}"),
        ("Report/definition/pages/p%201/page.json", b"\xef\xbb\xbf{}"),
        (
            "Report/StaticResources/RegisteredResources/logo.png",
            b"\x89PNG",
        ),
        ("Report/CustomVisuals/x/package.json", b"{}"),
        ("DataModelSchema", b"{\"model\":{}}"),
    ];
    let Report::Pbir(files) = opened(&zip_of(parts)).unwrap().report else {
        panic!()
    };
    let names: Vec<_> = files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        ["definition/pages/p 1/page.json", "definition/report.json"]
    );
    assert_eq!(files["definition/pages/p 1/page.json"], "{}");
}

#[test]
fn pictures_are_read_within_bounds() {
    let layout = wide(LAYOUT);
    let logo = "Report/StaticResources/RegisteredResources/logo.PNG";
    let parts: &[(&str, &[u8])] = &[
        ("Report/Layout", &layout),
        (logo, &[7; 100]),
        (
            "Report/StaticResources/RegisteredResources/other.gif",
            &[8; 100],
        ),
        (
            "Report/StaticResources/RegisteredResources/large.png",
            &[9; 101],
        ),
        ("Report/StaticResources/RegisteredResources/run.exe", b"MZ"),
        ("Report/CustomVisuals/x/icon.png", b"x"),
    ];
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "a.pbix", &zip_of(parts));
    let names = |max_images: u64| -> Vec<String> {
        let limits = charted_pbix::Limits {
            max_image: 100,
            max_images,
            ..Default::default()
        };
        let p = charted_pbix::open(&file, dir.path(), &limits).unwrap();
        p.images.into_keys().collect()
    };
    let name = |n: &str| format!("StaticResources/RegisteredResources/{n}");
    assert_eq!(names(1000), [name("logo.PNG"), name("other.gif")]);
    assert_eq!(names(150), [name("logo.PNG")]);
}

#[test]
fn a_report_without_a_model_says_so() {
    let layout = wide(LAYOUT);
    let parts: &[(&str, &[u8])] = &[("Report/Layout", &layout), ("Connections", b"{}")];
    let p = opened(&zip_of(parts)).unwrap();
    assert!(p.model.is_none() && p.data.is_none());
    assert_ne!(p.report, Report::None);
}

#[test]
fn files_that_are_something_else() {
    let mut encrypted = vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
    encrypted.resize(600, 0);
    assert!(matches!(opened(&encrypted), Err(Error::Protected)));
    assert!(matches!(opened(b""), Err(Error::NotPowerBi)));
    assert!(matches!(opened(b"hello there"), Err(Error::NotPowerBi)));
    assert!(matches!(opened(b"PK\x03\x04"), Err(Error::Damaged(_))));
    let other = zip_of(&[("word/document.xml", b"<w/>".as_slice())]);
    assert!(matches!(opened(&other), Err(Error::NotPowerBi)));
}

#[test]
fn kinds_of_model_it_names_and_refuses() {
    let kind = |model: &[u8]| match opened(&pbix_with(model)) {
        Err(Error::Unsupported(v)) => v,
        other => panic!("{other:?}"),
    };
    let mut multi = wide("This backup was created using multithreaded XPrs9.");
    multi.resize(500, 0);
    assert_eq!(kind(&multi), Variant::Multithreaded);
    let db = database(SCHEMA);
    let files: &[(&str, &[u8])] = &[("metadata.sqlitedb", &db)];
    assert_eq!(kind(&Shape::of(files).build()), Variant::Compression);
    let shape = Shape {
        encrypted: true,
        ..Shape::of(files)
    };
    assert_eq!(
        kind(&packed(&shape.build(), 1 << 20)),
        Variant::EncryptedModel
    );
    let old: &[(&str, &[u8])] = &[("Model.db.xml", b"<Database/>")];
    let old = Shape::of(old).build();
    assert_eq!(kind(&packed(&old, 1 << 20)), Variant::XmlMetadata);
}

#[test]
fn places_outside_the_backup_are_damage() {
    let db = database(SCHEMA);
    let files: &[(&str, &[u8])] = &[("metadata.sqlitedb", &db)];
    let size = |s: &'static str| {
        move |d: String| {
            let from = format!("<Path>S0</Path><Size>{}</Size>", database(SCHEMA).len());
            assert!(d.contains(&from));
            d.replace(&from, &format!("<Path>S0</Path><Size>{s}</Size>"))
        }
    };
    for bad in ["999999999", "18446744073709551615", "-1", "x", ""] {
        let directory = size(bad);
        let shape = Shape {
            directory: &directory,
            ..Shape::of(files)
        };
        let model = packed(&shape.build(), 1 << 20);
        assert!(
            matches!(opened(&pbix_with(&model)), Err(Error::Damaged(_))),
            "{bad}"
        );
    }
}

#[test]
fn xml_that_goes_deep_or_wide_is_bounded() {
    let db = database(SCHEMA);
    let files: &[(&str, &[u8])] = &[("metadata.sqlitedb", &db)];
    let started = std::time::Instant::now();
    let deep = |_: String| "<a>".repeat(300_000);
    let nested = |s: String| {
        let n = 200_000;
        s.replace(
            "</BackupLog>",
            &format!("{}{}</BackupLog>", "<a>".repeat(n), "</a>".repeat(n)),
        )
    };
    let named = |s: String| {
        let many: String = (0..60_000).map(|i| format!(" xmlns:a{i}='u{i}'")).collect();
        s.replace("<BackupLog>", &format!("<BackupLog{many}>"))
    };
    let attributes = |s: String| {
        let many: String = (0..60_000).map(|i| format!(" a{i}='u'")).collect();
        s.replace("<BackupLog>", &format!("<BackupLog{many}>"))
    };
    let entities = |s: String| {
        format!("<!DOCTYPE a [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;\">]>{s}")
    };
    let bent: [(&dyn Fn(String) -> String, bool); 5] = [
        (&deep, false),
        // Deep but well formed: read without following it on the stack.
        (&nested, true),
        (&named, false),
        (&attributes, false),
        (&entities, false),
    ];
    for (i, (log, fine)) in bent.iter().enumerate() {
        let shape = Shape {
            log,
            ..Shape::of(files)
        };
        let r = opened(&pbix_with(&packed(&shape.build(), 1 << 20)));
        assert_eq!(r.is_ok(), *fine, "{i}: {r:?}");
    }
    assert!(started.elapsed().as_secs() < 60);
}

#[test]
fn a_database_that_would_run_something_is_not_run() {
    // A view and a computed column that never finish, where a table should be.
    let endless = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT max(i)";
    let sql = format!(
        "{SCHEMA} DROP TABLE [Measure]; CREATE VIEW [Measure] AS {endless} AS TableID FROM n;
         DROP TABLE [Role]; CREATE TABLE [Role] ([ID] INTEGER PRIMARY KEY, [Name] TEXT, [Slow] AS (length(printf('%.*c', 60000000, 'x'))));
         INSERT INTO [Role] ([ID], [Name]) VALUES (700, 'North');"
    );
    let started = std::time::Instant::now();
    let p = opened(&with_database(&database(&sql))).unwrap();
    let metadata = p.data.unwrap().metadata;
    assert!(!metadata.has("Measure"));
    assert!(metadata.rows("Measure").unwrap().is_empty());
    assert_eq!(metadata.rows("Role").unwrap()[0].get("Slow"), None);
    assert!(started.elapsed().as_secs() < 20);
    let v: Value = serde_json::from_str(&p.model.unwrap()).unwrap();
    assert!(v["model"]["tables"][0]["measures"].is_null());

    // The same, with the stored schema saying the view is a table.
    let mut conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(&sql).unwrap();
    conn.execute_batch(
        "PRAGMA writable_schema = ON; UPDATE sqlite_schema SET type = 'table', rootpage = 2 WHERE name = 'Measure';",
    )
    .unwrap();
    let lying = conn.serialize("main").unwrap().to_vec();
    if let Ok(p) = opened(&with_database(&lying)) {
        assert!(!p.data.unwrap().metadata.has("Measure"));
    }
}

#[test]
fn a_write_ahead_database_opens() {
    let mut db = database(SCHEMA);
    (db[18], db[19]) = (2, 2);
    assert!(opened(&with_database(&db)).is_ok());
}

#[test]
fn every_limit_holds() {
    type Bend = fn(&mut Limits);
    let bends: &[(&str, Bend)] = &[
        ("parts", |l| l.max_parts = 3),
        ("zip directory", |l| l.max_zip_directory = 100),
        ("text part", |l| l.max_text_part = 100),
        ("text", |l| l.max_text = 100),
        ("chunk", |l| l.max_chunk = 1000),
        ("unpacked", |l| l.max_unpacked = 20_000),
        ("xml", |l| l.max_xml = 100),
        ("files", |l| l.max_files = 1),
        ("metadata", |l| l.max_metadata = 1000),
        ("rows", |l| l.max_rows = 1),
        ("table", |l| l.max_table = 100),
        ("tables", |l| l.max_tables = 1),
    ];
    let file = pbix();
    for (name, bend) in bends {
        let mut limits = Limits::default();
        bend(&mut limits);
        // The header is always 4 KB, so an XML limit under that stops it first.
        let r = opened_within(&file, &limits);
        assert!(matches!(r, Err(Error::TooLarge(_))), "{name}: {r:?}");
    }
    // Past the header, the directory and the log are held to the same limit.
    let db = database(SCHEMA);
    let files: &[(&str, &[u8])] = &[("metadata.sqlitedb", &db)];
    let long = |s: String| s.replacen('>', &format!("><!--{}-->", "x".repeat(9000)), 1);
    let bent: [[&dyn Fn(String) -> String; 2]; 2] = [[&long, &same], [&same, &long]];
    for [directory, log] in bent {
        let shape = Shape {
            directory,
            log,
            ..Shape::of(files)
        };
        let limits = Limits {
            max_xml: 8000,
            ..Limits::default()
        };
        let r = opened_within(&pbix_with(&packed(&shape.build(), 1 << 20)), &limits);
        assert!(matches!(r, Err(Error::TooLarge(_))), "{r:?}");
    }
    let limits = Limits {
        max_file: 1000,
        ..Limits::default()
    };
    let p = opened_within(&file, &limits);
    assert!(matches!(p, Err(Error::TooLarge(_))), "{p:?}");
    // The step budget is looked at every 10,000 steps, so it takes a longer table.
    let long = format!(
        "{SCHEMA} WITH RECURSIVE n(i) AS (SELECT 1000 UNION ALL SELECT i + 1 FROM n WHERE i < 30000)
         INSERT INTO [Annotation] SELECT i, 10, 3, 'n', 'v' FROM n;"
    );
    let long = with_database(&database(&long));
    assert!(opened(&long).is_ok());
    let limits = Limits {
        max_steps: 20_000,
        ..Limits::default()
    };
    assert!(matches!(
        opened_within(&long, &limits),
        Err(Error::Damaged(_))
    ));
}

#[test]
fn a_small_file_cannot_unpack_without_end() {
    // 300 MB of nothing: allowed by the total, not by a file of this size.
    let mut chunks = wide(SINGLE);
    chunks.resize(102, 0);
    let mut encoder = ripbi_xpress9::Encoder::new().unwrap();
    let zeros = vec![0u8; 4 << 20];
    for _ in 0..75 {
        let small = encoder.encode_chunk(&zeros).unwrap();
        chunks.extend((zeros.len() as u32).to_le_bytes());
        chunks.extend((small.len() as u32).to_le_bytes());
        chunks.extend(small);
    }
    assert!(chunks.len() < 2 << 20, "{}", chunks.len());
    let r = opened(&pbix_with(&chunks));
    assert!(matches!(r, Err(Error::TooLarge(_))), "{r:?}");
}

#[test]
fn a_claimed_size_allocates_nothing() {
    let mut model = wide(SINGLE);
    model.resize(102, 0);
    model.extend((32u32 << 20).to_le_bytes());
    model.extend((32u32 << 20).to_le_bytes());
    model.extend([1, 2, 3]);
    assert!(matches!(opened(&pbix_with(&model)), Err(Error::Damaged(_))));
}

#[test]
fn nothing_is_left_behind() {
    let tmp = tempfile::tempdir().unwrap();
    let good = write(tmp.path(), "Shop.pbix", &pbix());
    let mut cut = pbix_with(&packed(&[7; 10_000], 1 << 20));
    let bad = write(tmp.path(), "Bad.pbix", &cut);
    cut.truncate(cut.len() / 2);
    let work = tmp.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let left = || std::fs::read_dir(&work).unwrap().count();
    let p = open(&good, &work, &Limits::default()).unwrap();
    #[cfg(unix)]
    assert_eq!(left(), 0, "the backup has no name even while it is open");
    drop(p);
    assert_eq!(left(), 0);
    assert!(open(&bad, &work, &Limits::default()).is_err());
    assert_eq!(left(), 0);
    // Nor anything beside the file.
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 3);
}
