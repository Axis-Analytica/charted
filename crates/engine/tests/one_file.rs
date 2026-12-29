//! A project closed while one of its queries runs, and opened again at once: its database
//! file must not be open twice in one process. DuckDB doesn't stop that, and each writes its
//! own state over the other's.

use charted_engine::{Database, DbOptions};

/// The same steps for the same seed.
struct Steps(u64);

impl Steps {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = (self.0)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }

    /// Loads, drops or writes down a table, as applying queries does.
    fn step(&mut self, db: &Database) {
        let t = self.next(4);
        let sql = match self.next(4) {
            0 => format!("DROP TABLE IF EXISTS t{t}"),
            3 => "CHECKPOINT".into(),
            _ => format!(
                "CREATE OR REPLACE TABLE t{t} AS SELECT i, 'name ' || (i * {}) AS s FROM range({}) r(i)",
                self.next(99),
                [10, 3000, 60_000][self.next(3) as usize]
            ),
        };
        db.execute(&sql).unwrap();
    }
}

#[test]
fn a_file_opened_again_while_it_is_open_is_never_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let options = DbOptions::default();
    for seed in 1..=30 {
        let path = dir.path().join(format!("{seed}.duckdb"));
        let mut steps = Steps(seed);
        let before = Database::open(Some(&path), &options).unwrap();
        (0..5).for_each(|_| steps.step(&before));
        // What a running query has: a connection, after the project let go of the database.
        let mut running = Some(before.connection().unwrap());
        drop(before);
        let again = Database::open(Some(&path), &options).unwrap();
        (0..3).for_each(|_| steps.step(&again));
        if seed % 2 == 0 {
            running = None;
        }
        (0..3).for_each(|_| steps.step(&again));
        drop(again);
        drop(running);
        let last = Database::open(Some(&path), &options).unwrap();
        for t in 0..4 {
            if last.table_exists(&format!("t{t}")).unwrap() {
                last.query_u64(&format!("SELECT count(s) + count(i) FROM t{t}"))
                    .unwrap();
            }
        }
    }
}

/// Closing takes a while when there is much to write. Opening waits for it.
#[test]
fn a_file_that_is_closing_is_waited_for() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.duckdb");
    let options = DbOptions::default();
    for round in 0..10 {
        let db = Database::open(Some(&path), &options).unwrap();
        let sql =
            format!("CREATE OR REPLACE TABLE t AS SELECT range + {round} AS i FROM range(200000)");
        db.execute(&sql).unwrap();
        let closing = std::thread::spawn(move || drop(db));
        let again = Database::open(Some(&path), &options).unwrap();
        assert_eq!(again.query_u64("SELECT min(i) FROM t").unwrap(), round);
        closing.join().unwrap();
    }
}
