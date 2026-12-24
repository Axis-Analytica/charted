//! `.idf`: one id per row, as runs mixed with bit-packed stretches.
//!
//! [MS-XLDM] 2.3.1.1 and 2.7.3. Per segment: a count of 8-byte units, the run list, then
//! (when the segment has one) another count and the bit-packed sub-segment. A run is two
//! 32-bit words. If the first is an id, the second says how often it repeats. If the first
//! is negative, the second is how many of the next bit-packed ids to take; the first is
//! then -1 minus the number of packed ids taken before, which is checked here.

use crate::bytes::{Bytes, u32_at, u64_at};
use crate::idfmeta::{Packing, SegmentMeta};
use crate::{Error, NULL_ID, Result};

/// Ids are signed 32-bit integers ([MS-XLDM] 2.3).
const MAX_ID: u64 = i32::MAX as u64;

/// One segment, checked against its metadata.
pub(crate) struct Segment<'a> {
    meta: SegmentMeta,
    /// Only the part in use.
    runs: &'a [u8],
    packed: &'a [u8],
    /// Added to every packed id.
    packed_base: u32,
}

/// Reads the segments that `metas` describes. Bytes after them are padding.
pub(crate) fn segments(data: &[u8], metas: Vec<SegmentMeta>) -> Result<Vec<Segment<'_>>> {
    let mut b = Bytes::new(data, "a segment");
    metas.into_iter().map(|m| segment(&mut b, m)).collect()
}

fn segment<'a>(b: &mut Bytes<'a>, meta: SegmentMeta) -> Result<Segment<'a>> {
    let units = b.u64()?;
    let list = b.items(units, 8)?;
    let mut runs = Bytes::new(list, "a segment's run list");
    if !meta.run_words.is_multiple_of(2) {
        return Err(Error::Corrupt("a run list has half a run"));
    }
    let runs = runs.items(meta.run_words, 4)?;
    let packed = match meta.packed_rows {
        Some(_) => {
            let units = b.u64()?;
            b.items(units, 8)?
        }
        None => &[],
    };
    if meta.rows > 0 && (meta.min_id > meta.max_id || u64::from(meta.max_id) > MAX_ID) {
        return Err(Error::Corrupt("a segment's id range is impossible"));
    }
    let packed_rows = meta.packed_rows.unwrap_or(0);
    if let Packing::Bits(bits) = meta.packing {
        let units = packed_rows.div_ceil(u64::from(64 / bits));
        if units > (packed.len() / 8) as u64 {
            return Err(Error::Truncated("a segment's packed ids"));
        }
    }
    // A segment with nulls packs from the null id up, one without packs from its own
    // lowest id. The lowest id in the metadata leaves nulls out.
    let packed_base = if meta.has_nulls { NULL_ID } else { meta.min_id };
    let segment = Segment {
        meta,
        runs,
        packed,
        packed_base,
    };
    segment.check()?;
    Ok(segment)
}

impl Segment<'_> {
    pub fn rows(&self) -> u64 {
        self.meta.rows
    }

    /// Whether its ids simply count up, stored as nothing but a row count.
    pub fn counts(&self) -> bool {
        self.meta.packing == Packing::Counting
    }

    pub fn has_nulls(&self) -> bool {
        self.meta.has_nulls
    }

    /// The runs must add up to the row count, so reading can rely on it.
    fn check(&self) -> Result<()> {
        let (mut rows, mut packed) = (0u64, 0u64);
        for i in 0..self.runs.len() / 8 {
            let (id, count) = self.run(i)?;
            rows = rows.saturating_add(u64::from(count));
            if id > i32::MAX as u32 {
                if u64::from(!id) != packed {
                    return Err(Error::Corrupt("a packed stretch starts in the wrong place"));
                }
                packed = packed.saturating_add(u64::from(count));
            } else if count > 0 {
                self.checked(id)?;
            }
        }
        if rows != self.meta.rows {
            return Err(Error::Corrupt("a segment's runs don't add up to its rows"));
        }
        if packed > self.meta.packed_rows.unwrap_or(0) {
            return Err(Error::Corrupt("a segment uses more packed ids than it has"));
        }
        Ok(())
    }

    fn run(&self, i: usize) -> Result<(u32, u32)> {
        match (u32_at(self.runs, 2 * i), u32_at(self.runs, 2 * i + 1)) {
            (Some(id), Some(count)) => Ok((id, count)),
            _ => Err(Error::Truncated("a segment's run list")),
        }
    }

    /// An id outside the range the engine recorded would decode to a wrong value.
    fn checked(&self, id: u32) -> Result<u32> {
        let null = self.meta.has_nulls && id == NULL_ID;
        if null || (self.meta.min_id..=self.meta.max_id).contains(&id) {
            Ok(id)
        } else {
            Err(Error::Corrupt("an id is outside its segment's range"))
        }
    }

    /// Appends packed ids `from..from + count`.
    fn unpack(&self, from: u64, count: u64, out: &mut Vec<u32>) -> Result<()> {
        let base = u64::from(self.packed_base);
        let id = |raw: u64| -> Result<u32> {
            let id = u32::try_from(base + raw)
                .map_err(|_| Error::Corrupt("an id is outside its segment's range"))?;
            self.checked(id)
        };
        match self.meta.packing {
            Packing::Counting => {
                for i in from..from + count {
                    out.push(id(i)?);
                }
            }
            Packing::Bits(bits) => {
                let per_word = u64::from(64 / bits);
                let mask = (1u64 << bits) - 1;
                let (mut at, end) = (from, from + count);
                while at < end {
                    let word = usize::try_from(at / per_word)
                        .ok()
                        .and_then(|i| u64_at(self.packed, i))
                        .ok_or(Error::Truncated("a segment's packed ids"))?;
                    let first = at % per_word;
                    let last = per_word.min(first + (end - at));
                    for slot in first..last {
                        out.push(id(word >> (slot * u64::from(bits)) & mask)?);
                    }
                    at += last - first;
                }
            }
        }
        Ok(())
    }
}

/// Where reading has got to inside a segment.
#[derive(Default)]
pub(crate) struct Cursor {
    run: usize,
    /// Rows of that run already read.
    used: u32,
    /// Packed ids already read.
    packed: u64,
}

impl Cursor {
    /// Appends up to `max` ids. `out` grows by what is really read, never more.
    pub fn read(&mut self, segment: &Segment, max: usize, out: &mut Vec<u32>) -> Result<()> {
        let mut left = max;
        while left > 0 && self.run < segment.runs.len() / 8 {
            let (id, count) = segment.run(self.run)?;
            let n = ((count - self.used) as usize).min(left);
            if id > i32::MAX as u32 {
                segment.unpack(self.packed, n as u64, out)?;
                self.packed += n as u64;
            } else {
                out.resize(out.len() + n, id);
            }
            left -= n;
            self.used += n as u32;
            if self.used == count {
                self.run += 1;
                self.used = 0;
            }
        }
        Ok(())
    }
}
