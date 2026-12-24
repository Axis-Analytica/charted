//! `DataModel`: the model as an Analysis Services backup, compressed with XPress9.
//!
//! - 102 bytes of UTF-16LE say how it is compressed. Then chunks, each `u32` size, `u32`
//!   compressed size and the bytes, all one XPress9 stream.
//! - Unpacked, it starts with a signature and an XML header in the first 4 KB. The header
//!   says where an XML directory is: (storage path, offset, size) for every file. The
//!   directory's last entry is a log (XML too) with each file's own name by its storage
//!   path.
//!
//! The unpacked backup goes to a temporary file as it comes out, and is read by seeking.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Mutex;

use crate::{Error, Limits, Variant, text, xpress9};

const SINGLE: &str = "This backup was created using XPress9 compression.";
const MULTI: &str = "This backup was created using multithreaded XPrs9.";
/// The signature's length in UTF-16LE, with its closing NUL.
const SIGNATURE: usize = 102;
const STORAGE: &str = "STREAM_STORAGE_SIGNATURE_)!@#$%^&*(";
/// Where the XML header is.
const HEADER: std::ops::Range<u64> = 72..4096;

/// A file inside a backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupFile {
    /// Its path in the model's folder (`metadata.sqlitedb`, or a column's
    /// `<table>.<n>.prt\<n>.<table>.<column>….idf`).
    pub name: String,
    pub size: u64,
}

/// An unpacked backup. Its temporary file is deleted when this is dropped.
pub struct Backup {
    /// Unlinked from the start where the system allows, so nothing stays behind.
    file: Mutex<File>,
    files: BTreeMap<String, (u64, u64)>,
    max_file: u64,
}

// By hand: the names in a backup say how its author's folders are named.
impl std::fmt::Debug for Backup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Backup({} files)", self.files.len())
    }
}

impl Backup {
    /// Unpacks a `DataModel` part into a temporary file in `work_dir`.
    pub(crate) fn unpack(
        from: impl Read,
        work_dir: &Path,
        max_unpacked: u64,
        limits: &Limits,
    ) -> Result<Self, Error> {
        let mut file = tempfile::tempfile_in(work_dir)?;
        let len = decompress(from, &mut file, max_unpacked, limits)?;
        let files = directory(&mut file, len, limits)?;
        Ok(Self {
            file: Mutex::new(file),
            files,
            max_file: limits.max_file,
        })
    }

    /// Every file in the backup, by name.
    pub fn files(&self) -> impl Iterator<Item = BackupFile> + '_ {
        self.files.iter().map(|(name, (_, size))| BackupFile {
            name: name.clone(),
            size: *size,
        })
    }

    /// A file's size, or None when the backup doesn't have it.
    pub fn size(&self, name: &str) -> Option<u64> {
        self.files.get(name).map(|(_, size)| *size)
    }

    /// A whole file, if it is no larger than [`Limits::max_file`].
    pub fn file(&self, name: &str) -> Result<Vec<u8>, Error> {
        let size = self.size(name).ok_or(MISSING)?;
        if size > self.max_file {
            return Err(Error::TooLarge("one of the model's files"));
        }
        self.range(name, 0, size)
    }

    /// `len` bytes of a file from `offset`. Outside the file is an error.
    pub fn range(&self, name: &str, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
        let (start, size) = *self.files.get(name).ok_or(MISSING)?;
        if offset.checked_add(len).is_none_or(|end| end > size) {
            return Err(Error::Damaged("the model reads past the end of a file"));
        }
        if len > self.max_file {
            return Err(Error::TooLarge("one of the model's files"));
        }
        // The directory was checked against the unpacked length, so this can't overflow
        // and `len` is no more than the backup holds.
        let mut file = self.file.lock().unwrap_or_else(|e| e.into_inner());
        read_at(&mut file, start + offset, len)
    }
}

const MISSING: Error = Error::Damaged("a file of its model is missing");

