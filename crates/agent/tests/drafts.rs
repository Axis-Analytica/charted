//! Tables an agent drafts, by the way they really go: the agent's calls over the host's
//! socket, the user's Apply through the host, and the project on disk. What an agent may
//! reach by it, with and without data access, and what a draft that no longer fits does.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use charted_agent::host::{AgentRequest, Host};
use charted_agent::transport::{self, Stream};
use charted_compiler::steps::{Query, Source};
use charted_core::api::{App, AppState, Request};
use charted_core::invented::Not;
use serde_json::{Value, json};

/// A name in the rows of the real file.
const SECRET: &str = "Agnete Real-Person";

struct Fx {
    tmp: tempfile::TempDir,
    app: Arc<Mutex<App>>,
    host: Arc<Host>,
}

impl Drop for Fx {
    fn drop(&mut self) {
        self.host.shutdown();
    }
}

/// An agent's connection for one request.
struct Agent {
    out: Stream,
    lines: std::io::Lines<BufReader<Stream>>,
    id: u64,
}

impl Agent {
    fn call(&mut self, tool: &str, args: Value) -> (bool, String) {
        self.id += 1;
        let req = json!({ "id": self.id, "method": "tools/call", "params": { "name": tool, "arguments": args } });
        writeln!(self.out, "{req}").unwrap();
        let line = (self.lines.next()).expect("charted hung up on the agent");
        let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
        assert_eq!(v["id"], self.id);
        let r = &v["result"];
        (
            !r["isError"].as_bool().unwrap(),
            r["content"][0]["text"].as_str().unwrap().to_string(),
        )
    }
    fn ok(&mut self, tool: &str, args: Value) -> String {
        let (ok, text) = self.call(tool, args.clone());
        assert!(ok, "{tool} {args}: {text}");
        text
    }
    fn refused(&mut self, tool: &str, args: Value) -> String {
        let (ok, text) = self.call(tool, args.clone());
        assert!(!ok, "{tool} {args} was done: {text}");
        text
    }
    fn draft(&mut self, args: Value) -> String {
        self.ok("draft_query", args)
    }
}

impl Fx {
    /// A project of a customer list from a file.
    fn new() -> Self {
        // The socket is named after the process, and these tests are one: in the runtime
        // directory (Linux) they would take each other's. Without it each has its own.
        static OWN: std::sync::Once = std::sync::Once::new();
        // SAFETY: every test starts here, and waits until this is done.
        OWN.call_once(|| unsafe { std::env::remove_var("XDG_RUNTIME_DIR") });
        let tmp = tempfile::tempdir().unwrap();
        let app = Arc::new(Mutex::new(App::new(tmp.path().join("state"))));
        let host = Host::start(app.clone(), |_| {}).unwrap();
        let f = Self { tmp, app, host };
        f.project("P");
        std::fs::write(
            f.file(),
            format!("CustomerID,Name,City\n1,{SECRET},Aarhus\n2,{SECRET} Jr,Ribe\n"),
        )
        .unwrap();
        f.apply_as_user(vec![query(
            "Customers",
            json!({ "kind": "csv", "path": f.file().display().to_string(), "header": true }),
        )]);
        f.handle(Request::Save);
        f
    }
    fn project(&self, name: &str) {
        self.handle(Request::NewProject {
            name: name.into(),
            dir: Some(self.tmp.path().display().to_string()),
        });
    }
    fn file(&self) -> PathBuf {
        self.tmp.path().join("customers.csv")
    }
    fn handle(&self, r: Request) -> AppState {
        self.app.lock().unwrap().handle(r).unwrap()
    }
    fn apply_as_user(&self, queries: Vec<Query>) {
        self.handle(Request::ApplyQueries {
            queries,
            base: None,
        });
    }
    fn queries(&self) -> Vec<Query> {
        (self.app.lock().unwrap().session().unwrap().project)
            .queries
            .clone()
    }
    fn agent(&self, data: bool) -> Agent {
        let token = self.host.test_token("Agent: test", data);
        let mut out = transport::connect(self.host.socket()).unwrap();
        writeln!(out, "{}", json!({ "hello": token })).unwrap();
        let mut lines = BufReader::new(out.try_clone().unwrap()).lines();
        assert!(lines.next().unwrap().unwrap().contains("ok"));
        Agent { out, lines, id: 0 }
    }
    /// As the user does, on the draft they see.
    fn apply(&self) -> Result<(), String> {
        let id = self.draft_id().unwrap_or_default();
        self.host
            .handle(AgentRequest::ApplyDraft { id })
            .map(|_| ())
    }
    fn draft_id(&self) -> Option<String> {
        self.host.handle(AgentRequest::Status).unwrap().draft_id
    }
    fn drafted(&self) -> Vec<String> {
        self.host.handle(AgentRequest::Status).unwrap().draft
    }
    /// The model's tables, with their rows.
    fn tables(&self) -> Vec<(String, u64)> {
        let p = self.handle(Request::State).project.unwrap();
        (p.model.tables.iter())
            .map(|t| {
                let rows = p.tables.iter().find(|s| s.id == t.id).unwrap().rows;
                (t.name.clone(), rows)
            })
            .collect()
    }
    /// Has the query's rows come from elsewhere, as if they had been loaded from there.
    fn comes_from(&self, name: &str, source: Value) {
        let mut app = self.app.lock().unwrap();
        let p = &mut app.session_mut().unwrap().project;
        let q = p.queries.iter_mut().find(|q| q.name == name).unwrap();
        q.source = serde_json::from_value(source).unwrap();
    }
}

