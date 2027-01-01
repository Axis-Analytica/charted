//! What an agent sees without data access: pages, rows and values only while charted made up
//! every row of the project. Each test tries a way for other rows to get in; a way that isn't
//! refused at the very next call is a leak.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use charted_agent::tools::{self, Outcome, Turn};
use charted_compiler::steps::{Query, Source, Step};
use charted_core::api::{App, AppState, Request};
use charted_core::invented::{self, Not};
use charted_model::DataType;
use serde_json::{Value, json};

const SCHEMA: &str = "Customers: CustomerID int PK, Name text, City text
Orders: OrderID int PK, CustomerID int -> Customers.CustomerID, OrderDate date, Status text, Amount decimal";
/// Someone's name in the real rows.
const SECRET: &str = "Agnete Real-Person";

type During = Box<dyn Fn() + Send + Sync>;

/// A request with data access off.
struct Asks {
    data: AtomicBool,
    made_up: AtomicBool,
    /// What happens while the window draws a page.
    during: Mutex<Option<During>>,
    /// Whether the window was asked for a plain picture.
    plain: Mutex<Option<bool>>,
}

impl Asks {
    fn new() -> Self {
        Self {
            data: false.into(),
            made_up: true.into(),
            during: Mutex::new(None),
            plain: Mutex::new(None),
        }
    }
}

impl Turn for Asks {
    fn group(&self) -> &str {
        "g"
    }
    fn label(&self) -> &str {
        "Agent: test"
    }
    fn data(&self) -> bool {
        self.data.load(Ordering::Relaxed)
    }
    fn made_up(&self) -> bool {
        self.made_up.load(Ordering::Relaxed)
    }
    fn confirm(&self, _: &str) -> bool {
        true
    }
    fn changed(&self, _: &AppState) {}
    fn draft(&self) -> Option<Vec<Query>> {
        None
    }
    fn set_draft(&self, _: Option<Vec<Query>>) -> Result<(), String> {
        Ok(())
    }
    fn snapshot(&self, _: &str, plain: bool) -> Result<String, String> {
        *self.plain.lock().unwrap() = Some(plain);
        if let Some(f) = self.during.lock().unwrap().take() {
            f();
        }
        Ok("cGljdHVyZQ==".into())
    }
}

struct Fixture {
    tmp: tempfile::TempDir,
    app: &'static Mutex<App>,
    turn: Asks,
}

