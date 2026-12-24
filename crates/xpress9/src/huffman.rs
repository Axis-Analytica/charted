//! Huffman codes: the encoded table of code lengths, and decoding symbols.
//!
//! The code is the usual canonical one: ordered by length and then by symbol, each code
//! is the one before plus one. Only the lengths are in the stream. A code's first bit (its
//! top one) comes first.

use crate::Error;
use crate::bits::BitReader;

/// The longest code a stream may use.
pub(crate) const MAX_LENGTH: u32 = 27;

/// Code lengths are written in rows of this many symbols.
const ROW: usize = 16;

/// Symbols of the code the lengths are written with. 0 to 27 are lengths.
mod length_symbol {
    /// Zeros up to the end of the row (a whole row when at its start).
    pub const ZERO_ROW: usize = 28;
    /// Five or more zeros inside a row; the count follows.
    pub const ZERO_RUN: usize = 29;
    /// The last length that wasn't zero.
    pub const PREVIOUS: usize = 30;
    /// The length one row up.
    pub const ABOVE: usize = 31;
    /// The length one row up, plus one.
    pub const ABOVE_PLUS_ONE: usize = 32;
    pub const COUNT: usize = 33;
}

/// A code, ready for decoding. Codes of up to `BITS` bits take one lookup in a table of
/// `SIZE` (2 to the power of `BITS`) entries; longer and so rarer ones a short search.
pub(crate) struct Code<const BITS: u32, const SIZE: usize> {
    /// By the next `BITS` bits: `symbol << 4 | length`, or 0 for the start of a longer
    /// code.
    lookup: Box<[u16; SIZE]>,
    /// All symbols in the order of their codes.
    symbols: Vec<u16>,
    /// The longer lengths in use, shortest first.
    long: Vec<LongCodes>,
}

/// The codes of one length above `BITS`.
struct LongCodes {
    length: u32,
    /// The length's first code.
    first: u32,
    /// The code after the length's last, moved up to `MAX_LENGTH` bits.
    end: u32,
    /// Where the length's symbols start in `symbols`.
    symbols_at: usize,
}

impl<const BITS: u32, const SIZE: usize> Code<BITS, SIZE> {
    pub(crate) fn new() -> Result<Self, Error> {
        const { assert!(BITS <= 12 && SIZE == 1 << BITS) };
        let mut lookup = Vec::new();
        lookup
            .try_reserve_exact(SIZE)
            .map_err(|_| Error::OutOfMemory)?;
        lookup.resize(SIZE, 0);
        let lookup = lookup
            .into_boxed_slice()
            .try_into()
            .map_err(|_| Error::OutOfMemory)?;
        Ok(Code {
            lookup,
            symbols: Vec::new(),
            long: Vec::new(),
        })
    }

