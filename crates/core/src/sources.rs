//! Reading sources for queries: Excel sheets (read with calamine into a cached CSV),
//! DuckDB extensions for databases (installed only after the user agrees, as they are
//! downloaded), PostgreSQL connections (password from the desktop keyring), and noticing
//! when a source file changes or disappears.

use calamine::{Data, Reader, open_workbook_auto};
use charted_compiler::steps::{self, Ctx, Query, Source};
use charted_engine::{Database, sql};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use ts_rs::TS;

use crate::session::CoreError;

/// The sheets of an Excel workbook, in order.
pub fn excel_sheets(path: &Path) -> Result<Vec<String>, CoreError> {
    let wb = open_workbook_auto(path).map_err(|e| {
        CoreError::Invalid(format!(
            "couldn't open {} as a workbook: {e}",
            path.display()
        ))
    })?;
    Ok(wb.sheet_names().to_vec())
}

/// The most a file dropped on the window may hold. Larger files are opened where they
/// are, through Get data, rather than copied.
pub const DROP_MAX: u64 = 256 << 20;

/// The kinds of file a drop may bring: the ones Get data reads from a single file.
pub const DROP_EXTENSIONS: [&str; 11] = [
    "csv", "tsv", "txt", "xlsx", "xlsm", "xls", "ods", "json", "jsonl", "ndjson", "parquet",
];

/// A copy `put_file` made: its name in the project's `data` folder and its size.
struct Dropped {
    name: String,
    size: u64,
}

/// The copies `put_file` made since the app started, by project folder and upload id.
/// `discard_file` removes only what is listed here, so the page can never name a file
/// to delete: it names an upload, and the core knows which file that upload made. Kept
/// in memory on purpose: after a restart nothing can be discarded any more.
static DROPPED: std::sync::LazyLock<std::sync::Mutex<BTreeMap<(PathBuf, String), Dropped>>> =
    std::sync::LazyLock::new(Default::default);

