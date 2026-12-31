//! Changes begun in Transform data are applied to a project that has gone on since: what it
//! got meanwhile stays, in the model, in the data and on disk.

use charted_compiler::steps::*;
use charted_core::api::AppState;
use charted_core::{App, Request};
use charted_model::Model;

struct Fx {
    app: App,
    dir: tempfile::TempDir,
}

impl Fx {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::new(dir.path().join("state"));
        app.handle(Request::OpenSample {
            dir: Some(dir.path().join("p").display().to_string()),
        })
        .unwrap();
        Self { app, dir }
    }
    /// By name, as a project lists them when it opens.
    fn queries(&self) -> Vec<Query> {
        let mut all = self.app.session().unwrap().project.queries.clone();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    }
    fn model(&self) -> Model {
        self.app.session().unwrap().project.model.clone()
    }
    fn apply(&mut self, base: &[Query], draft: &[Query]) -> Result<AppState, String> {
        self.app
            .handle(Request::ApplyQueries {
                queries: draft.to_vec(),
                base: Some(base.to_vec()),
            })
            .map_err(|e| e.message)
    }
    /// A date table on Store's opening date, made as the wizard does.
    fn calendar(&mut self, name: &str) {
        let m = self.model();
        let store = m.table_by_name("Store").unwrap();
        let open = store.column_by_name("OpenDate").unwrap();
        self.app
            .handle(Request::CreateDateTable {
                name: name.into(),
                start: "2000-01-01".into(),
                end: "2025-12-31".into(),
                fiscal_start: 1,
                relate: vec![(store.id.clone(), open.id.clone())],
            })
            .unwrap();
    }
    fn reopened(&mut self) {
        self.app.handle(Request::Save).unwrap();
        self.app.handle(Request::CloseProject).unwrap();
        let path = self.dir.path().join("p").display().to_string();
        self.app.handle(Request::OpenProject { path }).unwrap();
    }
    fn rows(&self, table: &str) -> i64 {
        let m = self.model();
        let source = &m.table_by_name(table).unwrap().source;
        let db = self.app.session().unwrap().database();
        let bytes = db
            .arrow(&format!("SELECT count(*) FROM \"{source}\""))
            .unwrap();
        let mut all =
            arrow_ipc::reader::StreamReader::try_new(std::io::Cursor::new(bytes), None).unwrap();
        let batch = all.next().unwrap().unwrap();
        let shown =
            arrow_cast::display::ArrayFormatter::try_new(batch.column(0), &Default::default())
                .unwrap();
        shown.value(0).to_string().parse().unwrap()
    }
}

fn at<'a>(all: &'a mut [Query], name: &str) -> &'a mut Query {
    all.iter_mut().find(|q| q.name == name).unwrap()
}
fn top(count: usize) -> Step {
    serde_json::from_value(serde_json::json!({ "op": "keepTopRows", "count": count })).unwrap()
}
fn new(id: &str, name: &str, source: Source) -> Query {
    Query {
        id: id.into(),
        name: name.into(),
        table: id.into(),
        source,
        steps: vec![],
        step_names: Default::default(),
        no_load: false,
        power_bi: None,
    }
}
fn from(q: &Query) -> Source {
    Source::Reference {
        query: q.id.clone(),
    }
}

/// The review's case: a sort waits in Transform data, a date table is made and saved, and
/// then the sort is applied and saved. The table was gone from the next opening.
#[test]
fn a_table_saved_after_the_draft_began_is_there_when_the_project_opens_again() {
    let mut fx = Fx::new();
    let base = fx.queries();
    let mut draft = base.clone();
    at(&mut draft, "Product").steps.push(top(7));
    fx.calendar("Calendar2");
    fx.app.handle(Request::Save).unwrap();
    let made = fx.model().table_by_name("Calendar2").unwrap().clone();
    let related = fx.model().relationships;
    let rows = fx.rows("Calendar2");
    assert!(related.iter().any(|r| r.to_table == made.id));

    fx.apply(&base, &draft).unwrap();
    for reopen in [false, true] {
        if reopen {
            fx.reopened();
        }
        let m = fx.model();
        assert_eq!(m.table_by_name("Calendar2"), Some(&made), "{reopen}");
        assert_eq!(m.relationships, related, "{reopen}");
        assert_eq!(fx.rows("Calendar2"), rows, "{reopen}");
        assert_eq!(fx.rows("Product"), 7, "{reopen}");
        let mut want = draft.clone();
        want.push(at(&mut fx.queries(), "Calendar2").clone());
        want.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(fx.queries(), want, "{reopen}");
    }
}

