//! A cursor over untrusted bytes: every read is checked.

use crate::{Error, Result};

#[derive(Clone)]
pub(crate) struct Bytes<'a> {
    rest: &'a [u8],
    /// What is being read, for the error.
    what: &'static str,
}

impl<'a> Bytes<'a> {
    pub fn new(data: &'a [u8], what: &'static str) -> Self {
        Self { rest: data, what }
    }

    /// `n` is a count from the file, so it may be anything.
    pub fn take(&mut self, n: u64) -> Result<&'a [u8]> {
        let n = usize::try_from(n).map_err(|_| Error::Truncated(self.what))?;
        let (head, rest) = self
            .rest
            .split_at_checked(n)
            .ok_or(Error::Truncated(self.what))?;
        self.rest = rest;
        Ok(head)
    }

    /// `count` items of `size` bytes each.
    pub fn items(&mut self, count: u64, size: u64) -> Result<&'a [u8]> {
        let n = count.checked_mul(size).ok_or(Error::Truncated(self.what))?;
        self.take(n)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let (head, rest) = self
            .rest
            .split_first_chunk::<N>()
            .ok_or(Error::Truncated(self.what))?;
        self.rest = rest;
        Ok(*head)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    /// A fixed marker that must be next.
    pub fn tag(&mut self, tag: &[u8]) -> Result<()> {
        if self.take(tag.len() as u64)? == tag {
            Ok(())
        } else {
            Err(Error::Corrupt("a marker is missing"))
        }
    }

    pub fn flag(&mut self) -> Result<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::Corrupt("a flag is neither 0 nor 1")),
        }
    }
}

pub(crate) fn u32_at(data: &[u8], index: usize) -> Option<u32> {
    let at = index.checked_mul(4)?;
    Some(u32::from_le_bytes(*data.get(at..)?.first_chunk()?))
}

pub(crate) fn u64_at(data: &[u8], index: usize) -> Option<u64> {
    let at = index.checked_mul(8)?;
    Some(u64::from_le_bytes(*data.get(at..)?.first_chunk()?))
}
