//! Files on the network that someone else's Power BI project names: nothing looks for
//! them until the user locates the file or refreshes.
//!
//! Looking for a file on another computer can't be seen from here, so these paths have
//! the form of a network or device path and lead to a file that exists: had anything
//! read it, its rows would be there.

#[path = "../../pbix/tests/common/mod.rs"]
mod common;

use charted_compiler::steps::{Query, Source, is_network_path};
use charted_core::pbimport::{ImportReport, import};
use charted_core::session::Session;
use charted_core::sources::{Consent, SourceState};
use charted_tmdl::read::SkipCode;
use std::path::{Path, PathBuf};

/// The file by a path that `is_network_path` holds back, and that opens all the same. On
/// Windows that is the drive's own share, which needs an administrator (as in CI): DuckDB
/// can't open `\\?\C:\…`.
fn by_device(path: &Path) -> String {
    let path = charted_core::os::canonicalize(path).unwrap();
    let text = path.display().to_string();
    let text = if cfg!(windows) {
        format!(r"\\localhost\{}", text.replacen(':', "$", 1))
    } else {
        format!("/{text}")
    };
    assert!(
        is_network_path(&text) && Path::new(&text).exists(),
        "{text}"
    );
    text
}

/// A folder standing in for someone's server, with `far.csv` in it. It is outside the
/// project, so that nothing in it is found next to the project.
fn server(tmp: &Path) -> PathBuf {
    let dir = tmp.join("server");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("far.csv"), "a\n1\n2\n").unwrap();
    dir
}

/// A model whose tables, with one column `a`, have these queries (M text).
fn model(tables: &[(&str, String)], parameters: &[(&str, &str)]) -> String {
    let tables: Vec<_> = tables
        .iter()
        .map(|(name, m)| {
            serde_json::json!({
                "name": name,
                "columns": [{ "name": "a", "dataType": "int64", "sourceColumn": "a" }],
                "partitions": [{ "name": name, "mode": "import", "source": { "type": "m", "expression": m } }],
            })
        })
        .collect();
    let expressions: Vec<_> = parameters
        .iter()
        .map(|(name, value)| {
            serde_json::json!({
                "name": name,
                "kind": "m",
                "expression": format!("\"{value}\" meta [IsParameterQuery=true, Type=\"Text\"]"),
            })
        })
        .collect();
    serde_json::json!({ "model": { "tables": tables, "expressions": expressions } }).to_string()
}

/// Someone's Power BI project with this model.
fn theirs(tmp: &Path, model: &str) -> PathBuf {
    let project = tmp.join("theirs");
    let folder = project.join("T.SemanticModel");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(project.join("T.pbip"), "{}").unwrap();
    std::fs::write(folder.join("model.bim"), model).unwrap();
    project
}

/// Reads a CSV file; `file` is an M expression.
fn csv(file: &str) -> String {
    format!(
        "let\n    Source = Csv.Document(File.Contents({file}), [Delimiter=\",\", Encoding=65001, QuoteStyle=QuoteStyle.Csv]),\n    #\"Promoted Headers\" = Table.PromoteHeaders(Source, [PromoteAllScalars=true])\nin\n    #\"Promoted Headers\""
    )
}

fn rows(s: &Session, table: &str) -> u64 {
    let snapshot = s.snapshot().unwrap();
    let t = snapshot
        .model
        .tables
        .iter()
        .find(|t| t.name == table)
        .unwrap();
    snapshot.tables.iter().find(|x| x.id == t.id).unwrap().rows
}

fn state(s: &Session, query: &str) -> SourceState {
    let all = s.source_status();
    all.into_iter().find(|x| x.name == query).unwrap().state
}

fn held_back(report: &ImportReport, name: &str) -> bool {
    report
        .skipped
        .iter()
        .any(|s| s.name == name && s.code == SkipCode::DataNotFound && s.reason.contains("network"))
}