    /// Sets the code from each symbol's length, 0 for a symbol that isn't used.
    ///
    /// The code has to be complete: every sequence of bits decodes to something. The one
    /// exception is a code with a single symbol, where the bits' values don't matter.
    pub(crate) fn set(&mut self, lengths: &[u8]) -> Result<(), Error> {
        self.symbols.clear();
        self.long.clear();
        let mut count = [0_u32; MAX_LENGTH as usize + 1];
        for &length in lengths {
            count[usize::from(length)] += 1;
        }
        count[0] = 0;

        let used: u32 = count.iter().sum();
        if used == 1 {
            let symbol = lengths.iter().position(|&l| l != 0).unwrap_or(0);
            let length = lengths[symbol];
            // Microsoft's decoder keeps a length in four bits, and takes a longer one for
            // a different symbol. Their encoder writes 1.
            if length > 15 {
                return Err(Error::Corrupt("a lone Huffman code is too long"));
            }
            self.lookup.fill((symbol << 4) as u16 | u16::from(length));
            return Ok(());
        }

        // Each length's first code, and where its symbols go in code order.
        let mut first = [0_u32; MAX_LENGTH as usize + 1];
        let mut symbols_at = [0_usize; MAX_LENGTH as usize + 1];
        let (mut code, mut at) = (0_u32, 0_usize);
        for length in 1..=MAX_LENGTH as usize {
            code <<= 1;
            first[length] = code;
            symbols_at[length] = at;
            code += count[length];
            at += count[length] as usize;
            if code > 1 << length {
                return Err(Error::Corrupt("a Huffman code has too many symbols"));
            }
            if length as u32 > BITS && count[length] > 0 {
                self.long.push(LongCodes {
                    length: length as u32,
                    first: first[length],
                    end: code << (MAX_LENGTH - length as u32),
                    symbols_at: symbols_at[length],
                });
            }
        }
        if code != 1 << MAX_LENGTH {
            return Err(Error::Corrupt("a Huffman code is incomplete"));
        }

        self.symbols.resize(at, 0);
        self.lookup.fill(0);
        for (symbol, &length) in lengths.iter().enumerate() {
            if length == 0 {
                continue;
            }
            let bits = u32::from(length);
            let length = usize::from(length);
            self.symbols[symbols_at[length]] = symbol as u16;
            symbols_at[length] += 1;
            if bits <= BITS {
                let start = first[length].reverse_bits() >> (32 - bits);
                let entry = (symbol << 4) as u16 | bits as u16;
                for slot in self.lookup[start as usize..].iter_mut().step_by(1 << bits) {
                    *slot = entry;
                }
            }
            first[length] += 1;
        }
        Ok(())
    }

    /// Decodes a symbol. Needs [`MAX_LENGTH`] refilled bits.
    #[inline(always)]
    pub(crate) fn decode(&self, bits: &mut BitReader) -> Result<usize, Error> {
        let entry = self.lookup[bits.peek() as usize & (SIZE - 1)];
        if entry == 0 {
            return self.decode_long(bits);
        }
        bits.skip(u32::from(entry & 15));
        Ok(usize::from(entry >> 4))
    }

    #[cold]
    fn decode_long(&self, bits: &mut BitReader) -> Result<usize, Error> {
        // The next bits as a number with the first bit on top, as codes are ordered.
        let next = (bits.peek() as u32).reverse_bits() >> (32 - MAX_LENGTH);
        let codes = self.long.iter().find(|codes| next < codes.end);
        let symbol = codes.and_then(|codes| {
            let code = next >> (MAX_LENGTH - codes.length);
            let index = codes.symbols_at + code.checked_sub(codes.first)? as usize;
            bits.skip(codes.length);
            self.symbols.get(index)
        });
        symbol
            .map(|&symbol| usize::from(symbol))
            .ok_or(Error::Corrupt("the data has an unknown Huffman code"))
    }
}

/// Reads code lengths and sets codes from them. Kept to reuse its memory.
pub(crate) struct LengthReader {
    code: Code<8, 256>,
}

impl LengthReader {
    pub(crate) fn new() -> Result<Self, Error> {
        Ok(LengthReader { code: Code::new()? })
    }

    /// Reads the code length of every symbol, one for each place in `lengths`.
    pub(crate) fn read(&mut self, bits: &mut BitReader, lengths: &mut [u8]) -> Result<(), Error> {
        bits.refill()?;
        match bits.take(3) {
            0 => {
                flat_lengths(lengths);
                Ok(())
            }
            1 => {
                self.read_length_code(bits)?;
                self.read_lengths(bits, lengths)
            }
            _ => Err(Error::Corrupt("a Huffman table has an unknown form")),
        }
    }

    /// The code the lengths are written with: for each symbol a 0 bit when its length is
    /// the same as the one before (4 at first), or else a 1 bit and the length in three
    /// bits, leaving out the one it can't be.
    fn read_length_code(&mut self, bits: &mut BitReader) -> Result<(), Error> {
        let mut lengths = [0; length_symbol::COUNT];
        let mut previous = 4;
        for length in &mut lengths {
            bits.refill()?;
            if bits.take(1) == 1 {
                let value = bits.take(3) as u8;
                previous = value + u8::from(value >= previous);
            }
            *length = previous;
        }
        self.code.set(&lengths)
    }

