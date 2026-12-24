//! Reading bits, least significant bit of each byte first.

use crate::Error;

/// The most bits that can be used between two calls of [`BitReader::refill`].
pub(crate) const REFILL_BITS: u32 = 56;

/// A cursor over the bits of a slice. Reading past the end gives zeros, and is an error
/// at the next [`refill`](Self::refill) or at the caller's check of
/// [`used`](Self::used), so no single read needs a check of its own.
pub(crate) struct BitReader<'a> {
    data: &'a [u8],
    /// How many bits of `data` belong to the stream.
    limit: u64,
    /// The next byte to load. Runs past the end of `data` when zeros are loaded.
    next: usize,
    /// Loaded bits, the next one lowest. Bits above `loaded` are either zero or already
    /// what the next refill will put there.
    buffer: u64,
    loaded: u32,
}

impl<'a> BitReader<'a> {
    /// Reads the first `limit` bits of `data`.
    pub(crate) fn new(data: &'a [u8], limit: u64) -> Self {
        BitReader {
            data,
            limit,
            next: 0,
            buffer: 0,
            loaded: 0,
        }
    }

    /// Makes at least [`REFILL_BITS`] bits available.
    ///
    /// Fails once more bits were used than there are, so a loop that refills in each
    /// round and uses at least one bit in each round ends soon after the input does.
    #[inline(always)]
    pub(crate) fn refill(&mut self) -> Result<(), Error> {
        if let Some(bytes) = self.data.get(self.next..).and_then(|d| d.first_chunk()) {
            self.buffer |= u64::from_le_bytes(*bytes) << self.loaded;
            self.next += ((63 - self.loaded) >> 3) as usize;
            self.loaded |= REFILL_BITS;
            Ok(())
        } else {
            self.refill_at_end()
        }
    }

    #[cold]
    fn refill_at_end(&mut self) -> Result<(), Error> {
        if self.used() > self.limit {
            return Err(Error::Corrupt("the compressed data ends too early"));
        }
        while self.loaded < REFILL_BITS {
            let byte = self.data.get(self.next).copied().unwrap_or(0);
            self.buffer |= u64::from(byte) << self.loaded;
            self.next += 1;
            self.loaded += 8;
        }
        Ok(())
    }

    /// The next bits, without using them. Bits that were not refilled read as anything.
    #[inline(always)]
    pub(crate) fn peek(&self) -> u64 {
        self.buffer
    }

    /// Uses `count` bits.
    #[inline(always)]
    pub(crate) fn skip(&mut self, count: u32) {
        debug_assert!(count <= self.loaded);
        self.buffer >>= count;
        self.loaded -= count;
    }

    /// Uses `count` bits (at most 32) and returns them as a number.
    #[inline(always)]
    pub(crate) fn take(&mut self, count: u32) -> u32 {
        let value = self.buffer & ((1 << count) - 1);
        self.skip(count);
        value as u32
    }

    /// How many bits were used so far, counting any past the end.
    pub(crate) fn used(&self) -> u64 {
        self.next as u64 * 8 - u64::from(self.loaded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_low_bits_first_and_counts_them() {
        let data: Vec<u8> = (1..=20).collect();
        let mut bits = BitReader::new(&data, 160);
        for byte in 1..=20 {
            bits.refill().unwrap();
            assert_eq!(bits.take(3), byte & 7);
            assert_eq!(bits.take(5), byte >> 3);
            assert_eq!(bits.used(), u64::from(byte) * 8);
        }
    }

    #[test]
    fn stops_soon_after_the_end() {
        let mut bits = BitReader::new(&[0xff; 3], 24);
        bits.refill().unwrap();
        assert_eq!(bits.take(32), 0x00ff_ffff);
        assert_eq!(bits.used(), 32);
        assert!(bits.refill().is_err());
    }
}
