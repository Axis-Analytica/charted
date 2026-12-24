//! Reads the column store (VertiPaq) embedded in a Power BI file.
//!
//! The format is Microsoft's open specification [MS-XLDM]; the parts it leaves out are
//! from pbixray (MIT, see LICENSE-PBIXRAY). This crate has no file, zip, SQLite or Arrow
//! code. It takes the bytes of a column's files and gives its values, a batch at a time.
//!
//! Each column of a table is stored on its own: one number (an id) per row in `.idf`
//! files, one per partition; a `.idfmeta` file that says how to read each `.idf`; and for
//! most columns a `.dictionary` file with the value of every id. [`COLUMNS_SQL`] and
//! [`PARTITIONS_SQL`] find those files. Newer files have an `.idfx` in place of the first
//! two, and no `.idfmeta` name; [`split_idfx`] gives its two parts.
//!
//! ```
//! use charted_vertipaq::*;
//!
//! /// `file` gives a file's bytes from the backup by its name.
//! fn read<'a>(
//!     column: &ColumnRow,
//!     partitions: &[PartitionRow],
//!     file: impl Fn(&str) -> &'a [u8],
//! ) -> Result<()> {
//!     let dictionary = column.dictionary_file.as_deref().map(&file);
//!     let decoder = ColumnDecoder::new(&column.spec()?, dictionary, &Limits::default())?;
//!     for p in partitions.iter().filter(|p| Some(p.storage_id) == column.storage_id) {
//!         let (Some(idf), Some(meta)) = (&p.idf_file, &p.idfmeta_file) else {
//!             return Err(Error::Unsupported("the file holds no data for it"));
//!         };
//!         let rows = p.rows.and_then(|n| u64::try_from(n).ok());
//!         let mut reader = decoder.partition(file(idf), file(meta), rows)?;
//!         while let Some(batch) = reader.next_batch(65_536)? {
//!             match &batch.values {
//!                 // Codes: positions in `decoder.text()`, an Arrow dictionary array.
//!                 Values::Text(codes) => drop(codes),
//!                 Values::Int64(numbers) => drop(numbers),
//!                 _ => {}
//!             }
//!         }
//!     }
//!     Ok(())
//! }
//! ```
//!
//! The bytes come from strangers' files. Nothing here panics, loops without end or
//! allocates by a size the file merely claims; damaged input gives an [`Error`]. Where the
//! engine recorded something twice, the two must agree, because a wrong number is worse
//! than none.
#![forbid(unsafe_code)]

mod bytes;
mod column;
mod dictionary;
mod error;
mod huffman;
mod idf;
mod idfmeta;
mod metadata;
mod value;

pub use column::{Batch, ColumnDecoder, Limits, MAX_BATCH, PartitionReader, Tally, Values};
pub use dictionary::TextDictionary;
pub use error::{Error, Result};
pub use idfmeta::split_idfx;
pub use metadata::{
    COLUMNS_SQL, ColumnKind, ColumnRow, ColumnSpec, DataType, Encoding, PARTITIONS_SQL,
    PartitionRow,
};

/// The id of a null, in every column. The first value's id is one more.
const NULL_ID: u32 = 2;
