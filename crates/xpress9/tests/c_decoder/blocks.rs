//! Writes blocks by hand, to use what Microsoft's encoder never does: any code lengths,
//! any way to write a Huffman table, any match the format allows, and some it doesn't.

use std::collections::BTreeSet;

use charted_xpress9::{Decoder, Error};

use crate::{Block, Rng, Tally, compare, decode_valid, fix_checksum};

const SYMBOLS: usize = 704;
const LONG_LENGTHS: usize = 256;

#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    used: usize,
}

impl BitWriter {
    fn put(&mut self, value: u64, count: u32) {
        for bit in 0..count {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
            }
            *self.bytes.last_mut().unwrap() |= ((value >> bit & 1) as u8) << (self.used % 8);
            self.used += 1;
        }
    }

    /// Writes a symbol, top bit of its code first.
    fn put_symbol(&mut self, code: &Codes, symbol: usize) {
        let (value, length) = code.codes[symbol];
        assert!(length > 0, "symbol {symbol} has no code");
        for bit in (0..length).rev() {
            self.put(u64::from(value >> bit), 1);
        }
    }
}

struct Codes {
    lengths: Vec<u8>,
    /// Value and length by symbol.
    codes: Vec<(u32, u32)>,
}

impl Codes {
    fn new(lengths: Vec<u8>) -> Codes {
        let mut codes = vec![(0, 0); lengths.len()];
        let mut next = 0;
        for length in 1..=27 {
            next <<= 1;
            for (symbol, _) in lengths.iter().enumerate().filter(|(_, l)| **l == length) {
                codes[symbol] = (next, u32::from(length));
                next += 1;
            }
        }
        Codes { lengths, codes }
    }

    /// A random complete code in which all of `used` have a place, no longer than `longest`.
    /// If there is only one, its code is no longer than `lone`.
    fn random(used: &[bool], longest: u8, lone: u8, rng: &mut Rng) -> Codes {
        let count = used.iter().filter(|u| **u).count();
        if count == 1 && !rng.one_in(3) {
            let length = 1 + rng.below(usize::from(lone)) as u8;
            return Codes::new(used.iter().map(|&u| if u { length } else { 0 }).collect());
        }
        // More places than needed, and then the rest goes to other symbols.
        let extra = match rng.below(3) {
            0 => 0,
            1 => rng.below(4),
            _ => rng.below(used.len()),
        };
        let places = (count + extra).clamp(2, used.len());
        // Split random leaves of a tree until there are enough. Preferring the last one
        // gives long codes, and any one about even ones.
        let deep = 1 + rng.below(20);
        let mut leaves = vec![0_u8];
        while leaves.len() < places {
            let pick = if rng.one_in(deep) {
                rng.below(leaves.len())
            } else {
                leaves.len() - 1
            };
            if leaves[pick] == longest {
                let any = leaves.iter().position(|l| *l < longest).unwrap();
                leaves[any] += 1;
                leaves.push(leaves[any]);
            } else {
                leaves[pick] += 1;
                leaves.push(leaves[pick]);
            }
        }
        for i in (1..leaves.len()).rev() {
            leaves.swap(i, rng.below(i + 1));
        }
        let mut lengths: Vec<u8> = used
            .iter()
            .map(|&u| if u { leaves.pop().unwrap() } else { 0 })
            .collect();
        while let Some(leaf) = leaves.pop() {
            let start = rng.below(lengths.len());
            let free = (0..lengths.len()).map(|i| (start + i) % used.len());
            let free = { free }.find(|&i| lengths[i] == 0).unwrap();
            lengths[free] = leaf;
        }
        Codes::new(lengths)
    }

    fn flat(symbols: usize) -> Codes {
        let short = symbols.ilog2() as u8;
        let shorter = (2 << short) - symbols;
        Codes::new(
            (0..symbols)
                .map(|i| short + u8::from(i >= shorter))
                .collect(),
        )
    }

    /// The length of the only code, if there is just one.
    fn lone(&self) -> Option<u32> {
        let mut lengths = self.lengths.iter().filter(|l| **l > 0);
        let first = lengths.next()?;
        lengths.next().is_none().then_some(u32::from(*first))
    }

