//! The agent's tools on the sample project.

use charted_agent::tools::{self, Outcome, Turn};
use charted_core::api::{App, AppState, Request};
use charted_model::DataType;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Fake {
    group: String,
    data: bool,
    allow: bool,
    asked: Mutex<Vec<String>>,
    changes: AtomicUsize,
    draft: Mutex<Option<Vec<charted_compiler::steps::Query>>>,
}

impl Fake {
    fn new(group: &str) -> Self {
        Self {
            group: group.into(),
            data: false,
            allow: true,
            asked: Mutex::new(vec![]),
            changes: AtomicUsize::new(0),
            draft: Mutex::new(None),
        }
    }
}

impl Turn for Fake {
    fn group(&self) -> &str {
        &self.group
    }
    fn label(&self) -> &str {
        "Agent: test"
    }
    fn data(&self) -> bool {
        self.data
    }
    fn confirm(&self, what: &str) -> bool {
        self.asked.lock().unwrap().push(what.into());
        self.allow
    }
    fn changed(&self, _: &AppState) {
        self.changes.fetch_add(1, Ordering::Relaxed);
    }
    fn draft(&self) -> Option<Vec<charted_compiler::steps::Query>> {
        self.draft.lock().unwrap().clone()
    }
    fn set_draft(&self, q: Option<Vec<charted_compiler::steps::Query>>) -> Result<(), String> {
        *self.draft.lock().unwrap() = q;
        Ok(())
    }
}

fn sample() -> (tempfile::TempDir, Mutex<App>) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().join("state"));
    app.handle(Request::OpenSample {
        dir: Some(dir.path().join("p").display().to_string()),
    })
    .unwrap();
    (dir, Mutex::new(app))
}

fn ok(app: &Mutex<App>, turn: &dyn Turn, name: &str, args: Value) -> Outcome {
    let o = tools::call(app, turn, name, &args);
    assert!(!o.is_error, "{name} {args}: {}", o.text);
    o
}

fn err(app: &Mutex<App>, turn: &dyn Turn, name: &str, args: Value) -> String {
    let o = tools::call(app, turn, name, &args);
    assert!(o.is_error, "{name} {args} should fail: {}", o.text);
    o.text
}

fn model(app: &Mutex<App>) -> charted_model::Model {
    app.lock().unwrap().session().unwrap().project.model.clone()
}

#[test]
fn every_tool_has_a_schema() {
    let list = tools::list();
    assert!(list.len() >= 20);
    for t in &list {
        assert_eq!(t.input_schema["type"], "object", "{}", t.name);
    }
}

#[test]
fn the_agent_builds_a_page_in_one_undo_step() {
    let (_d, app) = sample();
    let before = model(&app);
    let turn = Fake::new("g1");
    let described = ok(&app, &turn, "describe_model", json!({})).text;
    assert!(described.contains("'Sales'"), "{described}");
    assert!(described.contains("measure [Total Sales]"), "{described}");

    let page = ok(
        &app,
        &turn,
        "page",
        json!({ "action": "add", "name": "Sales summary" }),
    );
    assert_eq!(page.step.as_ref().unwrap().op, "Added page \"%1\"");
    ok(
        &app,
        &turn,
        "add_visual",
        json!({
            "page": "Sales summary", "type": "lineChart", "title": "Monthly sales",
            "fields": { "category": ["'Date'[YearMonth]"], "values": ["[Total Sales]"] }
        }),
    );
    ok(
        &app,
        &turn,
        "add_visual",
        json!({
            "page": "Sales summary", "type": "donutChart",
            "fields": { "legend": ["'Product'[Category]"], "values": ["[Total Sales]"] }
        }),
    );
    ok(
        &app,
        &turn,
        "add_visual",
        json!({ "page": "Sales summary", "type": "slicer", "fields": { "field": ["'Store'[Region]"] } }),
    );
    let m = model(&app);
    let p = m
        .report
        .pages
        .iter()
        .find(|p| p.settings.name == "Sales summary")
        .unwrap();
    assert_eq!(p.visuals.len(), 3);
    for (i, a) in p.visuals.iter().enumerate() {
        for b in &p.visuals[i + 1..] {
            let (a, b) = (&a.position, &b.position);
            assert!(
                a.x + a.width <= b.x
                    || b.x + b.width <= a.x
                    || a.y + a.height <= b.y
                    || b.y + b.height <= a.y
            );
        }
    }

    // Totals come back without data access; a slicer's values don't.
    let rows = ok(
        &app,
        &turn,
        "query_visual",
        json!({ "visual": "Monthly sales" }),
    )
    .text;
    assert!(rows.contains("Total Sales"), "{rows}");
    // It says how the rows are ordered (months in calendar order, or alphabetically).
    assert!(rows.starts_with("Sorted by 'Date'[YearMonth]"), "{rows}");
    let donut = ok(
        &app,
        &turn,
        "query_visual",
        json!({ "visual": "Total Sales by Category" }),
    )
    .text;
    assert!(
        donut.starts_with("Sorted by [Total Sales], largest first."),
        "{donut}"
    );
    let slicer = p
        .visuals
        .iter()
        .find(|v| v.visual_type == "slicer")
        .unwrap()
        .id
        .clone();
    assert!(
        err(&app, &turn, "query_visual", json!({ "visual": slicer }))
            .contains("data access is off")
    );
    assert!(
        err(
            &app,
            &turn,
            "distinct_values",
            json!({ "field": "'Store'[Region]" })
        )
        .contains("data access")
    );
    let peek = Fake {
        data: true,
        ..Fake::new("g1")
    };
    assert!(
        ok(
            &app,
            &peek,
            "distinct_values",
            json!({ "field": "'Store'[Region]" })
        )
        .text
        .contains("values in all")
    );

    ok(
        &app,
        &turn,
        "arrange_page",
        json!({ "page": "Sales summary" }),
    );
    assert!(turn.changes.load(Ordering::Relaxed) >= 5);

    let mut a = app.lock().unwrap();
    let state = a.handle(Request::State).unwrap();
    assert_eq!(
        state.project.as_ref().unwrap().undo_group.as_deref(),
        Some("g1")
    );
    a.handle(Request::UndoGroup { group: "g1".into() }).unwrap();
    assert_eq!(a.session().unwrap().project.model, before);
}

