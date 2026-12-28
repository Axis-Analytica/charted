//! Command-line interface. Every command needs no display, prints human-readable output
//! by default or JSON with `--json`, writes errors to stderr and exits 0 or 1.

use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};

#[derive(Debug, Parser)]
#[command(
    name = "charted",
    version,
    about = "Load data, model it, and build interactive reports. Locally."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Open the app, optionally with a project folder or .charted file.
    Open {
        path: Option<PathBuf>,
        /// Save a screenshot of the window to FILE once the project has loaded, then exit.
        #[arg(long, value_name = "FILE")]
        screenshot: Option<PathBuf>,
        /// Export the report's pages (those not hidden) to a PDF once the project has
        /// loaded, then exit.
        #[arg(long, value_name = "FILE", conflicts_with = "screenshot")]
        export_pdf: Option<PathBuf>,
    },
    /// Validate a project: model schema, queries and source files.
    Check {
        project: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Run SQL against a project's loaded data, or show a report visual's data.
    Query {
        project: PathBuf,
        /// DuckDB SQL (omit with --visual).
        #[arg(required_unless_present = "visual")]
        sql: Option<String>,
        /// A report visual, by id or title: prints its rows by field name.
        #[arg(long, conflicts_with = "sql")]
        visual: Option<String>,
        /// With --visual: print the generated SQL instead of running it.
        #[arg(long, requires = "visual")]
        show_sql: bool,
        #[arg(long)]
        json: bool,
        #[arg(long, conflicts_with = "json")]
        csv: bool,
        /// Maximum rows to print (default 100; 0 for all).
        #[arg(long, default_value_t = 100)]
        limit: u64,
    },
    /// Start a project from a schema, with made-up rows in its tables: CREATE TABLE
    /// statements or a plain list of tables and columns. The text is read, never run.
    /// Prints what was read and what wasn't.
    StartFromSchema {
        /// A text file, or - for standard input.
        schema: PathBuf,
        /// The project's name (needed unless --check).
        #[arg(long, required_unless_present = "check")]
        name: Option<String>,
        /// The folder to create the project in (default: the folder charted
        /// puts new projects in, which is charted in your home folder unless you chose another).
        #[arg(long)]
        into: Option<PathBuf>,
        /// Only read the schema; create nothing.
        #[arg(long)]
        check: bool,
        #[arg(long)]
        json: bool,
    },
    /// Create the Harbor & Pine sample project.
    Sample {
        #[command(subcommand)]
        action: SampleAction,
    },
    /// Serve the request API over a local WebSocket for browser-based development and
    /// end-to-end tests.
    #[cfg(feature = "dev-server")]
    Serve {
        #[arg(long, default_value_t = 7420)]
        port: u16,
        /// Required token; clients connect to ws://127.0.0.1:PORT/?token=TOKEN.
        #[arg(long, env = "CHARTED_DEV_TOKEN", default_value = "")]
        token: String,
        /// Directory for recent-projects state (defaults to a temporary directory).
        #[arg(long)]
        state_dir: Option<PathBuf>,
    },
    /// Export a project's model: a Power BI project (PBIP with TMDL) or Apache Ossie.
    Export {
        #[command(subcommand)]
        format: ExportFormat,
    },
    /// Import an Apache Ossie document into a project, replacing its model (the report
    /// is kept). Prints what changes; --dry-run only prints.
    Import {
        project: PathBuf,
        file: PathBuf,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Import from Power BI (a .pbip, its folder, a model.bim, a .pbix or a .pbit) as a
    /// new charted project, and report what didn't come across.
    ImportPbip {
        input: PathBuf,
        /// The folder to create the project in (default: the folder charted
        /// puts new projects in, which is charted in your home folder unless you chose another).
        #[arg(long)]
        into: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// An MCP server over stdio with charted's agent tools. With --socket (what the Agent
    /// pane starts), the running window's tools; with --project, the tools on a project with
    /// no window open (saved after every change; the app can't open it meanwhile).
    Mcp {
        /// The window's control socket: a path, or `127.0.0.1:port` on Windows.
        #[arg(long, env = "CHARTED_SOCKET", conflicts_with = "project")]
        socket: Option<String>,
        #[arg(long)]
        project: Option<PathBuf>,
        /// Let the agent see rows and values (--project). Without it, it sees them only
        /// while charted made up every row in the project on this computer.
        #[arg(long, requires = "project")]
        data: bool,
        /// Don't show the agent made-up rows and values either (--project).
        #[arg(long, requires = "project", conflicts_with = "data")]
        hide_made_up: bool,
        /// Let the agent delete pages, tables and things in use without asking (--project).
        #[arg(long, requires = "project")]
        allow_deletes: bool,
    },
    /// Install the bundled agent skill so coding agents can drive charted.
    Skill {
        #[command(subcommand)]
        action: SkillAction,
    },
}

#[derive(Debug, Subcommand)]
pub enum SampleAction {
    Create {
        dir: PathBuf,
        /// demo (~250k sales lines), 1m or 10m.
        #[arg(long, default_value = "demo")]
        scale: String,
        #[arg(long)]
        json: bool,
    },
}

/// What stands for real rows in a template.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum Instead {
    MadeUp,
    None,
}

#[derive(Debug, Subcommand)]
pub enum ExportFormat {
    /// A folder Power BI Desktop opens: <dir>/<Name>.pbip and its TMDL model.
    Pbip {
        project: PathBuf,
        dir: PathBuf,
        /// The folder Power BI reads the data files from (e.g. C:\\Users\\me\\Sales\\).
        #[arg(long)]
        source_folder: Option<String>,
        /// Copy the data files into the export.
        #[arg(long)]
        with_data: bool,
        /// Only say what Power BI will show differently, leave out or refuse.
        #[arg(long)]
        check: bool,
    },
    /// A Power BI template (.pbit): one file with rows to draw the report from, and a choice
    /// between those and the real source. Power BI Desktop opens it with its sample rows;
    /// the real source hasn't been tried there. Refuses when the file would hold rows that
    /// aren't made up, unless told what to do with them.
    Pbit {
        project: PathBuf,
        file: PathBuf,
        /// What goes in for tables with real rows: made-up ones, or none.
        #[arg(long, value_enum)]
        rows: Option<Instead>,
        /// Put rows of your real data in the file, for anyone who gets it to read. Asks for
        /// the project's name first, so it needs a person at a terminal.
        #[arg(long, conflicts_with = "rows")]
        include_real_rows: bool,
    },
    /// One Apache Ossie YAML document.
    Ossie { project: PathBuf, file: PathBuf },
}

#[derive(Debug, Subcommand)]
pub enum SkillAction {
    Install,
    /// Print the skill.
    Show,
}

#[cfg(feature = "dev-server")]
mod devserver;
mod mcp;

pub const SKILL: &str = include_str!("../../../skill/SKILL.md");

fn fail(msg: impl std::fmt::Display) -> i32 {
    eprintln!("charted: {msg}");
    1
}

/// Where the app puts new projects.
fn projects_dir() -> PathBuf {
    charted_core::projectsdir::dir(&charted_core::os::state_dir())
}

/// Opens a project as the app does, with what the user has agreed to there.
fn open(project: &Path) -> Result<charted_core::Session, charted_core::session::CoreError> {
    let consent = charted_core::sources::Consent::read(&charted_core::os::state_dir());
    charted_core::Session::open_with(project, consent)
}

/// Reads a schema and, given a name, creates the project.
fn start_from_schema(file: &Path, name: Option<String>, into: Option<PathBuf>, json: bool) -> i32 {
    use std::io::Read;
    // A little more than is read, so that a text too long is said to be.
    let limit = charted_core::madeup::MAX_TEXT as u64 + 1;
    let mut bytes = Vec::new();
    let read = if file == Path::new("-") {
        std::io::stdin().take(limit).read_to_end(&mut bytes)
    } else {
        std::fs::File::open(file).and_then(|f| f.take(limit).read_to_end(&mut bytes))
    };
    if let Err(e) = read {
        return fail(format!("can't read {}: {e}", file.display()));
    }
    let found = charted_core::madeup::read(&String::from_utf8_lossy(&bytes));
    let made = match &name {
        None => None,
        Some(_) if found.schema.tables.is_empty() => None,
        Some(name) => {
            let parent = into.unwrap_or_else(projects_dir);
            match charted_core::madeup::create(
                &parent,
                name,
                &found.schema,
                &charted_core::os::state_dir(),
            ) {
                Ok(dir) => Some(dir),
                Err(e) => return fail(e),
            }
        }
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "project": made, "schema": found.schema, "messages": found.messages
            }))
            .unwrap()
        );
    } else {
        print!("{}", charted_core::madeup::describe(&found));
        if let Some(dir) = &made {
            println!("Created {} (its rows are made up)", dir.display());
        }
    }
    i32::from(found.schema.tables.is_empty())
}