fn query(name: &str, source: Value) -> Query {
    serde_json::from_value(json!({
        "id": format!("id-{name}"), "name": name, "table": name.to_lowercase(), "source": source, "steps": [],
    }))
    .unwrap()
}
fn typed(rows: &[&str]) -> Value {
    json!({ "columns": [["Area", "String"]], "rows": rows.iter().map(|r| [r]).collect::<Vec<_>>() })
}
fn group() -> Value {
    json!({ "op": "groupBy", "keys": ["City"], "aggregates": [{ "name": "People", "op": "countRows", "column": null }] })
}
const COLUMNS: &str = "CustomerID Int64, Name String, City String";

#[test]
fn a_drafted_table_is_there_only_once_the_user_applies_it() {
    let f = Fx::new();
    let mut a = f.agent(false);
    a.draft(json!({ "action": "add_query", "query": "Cities", "from": "Customers" }));
    a.draft(json!({ "action": "add_step", "query": "Cities", "step": group() }));
    a.draft(
        json!({ "action": "add_query", "query": "Areas", "table": typed(&["North", "South"]) }),
    );
    assert_eq!(f.drafted(), ["Cities", "Areas"]);
    assert_eq!(
        f.tables(),
        [("Customers".to_string(), 2)],
        "nothing applied"
    );
    // No tool applies it, and no word for it does.
    for action in ["apply", "applyDraft", "close_and_apply"] {
        a.refused(
            "draft_query",
            json!({ "action": action, "query": "Cities" }),
        );
    }
    for tool in ["applyDraft", "apply_draft", "applyQueries"] {
        assert!(a.refused(tool, json!({})).contains("no tool"));
    }
    assert_eq!(f.tables().len(), 1);

    f.apply().unwrap();
    let all = ["Customers", "Cities", "Areas"].map(|n| (n.to_string(), 2));
    assert_eq!(f.tables(), all);
    assert!(f.drafted().is_empty());
    let s = f.handle(Request::State);
    assert!(
        s.project.unwrap().undo_label.is_none(),
        "undo starts afresh"
    );
    // On disk too.
    f.handle(Request::Save);
    let path = f.tmp.path().join("P").display().to_string();
    f.handle(Request::CloseProject);
    f.handle(Request::OpenProject { path });
    let mut again = f.tables();
    again.sort();
    let mut all = all.to_vec();
    all.sort();
    assert_eq!(again, all);
}

