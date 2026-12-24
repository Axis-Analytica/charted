//! A decoder for XPress9, the compression Power BI uses for the data inside a `.pbix`.
//!
//! charted opens files from strangers, so this is safe Rust: a port of Microsoft's
//! decoder, which they publish under the MIT licence in
//! <https://github.com/microsoft/Extensible-Storage-Engine> (`dev/ese/src/_xpress9`).
//! Their notice is in `LICENSE-MICROSOFT`, next to this crate's manifest.
//!
//! ```no_run
//! # fn main() -> Result<(), charted_xpress9::Error> {
//! # let chunks: Vec<(usize, Vec<u8>)> = Vec::new();
//! let mut decoder = charted_xpress9::Decoder::new()?;
//! for (size, compressed) in chunks {
//!     let mut out = vec![0; size];
//!     decoder.decode_chunk(&compressed, &mut out)?;
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # The format
//!
//! XPress9 is LZ77 with Huffman codes, like Deflate, with a larger window and a short list
//! of recent offsets. A stream is a series of blocks; a block may copy from the blocks
//! before it. Where a file says "chunk" it means one block and nothing after it.
//!
//! **Header.** Eight little-endian `u32`s:
//!
//! | # | Holds |
//! |---|---|
//! | 0 | `0x4e86d72a` |
//! | 1 | the block's size when decoded, in bytes |
//! | 2 | the block's size, in bits, this header included |
//! | 3 | the parameters, below |
//! | 4 | 0 |
//! | 5 | the stream's signature: any number, the same in all its blocks |
//! | 6 | the block's index in the stream, from 0 |
//! | 7 | CRC-32C of the 28 bytes before |
//!
//! Parameters, from the lowest bit; all but the first are the same in all of a stream's
//! blocks:
//!
//! | Bits | Holds |
//! |---|---|
//! | 13 | the size in bits of the tables after the header |
//! | 3 | the window size's base-2 logarithm, minus 16 |
//! | 2 | how many recent offsets are kept, halved: 0, 1 or 2 for 0, 2 or 4 |
//! | 1 | the shortest match with its own offset, minus 3 |
//! | 1 | the shortest match with a recent offset, minus 2 |
//! | 12 | 0 |
//!
//! **Tables.** From here on it is a stream of bits, the lowest bit of each byte first.
//! Numbers have their lowest bit first; Huffman codes have their top bit first. When
//! recent offsets are kept, the tables start with them: one bit for whether the item
//! before this block was a match, and then for each offset five bits of logarithm `n` and
//! `n` bits to add to 2ⁿ. Then the lengths of two Huffman codes, for 704 *symbols* and for
//! 256 *long lengths*, in the form that the `huffman` module reads.
//!
//! **Data.** Symbols, until the block has its decoded size:
//!
//! - 0 to 255 is a byte.
//! - Any other is a match: a copy of earlier output, which may run into itself. Take away
//!   256; the low four bits are the length and the rest is the *slot*.
//!   - A length of 15 means a long length follows. `n` below 232 stands for `n + 15`. From
//!     232 it is a logarithm: `n - 232` bits follow, to add to
//!     2ⁿ⁻²³² + 231 + 15.
//!   - The first slots, as many as there are recent offsets, pick one of those. Right after
//!     a match they count from the second one, as repeating the first would only have made
//!     that match longer. The shortest such match's length is added to the length.
//!   - For the other slots, `n` counting from 0, the offset is 2ⁿ plus the number in
//!     the `n` bits that follow. The shortest match's length is added to the length.
//!   - Either way the offset moves to the front of the recent ones.
//!
//! The rest of the last byte is unused.
//!
//! # Input that isn't what it should be
//!
//! Any input gives an answer or an [`Error`]: no panic, and no more work than the input
//! and output sizes call for. What the decoder keeps is limited too, to twice the largest
//! window (8 MiB) and some 20 KB of tables, and it grows with the data actually decoded, not
//! with sizes the input claims. The caller sizes the output, so it should limit the size a file
//! declares before allocating it.
//!
//! It takes nothing that Microsoft's decoder refuses, and is stricter on:
//!
//! - a chunk that is shorter or longer than its header says;
//! - a block of no bytes, or part of a header with no output wanted;
//! - a window of more than 2²² bytes, the largest XPress9 writes;
//! - an offset larger than the window;
//! - a Huffman code with one symbol of more than 15 bits.

#![forbid(unsafe_code)]

mod bits;
mod huffman;

use bits::BitReader;
use huffman::{Code, LengthReader};

