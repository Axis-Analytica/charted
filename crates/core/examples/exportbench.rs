//! Exports a table visual of every sales line and reads the file back:
//! `exportbench PROJECT csv|xlsx|parquet DIR`. Prints the time, the peak memory of the
//! process during the export (Linux) and whether the file agrees with the source.

use charted_core::api::{ExportFormat, ExportedFile};
use charted_core::{App, DataRequest, Request};
use charted_model::*;
use std::time::Instant;

fn status(key: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|l| {
            l.strip_prefix(key)?
                .trim_start_matches(':')
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
        .unwrap_or(0)
        / 1024
}

fn main() {
    let mut args = std::env::args().skip(1);
    let usage = "usage: exportbench PROJECT csv|xlsx|parquet DIR";
    let project = args.next().expect(usage);
    let kind = args.next().expect(usage);
    let dir = std::path::PathBuf::from(args.next().expect(usage));
    let format = match kind.as_str() {
        "csv" => ExportFormat::Csv,
        "xlsx" => ExportFormat::Excel,
        _ => ExportFormat::Parquet,
    };
    let state = dir.join("state");
    let mut app = App::new(state);
    app.handle(Request::OpenProject { path: project })
        .unwrap_or_else(|e| panic!("{}", e.message));
    let model = app.session().unwrap().project.model.clone();
    let t = model.table_by_name("Sales").expect("a Sales table");
    let column = |name: &str| Projection {
        field: FieldRef::Column {
            table: t.id.clone(),
            column: t.column_by_name(name).expect("column").id.clone(),
        },
        aggregation: None,
        display_name: None,
    };
    let sales = t.measures.iter().find(|m| m.name == "Total Sales").unwrap();
    let visual = Visual {
        id: "exportbench".into(),
        visual_type: "table".into(),
        position: Position {
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 300.0,
            z: 0,
        },
        roles: [(
            "values".to_string(),
            vec![
                column("OrderNumber"),
                column("LineNumber"),
                column("Channel"),
                Projection {
                    field: FieldRef::Measure {
                        table: t.id.clone(),
                        measure: sales.id.clone(),
                    },
                    aggregation: None,
                    display_name: None,
                },
            ],
        )]
        .into(),
        filters: vec![],
        sort: None,
        objects: Default::default(),
        selection: None,
        drill: vec![],
        hidden: false,
    };
    // The blank page: the designed one before it has a slicer.
    let page = model.report.pages.last().unwrap().id.clone();
    app.handle(Request::Commit {
        label: "bench".into(),
        changes: vec![Change::AddVisual {
            page,
            visual,
            index: None,
        }],
    })
    .unwrap_or_else(|e| panic!("{}", e.message));

    let path = dir.join(format!("export.{kind}"));
    let before = status("VmRSS");
    let start = Instant::now();
    let out = app
        .data(DataRequest::ExportVisual {
            visual: "exportbench".into(),
            path: path.display().to_string(),
            format,
            guard: true,
            filters: vec![],
            highlight: vec![],
            roles: vec![],
            tag: "bench".into(),
        })
        .unwrap_or_else(|e| panic!("{}", e.message));
    let took = start.elapsed().as_secs_f64();
    let out: ExportedFile = serde_json::from_slice(&out).unwrap();
    println!(
        "{kind}: {} rows, {} sheet(s), {took:.1} s, {} MB; memory {before} MB before, {} MB at most",
        out.rows,
        out.sheets,
        std::fs::metadata(&path).unwrap().len() / 1_000_000,
        status("VmHWM"),
    );

    let db = app.session().unwrap().database();
    let sums = "count(*) AS n, count(DISTINCT (o, l)) AS d, round(sum(s), 2) AS s";
    let show = |from: String| {
        db.json_rows(&format!("SELECT {sums} FROM ({from})"), None)
            .unwrap()
    };
    let source = show(format!(
        "SELECT \"OrderNumber\" AS o, \"LineNumber\" AS l, \"Amount\" AS s FROM \"{}\"",
        t.source
    ));
    println!("source: {}", source[0]);
    if format != ExportFormat::Excel {
        let read = if format == ExportFormat::Csv {
            "read_csv"
        } else {
            "read_parquet"
        };
        let file = show(format!(
            "SELECT \"OrderNumber\" AS o, \"LineNumber\" AS l, \"Total Sales\" AS s FROM {read}('{}')",
            path.display()
        ));
        println!("file:   {}", file[0]);
    }
}