/// The user is asked about one draft, and an agent in a terminal goes on with it before they
/// answer: what they agreed to isn't what is there now, so nothing happens.
#[test]
fn the_answer_is_about_the_draft_the_user_was_shown() {
    let f = Fx::new();
    let mut a = f.agent(false);
    a.draft(json!({ "action": "add_query", "query": "Areas", "table": typed(&["North"]) }));
    let shown = f.draft_id().unwrap();
    assert_eq!(f.draft_id().unwrap(), shown, "the same until it changes");
    a.draft(json!({ "action": "add_step", "query": "Customers", "step": { "op": "removeColumns", "columns": ["Name"] } }));
    let before = f.queries();
    for answer in [
        AgentRequest::ApplyDraft { id: shown.clone() },
        AgentRequest::DiscardDraft { id: shown },
    ] {
        let e = f.host.handle(answer).unwrap_err();
        assert!(e.contains("changed its draft"), "{e}");
        assert_eq!(f.queries(), before);
        assert_eq!(f.drafted(), ["Customers", "Areas"]);
    }
    f.apply().unwrap();
    assert_eq!(f.tables().len(), 2);
    assert!(f.draft_id().is_none());
}

/// The columns come from what is loaded: a source that is gone isn't missed, and one on
/// another computer isn't called.
#[test]
fn looking_at_queries_and_drafting_asks_no_source() {
    let f = Fx::new();
    std::fs::remove_file(f.file()).unwrap();
    let mut a = f.agent(false);
    let shown = a.ok("describe_queries", json!({ "query": "Customers" }));
    assert!(shown.contains(COLUMNS), "{shown}");
    let made = a.draft(json!({ "action": "add_query", "query": "Cities", "from": "Customers" }));
    assert!(made.contains(COLUMNS), "{made}");
    let made = a.draft(json!({ "action": "add_step", "query": "Cities", "step": group() }));
    assert!(made.contains("City String, People Int64"), "{made}");
    let made = a.draft(json!({ "action": "add_step", "query": "Customers", "step": { "op": "removeColumns", "columns": ["Name"] } }));
    assert!(made.contains("CustomerID Int64, City String"), "{made}");
    // Still checked: a column that isn't there is refused.
    a.refused("draft_query", json!({ "action": "add_step", "query": "Cities", "step": { "op": "removeColumns", "columns": ["Nope"] } }));
}

#[test]
fn a_draft_never_contacts_another_computer() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let port = server.local_addr().unwrap().port();
    let called = || server.accept().is_ok();
    for source in [
        json!({ "kind": "postgres", "host": "127.0.0.1", "port": port, "database": "d", "user": "u", "table": "t" }),
        json!({ "kind": "csv", "path": format!("http://127.0.0.1:{port}/people.csv"), "header": true }),
    ] {
        let f = Fx::new();
        f.comes_from("Customers", source.clone());
        let mut a = f.agent(false);
        let shown = a.ok("describe_queries", json!({ "query": "Customers" }));
        assert!(shown.contains(COLUMNS), "{source}: {shown}");
        let made =
            a.draft(json!({ "action": "add_query", "query": "Cities", "from": "Customers" }));
        assert!(made.contains(COLUMNS), "{source}: {made}");
        let made = a.draft(json!({ "action": "add_step", "query": "Customers", "step": group() }));
        assert!(made.contains("City String, People Int64"), "{made}");
        assert!(!called(), "{source} was contacted");

        // Never loaded, its columns aren't known, and it says so instead of asking there.
        let f = Fx::new();
        let mut away = query("Away", source.clone());
        away.no_load = true;
        (f.app.lock().unwrap().session_mut().unwrap().project.queries).push(away);
        let mut a = f.agent(false);
        let shown = a.ok("describe_queries", json!({ "query": "Away" }));
        assert!(shown.contains("not known"), "{shown}");
        let made = a.draft(json!({ "action": "add_step", "query": "Away", "step": group() }));
        assert!(made.contains("aren't known until"), "{made}");
        assert!(!called(), "{source} was contacted");
    }
}