const HEADER_BYTES: usize = 32;
const MAGIC: u32 = 0x4e86_d72a;
/// The part of a header's parameters that is the block's own.
const TABLE_BITS_MASK: u32 = 0x1fff;
/// Microsoft's limit, in their encoder and decoder both.
const MAX_WINDOW_LOG2: u32 = 22;

/// 256 bytes, and matches with 28 slots (4 recent and 24 new offsets) by 16 lengths.
const SYMBOLS: usize = 256 + 28 * 16;
const LONG_LENGTHS: usize = 256;
/// The long lengths from here on are logarithms.
const LONG_LENGTH_POWERS: usize = 232;

/// Why a chunk could not be decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// There is no memory for the decoder's state.
    OutOfMemory,
    /// The chunk is larger than the format's 32-bit sizes allow.
    TooLarge,
    /// The chunk is damaged, or isn't XPress9. The text says what is wrong.
    Corrupt(&'static str),
    /// The chunk's own header has another size than the caller expects.
    SizeMismatch {
        /// The size of the output that was asked for.
        expected: usize,
        /// The size in the chunk's header.
        actual: usize,
    },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::OutOfMemory => f.write_str("not enough memory to decompress the data"),
            Error::TooLarge => f.write_str("a compressed chunk is larger than 4 GiB"),
            Error::Corrupt(what) => write!(f, "the compressed data is damaged: {what}"),
            Error::SizeMismatch { expected, actual } => write!(
                f,
                "the compressed data is damaged: a chunk of {actual} bytes should have {expected}"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// Decodes the chunks of one stream, in order.
pub struct Decoder {
    /// Set by the first chunk.
    stream: Option<Stream>,
    /// The index the next chunk should have.
    next_block: u32,
    history: Vec<u8>,
    lengths: LengthReader,
    symbols: Code<12, 4096>,
    long_lengths: Code<10, 1024>,
    /// What went wrong, if anything did. There is no going on after that.
    failed: Option<Error>,
}

impl std::fmt::Debug for Decoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Decoder")
            .field("stream", &self.stream)
            .field("next_block", &self.next_block)
            .field("failed", &self.failed)
            .finish_non_exhaustive()
    }
}

/// What all blocks of a stream have in common.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stream {
    signature: u32,
    window_log2: u32,
    recent_offsets: usize,
    min_match: usize,
    min_recent_match: usize,
}

struct Header {
    stream: Stream,
    decoded_bytes: u32,
    table_bits: u32,
    /// Without the header.
    bits: u32,
}

/// The offsets of the last matches, latest first, and whether the last item was a match.
struct Recent {
    offsets: [usize; 4],
    after_match: bool,
}

impl Decoder {
    /// Starts a stream.
    ///
    /// # Errors
    /// [`Error::OutOfMemory`] when there is no memory for the tables.
    pub fn new() -> Result<Decoder, Error> {
        Ok(Decoder {
            stream: None,
            next_block: 0,
            history: Vec::new(),
            lengths: LengthReader::new()?,
            symbols: Code::new()?,
            long_lengths: Code::new()?,
            failed: None,
        })
    }

    /// Decodes the stream's next chunk into `out`, which has to be exactly the chunk's
    /// uncompressed size.
    ///
    /// # Errors
    /// When the chunk is damaged, isn't the next of this stream, or has another size than
    /// `out`. What `out` then holds means nothing, and every later call returns the same
    /// error.
    pub fn decode_chunk(&mut self, compressed: &[u8], out: &mut [u8]) -> Result<(), Error> {
        if let Some(error) = self.failed {
            return Err(error);
        }
        let result = self.decode_block(compressed, out);
        if let Err(error) = result {
            self.failed = Some(error);
            self.history = Vec::new();
        }
        result
    }

    fn decode_block(&mut self, compressed: &[u8], out: &mut [u8]) -> Result<(), Error> {
        if u32::try_from(compressed.len()).is_err() || u32::try_from(out.len()).is_err() {
            return Err(Error::TooLarge);
        }
        if compressed.is_empty() && out.is_empty() {
            return Ok(());
        }
        let (header, body) = Header::read(compressed, self.next_block)?;
        if *self.stream.get_or_insert(header.stream) != header.stream {
            return Err(Error::Corrupt("a chunk is from a different stream"));
        }
        if header.decoded_bytes as usize != out.len() {
            return Err(Error::SizeMismatch {
                expected: out.len(),
                actual: header.decoded_bytes as usize,
            });
        }
        if out.is_empty() {
            return Err(Error::Corrupt("a chunk has no data"));
        }

        let mut bits = BitReader::new(body, u64::from(header.bits));
        let recent = self.read_tables(&mut bits, &header.stream)?;
        if bits.used() != u64::from(header.table_bits) {
            return Err(Error::Corrupt("the Huffman tables have the wrong size"));
        }
        self.decode_data(&mut bits, &header.stream, recent, out)?;
        if bits.used() != u64::from(header.bits) {
            return Err(Error::Corrupt("a chunk's data ends in the wrong place"));
        }

        self.next_block = self.next_block.wrapping_add(1);
        self.remember(out, 1 << header.stream.window_log2)
    }

