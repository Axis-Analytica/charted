use std::collections::HashSet;

use crate::dictionary::{self, Dictionary};
use crate::idf::{Cursor, Segment};
use crate::value::{Linear, micros};
use crate::{ColumnSpec, DataType, Encoding, Error, NULL_ID, Result, TextDictionary};

/// The most rows [`PartitionReader::next_batch`] gives at once, whatever it is asked for.
pub const MAX_BATCH: usize = 1 << 20;

/// What a file may ask for. A few bytes can claim billions of rows, so these, and not the
/// file's size, bound the work of reading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Rows in one partition of a column.
    pub max_rows: u64,
    /// Bytes of a dictionary's text as UTF-8. The default is the most an Arrow string
    /// array with 32-bit offsets can hold.
    pub max_text_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            // The engine's own limit for a table ([MS-XLDM] 2.7.3.16).
            max_rows: 2_000_000_000,
            max_text_bytes: i32::MAX as usize,
        }
    }
}

/// Values of consecutive rows. A null's place holds 0, `false` or code 0.
#[derive(Debug, Clone, PartialEq)]
pub enum Values {
    Int64(Vec<i64>),
    Double(Vec<f64>),
    /// Ten-thousandths: 12_3400 is 12.34.
    Decimal(Vec<i64>),
    /// Microseconds since 1970-01-01 00:00, without a time zone.
    Timestamp(Vec<i64>),
    Boolean(Vec<bool>),
    /// Positions in the column's [`TextDictionary`].
    Text(Vec<u32>),
}

/// Consecutive rows of a column.
#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    pub values: Values,
    /// Per row, whether it has a value; `None` if they all do.
    pub valid: Option<Vec<bool>>,
}

impl Batch {
    pub fn len(&self) -> usize {
        match &self.values {
            Values::Int64(v) | Values::Decimal(v) | Values::Timestamp(v) => v.len(),
            Values::Double(v) => v.len(),
            Values::Boolean(v) => v.len(),
            Values::Text(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_null(&self, row: usize) -> bool {
        self.valid
            .as_ref()
            .is_some_and(|v| v.get(row) == Some(&false))
    }
}

/// Turns one column's ids into values. It holds the column's dictionary, decoded once;
/// the rows are read per partition with [`partition`](Self::partition).
pub struct ColumnDecoder {
    source: Source,
    limits: Limits,
}

enum Source {
    Int64(Numbers<i64>),
    Double(Numbers<f64>),
    Decimal(Numbers<i64>),
    Timestamp(Numbers<f64>),
    Boolean(Numbers<i64>),
    Text(TextDictionary),
}

/// Values by dictionary position, or worked out from the id.
enum Numbers<T> {
    Listed(Vec<T>),
    Linear(Linear),
}

impl ColumnDecoder {
    /// `dictionary` is the column's dictionary file, if its metadata names one.
    pub fn new(spec: &ColumnSpec, dictionary: Option<&[u8]>, limits: &Limits) -> Result<Self> {
        use DataType::*;
        const MISMATCH: Error = Error::Unsupported("its stored numbers don't fit its type");
        match spec.data_type {
            Binary => return Err(Error::Unsupported("it holds binary data")),
            Other => return Err(Error::Unsupported("its data type is unknown")),
            _ => {}
        }
        let (longs, reals, text) = match spec.encoding {
            Encoding::Value { base, magnitude } => {
                let linear = Linear::new(base, magnitude)?;
                (
                    Some(Numbers::Linear(linear)),
                    Some(Numbers::Linear(linear)),
                    None,
                )
            }
            Encoding::Dictionary { flags } => match dictionary
                .map(|d| dictionary::parse(d, flags, limits))
                .transpose()?
            {
                // Only nulls: nothing to look up, whatever the type.
                None => (
                    Some(Numbers::Listed(vec![])),
                    Some(Numbers::Listed(vec![])),
                    Some(TextDictionary::default()),
                ),
                Some(Dictionary::Long(v)) => {
                    let exact = v.iter().all(|v| v.unsigned_abs() <= 1 << 53);
                    let reals = (exact && matches!(spec.data_type, Double | DateTime))
                        .then(|| Numbers::Listed(v.iter().map(|v| *v as f64).collect()));
                    (Some(Numbers::Listed(v)), reals, None)
                }
                Some(Dictionary::Real(v)) => (None, Some(Numbers::Listed(v)), None),
                Some(Dictionary::Text(t)) => (None, None, Some(t)),
            },
        };
        let source = match spec.data_type {
            Int64 => longs.map(Source::Int64),
            Decimal => longs.map(Source::Decimal),
            Boolean => longs.map(Source::Boolean),
            Double => reals.map(Source::Double),
            DateTime => reals.map(Source::Timestamp),
            Text => text.map(Source::Text),
            Binary | Other => None,
        };
        Ok(Self {
            source: source.ok_or(MISMATCH)?,
            limits: *limits,
        })
    }

    /// A text column's distinct values.
    pub fn text(&self) -> Option<&TextDictionary> {
        match &self.source {
            Source::Text(t) => Some(t),
            _ => None,
        }
    }

    /// Reads one partition of the column. Everything about the files that can be checked
    /// without reading every row is checked here.
    ///
    /// `rows` is the partition's row count from the metadata, which must be right.
    pub fn partition<'a>(
        &'a self,
        idf: &'a [u8],
        idfmeta: &[u8],
        rows: Option<u64>,
    ) -> Result<PartitionReader<'a>> {
        let metas = crate::idfmeta::parse(idfmeta)?;
        let total = metas
            .iter()
            .try_fold(0u64, |sum, m| sum.checked_add(m.rows))
            .filter(|sum| *sum <= self.limits.max_rows)
            .ok_or(Error::Limit("its row count"))?;
        if rows.is_some_and(|rows| rows != total) {
            return Err(Error::Corrupt("its row count differs from the table's"));
        }
        Ok(PartitionReader {
            column: self,
            segments: crate::idf::segments(idf, metas)?,
            at: 0,
            cursor: Cursor::default(),
            left: 0,
            rows: total,
            ids: Vec::new(),
        }
        .start())
    }
}

/// Reads a partition's rows in order, a batch at a time.
pub struct PartitionReader<'a> {
    column: &'a ColumnDecoder,
    segments: Vec<Segment<'a>>,
    at: usize,
    cursor: Cursor,
    /// Rows of segment `at` not read yet.
    left: u64,
    rows: u64,
    ids: Vec<u32>,
}