/// What is loaded can't tell what a query gives once a step before its last is another, or
/// gone. The source could, and isn't asked where that is another computer or needs a download.
#[test]
fn a_changed_or_removed_step_contacts_nobody_either() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let port = server.local_addr().unwrap().port();
    let web = format!("http://127.0.0.1:{port}/people");
    for source in [
        json!({ "kind": "postgres", "host": "127.0.0.1", "port": port, "database": "d", "user": "u", "table": "t" }),
        json!({ "kind": "csv", "path": format!("{web}.csv"), "header": true }),
        json!({ "kind": "folder", "path": web, "header": true }),
        json!({ "kind": "csv", "path": "\\\\server.invalid\\share\\people.csv", "header": true }),
        json!({ "kind": "csv", "path": "//server.invalid/share/people.csv", "header": true }),
        // DuckDB reads these with an extension it downloads.
        json!({ "kind": "sqlite", "path": "people.sqlite", "table": "people" }),
    ] {
        let f = Fx::new();
        let mut q = f.queries();
        q[0].steps = serde_json::from_value(
            json!([{ "op": "removeDuplicates" }, { "op": "removeColumns", "columns": ["Name"] }]),
        )
        .unwrap();
        f.apply_as_user(q);
        f.comes_from("Customers", source.clone());
        let mut a = f.agent(false);
        for change in [
            json!({ "action": "replace_step", "query": "Customers", "index": 1, "step": group() }),
            json!({ "action": "remove_step", "query": "Customers", "index": 0 }),
        ] {
            let made = a.draft(change);
            assert!(made.contains("aren't known until"), "{source}: {made}");
        }
        assert!(!server.accept().is_ok(), "{source} was contacted");
    }
}

#[test]
fn an_agent_can_name_no_file_address_or_connection() {
    let f = Fx::new();
    let before: Vec<Source> = f.queries().into_iter().map(|q| q.source).collect();
    let mut a = f.agent(true);
    let path = f.file().display().to_string();
    for (key, sly) in [
        (
            "table",
            json!({ "kind": "csv", "path": path, "columns": [["x", "String"]], "rows": [] }),
        ),
        ("table", json!({ "kind": "csv", "path": path })),
        ("table", json!(path)),
        ("table", json!([path])),
        ("table", json!(7)),
        ("table", json!({ "columns": [], "rows": [] })),
        ("from", json!(path)),
        ("from", json!("https://example.com/x.csv")),
        ("from", json!("postgres://u@db/x")),
        ("source", json!({ "kind": "csv", "path": path })),
    ] {
        let name = format!("Sly {key}");
        // Refused, or nothing but a typed-in table; and the connection lives on.
        a.call(
            "draft_query",
            json!({ "action": "add_query", "query": name, key: sly }),
        );
        a.ok("describe_queries", json!({}));
        a.ok("draft_query", json!({ "action": "discard" }));
    }
    a.draft(
        json!({ "action": "add_query", "query": "Sly", "source": { "kind": "csv", "path": path },
        "table": { "kind": "csv", "path": path, "columns": [["x", "String"]], "rows": [["y"]] } }),
    );
    f.apply().unwrap();
    let made = f.queries().into_iter().find(|q| q.name == "Sly").unwrap();
    assert!(matches!(made.source, Source::Table { .. }));
    assert_eq!(f.queries()[0].source, before[0]);
}