fn upload_id_ok(upload: &str) -> bool {
    !upload.is_empty()
        && upload.len() <= 64
        && upload
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Whether two paths are the same file or folder, by their real locations where those
/// can be found and by their text otherwise.
fn same_place(a: &Path, b: &Path) -> bool {
    match (crate::os::canonicalize(a), crate::os::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Removes the copy an upload left in the project's `data` folder, when Get data was
/// cancelled before anything was loaded from it (`DataRequest::DiscardFile`). Answers
/// whether a file was removed.
///
/// It only ever removes a file `put_file` itself created for that upload since the app
/// started, which is never a file that was there before (a drop never overwrites). The
/// copy is kept when a query of the project reads it (or reads the folder it is in), or
/// when it is no longer the file that was written (another size, or not a plain file).
pub fn discard_file(project: &Path, upload: &str, queries: &[Query]) -> Result<bool, CoreError> {
    if !upload_id_ok(upload) {
        return Err(CoreError::Invalid(
            "the dropped file has no usable id".into(),
        ));
    }
    let key = (project.to_path_buf(), upload.to_string());
    // Forgotten whatever happens next: an upload is discarded once or not at all.
    let Some(dropped) = DROPPED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&key)
    else {
        return Ok(false);
    };
    let dir = project.join("data");
    let file = dir.join(&dropped.name);
    let plain = std::fs::symlink_metadata(&file)
        .is_ok_and(|m| m.file_type().is_file() && m.len() == dropped.size);
    if !plain {
        return Ok(false);
    }
    let project_dir = project.to_string_lossy();
    let used = queries.iter().any(|q| {
        if !q.source.is_file() {
            return false;
        }
        let read = PathBuf::from(steps::resolve_path(&project_dir, &q.source.path()));
        same_place(&read, &file) || same_place(&read, &dir)
    });
    if used {
        return Ok(false);
    }
    std::fs::remove_file(&file).map_err(|e| {
        CoreError::Invalid(format!(
            "couldn't remove data/{} from the project: {e}",
            dropped.name
        ))
    })?;
    Ok(true)
}

/// Takes one part of a file dropped on the window (`DataRequest::PutFile`). The parts
/// gather in the project's `.cache`; the last one moves the file to the project's `data`
/// folder, under its own name or, when that is taken, "name (2).csv", and returns its
/// project-relative path. The copy is remembered under its upload id, so `discard_file`
/// can take it away again if nothing is loaded from it.
///
/// Only a plain file name with one of `DROP_EXTENSIONS` is accepted, parts must follow
/// one another, and the whole may not pass `DROP_MAX`.
pub fn put_file(
    project: &Path,
    name: &str,
    upload: &str,
    offset: u64,
    data: &str,
    last: bool,
) -> Result<Option<String>, CoreError> {
    use base64::Engine;
    use std::io::Write;
    let invalid = |m: String| CoreError::Invalid(m);
    let plain = Path::new(name).file_name().and_then(|n| n.to_str()) == Some(name);
    if !plain
        || name.starts_with('.')
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
    {
        return Err(invalid(format!("\"{name}\" can't be a file name here")));
    }
    let extension = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !DROP_EXTENSIONS.contains(&extension.as_str()) {
        return Err(invalid(format!(
            "charted doesn't read .{extension} files as data"
        )));
    }
    if !upload_id_ok(upload) {
        return Err(invalid("the dropped file has no usable id".into()));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|e| invalid(format!("a part of {name} arrived damaged: {e}")))?;
    let cache = project.join(".cache");
    let part = cache.join(format!("incoming-{upload}"));
    let fail = |m: String| {
        let _ = std::fs::remove_file(&part);
        invalid(m)
    };
    if offset + bytes.len() as u64 > DROP_MAX {
        return Err(fail(format!(
            "{name} is larger than {} MB; choose it with Get data instead, and charted reads it where it is",
            DROP_MAX >> 20
        )));
    }
    let io = |e: std::io::Error| fail(format!("couldn't copy {name} into the project: {e}"));
    std::fs::create_dir_all(&cache).map_err(io)?;
    let mut file = if offset == 0 {
        std::fs::File::create(&part).map_err(io)?
    } else {
        let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if have != offset {
            return Err(fail(format!(
                "the parts of {name} arrived out of order; drop it again"
            )));
        }
        std::fs::OpenOptions::new()
            .append(true)
            .open(&part)
            .map_err(io)?
    };
    file.write_all(&bytes).map_err(io)?;
    drop(file);
    if !last {
        return Ok(None);
    }
    let dir = project.join("data");
    std::fs::create_dir_all(&dir).map_err(io)?;
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("data");
    let dot = &name[stem.len()..];
    let mut kept = name.to_string();
    let mut n = 2;
    while dir.join(&kept).exists() {
        kept = format!("{stem} ({n}){dot}");
        n += 1;
    }
    std::fs::rename(&part, dir.join(&kept)).map_err(io)?;
    let size = std::fs::metadata(dir.join(&kept))
        .map(|m| m.len())
        .unwrap_or(0);
    DROPPED.lock().unwrap_or_else(|p| p.into_inner()).insert(
        (project.to_path_buf(), upload.to_string()),
        Dropped {
            name: kept.clone(),
            size,
        },
    );
    Ok(Some(format!("data/{kept}")))
}

fn csv_cell(d: &Data) -> String {
    let text = match d {
        Data::Empty => return String::new(),
        Data::String(s) => s.clone(),
        Data::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{}", *f as i64)
            } else {
                f.to_string()
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => excel_date(dt.as_f64()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        // An error (#DIV/0!) is a blank cell, so the column keeps its type.
        Data::Error(_) => String::new(),
    };
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// An Excel serial date (days since 1899-12-30) as ISO text: a date, or a date and
/// time when it has a time of day.
fn excel_date(serial: f64) -> String {
    let days = serial.floor() as i64;
    // Days from 1970-01-01, then the civil date (Howard Hinnant's algorithm).
    let z = days - 25569 + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let date = format!("{y:04}-{m:02}-{d:02}");
    let secs = ((serial - serial.floor()) * 86400.0).round() as i64;
    if secs == 0 {
        date
    } else {
        format!(
            "{date} {:02}:{:02}:{:02}",
            secs / 3600,
            secs / 60 % 60,
            secs % 60
        )
    }
}

/// Writes a sheet as CSV (dates as ISO text) for DuckDB to read.
fn sheet_to_csv(path: &Path, sheet: &str, out: &Path) -> Result<(), CoreError> {
    let mut wb = open_workbook_auto(path).map_err(|e| {
        CoreError::Invalid(format!(
            "couldn't open {} as a workbook: {e}",
            path.display()
        ))
    })?;
    let range = wb
        .worksheet_range(sheet)
        .map_err(|e| CoreError::Invalid(format!("couldn't read the sheet \"{sheet}\": {e}")))?;
    let mut text = String::new();
    for row in range.rows() {
        text.push_str(&row.iter().map(csv_cell).collect::<Vec<_>>().join(","));
        text.push('\n');
    }
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| CoreError::Invalid(e.to_string()))?;
    }
    crate::atomic::write(out, text.as_bytes()).map_err(|e| CoreError::Invalid(e.to_string()))
}

/// A file's modification time and size, or a folder's newest matching file and count:
/// what changes when the data does.
pub fn stamp(project_dir: &str, source: &Source) -> Option<(u64, u64)> {
    let path = PathBuf::from(steps::resolve_path(project_dir, &source.path()));
    let meta = |p: &Path| {
        std::fs::metadata(p).ok().map(|m| {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            (t, m.len())
        })
    };
    match source {
        Source::Postgres { .. }
        | Source::Calendar { .. }
        | Source::Reference { .. }
        | Source::Table { .. } => None,
        Source::Folder { pattern, .. } => {
            let ext = pattern.trim_start_matches('*').to_lowercase();
            let entries = std::fs::read_dir(&path).ok()?;
            let mut newest = 0;
            let mut count = 0;
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                if name.ends_with(&ext)
                    && let Some((t, _)) = meta(&e.path())
                {
                    newest = newest.max(t);
                    count += 1;
                }
            }
            Some((newest, count))
        }
        _ => meta(&path),
    }
}

/// The content of a source: a file's bytes, or a folder's matching file names and
/// sizes. Copying a project changes modification times, not content.
pub fn content_hash(project_dir: &str, source: &Source) -> Option<u64> {
    use std::io::Read;
    let path = PathBuf::from(steps::resolve_path(project_dir, &source.path()));
    let mut h: u64 = 0xcbf29ce484222325;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100000001b3);
        }
    };
    match source {
        Source::Postgres { .. }
        | Source::Calendar { .. }
        | Source::Reference { .. }
        | Source::Table { .. } => return None,
        Source::Folder { pattern, .. } => {
            let ext = pattern.trim_start_matches('*').to_lowercase();
            let mut files: Vec<(String, u64)> = std::fs::read_dir(&path)
                .ok()?
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let len = e.metadata().ok()?.len();
                    name.to_lowercase().ends_with(&ext).then_some((name, len))
                })
                .collect();
            files.sort();
            for (n, l) in files {
                feed(n.as_bytes());
                feed(&l.to_le_bytes());
            }
        }
        _ => {
            let mut f = std::fs::File::open(&path).ok()?;
            let mut buf = vec![0; 1 << 16];
            loop {
                let n = f.read(&mut buf).ok()?;
                if n == 0 {
                    break;
                }
                feed(&buf[..n]);
            }
        }
    }
    Some(h)
}

