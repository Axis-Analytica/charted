//! Reads Power BI Desktop's own files: `.pbix` reports and `.pbit` templates.
//!
//! [`open`] unwraps one into the two things charted's Power BI importers take already:
//! the report (the older `Layout` JSON, or PBIR files) and the model as TMSL JSON (the
//! text of a `model.bim`). For a `.pbix` it also gives [`Data`]: the model's unpacked
//! backup, whose files hold the tables' data, and the metadata database that says which
//! file belongs to which column.
//!
//! Every file is treated as hostile. Sizes, counts and offsets are checked against
//! [`Limits`] and the file itself before anything is allocated or read, names inside the
//! file never become paths on disk, and damage is an [`Error`], never a panic. The parts
//! that Windows encrypts for the file's author (`SecurityBindings`, the Power Query
//! package's permission bindings) are never opened, nor are the model's data source
//! records, which can hold credentials. Errors never quote the file's contents: the
//! backup's log holds its author's folder names.
//!
//! It never writes a `.pbix`. [`template`] writes a `.pbit`, as an experiment.
#![forbid(unsafe_code)]

mod backup;
mod mashup;
mod metadata;
mod package;
pub mod template;
mod text;
mod tmsl;
mod xpress9;

use std::collections::BTreeMap;
use std::path::Path;

pub use backup::{Backup, BackupFile};
pub use metadata::{Cell, Metadata, Row};

/// The metadata database's name in a backup.
const METADATA: &str = "metadata.sqlitedb";

/// How much of a file is read before giving up on it. The defaults leave room for the
/// largest models Power BI Desktop makes.
#[derive(Debug, Clone)]
pub struct Limits {
    /// Entries in the zip.
    pub max_parts: usize,
    /// Bytes of the zip's own directory.
    pub max_zip_directory: u64,
    /// Bytes of one text part (the report, the model's JSON, one report file).
    pub max_text_part: u64,
    /// Bytes of all text parts together.
    pub max_text: u64,
    /// Bytes of one compressed or uncompressed chunk of the model.
    pub max_chunk: usize,
    /// Most bytes of one picture of the report. Larger ones are left where they are.
    pub max_image: u64,
    /// Most bytes of all its pictures together.
    pub max_images: u64,
    /// Bytes of the unpacked model.
    pub max_unpacked: u64,
    /// How many times larger than the file the unpacked model may be. Small models
    /// (under 256 MB unpacked) may be any size.
    pub max_ratio: u64,
    /// Bytes of one XML document in the backup.
    pub max_xml: u64,
    /// Files in the backup.
    pub max_files: usize,
    /// Bytes of one backup file that [`Backup::file`] reads into memory.
    pub max_file: u64,
    /// Bytes of the metadata database.
    pub max_metadata: u64,
    /// Rows read from one metadata table.
    pub max_rows: usize,
    /// Bytes read from one metadata table, in memory.
    pub max_table: usize,
    /// Tables in the model.
    pub max_tables: usize,
    /// Steps SQLite's virtual machine may take for one statement.
    pub max_steps: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_parts: 20_000,
            max_zip_directory: 64 << 20,
            max_text_part: 128 << 20,
            max_text: 512 << 20,
            max_chunk: 32 << 20,
            max_image: 5 << 20,
            max_images: 64 << 20,
            max_unpacked: 16 << 30,
            max_ratio: 100,
            max_xml: 64 << 20,
            max_files: 500_000,
            max_file: 1 << 30,
            max_metadata: 256 << 20,
            max_rows: 2_000_000,
            max_table: 512 << 20,
            max_tables: 10_000,
            max_steps: 500_000_000,
        }
    }
}

/// A kind of file that is known, and not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// The model is compressed by several threads at once.
    Multithreaded,
    /// The model isn't compressed with XPress9.
    Compression,
    /// The model's metadata is XML, as before 2018.
    XmlMetadata,
    /// The model's backup is encrypted.
    EncryptedModel,
}

impl std::fmt::Display for Variant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Multithreaded => "its model is compressed in the multithreaded format",
            Self::Compression => "its model is stored in a compression charted doesn't know",
            Self::XmlMetadata => "its model is in the XML format used before 2018",
            Self::EncryptedModel => "its model is encrypted",
        })
    }
}

