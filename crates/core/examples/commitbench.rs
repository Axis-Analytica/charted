//! Times committing a slicer selection of thousands of values, as the development
//! server handles it (request JSON in, state JSON out): `commitbench [VALUES] [RUNS]`.

use charted_core::{App, Request};
use charted_model::*;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let values: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(4000);
    let runs: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(5);
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = App::new(dir.path().join("state"));
    app.handle(Request::OpenSample {
        dir: Some(dir.path().join("p").display().to_string()),
    })
    .unwrap_or_else(|e| panic!("{}", e.message));
    let model = &app.session().expect("session").project.model;
    let page = model.report.pages[0].id.clone();
    let sales = model.table_by_name("Sales").expect("Sales");
    let field = Projection {
        field: FieldRef::Column {
            table: sales.id.clone(),
            column: sales
                .column_by_name("OrderNumber")
                .expect("column")
                .id
                .clone(),
        },
        aggregation: None,
        display_name: None,
    };
    let mut visual = Visual {
        id: "bench-slicer".into(),
        visual_type: "slicer".into(),
        position: Position {
            x: 0.0,
            y: 0.0,
            width: 300.0,
            height: 400.0,
            z: 0,
        },
        roles: [("field".to_string(), vec![field])].into_iter().collect(),
        filters: vec![],
        sort: None,
        objects: Default::default(),
        selection: None,
        drill: Vec::new(),
        hidden: false,
    };
    // One round trip as the development server makes it: parse, handle, serialise.
    let mut rpc = |label: &str, changes: Vec<Change>| {
        let text =
            serde_json::json!({ "type": "commit", "label": label, "changes": changes }).to_string();
        let t = Instant::now();
        let value: serde_json::Value = serde_json::from_str(&text).expect("json");
        let request: Request = serde_json::from_value(value).expect("request");
        let parsed = t.elapsed();
        let state = app
            .handle(request)
            .unwrap_or_else(|e| panic!("{}", e.message));
        let handled = t.elapsed();
        let reply =
            serde_json::json!({ "id": 1, "ok": serde_json::to_value(state).expect("state") })
                .to_string();
        let total = t.elapsed();
        (
            parsed,
            handled - parsed,
            total - handled,
            total,
            text.len(),
            reply.len(),
        )
    };
    rpc(
        "Add slicer",
        vec![Change::AddVisual {
            page: page.clone(),
            visual: visual.clone(),
            index: None,
        }],
    );
    println!(
        "{values} values, {runs} runs (ms: parse / handle / serialise = total; request and reply bytes)"
    );
    for label in ["Slicer selection", "Clear slicer"] {
        let mut best: Option<(std::time::Duration, String)> = None;
        for _ in 0..runs {
            let selected = Some(FilterKind::Basic {
                values: (0..values)
                    .map(|i| Some(format!("SO-{:06}", 77000 + i)))
                    .collect(),
                exclude: false,
            });
            // Each run starts from the other state, so both commits change the model.
            let (before, after) = if label == "Slicer selection" {
                (None, selected)
            } else {
                (selected, None)
            };
            visual.selection = before;
            rpc(
                "reset",
                vec![Change::UpdateVisual {
                    page: page.clone(),
                    visual: visual.clone(),
                }],
            );
            visual.selection = after;
            let (p, h, s, total, req, rep) = rpc(
                label,
                vec![Change::UpdateVisual {
                    page: page.clone(),
                    visual: visual.clone(),
                }],
            );
            let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
            let line = format!(
                "{label:17} {:7.1} / {:7.1} / {:7.1} = {:7.1}   {req} / {rep}",
                ms(p),
                ms(h),
                ms(s),
                ms(total)
            );
            if best.as_ref().is_none_or(|(b, _)| total < *b) {
                best = Some((total, line));
            }
        }
        println!("{}", best.expect("runs").1);
    }
}
