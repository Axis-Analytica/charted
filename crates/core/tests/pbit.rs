//! A `.pbit` template: which rows it holds, where the real ones are read from, and
//! that charted opens it with its rows. Power BI Desktop does too (seen on 2026-12-27).
use charted_compiler::steps::{Source, Step};
use charted_core::interop::export_report;
use charted_core::pbit::{
    AskKind, MAX_ROWS, PbitOptions, TemplateCheck, TemplateRows, Work, check, export,
};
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

fn look(session: &Session) -> TemplateCheck {
    check(&Work::of(session).unwrap(), &|| false).unwrap()
}

fn with(rows: TemplateRows) -> PbitOptions {
    PbitOptions { rows, theme: None }
}

/// What a person who ticks the box has agreed to.
fn agreed(session: &Session) -> PbitOptions {
    let real = look(session).tables.into_iter().filter(|t| !t.made_up);
    with(TemplateRows::Real {
        agreed: real.map(|t| t.id).collect(),
    })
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
    let told = export(&session, &file, &agreed(&session)).unwrap();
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
    let mut session = Session::open(&folder).unwrap();
    session.refresh().unwrap();
    session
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
    export(&sample, &out, &agreed(&sample)).unwrap();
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
    export(&session, &file, &agreed(&session)).unwrap();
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
    let told = export(opened, &second, &agreed(opened)).unwrap();
    assert!(
        !told.iter().any(|t| t.table == "About the data"),
        "{told:?}"
    );
    let schema = schema(&second, dir.path());
    let tables = schema["model"]["tables"].as_array().unwrap();
    let about = |t: &&Value| t["name"].as_str().unwrap().starts_with("About the data");
    assert_eq!(tables.iter().filter(about).count(), 1);
}

/// Visuals with fields, and those of them that show something.
fn drawn(app: &App) -> (Vec<String>, usize) {
    let session = app.session().unwrap();
    let (mut empty, mut all) = (Vec::new(), 0);
    for p in &session.project.model.report.pages {
        for v in p.visuals.iter().filter(|v| !v.roles.is_empty()) {
            all += 1;
            let sql = charted_core::visualq::report_visual_sql(
                &session.project.model,
                session.schema(),
                &v.id,
                &Default::default(),
            );
            let rows = sql.map(|sql| {
                let ten = std::time::Duration::from_secs(10);
                let rows = session.database().json_rows_within(&sql, ten, &|| false);
                rows.map(Option::unwrap_or_default)
            });
            let filled = matches!(&rows, Ok(Ok(rows)) if rows.iter().any(|r| {
                let r: Value = serde_json::from_str(r).unwrap();
                r.as_object().unwrap().values().any(|v| !v.is_null() && v != "")
            }));
            if !filled {
                let why = rows.err().map(|e| e.to_string()).unwrap_or_default();
                empty.push(format!("{}: {} {why}", p.settings.name, v.visual_type));
            }
        }
    }
    (empty, all)
}

fn reopened(file: &Path, dir: &Path) -> App {
    std::fs::create_dir_all(dir).unwrap();
    let mut app = App::new(dir.join("state"));
    app.handle(Request::ImportPowerBi {
        path: file.display().to_string(),
        dir: Some(dir.display().to_string()),
    })
    .unwrap();
    app
}

/// `CHARTED_TEMPLATE_FILES=<folder>` says how other people's reports do with made-up rows.
#[test]
fn made_up_rows_draw_the_reports_in_a_folder() {
    let Some(folder) = std::env::var_os("CHARTED_TEMPLATE_FILES") else {
        return;
    };
    for f in std::fs::read_dir(folder).unwrap().flatten() {
        let dir = tempfile::tempdir().unwrap();
        let app = reopened(&f.path(), &dir.path().join("in"));
        let (before, all) = drawn(&app);
        let file = dir.path().join("T.pbit");
        let session = app.session().unwrap();
        println!("{:?}", look(session).values);
        let start = std::time::Instant::now();
        let told = export(session, &file, &with(TemplateRows::MadeUp));
        let took = start.elapsed();
        match told {
            Ok(_) => {
                let (after, _) = drawn(&reopened(&file, &dir.path().join("out")));
                println!(
                    "{:?}: {all} visuals, {} empty before, {} with made-up rows ({took:.1?})\n  before {before:?}\n  after {after:?}",
                    f.file_name(),
                    before.len(),
                    after.len()
                );
            }
            Err(e) => println!("{:?}: {e}", f.file_name()),
        }
    }
}