#[test]
fn bad_names_and_dax_are_refused_with_suggestions() {
    let (_d, app) = sample();
    let turn = Fake::new("g");
    let msg = err(
        &app,
        &turn,
        "add_visual",
        json!({ "page": "Page 1", "type": "card", "fields": { "values": ["[Totl Sales]"] } }),
    );
    assert!(msg.contains("[Total Sales]"), "{msg}");
    let msg = err(
        &app,
        &turn,
        "add_visual",
        json!({ "page": "Nope", "type": "card" }),
    );
    assert!(msg.contains("no page"), "{msg}");
    let msg = err(
        &app,
        &turn,
        "measure",
        json!({ "action": "add", "table": "Sales", "name": "Bad", "expression": "SUMM ( Sales[Amount] )" }),
    );
    assert!(msg.contains("doesn't check"), "{msg}");
    let msg = err(
        &app,
        &turn,
        "add_visual",
        json!({ "page": "Page 1", "type": "lineChart", "fields": { "category": ["[Total Sales]"] } }),
    );
    assert!(msg.contains("groups by columns"), "{msg}");
}

#[test]
fn the_model_changes_and_undoes() {
    let (_d, app) = sample();
    let before = model(&app);
    let turn = Fake::new("m");
    ok(
        &app,
        &turn,
        "measure",
        json!({ "action": "add", "table": "Sales", "name": "Avg Sale", "expression": "AVERAGE ( Sales[Amount] )", "format": "$#,0.00" }),
    );
    ok(
        &app,
        &turn,
        "measure",
        json!({ "action": "update", "name": "Avg Sale", "expression": "DIVIDE ( [Total Sales], COUNTROWS ( Sales ) )" }),
    );
    ok(
        &app,
        &turn,
        "column",
        json!({ "action": "add_calculated", "table": "Sales", "name": "Big", "expression": "Sales[Amount] > 100" }),
    );
    ok(
        &app,
        &turn,
        "column",
        json!({ "action": "update", "table": "Sales", "name": "Big", "hidden": true }),
    );
    ok(
        &app,
        &turn,
        "table",
        json!({ "action": "add_calculated", "name": "Years", "expression": "DISTINCT ( 'Date'[Year] )" }),
    );
    ok(
        &app,
        &turn,
        "hierarchy",
        json!({ "action": "add", "table": "Date", "name": "Calendar", "levels": ["Year", "[MonthName]"] }),
    );
    ok(
        &app,
        &turn,
        "role",
        json!({ "action": "add", "name": "Europe", "filters": { "Store": "[Region] = \"Europe\"" } }),
    );
    ok(
        &app,
        &turn,
        "calculation_group",
        json!({ "action": "add", "name": "Scenario", "items": [
        { "name": "Actual", "expression": "SELECTEDMEASURE ()" },
        { "name": "Double", "expression": "SELECTEDMEASURE () * 2" }
    ] }),
    );
    ok(
        &app,
        &turn,
        "parameter",
        json!({ "kind": "field", "name": "Metric", "fields": ["[Total Sales]", "[Avg Sale]"] }),
    );
    ok(
        &app,
        &turn,
        "parameter",
        json!({ "kind": "numeric", "name": "Growth", "min": 0, "max": 10, "step": 1, "default": 2 }),
    );
    ok(&app, &turn, "set_theme", json!({ "builtin": "Daylight" }));
    ok(
        &app,
        &turn,
        "set_filter",
        json!({ "scope": "report", "field": "'Store'[Region]", "filter": { "kind": "basic", "values": ["Europe"] } }),
    );
    ok(
        &app,
        &turn,
        "bookmark",
        json!({ "action": "add", "name": "Start", "page": "Page 1" }),
    );
    let m = model(&app);
    assert!(
        m.table_by_name("Scenario")
            .unwrap()
            .calculation_group
            .is_some()
    );
    assert_eq!(m.roles.last().unwrap().name, "Europe");
    let described = ok(&app, &turn, "describe_model", json!({ "table": "Date" })).text;
    assert!(
        described.contains("hierarchy [Calendar] = [Year] > [MonthName]"),
        "{described}"
    );

    // Deleting something in use asks; a no leaves it.
    let no = Fake {
        allow: false,
        ..Fake::new("m")
    };
    err(
        &app,
        &no,
        "measure",
        json!({ "action": "remove", "name": "Total Sales" }),
    );
    assert_eq!(no.asked.lock().unwrap().len(), 1);
    assert!(
        model(&app)
            .tables
            .iter()
            .any(|t| t.measures.iter().any(|x| x.name == "Total Sales"))
    );
    // An unused one goes without asking.
    ok(
        &app,
        &no,
        "column",
        json!({ "action": "remove", "table": "Sales", "name": "Big" }),
    );
    assert_eq!(no.asked.lock().unwrap().len(), 1);

    let mut a = app.lock().unwrap();
    a.handle(Request::UndoGroup { group: "m".into() }).unwrap();
    assert_eq!(a.session().unwrap().project.model, before);
}

#[test]
fn query_changes_are_drafted_and_checked() {
    let (_d, app) = sample();
    let turn = Fake::new("q");
    let before = app
        .lock()
        .unwrap()
        .session()
        .unwrap()
        .project
        .queries
        .clone();
    let list = ok(&app, &turn, "describe_queries", json!({})).text;
    assert!(list.contains("query \"Store\""), "{list}");
    let one = ok(&app, &turn, "describe_queries", json!({ "query": "Store" })).text;
    assert!(one.contains("columns:") && one.contains("Region"), "{one}");
    let o = ok(
        &app,
        &turn,
        "draft_query",
        json!({ "action": "add_step", "query": "Store", "step": { "op": "renameColumns", "renames": [["Region", "Area"]] } }),
    );
    assert!(o.text.contains("Area"), "{}", o.text);
    // A step that doesn't fit is refused, and the draft keeps what came before.
    err(
        &app,
        &turn,
        "draft_query",
        json!({ "action": "add_step", "query": "Store", "step": { "op": "removeColumns", "columns": ["Nope"] } }),
    );
    assert_eq!(
        turn.draft()
            .unwrap()
            .iter()
            .find(|q| q.name == "Store")
            .unwrap()
            .steps
            .len(),
        before
            .iter()
            .find(|q| q.name == "Store")
            .unwrap()
            .steps
            .len()
            + 1
    );
    assert!(
        ok(&app, &turn, "describe_queries", json!({}))
            .text
            .contains("draft")
    );
    // Nothing changes until the user applies it.
    assert_eq!(
        app.lock().unwrap().session().unwrap().project.queries,
        before
    );
}

