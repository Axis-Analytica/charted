//! Writes a query's whole result to a CSV, Excel or Parquet file, without holding it in
//! memory.
//!
//! The query runs once, into a temporary table of the export's own connection (which
//! spills to the project's spill folder when it is large). So an error in the last row
//! shows before anything is written, the number of rows is known, and every format is
//! written from the same rows. The file is written beside its target under a temporary
//! name and moved into place at the end; whatever goes wrong before that, or a cancel,
//! removes it and leaves an older file at the target as it was.
//!
//! What each format does to a value:
//! - **CSV**: UTF-8 with a header row, commas, and quotes where a value needs them. A
//!   blank is empty, an empty text is `""`. Whole numbers have no `.0`. Text that a
//!   spreadsheet would run as a formula gets an apostrophe in front, unless the caller
//!   says not to (`guard`); numbers never do. `Written::guarded` says how many, so that
//!   nothing changes silently.
//! - **Excel**: text is written as text cells, which Excel never runs, so it is left as it
//!   is. Numbers and dates are real ones with the field's number format. What a cell can't
//!   hold exactly is text instead of a changed value: whole numbers and decimals of more
//!   than 15 digits, dates outside 1900 to 9999, NaN and infinity. A sheet holds 1,048,576
//!   rows; more go on further sheets, each with the header row.
//! - **Parquet**: DuckDB's types, with 128-bit integers as 64-bit ones where they fit and
//!   as DECIMAL(38,0) where they don't (DuckDB would round them to a double).

use duckdb::Connection;
use duckdb::types::ValueRef;
use rust_xlsxwriter::{Format, Workbook, XlsxError};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::db::DbError;
use crate::sql;

/// The rows of an Excel sheet, header included.
pub const EXCEL_ROWS: u64 = 1_048_576;
const EXCEL_COLUMNS: usize = 16_384;
/// The longest text of an Excel cell, in UTF-16 units.
const EXCEL_TEXT: usize = 32_767;
/// Excel keeps 15 digits of a number.
const EXCEL_DIGITS: usize = 15;
/// Rows read at a time for a file charted writes itself.
const CHUNK: u64 = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    /// `guard`: text that starts like a formula gets an apostrophe in front.
    Csv {
        guard: bool,
    },
    Excel,
    Parquet,
}

/// A column of the file; the query's columns are read by place.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileColumn {
    pub name: String,
    /// Holds whole numbers, which the query may give as doubles.
    pub whole: bool,
    /// The field's number format, as Power BI writes it.
    pub number_format: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Written {
    pub rows: u64,
    /// Sheets of an Excel file.
    pub sheets: u32,
    /// Texts that got an apostrophe in front (CSV), names of columns included.
    pub guarded: u64,
    /// Numbers and dates written as text, since a cell can't hold them (Excel).
    pub as_text: u64,
}

/// The unfinished file: removed when dropped, unless it was moved into place.
struct Part {
    path: PathBuf,
    done: bool,
}

