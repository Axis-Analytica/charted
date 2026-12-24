//! Compares this crate with Microsoft's C code, compiled by the test-only `ripbi-xpress9`.

mod blocks;
mod c_encoder;
mod encoded;
mod hostile;
mod samples;

use charted_xpress9::{Decoder, Error};

/// A small generator of repeatable random numbers (SplitMix64).
#[derive(Clone)]
pub struct Rng(pub u64);

impl Rng {
    pub fn number(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// From 0 up to but not including `end`.
    pub fn below(&mut self, end: usize) -> usize {
        (self.number() % end as u64) as usize
    }

    /// Below a random power of two up to 2 to the power of `bits`, so mostly small.
    pub fn skewed(&mut self, bits: usize) -> usize {
        let end = 2 << self.below(bits);
        self.below(end)
    }

    /// True once in `times`.
    pub fn one_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }

    pub fn bytes(&mut self, count: usize) -> Vec<u8> {
        (0..count).map(|_| self.number() as u8).collect()
    }
}

/// One block and the size it says it has when decoded.
#[derive(Clone)]
pub struct Block {
    pub bytes: Vec<u8>,
    pub size: usize,
}

pub fn header_word(block: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(block[index * 4..index * 4 + 4].try_into().unwrap())
}

/// Puts the right checksum in a block's header.
pub fn fix_checksum(block: &mut [u8]) {
    let mut crc = !0_u32;
    for &byte in &block[..28] {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0x82f6_3b78 } else { 0 };
        }
    }
    block[28..32].copy_from_slice(&(!crc).to_le_bytes());
}

/// Decodes valid blocks with both decoders, checks that they agree, and returns the data.
pub fn decode_valid(blocks: &[Block]) -> Vec<u8> {
    let mut ours = Decoder::new().unwrap();
    let mut theirs = ripbi_xpress9::Decoder::new().unwrap();
    let mut all = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let mut out = vec![0; block.size];
        let result = ours.decode_chunk(&block.bytes, &mut out);
        assert_eq!(result, Ok(()), "block {index} of {}", blocks.len());
        let mut their_out = vec![1; block.size];
        let result = theirs.decode_chunk(&block.bytes, &mut their_out);
        assert_eq!(result, Ok(()), "the C decoder, block {index}");
        assert!(out == their_out, "block {index} of {}", blocks.len());
        all.extend(out);
    }
    all
}

/// What the two decoders made of the same input.
#[derive(Debug, Default)]
pub struct Tally {
    pub accepted: u64,
    pub rejected: u64,
    /// Refused here and not by the C decoder, by reason.
    pub stricter: std::collections::BTreeMap<&'static str, u64>,
}

/// Decodes any blocks with both decoders until one fails, and checks that they agree or
/// that the difference is one of those the crate's documentation lists.
pub fn compare(blocks: &[Block], tally: &mut Tally) {
    let mut ours = Decoder::new().unwrap();
    let mut theirs = ripbi_xpress9::Decoder::new().unwrap();
    for block in blocks {
        let mut out = vec![0; block.size];
        let result = ours.decode_chunk(&block.bytes, &mut out);
        if result == Err(Error::Corrupt("the window is larger than XPress9 has")) {
            // Their decoder doesn't check for this, so don't trust it with such a block.
            assert_eq!(ours.decode_chunk(&block.bytes, &mut out), result);
            tally.rejected += 1;
            return;
        }
        let mut their_out = vec![0; block.size];
        let their_result = theirs.decode_chunk(&block.bytes, &mut their_out);
        match (result, their_result) {
            (Ok(()), Ok(())) => {
                assert!(out == their_out, "different output");
                tally.accepted += 1;
            }
            (Ok(()), Err(error)) => panic!("only the C decoder refuses this: {error}"),
            (Err(error), theirs) => {
                // The error stays.
                assert_eq!(ours.decode_chunk(&block.bytes, &mut out), Err(error));
                assert_eq!(ours.decode_chunk(&[], &mut []), Err(error));
                if theirs.is_err() {
                    tally.rejected += 1;
                    return;
                }
                let reason = match error {
                    Error::Corrupt(
                        reason @ ("a match starts before the data"
                        | "a lone Huffman code is too long"
                        | "a chunk has no data"
                        | "a chunk has no room for its header"
                        | "a chunk is cut short or has data after it"),
                    ) => reason,
                    error => panic!("only this decoder refuses this: {error}"),
                };
                *tally.stricter.entry(reason).or_default() += 1;
                return;
            }
        }
    }
}