#[test]
fn new_tables_are_drafted_from_other_queries_and_typed_in() {
    let (_d, app) = sample();
    let turn = Fake::new("q");
    let draft = |args: Value| ok(&app, &turn, "draft_query", args).text;
    let made = draft(json!({ "action": "add_query", "query": "Store sizes", "from": "store" }));
    assert!(made.contains("Region"), "{made}");
    let grouped = draft(
        json!({ "action": "add_step", "query": "Store sizes", "step": {
        "op": "groupBy", "keys": ["Region"],
        "aggregates": [{ "name": "Stores", "op": "countRows", "column": null }],
    } }),
    );
    assert!(
        grouped.contains("gives: Region String, Stores"),
        "{grouped}"
    );
    draft(
        json!({ "action": "add_query", "query": "Managers", "table": {
        "columns": [["Area", "String"], ["Manager", "String"]], "rows": [["Europe", "Ada"]],
    } }),
    );
    // Other queries are named, though a step holds their ids.
    let merged = draft(
        json!({ "action": "add_step", "query": "Store sizes", "step": {
        "op": "mergeQueries", "query": "Managers", "left": ["Region"], "right": ["Area"],
        "kind": "leftOuter", "columns": ["Manager"],
    } }),
    );
    assert!(merged.contains("Manager"), "{merged}");
    let shown = ok(
        &app,
        &turn,
        "describe_queries",
        json!({ "query": "Store sizes" }),
    )
    .text;
    assert!(shown.contains("the result of \"Store\""), "{shown}");
    assert!(shown.contains("\"query\":\"Managers\""), "{shown}");

    for (args, why) in [
        (
            json!({ "action": "add_query", "query": "Store", "from": "Sales" }),
            "already",
        ),
        (
            json!({ "action": "add_query", "query": "X", "from": "Nope" }),
            "no query",
        ),
        (json!({ "action": "add_query", "query": "X" }), "needs from"),
    ] {
        let e = err(&app, &turn, "draft_query", args);
        assert!(e.contains(why), "{e}");
    }

    // Applied, they are tables of the model.
    let queries = turn.draft().unwrap();
    let state = (app.lock().unwrap())
        .handle(charted_core::Request::ApplyQueries {
            queries,
            base: None,
        })
        .unwrap();
    let project = state.project.unwrap();
    let t = project.model.table_by_name("Store sizes").expect("loaded");
    let rows = project.tables.iter().find(|s| s.id == t.id).unwrap().rows;
    assert_eq!((t.columns.len(), rows), (3, 4));
    assert!(project.model.table_by_name("Managers").is_some());
}

#[test]
fn json_columns_are_expanded_through_drafted_steps() {
    let (_d, app) = sample();
    let turn = Fake::new("j");
    // The tool says how, so the agent doesn't have to guess the steps' shape.
    let def = tools::list()
        .into_iter()
        .find(|d| d.name == "draft_query")
        .unwrap();
    assert!(def.description.contains("expandJsonRows"));
    assert!(def.description.contains("expandJsonColumns"));
    let o = ok(
        &app,
        &turn,
        "draft_query",
        json!({ "action": "add_step", "query": "Store", "step": { "op": "expandJsonRows", "column": "Region" } }),
    );
    assert!(o.text.contains("Region String"), "{}", o.text);
    let o = ok(
        &app,
        &turn,
        "draft_query",
        json!({ "action": "add_step", "query": "Store", "step": {
            "op": "expandJsonColumns",
            "column": "Region",
            "fields": [{ "key": "code", "name": "Region.code", "dataType": "Int64" }, { "key": "name", "name": "Region.name" }]
        } }),
    );
    // The column goes, its fields come with their types (text unless told otherwise).
    assert!(
        o.text.contains("Region.code Int64, Region.name String")
            && !o.text.contains("Region String"),
        "{}",
        o.text
    );
    // No fields, or a column that isn't there: refused, with the reason.
    let e = err(
        &app,
        &turn,
        "draft_query",
        json!({ "action": "add_step", "query": "Store", "step": { "op": "expandJsonColumns", "column": "Region.name", "fields": [] } }),
    );
    assert!(e.contains("at least one field"), "{e}");
    err(
        &app,
        &turn,
        "draft_query",
        json!({ "action": "add_step", "query": "Store", "step": { "op": "expandJsonRows", "column": "Nope" } }),
    );
    let steps = turn
        .draft()
        .unwrap()
        .into_iter()
        .find(|q| q.name == "Store")
        .unwrap()
        .steps;
    assert!(matches!(
        &steps[steps.len() - 2..],
        [
            charted_compiler::steps::Step::ExpandJsonRows { .. },
            charted_compiler::steps::Step::ExpandJsonColumns { keep: false, .. }
        ]
    ));
}

#[test]
fn the_agent_reshapes_the_layout_and_it_undoes_as_one() {
    let (_d, app) = sample();
    let turn = Fake::new("l");
    let before = app
        .lock()
        .unwrap()
        .layouts()
        .workspace
        .active()
        .layout
        .clone();
    ok(
        &app,
        &turn,
        "set_pane",
        json!({ "pane": "fields", "place": "float", "x": 40, "y": 60 }),
    );
    ok(
        &app,
        &turn,
        "set_pane",
        json!({ "pane": "agent", "place": "bottom", "height": 300 }),
    );
    let step = ok(
        &app,
        &turn,
        "set_pane",
        json!({ "pane": "bookmarks", "place": "left", "near": "agent", "how": "tabs" }),
    );
    assert_eq!(
        step.step.unwrap().text,
        "Put the bookmarks and agent panes together as tabs"
    );
    err(
        &app,
        &turn,
        "set_pane",
        json!({ "pane": "sync", "place": "left", "near": "selection", "how": "before" }),
    );
    let described = ok(&app, &turn, "describe_workspace", json!({})).text;
    assert!(
        described.contains("pane bookmarks: bottom, tabs with agent (in front)")
            && described.contains("pane agent: bottom, tabs with bookmarks\n")
            && described.contains("bottom edge height: 300"),
        "{described}"
    );
    ok(&app, &turn, "split_view", json!({ "view": "model" }));
    // Buttons are known once the window lists them.
    assert!(
        ok(&app, &turn, "list_commands", json!({}))
            .text
            .contains("hasn't listed")
    );
    app.lock()
        .unwrap()
        .handle(Request::SetCommands {
            commands: vec![charted_core::workspace::CommandInfo {
                id: "align-left".into(),
                label: "Align left".into(),
                place: "report toolbar".into(),
                uses: 0,
            }],
        })
        .unwrap();
    assert!(
        ok(&app, &turn, "list_commands", json!({}))
            .text
            .contains("align-left \"Align left\" in the report toolbar: used 0 times")
    );
    let no = Fake {
        allow: false,
        ..Fake::new("l")
    };
    err(&app, &no, "hide_commands", json!({ "ids": ["align-left"] }));
    ok(
        &app,
        &turn,
        "hide_commands",
        json!({ "ids": ["align-left"] }),
    );
    let described = ok(&app, &turn, "describe_workspace", json!({})).text;
    assert!(
        described.contains("pane fields: float")
            && described.contains("second view: model")
            && described.contains("hidden buttons: align-left"),
        "{described}"
    );
    // The request's layout changes undo in one step.
    let mut a = app.lock().unwrap();
    a.handle(Request::UndoLayout).unwrap();
    assert_eq!(a.layouts().workspace.active().layout, before);
    drop(a);
    ok(
        &app,
        &turn,
        "profile",
        json!({ "action": "switch", "name": "Two report pages" }),
    );
    ok(
        &app,
        &turn,
        "profile",
        json!({ "action": "create", "name": "Mine" }),
    );
    assert_eq!(
        app.lock().unwrap().layouts().workspace.active().name,
        "Mine"
    );
}

