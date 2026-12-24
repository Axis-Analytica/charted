//! The experimental `.pbit`: which rows it holds, where the real ones are read from, and
//! that charted opens it with its rows. No Power BI Desktop has opened one.
use charted_core::pbit::{MAX_ROWS, export};
use charted_core::{App, Request, Session};
use charted_model::*;
use serde_json::{Value, json};
use std::path::Path;

fn sample(dir: &Path) -> Session {
    let project = dir.join("p");
    let mut app = App::new(dir.join("state"));
    app.handle(Request::OpenSample {
        dir: Some(project.display().to_string()),
    })
    .unwrap();
    drop(app);
    Session::open(&project).unwrap()
}

fn schema(file: &Path, work: &Path) -> Value {
    let p = charted_pbix::open(file, work, &Default::default()).unwrap();
    serde_json::from_str(&p.model.unwrap()).unwrap()
}

fn m_of(schema: &Value, table: &str) -> String {
    let tables = schema["model"]["tables"].as_array().unwrap();
    let t = tables.iter().find(|t| t["name"] == table).unwrap();
    let lines = t["partitions"][0]["source"]["expression"]
        .as_array()
        .unwrap();
    let lines: Vec<&str> = lines.iter().map(|l| l.as_str().unwrap()).collect();
    lines.join("\n")
}

#[test]
fn a_template_holds_rows_that_match_and_opens_in_charted_with_them() {
    let dir = tempfile::tempdir().unwrap();
    let session = sample(dir.path());
    let file = dir.path().join("Harbor.pbit");
    let told = export(&session, &file).unwrap();
    let kept: u64 = told.iter().map(|t| t.kept).sum();
    assert!(kept <= MAX_ROWS * 5 / 4, "{told:?}");
    let of = |name: &str| told.iter().find(|t| t.table == name).unwrap();
    assert!(
        of("Sales").kept < of("Sales").all && of("Sales").kept > 1_000,
        "{told:?}"
    );
    assert!(told.iter().all(|t| t.kept > 0 && t.real && !t.made_up));
    // A date table has no gaps.
    assert_eq!(of("Date").kept, of("Date").all);

    // The files it was made from are the real source, behind one choice.
    let schema = schema(&file, dir.path());
    let sales = m_of(&schema, "Sales");
    assert!(sales.contains("Rows = if Data = \"Real source\" then RealRows else SampleRows"));
    assert!(
        sales.contains("Parquet.Document") || sales.contains("Csv.Document"),
        "{sales}"
    );
    let expressions = schema["model"]["expressions"].as_array().unwrap();
    let data = expressions.iter().find(|e| e["name"] == "Data").unwrap();
    assert!(
        data["expression"]
            .as_str()
            .unwrap()
            .starts_with("\"Sample data\" meta [IsParameterQuery=true, List={")
    );
    // No server to ask for: nothing here came from a schema.
    assert!(!expressions.iter().any(|e| e["name"] == "Server"));

    // charted opens it, with the rows.
    let (project, report) = charted_core::pbimport::import(&file, &dir.path().join("in")).unwrap();
    // All but the table that says which data was chosen, a question only Power BI asks.
    assert_eq!(report.loaded, told.len(), "{:?}", report.skipped);
    let back = Session::open(&project).unwrap();
    let (was, is) = (&session.project.model, &back.project.model);
    assert_eq!(is.relationships.len(), was.relationships.len());
    let db = back.database();
    for t in &told {
        let table = is.table_by_name(&t.table).unwrap();
        let n = db
            .query_u64(&format!("SELECT count(*) FROM \"{}\"", table.source))
            .unwrap();
        assert_eq!(n, t.kept, "{}", t.table);
    }
    // Every row that has a match in the project has it here.
    for r in &is.relationships {
        let (from, to) = (
            is.table(&r.from_table).unwrap(),
            is.table(&r.to_table).unwrap(),
        );
        let (a, b) = (
            from.column(&r.from_column).unwrap(),
            to.column(&r.to_column).unwrap(),
        );
        let lost = db
            .query_u64(&format!(
                "SELECT count(*) FROM \"{}\" WHERE \"{}\" IS NOT NULL AND \"{2}\" NOT IN (SELECT \"{3}\" FROM \"{4}\")",
                from.source, a.name, a.name, b.name, to.source
            ))
            .unwrap();
        assert_eq!(lost, 0, "{}[{}]", from.name, a.name);
    }
    // The page says so.
    let card = is.report.pages[0].visuals.last().unwrap();
    assert_eq!(card.visual_type, "card");
    let note = is
        .tables
        .iter()
        .flat_map(|t| &t.measures)
        .find(|m| m.name == "Data note");
    assert!(
        note.unwrap()
            .expression
            .contains("SAMPLE DATA: a part of the rows")
    );
}