impl Fixture {
    /// A new project that an agent started from a schema.
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = App::new(tmp.path().join("state"));
        app.handle(Request::NewProject {
            name: "P".into(),
            dir: Some(tmp.path().display().to_string()),
        })
        .unwrap();
        // Shared with what happens while a page is drawn.
        let app: &'static Mutex<App> = Box::leak(Box::new(Mutex::new(app)));
        let turn = Asks::new();
        let f = Self { tmp, app, turn };
        assert!(f.sample("Customers").text.contains("has no tables yet"));
        f.ok(
            "start_from_schema",
            json!({ "action": "create", "text": SCHEMA }),
        );
        f
    }

    fn call(&self, tool: &str, args: Value) -> Outcome {
        tools::call(self.app, &self.turn, tool, &args)
    }

    fn ok(&self, tool: &str, args: Value) -> Outcome {
        let o = self.call(tool, args);
        assert!(!o.is_error, "{tool}: {}", o.text);
        o
    }

    fn sample(&self, table: &str) -> Outcome {
        self.call("sample_rows", json!({ "table": table }))
    }

    /// The agent sees the project's rows, values and pages.
    fn sees(&self, why: &str) {
        for (tool, args) in self.looks() {
            let o = self.call(tool, args);
            assert!(!o.is_error, "{why}: {tool}: {}", o.text);
            assert!(o.text.starts_with("(Made-up rows"), "{tool}: {}", o.text);
        }
        assert!(self.state().project.unwrap().all_made_up, "{why}");
    }

    /// It doesn't, is told why, and no answer holds anything of the real rows.
    fn blind(&self, why: &str, names: &str) {
        for (tool, args) in self.looks() {
            let o = self.call(tool, args);
            assert!(o.is_error && o.image.is_none(), "{why}: {tool}: {}", o.text);
            assert!(!o.text.contains(SECRET), "{why}: {tool}: {}", o.text);
            assert!(o.text.contains(names), "{why}: {tool}: {}", o.text);
        }
        assert!(!self.state().project.unwrap().all_made_up, "{why}");
    }

    fn looks(&self) -> [(&'static str, Value); 3] {
        let page = self.state().project.unwrap().model.report.pages[0]
            .id
            .clone();
        [
            ("sample_rows", json!({ "table": "Customers" })),
            ("distinct_values", json!({ "field": "'Customers'[Name]" })),
            ("screenshot_page", json!({ "page": page })),
        ]
    }

    fn state(&self) -> AppState {
        self.app.lock().unwrap().handle(Request::State).unwrap()
    }

    fn queries(&self) -> Vec<Query> {
        (self.state().project.unwrap().queries.into_iter())
            .map(|q| q.definition)
            .collect()
    }

    fn apply(&self, queries: Vec<Query>) {
        self.app
            .lock()
            .unwrap()
            .handle(Request::ApplyQueries {
                queries,
                base: None,
            })
            .unwrap();
    }

    fn dir(&self) -> PathBuf {
        self.tmp.path().join("P")
    }

    /// A real customer list, with the columns the made-up one has.
    fn csv(&self) -> Source {
        real_csv(self.tmp.path())
    }
}

fn real_csv(dir: &Path) -> Source {
    let path = dir.join("customers.csv");
    std::fs::write(
        &path,
        format!("CustomerID,Name,City\n1,{SECRET},Aarhus\n2,{SECRET} Jr,Ribe\n"),
    )
    .unwrap();
    Source::Csv {
        path: path.display().to_string(),
        delimiter: None,
        header: true,
        encoding: None,
        decimal: None,
    }
}

fn query(id: &str, source: Source) -> Query {
    Query {
        id: id.into(),
        name: id.into(),
        table: id.to_lowercase(),
        source,
        steps: vec![],
        step_names: Default::default(),
        no_load: false,
        power_bi: None,
    }
}

#[test]
fn an_agent_sees_a_project_that_charted_made_up_and_what_is_worked_out_from_it() {
    let f = Fixture::new();
    f.sees("just made");
    // Without the user's own pictures.
    assert_eq!(*f.turn.plain.lock().unwrap(), Some(true));
    // What the agent builds on it is no other data.
    f.ok("table", json!({ "action": "add_calculated", "name": "Dates", "expression": "ADDCOLUMNS ( CALENDAR ( MIN ( Orders[OrderDate] ), MAX ( Orders[OrderDate] ) ), \"Year\", YEAR ( [Date] ) )" }));
    f.ok("column", json!({ "action": "add_calculated", "table": "Orders", "name": "Late", "expression": "Orders[Status] IN { \"Open\", \"On hold\" }" }));
    f.ok("measure", json!({ "action": "add", "table": "Orders", "name": "Sales", "expression": "SUM ( Orders[Amount] )", "format": "#,0" }));
    f.sees("with a calculated table, column and measure");
    let o = f.ok(
        "query_fields",
        json!({ "group_by": ["'Customers'[City]"], "values": ["[Sales]"] }),
    );
    assert!(o.text.starts_with("(Made-up rows"), "{}", o.text);
    f.app.lock().unwrap().handle(Request::Refresh).unwrap();
    f.sees("refreshed from its own files");
    f.app.lock().unwrap().handle(Request::Save).unwrap();
    let path = f.dir().display().to_string();
    f.app
        .lock()
        .unwrap()
        .handle(Request::OpenProject { path })
        .unwrap();
    f.sees("saved and opened again");
}

