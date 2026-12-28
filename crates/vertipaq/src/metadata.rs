//! What the decoder must be told about a column, and where that is in the file.
//!
//! A Power BI model carries a SQLite database, `metadata.sqlitedb`. This crate doesn't
//! open it. It gives the two queries that find what it needs, [`COLUMNS_SQL`] and
//! [`PARTITIONS_SQL`], and a plain struct for the rows of each, with a field per result
//! column in the same order.
//!
//! The tables involved, one row each per:
//!
//! - `Table`, `Column`: a table or column of the model, or one of the engine's own.
//! - `ColumnStorage`: a stored column, with the engine's statistics about it.
//! - `DictionaryStorage`: how a stored column's ids turn into values.
//! - `ColumnPartitionStorage`: a stored column's part in one partition: its `.idf` file.
//! - `SegmentStorage`: that part's `.idfmeta` file.
//! - `PartitionStorage`: a partition; `StoragePosition` is its place in the table.
//! - `SegmentMapStorage`: a partition's row count.
//! - `StorageFile`: a file's name inside the backup. Names were unique in every file seen.

use crate::{Error, Result, Tally};

/// Every column of the model's own tables, one row per column: a [`ColumnRow`].
///
/// - `t.SystemFlags & 1` marks the tables the engine keeps for itself (hierarchies and
///   relationship indexes, named `H$...` and `R$...`).
/// - A calculated table's columns have no `ExplicitName`, and most calculated columns have
///   type 1 (automatic) as their `ExplicitDataType`; the inferred ones apply.
/// - Storage is joined loosely: a column without any (a DirectQuery table, a calculated
///   column in error) still gives a row, with nulls.
pub const COLUMNS_SQL: &str = "\
SELECT t.ID, t.Name, c.ID, COALESCE(c.ExplicitName, c.InferredName), c.Type,
       CASE WHEN c.ExplicitDataType = 1 THEN c.InferredDataType ELSE c.ExplicitDataType END,
       cs.ID, ds.Type, ds.DataType, ds.BaseId, ds.Magnitude, ds.DictionaryFlags, df.FileName,
       cs.Statistics_DistinctStates, cs.Statistics_RowCount, cs.Statistics_HasNulls
FROM [Table] t
JOIN [Column] c ON c.TableID = t.ID
LEFT JOIN ColumnStorage cs ON cs.ID = c.ColumnStorageID
LEFT JOIN DictionaryStorage ds ON ds.ID = cs.DictionaryStorageID
LEFT JOIN StorageFile df ON df.ID = ds.StorageFileID
WHERE t.SystemFlags & 1 = 0
ORDER BY t.ID, cs.StoragePosition, c.ID";

/// The files of every stored column, one row per column and partition: a
/// [`PartitionRow`]. A column's rows come in the order its partitions are to be read;
/// all columns of a table have the same partitions in the same order.
pub const PARTITIONS_SQL: &str = "\
SELECT cps.ColumnStorageID, f.FileName, m.FileName, sm.RecordCount
FROM ColumnPartitionStorage cps
JOIN PartitionStorage ps ON ps.ID = cps.PartitionStorageID
LEFT JOIN SegmentMapStorage sm ON sm.ID = ps.SegmentMapStorageID
LEFT JOIN StorageFile f ON f.ID = cps.StorageFileID
LEFT JOIN SegmentStorage ss ON ss.ID = cps.SegmentStorageID
LEFT JOIN StorageFile m ON m.ID = ss.StorageFileID
ORDER BY cps.ColumnStorageID, ps.StoragePosition, ps.ID";

/// One row of [`COLUMNS_SQL`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ColumnRow {
    /// `Table.ID`
    pub table_id: i64,
    /// `Table.Name`
    pub table: String,
    /// `Column.ID`
    pub column_id: i64,
    /// `Column.ExplicitName`, else `Column.InferredName`
    pub name: Option<String>,
    /// `Column.Type`; see [`ColumnKind`]
    pub kind: i64,
    /// `Column.ExplicitDataType`, or `Column.InferredDataType` if that is automatic;
    /// see [`DataType`]
    pub data_type: Option<i64>,
    /// `ColumnStorage.ID`, which finds the column's [`PartitionRow`]s
    pub storage_id: Option<i64>,
    /// `DictionaryStorage.Type`: 1 for a dictionary, 2 for numbers worked out from the id
    pub encoding: Option<i64>,
    /// `DictionaryStorage.DataType`: 2 text, 6 whole numbers, 8 reals
    pub stored_type: Option<i64>,
    /// `DictionaryStorage.BaseId`
    pub base_id: Option<i64>,
    /// `DictionaryStorage.Magnitude`
    pub magnitude: Option<f64>,
    /// `DictionaryStorage.DictionaryFlags`
    pub dictionary_flags: Option<i64>,
    /// `StorageFile.FileName` of the dictionary. A dictionary column without a file has
    /// only nulls.
    pub dictionary_file: Option<String>,
    /// `ColumnStorage.Statistics_DistinctStates`; see [`check`](Self::check)
    pub distinct: Option<i64>,
    /// `ColumnStorage.Statistics_RowCount`
    pub rows: Option<i64>,
    /// `ColumnStorage.Statistics_HasNulls`
    pub has_nulls: Option<bool>,
}