/// Every row a template holds, by table, and all of its parts as text.
fn inside(file: &Path, dir: &Path) -> (std::collections::BTreeMap<String, Vec<String>>, String) {
    let schema = schema(file, dir);
    let mut rows = std::collections::BTreeMap::new();
    for t in schema["model"]["tables"].as_array().unwrap() {
        let lines = &t["partitions"][0]["source"]["expression"];
        let Some(lines) = lines.as_array() else {
            continue;
        };
        let m: Vec<&str> = lines.iter().map(|l| l.as_str().unwrap()).collect();
        let m = m.join("\n");
        let Some((_, text)) = m.split_once("SampleRows = ") else {
            continue;
        };
        let text = text.split("Binary.FromText(\"").nth(1).unwrap();
        let text = text.split('"').next().unwrap();
        let held = charted_compiler::steps::table_rows_from_m(text).unwrap();
        let held = held.into_iter().flatten().flatten().collect();
        rows.insert(t["name"].as_str().unwrap().to_string(), held);
    }
    let mut zip = zip::ZipArchive::new(std::fs::File::open(file).unwrap()).unwrap();
    let mut text = String::new();
    for i in 0..zip.len() {
        let mut part = Vec::new();
        std::io::copy(&mut zip.by_index(i).unwrap(), &mut part).unwrap();
        text.push_str(&String::from_utf8_lossy(&part).replace('\0', ""));
    }
    (rows, text)
}

/// Texts of the project's own that no template may hold unless it was agreed to.
fn secrets(session: &Session) -> Vec<String> {
    // The sample's own names come from the list that made-up ones do.
    (session.database())
        .execute("UPDATE \"customer\" SET \"Customer\" = 'Secret ' || \"CustomerKey\"")
        .unwrap();
    let sql = "SELECT DISTINCT \"Customer\" AS n FROM \"customer\"";
    let rows = session.database().json_rows(sql, None);
    (rows.unwrap().iter())
        .map(|r| {
            serde_json::from_str::<Value>(r).unwrap()["n"]
                .as_str()
                .unwrap()
                .into()
        })
        .collect()
}

#[test]
fn made_up_rows_take_the_place_of_real_ones() {
    let dir = tempfile::tempdir().unwrap();
    let session = sample(dir.path());
    let names = secrets(&session);
    assert!(names.len() > 100);
    let file = dir.path().join("MadeUp.pbit");
    let told = export(&session, &file, &with(TemplateRows::MadeUp)).unwrap();
    assert!(
        told.iter().all(|t| t.made_up && t.source && t.kept > 0),
        "{told:?}"
    );
    let kept: u64 = told.iter().map(|t| t.kept).sum();
    assert!(kept <= MAX_ROWS * 5 / 4, "{told:?}");
    let (rows, text) = inside(&file, dir.path());
    assert_eq!(rows.len(), told.len());
    let held: std::collections::HashSet<&String> = rows.values().flatten().collect();
    for n in &names {
        assert!(!held.contains(n) && !text.contains(n.as_str()), "{n}");
    }
    assert!(text.contains("SAMPLE DATA: these figures are made up"));
    assert!(!text.contains("rows of real data"));
    // The pages draw on them, and every row finds its match.
    let app = reopened(&file, &dir.path().join("again"));
    let (empty, all) = drawn(&app);
    assert!(all > 5 && empty.is_empty(), "{empty:?} of {all}");
    // The same project gives the same rows.
    let again = dir.path().join("Again.pbit");
    export(&session, &again, &with(TemplateRows::MadeUp)).unwrap();
    assert_eq!(inside(&again, dir.path()).0, rows);

    let bare = dir.path().join("Bare.pbit");
    let told = export(&session, &bare, &with(TemplateRows::Empty)).unwrap();
    assert!(told.iter().all(|t| !t.made_up && t.kept == 0), "{told:?}");
    let (rows, text) = inside(&bare, dir.path());
    assert!(rows.values().all(Vec::is_empty));
    assert!(names.iter().all(|n| !text.contains(n.as_str())));
    assert!(text.contains("NO DATA: this file came without rows"));
    // Without a sample, the real source is what is offered.
    assert!(text.contains("DefaultValue=\\\"Real source\\\""), "{text}");
    reopened(&bare, &dir.path().join("bare"));
}