#[test]
fn turned_off_it_sees_none_of_it() {
    let f = Fixture::new();
    f.turn.made_up.store(false, Ordering::Relaxed);
    for (tool, args) in f.looks() {
        let o = f.call(tool, args);
        assert!(o.is_error && o.text.contains("they did"), "{}", o.text);
        assert!(!tools::offered(&f.turn, tool));
    }
    // Values alone aren't listed either.
    let o = f.call("query_fields", json!({ "group_by": ["'Customers'[Name]"] }));
    assert!(o.is_error, "{}", o.text);
}

#[test]
fn a_real_source_ends_it() {
    for (why, real) in [("in place of a table", 0), ("beside the tables", 1)] {
        let f = Fixture::new();
        let mut queries = f.queries();
        if real == 0 {
            queries[0].source = f.csv();
        } else {
            queries.push(query("Leads", f.csv()));
        }
        f.apply(queries.clone());
        f.blind(why, if real == 0 { "Customers" } else { "Leads" });
        // A query that isn't loaded is one click from being.
        if real == 1 {
            queries[2].no_load = true;
            f.apply(queries);
            f.blind("not loaded", "Leads");
        }
    }
}

#[test]
fn typed_generated_referenced_and_merged_rows_end_it() {
    let f = Fixture::new();
    let made = f.queries();
    let typed = Source::Table {
        columns: vec![("Name".into(), DataType::String)],
        rows: vec![vec![Some(SECRET.into())]],
    };
    let calendar = Source::Calendar {
        start: "2024-01-01".into(),
        end: "2024-12-31".into(),
        fiscal_start: 1,
    };
    let reference = Source::Reference {
        query: made[0].id.clone(),
    };
    for (why, source) in [
        ("typed in", typed.clone()),
        ("a date table", calendar),
        ("a reference", reference),
    ] {
        let mut queries = made.clone();
        queries.push(query("Extra", source));
        f.apply(queries);
        f.blind(why, "Extra");
        f.apply(made.clone());
        f.sees("and it is made up again without it");
    }
    // Real rows appended to made-up ones, from a query that isn't loaded.
    let mut queries = made.clone();
    let mut more = query("More", f.csv());
    more.no_load = true;
    queries[0].steps.push(Step::AppendQueries {
        queries: vec![more.id.clone()],
    });
    queries.push(more);
    f.apply(queries);
    f.blind("appended", "Customers");
}

#[test]
fn a_step_that_puts_values_in_ends_it() {
    let f = Fixture::new();
    let mut queries = f.queries();
    let step = Step::ReplaceValues {
        columns: vec!["City".into()],
        find: "Oslo".into(),
        replace: SECRET.into(),
        whole: true,
    };
    queries[0].steps.push(step);
    f.apply(queries);
    f.blind("a step", "Customers");
}

#[test]
fn real_rows_in_the_folder_for_made_up_ones_end_it() {
    let f = Fixture::new();
    let made = f.queries();
    let Source::Parquet { path } = &made[0].source else {
        panic!()
    };
    // The mark stays: the path is as it was. The rows give it away.
    let file = f.dir().join(path);
    let db = charted_engine::Database::open(None, &Default::default()).unwrap();
    db.execute(&format!("COPY (SELECT i::BIGINT AS \"CustomerID\", '{SECRET}' AS \"Name\", 'Ribe' AS \"City\" FROM range(240) t(i)) TO '{}' (FORMAT parquet)", file.display())).unwrap();
    f.sees("the file was replaced, but what is loaded was not");
    f.app.lock().unwrap().handle(Request::Refresh).unwrap();
    let p = f.state().project.unwrap();
    assert_eq!(p.made_up.len(), 2, "the project still says made up");
    f.blind("loaded from there", "Customers");
}