/// A source as loaded: its modification time and size, and its content's hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub mtime: u64,
    pub size: u64,
    #[serde(default)]
    pub hash: Option<u64>,
}

/// Stamps a source now (reads it whole to hash it).
pub fn full_stamp(project_dir: &str, source: &Source) -> Option<Stamp> {
    let (mtime, size) = stamp(project_dir, source)?;
    Some(Stamp {
        mtime,
        size,
        hash: content_hash(project_dir, source),
    })
}

/// Reads the start of a CSV file for what DuckDB doesn't detect: UTF-16 (by its byte
/// order mark) and Windows' Western European text (bytes that aren't UTF-8), and
/// European numbers ("1.234,5") in a file separated by semicolons.
pub fn detect_csv(file: &Path) -> steps::CsvDetected {
    use std::io::Read;
    let mut head = Vec::new();
    let Ok(f) = std::fs::File::open(file) else {
        return Default::default();
    };
    let size = f.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
    let _ = f.take(256 << 10).read_to_end(&mut head);
    let (encoding, text) = if head.starts_with(&[0xFF, 0xFE]) || head.starts_with(&[0xFE, 0xFF]) {
        let le = head[0] == 0xFF;
        let units: Vec<u16> = head[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| {
                if le {
                    u16::from_le_bytes(c)
                } else {
                    u16::from_be_bytes(c)
                }
            })
            .collect();
        (Some("utf-16"), String::from_utf16_lossy(&units))
    } else {
        match std::str::from_utf8(&head) {
            Ok(t) => (None, t.to_string()),
            // Cut through a character at the end of what was read: still UTF-8.
            Err(e) if e.error_len().is_none() => (
                None,
                String::from_utf8_lossy(&head[..e.valid_up_to()]).into_owned(),
            ),
            Err(_) => (Some("latin-1"), head.iter().map(|&b| b as char).collect()),
        }
    };
    steps::CsvDetected {
        encoding: encoding.map(String::from),
        decimal: european_numbers(&text).then(|| ",".to_string()),
        whole: false,
        ragged: ragged(&text, size as usize > head.len()),
    }
}