fn import_pbip(input: &Path, into: Option<PathBuf>, json: bool) -> i32 {
    let parent = into.unwrap_or_else(projects_dir);
    let (dir, report) = match charted_core::pbimport::import_for(
        input,
        &parent,
        Some(&charted_core::os::state_dir()),
    ) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({ "project": dir, "report": report }))
                .unwrap()
        );
        return 0;
    }
    println!("Imported {} into {}", input.display(), dir.display());
    println!(
        "  {} tables ({} with data), {} measures, {} relationships, {} pages, {} visuals",
        report.tables,
        report.loaded,
        report.measures,
        report.relationships,
        report.pages,
        report.visuals
    );
    for n in &report.notes {
        println!("  note: {n}");
    }
    let (kept, lost): (Vec<_>, Vec<_>) = report.skipped.iter().partition(|s| s.code.is_kept());
    for (title, list) in [
        ("Kept for Power BI, but not run here", kept),
        ("Not imported, or only partly", lost),
    ] {
        if !list.is_empty() {
            println!("{title} ({}):", list.len());
        }
        for s in list {
            println!("  {} {}: {}", s.kind, s.name, s.reason);
        }
    }
    0
}

/// Runs a display-free command and returns the process exit code.
pub fn run(command: Command) -> i32 {
    match command {
        Command::Open { .. } => fail("`open` needs the desktop app"),
        Command::Mcp {
            socket,
            project,
            data,
            hide_made_up,
            allow_deletes,
        } => match (socket, project) {
            (_, Some(project)) => mcp::serve_project(&project, data, !hide_made_up, allow_deletes),
            (Some(socket), None) => match std::env::var("CHARTED_AGENT_TOKEN") {
                Ok(token) => mcp::serve(&socket, &token),
                Err(_) => fail(
                    "charted mcp --socket is started by charted's Agent pane, which gives it CHARTED_AGENT_TOKEN; use --project DIR to work on a project directly",
                ),
            },
            (None, None) => {
                fail("charted mcp needs --project DIR (or --socket, from the Agent pane)")
            }
        },
        Command::Check { project, json } => {
            let report = charted_core::check::check(&project);
            if json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap());
            } else {
                match &report.project {
                    Some(name) if report.ok => println!("{name}: OK"),
                    Some(name) => println!("{name}: {} problem(s)", report.errors.len()),
                    None => {}
                }
                for e in &report.errors {
                    eprintln!("error: {e}");
                }
                for w in &report.warnings {
                    eprintln!("warning: {w}");
                }
            }
            if report.ok { 0 } else { 1 }
        }
        Command::Query {
            project,
            sql,
            visual,
            show_sql,
            json,
            csv,
            limit,
        } => match visual {
            Some(v) => query_visual(&project, &v, show_sql, json, csv, limit),
            None => query(
                &project,
                sql.as_deref().unwrap_or_default(),
                json,
                csv,
                limit,
            ),
        },
        Command::StartFromSchema {
            schema,
            name,
            into,
            check,
            json,
        } => start_from_schema(&schema, name.filter(|_| !check), into, json),
        Command::Sample {
            action: SampleAction::Create { dir, scale, json },
        } => {
            let Some(scale) = charted_samplegen::Scale::parse(&scale) else {
                return fail(format!("unknown scale \"{scale}\"; use demo, 1m or 10m"));
            };
            match charted_core::sample::create(&dir, scale) {
                Ok(p) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::json!({ "ok": true, "path": p.manifest_path, "tables": p.model.tables.len() })
                        );
                    } else {
                        println!("Created {} in {}", p.manifest.name, p.dir.display());
                    }
                    0
                }
                Err(e) => fail(e),
            }
        }
        #[cfg(feature = "dev-server")]
        Command::Serve {
            port,
            token,
            state_dir,
        } => match devserver::serve(port, &token, state_dir) {
            Ok(()) => 0,
            Err(e) => fail(e),
        },
        Command::Export { format } => export(format),
        Command::Import {
            project,
            file,
            dry_run,
            json,
        } => import(&project, &file, dry_run, json),
        Command::ImportPbip { input, into, json } => import_pbip(&input, into, json),
        Command::Skill {
            action: SkillAction::Show,
        } => {
            print!("{SKILL}");
            0
        }
        Command::Skill {
            action: SkillAction::Install,
        } => match install_skill() {
            Ok(path) => {
                println!("Installed the charted skill to {}", path.display());
                0
            }
            Err(e) => fail(e),
        },
    }
}