fn read_at(file: &mut File, at: u64, len: u64) -> Result<Vec<u8>, Error> {
    file.seek(SeekFrom::Start(at))?;
    let mut out = Vec::new();
    file.take(len).read_to_end(&mut out)?;
    if out.len() as u64 != len {
        return Err(Error::Damaged("its model ends early"));
    }
    Ok(out)
}

/// Fills `buf` as far as `from` goes.
fn fill(from: &mut impl Read, buf: &mut [u8]) -> Result<usize, Error> {
    let mut n = 0;
    while let Some(rest) = buf.get_mut(n..).filter(|r| !r.is_empty()) {
        match from.read(rest) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Error::Damaged("its model doesn't unpack")),
        }
    }
    Ok(n)
}

fn decompress(
    mut from: impl Read,
    to: &mut File,
    max_unpacked: u64,
    limits: &Limits,
) -> Result<u64, Error> {
    let mut signature = [0u8; SIGNATURE];
    let n = fill(&mut from, &mut signature)?;
    let signature = text::utf16le(signature.get(..n).unwrap_or_default());
    if signature.starts_with(MULTI) {
        return Err(Error::Unsupported(Variant::Multithreaded));
    }
    if !signature.starts_with(SINGLE) {
        return Err(
            if signature.starts_with("This backup was created using") || signature.contains(STORAGE)
            {
                Error::Unsupported(Variant::Compression)
            } else {
                Error::Damaged("its model isn't a backup")
            },
        );
    }
    let mut stream = xpress9::Stream::new()?;
    let (mut packed, mut raw) = (Vec::new(), Vec::new());
    let mut total = 0u64;
    loop {
        let mut head = [0u8; 8];
        match fill(&mut from, &mut head)? {
            0 => return Ok(total),
            8 => {}
            _ => return Err(Error::Damaged("its model ends early")),
        }
        let [a, b, c, d, e, f, g, h] = head;
        let raw_len = u32::from_le_bytes([a, b, c, d]) as usize;
        let packed_len = u32::from_le_bytes([e, f, g, h]) as usize;
        if raw_len == 0 || packed_len == 0 {
            return Err(Error::Damaged("its model has an empty chunk"));
        }
        if raw_len > limits.max_chunk || packed_len > limits.max_chunk {
            return Err(Error::TooLarge("a chunk of its model"));
        }
        total += raw_len as u64;
        if total > max_unpacked {
            return Err(Error::TooLarge("its model, unpacked"));
        }
        // Grows as bytes arrive, so a claim alone allocates nothing.
        packed.clear();
        (&mut from)
            .take(packed_len as u64)
            .read_to_end(&mut packed)
            .map_err(|_| Error::Damaged("its model doesn't unpack"))?;
        if packed.len() != packed_len {
            return Err(Error::Damaged("its model ends early"));
        }
        raw.clear();
        raw.resize(raw_len, 0);
        stream.decode(&packed, &mut raw)?;
        to.write_all(&raw)?;
    }
}