#[test]
fn one_changed_value_anywhere_in_the_data_ends_it() {
    let f = Fixture::new();
    f.sees("made");
    f.app.lock().unwrap().session().unwrap().database().execute(&format!("UPDATE customers SET \"Name\" = '{SECRET}' WHERE \"CustomerID\" = (SELECT max(\"CustomerID\") FROM customers)")).unwrap();
    // What the window shows is kept until something loads; what the agent gets isn't.
    let o = f.sample("Customers");
    assert!(o.is_error && !o.text.contains(SECRET), "{}", o.text);
    f.app.lock().unwrap().handle(Request::Save).unwrap();
    let path = f.dir().display().to_string();
    let mut app = f.app.lock().unwrap();
    app.handle(Request::OpenProject { path }).unwrap();
    drop(app);
    f.blind("a planted cache", "Customers");
}

#[test]
fn a_project_from_elsewhere_is_not_known_to_be_made_up() {
    let f = Fixture::new();
    f.app.lock().unwrap().handle(Request::Save).unwrap();
    f.app.lock().unwrap().handle(Request::CloseProject).unwrap();
    // Another person's charted, which never made these rows.
    let mut app = App::new(f.tmp.path().join("someone-else"));
    app.handle(Request::OpenProject {
        path: f.dir().display().to_string(),
    })
    .unwrap();
    assert!(matches!(app.all_made_up(), Err(Not::Real(t)) if t.len() == 2));
    // Nor is the sample, whose rows charted made as well but didn't keep.
    app.handle(Request::OpenSample {
        dir: Some(f.tmp.path().join("sample").display().to_string()),
    })
    .unwrap();
    assert!(matches!(app.all_made_up(), Err(Not::Real(_))));
    app.handle(Request::CloseProject).unwrap();
    assert_eq!(app.all_made_up(), Err(Not::Empty));
}

#[test]
fn rows_typed_into_a_formula_end_it() {
    for dax in [
        format!("DATATABLE ( \"Name\", STRING, {{ {{ \"{SECRET}\" }} }} )"),
        format!("{{ \"{SECRET}\" }}"),
        format!("UNION ( ROW ( \"Name\", \"{SECRET}\" ), ROW ( \"Name\", \"B\" ) )"),
    ] {
        let f = Fixture::new();
        let o = f.call(
            "table",
            json!({ "action": "add_calculated", "name": "Typed", "expression": dax }),
        );
        // charted may not read a formula at all; then there is no such table.
        if o.is_error {
            assert!(dax.starts_with("UNION"), "{dax}: {}", o.text);
        } else {
            f.blind(&dax, "Typed");
        }
    }
}

#[test]
fn a_table_worked_out_from_real_rows_ends_with_them() {
    let f = Fixture::new();
    let made = f.queries();
    let mut queries = made.clone();
    queries.push(query("Leads", f.csv()));
    f.apply(queries);
    f.ok("table", json!({ "action": "add_calculated", "name": "Names", "expression": "DISTINCT ( Leads[Name] )" }));
    f.blind("a calculated table over real rows", "Leads");
    // The real table goes, and the calculated one mustn't keep its rows and pass.
    f.apply(made);
    let o = f.sample("Names");
    assert!(!o.text.contains(SECRET), "{}", o.text);
    f.blind("its formula no longer works", "Names");
}

#[test]
fn real_rows_that_come_while_a_page_is_drawn_stop_the_picture() {
    let f = Fixture::new();
    let (app, dir) = (f.app, f.tmp.path().to_path_buf());
    let made = f.queries();
    let swap = move |queries: Vec<Query>| {
        app.lock()
            .unwrap()
            .handle(Request::ApplyQueries {
                queries,
                base: None,
            })
            .unwrap();
    };
    let mut real = made.clone();
    real[0].source = real_csv(&dir);
    let shot = |during: During| {
        *f.turn.during.lock().unwrap() = Some(during);
        let page = f.state().project.unwrap().model.report.pages[0].id.clone();
        f.call("screenshot_page", json!({ "page": page }))
    };
    // In and out again before the picture is back: it can still show them.
    let (r, m) = (real.clone(), made.clone());
    let o = shot(Box::new(move || {
        swap(r.clone());
        swap(m.clone());
    }));
    assert!(o.is_error && o.image.is_none(), "{}", o.text);
    f.sees("the next call is fine again");
    // And to stay.
    let o = shot(Box::new(move || swap(real.clone())));
    assert!(o.is_error && o.image.is_none(), "{}", o.text);
    f.blind("mid-request", "Customers");
}

