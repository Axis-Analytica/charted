//! The outer file: a zip with the report, the model and Desktop's own settings.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{Error, Limits, Report, text};

/// An encrypted Office-style file is an OLE compound file, not a zip.
const COMPOUND_FILE: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

/// The file, giving at most `left` more bytes. The zip's directory is read through it
/// with a budget, since the zip reader keeps every entry the directory lists.
struct Metered {
    file: File,
    left: Arc<AtomicU64>,
}

impl Read for Metered {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.file.read(buf)?;
        let left = self.left.load(Ordering::Relaxed);
        match left.checked_sub(n as u64) {
            Some(rest) => {
                self.left.store(rest, Ordering::Relaxed);
                Ok(n)
            }
            None => Err(std::io::Error::other("the zip's directory is too large")),
        }
    }
}

impl Seek for Metered {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(to)
    }
}

pub(crate) struct Package {
    zip: zip::ZipArchive<Metered>,
    /// Each part's place in the zip, by its name with escapes undone. Only looked up:
    /// a name never becomes a path.
    parts: BTreeMap<String, usize>,
    size: u64,
    max_text_part: u64,
    text_left: u64,
}

impl Package {
    pub fn open(path: &Path, limits: &Limits) -> Result<Self, Error> {
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(Error::NotPowerBi);
        }
        let mut head = Vec::new();
        (&mut file).take(8).read_to_end(&mut head)?;
        if head == COMPOUND_FILE {
            return Err(Error::Protected);
        }
        if !head.starts_with(b"PK") {
            return Err(Error::NotPowerBi);
        }
        let left = Arc::new(AtomicU64::new(limits.max_zip_directory));
        let zip = zip::ZipArchive::new(Metered {
            file,
            left: left.clone(),
        });
        let budget = left.swap(u64::MAX, Ordering::Relaxed);
        let zip = zip.map_err(|_| {
            if budget < 1 << 16 {
                Error::TooLarge("the list of its parts")
            } else {
                Error::Damaged("it isn't a readable zip")
            }
        })?;
        if zip.len() > limits.max_parts {
            return Err(Error::TooLarge("the number of its parts"));
        }
        let mut parts = BTreeMap::new();
        for i in 0..zip.len() {
            if let Some(Ok(name)) = zip.name_for_index(i)
                && !name.ends_with('/')
            {
                parts.entry(text::percent_decode(&name)).or_insert(i);
            }
        }
        Ok(Self {
            zip,
            parts,
            size: meta.len(),
            max_text_part: limits.max_text_part,
            text_left: limits.max_text,
        })
    }

    /// The file's size.
    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn has(&self, name: &str) -> bool {
        self.parts.contains_key(name)
    }

    /// A part, to be read as a stream (the model, which is large).
    pub fn stream(&mut self, name: &str) -> Result<impl Read, Error> {
        let index = *self
            .parts
            .get(name)
            .ok_or(Error::Damaged("a part of it is missing"))?;
        self.zip
            .by_index(index)
            .map_err(|_| Error::Damaged("a part of it isn't readable"))
    }

    /// A part's bytes, counted as they come: what the zip says of its size is not
    /// trusted.
    pub fn bytes(&mut self, name: &str) -> Result<Vec<u8>, Error> {
        let limit = self.max_text_part.min(self.text_left);
        let mut out = Vec::new();
        self.stream(name)?
            .take(limit.saturating_add(1))
            .read_to_end(&mut out)
            .map_err(|_| Error::Damaged("a part of it doesn't unpack"))?;
        if out.len() as u64 > limit {
            return Err(Error::TooLarge("one of its parts"));
        }
        self.text_left -= out.len() as u64;
        Ok(out)
    }

    pub fn text(&mut self, name: &str) -> Result<String, Error> {
        Ok(text::decode(&self.bytes(name)?))
    }

    /// The report's pictures. One that is too large or doesn't unpack is left out: the
    /// report is whole without it.
    pub fn images(&mut self, limits: &Limits) -> BTreeMap<String, Vec<u8>> {
        let names: Vec<String> = self
            .parts
            .keys()
            .filter(|k| {
                let ext = k.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
                k.starts_with("Report/StaticResources/")
                    && matches!(
                        ext.as_deref(),
                        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg")
                    )
            })
            .cloned()
            .collect();
        let mut out = BTreeMap::new();
        let mut left = limits.max_images;
        for name in names {
            let limit = limits.max_image.min(left);
            let mut bytes = Vec::new();
            let read = self.stream(&name).map(|s| {
                s.take(limit.saturating_add(1))
                    .read_to_end(&mut bytes)
                    .is_ok()
            });
            if matches!(read, Ok(true)) && bytes.len() as u64 <= limit {
                left -= bytes.len() as u64;
                out.insert(name["Report/".len()..].to_string(), bytes);
            }
        }
        out
    }

    /// The report, in whichever format the file has it.
    pub fn report(&mut self) -> Result<Report, Error> {
        let pbir = self.has("Report/definition/report.json");
        if !pbir && !self.has("Report/Layout") {
            return Ok(Report::None);
        }
        // JSON only: pictures are read apart (`images`), custom visuals' packages not at all.
        let names: Vec<String> = self
            .parts
            .keys()
            .filter(|k| {
                k.ends_with(".json")
                    && (k.starts_with("Report/StaticResources/")
                        || (pbir && k.starts_with("Report/definition/")))
            })
            .cloned()
            .collect();
        let mut files = BTreeMap::new();
        for name in names {
            let text = self.text(&name)?;
            files.insert(name["Report/".len()..].to_string(), text);
        }
        Ok(if pbir {
            Report::Pbir(files)
        } else {
            Report::Layout {
                layout: self.text("Report/Layout")?,
                files,
            }
        })
    }
}