#[test]
fn a_draft_with_data_access_off_tells_no_rows() {
    let f = Fx::new();
    let mut a = f.agent(false);
    let mut said =
        vec![a.draft(json!({ "action": "add_query", "query": "Copy", "from": "Customers" }))];
    for step in [
        json!({ "op": "promoteHeaders", "names": ["A", "B", "C"] }),
        json!({ "op": "keepTopRows", "count": 1 }),
        json!({ "op": "changeTypes", "columns": [["B", "Int64"]] }),
        json!({ "op": "customColumn", "name": "D", "formula": "Number.From([B])" }),
        json!({ "op": "pivot", "column": "C", "valuesColumn": "A", "values": ["x"], "aggregate": "max" }),
    ] {
        said.push(a.draft(json!({ "action": "add_step", "query": "Copy", "step": step })));
    }
    said.push(a.ok("describe_queries", json!({ "query": "Copy" })));
    for tool in ["sample_rows", "distinct_values", "screenshot_page"] {
        said.push(a.refused(
            tool,
            json!({ "table": "Customers", "field": "'Customers'[Name]", "page": "Page 1" }),
        ));
    }
    for s in &said {
        assert!(!s.contains("Agnete") && !s.contains("Aarhus"), "{s}");
    }
    // Nor once applied: a copy is the user's rows as much as the first.
    f.apply().unwrap();
    assert!(
        a.refused("sample_rows", json!({ "table": "Copy" }))
            .contains("data access")
    );
    // Turned on and off while the request runs.
    let mut a = f.agent(true);
    assert!(
        a.ok("sample_rows", json!({ "table": "Customers" }))
            .contains("Aarhus")
    );
    f.host.handle(AgentRequest::SetData { on: false }).unwrap();
    assert!(
        a.refused("sample_rows", json!({ "table": "Customers" }))
            .contains("data access")
    );
}

/// A table typed in or worked out from what isn't made up ends the made-up exception; one
/// that only waits in a draft doesn't.
#[test]
fn an_applied_table_ends_what_an_agent_sees_of_made_up_rows() {
    let f = Fx::new();
    f.project("Made");
    let mut a = f.agent(false);
    a.ok(
        "start_from_schema",
        json!({ "action": "create", "text": "Customers: CustomerID int PK, Name text" }),
    );
    a.ok("sample_rows", json!({ "table": "Customers" }));
    a.draft(json!({ "action": "add_query", "query": "Areas", "table": typed(&["Real area"]) }));
    a.ok("sample_rows", json!({ "table": "Customers" }));
    f.apply().unwrap();
    for t in ["Areas", "Customers"] {
        assert!(
            a.refused("sample_rows", json!({ "table": t }))
                .contains("data access")
        );
    }
    assert!(matches!(
        f.app.lock().unwrap().all_made_up(),
        Err(Not::Real(_))
    ));
}

#[test]
fn a_draft_stays_with_its_project() {
    let f = Fx::new();
    let mut a = f.agent(false);
    a.draft(json!({ "action": "add_query", "query": "Cities", "from": "Customers" }));
    f.project("Other");
    assert!(f.drafted().is_empty());
    assert!(f.apply().unwrap_err().contains("no draft"));
    let e = a.refused(
        "draft_query",
        json!({ "action": "add_query", "query": "Areas", "table": typed(&["x"]) }),
    );
    assert!(e.contains("another project"), "{e}");
    assert!(f.queries().is_empty());
    f.handle(Request::OpenProject {
        path: f.tmp.path().join("P").display().to_string(),
    });
    assert_eq!(f.drafted(), ["Cities"]);
    // A draft in another project takes nobody's place.
    f.handle(Request::OpenProject {
        path: f.tmp.path().join("Other").display().to_string(),
    });
    let mut b = f.agent(false);
    b.draft(json!({ "action": "add_query", "query": "Areas", "table": typed(&["x"]) }));
    assert_eq!(f.drafted(), ["Areas"]);
    f.handle(Request::OpenProject {
        path: f.tmp.path().join("P").display().to_string(),
    });
    assert_eq!(f.drafted(), ["Cities"]);
    f.apply().unwrap();
    assert_eq!(f.tables().len(), 2);
}

