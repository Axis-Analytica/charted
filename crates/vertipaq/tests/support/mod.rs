//! Writes the files the crate reads, for tests: every encoding in [MS-XLDM] that a
//! column's data may use. It shares no code with the crate.
#![allow(dead_code)]

/// Ids as the format has them: `None` is a null, and the first value is 3.
pub type Ids = [Option<u32>];

pub const NULL: u32 = 2;
/// The bit widths that exist.
pub const WIDTHS: [u32; 14] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 16, 21, 32];

/// A column's two files for one partition.
#[derive(Clone, Default)]
pub struct Partition {
    pub idf: Vec<u8>,
    pub meta: Vec<u8>,
    pub rows: u64,
}

pub struct SegmentStyle {
    /// Runs at least this long are written as runs. The engine uses 64.
    pub run: usize,
    /// At least this many bits per packed id.
    pub width: u32,
    /// What the unused part of the run list holds. The engine doesn't always clear it.
    pub stale: u32,
}

impl Default for SegmentStyle {
    fn default() -> Self {
        Self {
            run: 64,
            width: 1,
            stale: 0,
        }
    }
}

/// One partition with the given segments.
pub fn partition(segments: &[&Ids], style: &SegmentStyle) -> Partition {
    let mut p = Partition::default();
    p.meta.extend(b"<1:CP\0");
    put64(&mut p.meta, segments.len() as u64);
    for ids in segments {
        p.rows += ids.len() as u64;
        segment(ids, style, &mut p);
    }
    p.meta.extend(b"CP:1>\0");
    p
}

/// A row number column: each segment stores only its row count.
pub fn row_numbers(segments: &[u32]) -> Partition {
    let mut p = Partition::default();
    p.meta.extend(b"<1:CP\0");
    put64(&mut p.meta, segments.len() as u64);
    let mut first = 3;
    for rows in segments {
        let min = if *rows == 0 { 2 } else { first };
        let stats = Stats {
            rows: (*rows).into(),
            class: 703_067,
            words: 2,
            min,
            max: (min + rows).saturating_sub(1).max(min),
            nulls: false,
            packed: (*rows).into(),
        };
        stats.write(&mut p.meta);
        write_runs(&[(u32::MAX, *rows)], 0, &mut p.idf);
        put64(&mut p.idf, 0);
        first += rows;
        p.rows += u64::from(*rows);
    }
    p.meta.extend(b"CP:1>\0");
    p
}

fn segment(ids: &Ids, style: &SegmentStyle, p: &mut Partition) {
    let nulls = ids.contains(&None);
    let min = ids.iter().flatten().min().copied().unwrap_or(NULL);
    let max = ids.iter().flatten().max().copied().unwrap_or(NULL);
    let base = if nulls { NULL } else { min };
    let need = 32 - (max - base).leading_zeros();
    let width = *WIDTHS
        .iter()
        .find(|w| **w >= need.max(style.width))
        .unwrap();

    let (mut runs, mut packed) = (Vec::<(u32, u32)>::new(), Vec::new());
    let mut at = 0;
    while at < ids.len() {
        let same = ids[at..].iter().take_while(|id| **id == ids[at]).count();
        let id = ids[at].unwrap_or(NULL);
        if same >= style.run {
            runs.push((id, same as u32));
        } else {
            let open = runs.last().is_some_and(|r| r.0 > i32::MAX as u32);
            if !open {
                runs.push((!(packed.len() as u32), 0));
            }
            runs.last_mut().unwrap().1 += same as u32;
            packed.extend(std::iter::repeat_n(id - base, same));
        }
        at += same;
    }

    let stats = Stats {
        rows: ids.len() as u64,
        class: 703_030 + width,
        words: 2 * runs.len() as u64,
        min,
        max,
        nulls,
        packed: packed.len() as u64,
    };
    stats.write(&mut p.meta);
    write_runs(&runs, style.stale, &mut p.idf);
    let words: Vec<u64> = packed
        .chunks((64 / width) as usize)
        .map(|ids| {
            ids.iter()
                .rev()
                .fold(0, |word, id| (word << (width % 64)) | u64::from(*id))
        })
        .collect();
    put64(&mut p.idf, words.len() as u64);
    words.iter().for_each(|w| put64(&mut p.idf, *w));
}

fn write_runs(runs: &[(u32, u32)], stale: u32, out: &mut Vec<u8>) {
    let units = runs.len().next_multiple_of(16);
    put64(out, units as u64);
    for (id, count) in runs {
        put32(out, *id);
        put32(out, *count);
    }
    for _ in runs.len()..units {
        put32(out, stale);
        put32(out, stale);
    }
}

pub struct Stats {
    pub rows: u64,
    pub class: u32,
    pub words: u64,
    pub min: u32,
    pub max: u32,
    pub nulls: bool,
    pub packed: u64,
}

