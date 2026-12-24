//! `.dictionary`: the value of each id ([MS-XLDM] 2.3.2).

use crate::bytes::{Bytes, u32_at};
use crate::huffman::{Table, swap_pairs};
use crate::{Error, Limits, Result};

const TYPE_LONG: i32 = 0;
const TYPE_REAL: i32 = 1;
const TYPE_STRING: i32 = 2;

/// `DictionaryFlags`: a text dictionary's file has the hash fields. Number dictionaries
/// always have them ([MS-XLDM] 2.3.2.1.2.2).
const FLAG_HASH: i64 = 1;

/// [MS-XLDM] 2.3.2.1.3.2. It also bounds the work: each page has its own Huffman table.
const MAX_PAGES: u64 = 524_288;
const PAGE_BEGIN: u32 = 0xAABB_CCDD;
const PAGE_END: u32 = 0xABCD_ABCD;
const ONE_CHARACTER_SET: u32 = 703_121;
const MANY_CHARACTER_SETS: u32 = 703_122;

pub(crate) enum Dictionary {
    Long(Vec<i64>),
    Real(Vec<f64>),
    Text(TextDictionary),
}

/// A text column's distinct values. A batch's codes are positions in it.
///
/// The values lie end to end in one string, so this is an Arrow string array but for the
/// width of its offsets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextDictionary {
    text: String,
    /// Where each value ends.
    ends: Vec<usize>,
    replaced: usize,
}

impl TextDictionary {
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    pub fn get(&self, code: u32) -> Option<&str> {
        let i = code as usize;
        let end = *self.ends.get(i)?;
        let start = if i == 0 { 0 } else { self.ends[i - 1] };
        self.text.get(start..end)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &str> {
        (0..self.len()).map(|i| self.get(i as u32).unwrap_or_default())
    }

    /// All values end to end.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Where each value ends in [`text`](Self::text), in bytes. It starts where the one
    /// before it ends.
    pub fn ends(&self) -> &[usize] {
        &self.ends
    }

    /// How many characters could not be kept: halves of a surrogate pair on their own,
    /// which UTF-8 can't hold. Each became U+FFFD.
    pub fn replaced(&self) -> usize {
        self.replaced
    }

    fn push(&mut self, units: impl Iterator<Item = u16>, limits: &Limits) -> Result<()> {
        for c in char::decode_utf16(units) {
            self.text.push(c.unwrap_or_else(|_| {
                self.replaced += 1;
                char::REPLACEMENT_CHARACTER
            }));
            if self.text.len() > limits.max_text_bytes {
                return Err(Error::Limit("the text of its dictionary"));
            }
        }
        self.ends.push(self.text.len());
        Ok(())
    }
}

pub(crate) fn parse(data: &[u8], flags: i64, limits: &Limits) -> Result<Dictionary> {
    let mut b = Bytes::new(data, "the dictionary");
    let kind = b.i32()?;
    if kind != TYPE_STRING || flags & FLAG_HASH != 0 {
        // Algorithm, entry size, bin size, entries per bin, and a 64-bit bin count: only
        // of use to the engine.
        b.take(24)?;
    }
    match kind {
        TYPE_LONG | TYPE_REAL => numbers(&mut b, kind),
        TYPE_STRING => strings(&mut b, limits).map(Dictionary::Text),
        _ => Err(Error::Unsupported("the dictionary's type is unknown")),
    }
}

fn numbers(b: &mut Bytes, kind: i32) -> Result<Dictionary> {
    let count = b.u64()?;
    let size = b.u32()?;
    let items = b.items(count, u64::from(size))?;
    Ok(match (kind, size) {
        (TYPE_LONG, 4) => Dictionary::Long(
            items
                .as_chunks()
                .0
                .iter()
                .map(|v| i32::from_le_bytes(*v).into())
                .collect(),
        ),
        (TYPE_LONG, 8) => Dictionary::Long(
            items
                .as_chunks()
                .0
                .iter()
                .map(|v| i64::from_le_bytes(*v))
                .collect(),
        ),
        (TYPE_REAL, 8) => Dictionary::Real(
            items
                .as_chunks()
                .0
                .iter()
                .map(|v| f64::from_le_bytes(*v))
                .collect(),
        ),
        _ => return Err(Error::Corrupt("the dictionary's numbers have an odd size")),
    })
}

struct Page<'a> {
    /// The page's first string, counted over all pages.
    start: u64,
    strings: u64,
    store: Store<'a>,
}

enum Store<'a> {
    /// UTF-16, each string ended by a zero.
    Plain { units: &'a [u8] },
    Huffman {
        lengths: &'a [u8; 128],
        /// The high byte of every character, when they all have the same one.
        high: Option<u8>,
        bits: u64,
        stream: &'a [u8],
    },
}