fn query(project: &Path, sql: &str, json: bool, csv: bool, limit: u64) -> i32 {
    let session = match open(project) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let db = session.database();
    let limit = (limit > 0).then_some(limit);
    if csv {
        let sql = match limit {
            Some(n) => format!("SELECT * FROM ({sql}) LIMIT {n}"),
            None => sql.to_string(),
        };
        return match db.csv(&sql) {
            Ok(text) => {
                print!("{text}");
                0
            }
            Err(e) => fail(e),
        };
    }
    match db.json_rows(sql, limit) {
        Ok(rows) => {
            if json {
                println!("[{}]", rows.join(","));
            } else {
                for r in &rows {
                    println!("{r}");
                }
            }
            0
        }
        Err(e) => fail(e),
    }
}

fn query_visual(
    project: &Path,
    which: &str,
    show_sql: bool,
    json: bool,
    csv: bool,
    limit: u64,
) -> i32 {
    use charted_core::visualq;
    let session = match open(project) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let model = &session.project.model;
    let found: Vec<&charted_model::Visual> = model
        .report
        .pages
        .iter()
        .flat_map(|p| &p.visuals)
        .filter(|v| v.id == which || visualq::visual_title(model, v).eq_ignore_ascii_case(which))
        .collect();
    let v = match found.as_slice() {
        [v] => *v,
        [] => {
            let titles: Vec<String> = model
                .report
                .pages
                .iter()
                .flat_map(|p| {
                    p.visuals.iter().map(move |v| {
                        format!(
                            "  {} ({}, page {})",
                            visualq::visual_title(model, v),
                            v.id,
                            p.settings.name
                        )
                    })
                })
                .collect();
            return fail(format!(
                "no visual is called \"{which}\". Visuals:\n{}",
                titles.join("\n")
            ));
        }
        _ => {
            return fail(format!(
                "more than one visual is called \"{which}\"; use its id"
            ));
        }
    };
    let sql_text = match visualq::report_visual_sql(
        model,
        session.schema(),
        &v.id,
        &visualq::VisualSqlOptions {
            captions: true,
            ..Default::default()
        },
    ) {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    if show_sql {
        println!("{sql_text}");
        return 0;
    }
    let db = session.database();
    if csv {
        return match db.csv(&sql_text) {
            Ok(text) => {
                print!("{text}");
                0
            }
            Err(e) => fail(e),
        };
    }
    match db.json_rows(&sql_text, (limit > 0).then_some(limit)) {
        Ok(rows) => {
            if json {
                println!("[{}]", rows.join(","));
            } else {
                println!("{}", visualq::visual_title(model, v));
                for r in &rows {
                    println!("{r}");
                }
            }
            0
        }
        Err(e) => fail(e),
    }
}

/// Copies the skill to ~/.agents/skills/charted and links it into ~/.claude/skills.
fn install_skill() -> std::io::Result<PathBuf> {
    let home = charted_core::os::home_dir()
        .ok_or_else(|| std::io::Error::other("couldn't find your home folder"))?;
    let dir = home.join(".agents/skills/charted");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("SKILL.md"), SKILL)?;
    let claude = home.join(".claude/skills");
    std::fs::create_dir_all(&claude)?;
    let link = claude.join("charted");
    if link.symlink_metadata().is_err() {
        // Windows needs developer mode for symlinks; a copy does as well there.
        #[cfg(unix)]
        std::os::unix::fs::symlink(&dir, &link)?;
        #[cfg(not(unix))]
        {
            std::fs::create_dir_all(&link)?;
            std::fs::write(link.join("SKILL.md"), SKILL)?;
        }
    }
    Ok(dir)
}

