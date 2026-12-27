//! Power Query charted can't run, in a project: its data (none, or a Parquet file that
//! came with the import) through opening, Refresh, Apply, a bundle and an export.

use charted_compiler::steps::{Query, Source, Step};
use charted_core::interop::{PbipOptions, export_pbip};
use charted_core::project::Project;
use charted_core::session::Session;
use charted_model::Change;
use std::path::{Path, PathBuf};

const TARGETS: &str = "let\n    Source = Clean(#\"Raw Targets\", Sql.Database(\"sql.example\", \"Plan\")) // by hand\nin\n    Source";

fn table(name: &str, partitions: &str) -> String {
    format!(
        "table {name}\n\n\tcolumn Region\n\t\tdataType: string\n\t\tsourceColumn: Region\n\n\tcolumn Amount\n\t\tdataType: double\n\t\tsourceColumn: Amount\n\n{partitions}"
    )
}

fn part(name: &str, m: &str) -> String {
    let body: String = m.lines().map(|l| format!("\t\t\t\t{l}\n")).collect();
    format!("\tpartition {name} = m\n\t\tmode: import\n\t\tsource =\n{body}\n")
}

/// A Power BI project with a CSV table, one charted can't run, one in two partitions, a
/// staging query and a function; imported.
fn imported(dir: &Path) -> PathBuf {
    let sm = dir.join("Plan.SemanticModel/definition");
    std::fs::create_dir_all(sm.join("tables")).unwrap();
    std::fs::write(dir.join("Plan.pbip"), "{}").unwrap();
    std::fs::write(dir.join("orders.csv"), "Region,Amount\nNorth,1\nSouth,2\n").unwrap();
    let write = |n: &str, t: String| std::fs::write(sm.join(n), t).unwrap();
    write(
        "tables/Orders.tmdl",
        table(
            "Orders",
            &part(
                "Orders",
                "let\n    Source = Csv.Document(File.Contents(\"orders.csv\"), [Delimiter=\",\", Encoding=65001]),\n    H = Table.PromoteHeaders(Source, [PromoteAllScalars=true])\nin\n    H",
            ),
        ),
    );
    write(
        "tables/Targets.tmdl",
        table("Targets", &part("Targets", TARGETS)),
    );
    write(
        "tables/Parts.tmdl",
        table(
            "Parts",
            &(part("P1", "Load(1)") + &part("P2", "Load(Orders)")),
        ),
    );
    write(
        "expressions.tmdl",
        "expression 'Raw Targets' = Load(2)\n\nexpression Clean = (a, b) => a\n".into(),
    );
    let (project, report) =
        charted_core::pbimport::import(&dir.join("Plan.pbip"), &dir.join("out")).unwrap();
    assert_eq!(report.loaded, 1, "{:?}", report.skipped);
    project
}

fn count(s: &Session, table: &str) -> u64 {
    s.database()
        .query_u64(&format!("SELECT count(*) FROM \"{table}\""))
        .unwrap()
}

fn queries(s: &Session, change: impl Fn(&mut Vec<Query>)) -> Vec<Query> {
    let mut q = s.project.queries.clone();
    change(&mut q);
    q
}

fn named<'a>(q: &'a mut [Query], name: &str) -> &'a mut Query {
    q.iter_mut().find(|q| q.name == name).unwrap()
}

fn step() -> Step {
    Step::KeepTopRows { count: 1 }
}

/// Gives Targets its rows as an import with data does: a Parquet file in the project.
fn with_snapshot(project: &Path) {
    std::fs::create_dir_all(project.join("data")).unwrap();
    let s = Session::open(project).unwrap();
    s.database()
        .execute(&format!(
            "COPY (SELECT * FROM (VALUES ('North', 10.5), ('South', 20), ('East', 30)) t(\"Region\", \"Amount\")) TO '{}' (FORMAT parquet)",
            project.join("data/Targets.parquet").display()
        ))
        .unwrap();
    drop(s);
    let mut p = Project::open(project).unwrap();
    if let Source::PowerQuery { snapshot, .. } = &mut named(&mut p.queries, "Targets").source {
        *snapshot = Some("data/Targets.parquet".into());
    }
    p.save().unwrap();
    std::fs::remove_dir_all(project.join(".cache")).unwrap();
}