impl Part {
    fn beside(target: &Path) -> Result<Self, DbError> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let name = target
            .file_name()
            .filter(|_| !target.is_dir())
            .ok_or_else(|| DbError::Export(format!("{} isn't a file name", target.display())))?;
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let part = format!(
            ".{}.{}-{n}.part",
            name.to_string_lossy(),
            std::process::id()
        );
        Ok(Self {
            path: target.with_file_name(part),
            done: false,
        })
    }

    fn finish(mut self, target: &Path) -> Result<(), DbError> {
        std::fs::rename(&self.path, target).map_err(|e| cannot_write(target, &e))?;
        self.done = true;
        Ok(())
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.done {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn cannot_write(target: &Path, e: &dyn std::fmt::Display) -> DbError {
    DbError::Export(format!("couldn't write {}: {e}", target.display()))
}

/// A column of the temporary table: its name there, and its DuckDB type.
struct Source {
    name: String,
    duckdb_type: String,
}

impl Source {
    fn is_text(&self) -> bool {
        self.duckdb_type == "VARCHAR" || self.duckdb_type.starts_with("ENUM")
    }

    fn is_float(&self) -> bool {
        matches!(self.duckdb_type.as_str(), "DOUBLE" | "FLOAT")
    }
}

/// Text a spreadsheet may run as a formula when it opens a CSV: it starts with `=`, `+`,
/// `-`, `@` (or their full-width forms), a tab or a line break. Not a number written as
/// text ("-5", "+1.5"), nor a sign on its own, which stay what they are there too.
const RISKY: &str = "^[=+\\-@\\t\\r\\n＝＋－＠]";
const HARMLESS: &str = "^[+\\-]([0-9]+([.,][0-9]+)*)?$";

/// The same rule for a column's name.
fn risky_name(name: &str) -> bool {
    name.starts_with(['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠'])
        && name.parse::<f64>().is_err()
        && !matches!(name, "+" | "-")
}

/// Runs `query` and writes every row of it to `target`. `columns` name the query's
/// columns in order. `spill` is a folder for what doesn't fit in memory. `cancelled` is
/// asked between steps; interrupting `conn` stops a step that is running.
pub fn write(
    conn: &Connection,
    query: &str,
    columns: &[FileColumn],
    format: FileFormat,
    target: &Path,
    spill: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Written, DbError> {
    let check = || {
        if cancelled() {
            Err(DbError::Cancelled)
        } else {
            Ok(())
        }
    };
    if columns.is_empty() {
        return Err(DbError::Export("there are no columns to export".into()));
    }
    if format == FileFormat::Excel && columns.len() > EXCEL_COLUMNS {
        return Err(DbError::Export(format!(
            "an Excel sheet holds {EXCEL_COLUMNS} columns and there are {}; export CSV or Parquet instead",
            columns.len()
        )));
    }
    // A field can be renamed to nothing; a file's column can't.
    let columns: &[FileColumn] = &columns
        .iter()
        .enumerate()
        .map(|(i, c)| match c.name.is_empty() {
            true => FileColumn {
                name: format!("Column {}", i + 1),
                ..c.clone()
            },
            false => c.clone(),
        })
        .collect::<Vec<_>>();
    let part = Part::beside(target)?;
    // Before the query, which can take a while: a folder that can't be written to.
    std::fs::File::create(&part.path).map_err(|e| cannot_write(target, &e))?;
    conn.execute_batch(&format!(
        "CREATE TEMP TABLE charted_export AS {}",
        crate::db::fits(query)?
    ))?;
    check()?;
    let sources = describe(conn)?;
    if sources.len() != columns.len() {
        return Err(DbError::Export(
            "the query's columns don't match the visual's".into(),
        ));
    }
    let mut out = Written {
        rows: count(conn, "count(*)")?,
        ..Default::default()
    };
    match format {
        FileFormat::Csv { guard } => csv(conn, &sources, columns, guard, &part.path, &mut out)?,
        FileFormat::Parquet => parquet(conn, &sources, columns, &part.path)?,
        FileFormat::Excel => excel(
            conn, &sources, columns, &part.path, target, spill, cancelled, &mut out,
        )?,
    }
    check()?;
    part.finish(target)?;
    Ok(out)
}

fn describe(conn: &Connection) -> Result<Vec<Source>, DbError> {
    let mut stmt = conn.prepare("DESCRIBE charted_export")?;
    let rows = stmt.query_map([], |r| {
        Ok(Source {
            name: sql::ident(&r.get::<_, String>(0)?),
            duckdb_type: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn count(conn: &Connection, what: &str) -> Result<u64, DbError> {
    let n: i64 = conn.query_row(
        &format!("SELECT coalesce({what}, 0)::BIGINT FROM charted_export"),
        [],
        |r| r.get(0),
    )?;
    Ok(n as u64)
}

/// COPYs the temporary table's columns, each as `pick` writes it, in their order.
fn copy(
    conn: &Connection,
    picks: &[(String, String)],
    path: &Path,
    options: &str,
) -> Result<(), DbError> {
    let list: Vec<String> = picks
        .iter()
        .map(|(expr, name)| format!("{expr} AS {}", sql::ident(name)))
        .collect();
    conn.execute_batch(&format!(
        "COPY (SELECT {} FROM charted_export) TO {} ({options}, USE_TMP_FILE false)",
        list.join(", "),
        sql::string(&path.display().to_string())
    ))?;
    Ok(())
}

fn csv(
    conn: &Connection,
    sources: &[Source],
    columns: &[FileColumn],
    guard: bool,
    path: &Path,
    out: &mut Written,
) -> Result<(), DbError> {
    let risky = |c: &str| {
        format!("(regexp_matches({c}, '{RISKY}') AND NOT regexp_full_match({c}, '{HARMLESS}'))")
    };
    let mut picks = Vec::new();
    let mut counts = Vec::new();
    for (s, c) in sources.iter().zip(columns) {
        let x = &s.name;
        let expr = if s.is_text() && guard {
            let x = &format!("CAST({x} AS VARCHAR)");
            counts.push(format!("count(*) FILTER (WHERE {})", risky(x)));
            format!("CASE WHEN {} THEN '''' || {x} ELSE {x} END", risky(x))
        } else if s.is_float() {
            format!(
                "CASE WHEN {x} = trunc({x}) AND abs({x}) < 1e15 THEN CAST(CAST({x} AS BIGINT) AS VARCHAR) ELSE CAST({x} AS VARCHAR) END"
            )
        } else {
            x.clone()
        };
        let name = if guard && risky_name(&c.name) {
            out.guarded += 1;
            format!("'{}", c.name)
        } else {
            c.name.clone()
        };
        picks.push((expr, name));
    }
    if !counts.is_empty() {
        out.guarded += count(conn, &counts.join(" + "))?;
    }
    copy(conn, &picks, path, "FORMAT csv, HEADER true")
}

fn parquet(
    conn: &Connection,
    sources: &[Source],
    columns: &[FileColumn],
    path: &Path,
) -> Result<(), DbError> {
    let mut picks = Vec::new();
    for (s, c) in sources.iter().zip(columns) {
        let x = &s.name;
        let all = |test: &str| -> Result<bool, DbError> {
            Ok(count(
                conn,
                &format!("CAST(bool_and({x} IS NULL OR ({test})) AS INTEGER)"),
            )? == 1)
        };
        let expr = match s.duckdb_type.as_str() {
            // A double holds every whole number up to 2^53.
            "DOUBLE"
                if c.whole
                    && all(&format!(
                        "{x} = trunc({x}) AND abs({x}) <= 9007199254740992"
                    ))? =>
            {
                format!("CAST({x} AS BIGINT)")
            }
            "HUGEINT" | "UHUGEINT" => {
                if all(&format!("TRY_CAST({x} AS BIGINT) IS NOT NULL"))? {
                    format!("CAST({x} AS BIGINT)")
                } else {
                    format!("CAST({x} AS DECIMAL(38, 0))")
                }
            }
            _ => x.clone(),
        };
        picks.push((expr, c.name.clone()));
    }
    copy(conn, &picks, path, "FORMAT parquet")
}

/// How a column is read for Excel, and written.
#[derive(Clone, Copy, PartialEq)]
enum Cell {
    Text,
    Bool,
    Double,
    /// A whole number as BIGINT.
    Whole,
    /// A number as text, exactly as it is.
    Digits,
    /// Days since 1970.
    Date,
    /// Microseconds since 1970.
    DateTime,
    /// Microseconds since midnight.
    Time,
}

fn excel_cell(s: &Source) -> (Cell, String) {
    let x = &s.name;
    match s.duckdb_type.as_str() {
        "BOOLEAN" => (Cell::Bool, x.clone()),
        "DOUBLE" | "FLOAT" => (Cell::Double, format!("CAST({x} AS DOUBLE)")),
        "TINYINT" | "SMALLINT" | "INTEGER" | "BIGINT" | "UTINYINT" | "USMALLINT" | "UINTEGER" => {
            (Cell::Whole, format!("CAST({x} AS BIGINT)"))
        }
        "UBIGINT" | "HUGEINT" | "UHUGEINT" => (Cell::Digits, format!("CAST({x} AS VARCHAR)")),
        t if t.starts_with("DECIMAL") => (Cell::Digits, format!("CAST({x} AS VARCHAR)")),
        "DATE" => (
            Cell::Date,
            format!("CAST({x} - DATE '1970-01-01' AS BIGINT)"),
        ),
        "TIMESTAMP" | "TIMESTAMP_S" | "TIMESTAMP_MS" | "TIMESTAMP_NS" => {
            (Cell::DateTime, format!("epoch_us(CAST({x} AS TIMESTAMP))"))
        }
        "TIME" => (Cell::Time, format!("epoch_us({x})")),
        // A time with a zone, a list, a structure: as DuckDB writes them.
        _ => (Cell::Text, format!("CAST({x} AS VARCHAR)")),
    }
}

/// Excel's serial number of a date, or None outside what Excel can show (1900 to 9999).
/// Excel counts a 29 February 1900 that never was, so dates before March 1900 are one
/// lower than the days since 1899-12-30.
fn excel_serial(days: i64) -> Option<i64> {
    let n = days + 25_569;
    match n {
        2..=60 => Some(n - 1),
        61..=2_958_465 => Some(n),
        _ => None,
    }
}

/// `yyyy-mm-dd` of a day since 1970 (the proleptic Gregorian calendar).
fn iso_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

const DAY_US: i64 = 86_400_000_000;

fn iso_time(us: i64) -> String {
    let (s, f) = (us / 1_000_000, us % 1_000_000);
    let t = format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    if f == 0 { t } else { format!("{t}.{f:06}") }
}

/// A Power BI number format as Excel's, when it is made only of what both read alike:
/// digits, separators, percent, signs, currency signs and quoted text. A format Excel
/// doesn't know would make it refuse the file.
fn excel_format(f: &str) -> Option<String> {
    let f = f.trim();
    if f.is_empty() || f.len() > 200 || f.split(';').count() > 3 || !f.contains(['0', '#']) {
        return None;
    }
    let mut chars = f.chars();
    while let Some(c) = chars.next() {
        match c {
            '0' | '#' | ',' | '.' | '%' | ';' | '(' | ')' | '-' | '+' | ' ' | '$' | '€' | '£'
            | '¥' => {}
            '\\' => {
                chars.next()?;
            }
            '"' => {
                chars.by_ref().find(|c| *c == '"')?;
            }
            _ => return None,
        }
    }
    Some(f.to_string())
}

/// Stops writing the file when the export is cancelled.
struct Cancellable<'a, W> {
    to: W,
    cancelled: &'a (dyn Fn() -> bool + Sync),
}

impl<W: Write> Write for Cancellable<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if (self.cancelled)() {
            return Err(std::io::Error::other("cancelled"));
        }
        self.to.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.to.flush()
    }
}

#[allow(clippy::too_many_arguments)]
fn excel(
    conn: &Connection,
    sources: &[Source],
    columns: &[FileColumn],
    path: &Path,
    target: &Path,
    spill: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
    out: &mut Written,
) -> Result<(), DbError> {
    let fail = |e: XlsxError| {
        if cancelled() {
            DbError::Cancelled
        } else {
            cannot_write(target, &e)
        }
    };
    let cells: Vec<(Cell, String)> = sources.iter().map(excel_cell).collect();
    let formats: Vec<Option<Format>> = cells
        .iter()
        .zip(columns)
        .map(|((cell, _), c)| {
            let number = |f: &str| Some(Format::new().set_num_format(f));
            match cell {
                Cell::Date => number("yyyy-mm-dd"),
                Cell::DateTime => number("yyyy-mm-dd hh:mm:ss"),
                Cell::Time => number("hh:mm:ss"),
                Cell::Double | Cell::Whole | Cell::Digits => {
                    number(&excel_format(c.number_format.as_deref()?)?)
                }
                Cell::Text | Cell::Bool => None,
            }
        })
        .collect();
    let list: Vec<&str> = cells.iter().map(|(_, x)| x.as_str()).collect();
    let bold = Format::new().set_bold();
    let mut book = Workbook::new();
    std::fs::create_dir_all(spill).map_err(|e| cannot_write(spill, &e))?;
    book.set_tempdir(spill).map_err(fail)?;

    let per_sheet = EXCEL_ROWS - 1;
    let sheets = out.rows.div_ceil(per_sheet).max(1);
    for n in 0..sheets {
        let sheet = book.add_worksheet_with_constant_memory().map_err(fail)?;
        let name = if n == 0 {
            "Data".to_string()
        } else {
            format!("Data {}", n + 1)
        };
        sheet.set_name(name).map_err(fail)?;
        sheet.set_freeze_panes(1, 0).map_err(fail)?;
        for (i, c) in columns.iter().enumerate() {
            // Wide enough for the name and most values; Excel shows ##### otherwise.
            let least = if cells[i].0 == Cell::DateTime { 20 } else { 12 };
            let width = c.name.chars().count().clamp(least, 40) as f64;
            sheet.set_column_width(i as u16, width).map_err(fail)?;
            sheet
                .write_string_with_format(0, i as u16, &c.name, &bold)
                .map_err(fail)?;
        }
        let end = ((n + 1) * per_sheet).min(out.rows);
        let mut from = n * per_sheet;
        let mut row: u32 = 0;
        while from < end {
            if cancelled() {
                return Err(DbError::Cancelled);
            }
            let to = (from + CHUNK).min(end);
            // `rowid` is a row's place in the temporary table.
            let mut stmt = conn.prepare(&format!(
                "SELECT {} FROM charted_export WHERE rowid >= {from} AND rowid < {to} ORDER BY rowid",
                list.join(", ")
            ))?;
            let mut rows = stmt.query([])?;
            while let Some(r) = rows.next()? {
                row += 1;
                for (i, (cell, _)) in cells.iter().enumerate() {
                    let col = i as u16;
                    let v = r.get_ref(i)?;
                    let number = match (cell, v) {
                        (_, ValueRef::Null) => continue,
                        (Cell::Bool, ValueRef::Boolean(b)) => {
                            sheet.write_boolean(row, col, b).map_err(fail)?;
                            continue;
                        }
                        (Cell::Text, ValueRef::Text(t)) => {
                            let t = String::from_utf8_lossy(t);
                            if t.len() > EXCEL_TEXT && t.encode_utf16().count() > EXCEL_TEXT {
                                return Err(DbError::Export(format!(
                                    "a text in {} is longer than the {EXCEL_TEXT} characters an Excel cell holds; export CSV or Parquet instead",
                                    columns[i].name
                                )));
                            }
                            sheet.write_string(row, col, t).map_err(fail)?;
                            continue;
                        }
                        (Cell::Double, ValueRef::Double(x)) if x.is_finite() => Ok(x),
                        (Cell::Double, ValueRef::Double(x)) => Err(match x {
                            x if x.is_nan() => "NaN".to_string(),
                            x if x > 0.0 => "Infinity".into(),
                            _ => "-Infinity".into(),
                        }),
                        (Cell::Whole, ValueRef::BigInt(x)) => {
                            if x.unsigned_abs() < 10u64.pow(EXCEL_DIGITS as u32) {
                                Ok(x as f64)
                            } else {
                                Err(x.to_string())
                            }
                        }
                        (Cell::Digits, ValueRef::Text(t)) => {
                            let t = String::from_utf8_lossy(t).into_owned();
                            // A decimal's zeros at the end say nothing.
                            let short = match t.contains('.') {
                                true => t.trim_end_matches('0').trim_end_matches('.'),
                                false => &t,
                            };
                            let digits = short
                                .trim_start_matches(['-', '0', '.'])
                                .bytes()
                                .filter(u8::is_ascii_digit)
                                .count();
                            match short.parse::<f64>() {
                                Ok(x) if digits <= EXCEL_DIGITS => Ok(x),
                                _ => Err(t),
                            }
                        }
                        (Cell::Date, ValueRef::BigInt(d)) => {
                            excel_serial(d).map(|n| n as f64).ok_or_else(|| iso_date(d))
                        }
                        (Cell::DateTime, ValueRef::BigInt(us)) => {
                            let (d, t) = (us.div_euclid(DAY_US), us.rem_euclid(DAY_US));
                            excel_serial(d)
                                .map(|n| n as f64 + t as f64 / DAY_US as f64)
                                .ok_or_else(|| format!("{} {}", iso_date(d), iso_time(t)))
                        }
                        (Cell::Time, ValueRef::BigInt(us)) => Ok(us as f64 / DAY_US as f64),
                        (_, v) => {
                            return Err(DbError::Export(format!(
                                "{} holds a value Excel can't: {:?}",
                                columns[i].name,
                                v.data_type()
                            )));
                        }
                    };
                    match (number, &formats[i]) {
                        (Ok(x), Some(f)) => sheet.write_number_with_format(row, col, x, f),
                        (Ok(x), None) => sheet.write_number(row, col, x),
                        (Err(text), _) => {
                            out.as_text += 1;
                            sheet.write_string(row, col, text)
                        }
                    }
                    .map_err(fail)?;
                }
            }
            from = to;
        }
    }
    out.sheets = sheets as u32;
    let file = std::fs::File::create(path).map_err(|e| cannot_write(target, &e))?;
    let mut to = Cancellable {
        to: std::io::BufWriter::new(file),
        cancelled,
    };
    book.save_to_writer(&mut to).map_err(fail)?;
    to.flush().map_err(|e| cannot_write(target, &e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Database, DbOptions};
    use calamine::{Data, Reader};
    use std::sync::atomic::Ordering;

    struct Dir {
        dir: tempfile::TempDir,
        db: Database,
    }

    impl Dir {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
                db: Database::open(None, &DbOptions::default()).unwrap(),
            }
        }

        fn write(&self, query: &str, names: &[&str], f: FileFormat) -> Result<Written, DbError> {
            let columns: Vec<FileColumn> = names
                .iter()
                .map(|n| FileColumn {
                    name: n.to_string(),
                    ..Default::default()
                })
                .collect();
            self.columns(query, &columns, f)
        }

        fn columns(
            &self,
            query: &str,
            columns: &[FileColumn],
            f: FileFormat,
        ) -> Result<Written, DbError> {
            let conn = self.db.connection().unwrap();
            write(
                &conn,
                query,
                columns,
                f,
                &self.file(),
                &self.dir.path().join("spill"),
                &|| false,
            )
        }

        fn file(&self) -> PathBuf {
            self.dir.path().join("out.file")
        }

        fn text(&self) -> String {
            std::fs::read_to_string(self.file()).unwrap()
        }

        /// Files in the folder, the spill folder aside.
        fn names(&self) -> Vec<String> {
            let mut n: Vec<String> = std::fs::read_dir(self.dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| n != "spill")
                .collect();
            n.sort();
            n
        }

        fn sheets(&self) -> Vec<(String, Vec<Vec<Data>>)> {
            let mut book: calamine::Xlsx<_> = calamine::open_workbook(self.file()).unwrap();
            book.worksheets()
                .into_iter()
                .map(|(n, r)| (n, r.rows().map(|r| r.to_vec()).collect()))
                .collect()
        }
    }

    const CSV: FileFormat = FileFormat::Csv { guard: true };

    #[test]
    fn csv_quotes_and_tells_blank_from_empty_text() {
        let d = Dir::new();
        let w = d
            .write(
                "SELECT * FROM (VALUES (1, 'a,b', 2.0::DOUBLE), (2, 'say \"hi\"', 0.1), (3, E'two\\nlines', NULL), (4, NULL, -3), (5, '', 1e300)) t(a, b, c)",
                &["No.", "Text, quoted", "Value"],
                CSV,
            )
            .unwrap();
        assert_eq!((w.rows, w.guarded), (5, 0));
        assert_eq!(
            d.text(),
            "No.,\"Text, quoted\",Value\n1,\"a,b\",2\n2,\"say \"\"hi\"\"\",0.1\n3,\"two\nlines\",\n4,,-3\n5,\"\",1e+300\n"
        );
        assert_eq!(d.names(), ["out.file"]);
    }

    #[test]
    fn csv_guards_text_that_a_spreadsheet_would_run_and_counts_it() {
        let d = Dir::new();
        let query = "SELECT * FROM (VALUES ('=1+1', -5), ('+cmd|x', 5), ('-2+3', 1), ('@SUM(A1)', 2), (E'\\t=1', 3), ('＝1', 4), ('-5', 5), ('+1.5', 6), ('-', 7), ('a=b', 8), (NULL, 9)) t(a, b)";
        let w = d.write(query, &["=name", "-3"], CSV).unwrap();
        assert_eq!(w.guarded, 7);
        assert_eq!(
            d.text(),
            "'=name,-3\n'=1+1,-5\n'+cmd|x,5\n'-2+3,1\n'@SUM(A1),2\n'\t=1,3\n'＝1,4\n-5,5\n+1.5,6\n-,7\na=b,8\n,9\n"
        );
        // Without the guard the text is exactly the data.
        let w = d
            .write(query, &["=name", "-3"], FileFormat::Csv { guard: false })
            .unwrap();
        assert_eq!(w.guarded, 0);
        assert!(d.text().starts_with("=name,-3\n=1+1,-5\n"));
    }

    #[test]
    fn excel_keeps_types_and_never_changes_a_value_silently() {
        let d = Dir::new();
        let query = "SELECT * FROM (VALUES \
            ('=1+1', 12.5::DOUBLE, 7::BIGINT, true, DATE '2024-02-29', TIMESTAMP '2024-02-29 18:00:00', 1234.50::DECIMAL(38,2)), \
            (NULL, 'nan'::DOUBLE, 1234567890123456789, NULL, DATE '1850-01-02', TIMESTAMP '1899-01-01 06:30:00', 12345678901234567.89), \
            ('x', NULL, NULL, false, DATE '1900-01-01', NULL, NULL)) t(a, b, c, d, e, f, g)";
        let mut columns: Vec<FileColumn> = ["a", "b", "c", "d", "e", "f", "g"]
            .iter()
            .map(|n| FileColumn {
                name: n.to_string(),
                ..Default::default()
            })
            .collect();
        columns[1].number_format = Some("\\$#,0.00;(\\$#,0.00)".into());
        columns[2].number_format = Some("[>5]\"no\"".into());
        let w = d.columns(query, &columns, FileFormat::Excel).unwrap();
        assert_eq!((w.rows, w.sheets, w.as_text), (3, 1, 5));
        let sheets = d.sheets();
        assert_eq!(sheets[0].0, "Data");
        let r = &sheets[0].1;
        let text = |s: &str| Data::String(s.into());
        assert_eq!(r[1][0], text("=1+1"));
        assert_eq!(r[1][1], Data::Float(12.5));
        assert_eq!(r[1][2], Data::Float(7.0));
        assert_eq!(r[1][3], Data::Bool(true));
        assert_eq!(r[1][4].to_string(), "45351");
        assert_eq!(r[1][5].to_string(), "45351.75");
        assert_eq!(r[1][6], Data::Float(1234.5));
        assert_eq!(r[2][0], Data::Empty);
        assert_eq!(r[2][1], text("NaN"));
        assert_eq!(r[2][2], text("1234567890123456789"));
        assert_eq!(r[2][4], text("1850-01-02"));
        assert_eq!(r[2][5], text("1899-01-01 06:30:00"));
        assert_eq!(r[2][6], text("12345678901234567.89"));
        assert_eq!(r[3][3], Data::Bool(false));
        assert_eq!(r[3][4].to_string(), "1");
    }

    #[test]
    fn excel_refuses_a_text_it_would_have_to_cut_and_leaves_no_file() {
        let d = Dir::new();
        let e = d
            .write("SELECT repeat('x', 40000)", &["Note"], FileFormat::Excel)
            .unwrap_err();
        assert!(e.to_string().contains("a text in Note is longer"), "{e}");
        assert!(d.names().is_empty(), "{:?}", d.names());
    }

    #[test]
    fn excel_puts_rows_past_the_limit_on_another_sheet() {
        let d = Dir::new();
        let w = d
            .write(
                "SELECT range FROM range(1048580)",
                &["n"],
                FileFormat::Excel,
            )
            .unwrap();
        assert_eq!((w.rows, w.sheets), (1_048_580, 2));
        let sheets = d.sheets();
        assert_eq!(sheets[0].1.len() as u64, EXCEL_ROWS);
        assert_eq!(sheets[0].1[1_048_575][0], Data::Float(1_048_574.0));
        assert_eq!(sheets[1].0, "Data 2");
        assert_eq!(sheets[1].1[0][0], Data::String("n".into()));
        assert_eq!(sheets[1].1[1][0], Data::Float(1_048_575.0));
        assert_eq!(sheets[1].1.len(), 6);
    }

    #[test]
    fn parquet_keeps_types() {
        let d = Dir::new();
        let mut columns: Vec<FileColumn> = ["w", "x", "small", "large", "d", "t"]
            .iter()
            .map(|n| FileColumn {
                name: n.to_string(),
                ..Default::default()
            })
            .collect();
        columns[0].whole = true;
        d.columns(
            "SELECT 5::DOUBLE, 5::DOUBLE, 7::HUGEINT, 170141183460469231731687303715::HUGEINT, DATE '2024-01-02', ''",
            &columns,
            FileFormat::Parquet,
        )
        .unwrap();
        let from = format!("read_parquet('{}')", d.file().display());
        let types: Vec<String> =
            d.db.describe(&format!("SELECT * FROM {from}"))
                .unwrap()
                .into_iter()
                .map(|c| c.duckdb_type)
                .collect();
        assert_eq!(
            types,
            [
                "BIGINT",
                "DOUBLE",
                "BIGINT",
                "DECIMAL(38,0)",
                "DATE",
                "VARCHAR"
            ]
        );
        let row =
            d.db.json_rows(&format!("SELECT large::VARCHAR AS l, t FROM {from}"), None)
                .unwrap();
        assert_eq!(row[0], r#"{"l":"170141183460469231731687303715","t":""}"#);
    }

    /// An error in the query, or a cancel at any point, leaves the folder as it was, and
    /// an older file at the target untouched.
    #[test]
    fn errors_and_cancelling_leave_no_half_file() {
        let d = Dir::new();
        std::fs::write(d.file(), "older").unwrap();
        for f in [CSV, FileFormat::Excel, FileFormat::Parquet] {
            let e = d
                .write(
                    "SELECT CASE WHEN range = 99999 THEN error('bad row') ELSE range END FROM range(100000)",
                    &["n"],
                    f,
                )
                .unwrap_err();
            assert!(e.to_string().contains("bad row"), "{e}");
            for after in 0..4 {
                let asked = std::sync::atomic::AtomicUsize::new(0);
                let conn = d.db.connection().unwrap();
                let r = write(
                    &conn,
                    "SELECT range FROM range(100000)",
                    &[FileColumn::default()],
                    f,
                    &d.file(),
                    &d.dir.path().join("spill"),
                    &|| asked.fetch_add(1, Ordering::Relaxed) >= after,
                );
                assert!(
                    matches!(r, Err(DbError::Cancelled)) || after >= 2,
                    "{f:?} {after}: {r:?}"
                );
                if r.is_ok() {
                    std::fs::write(d.file(), "older").unwrap();
                }
            }
            assert_eq!(d.text(), "older");
            assert_eq!(d.names(), ["out.file"]);
        }
        // A folder that isn't there.
        let conn = d.db.connection().unwrap();
        let gone = d.dir.path().join("gone").join("x.csv");
        let e = write(
            &conn,
            "SELECT 1",
            &[FileColumn::default()],
            CSV,
            &gone,
            d.dir.path(),
            &|| false,
        )
        .unwrap_err();
        assert!(e.to_string().starts_with("couldn't write"), "{e}");
    }

    #[test]
    fn dates_and_formats() {
        assert_eq!(iso_date(0), "1970-01-01");
        assert_eq!(iso_date(-719_468), "0000-03-01");
        assert_eq!(iso_date(19_782), "2024-02-29");
        // 1900-02-28 is 59 in Excel, 1900-03-01 is 61.
        assert_eq!(excel_serial(-25_509), Some(59));
        assert_eq!(excel_serial(-25_508), Some(61));
        assert_eq!(excel_format("0.0%").as_deref(), Some("0.0%"));
        assert_eq!(
            excel_format("\\$#,0;(\\$#,0)").as_deref(),
            Some("\\$#,0;(\\$#,0)")
        );
        assert_eq!(excel_format("yyyy-MM-dd"), None);
        assert_eq!(excel_format("0.0\\"), None);
        assert_eq!(excel_format("0;0;0;0"), None);
    }
}