#[test]
fn a_draft_from_before_a_change_overwrites_nothing() {
    // The user adds, changes and deletes; the draft is about something else.
    let f = Fx::new();
    let mut a = f.agent(false);
    a.draft(json!({ "action": "add_query", "query": "Areas", "table": typed(&["North"]) }));
    let mut q = f.queries();
    q[0].steps
        .push(serde_json::from_value(json!({ "op": "keepTopRows", "count": 1 })).unwrap());
    q.push(query(
        "Mine",
        json!({ "kind": "table", "columns": [["n", "Int64"]], "rows": [["1"], ["2"], ["3"]] }),
    ));
    f.apply_as_user(q);
    f.apply().unwrap();
    let rows = |n: &str| f.tables().into_iter().find(|t| t.0 == n).map(|t| t.1);
    assert_eq!(
        (rows("Customers"), rows("Mine"), rows("Areas")),
        (Some(1), Some(3), Some(1))
    );

    // Both changed one query: nothing is applied, and the draft is still there.
    let mut a = f.agent(false);
    a.draft(json!({ "action": "add_step", "query": "Mine", "step": { "op": "keepTopRows", "count": 1 } }));
    let mut q = f.queries();
    let mine = q.iter_mut().find(|q| q.name == "Mine").unwrap();
    mine.steps
        .push(serde_json::from_value(json!({ "op": "keepTopRows", "count": 2 })).unwrap());
    f.apply_as_user(q);
    let before = f.queries();
    assert!(f.apply().unwrap_err().contains("\"Mine\" has changed"));
    assert_eq!(f.queries(), before);
    assert_eq!(rows("Mine"), Some(2));
    assert_eq!(f.drafted(), ["Mine"]);
}

/// The user has changes begun in Transform data as the agent's are applied, and the other way
/// round: whoever comes last, both are there.
#[test]
fn the_agents_tables_and_the_users_changes_go_in_either_order() {
    for agent_first in [true, false] {
        let f = Fx::new();
        let base = f.queries();
        let mut mine = base.clone();
        mine[0]
            .steps
            .push(serde_json::from_value(json!({ "op": "keepTopRows", "count": 1 })).unwrap());
        mine.push(query(
            "Areas",
            json!({ "kind": "table", "columns": [["n", "Int64"]], "rows": [["1"], ["2"], ["3"]] }),
        ));
        let mut a = f.agent(false);
        a.draft(json!({ "action": "add_query", "query": "Regions", "table": typed(&["N", "S"]) }));
        let users = || {
            f.handle(Request::ApplyQueries {
                queries: mine.clone(),
                base: Some(base.clone()),
            });
        };
        if agent_first {
            f.apply().unwrap();
            users();
        } else {
            users();
            f.apply().unwrap();
        }
        let mut t = f.tables();
        t.sort();
        assert_eq!(
            t,
            [("Areas", 3), ("Customers", 1), ("Regions", 2)].map(|(n, r)| (n.to_string(), r)),
            "agent first: {agent_first}"
        );
    }
}

#[test]
fn names_never_collide() {
    let f = Fx::new();
    let mut a = f.agent(false);
    // One name in two spellings of the letters, and two that come to one table on disk.
    a.draft(json!({ "action": "add_query", "query": "Top 10", "table": typed(&["a"]) }));
    a.draft(json!({ "action": "add_query", "query": "Top-10", "table": typed(&["a", "b"]) }));
    a.draft(json!({ "action": "add_query", "query": "Ærø", "table": typed(&["a", "b", "c"]) }));
    a.draft(json!({ "action": "add_query", "query": "Ñu", "table": typed(&["a", "b", "c", "d"]) }));
    for taken in ["customers", "TOP 10", " Top 10 ", "ærø"] {
        a.refused(
            "draft_query",
            json!({ "action": "add_query", "query": taken, "table": typed(&["x"]) }),
        );
    }
    // A calculated table made after the draft has the name, and the place its rows go.
    a.draft(json!({ "action": "add_query", "query": "Totals", "table": typed(&["a", "b", "c", "d", "e"]) }));
    a.ok("table", json!({ "action": "add_calculated", "name": "Totals", "expression": "ROW ( \"People\", COUNTROWS ( Customers ) )" }));
    let totals = f.app.lock().unwrap();
    let had = totals
        .session()
        .unwrap()
        .project
        .model
        .table_by_name("Totals")
        .unwrap()
        .clone();
    drop(totals);
    f.apply().unwrap();
    let rows = |n: &str| f.tables().into_iter().find(|t| t.0 == n).map(|t| t.1);
    assert_eq!(
        rows("Totals"),
        Some(1),
        "the calculated table keeps its row"
    );
    assert_eq!(rows("Totals 2"), Some(5));
    assert_eq!(
        (rows("Top 10"), rows("Top-10"), rows("Ærø"), rows("Ñu")),
        (Some(1), Some(2), Some(3), Some(4))
    );
    assert_eq!(rows("Customers"), Some(2));
    let app = f.app.lock().unwrap();
    let p = &app.session().unwrap().project;
    assert_eq!(p.model.table_by_name("Totals").unwrap(), &had);
    let mut on_disk: Vec<String> = p
        .model
        .tables
        .iter()
        .map(|t| t.source.to_lowercase())
        .collect();
    let mut ids: Vec<&str> = p.queries.iter().map(|q| q.id.as_str()).collect();
    let (n, m) = (on_disk.len(), ids.len());
    on_disk.sort();
    on_disk.dedup();
    ids.sort();
    ids.dedup();
    assert_eq!((on_disk.len(), ids.len()), (n, m));
}