/// Why a file didn't open.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Encrypted as a whole, as a sensitivity label does.
    #[error("the file is encrypted")]
    Protected,
    /// A zip or another file without a Power BI report or model in it.
    #[error("it isn't a Power BI Desktop file")]
    NotPowerBi,
    #[error("{0}")]
    Unsupported(Variant),
    /// Not what the format says. The text names the part, never what it holds.
    #[error("the file is damaged: {0}")]
    Damaged(&'static str),
    /// Past one of the [`Limits`].
    #[error("the file is too large to read: {0}")]
    TooLarge(&'static str),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// The report inside a file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Report {
    /// The older format: one JSON document, and the text files the report refers to
    /// (`StaticResources/RegisteredResources/…json`, for its theme).
    Layout {
        layout: String,
        files: BTreeMap<String, String>,
    },
    /// PBIR: the text files of a project's report folder, by their path in it
    /// (`definition/report.json`, `StaticResources/…`).
    Pbir(BTreeMap<String, String>),
    /// A file with a model and no report.
    #[default]
    None,
}

/// The stored model of a `.pbix`: what reading its tables' data needs.
#[derive(Debug)]
pub struct Data {
    /// The unpacked backup: the column store's files.
    pub backup: Backup,
    /// The metadata database: `Column`, `ColumnStorage`, `ColumnPartitionStorage`,
    /// `DictionaryStorage`, `SegmentStorage`, `StorageFile` and the rest.
    pub metadata: Metadata,
}

/// A `.pbix` or `.pbit`, unwrapped.
#[derive(Debug)]
pub struct Pbix {
    pub report: Report,
    /// Files among the report's resources whose names say they are pictures, by their path
    /// in the report's folder (`StaticResources/RegisteredResources/logo.png`). What they
    /// hold isn't checked.
    pub images: BTreeMap<String, Vec<u8>>,
    /// The model as TMSL JSON (a `model.bim`), or None when the report is connected to a
    /// model that isn't in the file.
    pub model: Option<String>,
    /// The model's stored data. None for a template, which has none, and when there is
    /// no model.
    pub data: Option<Data>,
}

/// Opens a `.pbix` or `.pbit`. The model is unpacked to a temporary file in `work_dir`,
/// which goes away with the returned value (or with the process, should it be killed).
pub fn open(path: &Path, work_dir: &Path, limits: &Limits) -> Result<Pbix, Error> {
    let mut package = package::Package::open(path, limits)?;
    let report = package.report()?;
    let images = package.images(limits);
    let (mut model, data) = if package.has("DataModel") {
        let max_unpacked = limits
            .max_unpacked
            .min((256 << 20).max(package.size().saturating_mul(limits.max_ratio)));
        let backup = Backup::unpack(package.stream("DataModel")?, work_dir, max_unpacked, limits)?;
        if backup.size(METADATA).is_none() {
            return Err(Error::Unsupported(Variant::XmlMetadata));
        }
        let metadata = Metadata::open(&backup, METADATA, limits)?;
        let model = tmsl::from_metadata(&metadata, limits)?;
        (Some(model), Some(Data { backup, metadata }))
    } else if package.has("DataModelSchema") {
        let text = package.text("DataModelSchema")?;
        let model = serde_json::from_str(&text)
            .map_err(|_| Error::Damaged("its model isn't valid JSON"))?;
        (Some(model), None)
    } else if report == Report::None {
        return Err(Error::NotPowerBi);
    } else {
        (None, None)
    };
    // Older files keep the queries outside the model. Without them the model is whole
    // but for the queries, so a package that can't be read doesn't stop the rest.
    if let Some(m) = &mut model
        && tmsl::wants_queries(m)
        && package.has("DataMashup")
        && let Ok(bytes) = package.bytes("DataMashup")
        && let Ok(section) = mashup::section(&bytes, limits)
    {
        tmsl::adopt_queries(m, &mashup::queries(&section));
    }
    Ok(Pbix {
        report,
        images,
        model: model.map(|m| m.to_string()),
        data,
    })
}