#[test]
fn turning_it_off_while_a_page_is_drawn_stops_the_picture() {
    let f = Fixture::new();
    let turn: &'static Asks = Box::leak(Box::new(Asks::new()));
    let page = json!({ "page": f.state().project.unwrap().model.report.pages[0].id });
    *turn.during.lock().unwrap() = Some(Box::new(|| turn.made_up.store(false, Ordering::Relaxed)));
    let o = tools::call(f.app, turn, "screenshot_page", &page);
    assert!(o.is_error && o.image.is_none(), "{}", o.text);
    // The same for data access itself.
    turn.data.store(true, Ordering::Relaxed);
    *turn.during.lock().unwrap() = Some(Box::new(|| turn.data.store(false, Ordering::Relaxed)));
    let o = tools::call(f.app, turn, "screenshot_page", &page);
    assert!(o.is_error && o.image.is_none(), "{}", o.text);
}

#[test]
fn another_project_opened_while_a_page_is_drawn_stops_the_picture() {
    let f = Fixture::new();
    let (app, dir) = (f.app, f.tmp.path().join("sample").display().to_string());
    *f.turn.during.lock().unwrap() = Some(Box::new(move || {
        app.lock()
            .unwrap()
            .handle(Request::OpenSample {
                dir: Some(dir.clone()),
            })
            .unwrap();
    }));
    let page = json!({ "page": f.state().project.unwrap().model.report.pages[0].id });
    let o = f.call("screenshot_page", page);
    assert!(o.is_error && o.image.is_none(), "{}", o.text);
}

#[test]
fn a_picture_on_the_page_is_not_sent_as_text() {
    let f = Fixture::new();
    f.ok("add_visual", json!({ "page": "Page 1", "type": "textbox", "format": { "text": { "content": "Hello" } } }));
    let state = f.state().project.unwrap();
    let page = &state.model.report.pages[0];
    let mut visual = page.visuals[0].clone();
    visual.id = "pic".into();
    visual.visual_type = "image".into();
    visual.objects = serde_json::from_value(
        json!({ "image": { "src": format!("data:image/png;base64,{}", "QUJD".repeat(100)) } }),
    )
    .unwrap();
    f.app
        .lock()
        .unwrap()
        .handle(Request::Commit {
            label: "Picture".into(),
            changes: vec![charted_model::Change::AddVisual {
                page: page.id.clone(),
                visual,
                index: None,
            }],
        })
        .unwrap();
    let text = f.ok("describe_report", json!({ "page": "Page 1" })).text;
    assert!(
        text.contains("a picture") && !text.contains("QUJD"),
        "{text}"
    );
}

#[test]
fn looking_is_quick_with_the_most_rows_charted_makes() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = App::new(tmp.path().join("state"));
    app.handle(Request::NewProject {
        name: "Big".into(),
        dir: Some(tmp.path().display().to_string()),
    })
    .unwrap();
    let text: String = (0..30)
        .map(|i| {
            format!(
                "T{i}: Id int PK, A text, B text, C text, D date, E decimal, F decimal, G text\n"
            )
        })
        .collect();
    app.add_schema(&charted_core::madeup::read(&text).schema)
        .unwrap();
    let start = std::time::Instant::now();
    assert_eq!(app.all_made_up(), Ok(()));
    let took = start.elapsed();
    println!("checked in {took:?}");
    assert!(took.as_secs() < 5, "{took:?}");
    let dir = tmp.path().join("state/made-up.json");
    std::fs::write(dir, "not json").unwrap();
    assert!(app.all_made_up().is_err());
    invented::remember(&tmp.path().join("state"), &["x".into()]);
    assert!(app.all_made_up().is_err());
}