/// The export report, by page. Nothing when there is nothing to say.
fn export_notes(notes: &[charted_core::interop::ExportNote]) -> String {
    use charted_core::interop::ExportLevel;
    let mut pages: Vec<(String, Vec<&charted_core::interop::ExportNote>)> = Vec::new();
    for n in notes {
        let at = match &n.page {
            Some(p) => format!("Page {p}"),
            None if n.level == ExportLevel::Data => "The data".into(),
            None if n.level == ExportLevel::Refused => {
                "Power BI won't open this until it is changed".into()
            }
            None => "The report".into(),
        };
        match pages.iter_mut().find(|(p, _)| *p == at) {
            Some((_, list)) => list.push(n),
            None => pages.push((at, vec![n])),
        }
    }
    let mut out = String::new();
    for (page, notes) in &pages {
        out += &format!("{page}\n");
        // One line for each thing, with all the visuals it is about.
        for (i, n) in notes.iter().enumerate() {
            if notes[..i].iter().any(|x| x.what == n.what) {
                continue;
            }
            let all = notes.iter().filter(|x| x.what == n.what);
            let mut about: Vec<String> = Vec::new();
            for x in all {
                about.extend(x.visual.iter().map(|v| match v.title.is_empty() {
                    true => v.label.clone(),
                    false => format!("{} \"{}\"", v.label, v.title),
                }));
                about.extend(x.names.iter().filter(|_| x.visual.is_none()).cloned());
            }
            let about = match about.is_empty() {
                true => String::new(),
                false => format!(" ({})", about.join(", ")),
            };
            out += &format!("  - {}{about}: {} {}\n", n.what, n.happens, n.advice);
        }
    }
    out
}