impl Stats {
    pub fn write(&self, out: &mut Vec<u8>) {
        out.extend(b"<1:CS\0");
        put64(out, self.rows);
        put64(out, 0);
        put32(out, 703_066);
        put32(out, self.class);
        put64(out, 0);
        put64(out, self.words.next_multiple_of(32));
        put64(out, self.words);
        out.push(0);
        put32(out, self.min);
        out.extend(b"<1:SS\0");
        put64(out, 0);
        put32(out, self.min);
        put32(out, self.max);
        put32(out, NULL);
        put64(out, u64::MAX);
        put64(out, self.rows);
        out.push(self.nulls.into());
        put64(out, 0);
        put64(out, 0);
        out.extend(b"SS:1>\0");
        out.push(1);
        out.extend(b"<1:CS\0");
        put64(out, self.packed);
        put64(out, 0);
        out.push(0);
        out.extend(b"CS:1>\0CS:1>\0");
    }
}

pub fn long_dictionary(values: &[i64], size: u32) -> Vec<u8> {
    let mut out = dictionary_head(0);
    put64(&mut out, values.len() as u64);
    put32(&mut out, size);
    for v in values {
        out.extend(&v.to_le_bytes()[..size as usize]);
    }
    out
}

pub fn real_dictionary(values: &[f64]) -> Vec<u8> {
    let mut out = dictionary_head(1);
    put64(&mut out, values.len() as u64);
    put32(&mut out, 8);
    values.iter().for_each(|v| out.extend(v.to_le_bytes()));
    out
}

