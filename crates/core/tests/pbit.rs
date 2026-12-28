//! The experimental `.pbit`: which rows it holds, where the real ones are read from, and
//! that charted opens it with its rows. Power BI Desktop does too (seen on 2026-12-27).
use charted_compiler::steps::{Source, Step};
use charted_core::interop::export_report;
use charted_core::pbit::{MAX_ROWS, PbitOptions, export};
use charted_core::session::CoreError;
use charted_core::{App, Request, Session};
use charted_model::*;
use serde_json::Value;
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
    let told = export(&session, &file, &PbitOptions { real_rows: true }).unwrap();
    let kept: u64 = told.iter().map(|t| t.kept).sum();
    assert!(kept <= MAX_ROWS * 5 / 4, "{told:?}");
    let of = |name: &str| told.iter().find(|t| t.table == name).unwrap();
    assert!(
        of("Sales").kept < of("Sales").all && of("Sales").kept > 1_000,
        "{told:?}"
    );
    assert!(told.iter().all(|t| t.kept > 0 && t.source && !t.made_up));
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
    // Power BI reads `text` in a table's type; `type text` there made it refuse the file.
    let about = m_of(&schema, "About the data");
    assert!(about.contains("type table [Data = text]"), "{about}");
    // A date table's key is its date in Power BI, though the relationships use a number:
    // otherwise everything about last year is blank there.
    let tables = schema["model"]["tables"].as_array().unwrap();
    let date = tables.iter().find(|t| t["name"] == "Date").unwrap();
    let keys: Vec<&Value> = (date["columns"].as_array().unwrap().iter())
        .filter(|c| c["isKey"] == true)
        .map(|c| &c["name"])
        .collect();
    assert_eq!(keys, ["Date"]);
    // No server to ask for: nothing here came from a schema.
    assert!(!expressions.iter().any(|e| e["name"] == "Server"));

    // charted opens it, with the rows.
    let (project, report) = charted_core::pbimport::import(&file, &dir.path().join("in")).unwrap();
    // All but the table that says which data was chosen, a question only Power BI asks.
    assert_eq!(report.loaded, told.len(), "{:?}", report.skipped);
    let back = Session::open(&project).unwrap();
    let (was, is) = (&session.project.model, &back.project.model);
    assert_eq!(is.relationships.len(), was.relationships.len());
    // charted's own key comes back.
    let date = is.table_by_name("Date").unwrap();
    let keys: Vec<&str> = (date.columns.iter().filter(|c| c.is_key))
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(keys, ["DateKey"]);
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

const SCHEMA: &str = "
CREATE TABLE warehouse.shop.DIM_STORE (StoreKey int PRIMARY KEY, City varchar(40));
CREATE TABLE warehouse.shop.FACT_SALES (
  SaleKey int PRIMARY KEY, StoreKey int REFERENCES warehouse.shop.DIM_STORE (StoreKey), Amount decimal(9,2)
);";

/// A project from a schema, changed by `edit` and opened again.
fn schema_start(dir: &Path, edit: impl FnOnce(&mut charted_core::project::Project)) -> Session {
    let read = charted_core::madeup::read(SCHEMA);
    let folder =
        charted_core::madeup::create(dir, "Shop", &read.schema, &dir.join("state")).unwrap();
    let mut p = charted_core::project::Project::open(&folder).unwrap();
    edit(&mut p);
    p.save().unwrap();
    Session::open(&folder).unwrap()
}

fn names(schema: &Value) -> Vec<&str> {
    let all = schema["model"]["expressions"].as_array().unwrap();
    all.iter().map(|e| e["name"].as_str().unwrap()).collect()
}

/// Made-up rows are the sample, and the real source is the table each stands for.
#[test]
fn made_up_tables_read_the_table_they_stand_for() {
    let dir = tempfile::tempdir().unwrap();
    let mut table = String::new();
    let session = schema_start(dir.path(), |p| {
        let fact = |t: &&Table| t.columns.iter().any(|c| c.name == "Amount");
        let t = p.model.tables.iter().find(fact).unwrap();
        table = t.name.clone();
        let q = p.queries.iter_mut().find(|q| q.table == t.source).unwrap();
        // A step of the query is taken after the real table too.
        q.steps = vec![Step::KeepTopRows { count: 50 }];
    });
    let out = dir.path().join("Made.pbit");
    // No flag is needed: nobody's data is in it.
    let told = export(&session, &out, &PbitOptions::default()).unwrap();
    assert!(
        told.iter().all(|t| t.made_up && t.source && t.kept > 0),
        "{told:?}"
    );
    let schema = schema(&out, dir.path());
    let other = told.iter().find(|t| t.table != table).unwrap();
    let m = m_of(&schema, &other.table);
    assert!(
        m.contains("Table.SelectColumns(Sql.Database(Server, Database){[Schema=\"shop\", Item=\"DIM_STORE\"]}[Data], {\"StoreKey\", \"City\"})"),
        "{m}"
    );
    let m = m_of(&schema, &table);
    assert!(m.contains("Item=\"FACT_SALES\"]}[Data]"), "{m}");
    assert!(m.contains("Table.FirstN(Source, 50)"), "{m}");
    // Nothing reads a file, so Power BI has no folder to ask for.
    assert_eq!(names(&schema), ["Data", "Server", "Database"]);
    let text = schema.to_string();
    assert!(
        text.contains("\\\"warehouse\\\" meta [IsParameterQuery=true"),
        "{text}"
    );
    assert!(text.contains("SAMPLE DATA: these figures are made up"));
    assert!(!text.contains(&dir.path().display().to_string()));
}