/// Real rows come and go as fast as they can while an agent asks for rows all the time: no
/// answer may have one of them, whichever way the two fall.
#[test]
fn no_answer_has_a_real_row_however_the_timing_falls() {
    let f = Fixture::new();
    let made = f.queries();
    let mut real = made.clone();
    real[0].source = f.csv();
    let app = f.app;
    let done = AtomicBool::new(false);
    let (mut seen, mut refused) = (0, 0);
    std::thread::scope(|s| {
        s.spawn(|| {
            for _ in 0..25 {
                for queries in [real.clone(), made.clone()] {
                    app.lock()
                        .unwrap()
                        .handle(Request::ApplyQueries {
                            queries,
                            base: None,
                        })
                        .unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            }
            done.store(true, Ordering::SeqCst);
        });
        while !done.load(Ordering::SeqCst) {
            for (tool, args) in [
                ("sample_rows", json!({ "table": "Customers" })),
                ("distinct_values", json!({ "field": "'Customers'[Name]" })),
                ("query_fields", json!({ "group_by": ["'Customers'[Name]"] })),
            ] {
                let o = f.call(tool, args);
                assert!(!o.text.contains(SECRET), "{tool}: {}", o.text);
                if o.is_error {
                    refused += 1;
                } else {
                    seen += 1;
                }
            }
        }
    });
    println!("{seen} answers, {refused} refused");
    assert!(seen > 0 && refused > 0, "{seen} answers, {refused} refused");
}

/// The same with saves, exports and imports under way, which work without the app's lock, and
/// with a project of real rows that an import opens in the middle of it.
#[test]
fn no_answer_has_a_real_row_while_the_disk_works() {
    use charted_core::api::handle;
    let f = Fixture::new();
    let made = f.queries();
    let mut real = made.clone();
    real[0].source = f.csv();
    let app = f.app;
    let ask = |r| handle(app, r).unwrap_or_else(|e| panic!("{}", e.message));
    let at = |name: &str| f.tmp.path().join(name).display().to_string();
    let export = |name: &str| Request::ExportPbip {
        dir: at(name),
        options: None,
    };
    let home = f.state().project.unwrap().path;
    // A Power BI project whose rows are real, to import.
    ask(Request::ApplyQueries {
        base: None,
        queries: real.clone(),
    });
    ask(export("real"));
    ask(Request::ApplyQueries {
        base: None,
        queries: made.clone(),
    });
    let done = AtomicBool::new(false);
    let (mut seen, mut refused) = (0, 0);
    std::thread::scope(|s| {
        s.spawn(|| {
            for i in 0..6 {
                std::thread::scope(|s| {
                    s.spawn(|| ask(Request::Save));
                    s.spawn(|| ask(export("made")));
                    for queries in [real.clone(), made.clone()] {
                        ask(Request::ApplyQueries {
                            queries,
                            base: None,
                        });
                        std::thread::sleep(std::time::Duration::from_millis(15));
                    }
                });
                ask(Request::ImportPowerBi {
                    path: at("real/P.pbip"),
                    dir: Some(at(&format!("in{i}"))),
                });
                std::thread::sleep(std::time::Duration::from_millis(15));
                ask(Request::OpenProject { path: home.clone() });
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            done.store(true, Ordering::SeqCst);
        });
        while !done.load(Ordering::SeqCst) {
            for (tool, args) in [
                ("sample_rows", json!({ "table": "Customers" })),
                ("distinct_values", json!({ "field": "'Customers'[Name]" })),
                ("query_fields", json!({ "group_by": ["'Customers'[Name]"] })),
            ] {
                let o = f.call(tool, args);
                assert!(!o.text.contains(SECRET), "{tool}: {}", o.text);
                match o.is_error {
                    true => refused += 1,
                    false => seen += 1,
                }
            }
        }
    });
    println!("{seen} answers, {refused} refused");
    assert!(seen > 0 && refused > 0, "{seen} answers, {refused} refused");
}