    fn read_tables(&mut self, bits: &mut BitReader, stream: &Stream) -> Result<Recent, Error> {
        let mut recent = Recent {
            offsets: [0; 4],
            after_match: false,
        };
        if stream.recent_offsets > 0 {
            bits.refill()?;
            recent.after_match = bits.take(1) == 1;
            for offset in &mut recent.offsets[..stream.recent_offsets] {
                bits.refill()?;
                let log2 = bits.take(5);
                if log2 >= stream.window_log2 {
                    return Err(Error::Corrupt("a recent offset is outside the window"));
                }
                *offset = (1 << log2) + bits.take(log2) as usize;
            }
        }
        let mut lengths = [0; SYMBOLS];
        self.lengths.read(bits, &mut lengths)?;
        self.symbols.set(&lengths)?;
        let mut lengths = [0; LONG_LENGTHS];
        self.lengths.read(bits, &mut lengths)?;
        self.long_lengths.set(&lengths)?;
        Ok(recent)
    }

    fn decode_data(
        &self,
        bits: &mut BitReader,
        stream: &Stream,
        mut recent: Recent,
        out: &mut [u8],
    ) -> Result<(), Error> {
        let window = 1 << stream.window_log2;
        let mut at = 0;
        while at < out.len() {
            // Enough for a symbol of 27 bits and an offset's 27, or for a symbol and a long
            // length.
            bits.refill()?;
            let symbol = self.symbols.decode(bits)?;
            let Some(symbol) = symbol.checked_sub(256) else {
                out[at] = symbol as u8;
                at += 1;
                recent.after_match = false;
                continue;
            };

            let slot = symbol >> 4;
            let mut length = symbol & 15;
            if length == 15 {
                let long = self.long_lengths.decode(bits)?;
                bits.refill()?;
                length += match long.checked_sub(LONG_LENGTH_POWERS) {
                    None => long,
                    Some(log2) => {
                        let extra = bits.take(log2 as u32) as usize;
                        (1 << log2) + extra + LONG_LENGTH_POWERS - 1
                    }
                };
            }

            let offset;
            if let Some(log2) = slot.checked_sub(stream.recent_offsets) {
                length += stream.min_match;
                offset = (1 << log2) + bits.take(log2 as u32) as usize;
                recent.offsets.copy_within(..3, 1);
            } else {
                length += stream.min_recent_match;
                let which = slot + usize::from(recent.after_match);
                if which >= stream.recent_offsets {
                    return Err(Error::Corrupt("a match has an unknown recent offset"));
                }
                offset = recent.offsets[which];
                recent.offsets.copy_within(..which, 1);
            }
            recent.offsets[0] = offset;
            recent.after_match = true;

            if offset > window || offset > at + self.history.len() {
                return Err(Error::Corrupt("a match starts before the data"));
            }
            if length > out.len() - at {
                return Err(Error::Corrupt("a match ends after the data"));
            }
            copy_match(&self.history, out, at, offset, length);
            at += length;
        }
        Ok(())
    }

    /// Keeps what later chunks may copy from: at least the last `window` bytes, and at most
    /// twice that, so that old bytes only have to be moved out once per window.
    fn remember(&mut self, out: &[u8], window: usize) -> Result<(), Error> {
        let new = &out[out.len().saturating_sub(window)..];
        if new.len() < out.len() {
            self.history.clear();
        } else if self.history.len() + new.len() > 2 * window {
            let old = self.history.len() - (window - new.len());
            self.history.drain(..old);
        }
        self.history
            .try_reserve(new.len())
            .map_err(|_| Error::OutOfMemory)?;
        self.history.extend_from_slice(new);
        Ok(())
    }
}