/// Tables of *Start from a schema* read the database they stand for, and say whose rows
/// they have.
#[test]
fn made_up_tables_read_the_table_they_stand_for() {
    let dir = tempfile::tempdir().unwrap();
    let session = sample(dir.path());
    let folder = session.project.dir.clone();
    let mut model = session.project.model.clone();
    let mut queries = session.project.queries.clone();
    drop(session);
    // As that feature keeps them: rows in their own folder, the origin on the table.
    let t = model.tables.iter_mut().find(|t| t.name == "Store").unwrap();
    let q = queries.iter_mut().find(|q| q.table == t.source).unwrap();
    let from = folder.join(q.source.path());
    std::fs::create_dir_all(folder.join("data/made-up")).unwrap();
    let file = folder.join("data/made-up/store.parquet");
    std::fs::copy(&from, &file).unwrap();
    q.source = charted_compiler::steps::Source::Parquet {
        path: "data/made-up/store.parquet".into(),
    };
    t.extras.insert(
        "charted".into(),
        json!({ "origin": { "schema": "sales", "table": "STORES" } }),
    );
    let mut project = charted_core::project::Project::open(&folder).unwrap();
    project.model = model;
    project.queries = queries;
    project.save().unwrap();

    let session = Session::open(&folder).unwrap();
    let out = dir.path().join("Made.pbit");
    let told = export(&session, &out).unwrap();
    assert!(told.iter().find(|t| t.table == "Store").unwrap().made_up);
    let schema = schema(&out, dir.path());
    let m = m_of(&schema, "Store");
    assert!(
        m.contains("Sql.Database(Server, Database){[Schema=\"sales\", Item=\"STORES\"]}[Data], {\"StoreKey\""),
        "{m}"
    );
    let named: Vec<&str> = (schema["model"]["expressions"].as_array().unwrap().iter())
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert!(
        ["Data", "Server", "Database"]
            .iter()
            .all(|n| named.contains(n)),
        "{named:?}"
    );
    assert!(
        schema
            .to_string()
            .contains("SAMPLE DATA: these figures are made up")
    );
}

#[test]
fn a_typed_in_table_is_its_own_source() {
    use charted_tmdl::mquery::{template_m, to_query};
    let columns = [
        ("A \"b\"".to_string(), DataType::Double),
        ("Day".into(), DataType::Date),
    ];
    let rows = [
        vec![Some("1.5".into()), Some("2024-01-02".into())],
        vec![None, None],
    ];
    // Its real source can hold anything, also what looks like the template's own steps.
    let nasty =
        "let\n    #\"Changed Type\" = Table.TransformColumnTypes(Rows, {}) // in\nin\n    1";
    for real in [None, Some(nasty)] {
        let m = template_m(&columns, &rows, real, "Data");
        let (source, steps) = to_query(&m, &Default::default()).unwrap();
        let charted_compiler::steps::Source::Table {
            rows: back,
            columns: c,
        } = source
        else {
            panic!("{m}");
        };
        assert_eq!((back.as_slice(), c.as_slice()), (&rows[..], &columns[..]));
        assert!(steps.is_empty(), "{steps:?}");
    }
}