/// What can't work is refused as it is drafted, and what fails as it is applied changes
/// nothing: not the model, the rows, the queries or the undo history.
#[test]
fn what_cannot_load_leaves_the_project_as_it_was() {
    let f = Fx::new();
    let mut a = f.agent(false);
    a.draft(json!({ "action": "add_query", "query": "One", "from": "Customers" }));
    a.draft(json!({ "action": "add_query", "query": "Two", "from": "One" }));
    let join = |to: &str| json!({ "op": "mergeQueries", "query": to, "left": ["City"], "right": ["City"], "kind": "leftOuter", "columns": ["Name"] });
    for (query, step) in [
        // Itself, and round by way of another.
        ("One", json!({ "op": "appendQueries", "queries": ["One"] })),
        ("One", json!({ "op": "appendQueries", "queries": ["Two"] })),
        ("One", join("One")),
        ("One", join("Two")),
        // Not there: a query, a column of either side, an operation, a type.
        ("Two", json!({ "op": "appendQueries", "queries": ["Nope"] })),
        (
            "Two",
            json!({ "op": "mergeQueries", "query": "Customers", "left": ["City"], "right": ["Nope"], "kind": "leftOuter", "columns": ["Name"] }),
        ),
        (
            "Two",
            json!({ "op": "mergeQueries", "query": "Customers", "left": ["City"], "right": ["CustomerID", "City"], "kind": "leftOuter", "columns": ["Name"] }),
        ),
        ("Two", json!({ "op": "dropDatabase" })),
        ("Two", json!("removeColumns")),
        (
            "Two",
            json!({ "op": "changeTypes", "columns": [["Name", "Nonsense"]] }),
        ),
    ] {
        a.refused(
            "draft_query",
            json!({ "action": "add_step", "query": query, "step": step }),
        );
    }
    assert_eq!(f.drafted(), ["One", "Two"], "what was good stays");

    // The file is gone as the user applies a change to its query.
    a.draft(json!({ "action": "add_step", "query": "Customers", "step": { "op": "keepTopRows", "count": 1 } }));
    let page = f.handle(Request::State).project.unwrap().model.report.pages[0].clone();
    let mut settings = serde_json::to_value(&page.settings).unwrap();
    settings["name"] = json!("Mine");
    f.handle(
        serde_json::from_value(json!({ "type": "commit", "label": "Rename page",
            "changes": [{ "op": "setPage", "page": page.id, "settings": settings }] }))
        .unwrap(),
    );
    let was = f.handle(Request::State).project.unwrap();
    let (queries, tables) = (f.queries(), f.tables());
    std::fs::rename(f.file(), f.tmp.path().join("away.csv")).unwrap();
    f.apply().unwrap_err();
    let now = f.handle(Request::State).project.unwrap();
    assert_eq!((f.queries(), f.tables()), (queries, tables));
    assert_eq!(
        (now.undo_label, now.dirty),
        (was.undo_label.clone(), was.dirty)
    );
    assert!(was.undo_label.is_some());
    assert_eq!(f.drafted().len(), 3, "the draft can be tried again");
    std::fs::rename(f.tmp.path().join("away.csv"), f.file()).unwrap();
    f.apply().unwrap();
    assert_eq!(f.tables().len(), 3);
}