/// Deleted in the draft is deleted. Missing from it because it is newer is not, and neither
/// is a query changed since that the draft left alone.
#[test]
fn only_what_the_draft_deleted_is_deleted() {
    let mut fx = Fx::new();
    let mut base = fx.queries();
    let product = at(&mut base, "Product").clone();
    base.push(new("extra", "Extra", from(&product)));
    let was = fx.queries();
    fx.apply(&was, &base).unwrap();
    base.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(fx.queries(), base);

    // The draft deletes Extra and adds Mine.
    let mut draft = base.clone();
    draft.retain(|q| q.name != "Extra");
    draft.push(new("mine", "Mine", from(&product)));
    // Meanwhile Store is cut to 3 rows and Theirs is made.
    let mut now = base.clone();
    at(&mut now, "Store").steps.push(top(3));
    now.push(new("theirs", "Theirs", from(&product)));
    fx.apply(&base, &now).unwrap();

    fx.apply(&base, &draft).unwrap();
    fx.reopened();
    let m = fx.model();
    assert!(m.table_by_name("Extra").is_none());
    assert_eq!(fx.rows("Mine"), fx.rows("Product"));
    assert_eq!(fx.rows("Theirs"), fx.rows("Product"));
    assert_eq!(fx.rows("Store"), 3);
}

/// Refused, or failed while loading: the project is exactly as it was, saves as it was, and
/// the same draft can be applied once what was in its way is gone.
#[test]
fn a_draft_that_cant_be_applied_changes_nothing() {
    let mut fx = Fx::new();
    let base = fx.queries();
    let product = base.iter().find(|q| q.name == "Product").unwrap().clone();
    let mut now = base.clone();
    at(&mut now, "Product").steps.push(top(5));
    fx.apply(&base, &now).unwrap();
    fx.calendar("Calendar2");
    let (queries, model) = (fx.queries(), fx.model());
    let same = |fx: &Fx| {
        assert_eq!(fx.queries(), queries);
        assert_eq!(fx.model(), model);
        assert_eq!(fx.rows("Product"), 5);
        assert!(fx.rows("Calendar2") > 9000);
    };

    // Both changed Product.
    let mut both = base.clone();
    at(&mut both, "Product").steps.push(top(9));
    let e = fx.apply(&base, &both).unwrap_err();
    assert!(e.contains("\"Product\" was also changed"), "{e}");
    assert!(e.contains("Nothing was applied"), "{e}");
    same(&fx);
    // The draft deleted it.
    let gone: Vec<Query> = (base.iter())
        .filter(|q| q.id != product.id)
        .cloned()
        .collect();
    let e = fx.apply(&base, &gone).unwrap_err();
    assert!(e.contains("\"Product\" was deleted here"), "{e}");
    same(&fx);
    // A name the project has by now.
    let mut named = base.clone();
    named.push(new("again", "Calendar2", from(&product)));
    let e = fx.apply(&base, &named).unwrap_err();
    assert!(e.contains("two queries are called \"Calendar2\""), "{e}");
    same(&fx);
    // A new query after a good one doesn't load: neither is applied.
    let path = "data/later.csv".to_string();
    let csv =
        serde_json::from_value(serde_json::json!({ "kind": "csv", "path": path, "header": true }))
            .unwrap();
    let mut late = base.clone();
    at(&mut late, "Store").steps.push(top(2));
    late.push(new("later", "Later", csv));
    fx.apply(&base, &late).unwrap_err();
    same(&fx);
    fx.reopened();
    same(&fx);
    // The file is there now: the draft as it was goes in, beside the rest.
    std::fs::write(fx.dir.path().join("p/data/later.csv"), "a\n1\n2\n").unwrap();
    fx.apply(&base, &late).unwrap();
    assert_eq!((fx.rows("Later"), fx.rows("Store")), (2, 2));
    assert_eq!(fx.rows("Product"), 5);
    assert!(fx.model().table_by_name("Calendar2").is_some());
}

/// A new query that would load into the table another one made meanwhile gets its own.
#[test]
fn two_new_queries_with_one_table_name_both_keep_their_rows() {
    let mut fx = Fx::new();
    let base = fx.queries();
    let (product, store) = (
        base.iter().find(|q| q.name == "Product").unwrap().clone(),
        base.iter().find(|q| q.name == "Store").unwrap().clone(),
    );
    let mut draft = base.clone();
    draft.push(new("d", "Mine", from(&store)));
    draft.last_mut().unwrap().table = "list".into();
    let mut now = base.clone();
    now.push(new("n", "Theirs", from(&product)));
    now.last_mut().unwrap().table = "list".into();
    fx.apply(&base, &now).unwrap();
    fx.apply(&base, &draft).unwrap();
    fx.reopened();
    assert_eq!(fx.rows("Mine"), fx.rows("Store"));
    assert_eq!(fx.rows("Theirs"), fx.rows("Product"));
}

fn step(json: serde_json::Value) -> Step {
    serde_json::from_value(json).unwrap()
}