#[test]
fn report_wide_formatting_is_one_step_and_skips_what_a_type_lacks() {
    let (_d, app) = sample();
    let turn = Fake::new("f1");
    ok(
        &app,
        &turn,
        "page",
        json!({ "action": "add", "name": "Fmt" }),
    );
    ok(
        &app,
        &turn,
        "add_visual",
        json!({ "page": "Fmt", "type": "columnChart", "title": "Sales By Region YoY",
                "fields": { "category": ["'Store'[Region]"], "values": ["[Total Sales]"] } }),
    );
    ok(
        &app,
        &turn,
        "add_visual",
        json!({ "page": "Fmt", "type": "slicer", "fields": { "field": ["'Store'[Region]"] } }),
    );
    let o = ok(
        &app,
        &turn,
        "format_visuals",
        json!({ "page": "Fmt", "title_case": "sentence", "format": { "title": { "fontSize": 14 }, "dataLabels": { "show": true } } }),
    );
    assert!(o.text.starts_with("Formatted 2 visuals."), "{}", o.text);
    assert!(o.text.contains("slicer has no dataLabels"), "{}", o.text);
    let m = model(&app);
    let p = m
        .report
        .pages
        .iter()
        .find(|p| p.settings.name == "Fmt")
        .unwrap();
    let chart = p
        .visuals
        .iter()
        .find(|v| v.visual_type == "columnChart")
        .unwrap();
    assert_eq!(chart.objects["title"]["text"], "Sales by region YoY");
    assert_eq!(chart.objects["title"]["fontSize"], 14);
    assert_eq!(chart.objects["dataLabels"]["show"], true);
    // Nothing left to change is an error, so the agent doesn't think it did something.
    err(
        &app,
        &turn,
        "format_visuals",
        json!({ "page": "Fmt", "title_case": "sentence", "format": { "title": { "fontSize": 14 } } }),
    );
}

#[test]
fn remember_adds_to_the_projects_instructions_when_the_user_agrees() {
    let (_d, app) = sample();
    let dir = app.lock().unwrap().session().unwrap().project.dir.clone();
    let turn = Fake::new("r1");
    ok(
        &app,
        &turn,
        "remember",
        json!({ "instruction": "Always use the Date table" }),
    );
    assert_eq!(
        charted_agent::settings::instructions(&dir),
        "- Always use the Date table\n"
    );
    assert!(turn.asked.lock().unwrap()[0].contains("Always use the Date table"));
    let no = Fake {
        allow: false,
        ..Fake::new("r2")
    };
    err(
        &app,
        &no,
        "remember",
        json!({ "instruction": "Titles in capitals" }),
    );
    assert!(!charted_agent::settings::instructions(&dir).contains("capitals"));
}

#[test]
fn a_slicer_is_named_in_its_header_and_layers_can_be_moved() {
    let (_d, app) = sample();
    let turn = Fake::new("s1");
    ok(
        &app,
        &turn,
        "page",
        json!({ "action": "add", "name": "Layers" }),
    );
    ok(
        &app,
        &turn,
        "add_visual",
        json!({ "page": "Layers", "type": "slicer", "title": "Store", "fields": { "field": ["'Store'[Region]"] } }),
    );
    ok(
        &app,
        &turn,
        "add_visual",
        json!({ "page": "Layers", "type": "card", "title": "Sales", "fields": { "values": ["[Total Sales]"] } }),
    );
    let page = |app: &Mutex<App>| {
        model(app)
            .report
            .pages
            .into_iter()
            .find(|p| p.settings.name == "Layers")
            .unwrap()
    };
    let p = page(&app);
    let slicer = p
        .visuals
        .iter()
        .find(|v| v.visual_type == "slicer")
        .unwrap();
    // Only the header names it: a title as well would show "Store Store".
    assert_eq!(slicer.objects["header"]["text"], "Store");
    assert!(slicer.objects.get("title").is_none());
    let card = p.visuals.iter().find(|v| v.visual_type == "card").unwrap();
    assert!(card.position.z > slicer.position.z);
    ok(
        &app,
        &turn,
        "update_visual",
        json!({ "visual": "Store", "layer": "front" }),
    );
    let p = page(&app);
    let z = |ty: &str| {
        p.visuals
            .iter()
            .find(|v| v.visual_type == ty)
            .unwrap()
            .position
            .z
    };
    assert!(z("slicer") > z("card"));
    let o = ok(&app, &turn, "describe_report", json!({ "page": "Layers" }));
    assert!(o.text.contains("layer "), "{}", o.text);
    // Arranging keeps slicers on top, so their dropdowns open over the cards.
    ok(
        &app,
        &turn,
        "update_visual",
        json!({ "visual": "Store", "layer": "back" }),
    );
    ok(&app, &turn, "arrange_page", json!({ "page": "Layers" }));
    let p = page(&app);
    // Its short band fits a dropdown, not a list.
    let slicer = p
        .visuals
        .iter()
        .find(|v| v.visual_type == "slicer")
        .unwrap();
    assert_eq!(slicer.objects["slicer"]["style"], "dropdown");
    let z = |ty: &str| {
        p.visuals
            .iter()
            .find(|v| v.visual_type == ty)
            .unwrap()
            .position
            .z
    };
    assert!(z("slicer") > z("card"));
}

#[test]
fn fonts_for_the_report_and_for_one_visual() {
    let (_d, app) = sample();
    let turn = Fake::new("f1");
    let o = ok(&app, &turn, "list_visual_types", json!({}));
    assert!(o.text.contains("Playfair Display"), "{}", o.text);
    // Following the desktop, fonts alone keep its colours.
    ok(&app, &turn, "set_theme", json!({ "builtin": "desktop" }));
    ok(
        &app,
        &turn,
        "set_theme",
        json!({ "fonts": { "title": "Helvetica", "label": "Inter" } }),
    );
    let t = model(&app).report.theme.unwrap();
    assert_eq!(t.json["followDesktop"], true);
    assert_eq!(t.json["textClasses"]["title"]["fontFace"], "Helvetica");
    assert_eq!(t.json["textClasses"]["label"]["fontFace"], "Inter");
    err(
        &app,
        &turn,
        "set_theme",
        json!({ "fonts": { "body": "Inter" } }),
    );
    ok(
        &app,
        &turn,
        "page",
        json!({ "action": "add", "name": "Fonts" }),
    );
    ok(
        &app,
        &turn,
        "add_visual",
        json!({ "page": "Fonts", "type": "textbox", "format": { "text": { "content": "# Overview", "fontFamily": "Lora" } } }),
    );
}

