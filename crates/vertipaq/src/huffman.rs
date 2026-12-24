//! The Huffman coding of compressed dictionary pages ([MS-XLDM] 2.7.4).
//!
//! Ported from xmhuffman 0.3.2 (`src/xmhuffman_kernel.c`), MIT, Copyright (c) 2026
//! Igor Cotruta; see LICENSE-PBIXRAY. Differences: every string must end exactly on a
//! code's last bit, and a code that leaves some bit patterns unused is accepted (meeting
//! such a pattern is an error).
//!
//! It is a canonical code over bytes, at most 15 bits long, stored as code lengths alone.
//! The bits are written high to low into 16-bit little-endian words.

use crate::{Error, Result};

const SYMBOLS: usize = 256;
const MAX_BITS: usize = 15;

pub(crate) struct Table {
    /// Indexed by the next `bits` bits: the symbol in the high byte, its code's length in
    /// the low byte, 0 for a pattern no code starts with.
    entries: Vec<u16>,
    bits: u32,
}

impl Table {
    /// `lengths` has two 4-bit code lengths per byte, the lower symbol in the low half.
    pub fn new(lengths: &[u8; SYMBOLS / 2]) -> Result<Self> {
        let length = |symbol: usize| (lengths[symbol / 2] >> (4 * (symbol % 2)) & 15) as usize;
        let mut count = [0u32; MAX_BITS + 1];
        for symbol in 0..SYMBOLS {
            count[length(symbol)] += 1;
        }
        count[0] = 0;
        let bits = count.iter().rposition(|n| *n > 0).unwrap_or(0);

        // The first code of each length, and a check that the codes fit.
        let mut next = [0u32; MAX_BITS + 1];
        let mut code = 0u32;
        for len in 1..=bits {
            code = (code + count[len - 1]) << 1;
            next[len] = code;
            if code + count[len] > 1 << len {
                return Err(Error::Corrupt("a page's Huffman codes overlap"));
            }
        }

        let mut entries = vec![0u16; 1 << bits];
        for symbol in 0..SYMBOLS {
            let len = length(symbol);
            if len == 0 {
                continue;
            }
            let pad = bits - len;
            let from = (next[len] as usize) << pad;
            next[len] += 1;
            entries[from..from + (1 << pad)].fill((symbol << 8 | len) as u16);
        }
        Ok(Self {
            entries,
            bits: bits as u32,
        })
    }

    /// The bytes coded in bits `from..to` of `stream`, which must have been through
    /// [`swap_pairs`] and hold at least `to` bits.
    pub fn symbols<'a>(&'a self, stream: &'a [u8], from: u64, to: u64) -> Symbols<'a> {
        Symbols {
            table: self,
            stream,
            at: from,
            to,
            bad: None,
        }
    }
}

pub(crate) struct Symbols<'a> {
    table: &'a Table,
    stream: &'a [u8],
    at: u64,
    to: u64,
    bad: Option<Error>,
}

impl Iterator for Symbols<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.at >= self.to {
            return None;
        }
        // Without any codes the table has one entry, for "no code".
        let window = window(self.stream, self.at) >> (64 - self.table.bits.max(1));
        let entry = self.table.entries.get(window as usize).copied();
        let entry = entry.unwrap_or(0);
        if entry == 0 {
            self.bad = Some(Error::Corrupt("a page has bits that are no Huffman code"));
            self.at = self.to;
            return None;
        }
        self.at += u64::from(entry & 0xff);
        Some((entry >> 8) as u8)
    }
}

impl Symbols<'_> {
    /// Whether the bits were codes to the end, once the iterator has run out.
    pub fn finish(self) -> Result<()> {
        match self.bad {
            Some(e) => Err(e),
            None if self.at != self.to => {
                Err(Error::Corrupt("a string ends inside a Huffman code"))
            }
            None => Ok(()),
        }
    }
}

/// The 57 or more bits from bit `at` on, at the top of the word, then zeros.
fn window(stream: &[u8], at: u64) -> u64 {
    let rest = usize::try_from(at / 8)
        .ok()
        .and_then(|byte| stream.get(byte..))
        .unwrap_or_default();
    let word = match rest.first_chunk::<8>() {
        Some(bytes) => u64::from_be_bytes(*bytes),
        None => {
            let mut bytes = [0u8; 8];
            bytes[..rest.len()].copy_from_slice(rest);
            u64::from_be_bytes(bytes)
        }
    };
    word << (at % 8)
}

/// Turns the 16-bit little-endian words into bytes in reading order.
pub(crate) fn swap_pairs(stream: &[u8]) -> Vec<u8> {
    let mut out = stream.to_vec();
    for pair in out.as_chunks_mut::<2>().0 {
        pair.swap(0, 1);
    }
    out
}