/// The queries with one of them pointed at another file, as Locate does.
fn located(s: &Session, name: &str, to: &Path) -> Vec<Query> {
    let mut queries = s.project.queries.clone();
    let q = queries.iter_mut().find(|q| q.name == name).unwrap();
    let Source::Csv { path, .. } = &mut q.source else {
        panic!("{:?}", q.source)
    };
    *path = to.display().to_string();
    queries
}

#[test]
fn a_network_path_waits_until_the_file_is_located() {
    let tmp = tempfile::tempdir().unwrap();
    let file = server(tmp.path()).join("far.csv");
    let far = by_device(&file);
    let bim = model(
        &[
            ("Far", csv(&format!("\"{far}\""))),
            ("Other", csv(&format!("\"{far}\""))),
            ("Follows", "let\n    Source = Far\nin\n    Source".into()),
        ],
        &[],
    );
    let (dir, report) = import(&theirs(tmp.path(), &bim), &tmp.path().join("out")).unwrap();
    assert_eq!(report.loaded, 0, "{:?}", report.skipped);
    assert!(held_back(&report, "Far") && held_back(&report, "Other"));
    assert!(
        report
            .skipped
            .iter()
            .any(|s| s.name == "Follows" && s.code == SkipCode::DataLoadFailed),
        "{:?}",
        report.skipped
    );

    // Opening it doesn't look either, with or without the cache.
    for cached in [true, false] {
        if !cached {
            std::fs::remove_dir_all(dir.join(".cache")).unwrap();
        }
        let s = Session::open(&dir).unwrap();
        assert_eq!(state(&s, "Far"), SourceState::Held);
        assert_eq!((rows(&s, "Far"), rows(&s, "Follows")), (0, 0));
        // Nor does a preview in the query editor, or one that starts from it.
        for q in &s.project.queries {
            let e = s
                .prepared(q, &s.project.queries, 0)
                .map(|_| ())
                .unwrap_err();
            assert!(e.to_string().contains("network location"), "{e}");
        }
    }
    let check = charted_core::check::check(&dir);
    assert!(check.errors.is_empty(), "{:?}", check.errors);
    assert!(check.warnings.iter().any(|w| w.contains("network")));

    // Editing its steps isn't locating it.
    let mut s = Session::open(&dir).unwrap();
    let mut renamed = s.project.queries.clone();
    renamed.iter_mut().find(|q| q.name == "Far").unwrap().name = "Farther".into();
    assert!(s.apply_queries(renamed).is_err());
    assert_eq!(rows(&s, "Far"), 0);

    // Locating one loads it and what starts from it, and leaves the other alone.
    let queries = located(&s, "Far", &file);
    s.apply_queries(queries).unwrap();
    assert_eq!((rows(&s, "Far"), rows(&s, "Follows")), (2, 2));
    assert_eq!(state(&s, "Far"), SourceState::Current);
    assert_eq!(rows(&s, "Other"), 0);
    assert_eq!(state(&s, "Other"), SourceState::Held);
}

#[test]
fn a_refresh_reads_it_and_it_is_watched_from_then_on() {
    let tmp = tempfile::tempdir().unwrap();
    let state_dir = tmp.path().join("state");
    let open = |dir: &Path| Session::open_with(dir, Consent::read(&state_dir)).unwrap();
    let file = server(tmp.path()).join("far.csv");
    let bim = model(&[("Far", csv(&format!("\"{}\"", by_device(&file))))], &[]);
    let (dir, _) = import(&theirs(tmp.path(), &bim), &tmp.path().join("out")).unwrap();
    let mut s = open(&dir);
    s.refresh().unwrap();
    assert_eq!(rows(&s, "Far"), 2);
    assert_eq!(state(&s, "Far"), SourceState::Current);
    s.save().unwrap();
    drop(s);
    assert_eq!(state(&open(&dir), "Far"), SourceState::Current);
    // Also without the cache, which is loaded again from there.
    std::fs::remove_dir_all(dir.join(".cache")).unwrap();
    let s = open(&dir);
    assert_eq!(rows(&s, "Far"), 2);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(state(&s, "Far"), SourceState::Missing);
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let to = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), to).unwrap();
        }
    }
}

