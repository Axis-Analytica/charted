//! A slicer holding thousands of chosen values, on the Harbor & Pine sample: the choice
//! filters the page, undoes in one step, and stays quick to commit.
//!
//! `timings` prints how long each part of the request path takes:
//!
//! ```sh
//! bin/heavy cargo test -p charted-core --test large_slicer -- --ignored --nocapture
//! bin/heavy cargo test --release -p charted-core --test large_slicer -- --ignored --nocapture
//! ```

use std::time::{Duration, Instant};

use arrow_ipc::reader::StreamReader;
use charted_core::{App, DataRequest, Request};
use charted_model::*;

fn request(id: &str) -> DataRequest {
    DataRequest::ReportVisual {
        visual: id.into(),
        totals: false,
        filters: vec![],
        highlight: vec![],
        tag: None,
        search: None,
        roles: vec![],
    }
}

/// A column of a visual's answer, as text.
fn column(app: &App, id: &str, name: &str) -> Vec<String> {
    let bytes = app
        .data(request(id))
        .unwrap_or_else(|e| panic!("{}", e.message));
    let reader = StreamReader::try_new(std::io::Cursor::new(bytes), None).unwrap();
    let mut out = Vec::new();
    for batch in reader {
        let batch = batch.unwrap();
        let i = batch.schema().index_of(name).unwrap();
        let f = arrow_cast::display::ArrayFormatter::try_new(batch.column(i), &Default::default())
            .unwrap();
        out.extend((0..batch.num_rows()).map(|r| f.value(r).to_string()));
    }
    out
}

fn visual(id: &str, kind: &str, role: &str, p: Projection) -> Visual {
    Visual {
        id: id.into(),
        visual_type: kind.into(),
        position: Position {
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 200.0,
            z: 0,
        },
        roles: [(role.to_string(), vec![p])].into(),
        filters: vec![],
        sort: None,
        objects: Default::default(),
        selection: None,
        drill: vec![],
        hidden: false,
    }
}

/// The sample with a page "L": a slicer of every order number and a card of Total Sales.
fn open() -> (tempfile::TempDir, App, Visual) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().join("state"));
    app.handle(Request::OpenSample {
        dir: Some(dir.path().join("p").display().to_string()),
    })
    .unwrap();
    let model = app.session().unwrap().project.model.clone();
    let sales = model.table_by_name("Sales").unwrap();
    let order = Projection {
        field: FieldRef::Column {
            table: sales.id.clone(),
            column: sales.column_by_name("OrderNumber").unwrap().id.clone(),
        },
        aggregation: None,
        display_name: None,
    };
    let (t, m) = model
        .tables
        .iter()
        .find_map(|t| {
            t.measures
                .iter()
                .find(|m| m.name == "Total Sales")
                .map(|m| (t, m))
        })
        .unwrap();
    let total = Projection {
        field: FieldRef::Measure {
            table: t.id.clone(),
            measure: m.id.clone(),
        },
        aggregation: None,
        display_name: None,
    };
    let slicer = visual("big-slicer", "slicer", "field", order);
    app.handle(Request::Commit {
        label: "page".into(),
        changes: vec![Change::AddPage {
            page: Page {
                id: "L".into(),
                settings: PageSettings::named("L"),
                visuals: vec![slicer.clone(), visual("big-card", "card", "values", total)],
            },
            index: None,
        }],
    })
    .unwrap_or_else(|e| panic!("{}", e.message));
    (dir, app, slicer)
}

fn choose(app: &mut App, slicer: &Visual, values: &[String]) -> Duration {
    let mut v = slicer.clone();
    v.selection = (!values.is_empty()).then(|| FilterKind::Basic {
        values: values.iter().cloned().map(Some).collect(),
        exclude: false,
    });
    let start = Instant::now();
    let state = app
        .handle(Request::Commit {
            label: "Slicer selection".into(),
            changes: vec![Change::UpdateVisual {
                page: "L".into(),
                visual: v,
            }],
        })
        .unwrap_or_else(|e| panic!("{}", e.message));
    // The server sends the state back as JSON.
    let json = serde_json::to_value(state).unwrap().to_string();
    assert!(!json.is_empty());
    start.elapsed()
}

fn card(app: &App) -> f64 {
    column(app, "big-card", "values:0")[0].parse().unwrap()
}

#[test]
fn thousands_of_chosen_values_filter_and_undo() {
    let (_dir, mut app, slicer) = open();
    let keys = column(&app, "big-slicer", "key:field:0");
    assert_eq!(keys.len(), 5000, "the slicer lists its first 5,000 values");
    let all = card(&app);

    let half: Vec<String> = keys.iter().step_by(2).cloned().collect();
    choose(&mut app, &slicer, &half);
    let some = card(&app);
    assert!(some > 0.0 && some < all, "{some} of {all}");
    // The other half is the rest of the listed orders.
    let rest: Vec<String> = keys.iter().skip(1).step_by(2).cloned().collect();
    choose(&mut app, &slicer, &rest);
    let other = card(&app);
    choose(&mut app, &slicer, &keys);
    let listed = card(&app);
    assert!(
        (some + other - listed).abs() < 0.01,
        "{some} + {other} vs {listed}"
    );

    // A short list is an IN list and a long one a JSON literal (over 100 values): the two
    // agree.
    choose(&mut app, &slicer, &keys[..100]);
    let short = card(&app);
    choose(&mut app, &slicer, &keys[100..201]);
    let long = card(&app);
    choose(&mut app, &slicer, &keys[..201]);
    let both = card(&app);
    assert!(short > 0.0 && long > 0.0);
    assert!(
        (short + long - both).abs() < 0.01,
        "{short} + {long} vs {both}"
    );
    for _ in 0..3 {
        app.handle(Request::Undo).unwrap();
    }
    assert!((card(&app) - listed).abs() < 0.01);

    // One step each.
    app.handle(Request::Undo).unwrap();
    assert!((card(&app) - other).abs() < 0.01);
    app.handle(Request::Undo).unwrap();
    app.handle(Request::Undo).unwrap();
    assert!((card(&app) - all).abs() < 0.01);
    app.handle(Request::Redo).unwrap();
    assert!((card(&app) - some).abs() < 0.01);
}

#[test]
#[ignore = "prints timings; run with --nocapture"]
fn timings() {
    let (_dir, mut app, slicer) = open();
    let keys = column(&app, "big-slicer", "key:field:0");
    let timed = |app: &App, id: &str| {
        let start = Instant::now();
        app.data(request(id))
            .unwrap_or_else(|e| panic!("{}", e.message));
        start.elapsed()
    };
    println!(
        "{} build",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    );
    println!("values  commit+state  card query  slicer query  clear+state");
    for n in [1, 100, 1000, 2500, 5000] {
        let commit = choose(&mut app, &slicer, &keys[..n]);
        let card = timed(&app, "big-card");
        let list = timed(&app, "big-slicer");
        let clear = choose(&mut app, &slicer, &[]);
        println!("{n:>6}  {commit:>12.1?}  {card:>10.1?}  {list:>12.1?}  {clear:>11.1?}");
    }
    // A long session: every commit so far is in the undo history.
    for _ in 0..20 {
        choose(&mut app, &slicer, &keys);
        choose(&mut app, &slicer, &[]);
    }
    let commit = choose(&mut app, &slicer, &keys);
    let clear = choose(&mut app, &slicer, &[]);
    println!("after 40 more commits of 5,000: commit {commit:.1?}, clear {clear:.1?}");
}