/// A template is made to be handed to others: rows that aren't made up go in only when
/// that is asked for.
#[test]
fn real_rows_are_refused_unless_allowed() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("Real.pbit");
    let refused = |session: &Session| match export(session, &out, &PbitOptions::default()) {
        Err(CoreError::RealRows(what)) => {
            assert!(!out.exists());
            what
        }
        other => panic!("{other:?}"),
    };
    let sample = sample(dir.path());
    let what = refused(&sample);
    assert!(what.iter().any(|w| w.starts_with("Customer (")), "{what:?}");
    // Allowed, the file says so to whoever opens it.
    export(&sample, &out, &PbitOptions { real_rows: true }).unwrap();
    std::fs::remove_file(&out).unwrap();
    let queries = &sample.project.queries;
    let store = queries.iter().find(|q| q.name == "Store").unwrap();
    let mut file = serde_json::to_value(&store.source).unwrap();
    let path = sample.project.dir.join(store.source.path());
    file["path"] = path.display().to_string().into();
    let file: Source = serde_json::from_value(file).unwrap();
    drop(sample);

    // One real table among made-up ones: a file, rows typed in, or both kinds appended.
    let typed = Source::Table {
        columns: vec![
            ("StoreKey".into(), DataType::Int64),
            ("City".into(), DataType::String),
        ],
        rows: vec![vec![Some("1".into()), Some("Aarhus".into())]],
    };
    for (i, source) in [file, typed].into_iter().enumerate() {
        for (name, no_load) in [("Loaded", false), ("Fed", true)] {
            let home = dir.path().join(format!("{i}{no_load}"));
            std::fs::create_dir(&home).unwrap();
            let session = schema_start(&home, |p| {
                let mut real = p.queries[0].clone();
                real.id = "real".into();
                real.source = source.clone();
                if no_load {
                    // It feeds a table of made-up rows, which is then no longer only that.
                    real.name = name.into();
                    real.table = "fed".into();
                    real.no_load = true;
                    p.queries[0].steps = vec![Step::AppendQueries {
                        queries: vec!["real".into()],
                    }];
                    p.queries.push(real);
                } else {
                    p.queries[0].source = source.clone();
                }
            });
            assert!(!refused(&session).is_empty(), "{i} {name}");
            // Still told of as made up, in part.
            let notes = export_report(&session.project.model, &session.project.queries, true);
            assert_eq!(notes[0].what, "Tables with made-up rows");
        }
    }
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

/// The note about the data is there once, however often a template goes through charted.
#[test]
fn a_template_opened_in_charted_makes_a_template_again() {
    let dir = tempfile::tempdir().unwrap();
    let session = sample(dir.path());
    let file = dir.path().join("Harbor.pbit");
    let allowed = PbitOptions { real_rows: true };
    export(&session, &file, &allowed).unwrap();
    let mut app = App::new(dir.path().join("again"));
    app.handle(Request::ImportPowerBi {
        path: file.display().to_string(),
        dir: Some(dir.path().join("again").display().to_string()),
    })
    .unwrap();
    let opened = app.session().unwrap();
    let page = |s: &Session| {
        let p = &s.project.model.report.pages[0];
        (p.visuals.len(), p.settings.height)
    };
    assert_eq!(page(opened), (page(&session).0 + 1, page(&session).1 + 52));
    let second = dir.path().join("Second.pbit");
    let told = export(opened, &second, &allowed).unwrap();
    assert!(
        !told.iter().any(|t| t.table == "About the data"),
        "{told:?}"
    );
    let schema = schema(&second, dir.path());
    let tables = schema["model"]["tables"].as_array().unwrap();
    let about = |t: &&Value| t["name"].as_str().unwrap().starts_with("About the data");
    assert_eq!(tables.iter().filter(about).count(), 1);
}
