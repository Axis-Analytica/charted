//! Times what writes a project: `savebench DIR [times]`. Makes the sample in `DIR` with a
//! large report (400 visuals), then saves, exports, imports and bundles it, each `times`
//! times, and prints the slowest and the middle time, with the files written, their size
//! and the flushes asked of the disk. `DIR` decides which disk is measured.

use charted_core::{App, Request};
use charted_model::Change;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const PAGES: usize = 10;
const VISUALS: usize = 40;

/// Files under `dir` changed since `since`, outside the cache, and their bytes.
fn written(dir: &Path, since: SystemTime) -> (usize, u64) {
    let mut out = (0, 0);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        if e.file_name() == ".cache" {
            continue;
        }
        if m.is_dir() {
            let (n, b) = written(&e.path(), since);
            out = (out.0 + n, out.1 + b);
        } else if m.modified().is_ok_and(|t| t >= since) {
            out = (out.0 + 1, out.1 + m.len());
        }
    }
    out
}

struct Bench {
    app: App,
    times: usize,
}

impl Bench {
    fn ask(&mut self, r: Request) {
        self.app
            .handle(r)
            .unwrap_or_else(|e| panic!("{}", e.message));
    }

    /// Runs `before` untimed, then the request, and prints a line of the table.
    fn time(
        &mut self,
        what: &str,
        mut before: impl FnMut(&mut Self, usize),
        mut request: impl FnMut(usize) -> (Request, PathBuf),
    ) {
        let (mut took, mut files, mut flushes) = (Vec::<Duration>::new(), (0, 0), 0);
        for i in 0..self.times {
            before(self, i);
            let (r, dir) = request(i);
            let since = SystemTime::now();
            let asked = charted_core::atomic::flushes();
            let start = Instant::now();
            self.ask(r);
            took.push(start.elapsed());
            flushes = charted_core::atomic::flushes() - asked;
            files = written(&dir, since);
        }
        took.sort();
        println!(
            "| {what} | {} | {} KB | {flushes} | {:.2} s | {:.2} s |",
            files.0,
            files.1 / 1024,
            took[took.len() / 2].as_secs_f64(),
            took[took.len() - 1].as_secs_f64()
        );
    }