fn dictionary_head(kind: i32) -> Vec<u8> {
    let mut out = kind.to_le_bytes().to_vec();
    for field in [-1i32, 16, 64, 3, -1, -1] {
        out.extend(field.to_le_bytes());
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coding {
    Plain,
    /// Huffman over whole UTF-16, both bytes.
    Many,
    /// Huffman over low bytes; the high byte is the same throughout.
    One,
}

/// A text dictionary, one page per item. Strings are UTF-16, so that they can be broken.
pub fn text_dictionary(pages: &[(Coding, Vec<Vec<u16>>)], hash: bool) -> Vec<u8> {
    let mut out = dictionary_head(2);
    if !hash {
        out.truncate(4);
    }
    let count: usize = pages.iter().map(|p| p.1.len()).sum();
    let longest = pages.iter().flat_map(|p| &p.1).map(Vec::len).max();
    put64(&mut out, count as u64);
    out.push(pages.iter().any(|p| p.0 != Coding::Plain).into());
    put64(&mut out, longest.unwrap_or(0) as u64);
    put64(&mut out, pages.len() as u64);
    let mut handles = Vec::new();
    let mut start = 0;
    for (number, (coding, strings)) in pages.iter().enumerate() {
        put64(&mut out, u64::from(*coding != Coding::Plain));
        out.push(strings.iter().any(Vec::is_empty).into());
        put64(&mut out, start);
        put64(&mut out, strings.len() as u64);
        out.push((*coding != Coding::Plain).into());
        put32(&mut out, 0xAABB_CCDD);
        let starts = match coding {
            Coding::Plain => plain_page(strings, &mut out),
            _ => huffman_page(strings, *coding, &mut out),
        };
        put32(&mut out, 0xABCD_ABCD);
        handles.extend(starts.iter().map(|s| (*s, number as u32)));
        start += strings.len() as u64;
    }
    put64(&mut out, count as u64);
    put32(&mut out, 8);
    for (at, page) in handles {
        put32(&mut out, at);
        put32(&mut out, page);
    }
    out
}

fn plain_page(strings: &[Vec<u16>], out: &mut Vec<u8>) -> Vec<u32> {
    let used: usize = strings.iter().map(|s| s.len() + 1).sum();
    let free = 7;
    put64(out, free);
    put64(out, used as u64);
    put64(out, 2 * (used as u64 + free));
    let mut starts = Vec::new();
    let mut at = 0;
    for s in strings {
        starts.push(at);
        s.iter()
            .chain(&[0])
            .for_each(|u| out.extend(u.to_le_bytes()));
        at += s.len() as u32 + 1;
    }
    out.extend([0; 14]);
    starts
}

fn huffman_page(strings: &[Vec<u16>], coding: Coding, out: &mut Vec<u8>) -> Vec<u32> {
    let coded: Vec<Vec<u8>> = strings
        .iter()
        .map(|s| {
            s.iter()
                .flat_map(|u| {
                    let bytes = u.to_le_bytes();
                    bytes[..if coding == Coding::One { 1 } else { 2 }].to_vec()
                })
                .collect()
        })
        .collect();
    let lengths = code_lengths(&coded);
    let codes = canonical(&lengths);
    let (mut bits, mut starts) = (Vec::new(), Vec::new());
    for s in &coded {
        starts.push(bits.len() as u32);
        for symbol in s {
            let (code, len) = (codes[*symbol as usize], lengths[*symbol as usize]);
            bits.extend((0..len).rev().map(|b| code >> b & 1 == 1));
        }
    }
    let stream = pack_bits(&bits);
    put32(out, bits.len() as u32);
    put32(
        out,
        if coding == Coding::One {
            703_121
        } else {
            703_122
        },
    );
    put64(out, stream.len() as u64);
    if coding == Coding::One {
        out.push(strings.iter().flatten().next().unwrap_or(&0).to_le_bytes()[1]);
    }
    put32(out, u32::from(*lengths.iter().max().unwrap()).min(12));
    out.extend(lengths.as_chunks::<2>().0.iter().map(|p| p[0] | p[1] << 4));
    put64(out, stream.len() as u64);
    out.extend(stream);
    starts
}

/// High bit first, in little-endian 16-bit words, with a spare word as the engine has.
pub fn pack_bits(bits: &[bool]) -> Vec<u8> {
    let mut out: Vec<u8> = bits
        .chunks(16)
        .flat_map(|word| {
            word.iter()
                .enumerate()
                .fold(0u16, |w, (i, bit)| w | u16::from(*bit) << (15 - i))
                .to_le_bytes()
        })
        .collect();
    out.extend([0; 2]);
    out
}

/// Huffman code lengths of at most 15 bits: the frequencies are flattened until they fit.
fn code_lengths(coded: &[Vec<u8>]) -> [u8; 256] {
    let mut frequency = [0u64; 256];
    coded
        .iter()
        .flatten()
        .for_each(|s| frequency[*s as usize] += 1);
    // A code needs two symbols.
    for spare in 0..256 {
        if frequency.iter().filter(|f| **f > 0).count() >= 2 {
            break;
        }
        frequency[spare] = frequency[spare].max(1);
    }
    loop {
        // (weight, symbols under it)
        let mut nodes: Vec<(u64, Vec<u8>)> = (0..=255u8)
            .filter(|s| frequency[*s as usize] > 0)
            .map(|s| (frequency[s as usize], vec![s]))
            .collect();
        let mut lengths = [0u8; 256];
        while nodes.len() > 1 {
            nodes.sort_by_key(|n| std::cmp::Reverse(n.0));
            let (a, b) = (nodes.pop().unwrap(), nodes.pop().unwrap());
            let under = [a.1, b.1].concat();
            under.iter().for_each(|s| lengths[*s as usize] += 1);
            nodes.push((a.0 + b.0, under));
        }
        if lengths.iter().all(|l| *l <= 15) {
            return lengths;
        }
        for f in frequency.iter_mut().filter(|f| **f > 0) {
            *f = *f / 2 + 1;
        }
    }
}

/// Codes of each length are consecutive, in symbol order, after the shorter ones.
fn canonical(lengths: &[u8; 256]) -> [u32; 256] {
    let mut codes = [0; 256];
    let mut code = 0;
    for len in 1..=15 {
        code <<= 1;
        for symbol in 0..256 {
            if lengths[symbol] == len {
                codes[symbol] = code;
                code += 1;
            }
        }
    }
    codes
}

pub fn put32(out: &mut Vec<u8>, v: u32) {
    out.extend(v.to_le_bytes());
}

pub fn put64(out: &mut Vec<u8>, v: u64) {
    out.extend(v.to_le_bytes());
}

pub fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// A small seeded generator (splitmix64), so that a failure can be repeated.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Damages a file the way a hostile one might be: flipped bits, numbers replaced by
/// awkward ones, parts cut, moved or repeated.
pub fn damage(data: &mut Vec<u8>, random: &mut Random) {
    const NUMBERS: [u64; 14] = [
        0,
        1,
        2,
        3,
        0x7F,
        0xFF,
        0x7FFF_FFFF,
        0x8000_0000,
        0xFFFF_FFFF,
        0x1_0000_0000,
        0x1FFF_FFFF_FFFF_FFFF,
        0x7FFF_FFFF_FFFF_FFFF,
        0x8000_0000_0000_0000,
        u64::MAX,
    ];
    for _ in 0..1 + random.below(4) {
        if data.is_empty() {
            return;
        }
        // Headers matter most, and they are at the front.
        let reach = if random.below(2) == 0 {
            256
        } else {
            data.len()
        };
        let at = random.below(reach.min(data.len()));
        match random.below(8) {
            0..=1 => data[at] ^= 1 << random.below(8),
            2 => data[at] = random.next() as u8,
            3..=5 => {
                let number = match random.below(3) {
                    0 => random.next() >> random.below(64),
                    _ => NUMBERS[random.below(NUMBERS.len())],
                };
                let size = [1, 2, 4, 8][random.below(4)].min(data.len() - at);
                data[at..at + size].copy_from_slice(&number.to_le_bytes()[..size]);
            }
            6 => {
                let to = at + random.below((data.len() - at).min(64) + 1);
                if random.below(2) == 0 {
                    data.drain(at..to);
                } else {
                    let part = data[at..to].to_vec();
                    let into = random.below(data.len());
                    data.splice(into..into, part);
                }
            }
            _ => data.truncate(at),
        }
    }
}