/// Whether rows below the header have a different number of values than it (title
/// lines above the header, which DuckDB skips, don't count). Quoted values may hold
/// delimiters and line breaks.
fn ragged(text: &str, cut: bool) -> bool {
    let delim = [',', ';', '\t', '|']
        .into_iter()
        .max_by_key(|&d| {
            text.lines()
                .take(50)
                .map(|l| l.matches(d).count())
                .sum::<usize>()
        })
        .unwrap_or(',');
    let mut counts = Vec::new();
    let (mut fields, mut quoted, mut any) = (1, false, false);
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c == delim && !quoted => fields += 1,
            '\n' if !quoted => {
                if any {
                    counts.push(fields);
                }
                (fields, any) = (1, false);
                continue;
            }
            '\r' => continue,
            _ => {}
        }
        any = true;
    }
    // The last line may be cut off where reading stopped.
    if any && !cut {
        counts.push(fields);
    }
    let Some(&width) = counts
        .iter()
        .max_by_key(|&&n| counts.iter().filter(|&&m| m == n).count())
    else {
        return false;
    };
    let body = counts.iter().position(|&n| n == width).unwrap_or(0);
    counts[body..].iter().any(|&n| n != width)
}

/// Whether a file separated by semicolons writes its numbers "1.234,5": some values
/// have a decimal comma and none a decimal point.
fn european_numbers(text: &str) -> bool {
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(200)
        .collect();
    let count = |c: char| lines.iter().map(|l| l.matches(c).count()).sum::<usize>();
    if count(';') <= count(',') || count(';') < lines.len() {
        return false;
    }
    let (mut comma, mut point) = (0, 0);
    for v in lines.iter().flat_map(|l| l.split(';')) {
        let v = v.trim().trim_matches('"').trim_start_matches('-');
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if let Some((int, frac)) = v.rsplit_once(',') {
            if digits(frac) && int.split('.').all(digits) {
                comma += 1;
            }
        } else if let Some((int, frac)) = v.split_once('.') {
            // "1.234" could be a thousand; "1.5" is a decimal point.
            if digits(int) && digits(frac) && frac.len() != 3 {
                point += 1;
            }
        }
    }
    comma > 0 && point == 0
}

/// After a load failed on a value that doesn't fit its column's type (found far into
/// a CSV file, past what DuckDB reads to work out types): the same settings with the
/// whole file read for types, or None when that can't help.
pub fn whole_file_types(
    sheets: &BTreeMap<String, String>,
    query: &Query,
    error: &str,
) -> Option<BTreeMap<String, String>> {
    let Source::Csv { path, .. } = &query.source else {
        return None;
    };
    if !error.contains("Conversion Error") && !error.contains("Could not convert") {
        return None;
    }
    let key = steps::csv_key(path);
    let mut found = steps::CsvDetected::decode(sheets.get(&key)?);
    if found.whole {
        return None;
    }
    found.whole = true;
    let mut out = sheets.clone();
    out.insert(key, found.encode());
    Some(out)
}