/// Power Query drafts change steps only: the agent can't name a new file or address for
/// charted to read, and a custom column can't run SQL.
#[test]
fn drafts_cannot_reach_files_or_the_web() {
    let (dir, app) = sample();
    let turn = Fake::new("t");
    let secret = dir.path().join("secret.csv");
    std::fs::write(&secret, "x\ns3cret-value\n").unwrap();
    let secret = secret.display().to_string().replace('\\', "/");
    let sources = |q: &[charted_compiler::steps::Query]| {
        q.iter().map(|q| q.source.clone()).collect::<Vec<_>>()
    };
    let before = app
        .lock()
        .unwrap()
        .session()
        .unwrap()
        .project
        .queries
        .clone();

    // A "source" beside the step is ignored; a step has no place for one.
    ok(
        &app,
        &turn,
        "draft_query",
        json!({ "action": "add_step", "query": "Store", "source": { "kind": "json", "path": secret },
            "step": { "op": "removeTopRows", "count": 0, "source": { "kind": "json", "path": secret } } }),
    );
    assert_eq!(sources(&turn.draft().unwrap()), sources(&before));

    // A formula that once put one argument's text into the SQL as SQL, and so could
    // read any file (without anyone applying the draft).
    let payload = format!("|| (SELECT x FROM \"{secret}\") ||");
    let formula = format!(
        "Text.Replace(\"{}\", \"SELECT\", \"$1\")",
        payload.replace('"', "\"\"")
    );
    ok(
        &app,
        &turn,
        "draft_query",
        json!({ "action": "add_step", "query": "Store", "step": { "op": "customColumn", "name": "c", "formula": formula } }),
    );
    let queries = turn.draft().unwrap();
    let query = queries.iter().find(|q| q.name == "Store").unwrap().clone();
    let job = app
        .lock()
        .unwrap()
        .data_job(charted_core::DataRequest::QueryPreview {
            upto: query.steps.len(),
            query,
            queries: queries.clone(),
            limit: 5,
        })
        .unwrap();
    let rows = String::from_utf8_lossy(&job.run().unwrap()).into_owned();
    // The text stays text: the file's value is nowhere in the rows.
    assert!(rows.contains("x FROM"), "the formula ran");
    assert!(!rows.contains("s3cret-value"), "the file was read");
}

/// A calculated column has the type its expression gives, so its numbers can be summed.
#[test]
fn a_calculated_column_has_the_type_of_its_expression() {
    let (_dir, app) = sample();
    let turn = Fake::new("t");
    for (name, expression, data_type) in [
        ("Margin", "Sales[Amount] - Sales[Cost]", DataType::Double),
        ("Big", "Sales[Amount] > 100", DataType::Boolean),
        ("Code", "\"A\" & Sales[Quantity]", DataType::String),
    ] {
        ok(
            &app,
            &turn,
            "column",
            json!({ "action": "add_calculated", "table": "Sales", "name": name, "expression": expression }),
        );
        let m = model(&app);
        let c = m.table_by_name("Sales").unwrap().column_by_name(name);
        assert_eq!(c.unwrap().data_type, data_type, "{name}");
    }
    ok(
        &app,
        &turn,
        "query_fields",
        json!({ "values": ["SUM('Sales'[Margin])"], "group_by": ["'Date'[Year]"] }),
    );
}

/// "Make it Pine" is the report's theme; the look of charted itself is the app theme,
/// which is the user's and not the project's.
#[test]
fn named_themes_for_the_report_and_the_app() {
    let (_d, app) = sample();
    let turn = Fake::new("th");
    let listed = ok(&app, &turn, "list_visual_types", json!({})).text;
    for name in [
        "Pine",
        "Evergreen",
        "Harbor",
        "Paper",
        "Graphite",
        "Ember",
        "Orchid",
        "Clay",
        "Lagoon",
        "Blush",
        "Honey",
        "Ink",
        "Midnight",
        "Plum",
        "Carbon",
        "Classic",
    ] {
        assert!(listed.contains(name), "{name} is listed: {listed}");
    }
    assert!(
        ok(&app, &turn, "describe_report", json!({}))
            .text
            .contains("theme: follows the app's theme")
    );
    // A named theme pins the report to it, as plain Power BI theme JSON.
    let o = ok(&app, &turn, "set_theme", json!({ "builtin": "pine" }));
    assert_eq!(o.step.as_ref().unwrap().args, ["Pine"]);
    let t = model(&app).report.theme.unwrap();
    assert_eq!(t.name, "Pine");
    assert_eq!(t.json["background"], "#fcfdf8");
    assert_eq!(t.json["tableAccent"], "#1b5e3a");
    assert_eq!(t.json["dataColors"].as_array().unwrap().len(), 8);
    ok(&app, &turn, "set_theme", json!({ "builtin": "Harbor" }));
    assert_eq!(model(&app).report.theme.unwrap().name, "Harbor");
    assert!(
        ok(&app, &turn, "describe_report", json!({}))
            .text
            .contains("theme: Harbor")
    );
    // "app" follows charted's own theme again.
    ok(&app, &turn, "set_theme", json!({ "builtin": "app" }));
    assert!(model(&app).report.theme.is_none());
    let e = err(&app, &turn, "set_theme", json!({ "builtin": "Neon" }));
    assert!(e.contains("Evergreen") && e.contains("Nightfall"), "{e}");

    // The app theme: charted itself, for this user.
    let o = ok(
        &app,
        &turn,
        "set_app_theme",
        json!({ "theme": "Evergreen" }),
    );
    assert_eq!(o.step.as_ref().unwrap().op, "Set charted's theme to %1");
    assert_eq!(app.lock().unwrap().app_theme(), Some("evergreen"));
    assert!(
        model(&app).report.theme.is_none(),
        "the project isn't touched"
    );
    assert!(
        ok(&app, &turn, "describe_workspace", json!({}))
            .text
            .contains("app theme: evergreen")
    );
    let e = err(&app, &turn, "set_app_theme", json!({ "theme": "Neon" }));
    assert!(
        e.contains("no app theme neon") && e.contains("harbor"),
        "{e}"
    );
    ok(&app, &turn, "set_app_theme", json!({ "theme": "default" }));
    assert_eq!(app.lock().unwrap().app_theme(), None);
}