    /// Moves the first `n` visuals of every page.
    fn move_visuals(&mut self, n: usize, by: f64) {
        let pages = &self.app.session().unwrap().project.model.report.pages;
        let changes = (pages.iter())
            .flat_map(|p| p.visuals.iter().take(n).map(move |v| (p, v)))
            .map(|(p, v)| {
                let mut v = v.clone();
                v.position.x += by;
                Change::UpdateVisual {
                    page: p.id.clone(),
                    visual: v,
                }
            })
            .collect();
        self.ask(Request::Commit {
            label: "Move".into(),
            changes,
        });
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("usage: savebench DIR [times]"));
    let times = args.next().and_then(|n| n.parse().ok()).unwrap_or(5);
    let dir = dir.join(format!("savebench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let project = dir.join("Sample");
    let mut b = Bench {
        app: App::new(dir.join("state")),
        times,
    };
    b.ask(Request::OpenSample {
        dir: Some(project.display().to_string()),
    });
    let from = b.app.session().unwrap().project.model.report.pages[0].clone();
    let pages: Vec<Change> = (0..PAGES)
        .map(|n| {
            let mut p = from.clone();
            p.id = format!("bench{n}");
            p.settings.name = format!("Bench {n}");
            p.visuals = (from.visuals.iter().cycle().take(VISUALS).enumerate())
                .map(|(i, v)| {
                    let mut v = v.clone();
                    v.id = format!("bench{n}v{i}");
                    v
                })
                .collect();
            Change::AddPage {
                page: p,
                index: None,
            }
        })
        .collect();
    b.ask(Request::Commit {
        label: "Large report".into(),
        changes: pages,
    });
    println!("| Step | Files | Size | Flushes | Middle | Slowest |\n|---|---|---|---|---|---|");
    let save = |_: usize| (Request::Save, project.clone());
    let times = std::mem::replace(&mut b.times, 1);
    b.time("First save of 400 new visuals", |_, _| {}, save);
    b.times = times;
    let one = |b: &mut Bench, i: usize| {
        let p = &b.app.session().unwrap().project.model.report.pages[2];
        let (page, mut visual) = (p.id.clone(), p.visuals[0].clone());
        visual.position.x += 1.0 + i as f64;
        b.ask(Request::Commit {
            label: "Move".into(),
            changes: vec![Change::UpdateVisual { page, visual }],
        });
        // The recovery file, written behind the edit, isn't part of the save.
        std::thread::sleep(Duration::from_secs(2));
    };
    b.time("Save, one visual moved", one, save);
    let many = |n: usize| {
        move |b: &mut Bench, i: usize| {
            b.move_visuals(n, 1.0 + i as f64);
            std::thread::sleep(Duration::from_secs(2));
        }
    };
    b.time("Save, 24 visuals moved", many(2), save);
    b.time("Save, all 412 moved", many(VISUALS), save);
    let export = |to: PathBuf, with_data: bool| {
        let r = Request::ExportPbip {
            dir: to.display().to_string(),
            options: Some(charted_core::interop::PbipOptions {
                with_data,
                ..Default::default()
            }),
        };
        (r, to)
    };
    b.time(
        "Export to a new folder",
        |_, _| {},
        |i| export(dir.join(format!("out{i}")), false),
    );
    b.time(
        "The same with data",
        |_, _| {},
        |i| export(dir.join(format!("data{i}")), true),
    );
    b.time(
        "Export again over it",
        |_, _| {},
        |_| export(dir.join("data0"), true),
    );
    b.time(
        "Bundle",
        |_, _| {},
        |i| {
            let to = dir.join(format!("b{i}"));
            std::fs::create_dir_all(&to).unwrap();
            let path = to.join("Sample.chartedz").display().to_string();
            (Request::SaveBundle { path }, to)
        },
    );
    let pbip = std::fs::read_dir(dir.join("data0"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "pbip"))
        .unwrap();
    b.time(
        "Import the export",
        |_, _| {},
        |i| {
            let to = dir.join(format!("in{i}"));
            let r = Request::ImportPowerBi {
                path: pbip.display().to_string(),
                dir: Some(to.display().to_string()),
            };
            (r, to)
        },
    );
    // What someone working meanwhile notices: the longest an edit waited.
    let app = std::sync::Arc::new(std::sync::Mutex::new(b.app));
    println!("\n| During | Took | Edits made | Longest wait of an edit |\n|---|---|---|---|");
    let ask = |r| charted_core::api::handle(&app, r).unwrap_or_else(|e| panic!("{}", e.message));
    ask(Request::OpenProject {
        path: project.display().to_string(),
    });
    let edit = |x: f64| {
        let page = {
            let app = app.lock().unwrap();
            app.session().unwrap().project.model.report.pages[2].clone()
        };
        let mut visual = page.visuals[0].clone();
        visual.position.x = x;
        ask(Request::Commit {
            label: "Move".into(),
            changes: vec![Change::UpdateVisual {
                page: page.id,
                visual,
            }],
        });
    };
    edit(1.0);
    let bundle = dir.join("Meanwhile.chartedz").display().to_string();
    for (what, r) in [
        ("a save", Request::Save),
        ("an export", export(dir.join("meanwhile"), true).0),
        ("a bundle", Request::SaveBundle { path: bundle }),
    ] {
        let start = Instant::now();
        let other = app.clone();
        let work = std::thread::spawn(move || {
            charted_core::api::handle(&other, r).unwrap_or_else(|e| panic!("{}", e.message));
        });
        let (mut edits, mut longest) = (0, Duration::ZERO);
        while !work.is_finished() {
            let asked = Instant::now();
            edit(2.0 + edits as f64);
            longest = longest.max(asked.elapsed());
            edits += 1;
            std::thread::sleep(Duration::from_millis(5));
        }
        work.join().unwrap();
        println!(
            "| {what} | {:.2} s | {edits} | {:.0} ms |",
            start.elapsed().as_secs_f64(),
            longest.as_secs_f64() * 1000.0
        );
    }
    ask(Request::CloseProject);
    let _ = std::fs::remove_dir_all(&dir);
}