/// The backup's files: name to (offset, size), every one inside the backup.
fn directory(
    file: &mut File,
    len: u64,
    limits: &Limits,
) -> Result<BTreeMap<String, (u64, u64)>, Error> {
    if len < HEADER.end {
        return Err(Error::Damaged("its model is too short"));
    }
    if !text::utf16le(&read_at(file, 0, HEADER.start)?).starts_with(STORAGE) {
        return Err(Error::Damaged("its model isn't a backup"));
    }
    let mut document = |at: u64, size: u64| -> Result<String, Error> {
        if size > limits.max_xml {
            return Err(Error::TooLarge("the list of its model's files"));
        }
        if at.checked_add(size).is_none_or(|end| end > len) {
            return Err(Error::Damaged("its model's directory is out of place"));
        }
        let text = text::decode(&read_at(file, at, size)?);
        // The header is padded with NULs.
        Ok(match text.rfind('>') {
            Some(end) => text
                .get(..=end)
                .unwrap_or_default()
                .trim_start()
                .to_string(),
            None => String::new(),
        })
    };
    let header = document(HEADER.start, HEADER.end - HEADER.start)?;
    let header = parse(&header, limits)?;
    let header = header.root_element();
    if child(header, "EncryptionFlag").is_some_and(|v| v.eq_ignore_ascii_case("true")) {
        return Err(Error::Unsupported(Variant::EncryptedModel));
    }
    let number = |n: roxmltree::Node, name: &str| child(n, name)?.trim().parse::<u64>().ok();
    let bad = Error::Damaged("its model's directory can't be read");
    let (Some(at), Some(size)) = (
        number(header, "m_cbOffsetHeader"),
        number(header, "DataSize"),
    ) else {
        return Err(bad);
    };
    // With checksums on, every file has four more bytes at its end.
    let checksum = if child(header, "ErrorCode").is_some_and(|v| v.eq_ignore_ascii_case("true")) {
        4
    } else {
        0
    };
    let listing = document(at, size)?;
    let listing = parse(&listing, limits)?;
    let mut stored = HashMap::new();
    let mut last = None;
    for n in listing
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("BackupFile"))
    {
        let (Some(path), Some(at), Some(size)) = (
            child(n, "Path"),
            number(n, "m_cbOffsetHeader"),
            number(n, "Size"),
        ) else {
            return Err(bad);
        };
        if at.checked_add(size).is_none_or(|end| end > len) {
            return Err(Error::Damaged("a file of its model is out of place"));
        }
        if stored.len() >= limits.max_files {
            return Err(Error::TooLarge("the number of its model's files"));
        }
        let place = (at, size.saturating_sub(checksum));
        stored.insert(path, place);
        last = Some(place);
    }
    let (at, size) = last.ok_or(bad)?;
    let log = document(at, size)?;
    let log = parse(&log, limits)?;
    let mut files = BTreeMap::new();
    let mut root = String::new();
    for (i, group) in log
        .descendants()
        .filter(|n| n.has_tag_name("FileGroup"))
        .enumerate()
    {
        // The second group is the database, and its files are under its own folder.
        if i == 1 {
            root = child(group, "PersistLocationPath")
                .map(|p| format!("{p}\\"))
                .unwrap_or_default();
        }
        // Its own files only (a group inside a group is a group of its own).
        for f in group
            .children()
            .filter(|n| n.has_tag_name("FileList"))
            .flat_map(|l| l.children())
            .filter(|n| n.has_tag_name("BackupFile"))
        {
            let (Some(path), Some(storage)) = (child(f, "Path"), child(f, "StoragePath")) else {
                continue;
            };
            let Some(place) = stored.get(storage) else {
                continue;
            };
            let name = match path.strip_prefix(root.as_str()) {
                Some(rest) if !root.is_empty() => rest,
                // Somewhere else on the author's computer: its own name is enough.
                _ => path.rsplit('\\').next().unwrap_or(path),
            };
            files.entry(name.to_string()).or_insert(*place);
        }
    }
    Ok(files)
}

fn parse<'a>(text: &'a str, limits: &Limits) -> Result<roxmltree::Document<'a>, Error> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        // A file's entry has fewer than ten elements, each with a text.
        nodes_limit: u32::try_from(limits.max_files.saturating_mul(20)).unwrap_or(u32::MAX),
        ..Default::default()
    };
    // Attributes and namespaces are compared with one another, which these documents, with
    // hardly any of either, never make expensive.
    if text.matches("xmlns").count() > 64
        || text
            .split('<')
            .any(|tag| tag.bytes().filter(|b| *b == b'=').count() > 256)
    {
        return Err(Error::Damaged("its model's directory can't be read"));
    }
    roxmltree::Document::parse_with_options(text, options).map_err(|e| match e {
        roxmltree::Error::NodesLimitReached => Error::TooLarge("the list of its model's files"),
        _ => Error::Damaged("its model's directory can't be read"),
    })
}

fn child<'a>(n: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.children()
        .find(|c| c.has_tag_name(name))
        .and_then(|c| c.text())
}