#[test]
fn power_query_kept_from_power_bi_is_shown_and_takes_no_steps() {
    let dir = tempfile::tempdir().unwrap();
    let contoso = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures/Contoso/Contoso.pbip");
    let (project, _) = charted_core::pbimport::import(&contoso, &dir.path().join("p")).unwrap();
    let mut app = App::new(dir.path().join("state"));
    app.handle(Request::OpenProject {
        path: project.display().to_string(),
    })
    .unwrap();
    // A function charted keeps gives no table at all.
    let mut queries = app.session().unwrap().project.queries.clone();
    let mut function = queries
        .iter()
        .find(|q| q.name == "Targets")
        .unwrap()
        .clone();
    function.id = "clean".into();
    function.name = "Clean".into();
    function.table = "clean".into();
    function.no_load = true;
    function.source = charted_compiler::steps::Source::PowerQuery {
        m: "(a) => a".into(),
        snapshot: None,
        columns: vec![],
        partitions: vec![],
    };
    queries.push(function);
    let app = Mutex::new(app);
    let turn = Fake::new("kept");
    turn.set_draft(Some(queries)).unwrap();

    let list = ok(&app, &turn, "describe_queries", json!({})).text;
    assert!(list.contains("charted can't run it"), "{list}");
    assert!(!list.contains("Sql.Database"), "{list}");
    // Without data access only that it is there: rows can be written in it.
    let hidden = ok(&app, &turn, "describe_queries", json!({ "query": "Clean" })).text;
    assert!(
        !hidden.contains("(a) => a") && hidden.contains("data access is off"),
        "{hidden}"
    );
    let turn = Fake { data: true, ..turn };
    let one = ok(
        &app,
        &turn,
        "describe_queries",
        json!({ "query": "Targets" }),
    )
    .text;
    assert!(
        one.contains("Sql.Database") && one.contains("Region"),
        "{one}"
    );
    let f = ok(&app, &turn, "describe_queries", json!({ "query": "Clean" })).text;
    assert!(f.contains("(a) => a"), "{f}");

    let e = err(
        &app,
        &turn,
        "draft_query",
        json!({ "action": "add_step", "query": "Targets", "step": { "op": "removeColumns", "columns": ["Region"] } }),
    );
    assert!(e.contains("Targets"), "{e}");
}

#[test]
fn an_agent_starts_from_a_schema() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().join("state"));
    app.handle(Request::NewProject {
        name: "P".into(),
        dir: Some(dir.path().display().to_string()),
    })
    .unwrap();
    let app = Mutex::new(app);
    let turn = Fake::new("g");
    let text = "CREATE TABLE product (product_id int PRIMARY KEY, category varchar(20));\n\
                CREATE TABLE sales (sale_id int PRIMARY KEY, product_id int, sold_on date, amount decimal(9,2));\n\
                nonsense;";
    let args = |action: &str| json!({ "action": action, "text": text });

    // Checking says what was read, what was guessed and what wasn't read, and where.
    let o = ok(&app, &turn, "start_from_schema", args("check"));
    assert!(o.step.is_none());
    for part in [
        "table product: product_id Int64 key, category String",
        "relationship sales.product_id -> product.product_id (suggested by the names)",
        "problem, line 3: charted can't read \"nonsense\"",
    ] {
        assert!(o.text.contains(part), "{}", o.text);
    }
    assert!(model(&app).tables.is_empty());

    let o = ok(&app, &turn, "start_from_schema", args("create"));
    assert_eq!(
        o.step.unwrap().text,
        "Made tables with made-up rows: product, sales"
    );
    assert_eq!(turn.changes.load(Ordering::Relaxed), 1);
    // Names and counts, never a row: data access is off.
    assert!(!o.text.contains("Outerwear"), "{}", o.text);
    assert!(
        err(&app, &turn, "sample_rows", json!({ "table": "sales" })).contains("needs data access")
    );
    let described = ok(&app, &turn, "describe_model", json!({})).text;
    assert!(described.contains("made-up rows"), "{described}");

    // The new project's empty page becomes the report's first, instead of staying before it.
    let o = ok(
        &app,
        &turn,
        "page",
        json!({ "action": "add", "name": "Sales" }),
    );
    assert!(o.text.contains("now \"Sales\""), "{}", o.text);
    // Several can be added before the first is filled.
    ok(
        &app,
        &turn,
        "page",
        json!({ "action": "add", "name": "Page 1" }),
    );
    let pages: Vec<String> = (app.lock().unwrap().session().unwrap())
        .project
        .model
        .report
        .pages
        .iter()
        .map(|p| p.settings.name.clone())
        .collect();
    assert_eq!(pages, ["Sales", "Page 1"]);

    // The rows draw: totals by category, as for any table.
    let o = ok(
        &app,
        &turn,
        "query_fields",
        json!({ "group_by": ["'product'[category]"], "values": ["SUM('sales'[amount])"] }),
    );
    assert!(o.text.contains("Outerwear"), "{}", o.text);

    // Only into an empty project: loading clears the undo history.
    let e = err(&app, &turn, "start_from_schema", args("create"));
    assert!(e.contains("already has tables"), "{e}");
}

/// Filter values as a model writes them: numbers, true or false and dates as well as text.
#[test]
fn filter_values_may_be_numbers_booleans_and_dates() {
    let (_dir, app) = sample();
    let turn = Fake::new("filters");
    ok(
        &app,
        &turn,
        "add_visual",
        json!({ "page": "Page 1", "type": "card", "title": "Checked", "fields": { "values": ["[Total Sales]"] } }),
    );
    let shown = || ok(&app, &turn, "query_visual", json!({ "visual": "Checked" })).text;
    let whole = shown();
    let with = |field: &str, filter: Value| {
        ok(
            &app,
            &turn,
            "set_filter",
            json!({ "scope": "visual", "target": "Checked", "field": field, "filter": filter }),
        );
        let text = shown();
        ok(
            &app,
            &turn,
            "set_filter",
            json!({ "scope": "visual", "target": "Checked", "field": field, "filter": null }),
        );
        text
    };
    let basic = |values: Value| json!({ "kind": "basic", "values": values });
    // Each way of writing it filters, and to the same rows as the text that always worked.
    for (field, text, ways) in [
        (
            "'Date'[Year]",
            json!(["2025"]),
            vec![
                json!([2025]),
                json!([2025.0]),
                json!([" 2025 "]),
                json!(2025),
                json!("2025"),
            ],
        ),
        (
            "'Date'[IsWeekend]",
            json!(["true"]),
            vec![json!([true]), json!(["TRUE"]), json!(true)],
        ),
        (
            "'Date'[Date]",
            json!(["2025-03-01"]),
            vec![
                json!(["2025-03-01T00:00:00"]),
                json!(["2025-03-01T00:00:00Z"]),
                json!("2025-03-01"),
            ],
        ),
        (
            "'Date'[Year]",
            json!(["2024", "2025"]),
            vec![json!([2024, 2025]), json!([2024, "2025"])],
        ),
        (
            "'Product'[Category]",
            json!(["Camping"]),
            vec![json!("Camping")],
        ),
    ] {
        let expected = with(field, basic(text));
        assert_ne!(expected, whole, "{field}");
        for way in ways {
            assert_eq!(with(field, basic(way.clone())), expected, "{field} {way}");
        }
    }
    // Text columns take a number for what it looks like, and blanks stay blanks.
    with("'Store'[StoreCode]", basic(json!([7, null])));

    // Conditions: numbers, a range, and a part of the text.
    let condition = |c: Value| json!({ "kind": "advanced", "conditions": [c] });
    let year = with("'Date'[Year]", basic(json!([2025])));
    for c in [
        json!({ "op": "equals", "value": 2025 }),
        json!({ "op": "between", "value": 2025, "value2": 2025.0 }),
        json!({ "op": "greaterOrEqual", "value": "2025" }),
        json!({ "op": "endsWith", "value": 25 }),
    ] {
        assert_eq!(with("'Date'[Year]", condition(c.clone())), year, "{c}");
    }

    // A decimal number has more than one text (2.5, 2.5000): it is compared as a number.
    let priced = with(
        "'Product'[ListPrice]",
        condition(json!({ "op": "greater", "value": 20.5 })),
    );
    assert_ne!(priced, whole);
    ok(
        &app,
        &turn,
        "set_filter",
        json!({ "scope": "visual", "target": "Checked", "field": "'Product'[ListPrice]", "filter": basic(json!([19.99, 24.5])) }),
    );
    let m = model(&app);
    let checked = m
        .report
        .pages
        .iter()
        .flat_map(|p| &p.visuals)
        .find(|v| v.visual_type == "card" && !v.filters.is_empty())
        .unwrap();
    let filter = &checked.filters[0].filter;
    assert_eq!(
        serde_json::to_value(filter).unwrap(),
        json!({ "kind": "advanced", "or": true, "conditions": [
            { "op": "equals", "value": "19.99", "value2": null },
            { "op": "equals", "value": "24.5", "value2": null }
        ] })
    );
}