/// Caches every Excel sheet the queries read (again when the workbook changed) and
/// returns where each is, for `Ctx::sheets`, with what reading each CSV file's start
/// found (see `detect_csv`).
pub fn prepare_sheets(
    project_dir: &str,
    cache: &Path,
    queries: &[Query],
) -> Result<BTreeMap<String, String>, CoreError> {
    let mut out = BTreeMap::new();
    for q in queries {
        if let Source::Csv {
            path,
            encoding,
            decimal,
            ..
        } = &q.source
        {
            let file = PathBuf::from(steps::resolve_path(project_dir, path));
            let mut found = detect_csv(&file);
            if encoding.is_some() {
                found.encoding = None;
            }
            if decimal.is_some() {
                found.decimal = None;
            }
            out.insert(steps::csv_key(path), found.encode());
            continue;
        }
        let Source::Excel { path, sheet, .. } = &q.source else {
            continue;
        };
        let key = steps::sheet_key(path, sheet);
        if out.contains_key(&key) {
            continue;
        }
        let file = PathBuf::from(steps::resolve_path(project_dir, path));
        let (mtime, size) = stamp(project_dir, &q.source)
            .ok_or_else(|| CoreError::Invalid(format!("the workbook {path} doesn't exist")))?;
        let mut h: u64 = 0xcbf29ce484222325;
        for b in format!("{key}\u{1}{mtime}\u{1}{size}").bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100000001b3);
        }
        let csv = cache.join("sheets").join(format!("{h:016x}.csv"));
        if !csv.exists() {
            sheet_to_csv(&file, sheet, &csv)?;
        }
        out.insert(key, csv.display().to_string());
    }
    Ok(out)
}

/// The DuckDB extensions the user has agreed to download, kept in charted's state
/// folder (one choice per user, not per project).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Consent {
    #[serde(default)]
    pub extensions: Vec<String>,
}

impl Consent {
    fn file(state_dir: &Path) -> PathBuf {
        state_dir.join("extensions.json")
    }

    pub fn read(state_dir: &Path) -> Self {
        std::fs::read_to_string(Self::file(state_dir))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn allow(state_dir: &Path, name: &str) -> Result<Self, CoreError> {
        let mut c = Self::read(state_dir);
        if !c.extensions.iter().any(|e| e == name) {
            c.extensions.push(name.to_string());
        }
        std::fs::create_dir_all(state_dir).map_err(|e| CoreError::Invalid(e.to_string()))?;
        crate::atomic::write(
            &Self::file(state_dir),
            serde_json::to_string_pretty(&c)
                .unwrap_or_default()
                .as_bytes(),
        )
        .map_err(|e| CoreError::Invalid(e.to_string()))?;
        Ok(c)
    }
}

/// What a source extension is, for the consent prompt.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExtensionNeeded {
    pub name: String,
    pub installed: bool,
}

fn installed(db: &Database, name: &str) -> bool {
    db.query_u64(&format!(
        "SELECT count(*) FROM duckdb_extensions() WHERE extension_name = {} AND installed",
        sql::string(name)
    ))
    .is_ok_and(|n| n > 0)
}

/// Loads the extensions the queries need. One not yet downloaded is installed only when
/// the user has agreed; otherwise this fails with code `consent` naming it.
pub fn load_extensions(
    db: &Database,
    queries: &[Query],
    consent: &Consent,
) -> Result<(), CoreError> {
    let mut names: Vec<&str> = queries
        .iter()
        .filter_map(|q| q.source.extension())
        .collect();
    names.sort();
    names.dedup();
    for name in names {
        if !installed(db, name) {
            if !consent.extensions.iter().any(|e| e == name) {
                return Err(CoreError::Consent(name.to_string()));
            }
            db.execute(&format!("INSTALL {name}")).map_err(|e| {
                CoreError::Invalid(format!("couldn't download DuckDB's {name} extension: {e}"))
            })?;
        }
        db.execute(&format!("LOAD {name}")).map_err(|e| {
            CoreError::Invalid(format!("couldn't load DuckDB's {name} extension: {e}"))
        })?;
    }
    Ok(())
}