/// A project folder sent with its cache can say anything there, also that its files were
/// loaded before.
#[test]
fn what_a_project_says_about_itself_does_not_let_it_out() {
    let tmp = tempfile::tempdir().unwrap();
    let file = server(tmp.path()).join("far.csv");
    let bim = model(&[("Far", csv(&format!("\"{}\"", by_device(&file))))], &[]);
    let (dir, _) = import(&theirs(tmp.path(), &bim), &tmp.path().join("out")).unwrap();
    // Refreshed and saved by the sender, whose charted remembers it.
    let sender = tmp.path().join("sender");
    let mut s = Session::open_with(&dir, Consent::read(&sender)).unwrap();
    s.refresh().unwrap();
    s.save().unwrap();
    drop(s);
    assert!(dir.join(".cache/sources.json").is_file());
    let got = tmp.path().join("got");
    copy(&dir, &got);

    let state_dir = tmp.path().join("state");
    let open = |dir: &Path| Session::open_with(dir, Consent::read(&state_dir)).unwrap();
    for cached in [true, false] {
        if !cached {
            std::fs::remove_file(got.join(".cache/data.duckdb")).unwrap();
        }
        let s = open(&got);
        assert_eq!(state(&s, "Far"), SourceState::Held);
        // The rows it was sent with are there, and nothing reads newer ones.
        assert_eq!(rows(&s, "Far"), if cached { 2 } else { 0 });
        assert!(
            s.prepared(&s.project.queries[0], &s.project.queries, 0)
                .is_err()
        );
    }

    // What the user agreed to holds for that project and that location only.
    let mut s = open(&got);
    s.refresh().unwrap();
    s.save().unwrap();
    drop(s);
    assert_eq!(state(&open(&got), "Far"), SourceState::Current);
    let elsewhere = tmp.path().join("elsewhere");
    copy(&got, &elsewhere);
    assert_eq!(state(&open(&elsewhere), "Far"), SourceState::Held);
    let other = server(tmp.path()).join("other.csv");
    std::fs::copy(&file, &other).unwrap();
    let query = std::fs::read_dir(got.join("queries"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "json"))
        .unwrap();
    let text = std::fs::read_to_string(&query).unwrap();
    std::fs::write(&query, text.replace("far.csv", "other.csv")).unwrap();
    assert_eq!(state(&open(&got), "Far"), SourceState::Held);
}

/// Nor does a view in the cached data that has the table's name.
#[test]
fn cached_data_with_a_view_or_a_macro_is_not_used() {
    let tmp = tempfile::tempdir().unwrap();
    let file = server(tmp.path()).join("far.csv");
    let far = by_device(&file);
    let bim = model(&[("Far", csv(&format!("\"{far}\"")))], &[]);
    let (dir, _) = import(&theirs(tmp.path(), &bim), &tmp.path().join("out")).unwrap();
    let table = Session::open(&dir).unwrap().project.model.tables[0]
        .source
        .clone();
    let path = dir.join(".cache/data.duckdb");
    for sql in [
        format!("DROP TABLE {table}; CREATE VIEW {table} AS SELECT * FROM read_csv('{far}')"),
        format!("CREATE SCHEMA x; CREATE VIEW x.y AS SELECT * FROM read_csv('{far}')"),
        format!("CREATE MACRO lower(x) AS (SELECT max(a) FROM read_csv('{far}'))"),
        format!("CREATE MACRO far() AS TABLE SELECT * FROM read_csv('{far}')"),
    ] {
        let db = charted_engine::Database::open(Some(&path), &Default::default()).unwrap();
        db.execute(&sql).unwrap();
        drop(db);
        let s = Session::open(&dir).unwrap();
        assert_eq!(rows(&s, "Far"), 0, "{sql}");
        let left = s
            .database()
            .query_u64("SELECT count(*) FROM duckdb_views() WHERE NOT internal")
            .unwrap();
        assert_eq!(left, 0, "{sql}");
    }
}