/// A value the column can't have is refused in words that say what it can.
#[test]
fn a_filter_value_of_the_wrong_kind_says_what_the_column_holds() {
    let (_dir, app) = sample();
    let turn = Fake::new("filters");
    let refused = |field: &str, filter: Value| {
        err(
            &app,
            &turn,
            "set_filter",
            json!({ "scope": "report", "field": field, "filter": filter }),
        )
    };
    let basic = |values: Value| json!({ "kind": "basic", "values": values });
    for (field, values, says) in [
        (
            "'Date'[Year]",
            json!(["Europe"]),
            "holds whole numbers, such as 2025: \"Europe\" isn't there",
        ),
        ("'Date'[Year]", json!([2025.5]), "holds whole numbers"),
        (
            "'Date'[IsWeekend]",
            json!([1]),
            "holds true or false: 1 isn't there",
        ),
        (
            "'Date'[Date]",
            json!([2025]),
            "holds dates, written \"2025-01-31\"",
        ),
        ("'Date'[Date]", json!(["31/01/2025"]), "holds dates"),
        ("'Date'[Date]", json!(["2025-13-01"]), "holds dates"),
        (
            "'Product'[ListPrice]",
            json!(["cheap"]),
            "holds numbers, such as 12.5",
        ),
        (
            "'Product'[ListPrice]",
            json!([1, 2, 3]),
            "one or two values, or give a range",
        ),
        (
            "'Product'[Category]",
            json!([{ "name": "Camping" }]),
            "a filter's values are text, numbers, true or false, dates",
        ),
    ] {
        let text = refused(field, basic(values));
        assert!(text.contains(says), "{field}: {text}");
    }
    let text = refused("'Date'[Year]", json!({ "kind": "basic" }));
    assert!(text.contains("a basic filter lists its values"), "{text}");
    let text = refused(
        "'Date'[Year]",
        json!({ "kind": "advanced", "conditions": [{ "op": "less", "value": "soon" }] }),
    );
    assert!(text.contains("holds whole numbers"), "{text}");
}

/// Rows of someone's data leave the computer in a template only when a person says so in
/// the app or at a terminal: no tool makes one, or any other file.
#[test]
fn no_tool_exports() {
    for t in charted_agent::tools::list() {
        let all = format!("{} {}", t.name, t.input_schema).to_lowercase();
        for word in ["export", "pbit", "real_rows", "realrows"] {
            assert!(!all.contains(word), "{} takes {word}", t.name);
        }
    }
}

/// Rows written inside a kept Power Query are rows: they need data access.
#[test]
fn rows_inside_a_kept_power_query_need_data_access() {
    let (_d, app) = sample();
    let mut queries = app
        .lock()
        .unwrap()
        .session()
        .unwrap()
        .project
        .queries
        .clone();
    let mut kept = queries[0].clone();
    kept.id = "contacts".into();
    kept.name = "Contacts".into();
    kept.table = "contacts".into();
    kept.no_load = true;
    kept.steps = vec![];
    kept.source = charted_compiler::steps::Source::PowerQuery {
        m: "let Source = #table({\"Name\"}, {{\"Ada Example\"}, {\"Bea Example\"}}), Kept = Table.Buffer(Source) in Kept".into(),
        snapshot: None,
        columns: vec![],
        partitions: vec![],
    };
    queries.push(kept);
    let mut turn = Fake::new("kept");
    turn.set_draft(Some(queries)).unwrap();
    let ask = |turn: &Fake| {
        ok(
            &app,
            turn,
            "describe_queries",
            json!({ "query": "Contacts" }),
        )
        .text
    };
    let off = ask(&turn);
    assert!(
        !off.contains("Ada Example") && !off.contains("Bea Example"),
        "{off}"
    );
    turn.data = true;
    assert!(ask(&turn).contains("Ada Example"));
}