const KEYRING_SERVICE: &str = "charted";

fn keyring_user(host: &str, port: u16, database: &str, user: &str) -> String {
    format!("postgresql://{user}@{host}:{port}/{database}")
}

/// Stores a PostgreSQL password in the desktop keyring.
pub fn set_password(
    host: &str,
    port: u16,
    database: &str,
    user: &str,
    password: &str,
) -> Result<(), CoreError> {
    keyring::Entry::new(KEYRING_SERVICE, &keyring_user(host, port, database, user))
        .and_then(|e| e.set_password(password))
        .map_err(|e| CoreError::Invalid(format!("couldn't save the password in the keyring: {e}")))
}

/// Attaches every PostgreSQL database the queries read (read only), with the password
/// from the keyring. A missing password fails with code `password`.
pub fn attach_postgres(db: &Database, queries: &[Query]) -> Result<(), CoreError> {
    for q in queries {
        let Source::Postgres {
            host,
            port,
            database,
            user,
            ..
        } = &q.source
        else {
            continue;
        };
        let alias = steps::postgres_alias(host, *port, database, user);
        let attached = db
            .query_u64(&format!(
                "SELECT count(*) FROM duckdb_databases() WHERE database_name = {}",
                sql::string(&alias)
            ))
            .unwrap_or(0)
            > 0;
        if attached {
            continue;
        }
        let password =
            keyring::Entry::new(KEYRING_SERVICE, &keyring_user(host, *port, database, user))
                .and_then(|e| e.get_password())
                .map_err(|_| CoreError::Password(format!("{user}@{host}:{port}/{database}")))?;
        let secret = format!("{alias}_secret");
        db.execute(&format!(
            "CREATE OR REPLACE SECRET {} (TYPE postgres, HOST {}, PORT {port}, DATABASE {}, USER {}, PASSWORD {}); ATTACH '' AS {} (TYPE postgres, SECRET {}, READ_ONLY)",
            sql::ident(&secret),
            sql::string(host),
            sql::string(database),
            sql::string(user),
            sql::string(&password),
            sql::ident(&alias),
            sql::ident(&secret)
        ))
        .map_err(|e| CoreError::Invalid(format!("couldn't connect to {host}:{port}/{database}: {e}")))?;
    }
    Ok(())
}

/// Gets everything ready to run the queries and returns the compile context's sheets.
pub fn prepare(
    db: &Database,
    project_dir: &str,
    cache: &Path,
    queries: &[Query],
    consent: &Consent,
) -> Result<BTreeMap<String, String>, CoreError> {
    load_extensions(db, queries, consent)?;
    attach_postgres(db, queries)?;
    prepare_sheets(project_dir, cache, queries)
}

/// The SQL of a query (up to `upto` steps), ready to run.
pub fn query_sql(
    project_dir: &str,
    queries: &[Query],
    sheets: &BTreeMap<String, String>,
    query: &Query,
    upto: Option<usize>,
) -> Result<String, CoreError> {
    let ctx = Ctx {
        project_dir,
        queries,
        sheets,
    };
    match upto {
        Some(n) => steps::to_sql_upto(query, n, &ctx),
        None => steps::to_sql(query, &ctx),
    }
    .map_err(|e| CoreError::Invalid(e.to_string()))
}

/// A source's state compared with when it was last loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SourceState {
    Current,
    Changed,
    Missing,
}

#[cfg(test)]
mod tests {
    #[test]
    fn excel_dates() {
        assert_eq!(super::excel_date(45658.0), "2025-01-01");
        assert_eq!(super::excel_date(45658.75), "2025-01-01 18:00:00");
        assert_eq!(super::excel_date(1.0), "1899-12-31");
    }