fn exported(p: &Path, out: &Path, file: &str) -> String {
    export_pbip(
        &Project::open(p).unwrap(),
        out,
        &PbipOptions::default(),
        &Default::default(),
    )
    .unwrap();
    let sm = std::fs::read_dir(out)
        .unwrap()
        .flatten()
        .find(|e| e.path().to_string_lossy().ends_with(".SemanticModel"))
        .unwrap();
    std::fs::read_to_string(sm.path().join("definition").join(file)).unwrap()
}

#[test]
fn without_data_everything_else_works() {
    let dir = tempfile::tempdir().unwrap();
    let project = imported(dir.path());
    // Opening with and without the cache.
    std::fs::remove_dir_all(project.join(".cache")).unwrap();
    let mut s = Session::open(&project).unwrap();
    assert_eq!((count(&s, "orders"), count(&s, "targets")), (2, 0));
    let columns = s.project.model.table_by_name("Targets").unwrap().clone();
    s.refresh().unwrap();
    assert_eq!((count(&s, "orders"), count(&s, "targets")), (2, 0));
    // Another query changes, a kept one is renamed: its columns stay.
    let q = queries(&s, |q| {
        named(q, "Orders").steps.push(step());
        named(q, "Targets").name = "Plan".into();
    });
    s.apply_queries(q).unwrap();
    assert_eq!(count(&s, "orders"), 1);
    let plan = s.project.model.table_by_name("Plan").unwrap();
    assert_eq!(plan.columns, columns.columns);
    // Steps need rows, and one piece of M.
    for (name, why) in [("Plan", "no data"), ("Parts", "partitions")] {
        let e = s
            .apply_queries(queries(&s, |q| named(q, name).steps.push(step())))
            .unwrap_err();
        assert!(e.to_string().contains(why), "{e}");
    }
    // Nothing starts from a query without rows or columns.
    let e = s
        .apply_queries(queries(&s, |q| {
            let id = named(q, "Clean").id.clone();
            named(q, "Orders").source = Source::Reference { query: id };
        }))
        .unwrap_err();
    assert!(e.to_string().contains("can't run it"), "{e}");
}

#[test]
fn names_kept_m_uses_stay() {
    let dir = tempfile::tempdir().unwrap();
    let project = imported(dir.path());
    let mut s = Session::open(&project).unwrap();
    let orders = s.project.model.table_by_name("Orders").unwrap().id.clone();
    let e = s
        .commit(
            "Rename",
            vec![Change::RenameTable {
                table: orders.clone(),
                name: "Sales".into(),
            }],
        )
        .unwrap_err();
    assert!(
        e.to_string().contains(
            "\"Orders\" has to keep its name and stay in the project: the Power Query of \"Parts\""
        ),
        "{e}"
    );
    for change in [
        |q: &mut Vec<Query>| named(q, "Raw Targets").name = "Staging".into(),
        |q: &mut Vec<Query>| q.retain(|q| q.name != "Clean"),
        |q: &mut Vec<Query>| named(q, "Orders").name = "Sales".into(),
        |q: &mut Vec<Query>| q.retain(|q| q.name != "Orders"),
    ] {
        let q = queries(&s, change);
        let e = s.apply_queries(q).unwrap_err();
        assert!(e.to_string().contains("has to keep its name"), "{e}");
    }
    // Without the M that uses them, they can go; and other tables can change.
    let q = queries(&s, |q| {
        q.retain(|q| !["Targets", "Raw Targets", "Clean"].contains(&q.name.as_str()))
    });
    s.apply_queries(q).unwrap();
    assert!(s.project.model.table_by_name("Targets").is_none());
    // A table's removal leaves its query, which an export still has by that name.
    s.commit("Remove", vec![Change::RemoveTable { table: orders }])
        .unwrap();
    // Partitions go with their table.
    let parts = s.project.model.table_by_name("Parts").unwrap().id.clone();
    s.commit("Remove", vec![Change::RemoveTable { table: parts }])
        .unwrap();
    s.save().unwrap();
    drop(s);
    let e = exported(&project, &dir.path().join("pbi"), "expressions.tmdl");
    assert!(e.contains("\nexpression Orders ="), "{e}");
    assert!(!e.contains("expression Parts"), "{e}");
}

