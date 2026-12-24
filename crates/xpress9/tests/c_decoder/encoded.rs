//! Data that Microsoft's encoder compressed decodes to what it was.

use crate::c_encoder::{Encoder, Settings};
use crate::{Rng, decode_valid};

fn fill(size: usize, mut add: impl FnMut(&mut Vec<u8>)) -> Vec<u8> {
    let mut data = Vec::new();
    while data.len() < size {
        add(&mut data);
    }
    data.truncate(size);
    data
}

/// Different kinds of data, `size` bytes of each.
fn kinds(size: usize, rng: &mut Rng) -> [Vec<u8>; 6] {
    let words: Vec<Vec<u8>> = (0..300)
        .map(|_| {
            let length = 2 + rng.below(9);
            let letters = (0..length).map(|_| b'a' + rng.below(26) as u8);
            letters.chain(*b" ").collect()
        })
        .collect();
    let mut row = 0_u32;

    let zeros = vec![0; size];
    let noise = rng.bytes(size);
    let long_runs = fill(size, |data| {
        let (byte, count) = (rng.number() as u8, 1 + rng.skewed(18));
        data.resize(data.len() + count, byte);
    });
    // Some words are much more common than others.
    let text = fill(size, |data| {
        let most = 1 + rng.below(words.len());
        data.extend(&words[rng.below(most)]);
    });
    let records = fill(size, |data| {
        row += 1;
        data.extend(row.to_le_bytes());
        data.extend((rng.below(50) as u16).to_le_bytes());
        data.extend([0, 0, 1, rng.below(3) as u8]);
        data.extend((rng.below(1000) as f64 / 8.0).to_le_bytes());
    });
    let mixed = fill(size, |data| {
        let count = 1 + rng.skewed(13);
        match rng.below(3) {
            0 => data.extend(rng.bytes(count)),
            1 => data.extend(b"0123456789, ".iter().cycle().take(count)),
            // From anywhere before.
            _ => {
                let from = rng.below(data.len() + 1);
                let count = count.min(data.len() - from);
                data.extend_from_within(from..from + count);
            }
        }
    });
    [zeros, noise, long_runs, text, records, mixed]
}

/// Compresses `data` in pieces that share their history, and checks what both decoders
/// make of it.
fn check_pieces<'a>(settings: Settings, pieces: impl IntoIterator<Item = &'a [u8]>) {
    let mut encoder = Encoder::new(settings);
    let (mut data, mut blocks) = (Vec::new(), Vec::new());
    let mut encoder_erred = false;
    for piece in pieces {
        let new = encoder.encode(piece);
        // Microsoft's encoder can write a match past the end of its data, when it gets only
        // a few bytes right after its window filled up. The block then decodes to more
        // than went in and the next one to less, and only the C decoder's answer counts.
        let size: usize = new.iter().map(|b| b.size).sum();
        encoder_erred |= size != piece.len();
        data.extend(piece);
        blocks.extend(new);
    }
    let decoded = decode_valid(&blocks);
    assert!(encoder_erred || decoded == data, "{settings:?}");
}

fn check(settings: Settings, data: &[u8], piece: usize) {
    check_pieces(settings, data.chunks(piece));
}

fn every_format() -> impl Iterator<Item = Settings> {
    let mut all = Vec::new();
    for window_log2 in 16..=22 {
        for recent_offsets in [0, 2, 4] {
            for (min_match, min_recent_match) in [(3, 2), (3, 3), (4, 2), (4, 3)] {
                all.push(Settings {
                    window_log2,
                    recent_offsets,
                    min_match,
                    min_recent_match,
                    ..Settings::USUAL
                });
            }
        }
    }
    all.into_iter()
}

#[test]
fn small_sizes() {
    let mut rng = Rng(1);
    let sizes = (1..=70).chain([127, 128, 129, 255, 256, 257, 1000, 4095, 4096, 4097]);
    for size in sizes {
        for data in kinds(size, &mut rng) {
            check(Settings::USUAL, &data, usize::MAX);
        }
    }
}

#[test]
fn every_byte_alone() {
    for byte in 0..=255 {
        for count in [1, 2, 3, 40] {
            let data = vec![byte; count];
            check(Settings::USUAL, &data, usize::MAX);
        }
    }
}

#[test]
fn every_format_the_encoder_has() {
    let mut rng = Rng(2);
    for (i, settings) in every_format().enumerate() {
        // More than a window of 64 KiB or 128 KiB.
        for data in kinds(150_000 + i, &mut rng) {
            check(settings, &data, 60_000);
        }
    }
}

#[test]
fn every_effort_the_encoder_has() {
    let mut rng = Rng(3);
    for lookup_depth in 0..=9 {
        for optimization in [0, 1] {
            for max_stream_length in [0, 100_000] {
                let settings = Settings {
                    lookup_depth,
                    optimization,
                    max_stream_length,
                    window_log2: 18,
                    ..Settings::USUAL
                };
                for data in kinds(100_000, &mut rng) {
                    check(settings, &data, 30_000);
                }
            }
        }
    }
}

#[test]
fn sizes_around_a_window() {
    let mut rng = Rng(4);
    let window = 1 << 16;
    let settings = Settings {
        window_log2: 16,
        ..Settings::USUAL
    };
    for base in [window / 2, window, window * 3 / 2, window * 2, window * 3] {
        for size in base - 2..=base + 2 {
            for data in kinds(size, &mut rng) {
                check(settings, &data, usize::MAX);
                check(settings, &data, window);
                check(settings, &data, window - 1);
            }
        }
    }
}

#[test]
fn many_uneven_chunks_over_many_windows() {
    let mut rng = Rng(5);
    for window_log2 in [16, 17] {
        for data in kinds(1_500_000, &mut rng) {
            let settings = Settings {
                window_log2,
                ..Settings::USUAL
            };
            let mut rest = &data[..];
            let pieces = std::iter::from_fn(|| {
                let size = (1 + rng.skewed(17)).min(rest.len());
                let piece = rest.split_off(..size)?;
                (size > 0).then_some(piece)
            });
            check_pieces(settings, pieces);
        }
    }
}

/// The settings and sizes Power BI's files have, for longer than the 4 MiB window and the
/// C decoder's 6 MiB buffer.
#[test]
fn a_long_stream_with_the_largest_window() {
    let mut rng = Rng(6);
    let mut data = Vec::new();
    for kind in kinds(3 << 20, &mut rng) {
        data.extend(kind);
    }
    check(Settings::USUAL, &data, 2 << 20);
}
