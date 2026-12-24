//! Damaged files: seeded changes at every layer of a made-up `.pbix` give an answer or
//! an error, never a panic or a hang, and no step reads past its limits.
mod common;

use charted_pbix::{Limits, open};
use common::*;
use std::time::{Duration, Instant};

/// xorshift64*: the same changes on every run and every platform.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Flips, cuts, splices, repeats or overwrites bytes, a few times.
fn damage(bytes: &[u8], rng: &mut Seeded) -> Vec<u8> {
    let mut b = bytes.to_vec();
    for _ in 0..=rng.below(3) {
        if b.is_empty() {
            break;
        }
        let at = rng.below(b.len());
        let len = (1 + rng.below(64)).min(b.len() - at);
        match rng.below(6) {
            0 => b[at] ^= 1 << rng.below(8),
            1 => b.truncate(at),
            2 => {
                b.drain(at..at + len);
            }
            3 => {
                let from = rng.below(b.len() - len + 1);
                let piece = b[from..from + len].to_vec();
                b.splice(at..at, piece);
            }
            4 => {
                let extreme = [0u8, 0xff, 0x7f, 0x80][rng.below(4)];
                b[at..at + len.min(8)].fill(extreme);
            }
            _ => b[at] = rng.next() as u8,
        }
    }
    b
}

/// Opens the file and reads everything it offers, as an import would.
fn exercise(bytes: &[u8]) -> bool {
    let tmp = tempfile::tempdir().unwrap();
    let path = write(tmp.path(), "x.pbix", bytes);
    // Small limits, so that a run past one is seen quickly.
    let limits = Limits {
        max_unpacked: 8 << 20,
        max_text_part: 1 << 20,
        max_text: 4 << 20,
        max_xml: 1 << 20,
        max_metadata: 4 << 20,
        max_table: 8 << 20,
        max_steps: 5_000_000,
        ..Limits::default()
    };
    let Ok(p) = open(&path, tmp.path(), &limits) else {
        return false;
    };
    if let Some(d) = &p.data {
        for f in d.backup.files() {
            if let Ok(b) = d.backup.file(&f.name) {
                assert_eq!(b.len() as u64, f.size);
            }
        }
        for t in ["Column", "ColumnStorage", "Table", "Annotation"] {
            let _ = d.metadata.rows(t);
        }
    }
    if let Some(m) = &p.model {
        let _ = charted_tmdl::read::from_bim(m, "x");
    }
    true
}

/// Runs `n` damaged files made by `make`, each within a time no honest one comes near.
fn runs(name: &str, seed: u64, n: usize, make: impl Fn(&mut Seeded) -> Vec<u8>) {
    let mut rng = Seeded(seed);
    let mut opened = 0;
    for i in 0..n {
        let bytes = make(&mut rng);
        let started = Instant::now();
        opened += exercise(&bytes) as usize;
        let took = started.elapsed();
        assert!(took < Duration::from_secs(20), "{name} {i} took {took:?}");
    }
    println!("{name}: {opened} of {n} still opened");
    // The most this process ever held, all tests running at once.
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let peak = status.lines().find_map(|l| l.strip_prefix("VmHWM:"));
        let peak = peak.unwrap().trim().trim_end_matches("kB").trim();
        let mb = peak.parse::<u64>().unwrap() / 1024;
        assert!(mb < 512, "{name} took {mb} MB");
        println!("{name}: {mb} MB at most");
    }
}

#[test]
fn the_zip() {
    let good = pbix();
    assert!(exercise(&good));
    runs("zip", 1, 400, |r| damage(&good, r));
}

#[test]
fn the_text_parts() {
    let model = packed(&small_backup(&database(SCHEMA), &same, &same), 1 << 20);
    runs("text", 2, 300, |r| {
        zip_of(&[
            ("Report/Layout", &damage(&wide(LAYOUT), r)),
            ("DataMashup", &damage(&mashup(M), r)),
            ("DataModel", &model),
        ])
    });
    let schema =
        wide(r#"{"model":{"tables":[{"name":"T","partitions":[{"source":{"type":"query"}}]}]}}"#);
    runs("template", 3, 300, |r| {
        zip_of(&[
            ("DataModelSchema", &damage(&schema, r)),
            ("DataMashup", &damage(&mashup(M), r)),
        ])
    });
    // The M itself, inside an undamaged package.
    runs("section", 4, 300, |r| {
        let m = String::from_utf8_lossy(&damage(M.as_bytes(), r)).into_owned();
        zip_of(&[("DataModelSchema", &schema), ("DataMashup", &mashup(&m))])
    });
}

#[test]
fn the_compressed_stream() {
    let good = packed(&small_backup(&database(SCHEMA), &same, &same), 8 << 10);
    runs("chunks", 5, 400, |r| pbix_with(&damage(&good, r)));
}

#[test]
fn the_backup() {
    let good = small_backup(&database(SCHEMA), &same, &same);
    runs("backup", 6, 300, |r| {
        pbix_with(&packed(&some_bytes(damage(&good, r)), 1 << 20))
    });
    // The header page, the directory and the log are a small part of the whole, so they
    // get changes of their own.
    runs("header", 7, 200, |r| {
        let mut b = good.clone();
        let head = damage(&b[..600], r);
        b.splice(..600, head);
        pbix_with(&packed(&some_bytes(b), 1 << 20))
    });
    let db = database(SCHEMA);
    let bent =
        |r: &mut Seeded, s: String| String::from_utf8_lossy(&damage(s.as_bytes(), r)).into_owned();
    runs("directory and log", 8, 400, |r| {
        let (a, b) = (r.next() | 1, r.next() | 1);
        let directory = |s: String| bent(&mut Seeded(a), s);
        let log = |s: String| bent(&mut Seeded(b), s);
        let backup = if a & 2 == 0 {
            small_backup(&db, &directory, &same)
        } else {
            small_backup(&db, &same, &log)
        };
        pbix_with(&packed(&backup, 1 << 20))
    });
}

#[test]
fn the_database() {
    let good = database(SCHEMA);
    runs("database", 9, 600, |r| {
        let db = damage(&good, r);
        pbix_with(&packed(&small_backup(&db, &same, &same), 1 << 20))
    });
    // Its first page holds the schema: what SQLite is told about everything else.
    runs("schema", 10, 400, |r| {
        let mut db = good.clone();
        for _ in 0..4 {
            let at = 100 + r.below(3900);
            db[at] = r.next() as u8;
        }
        pbix_with(&packed(&small_backup(&db, &same, &same), 1 << 20))
    });
}

fn some_bytes(b: Vec<u8>) -> Vec<u8> {
    if b.is_empty() { vec![0] } else { b }
}

fn small_backup(
    db: &[u8],
    directory: &dyn Fn(String) -> String,
    log: &dyn Fn(String) -> String,
) -> Vec<u8> {
    let files: &[(&str, &[u8])] = &[("metadata.sqlitedb", db), ("a.idf", b"abcdefgh")];
    Shape {
        directory,
        log,
        ..Shape::of(files)
    }
    .build()
}