impl PartitionReader<'_> {
    fn start(mut self) -> Self {
        self.left = self.segments.first().map_or(0, Segment::rows);
        self
    }

    /// All rows of the partition, read or not.
    pub fn rows(&self) -> u64 {
        self.rows
    }

    /// The next rows: at most `max` and at most [`MAX_BATCH`]. A batch never spans two
    /// segments, so it may be shorter. `None` at the end.
    pub fn next_batch(&mut self, max: usize) -> Result<Option<Batch>> {
        let Some(has_nulls) = self.next_ids(max)? else {
            return Ok(None);
        };
        self.column.batch(&self.ids, has_nulls).map(Some)
    }

    /// Fills `self.ids` and says whether nulls may be among them.
    fn next_ids(&mut self, max: usize) -> Result<Option<bool>> {
        let max = max.clamp(1, MAX_BATCH);
        self.ids.clear();
        while let Some(segment) = self.segments.get(self.at) {
            if self.left > 0 {
                let n = usize::try_from(self.left).map_or(max, |left| left.min(max));
                self.cursor.read(segment, n, &mut self.ids)?;
                if self.ids.len() != n {
                    return Err(Error::Corrupt("a segment ends early"));
                }
                self.left -= n as u64;
                return Ok(Some(segment.has_nulls()));
            }
            self.at += 1;
            self.cursor = Cursor::default();
            self.left = self.segments.get(self.at).map_or(0, Segment::rows);
        }
        Ok(None)
    }

    /// Counts the rows that are left into `tally`, without turning them into values. Not
    /// for row number columns: all their values differ, and none of them is in the file,
    /// so a few bytes could make this remember billions.
    pub fn tally(mut self, tally: &mut Tally) -> Result<()> {
        if self.segments.iter().any(Segment::counts) {
            return Err(Error::Unsupported("row numbers aren't tallied"));
        }
        while self.next_ids(MAX_BATCH)?.is_some() {
            for id in &self.ids {
                tally.add(*id);
            }
        }
        Ok(())
    }
}

