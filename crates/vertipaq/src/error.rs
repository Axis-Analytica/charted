use std::fmt;

/// Why a column could not be read. No variant carries text from the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The file ends before the named part does.
    Truncated(&'static str),
    /// The file contradicts itself or its metadata.
    Corrupt(&'static str),
    /// The file may be fine, but this crate doesn't read this kind of data.
    Unsupported(&'static str),
    /// The file asks for more than the caller's [`Limits`](crate::Limits) allow.
    Limit(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated(what) => write!(f, "the column data ends inside {what}"),
            Self::Corrupt(what) => write!(f, "the column data is damaged: {what}"),
            Self::Unsupported(what) => write!(f, "this column can't be read: {what}"),
            Self::Limit(what) => write!(f, "the column is too large: {what}"),
        }
    }
}

impl std::error::Error for Error {}