impl Fx {
    fn measure(&mut self, table: &str, name: &str) {
        let table = self.model().table_by_name(table).unwrap().id.clone();
        self.app
            .session_mut()
            .unwrap()
            .commit(
                "New measure",
                vec![charted_model::Change::AddMeasure {
                    table,
                    measure: serde_json::from_value(serde_json::json!({
                        "id": format!("m-{name}"), "name": name, "expression": "1"
                    }))
                    .unwrap(),
                    index: None,
                }],
            )
            .unwrap();
    }
    /// The names of the columns that show `source` columns of the loaded data.
    fn shown(&self, table: &str, source: &str) -> Vec<String> {
        use charted_model::ColumnKind;
        (self.model().table_by_name(table).unwrap().columns.iter())
            .filter(|c| matches!(&c.kind, ColumnKind::Data { source_column } if source_column == source))
            .map(|c| c.name.clone())
            .collect()
    }
}

/// A new column whose name the model can't take as it is: used by a measure, or no name a
/// field can have. The rows were replaced first and the rest then failed.
#[test]
fn a_new_column_with_a_name_the_model_cant_take_gets_one_it_can() {
    let long = "n".repeat(120);
    for (name, want) in [
        ("Net", "Net (data)".to_string()),
        ("net", "net (data)".to_string()),
        (" edge ", "edge".to_string()),
        ("two\nlines", "two lines".to_string()),
        (long.as_str(), "n".repeat(100)),
    ] {
        let mut fx = Fx::new();
        fx.measure("Product", "Net");
        let base = fx.queries();
        let mut draft = base.clone();
        let q = at(&mut draft, "Product");
        q.steps.push(step(
            serde_json::json!({ "op": "addIndex", "name": name, "start": 1, "step": 1 }),
        ));
        q.steps.push(top(4));
        fx.apply(&base, &draft).unwrap();
        for _ in 0..2 {
            assert_eq!(
                fx.shown("Product", name),
                std::slice::from_ref(&want),
                "{name:?}"
            );
            assert_eq!(fx.rows("Product"), 4);
            let m = fx.model();
            let measures = &m.table_by_name("Product").unwrap().measures;
            assert!(measures.iter().any(|m| m.name == "Net"));
            fx.reopened();
        }
        // Loaded again, it is the same column.
        let model = fx.model();
        fx.app.handle(Request::Refresh).unwrap();
        assert_eq!(fx.model(), model);
    }
}

/// The model refuses what was loaded (a table's name is too long): the rows, the queries
/// and the model are as they were, and the draft goes in once the name is put right.
#[test]
fn what_the_model_refuses_is_refused_before_any_row_changes() {
    let mut fx = Fx::new();
    let base = fx.queries();
    let product = base.iter().find(|q| q.name == "Product").unwrap().clone();
    let (queries, model, rows) = (fx.queries(), fx.model(), fx.rows("Store"));
    assert!(rows > 2);
    let mut draft = base.clone();
    at(&mut draft, "Store").steps.push(top(2));
    draft.push(new("long", &"n".repeat(120), from(&product)));
    let e = fx.apply(&base, &draft).unwrap_err();
    assert!(e.contains("100 characters"), "{e}");
    for _ in 0..2 {
        assert_eq!(fx.queries(), queries);
        assert_eq!(fx.model(), model);
        assert_eq!(fx.rows("Store"), rows);
        fx.reopened();
    }
    draft.last_mut().unwrap().name = "Short".into();
    fx.apply(&base, &draft).unwrap();
    assert_eq!(fx.rows("Store"), 2);
    assert_eq!(fx.rows("Short"), fx.rows("Product"));
}

/// The draft deletes a query that one made meanwhile reads. Without it the project could
/// neither be refreshed nor, without its cache, opened.
#[test]
fn a_query_another_one_reads_by_now_is_not_deleted() {
    let mut fx = Fx::new();
    let was = fx.queries();
    let product = was.iter().find(|q| q.name == "Product").unwrap().clone();
    let mut base = was.clone();
    let extra = new("extra", "Extra", from(&product));
    base.push(extra.clone());
    fx.apply(&was, &base).unwrap();
    let base = fx.queries();
    let mut draft = base.clone();
    draft.retain(|q| q.name != "Extra");
    let mut now = base.clone();
    now.push(new("theirs", "Theirs", from(&extra)));
    fx.apply(&base, &now).unwrap();
    let (queries, model) = (fx.queries(), fx.model());

    let e = fx.apply(&base, &draft).unwrap_err();
    assert!(e.contains("\"Extra\"") && e.contains("\"Theirs\""), "{e}");
    assert_eq!((fx.queries(), fx.model()), (queries.clone(), model.clone()));
    // Nor by whoever doesn't say what they began from.
    let without = queries.iter().filter(|q| q.id != "extra").cloned();
    let e = (fx.app)
        .handle(Request::ApplyQueries {
            queries: without.collect(),
            base: None,
        })
        .unwrap_err()
        .message;
    assert!(e.contains("\"Extra\"") && e.contains("\"Theirs\""), "{e}");
    assert_eq!((fx.queries(), fx.model()), (queries, model));
    fx.app.handle(Request::Refresh).unwrap();
    // Both gone at once is no trouble.
    let base = fx.queries();
    fx.apply(&base, &was).unwrap();
    assert_eq!(fx.queries(), was);
}