    /// Writes the lengths, choosing between the ways to write each at random.
    fn write(&self, bits: &mut BitWriter, notes: &mut Vec<Used>, rng: &mut Rng) {
        bits.put(1, 3);
        // Each item is a symbol, and a value with its size in bits.
        let mut items: Vec<(usize, Vec<(u64, u32)>)> = Vec::new();
        let lengths = &self.lengths;
        let (mut at, mut previous) = (0, 8);
        let plain = rng.one_in(4);
        while at < lengths.len() {
            let left_in_row = 16 - at % 16;
            let length = lengths[at];
            let zeros = lengths[at..].iter().take_while(|l| **l == 0).count();
            let mut ways = vec![(usize::from(length), vec![], 1)];
            if length != 0 {
                if length == previous {
                    ways.push((30, vec![], 1));
                }
                if at >= 16 && lengths[at - 16] == length {
                    ways.push((31, vec![], 1));
                }
                if at >= 16 && lengths[at - 16] + 1 == length {
                    ways.push((32, vec![], 1));
                }
            }
            if zeros >= left_in_row {
                ways.push((28, vec![], left_in_row));
            }
            let run = zeros.min(left_in_row - 1);
            if run >= 5 {
                let run = 5 + rng.below(run - 4);
                let mut left = run as u64 - 5;
                let mut extra = vec![(left.min(3), 2)];
                if left >= 3 {
                    left -= 3;
                    while left >= 7 {
                        extra.push((7, 3));
                        left -= 7;
                    }
                    extra.push((left, 3));
                }
                ways.push((29, extra, run));
            }
            let pick = if plain { 0 } else { rng.below(ways.len()) };
            let (symbol, extra, count) = ways.swap_remove(pick);
            items.push((symbol, extra));
            if length != 0 {
                previous = length;
            }
            at += count;
        }

        let mut used = [false; 33];
        for (symbol, _) in &items {
            used[*symbol] = true;
        }
        let code = Codes::random(&used, 8, 8, rng);
        let mut previous = 4;
        for &length in &code.lengths {
            if length == previous {
                bits.put(0, 1);
            } else {
                bits.put(1, 1);
                bits.put(u64::from(length - u8::from(length > previous)), 3);
                previous = length;
            }
        }
        for (symbol, extra) in items {
            bits.put_symbol(&code, symbol);
            notes.push(Used::LengthSymbol(symbol));
            notes.push(Used::LengthSymbolCode(code.codes[symbol].1));
            for (value, count) in extra {
                bits.put(value, count);
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Format {
    pub window_log2: u32,
    pub recent_offsets: usize,
    pub min_match: usize,
    pub min_recent_match: usize,
}

impl Format {
    pub fn random(rng: &mut Rng) -> Format {
        Format {
            window_log2: 16 + rng.below(7) as u32,
            recent_offsets: 2 * rng.below(3),
            min_match: 3 + rng.below(2),
            min_recent_match: 2 + rng.below(2),
        }
    }
}

/// What of the format was used, for the tests to check that they left nothing out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Used {
    WindowLog2(u32),
    MinMatch(usize),
    MinRecentMatch(usize),
    /// A code with equal lengths, as the format has a short form for: of symbols or not.
    FlatCode {
        symbols: bool,
    },
    /// The length of a code that stood for data, of a symbol or a long length.
    SymbolCode(u32),
    LongLengthCode(u32),
    /// The length of the only code there is.
    LoneCode(u32),
    /// How a code length was written.
    LengthSymbol(usize),
    LengthSymbolCode(u32),
    LongLength(usize),
    OffsetLog2(u32),
    RecentOffset {
        of: usize,
        slot: usize,
        after_match: bool,
    },
}

/// One item of a block's data.
struct Item {
    symbol: usize,
    long_length: Option<usize>,
    /// Bits after the long length, and bits after those.
    extra: [(u64, u32); 2],
}

impl Item {
    fn byte(byte: u8) -> Item {
        Item {
            symbol: usize::from(byte),
            long_length: None,
            extra: [(0, 0); 2],
        }
    }

    /// A match that is `extra_length` longer than the shortest.
    fn new_match(slot: usize, extra_length: usize, offset_bits: (u64, u32)) -> Item {
        let (low, long_length, length_bits) = match extra_length {
            0..15 => (extra_length, None, (0, 0)),
            15..247 => (15, Some(extra_length - 15), (0, 0)),
            _ => {
                let (log2, rest) = split_log2(extra_length - 246);
                (15, Some(232 + log2 as usize), (rest, log2))
            }
        };
        Item {
            symbol: 256 + (slot << 4 | low),
            long_length,
            extra: [length_bits, offset_bits],
        }
    }
}

/// A number as 2 to the power of the first, plus the second.
fn split_log2(number: usize) -> (u32, u64) {
    let log2 = number.ilog2();
    (log2, (number - (1 << log2)) as u64)
}

/// Writes a stream, keeping what it decodes to.
pub struct Writer {
    format: Format,
    signature: u32,
    index: u32,
    pub data: Vec<u8>,
    pub blocks: Vec<Block>,
    pub used: BTreeSet<Used>,
}

impl Writer {
    pub fn new(format: Format, rng: &mut Rng) -> Writer {
        Writer {
            format,
            signature: rng.number() as u32,
            index: 0,
            data: Vec::new(),
            blocks: Vec::new(),
            used: [
                Used::WindowLog2(format.window_log2),
                Used::MinMatch(format.min_match),
                Used::MinRecentMatch(format.min_recent_match),
            ]
            .into(),
        }
    }

    /// Adds a block of bytes and then matches, each a length and an offset.
    fn add_matches(&mut self, bytes: &[u8], matches: &[(usize, usize)], rng: &mut Rng) {
        let start = self.data.len();
        self.data.extend(bytes);
        let mut items: Vec<Item> = bytes.iter().map(|&b| Item::byte(b)).collect();
        for &(length, offset) in matches {
            items.push(self.own_offset(length - self.format.min_match, offset));
            self.copy(length, offset);
        }
        let recent = (false, vec![1; self.format.recent_offsets]);
        self.add_block(&recent, &items, start, 15, rng);
    }

    /// A match with an offset of its own.
    fn own_offset(&mut self, extra_length: usize, offset: usize) -> Item {
        let (log2, rest) = split_log2(offset);
        self.used.insert(Used::OffsetLog2(log2));
        let slot = self.format.recent_offsets + log2 as usize;
        Item::new_match(slot, extra_length, (rest, log2))
    }

    fn copy(&mut self, length: usize, offset: usize) {
        for _ in 0..length {
            let from = self.data.len().wrapping_sub(offset);
            self.data.push(self.data.get(from).copied().unwrap_or(0));
        }
    }

    /// Adds a block of random items, at least one and about `size` bytes. With `valid`
    /// unset it may have a lone code that is too long, and the last item may be a match the
    /// format doesn't allow.
    pub fn add_random_block(&mut self, size: usize, valid: bool, rng: &mut Rng) {
        let format = self.format;
        let window = 1 << format.window_log2;
        let start = self.data.len();
        let mut recent: Vec<usize> = (0..format.recent_offsets)
            .map(|_| rng.skewed(format.window_log2 as usize).max(1))
            .collect();
        let mut after_match = rng.one_in(2);
        let first_recent = (after_match, recent.clone());
        let literals = 1 + rng.below(256);
        let alphabet = 1 + rng.below(256);

        let mut items = Vec::new();
        while self.data.len() < start + size.max(1) {
            let mut bad = !valid && self.data.len() + 20 > start + size && rng.one_in(3);
            if self.data.is_empty() || (rng.below(256) < literals && !bad) {
                let byte = rng.below(alphabet) as u8;
                self.data.push(byte);
                items.push(Item::byte(byte));
                after_match = false;
                continue;
            }
            let farthest = self.data.len().min(window);
            // Right after a match, the first recent offset can't be used.
            let skip = usize::from(after_match);
            let slots: Vec<usize> = (0..format.recent_offsets.saturating_sub(skip))
                .filter(|slot| recent[slot + skip] <= farthest || bad)
                .collect();
            let extra_length = rng.skewed(12);
            let (offset, shortest);
            if !slots.is_empty() && rng.one_in(2) {
                let slot = slots[rng.below(slots.len())];
                offset = recent.remove(slot + skip);
                shortest = format.min_recent_match;
                bad = offset > farthest;
                items.push(Item::new_match(slot, extra_length, (0, 0)));
                self.used.insert(Used::RecentOffset {
                    of: format.recent_offsets,
                    slot,
                    after_match,
                });
            } else {
                offset = if bad {
                    farthest + 1 + rng.below(1000)
                } else {
                    1 + rng.skewed(farthest.ilog2() as usize + 1).min(farthest - 1)
                };
                shortest = format.min_match;
                recent.pop();
                items.push(self.own_offset(extra_length, offset));
            }
            if format.recent_offsets > 0 {
                recent.insert(0, offset);
            }
            after_match = true;
            self.copy(extra_length + shortest, offset);
            if bad {
                break;
            }
        }
        let lone = if valid { 15 } else { 27 };
        self.add_block(&first_recent, &items, start, lone, rng);
    }

    fn add_block(
        &mut self,
        recent: &(bool, Vec<usize>),
        items: &[Item],
        start: usize,
        lone: u8,
        rng: &mut Rng,
    ) {
        let format = self.format;
        let mut used = [false; SYMBOLS];
        let mut used_long = [false; LONG_LENGTHS];
        for item in items {
            used[item.symbol] = true;
            if let Some(long) = item.long_length {
                used_long[long] = true;
            }
        }
        // The tables have to fit in 8191 bits, which not all choices do.
        let (mut bits, code, long_code, notes) = loop {
            let mut bits = BitWriter::default();
            let mut notes = Vec::new();
            if format.recent_offsets > 0 {
                bits.put(u64::from(recent.0), 1);
                for &offset in &recent.1 {
                    let (log2, rest) = split_log2(offset);
                    bits.put(u64::from(log2), 5);
                    bits.put(rest, log2);
                }
            }
            let mut write_code = |used: &[bool]| {
                let codes = if rng.one_in(5) {
                    let symbols = used.len() == SYMBOLS;
                    notes.push(Used::FlatCode { symbols });
                    bits.put(0, 3);
                    Codes::flat(used.len())
                } else {
                    let codes = Codes::random(used, 10 + rng.below(18) as u8, lone, rng);
                    codes.write(&mut bits, &mut notes, rng);
                    codes
                };
                if let Some(length) = codes.lone() {
                    notes.push(Used::LoneCode(length));
                }
                codes
            };
            let (code, long_code) = (write_code(&used), write_code(&used_long));
            if bits.used < 1 << 13 {
                break (bits, code, long_code, notes);
            }
        };
        self.used.extend(notes);
        let table_bits = bits.used as u32;
        for item in items {
            bits.put_symbol(&code, item.symbol);
            self.used
                .insert(Used::SymbolCode(code.codes[item.symbol].1));
            if let Some(long) = item.long_length {
                bits.put_symbol(&long_code, long);
                self.used.insert(Used::LongLength(long));
                self.used
                    .insert(Used::LongLengthCode(long_code.codes[long].1));
            }
            for (value, count) in item.extra {
                bits.put(value, count);
            }
        }

        let parameters = table_bits
            | (format.window_log2 - 16) << 13
            | (format.recent_offsets as u32 / 2) << 16
            | (format.min_match as u32 - 3) << 18
            | (format.min_recent_match as u32 - 2) << 19;
        let size = self.data.len() - start;
        let block = finish_block(bits, parameters, size, self.signature, self.index);
        self.blocks.push(block);
        self.index += 1;
    }
}

/// Puts the header before a block's bits.
fn finish_block(
    bits: BitWriter,
    parameters: u32,
    size: usize,
    signature: u32,
    index: u32,
) -> Block {
    let bits_used = bits.used as u32 + 256;
    let words = [
        0x4e86_d72a,
        size as u32,
        bits_used,
        parameters,
        0,
        signature,
        index,
        0,
    ];
    let mut bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    bytes.extend(bits.bytes);
    fix_checksum(&mut bytes);
    Block { bytes, size }
}

/// A stream of a few small random blocks.
pub fn random_stream(valid: bool, rng: &mut Rng) -> Writer {
    let mut writer = Writer::new(Format::random(rng), rng);
    for _ in 0..1 + rng.below(3) {
        let size = 1 + rng.skewed(14);
        writer.add_random_block(size, valid, rng);
    }
    writer
}

#[test]
fn every_form_the_format_has() {
    let mut rng = Rng(10);
    let mut used = BTreeSet::new();
    for _ in 0..2500 {
        let writer = random_stream(true, &mut rng);
        assert!(decode_valid(&writer.blocks) == writer.data);
        used.extend(writer.used);
    }

    let mut all: Vec<Used> = Vec::new();
    all.extend((16..=22).map(Used::WindowLog2));
    all.extend([3, 4].map(Used::MinMatch));
    all.extend([2, 3].map(Used::MinRecentMatch));
    all.extend([false, true].map(|symbols| Used::FlatCode { symbols }));
    all.extend((1..=27).map(Used::SymbolCode));
    all.extend((1..=27).map(Used::LongLengthCode));
    all.extend((1..=15).map(Used::LoneCode));
    all.extend((0..=32).map(Used::LengthSymbol));
    all.extend((1..=8).map(Used::LengthSymbolCode));
    // The longest ones have a test of their own.
    all.extend((0..=232 + 11).map(Used::LongLength));
    all.extend((0..=13).map(Used::OffsetLog2));
    for of in [2, 4] {
        for after_match in [false, true] {
            all.extend(
                (0..of - usize::from(after_match)).map(|slot| Used::RecentOffset {
                    of,
                    slot,
                    after_match,
                }),
            );
        }
    }
    let missed: Vec<_> = all.iter().filter(|form| !used.contains(form)).collect();
    assert!(missed.is_empty(), "not tested: {missed:?}");
}

#[test]
fn matches_as_far_as_each_window_allows() {
    let mut rng = Rng(11);
    for window_log2 in 16..=22 {
        let window = 1 << window_log2;
        let format = Format {
            window_log2,
            ..Format::random(&mut rng)
        };
        let mut writer = Writer::new(format, &mut rng);
        // Fill two windows with data that doesn't repeat at a distance that would hide an
        // error of one.
        let bytes = rng.bytes(5000);
        writer.add_matches(&bytes, &[(window / 2, 4999), (window / 2, 4001)], &mut rng);
        let far = [(100, window), (3000, window - 1), (window, window), (70, 1)];
        writer.add_matches(&[1, 2, 3], &far, &mut rng);
        writer.add_random_block(10_000, true, &mut rng);
        assert!(decode_valid(&writer.blocks) == writer.data);
        assert!(writer.used.contains(&Used::OffsetLog2(window_log2)));

        // One more is refused, even if the C decoder may still have the data.
        writer.add_matches(&[1], &[(10, window + 1)], &mut rng);
        let mut tally = Tally::default();
        compare(&writer.blocks, &mut tally);
        assert_eq!(tally.accepted, 3);
        assert_eq!(tally.stricter.values().sum::<u64>() + tally.rejected, 1);
    }
}

#[test]
fn the_longest_matches() {
    let mut rng = Rng(12);
    let format = Format {
        window_log2: 22,
        ..Format::random(&mut rng)
    };
    let mut writer = Writer::new(format, &mut rng);
    let mut bytes = rng.bytes(3000);
    // Each power of two that long lengths have, up to 2 to the power of 23.
    for log2 in 11..=23 {
        let offset = 1 + rng.below(bytes.len());
        let length = (1 << log2) + 246 + format.min_match + rng.below(1 << 11);
        writer.add_matches(&bytes, &[(length, offset)], &mut rng);
        assert!(writer.used.contains(&Used::LongLength(232 + log2)));
        bytes = rng.bytes(50);
    }
    assert!(decode_valid(&writer.blocks) == writer.data);
}

/// Microsoft's own decoder never returns from a match that starts before the data; the
/// copy the tests use has a fix. It has to be an error here, and at once.
#[test]
fn a_match_before_the_start_of_the_data_ends() {
    let mut rng = Rng(14);
    let mut tally = Tally::default();
    let mut found = 0;
    while found < 300 {
        let writer = random_stream(false, &mut rng);
        let mut decoder = Decoder::new().unwrap();
        let results = writer
            .blocks
            .iter()
            .map(|block| decoder.decode_chunk(&block.bytes, &mut vec![0; block.size]));
        let before = Err(Error::Corrupt("a match starts before the data"));
        found += usize::from(results.last() == Some(before));
        compare(&writer.blocks, &mut tally);
    }
    assert!(tally.rejected >= 300, "{tally:?}");
}