fn strings(b: &mut Bytes, limits: &Limits) -> Result<TextDictionary> {
    let count = b.u64()?;
    let _any_compressed = b.u8()?;
    let _longest = b.u64()?;
    let page_count = b.u64()?;
    // Counts are only claims. Each page takes bytes, so the file bounds the loop.
    if page_count > MAX_PAGES {
        return Err(Error::Corrupt("the dictionary has too many pages"));
    }
    let mut pages = Vec::new();
    for _ in 0..page_count {
        pages.push(page(b)?);
    }
    // One handle per string: where it starts in its page, and the page.
    let handle_count = b.u64()?;
    if b.u32()? != 8 {
        return Err(Error::Corrupt(
            "the dictionary's string handles have an odd size",
        ));
    }
    let handles = b.items(handle_count, 8)?;
    if handle_count != count {
        return Err(Error::Corrupt("the dictionary gives two string counts"));
    }

    let mut out = TextDictionary::default();
    for (number, page) in pages.iter().enumerate() {
        if page.start != out.len() as u64 {
            return Err(Error::Corrupt("the dictionary's pages are out of order"));
        }
        let mine = page
            .start
            .checked_add(page.strings)
            .filter(|end| *end <= count)
            .and_then(|end| {
                handles.get(usize::try_from(page.start * 8).ok()?..usize::try_from(end * 8).ok()?)
            })
            .ok_or(Error::Corrupt("a dictionary page claims too many strings"))?;
        let starts = Starts {
            handles: mine,
            page: number,
        };
        read_page(&page.store, &starts, &mut out, limits)?;
    }
    if out.len() as u64 != count {
        return Err(Error::Corrupt("the dictionary's pages miss some strings"));
    }
    Ok(out)
}

fn page<'a>(b: &mut Bytes<'a>) -> Result<Page<'a>> {
    let _mask = b.u64()?;
    // True for a page that holds an empty string. The string is on the page as usual.
    let _has_nulls = b.u8()?;
    let start = b.u64()?;
    let strings = b.u64()?;
    let compressed = b.flag()?;
    if b.u32()? != PAGE_BEGIN {
        return Err(Error::Corrupt("a dictionary page has no start mark"));
    }
    let store = if compressed {
        let bits = u64::from(b.u32()?);
        let mode = b.u32()?;
        let _allocated = b.u64()?;
        let high = match mode {
            ONE_CHARACTER_SET => Some(b.u8()?),
            MANY_CHARACTER_SETS => None,
            _ => {
                return Err(Error::Unsupported(
                    "the dictionary's text coding is unknown",
                ));
            }
        };
        let _lookup_bits = b.u32()?;
        let lengths = b
            .take(128)?
            .first_chunk()
            .ok_or(Error::Truncated("the dictionary"))?;
        let size = b.u64()?;
        let stream = b.take(size)?;
        if bits.div_ceil(8) > stream.len() as u64 {
            return Err(Error::Truncated("a compressed dictionary page"));
        }
        Store::Huffman {
            lengths,
            high,
            bits,
            stream,
        }
    } else {
        let _free = b.u64()?;
        let used = b.u64()?;
        let size = b.u64()?;
        let mut store = Bytes::new(b.take(size)?, "a dictionary page");
        Store::Plain {
            units: store.items(used, 2)?,
        }
    };
    if b.u32()? != PAGE_END {
        return Err(Error::Corrupt("a dictionary page has no end mark"));
    }
    Ok(Page {
        start,
        strings,
        store,
    })
}

/// Where each string of one page starts.
struct Starts<'a> {
    handles: &'a [u8],
    page: usize,
}

impl Starts<'_> {
    /// Calls `each` with the start and end of every string. The strings must fill
    /// `0..end` in order, so together they cost no more than the page is long.
    fn each(&self, end: u64, mut each: impl FnMut(u64, u64) -> Result<()>) -> Result<()> {
        let count = self.handles.len() / 8;
        let start = |i: usize| -> Result<u64> {
            let at = u32_at(self.handles, 2 * i);
            let page = u32_at(self.handles, 2 * i + 1);
            match (at, page) {
                (Some(at), Some(page)) if page as usize == self.page => Ok(at.into()),
                _ => Err(Error::Corrupt("a string is listed on the wrong page")),
            }
        };
        let mut from = if count > 0 { start(0)? } else { end };
        if count > 0 && from != 0 {
            return Err(Error::Corrupt("a page's first string doesn't start it"));
        }
        for i in 0..count {
            let to = if i + 1 < count { start(i + 1)? } else { end };
            if to < from || to > end {
                return Err(Error::Corrupt("a page's strings overlap"));
            }
            each(from, to)?;
            from = to;
        }
        Ok(())
    }
}

fn read_page(
    store: &Store,
    starts: &Starts,
    out: &mut TextDictionary,
    limits: &Limits,
) -> Result<()> {
    match store {
        Store::Plain { units } => {
            let units = units.as_chunks::<2>().0;
            // [MS-XLDM] 2.3.2.1.3.5 calls the handle a byte offset. In real files it
            // counts characters, and only that reading ends every string on its zero.
            starts.each(units.len() as u64, |from, to| {
                let string = units
                    .get(from as usize..to as usize)
                    .and_then(|s| s.split_last())
                    .filter(|(last, _)| **last == [0, 0])
                    .ok_or(Error::Corrupt("a dictionary string has no end"))?;
                out.push(string.1.iter().map(|u| u16::from_le_bytes(*u)), limits)
            })
        }
        Store::Huffman {
            lengths,
            high,
            bits,
            stream,
        } => {
            let table = Table::new(lengths)?;
            let stream = swap_pairs(stream);
            starts.each(*bits, |from, to| {
                let mut symbols = table.symbols(&stream, from, to);
                let mut half = false;
                out.push(
                    std::iter::from_fn(|| {
                        let low = symbols.next()?;
                        let high = high.or_else(|| symbols.next());
                        half = high.is_none();
                        Some(u16::from_le_bytes([low, high?]))
                    }),
                    limits,
                )?;
                symbols.finish()?;
                if half {
                    return Err(Error::Corrupt("a dictionary string has half a character"));
                }
                Ok(())
            })
        }
    }
}