    fn b64(bytes: &[u8]) -> String {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn a_dropped_file_is_copied_into_the_project_in_parts() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, upload: &str, offset: u64, bytes: &[u8], last: bool| {
            super::put_file(dir.path(), name, upload, offset, &b64(bytes), last)
        };
        assert_eq!(
            put("orders.csv", "a1", 0, b"id,amount\n", false).unwrap(),
            None
        );
        assert_eq!(
            put("orders.csv", "a1", 10, b"1,20\n", true)
                .unwrap()
                .as_deref(),
            Some("data/orders.csv")
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("data/orders.csv")).unwrap(),
            "id,amount\n1,20\n"
        );
        // The same name again keeps both files.
        assert_eq!(
            put("orders.csv", "a2", 0, b"x\n", true).unwrap().as_deref(),
            Some("data/orders (2).csv")
        );
        // Nothing is left behind in the cache.
        assert_eq!(
            std::fs::read_dir(dir.path().join(".cache"))
                .unwrap()
                .count(),
            0
        );
    }

    fn csv_query(path: &str) -> super::Query {
        serde_json::from_value(serde_json::json!({
            "id": "q1",
            "name": "orders",
            "table": "orders",
            "source": { "kind": "csv", "path": path, "header": true },
            "steps": [],
        }))
        .unwrap()
    }

    #[test]
    fn a_cancelled_drop_takes_its_copy_away_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        // A file the project had before the drop, with the dropped file's name.
        std::fs::write(data.join("orders.csv"), "old\n").unwrap();
        let put = |upload: &str, bytes: &[u8]| {
            super::put_file(dir.path(), "orders.csv", upload, 0, &b64(bytes), true)
                .unwrap()
                .unwrap()
        };
        assert_eq!(put("u1", b"a\n1\n"), "data/orders (2).csv");
        // An id that made nothing removes nothing; neither does one that is no id.
        assert!(!super::discard_file(dir.path(), "u9", &[]).unwrap());
        assert!(super::discard_file(dir.path(), "../u1", &[]).is_err());
        assert!(super::discard_file(dir.path(), "", &[]).is_err());
        // Another project's upload of the same id is not this one's.
        let other = tempfile::tempdir().unwrap();
        assert!(!super::discard_file(other.path(), "u1", &[]).unwrap());
        assert!(data.join("orders (2).csv").exists());
        // Cancelled: the copy goes, the file that was there before stays.
        assert!(super::discard_file(dir.path(), "u1", &[]).unwrap());
        assert!(!data.join("orders (2).csv").exists());
        assert_eq!(
            std::fs::read_to_string(data.join("orders.csv")).unwrap(),
            "old\n"
        );
        // Once only: a file put there under the same name later is not the upload's.
        std::fs::write(data.join("orders (2).csv"), "a\n1\n").unwrap();
        assert!(!super::discard_file(dir.path(), "u1", &[]).unwrap());
        assert!(data.join("orders (2).csv").exists());
        std::fs::remove_file(data.join("orders (2).csv")).unwrap();

        // A copy a query reads is kept, by a relative path or an absolute one.
        assert_eq!(put("u2", b"b\n"), "data/orders (2).csv");
        let reads = [csv_query("data/orders (2).csv")];
        assert!(!super::discard_file(dir.path(), "u2", &reads).unwrap());
        assert!(data.join("orders (2).csv").exists());
        assert_eq!(put("u3", b"c\n"), "data/orders (3).csv");
        let absolute = data.join("orders (3).csv");
        let reads = [csv_query(&absolute.to_string_lossy())];
        assert!(!super::discard_file(dir.path(), "u3", &reads).unwrap());
        assert!(absolute.exists());
        // So is one in a folder a query combines.
        assert_eq!(put("u4", b"d\n"), "data/orders (4).csv");
        let folder: super::Query = serde_json::from_value(serde_json::json!({
            "id": "q2",
            "name": "all",
            "table": "all",
            "source": { "kind": "folder", "path": "data", "pattern": "*.csv" },
            "steps": [],
        }))
        .unwrap();
        assert!(!super::discard_file(dir.path(), "u4", &[folder]).unwrap());
        assert!(data.join("orders (4).csv").exists());
        // A query that reads another file doesn't keep it.
        assert_eq!(put("u5", b"e\n"), "data/orders (5).csv");
        assert!(super::discard_file(dir.path(), "u5", &[csv_query("data/orders.csv")]).unwrap());
        assert!(!data.join("orders (5).csv").exists());
        // A copy that was changed since (another size) is no longer the upload's.
        assert_eq!(put("u6", b"f\n"), "data/orders (5).csv");
        std::fs::write(data.join("orders (5).csv"), "edited by hand\n").unwrap();
        assert!(!super::discard_file(dir.path(), "u6", &[]).unwrap());
        assert!(data.join("orders (5).csv").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_discard_never_follows_a_link_out_of_the_data_folder() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("keep.csv");
        std::fs::write(&target, "x\n").unwrap();
        super::put_file(dir.path(), "orders.csv", "s1", 0, &b64(b"x\n"), true).unwrap();
        // The copy is swapped for a link to a file of the same size elsewhere.
        let copy = dir.path().join("data/orders.csv");
        std::fs::remove_file(&copy).unwrap();
        std::os::unix::fs::symlink(&target, &copy).unwrap();
        assert!(!super::discard_file(dir.path(), "s1", &[]).unwrap());
        assert!(target.exists());
        assert!(std::fs::symlink_metadata(&copy).is_ok());
    }

    #[test]
    fn a_dropped_file_is_refused_when_it_is_not_plain_data() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, upload: &str, offset: u64, last: bool| {
            super::put_file(dir.path(), name, upload, offset, &b64(b"x"), last)
        };
        for name in [
            "../orders.csv",
            "a/orders.csv",
            "a\\orders.csv",
            ".hidden.csv",
            "orders.exe",
            "orders",
            "C:orders.csv",
        ] {
            assert!(put(name, "a1", 0, true).is_err(), "{name}");
        }
        assert!(put("orders.csv", "../a1", 0, true).is_err());
        assert!(put("orders.csv", "", 0, true).is_err());
        // A part that doesn't follow the one before.
        assert!(put("orders.csv", "b1", 0, false).is_ok());
        assert!(put("orders.csv", "b1", 5, true).is_err());
        // Past the limit, by its offset alone.
        assert!(put("orders.csv", "c1", 0, false).is_ok());
        assert!(put("orders.csv", "c1", super::DROP_MAX, true).is_err());
        assert!(super::put_file(dir.path(), "orders.csv", "d1", 0, "not base64!", true).is_err());
        assert!(!dir.path().join("data").exists());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SourceStatus {
    pub query: String,
    pub name: String,
    pub path: String,
    pub state: SourceState,
}