/// Asks for the project's name before real rows go into a file, on a terminal. A script or
/// an agent, which has none, can't say yes to that for a person.
fn sure(
    name: &str,
    tables: &[&charted_core::pbit::TableRows],
    terminal: bool,
    answer: &mut impl std::io::BufRead,
) -> Result<(), String> {
    if !terminal {
        return Err(
            "--include-real-rows asks a person first, so it needs a terminal. Nothing was written. Use --rows made-up or --rows none here, or export it in the app".into(),
        );
    }
    eprintln!("These rows of your data would be in the file, for anyone who gets it to read:");
    for t in tables {
        eprintln!("  - {}: {} of {}", t.table, t.kept, t.all);
    }
    eprint!("Type the project's name ({name}) to put them in: ");
    let mut line = String::new();
    let read = answer.read_line(&mut line);
    match read.is_ok() && line.trim() == name.trim() && !name.trim().is_empty() {
        true => Ok(()),
        false => Err("that isn't the project's name. Nothing was written".into()),
    }
}

/// A `.pbit`, whose real source nobody has tried in Power BI Desktop: it says so every time.
fn export_template(project: &Path, file: &Path, instead: Option<Instead>, real_rows: bool) -> i32 {
    use charted_core::pbit::{PbitOptions, TemplateRows, Work, check, export};
    if !(file.extension()).is_some_and(|e| e.eq_ignore_ascii_case("pbit")) {
        return fail("a template's name ends in .pbit");
    }
    let session = match open(project) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    let notes = charted_core::interop::export_report(
        &session.project.model,
        &session.project.queries,
        false,
    );
    // The template's own card marks its rows, and the list below names them.
    let notes: Vec<_> = (notes.into_iter())
        .filter(|n| n.level != charted_core::interop::ExportLevel::Data)
        .collect();
    print!("{}", export_notes(&notes));
    let rows = match (instead, real_rows) {
        (Some(Instead::MadeUp), _) => TemplateRows::MadeUp,
        (Some(Instead::None), _) => TemplateRows::Empty,
        (None, false) => TemplateRows::Ask,
        (None, true) => {
            let look = Work::of(&session).and_then(|w| check(&w, &|| false));
            let look = match look {
                Ok(l) => l,
                Err(e) => return fail(e),
            };
            let real: Vec<_> = look.tables.iter().filter(|t| !t.made_up).collect();
            let terminal = std::io::IsTerminal::is_terminal(&std::io::stdin());
            let name = &session.project.manifest.name;
            if !real.is_empty()
                && let Err(e) = sure(name, &real, terminal, &mut std::io::stdin().lock())
            {
                return fail(e);
            }
            TemplateRows::Real {
                agreed: real.iter().map(|t| t.id.clone()).collect(),
            }
        }
    };
    match export(&session, file, &PbitOptions { rows, theme: None }) {
        Ok(tables) => {
            println!("Rows in the template");
            for t in &tables {
                let of = match t.kept == t.all {
                    true => String::new(),
                    false => format!(" of {}", t.all),
                };
                let made = if t.made_up {
                    ", made up"
                } else if t.kept == 0 {
                    ""
                } else {
                    ", REAL ROWS that anyone who gets the file can read"
                };
                println!("  - {}: {}{of}{made}", t.table, t.kept);
            }
            println!("Wrote {}", file.display());
            println!(
                "Power BI Desktop opens such a file with its sample rows, and *Real source* hasn't been tried there. To hand over a project instead, use `charted export pbip`."
            );
            0
        }
        Err(e @ charted_core::session::CoreError::RealRows(_)) => fail(format!(
            "{e}. Use --rows made-up for made-up ones in their place, --rows none for none, or --include-real-rows to put them in all the same"
        )),
        Err(e) => fail(e),
    }
}