impl Header {
    /// Reads and checks a chunk's header. Returns it with the rest of the chunk.
    fn read(chunk: &[u8], index: u32) -> Result<(Header, &[u8]), Error> {
        let (header, body) = chunk
            .split_first_chunk::<HEADER_BYTES>()
            .ok_or(Error::Corrupt("a chunk has no room for its header"))?;
        let word = |i: usize| u32::from_le_bytes([0, 1, 2, 3].map(|byte| header[i * 4 + byte]));

        if word(0) != MAGIC {
            return Err(Error::Corrupt("a chunk isn't XPress9"));
        }
        if word(7) != crc32c(&header[..28]) {
            return Err(Error::Corrupt("a chunk's header has a wrong checksum"));
        }
        if word(4) != 0 {
            return Err(Error::Corrupt("a chunk's header has an unknown field"));
        }
        if word(6) != index {
            return Err(Error::Corrupt("a chunk is missing or out of order"));
        }

        let parameters = word(3);
        if parameters >> 20 != 0 || (parameters >> 16) & 3 == 3 {
            return Err(Error::Corrupt("a chunk's header has unknown parameters"));
        }
        let stream = Stream {
            signature: word(5),
            window_log2: 16 + ((parameters >> 13) & 7),
            recent_offsets: 2 * ((parameters >> 16) & 3) as usize,
            min_match: 3 + ((parameters >> 18) & 1) as usize,
            min_recent_match: 2 + ((parameters >> 19) & 1) as usize,
        };
        if stream.window_log2 > MAX_WINDOW_LOG2 {
            return Err(Error::Corrupt("the window is larger than XPress9 has"));
        }

        let table_bits = parameters & TABLE_BITS_MASK;
        let all_bits = word(2);
        let bits = all_bits
            .checked_sub(8 * HEADER_BYTES as u32)
            .filter(|&bits| bits > table_bits)
            .ok_or(Error::Corrupt("a chunk's header has impossible sizes"))?;
        if all_bits.div_ceil(8) as usize != chunk.len() {
            return Err(Error::Corrupt("a chunk is cut short or has data after it"));
        }
        let header = Header {
            stream,
            decoded_bytes: word(1),
            table_bits,
            bits,
        };
        Ok((header, body))
    }
}

/// Copies `length` bytes from `offset` back to `at`, where `history` goes before `out`.
/// The caller checks that all of it exists.
#[inline(always)]
fn copy_match(history: &[u8], out: &mut [u8], at: usize, offset: usize, length: usize) {
    /// Most matches are short, and copying a fixed size is one load and one store.
    const SHORT: usize = 16;
    if offset >= SHORT && length <= SHORT && offset <= at && out.len() - at >= SHORT {
        // Any bytes past the match are written again by what follows.
        out.copy_within(at - offset..at - offset + SHORT, at);
    } else {
        copy_any_match(history, out, at, offset, length);
    }
}

fn copy_any_match(history: &[u8], out: &mut [u8], mut at: usize, offset: usize, mut length: usize) {
    if let Some(before) = offset.checked_sub(at)
        && before > 0
    {
        let from = &history[history.len() - before..];
        let count = length.min(before);
        out[at..at + count].copy_from_slice(&from[..count]);
        at += count;
        length -= count;
        if length == 0 {
            return;
        }
    }
    // A match longer than its offset repeats: what is copied doubles in each round.
    let from = at - offset;
    let end = at + length;
    while at < end {
        let count = (end - at).min(at - from);
        out.copy_within(from..from + count, at);
        at += count;
    }
}

/// CRC-32C. A bit at a time: it is only for the 28 bytes of a header.
fn crc32c(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |crc, _| {
            (crc >> 1) ^ (0x82f6_3b78 & (crc & 1).wrapping_neg())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_is_crc_32c() {
        assert_eq!(crc32c(b"123456789"), 0xe306_9283);
    }

    #[test]
    fn decoder_can_move_between_threads() {
        fn is_send<T: Send>() {}
        is_send::<Decoder>();
    }

    #[test]
    fn matches_copy_from_history_and_from_themselves() {
        let all: Vec<u8> = (0..100).collect();
        for split in [0, 1, 20, 40] {
            for offset in 1..=40 {
                for length in 1..=60 {
                    let mut expected = all.clone();
                    for i in 40..40 + length {
                        expected[i] = expected[i - offset];
                    }
                    let (history, out) = all.split_at(split);
                    let mut out = out.to_vec();
                    copy_match(history, &mut out, 40 - split, offset, length);
                    let end = 40 - split + length;
                    assert_eq!(out[..end], expected[split..40 + length]);
                }
            }
        }
    }

    #[test]
    fn history_keeps_a_window_and_no_more_than_two() {
        let mut decoder = Decoder::new().unwrap();
        let mut all = Vec::new();
        for size in [
            10, 63, 64, 65, 200, 1, 2, 3, 50, 64, 64, 64, 7, 0, 30, 30, 30,
        ] {
            let new: Vec<u8> = (0..size).map(|i| (all.len() + i) as u8).collect();
            all.extend(&new);
            decoder.remember(&new, 64).unwrap();
            assert!(decoder.history.len() >= all.len().min(64));
            assert!(decoder.history.len() <= 128);
            assert!(all.ends_with(&decoder.history));
        }
    }
}