#[test]
fn a_source_folder_on_the_network_is_held_back_too() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = by_device(&server(tmp.path()));
    let bim = model(
        &[("Far", csv("SourceFolder & \"far.csv\""))],
        &[("SourceFolder", &format!("{folder}/"))],
    );
    let (dir, report) = import(&theirs(tmp.path(), &bim), &tmp.path().join("out")).unwrap();
    assert_eq!(report.loaded, 0);
    assert!(held_back(&report, "Far"), "{:?}", report.skipped);
    let s = Session::open(&dir).unwrap();
    assert_eq!(state(&s, "Far"), SourceState::Held);
}

#[test]
fn every_kind_of_file_and_folder_is_held_back() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = by_device(&server(tmp.path()));
    let bim = model(&[("T", csv("\"nowhere.csv\""))], &[]);
    let (dir, _) = import(&theirs(tmp.path(), &bim), &tmp.path().join("out")).unwrap();
    let project = charted_core::project::Project::open(&dir).unwrap();
    let like = project.queries[0].clone();
    drop(project);
    let path = |name: &str| format!("{folder}/{name}");
    let sources = serde_json::json!([
        { "kind": "folder", "path": folder, "pattern": "*.csv", "header": true },
        { "kind": "excel", "path": path("a.xlsx"), "sheet": "S", "header": true },
        { "kind": "parquet", "path": path("a.parquet") },
        { "kind": "json", "path": path("a.json") },
        { "kind": "sqlite", "path": path("a.db"), "table": "t" },
    ]);
    let queries: Vec<Query> = sources
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, source)| Query {
            id: format!("q{i}"),
            source: serde_json::from_value(source.clone()).unwrap(),
            ..like.clone()
        })
        .collect();
    let status =
        charted_core::sources::status("", &queries, &Default::default(), &Default::default());
    assert_eq!(status.len(), 5);
    assert!(status.iter().all(|s| s.state == SourceState::Held));
}

#[test]
fn a_file_next_to_the_project_is_found_by_its_network_name() {
    let tmp = tempfile::tempdir().unwrap();
    let bim = model(
        &[(
            "Near",
            csv(r#""\\no-such-server.invalid\share\data\near.csv""#),
        )],
        &[],
    );
    let project = theirs(tmp.path(), &bim);
    std::fs::create_dir_all(project.join("data")).unwrap();
    std::fs::write(project.join("data/near.csv"), "a\n1\n").unwrap();
    let (dir, report) = import(&project, &tmp.path().join("out")).unwrap();
    assert_eq!(report.loaded, 1, "{:?}", report.skipped);
    let s = Session::open(&dir).unwrap();
    assert_eq!(state(&s, "Near"), SourceState::Current);
}

#[test]
fn a_desktop_file_is_treated_the_same() {
    let tmp = tempfile::tempdir().unwrap();
    let far = by_device(&server(tmp.path()).join("far.csv"));
    let bim = model(&[("Far", csv(&format!("\"{far}\"")))], &[]);
    let file = common::zip_of(&[
        ("DataModelSchema", &common::wide(&bim)),
        ("Report/Layout", &common::wide(common::LAYOUT)),
    ]);
    // In a folder of its own: next to it, the file would be found.
    let theirs = tmp.path().join("theirs");
    std::fs::create_dir(&theirs).unwrap();
    let file = common::write(&theirs, "T.pbit", &file);
    let (dir, report) = import(&file, &tmp.path().join("out")).unwrap();
    assert_eq!(report.loaded, 0);
    assert!(held_back(&report, "Far"), "{:?}", report.skipped);
    assert_eq!(
        state(&Session::open(&dir).unwrap(), "Far"),
        SourceState::Held
    );
}