/// Real rows that were typed in, or are written into M, are in the query's own text and
/// not only in the table.
#[test]
fn rows_inside_queries_stay_out_too() {
    let dir = tempfile::tempdir().unwrap();
    let rows = vec![vec![Some("1".into()), Some("Secret City".into())]];
    let columns = vec![
        ("StoreKey".into(), DataType::Int64),
        ("City".into(), DataType::String),
    ];
    let m = "#table(type table [StoreKey = Int64.Type, City = text], {{1, \"Secret City\"}})";
    let typed = Source::Table {
        columns: columns.clone(),
        rows,
    };
    let written = Source::PowerQuery {
        m: m.into(),
        snapshot: None,
        columns,
        partitions: vec![],
    };
    for (i, source) in [typed, written].into_iter().enumerate() {
        for steps in [vec![], vec![Step::KeepTopRows { count: 5 }]] {
            for fed in [false, true] {
                if i == 1 && !steps.is_empty() {
                    continue;
                }
                let home = dir.path().join(format!("{i}{fed}{}", steps.len()));
                std::fs::create_dir(&home).unwrap();
                let session = schema_start(&home, |p| {
                    let mut real = p.queries[0].clone();
                    real.source = source.clone();
                    real.steps = steps.clone();
                    if fed {
                        real.id = "real".into();
                        real.name = "Typed".into();
                        real.table = "fed".into();
                        real.no_load = true;
                        p.queries[0].steps = vec![Step::AppendQueries {
                            queries: vec!["real".into()],
                        }];
                        p.queries.push(real);
                    } else {
                        p.queries[0] = real;
                    }
                });
                let check = look(&session);
                assert_eq!(check.only_here.len(), 1, "{i} {fed} {check:?}");
                for rows in [TemplateRows::MadeUp, TemplateRows::Empty] {
                    let file = home.join("T.pbit");
                    let told = export(&session, &file, &with(rows.clone())).unwrap();
                    let (held, text) = inside(&file, &home);
                    assert!(!text.contains("Secret City"), "{i} {fed} {rows:?}");
                    assert!(!held.values().flatten().any(|v| v == "Secret City"));
                    // Made-up rows never pass for the real source.
                    assert!(
                        !fed && text.contains("#table(type table [") || fed,
                        "{text}"
                    );
                    assert!(told.iter().any(|t| t.kept > 0));
                    std::fs::remove_file(&file).unwrap();
                }
                // Asked for, they are there.
                let file = home.join("Real.pbit");
                export(&session, &file, &agreed(&session)).unwrap();
                let (held, text) = inside(&file, &home);
                let found = held.values().flatten().any(|v| v == "Secret City");
                assert!(found || text.contains("Secret City") || i == 1, "{i} {fed}");
            }
        }
    }
}

/// A yes is to the tables that were shown, not to whatever has real rows by then.
#[test]
fn a_yes_is_for_the_tables_that_were_shown() {
    let dir = tempfile::tempdir().unwrap();
    let session = sample(dir.path());
    let out = dir.path().join("No.pbit");
    let ids: Vec<Id> = look(&session).tables.into_iter().map(|t| t.id).collect();
    for left_out in [0, ids.len() - 1] {
        let mut some = ids.clone();
        let id = some.remove(left_out);
        let name = &session.project.model.table(&id).unwrap().name;
        let options = with(TemplateRows::Real { agreed: some });
        match export(&session, &out, &options) {
            Err(CoreError::RealRows(what)) => {
                assert_eq!(what.len(), 1);
                assert!(what[0].starts_with(name.as_str()), "{what:?}");
            }
            other => panic!("{other:?}"),
        }
        assert!(!out.exists());
    }
    // Nothing said, which is what a request without the choice comes to.
    let nothing: PbitOptions = serde_json::from_str("{}").unwrap();
    assert!(matches!(
        export(&session, &out, &nothing),
        Err(CoreError::RealRows(_))
    ));
    assert!(!out.exists());
}

