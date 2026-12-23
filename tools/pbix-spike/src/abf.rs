//! `DataModel`: an Analysis Services backup (ABF), usually XPress9-compressed.
//!
//! Layout, as found in the samples and as pbixray (MIT) reads it:
//! - 102 bytes: a UTF-16LE signature naming the compression.
//! - Then chunks: `u32 uncompressed size, u32 compressed size, bytes`. The chunks of one
//!   stream share one XPress9 history window. The multithreaded variant has a
//!   40-byte table first and several independent streams.
//! - Decompressed, the backup starts with `STREAM_STORAGE_SIGNATURE_)!@#$%^&*(`, then a
//!   one-page XML header (`BackupLog`) that points at a virtual directory (XML) at the
//!   end, whose last entry is the backup log (XML) mapping file paths to storage.

use crate::container::utf16le;

const SINGLE: &str = "This backup was created using XPress9 compression.";
const MULTI: &str = "This backup was created using multithreaded XPrs9.";
const STORAGE: &str = "STREAM_STORAGE_SIGNATURE_)!@#$%^&*(";
/// Refuse to inflate beyond this (a corrupt or hostile size field).
const MAX_BACKUP: usize = 8 << 30;

pub struct Backup {
    pub data: Vec<u8>,
    pub files: Vec<File>,
    pub compression: &'static str,
}

pub struct File {
    /// The path inside the model's folder, e.g. `metadata.sqlitedb`.
    pub path: String,
    pub offset: usize,
    pub size: usize,
}

impl Backup {
    pub fn file(&self, name: &str) -> Option<&[u8]> {
        let f = self.files.iter().find(|f| f.path == name)?;
        self.data.get(f.offset..f.offset + f.size)
    }
}

pub fn read(model: &[u8]) -> Result<Backup, String> {
    let (data, compression) = decompress(model)?;
    let header = xml(data.get(72..4096).ok_or("the backup is too short")?)?;
    let doc = roxmltree::Document::parse(&header).map_err(|e| format!("backup header: {e}"))?;
    let field = |k: &str| child_text(doc.root_element(), k);
    if field("EncryptionFlag").as_deref() == Some("true") {
        return Err("the backup is encrypted".into());
    }
    let num = |k: &str| -> Result<usize, String> {
        field(k)
            .and_then(|v| v.parse().ok())
            .ok_or(format!("backup header has no {k}"))
    };
    let (dir_at, dir_len) = (num("m_cbOffsetHeader")?, num("DataSize")?);
    let trailer = field("ErrorCode").as_deref() == Some("true");
    let dir = xml(slice(&data, dir_at, dir_len)?)?;
    let dir = roxmltree::Document::parse(&dir).map_err(|e| format!("backup directory: {e}"))?;
    // Storage path → (offset, size).
    let stored: Vec<(String, usize, usize)> = dir
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("BackupFile"))
        .filter_map(|n| {
            Some((
                child_text(n, "Path")?,
                child_text(n, "m_cbOffsetHeader")?.parse().ok()?,
                child_text(n, "Size")?.parse().ok()?,
            ))
        })
        .collect();
    let (_, log_at, log_len) = stored.last().ok_or("the backup directory is empty")?;
    let mut log = slice(&data, *log_at, *log_len)?;
    if trailer {
        log = &log[..log.len().saturating_sub(4)];
    }
    let log = xml(log)?;
    let log = roxmltree::Document::parse(&log).map_err(|e| format!("backup log: {e}"))?;
    let by_path: std::collections::HashMap<&str, (usize, usize)> = stored
        .iter()
        .map(|(p, o, s)| (p.as_str(), (*o, *s)))
        .collect();
    let mut files = Vec::new();
    let groups: Vec<_> = log
        .descendants()
        .filter(|n| n.has_tag_name("FileGroup"))
        .collect();
    // The second group is the database; its files live under its persist path.
    let root = groups
        .get(1)
        .and_then(|g| child_text(*g, "PersistLocationPath"))
        .map(|p| format!("{p}\\"))
        .unwrap_or_default();
    for g in &groups {
        for f in g.descendants().filter(|n| n.has_tag_name("BackupFile")) {
            let (Some(path), Some(storage)) = (child_text(f, "Path"), child_text(f, "StoragePath"))
            else {
                continue;
            };
            if let Some((offset, size)) = by_path.get(storage.as_str()) {
                if offset.checked_add(*size).is_none_or(|end| end > data.len()) {
                    return Err(format!("{path} points outside the backup"));
                }
                files.push(File {
                    path: path.strip_prefix(&root).unwrap_or(&path).to_string(),
                    offset: *offset,
                    size: *size,
                });
            }
        }
    }
    Ok(Backup {
        data,
        files,
        compression,
    })
}