/// Stamps of the sources as last loaded, by query id (kept in the project cache).
pub type Stamps = BTreeMap<String, Stamp>;

pub fn read_stamps(cache: &Path) -> Stamps {
    std::fs::read_to_string(cache.join("sources.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn write_stamps(cache: &Path, stamps: &Stamps) {
    let _ = crate::atomic::write(
        &cache.join("sources.json"),
        serde_json::to_string(stamps).unwrap_or_default().as_bytes(),
    );
}

type HashCache = std::collections::HashMap<(String, u64), Option<u64>>;

pub fn status(project_dir: &str, queries: &[Query], stamps: &Stamps) -> Vec<SourceStatus> {
    // Hashes of sources whose time changed, by path and time, so a poll hashes a file
    // once rather than every few seconds.
    static HASHES: std::sync::LazyLock<std::sync::Mutex<HashCache>> =
        std::sync::LazyLock::new(Default::default);
    queries
        .iter()
        .filter(|q| q.source.is_file())
        .map(|q| {
            let now = stamp(project_dir, &q.source);
            let state = match (now, stamps.get(&q.id)) {
                (None, _) => SourceState::Missing,
                (Some((mtime, size)), Some(was)) if (mtime, size) != (was.mtime, was.size) => {
                    // Only the time changed (a copy, a save of the same bytes): look inside.
                    let same = size == was.size
                        && was.hash.is_some()
                        && *HASHES
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .entry((q.source.path(), mtime))
                            .or_insert_with(|| content_hash(project_dir, &q.source))
                            == was.hash;
                    if same {
                        SourceState::Current
                    } else {
                        SourceState::Changed
                    }
                }
                _ => SourceState::Current,
            };
            SourceStatus {
                query: q.id.clone(),
                name: q.name.clone(),
                path: q.source.path(),
                state,
            }
        })
        .collect()
}
