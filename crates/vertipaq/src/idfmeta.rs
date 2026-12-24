//! `.idfmeta`: what each segment of an `.idf` file holds.
//!
//! [MS-XLDM] describes this as XML (section 2.5.2, `XMColumnSegment` and
//! `XMColumnSegmentStats`). Power BI writes the same fields in binary, between markers
//! such as `<1:CS\0` and `CS:1>\0`; that layout is from pbixray. A block of file offsets
//! (`SDOs`) may follow the last segment. It repeats what the `.idf` file itself says and
//! is not read.

use crate::bytes::Bytes;
use crate::{Error, Result};

/// How the segment list starts.
const START: &[u8; 6] = b"<1:CP\0";

/// `XMHybridRLECompressionInfo`: runs, with bit-packed stretches in a sub-segment.
const HYBRID_RLE: u32 = 703_066;
/// `XM123CompressionInfo`: the ids count up by one. Row number columns only.
const COUNTING: u32 = 703_067;
/// `XMRENoSplitCompressionInfo<n>` is this plus n.
const NO_SPLIT: u32 = 703_030;

/// How the ids that aren't in runs are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Packing {
    /// This many bits per id, as many whole ids as fit in each 64-bit word.
    Bits(u32),
    /// Nothing is stored: each id is one more than the last.
    Counting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SegmentMeta {
    pub rows: u64,
    pub packing: Packing,
    /// 32-bit words of the run list in use. The rest of the list is padding, which
    /// some writers leave uncleared.
    pub run_words: u64,
    /// The lowest and highest id, nulls aside.
    pub min_id: u32,
    pub max_id: u32,
    pub has_nulls: bool,
    /// Rows in bit-packed stretches; `None` when the `.idf` has no sub-segment.
    pub packed_rows: Option<u64>,
}

/// Splits an `.idfx` file into what older files keep in an `.idf` and an `.idfmeta`.
///
/// Newer files have one file per column and partition: the ids as in an `.idf`, then the
/// segment list as in an `.idfmeta`. (What follows the list isn't read, as there.) The ids
/// are counted lists of 8-byte units one after the other, and the segment list's opening
/// mark would be an impossible count, so the first mark where a list should start ends
/// them.
pub fn split_idfx(data: &[u8]) -> Result<(&[u8], &[u8])> {
    let mut b = Bytes::new(data, "a combined segment file");
    let mut at = 0usize;
    loop {
        let rest = data.get(at..).unwrap_or_default();
        if rest.starts_with(START) {
            return Ok((&data[..at], rest));
        }
        let units = b.u64()?;
        // Bounded by the file: a count past its end is an error.
        at += 8 + b.items(units, 8)?.len();
    }
}

pub(crate) fn parse(data: &[u8]) -> Result<Vec<SegmentMeta>> {
    let mut b = Bytes::new(data, "the segment list");
    b.tag(START)?;
    // The count is only a claim. Each segment takes bytes, so the file bounds the loop.
    let count = b.u64()?;
    let mut segments = Vec::new();
    for _ in 0..count {
        segments.push(segment(&mut b)?);
    }
    b.tag(b"CP:1>\0")?;
    Ok(segments)
}

fn segment(b: &mut Bytes) -> Result<SegmentMeta> {
    b.tag(b"<1:CS\0")?;
    let rows = b.u64()?;
    let _base_id = b.u64()?;
    let class = b.u32()?;
    let sub_class = b.u32()?;
    if class != HYBRID_RLE {
        // [MS-XLDM] 2.3.1.1: a column's data always uses the hybrid. The others are for
        // the engine's own index files.
        return Err(Error::Unsupported("the segment's compression is unknown"));
    }
    let _bookmark_bits = b.u64()?;
    let _allocated = b.u64()?;
    let run_words = b.u64()?;
    let _needs_resizing = b.u8()?;
    let _first_run_value = b.u32()?;

    b.tag(b"<1:SS\0")?;
    let _distinct = b.u64()?;
    let min_id = b.u32()?;
    let max_id = b.u32()?;
    let _original_min_id = b.u32()?;
    let _sort_order = b.u64()?;
    let stats_rows = b.u64()?;
    let has_nulls = b.flag()?;
    let _runs = b.u64()?;
    let _other_runs = b.u64()?;
    b.tag(b"SS:1>\0")?;
    if stats_rows != rows {
        return Err(Error::Corrupt("a segment gives two row counts"));
    }

    let packed_rows = if b.flag()? {
        b.tag(b"<1:CS\0")?;
        let rows = b.u64()?;
        let _base_id = b.u64()?;
        if b.flag()? {
            return Err(Error::Corrupt("a sub-segment has its own sub-segment"));
        }
        b.tag(b"CS:1>\0")?;
        Some(rows)
    } else {
        None
    };
    b.tag(b"CS:1>\0")?;

    Ok(SegmentMeta {
        rows,
        packing: packing(sub_class)?,
        run_words,
        min_id,
        max_id,
        has_nulls,
        packed_rows,
    })
}

/// [MS-XLDM] 2.7.1: the widths that exist.
fn packing(class: u32) -> Result<Packing> {
    if class == COUNTING {
        return Ok(Packing::Counting);
    }
    match class.checked_sub(NO_SPLIT) {
        Some(bits @ (1..=10 | 12 | 16 | 21 | 32)) => Ok(Packing::Bits(bits)),
        _ => Err(Error::Unsupported("the segment's bit packing is unknown")),
    }
}