    fn read_lengths(&self, bits: &mut BitReader, lengths: &mut [u8]) -> Result<(), Error> {
        let mut previous = 8;
        let mut at = 0;
        while at < lengths.len() {
            bits.refill()?;
            let left_in_row = ROW - at % ROW;
            match self.code.decode(bits)? {
                length_symbol::ZERO_ROW => {
                    let end = lengths.len().min(at + left_in_row);
                    lengths[at..end].fill(0);
                    at = end;
                    continue;
                }
                length_symbol::ZERO_RUN => {
                    let mut run = bits.take(2) as usize;
                    if run == 3 {
                        loop {
                            bits.refill()?;
                            let more = bits.take(3) as usize;
                            run += more;
                            if more < 7 || run > ROW {
                                break;
                            }
                        }
                    }
                    run += 5;
                    // A run that reaches the row's end is written as ZERO_ROW.
                    if run >= left_in_row {
                        return Err(Error::Corrupt("a Huffman table has too long a run"));
                    }
                    lengths[at..at + run].fill(0);
                    at += run;
                    continue;
                }
                length_symbol::PREVIOUS => {}
                symbol @ (length_symbol::ABOVE | length_symbol::ABOVE_PLUS_ONE) => {
                    let above = at.checked_sub(ROW).map_or(0, |above| lengths[above]);
                    let plus = u8::from(symbol == length_symbol::ABOVE_PLUS_ONE);
                    if at < ROW || above + plus == 0 || u32::from(above + plus) > MAX_LENGTH {
                        return Err(Error::Corrupt("a Huffman table copies a bad length"));
                    }
                    previous = above + plus;
                }
                0 => {
                    lengths[at] = 0;
                    at += 1;
                    continue;
                }
                length => previous = length as u8,
            }
            lengths[at] = previous;
            at += 1;
        }
        Ok(())
    }
}

/// Lengths that differ by at most one: the code to use when all symbols are about as
/// likely, or when none is used.
fn flat_lengths(lengths: &mut [u8]) {
    let short = lengths.len().ilog2();
    let shorter = (2 << short) - lengths.len();
    lengths[..shorter].fill(short as u8);
    lengths[shorter..].fill(short as u8 + 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_codes_are_complete() {
        for symbols in 2..=704 {
            let mut lengths = vec![0; symbols];
            flat_lengths(&mut lengths);
            Code::<12, 4096>::new().unwrap().set(&lengths).unwrap();
        }
    }

    #[test]
    fn decodes_short_and_long_codes() {
        // One code of each length from 1 to 26, and two of 27.
        let mut lengths: Vec<u8> = (1..=27).collect();
        lengths.push(27);
        let mut code = Code::<8, 256>::new().unwrap();
        code.set(&lengths).unwrap();
        for symbol in 0..28_u32 {
            // The code is `symbol` ones and then, but for the last, a zero.
            let data = ((1_u64 << symbol.min(27)) - 1).to_le_bytes();
            let mut bits = BitReader::new(&data, 64);
            bits.refill().unwrap();
            assert_eq!(code.decode(&mut bits).unwrap(), symbol as usize);
            assert_eq!(bits.used(), u64::from(symbol + 1).min(27));
        }
    }

    #[test]
    fn refuses_codes_that_are_not_complete() {
        let mut code = Code::<8, 256>::new().unwrap();
        assert!(code.set(&[1, 1]).is_ok());
        assert!(code.set(&[0, 1, 0]).is_ok());
        for bad in [&[][..], &[0, 0], &[1, 2], &[1, 1, 1], &[0, 16], &[1, 1, 27]] {
            assert!(code.set(bad).is_err(), "{bad:?}");
        }
    }
}