/// One row of [`PARTITIONS_SQL`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PartitionRow {
    /// `ColumnPartitionStorage.ColumnStorageID`
    pub storage_id: i64,
    /// `StorageFile.FileName` of the `.idf` file
    pub idf_file: Option<String>,
    /// `StorageFile.FileName` of the `.idfmeta` file (always the `.idf` name plus `meta`)
    pub idfmeta_file: Option<String>,
    /// `SegmentMapStorage.RecordCount`
    pub rows: Option<i64>,
}

/// `Column.Type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnKind {
    /// Loaded from the table's source.
    Data,
    /// A calculated column of a table.
    Calculated,
    /// The hidden row number every table has.
    RowNumber,
    /// A column of a calculated table.
    CalculatedTableColumn,
}

impl ColumnKind {
    pub fn from_number(n: i64) -> Option<Self> {
        Some(match n {
            1 => Self::Data,
            2 => Self::Calculated,
            3 => Self::RowNumber,
            4 => Self::CalculatedTableColumn,
            _ => return None,
        })
    }
}

/// `Column.ExplicitDataType` and `InferredDataType`: the tabular object model's numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataType {
    Text,
    Int64,
    Double,
    DateTime,
    /// Currency: four decimals, exact.
    Decimal,
    Boolean,
    Binary,
    /// Variant, unknown or a number that isn't listed.
    Other,
}

impl DataType {
    pub fn from_number(n: i64) -> Self {
        match n {
            2 => Self::Text,
            6 => Self::Int64,
            8 => Self::Double,
            9 => Self::DateTime,
            10 => Self::Decimal,
            11 => Self::Boolean,
            17 => Self::Binary,
            _ => Self::Other,
        }
    }
}

/// How a stored column's ids become values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Encoding {
    /// Looked up in a dictionary file, whose `DictionaryFlags` these are.
    Dictionary { flags: i64 },
    /// `(id + base) / magnitude`.
    Value { base: i64, magnitude: f64 },
}

/// All the decoder needs to know of a column besides its files.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnSpec {
    pub data_type: DataType,
    pub encoding: Encoding,
}

impl ColumnRow {
    /// Compares a finished tally of the whole column with the engine's own statistics.
    ///
    /// They agreed for every column of every file seen. The engine's distinct count is an
    /// odd one: [MS-XLDM] says it includes null, and for columns without a dictionary it
    /// does, but for the others it counts the dictionary's values, and gives 1 for a
    /// column of nulls. A dictionary may well keep values no row uses any more, so a wrong
    /// distinct count alone may be harmless.
    ///
    /// Without rows it isn't looked at: a table that never had any, such as one that only
    /// holds measures or that Power BI reads with DirectQuery, still has a count of 1.
    pub fn check(&self, tally: &Tally) -> Result<()> {
        let differs = |recorded: Option<i64>, counted: u64| {
            recorded.is_some_and(|n| u64::try_from(n) != Ok(counted))
        };
        if differs(self.rows, tally.rows) {
            return Err(Error::Corrupt("the engine counted other rows"));
        }
        if self.has_nulls.is_some_and(|n| n != (tally.nulls > 0)) {
            return Err(Error::Corrupt("the engine saw nulls otherwise"));
        }
        let mut distinct = tally.distinct();
        if self.encoding == Some(1) && tally.nulls > 0 {
            distinct = distinct.saturating_sub(1).max(1);
        }
        if tally.rows > 0 && differs(self.distinct, distinct) {
            return Err(Error::Corrupt("the engine counted other distinct values"));
        }
        Ok(())
    }

    /// Checks the row and picks out what decoding needs.
    pub fn spec(&self) -> Result<ColumnSpec> {
        if self.storage_id.is_none() {
            return Err(Error::Unsupported("the file holds no data for it"));
        }
        let encoding = match (self.encoding, self.base_id) {
            (Some(1), Some(base)) => {
                // The id before the first entry, which is the null id. It never varied.
                if base != i64::from(crate::NULL_ID) {
                    return Err(Error::Unsupported("its dictionary starts at an odd id"));
                }
                Encoding::Dictionary {
                    flags: self
                        .dictionary_flags
                        .ok_or(Error::Corrupt("its dictionary has no flags"))?,
                }
            }
            (Some(2), Some(base)) => Encoding::Value {
                base,
                magnitude: self
                    .magnitude
                    .ok_or(Error::Corrupt("its encoding has no magnitude"))?,
            },
            _ => return Err(Error::Unsupported("its encoding is unknown")),
        };
        Ok(ColumnSpec {
            data_type: self
                .data_type
                .map_or(DataType::Other, DataType::from_number),
            encoding,
        })
    }
}