#[test]
fn a_snapshot_gives_the_rows_and_takes_steps() {
    let dir = tempfile::tempdir().unwrap();
    let project = imported(dir.path());
    with_snapshot(&project);
    let mut s = Session::open(&project).unwrap();
    assert_eq!(count(&s, "targets"), 3);
    s.refresh().unwrap();
    assert_eq!(count(&s, "targets"), 3);
    let q = queries(&s, |q| {
        named(q, "Targets").steps.push(step());
        let id = named(q, "Targets").id.clone();
        let mut copy = named(q, "Orders").clone();
        copy.id = "reads-targets".into();
        copy.name = "Reads targets".into();
        copy.table = "reads_targets".into();
        copy.source = Source::Reference { query: id };
        copy.steps.clear();
        q.push(copy);
    });
    s.apply_queries(q).unwrap();
    assert_eq!((count(&s, "targets"), count(&s, "reads_targets")), (1, 1));
    s.save().unwrap();
    drop(s);

    // The original M is whole, under the added step.
    let out = dir.path().join("pbi");
    let t = exported(&project, &out, "tables/Targets.tmdl");
    let whole: String = TARGETS.lines().map(|l| format!("\t\t\t\t{l}\n")).collect();
    assert!(t.contains(&whole), "{t}");
    assert!(t.contains("Table.FirstN("), "{t}");
    // Read back, the query that starts from it still finds it.
    let pbip = std::fs::read_dir(&out)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "pbip"))
        .unwrap();
    let (again, _) = charted_core::pbimport::import(&pbip, &dir.path().join("again")).unwrap();
    let p = Project::open(&again).unwrap();
    let reads = p
        .queries
        .iter()
        .find(|q| q.name == "Reads targets")
        .unwrap();
    let id = reads.references()[0];
    assert!(p.queries.iter().any(|q| q.id == id && q.name == "Targets"));
    drop(Session::open(&again).unwrap());

    // In a bundle, without the cache.
    let bundle = dir.path().join("Plan.chartedz");
    charted_core::bundle::write(&project, &bundle).unwrap();
    let copy = charted_core::bundle::unpack(&bundle, &dir.path().join("unpacked")).unwrap();
    let c = Session::open(&copy).unwrap();
    assert_eq!(count(&c, "targets"), 1);
}

#[test]
fn rows_that_cant_be_loaded_again_are_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let project = imported(dir.path());
    with_snapshot(&project);
    let mut s = Session::open(&project).unwrap();
    let file = project.join("data/Targets.parquet");
    std::fs::remove_file(&file).unwrap();
    s.refresh().unwrap();
    assert_eq!(count(&s, "targets"), 3);
    let q = queries(&s, |q| named(q, "Targets").steps.push(step()));
    let e = s.apply_queries(q).unwrap_err();
    assert!(
        e.to_string()
            .contains("isn't in the project folder any more"),
        "{e}"
    );
    assert_eq!(count(&s, "targets"), 3);
    drop(s);
    let check = charted_core::check::check(&project);
    assert!(
        check.warnings.iter().any(|w| w.contains("Targets.parquet")),
        "{check:?}"
    );
    // With the cache gone too, or a file that isn't Parquet, the project still opens.
    for content in [None, Some("not parquet")] {
        std::fs::remove_dir_all(project.join(".cache")).unwrap();
        if let Some(c) = content {
            std::fs::write(&file, c).unwrap();
        }
        let s = Session::open(&project).unwrap();
        assert_eq!((count(&s, "orders"), count(&s, "targets")), (2, 0));
    }
}