/// A formula that joins a column's values gives a list of them, not a total. One text can
/// hold them all, so the limit on rows doesn't help.
#[test]
fn a_measure_that_lists_values_needs_data_access() {
    let (_d, app) = sample();
    let turn = Fake::new("list");
    let add = |name: &str, expression: &str| {
        let args =
            json!({ "action": "add", "table": "Customer", "name": name, "expression": expression });
        ok(&app, &turn, "measure", args);
    };
    add(
        "Roster",
        "CONCATENATEX ( TOPN ( 60, Customer, Customer[CustomerKey], ASC ), Customer[Customer], \"; \" )",
    );
    add("Indirect", "\"All: \" & [Roster]");
    add(
        "Best",
        "MAXX ( TOPN ( 1, Customer, Customer[CustomerKey], ASC ), Customer[Customer] )",
    );
    ok(
        &app,
        &turn,
        "column",
        json!({ "action": "add_calculated", "table": "Customer", "name": "Everyone",
        "expression": "CONCATENATEX ( ALL ( Customer[Country] ), Customer[Country], \", \" )" }),
    );
    let ask = |turn: &Fake, args: Value| tools::call(&app, turn, "query_fields", &args);
    for args in [
        json!({ "values": ["[Roster]"] }),
        json!({ "values": ["[Indirect]"] }),
        json!({ "values": ["[Total Sales]"], "group_by": ["Customer[Everyone]"] }),
    ] {
        let o = ask(&turn, args.clone());
        assert!(
            o.is_error && o.text.contains("data access is off"),
            "{args}: {}",
            o.text
        );
        assert!(!o.text.contains("Northworth"), "{}", o.text);
    }
    // Totals, labels and a single value are what they were.
    for args in [
        json!({ "values": ["[Total Sales]", "[Best]"] }),
        json!({ "values": ["[Total Sales]"], "group_by": ["Customer[Country]"] }),
    ] {
        ok(&app, &turn, "query_fields", args);
    }
    // The same through a visual that shows it.
    ok(
        &app,
        &turn,
        "page",
        json!({ "action": "add", "name": "Lists" }),
    );
    let v = tools::call(
        &app,
        &turn,
        "add_visual",
        &json!({ "page": "Lists", "type": "card", "title": "Names", "fields": { "values": ["[Indirect]"] } }),
    );
    println!("{}", v.text);
    let o = tools::call(&app, &turn, "query_visual", &json!({ "visual": "Names" }));
    assert!(
        o.is_error && o.text.contains("data access is off"),
        "{}",
        o.text
    );
    let turn = Fake {
        data: true,
        ..Fake::new("on")
    };
    assert!(!ask(&turn, json!({ "values": ["[Roster]"] })).is_error);
}

/// "Let the agent see data" turned off while a tool that shows values looks: no answer.
#[test]
fn an_answer_is_not_given_once_data_access_is_off() {
    struct Revoked(AtomicUsize);
    impl Turn for Revoked {
        fn group(&self) -> &str {
            "g"
        }
        fn label(&self) -> &str {
            "l"
        }
        /// On when the call begins and when the tool asks, off after that.
        fn data(&self) -> bool {
            self.0.fetch_add(1, Ordering::SeqCst) < 2
        }
        fn confirm(&self, _: &str) -> bool {
            false
        }
        fn changed(&self, _: &AppState) {}
        fn draft(&self) -> Option<Vec<charted_compiler::steps::Query>> {
            None
        }
        fn set_draft(&self, _: Option<Vec<charted_compiler::steps::Query>>) -> Result<(), String> {
            Ok(())
        }
    }
    let (_d, app) = sample();
    let args = json!({ "group_by": ["'Product'[Category]"] });
    let on = Fake {
        data: true,
        ..Fake::new("on")
    };
    let given = tools::call(&app, &on, "query_fields", &args);
    assert!(!given.is_error, "{}", given.text);
    let o = tools::call(&app, &Revoked(AtomicUsize::new(0)), "query_fields", &args);
    assert!(
        o.is_error && o.text.contains("turned data access off"),
        "{}",
        o.text
    );
}

/// With data access off, a picture a measure writes is said to draw or not, and never what
/// is in it: a line lists a value for every month. Without that the agent can't check its
/// own work, as it may not look at the page either.
#[test]
fn a_picture_is_checked_and_not_read_without_data_access() {
    let (_d, app) = sample();
    let turn = Fake::new("pictures");
    let add = |name: &str, expression: &str, more: Value| {
        let mut args =
            json!({ "action": "add", "table": "Sales", "name": name, "expression": expression });
        for (k, v) in more.as_object().unwrap() {
            args[k] = v.clone();
        }
        ok(&app, &turn, "measure", args);
    };
    let category = |name: &str| {
        let app = app.lock().unwrap();
        let m = &app.session().unwrap().project.model;
        let mut all = m.tables.iter().flat_map(|t| &t.measures);
        let me = all.find(|x| x.name == name).unwrap();
        me.data_category().map(str::to_string)
    };
    // The quick measures' own pictures, which charted's users make without an agent.
    let made: std::collections::BTreeMap<String, String> =
        serde_json::from_str(include_str!("../../core/tests/picture-measures.json")).unwrap();
    add("Total", "SUM ( Sales[Amount] )", json!({}));
    add("Goal", "[Total] * 2", json!({}));
    for (name, dax) in &made {
        // A formula that writes a picture is one without being told.
        add(name, dax, json!({}));
        assert_eq!(category(name).as_deref(), Some("ImageUrl"));
        let args = json!({ "values": [format!("[{name}]")], "group_by": ["Product[Category]"] });
        let text = ok(&app, &turn, "query_fields", args).text;
        assert_eq!(text.matches("picture: draws").count(), 6, "{name}: {text}");
        assert!(!text.contains("svg"), "{text}");
    }

    // A list called a picture is still a list, and isn't given, here or through a visual.
    add(
        "Roster",
        "CONCATENATEX ( TOPN ( 60, Customer, Customer[CustomerKey], ASC ), Customer[Customer], \"; \" )",
        json!({ "data_category": "ImageUrl" }),
    );
    add(
        "Broken",
        "\"data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 9'><text>\" & [Roster] & \"</svg>\"",
        json!({}),
    );
    ok(
        &app,
        &turn,
        "page",
        json!({ "action": "add", "name": "Pictures" }),
    );
    ok(
        &app,
        &turn,
        "add_visual",
        json!({ "page": "Pictures", "type": "table", "title": "Drawn",
            "fields": { "columns": ["Product[Category]", "[Total]", "[sparkline]", "[Roster]", "[Broken]"] } }),
    );
    let seen = ok(&app, &turn, "query_visual", json!({ "visual": "Drawn" })).text;
    let by_field = ok(
        &app,
        &turn,
        "query_fields",
        json!({ "values": ["[Roster]", "[Broken]"] }),
    )
    .text;
    for text in [&seen, &by_field] {
        assert!(text.contains("doesn't start with data:image/"), "{text}");
        assert!(text.contains("not well-formed XML"), "{text}");
        assert!(!text.contains("Northworth"), "{text}");
    }
    assert!(
        seen.contains("picture: draws") && seen.contains("Camping"),
        "{seen}"
    );

    // What uses a picture's text isn't a picture, and is refused as before.
    add("Around", "\"All: \" & [Roster]", json!({}));
    assert_eq!(category("Around"), None);
    let o = tools::call(
        &app,
        &turn,
        "query_fields",
        &json!({ "values": ["[Around]"] }),
    );
    assert!(
        o.is_error && o.text.contains("data access is off"),
        "{}",
        o.text
    );

    // The category is taken off again like any other property.
    ok(
        &app,
        &turn,
        "measure",
        json!({ "action": "update", "name": "sparkline", "data_category": "" }),
    );
    assert_eq!(category("sparkline"), None);
    let o = tools::call(
        &app,
        &turn,
        "query_fields",
        &json!({ "values": ["[sparkline]"] }),
    );
    assert!(o.is_error, "{}", o.text);
}