fn decompress(model: &[u8]) -> Result<(Vec<u8>, &'static str), String> {
    let head = utf16le(&model[..model.len().min(102)]);
    if head.contains(STORAGE) {
        return Ok((model.to_vec(), "none"));
    }
    let mut out = Vec::new();
    let mut at = 102;
    if head.starts_with(SINGLE) {
        stream(model, &mut at, usize::MAX, &mut out)?;
        return Ok((out, "XPress9"));
    }
    if head.starts_with(MULTI) {
        let mut word = || -> Result<usize, String> {
            let b = model.get(at..at + 8).ok_or("truncated chunk table")?;
            at += 8;
            Ok(u64::from_le_bytes(b.try_into().unwrap()) as usize)
        };
        let (main_chunks, prefix_chunks, prefix_threads, main_threads, _chunk_size) =
            (word()?, word()?, word()?, word()?, word()?);
        for (threads, chunks) in [(prefix_threads, prefix_chunks), (main_threads, main_chunks)] {
            for _ in 0..threads {
                stream(model, &mut at, chunks, &mut out)?;
            }
        }
        return Ok((out, "XPress9, multithreaded"));
    }
    Err("the model isn't an Analysis Services backup this prototype knows".into())
}

/// One XPress9 stream: up to `chunks` chunks decoded with one history window.
fn stream(model: &[u8], at: &mut usize, chunks: usize, out: &mut Vec<u8>) -> Result<(), String> {
    let mut decoder = ripbi_xpress9::Decoder::new().map_err(|e| e.to_string())?;
    let mut n = 0;
    while n < chunks && *at < model.len() {
        let head = model.get(*at..*at + 8).ok_or("truncated chunk header")?;
        let raw = u32::from_le_bytes(head[..4].try_into().unwrap()) as usize;
        let packed = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
        let chunk = model
            .get(*at + 8..*at + 8 + packed)
            .ok_or("truncated chunk")?;
        if out.len() + raw > MAX_BACKUP {
            return Err("the model is too large for this prototype".into());
        }
        let start = out.len();
        out.resize(start + raw, 0);
        decoder
            .decode_chunk(chunk, &mut out[start..])
            .map_err(|e| e.to_string())?;
        *at += 8 + packed;
        n += 1;
    }
    Ok(())
}

fn slice(data: &[u8], at: usize, len: usize) -> Result<&[u8], String> {
    at.checked_add(len)
        .and_then(|end| data.get(at..end))
        .ok_or_else(|| "the backup directory points outside the file".to_string())
}

/// The header and the log are UTF-16LE, padded with NULs; the directory is UTF-8.
fn xml(b: &[u8]) -> Result<String, String> {
    let text = if b.get(1) == Some(&0) || b.starts_with(&[0xff, 0xfe]) {
        utf16le(b)
    } else {
        String::from_utf8_lossy(b).into_owned()
    };
    Ok(text.trim_end_matches('\0').trim().to_string())
}

fn child_text(n: roxmltree::Node, name: &str) -> Option<String> {
    n.children()
        .find(|c| c.has_tag_name(name))
        .and_then(|c| c.text())
        .map(str::to_string)
}