/// Counts a column's rows, nulls and distinct values, to compare with the engine's own
/// statistics with [`ColumnRow::check`](crate::ColumnRow::check). It takes a bit per id up to
/// the highest one used, or at worst a few bytes per distinct value.
#[derive(Debug, Default)]
pub struct Tally {
    pub rows: u64,
    pub nulls: u64,
    distinct: u64,
    bits: Vec<u64>,
    high: HashSet<u32>,
    last: Option<u32>,
}

/// Ids below this are counted in a bit map of at most 2 MB.
const TALLY_BITS: u32 = 1 << 24;

impl Tally {
    pub fn new() -> Self {
        Self::default()
    }

    /// Distinct values, null counting as one.
    pub fn distinct(&self) -> u64 {
        self.distinct + self.high.len() as u64
    }

    fn add(&mut self, id: u32) {
        self.rows += 1;
        self.nulls += u64::from(id == NULL_ID);
        if self.last == Some(id) {
            return;
        }
        self.last = Some(id);
        if id >= TALLY_BITS {
            self.high.insert(id);
            return;
        }
        let word = (id / 64) as usize;
        if word >= self.bits.len() {
            self.bits.resize(word + 1, 0);
        }
        let bit = 1u64 << (id % 64);
        self.distinct += u64::from(self.bits[word] & bit == 0);
        self.bits[word] |= bit;
    }
}

const NO_ENTRY: Error = Error::Corrupt("a row uses a value its dictionary doesn't have");

impl ColumnDecoder {
    fn batch(&self, ids: &[u32], has_nulls: bool) -> Result<Batch> {
        let values = match &self.source {
            Source::Int64(n) => Values::Int64(each(ids, |id| n.long(id))?),
            Source::Decimal(n) => Values::Decimal(each(ids, |id| n.long(id))?),
            Source::Boolean(n) => Values::Boolean(each(ids, |id| match n.long(id)? {
                0 => Ok(false),
                1 | -1 => Ok(true),
                _ => Err(Error::Corrupt("a true/false value is neither")),
            })?),
            Source::Double(n) => Values::Double(each(ids, |id| n.real(id))?),
            Source::Timestamp(n) => Values::Timestamp(each(ids, |id| {
                micros(n.real(id)?).ok_or(Error::Corrupt("a date is outside the calendar"))
            })?),
            Source::Text(t) => Values::Text(each(ids, |id| {
                let code = id.checked_sub(NULL_ID + 1).ok_or(NO_ENTRY)?;
                if (code as usize) < t.len() {
                    Ok(code)
                } else {
                    Err(NO_ENTRY)
                }
            })?),
        };
        let valid = has_nulls
            .then(|| ids.iter().map(|id| *id != NULL_ID).collect::<Vec<_>>())
            .filter(|v| v.contains(&false));
        Ok(Batch { values, valid })
    }
}

/// Dates repeat a lot, and so does everything else: the last id's value is kept.
fn each<T: Copy + Default>(ids: &[u32], value: impl Fn(u32) -> Result<T>) -> Result<Vec<T>> {
    let mut last = (NULL_ID, T::default());
    ids.iter()
        .map(|id| {
            if *id != last.0 {
                let v = if *id == NULL_ID {
                    T::default()
                } else {
                    value(*id)?
                };
                last = (*id, v);
            }
            Ok(last.1)
        })
        .collect()
}

fn entry<T: Copy>(values: &[T], id: u32) -> Result<T> {
    id.checked_sub(NULL_ID + 1)
        .and_then(|i| values.get(i as usize))
        .copied()
        .ok_or(NO_ENTRY)
}

impl Numbers<i64> {
    fn long(&self, id: u32) -> Result<i64> {
        match self {
            Self::Listed(v) => entry(v, id),
            Self::Linear(l) => l.long(id),
        }
    }
}

impl Numbers<f64> {
    fn real(&self, id: u32) -> Result<f64> {
        match self {
            Self::Listed(v) => entry(v, id),
            Self::Linear(l) => l.real(id),
        }
    }
}