fn export(format: ExportFormat) -> i32 {
    let (project, out) = match &format {
        ExportFormat::Pbip { project, dir, .. } => (project, dir),
        ExportFormat::Ossie { project, file } | ExportFormat::Pbit { project, file, .. } => {
            (project, file)
        }
    };
    if let ExportFormat::Pbit {
        project,
        file,
        rows,
        include_real_rows,
    } = &format
    {
        return export_template(project, file, *rows, *include_real_rows);
    }
    let p = match charted_core::project::Project::open(project) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    if let ExportFormat::Pbip { check, .. } = &format {
        let notes = charted_core::interop::export_report(&p.model, &p.queries, false);
        print!("{}", export_notes(&notes));
        if *check {
            if notes.is_empty() {
                println!("Power BI has all of it.");
            }
            return 0;
        }
    }
    // How the report is drawn depends on its data a little; without it, less of it is said.
    let seen = match &format {
        ExportFormat::Pbip { .. } => open(project).map(|s| charted_core::shown::seen(&s)),
        _ => Ok(Default::default()),
    };
    let done = match format {
        ExportFormat::Pbip {
            ref source_folder,
            with_data,
            ..
        } => charted_core::interop::export_pbip(
            &p,
            out,
            &charted_core::interop::PbipOptions {
                source_folder: source_folder.clone(),
                with_data,
                theme: None,
            },
            &seen.unwrap_or_default(),
        ),
        ExportFormat::Pbit { .. } | ExportFormat::Ossie { .. } => {
            charted_core::interop::export_ossie(&p.model, out).map(|()| out.clone())
        }
    };
    match done {
        Ok(path) => {
            println!("Wrote {}", path.display());
            0
        }
        Err(e) => fail(e),
    }
}

fn import(project: &Path, file: &Path, dry_run: bool, json: bool) -> i32 {
    let p = match charted_core::project::Project::open(project) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let diff = match charted_core::interop::import_diff(&p.model, file) {
        Ok((_, d)) => d,
        Err(e) => return fail(e),
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&diff).unwrap());
    } else {
        for w in &diff.warnings {
            eprintln!("warning: {w}");
        }
        if diff.differences.is_empty() {
            println!("0 differences");
        } else {
            println!("{} difference(s):", diff.differences.len());
            for d in &diff.differences {
                println!("  {d}");
            }
        }
    }
    if dry_run || diff.differences.is_empty() {
        return 0;
    }
    let mut session = match open(project) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    match session.import_ossie(file).and_then(|()| session.save()) {
        Ok(()) => {
            if !json {
                println!("Imported into {}", project.display());
            }
            0
        }
        Err(e) => fail(e),
    }
}

#[cfg(test)]
mod tests {
    use super::sure;

    #[test]
    fn real_rows_need_a_person_who_types_the_projects_name() {
        let ask = |terminal, typed: &str| sure("Shop", &[], terminal, &mut typed.as_bytes());
        assert!(ask(true, "Shop\n").is_ok());
        for typed in ["\n", "", "y\n", "yes\n", "shop\n"] {
            assert!(ask(true, typed).is_err(), "{typed:?}");
        }
        assert!(ask(false, "Shop\n").unwrap_err().contains("--rows made-up"));
        // A project without a name can't be agreed to with Enter.
        assert!(sure("", &[], true, &mut "\n".as_bytes()).is_err());
    }
}