/// Rows loaded after the export was asked for aren't in it.
#[test]
fn a_template_is_of_the_moment_it_was_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    let session = schema_start(dir.path(), |_| {});
    let work = Work::of(&session).unwrap();
    let table = &session.project.model.tables[0];
    let source = &table.source;
    let text = table
        .columns
        .iter()
        .find(|c| c.data_type == DataType::String)
        .unwrap();
    session
        .database()
        .execute(&format!(
            "CREATE OR REPLACE TABLE \"{source}\" AS SELECT * REPLACE ('Secret' AS \"{}\") FROM \"{source}\"",
            text.name
        ))
        .unwrap();
    let file = dir.path().join("Then.pbit");
    charted_core::pbit::run(&work, &file, &PbitOptions::default(), &|| false).unwrap();
    let (rows, _) = inside(&file, dir.path());
    assert!(!rows.values().flatten().any(|v| v == "Secret"));
    // The queries still say that the rows are made up, as when a refresh from a real source
    // wasn't saved. The table is asked, not only its query.
    let now = dir.path().join("Now.pbit");
    match export(&session, &now, &PbitOptions::default()) {
        Err(CoreError::RealRows(what)) => assert!(what[0].starts_with(&table.name), "{what:?}"),
        other => panic!("{other:?}"),
    }
    assert!(!now.exists());
    export(&session, &now, &with(TemplateRows::MadeUp)).unwrap();
    let held = inside(&now, dir.path()).0;
    assert!(!held.values().flatten().any(|v| v == "Secret"));
}

#[test]
fn a_template_that_is_cancelled_or_cant_be_written_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let session = sample(dir.path());
    let to = dir.path().join("to");
    std::fs::create_dir(&to).unwrap();
    let file = to.join("T.pbit");
    let options = with(TemplateRows::MadeUp);
    let work = Work::of(&session).unwrap();
    let asked = std::sync::atomic::AtomicUsize::new(0);
    // At each of the places it asks.
    for n in 0..12 {
        asked.store(0, std::sync::atomic::Ordering::SeqCst);
        let stop = || asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= n;
        let done = charted_core::pbit::run(&work, &file, &options, &stop);
        assert!(done.is_err(), "{n}");
        assert_eq!(std::fs::read_dir(&to).unwrap().count(), 0, "{n}");
    }
    // A folder has the name: the message says what to do.
    std::fs::create_dir(&file).unwrap();
    std::fs::write(file.join("x"), "x").unwrap();
    let e = export(&session, &file, &options).unwrap_err();
    assert!(e.to_string().contains("Choose another folder"), "{e}");
    assert_eq!(std::fs::read_dir(&to).unwrap().count(), 1);
}

#[test]
fn a_check_says_what_power_bi_asks_and_what_else_is_inside() {
    let dir = tempfile::tempdir().unwrap();
    let asked = |c: &TemplateCheck| {
        let one = |a: &charted_core::pbit::TemplateAsk| (a.what, a.value.clone());
        c.asks.iter().map(one).collect::<Vec<_>>()
    };
    let session = sample(dir.path());
    let c = look(&session);
    assert_eq!(c.no_made_up, None);
    let folder = (AskKind::Folder, Some("C:\\Data\\".into()));
    assert_eq!(
        asked(&c),
        [(AskKind::Data, Some("Real source".into())), folder]
    );
    assert!(c.places.is_empty() && c.only_here.is_empty(), "{c:?}");
    assert!(c.tables.iter().all(|t| !t.made_up && t.kept > 0));
    drop(session);

    let home = dir.path().join("schema");
    std::fs::create_dir(&home).unwrap();
    let session = schema_start(&home, |p| {
        let far = "/Users/someone/Documents/stores.csv";
        p.queries.push(charted_compiler::steps::Query {
            id: "far".into(),
            name: "Far".into(),
            table: "far".into(),
            no_load: true,
            source: serde_json::from_value(serde_json::json!({ "kind": "csv", "path": far }))
                .unwrap(),
            ..p.queries[0].clone()
        });
        let store = p
            .model
            .tables
            .iter()
            .find(|t| t.columns.iter().any(|c| c.name == "City"));
        let store = store.unwrap();
        let city = store.columns.iter().find(|c| c.name == "City").unwrap();
        p.model.report.filters.push(ReportFilter {
            id: "f".into(),
            field: Projection {
                field: FieldRef::Column {
                    table: store.id.clone(),
                    column: city.id.clone(),
                },
                aggregation: None,
                display_name: None,
            },
            filter: FilterKind::Basic {
                values: vec![Some("Aarhus".into())],
                exclude: false,
            },
        });
    });
    let c = look(&session);
    assert_eq!(
        asked(&c),
        [
            (AskKind::Data, Some("Sample data".into())),
            (AskKind::Server, None),
            (AskKind::Database, Some("warehouse".into())),
        ]
    );
    assert_eq!(c.places, ["/Users/someone/Documents/stores.csv"]);
    assert!(c.values[0].field.ends_with("[City]"), "{:?}", c.values);
    assert_eq!(c.values[0].values, ["Aarhus"]);
}
