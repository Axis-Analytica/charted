//! Damaged and hostile input: an error or the C decoder's answer, never a panic.

use std::time::{Duration, Instant};

use charted_xpress9::{Decoder, Error};

use crate::blocks::{Writer, random_stream};
use crate::c_encoder::{Encoder, Settings};
use crate::{Block, Rng, Tally, compare, fix_checksum, header_word};

/// A small stream from Microsoft's encoder.
fn encoded_stream(rng: &mut Rng) -> Vec<Block> {
    let settings = Settings {
        window_log2: 16 + rng.below(7) as u32,
        recent_offsets: 2 * rng.below(3) as u32,
        min_match: 3 + rng.below(2) as u32,
        min_recent_match: 2 + rng.below(2) as u32,
        ..Settings::USUAL
    };
    let mut encoder = Encoder::new(settings);
    let mut blocks = Vec::new();
    for _ in 0..1 + rng.below(3) {
        let mut data = Vec::new();
        for _ in 0..1 + rng.below(30) {
            let count = 1 + rng.below(300);
            if data.is_empty() || rng.one_in(3) {
                data.extend(rng.bytes(count));
            } else {
                let from = rng.below(data.len());
                for i in 0..count {
                    data.push(data[from + i]);
                }
            }
        }
        blocks.extend(encoder.encode(&data));
    }
    blocks
}

fn set_word(block: &mut [u8], index: usize, value: u32) {
    block[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

/// Damages a stream in one of many ways.
fn damage(blocks: &mut Vec<Block>, rng: &mut Rng) {
    let index = rng.below(blocks.len());
    let block = &mut blocks[index];
    for _ in 0..1 + rng.below(3) {
        let end = block.bytes.len();
        if end <= 32 {
            break;
        }
        match rng.below(12) {
            // Most of the damage is to the tables and the data, as a bad header is
            // refused before anything else.
            0..=3 => block.bytes[32 + rng.below(end - 32)] ^= 1 << rng.below(8),
            4 => block.bytes[32 + rng.below(end - 32)] = rng.number() as u8,
            5 => {
                let table_bytes = (header_word(&block.bytes, 3) as usize & 0x1fff) / 8;
                block.bytes[32 + rng.below(table_bytes.clamp(1, end - 32))] = rng.number() as u8;
            }
            6 => {
                let at = 32 + rng.below(end - 32);
                let fill = [0, 0xff, rng.number() as u8][rng.below(3)];
                block.bytes[at..].fill(fill);
            }
            7 => {
                // Another decoded size, which the caller believes.
                let size = match rng.below(3) {
                    0 => block.size + 1 + rng.below(3),
                    1 => block.size.saturating_sub(1 + rng.below(3)),
                    _ => rng.skewed(18),
                };
                block.size = size;
                set_word(&mut block.bytes, 1, size as u32);
            }
            8 => {
                // Another compressed size.
                let bits = header_word(&block.bytes, 2);
                let bits = bits.wrapping_add(rng.below(41) as u32).wrapping_sub(20);
                set_word(&mut block.bytes, 2, bits);
                if !rng.one_in(4) {
                    block.bytes.resize((bits as usize).div_ceil(8).max(32), 0);
                }
            }
            9 => block
                .bytes
                .truncate(rng.below(end + 1).max(end.saturating_sub(5))),
            10 => {
                // A header field, or one bit of it.
                let word = rng.below(7);
                let value = if rng.one_in(4) {
                    rng.number() as u32
                } else {
                    header_word(&block.bytes, word) ^ (1 << rng.below(32))
                };
                set_word(&mut block.bytes, word, value);
            }
            _ => {
                // The caller expects something else than the header says.
                block.size = rng.below(2 * block.size + 2);
            }
        }
    }
    if block.bytes.len() >= 32 && !rng.one_in(20) {
        fix_checksum(&mut block.bytes);
    }
    match rng.below(40) {
        0 => {
            blocks.swap_remove(index);
        }
        1 => {
            let again = blocks[index].clone();
            blocks.insert(index, again);
        }
        _ => {}
    }
}

fn round(tally: &mut Tally, rng: &mut Rng) {
    let mut blocks = if rng.one_in(2) {
        encoded_stream(rng)
    } else {
        let valid = !rng.one_in(8);
        random_stream(valid, rng).blocks
    };
    // Many tries for each stream, as it takes longer to make one than to decode it.
    for _ in 0..20 {
        let mut damaged = blocks.clone();
        damage(&mut damaged, rng);
        compare(&damaged, tally);
    }
    // And damage on top of damage.
    for _ in 0..5 {
        if !blocks.is_empty() {
            damage(&mut blocks, rng);
        }
        compare(&blocks, tally);
    }
}

#[test]
fn damaged_input() {
    let mut rng = Rng(20);
    let mut tally = Tally::default();
    for _ in 0..300 {
        round(&mut tally, &mut rng);
    }
    assert!(tally.accepted > 1000 && tally.rejected > 1000, "{tally:?}");
}

/// The same for as long as wanted, with other input in each run.
#[test]
#[ignore = "takes CHARTED_XPRESS9_SECONDS (default 1200)"]
fn damaged_input_for_long() {
    let setting = |name: &str| std::env::var(name).ok().and_then(|v| v.parse().ok());
    let seconds = setting("CHARTED_XPRESS9_SECONDS").unwrap_or(1200);
    let seed = setting("CHARTED_XPRESS9_SEED").unwrap_or_else(|| {
        let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
        now.as_nanos() as u64
    });
    println!("seed {seed}");
    let end = Instant::now() + Duration::from_secs(seconds);
    let mut tally = Tally::default();
    let mut rounds = 0_u64;
    while Instant::now() < end {
        // Each round has its own seed, so that a failure is quick to repeat.
        let seed = seed.wrapping_add(rounds);
        let mut rng = Rng(seed);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            round(&mut tally, &mut rng);
        }));
        assert!(result.is_ok(), "CHARTED_XPRESS9_SEED={seed}");
        rounds += 1;
    }
    println!("{rounds} rounds: {tally:#?}");
}

#[test]
fn noise() {
    let mut rng = Rng(21);
    let mut tally = Tally::default();
    for _ in 0..2000 {
        let size = rng.below(200);
        let mut bytes = rng.bytes(size);
        if size >= 32 && rng.one_in(2) {
            set_word(&mut bytes, 0, 0x4e86_d72a);
            fix_checksum(&mut bytes);
        }
        let size = rng.below(1000);
        compare(&[Block { bytes, size }], &mut tally);
    }
}

/// Cuts a stream at every byte.
#[test]
fn truncated() {
    let mut rng = Rng(22);
    let writer: Writer = random_stream(true, &mut rng);
    let block = &writer.blocks[0];
    let mut tally = Tally::default();
    for end in 0..block.bytes.len() {
        let bytes = block.bytes[..end].to_vec();
        let mut out = vec![0; block.size];
        let result = Decoder::new().unwrap().decode_chunk(&bytes, &mut out);
        assert!(
            matches!(result, Err(Error::Corrupt(_))),
            "{end}: {result:?}"
        );
        let size = block.size;
        compare(&[Block { bytes, size }], &mut tally);
    }
}

/// A few bytes that claim to be a lot have to fail quickly, without decoding a lot.
#[test]
fn large_claims_in_small_chunks() {
    let mut rng = Rng(23);
    for _ in 0..20 {
        let writer = random_stream(true, &mut rng);
        let mut block = writer.blocks[0].clone();
        let size = 16 << 20;
        set_word(&mut block.bytes, 1, size as u32);
        fix_checksum(&mut block.bytes);
        let mut out = vec![0xaa; size];
        let result = Decoder::new().unwrap().decode_chunk(&block.bytes, &mut out);
        assert!(matches!(result, Err(Error::Corrupt(_))), "{result:?}");
        // The block's own data, and at most a few symbols from the zeros after it.
        assert_eq!(out[size / 2..].iter().position(|&b| b != 0xaa), None);
    }
}

#[test]
fn the_wrong_size_is_its_own_error() {
    let mut rng = Rng(24);
    let block = &random_stream(true, &mut rng).blocks[0];
    for expected in [0, block.size - 1, block.size + 1, 1 << 20] {
        let mut decoder = Decoder::new().unwrap();
        let mismatch = Err(Error::SizeMismatch {
            expected,
            actual: block.size,
        });
        let mut out = vec![0; expected];
        assert_eq!(decoder.decode_chunk(&block.bytes, &mut out), mismatch);
        let mut out = vec![0; block.size];
        assert_eq!(decoder.decode_chunk(&block.bytes, &mut out), mismatch);
    }
}

#[test]
fn an_unknown_window_size_is_refused() {
    let mut rng = Rng(25);
    let mut block = random_stream(true, &mut rng).blocks[0].clone();
    let parameters = header_word(&block.bytes, 3) | 7 << 13;
    set_word(&mut block.bytes, 3, parameters);
    fix_checksum(&mut block.bytes);
    let result = Decoder::new()
        .unwrap()
        .decode_chunk(&block.bytes, &mut vec![0; block.size]);
    let error = "the window is larger than XPress9 has";
    assert_eq!(result, Err(Error::Corrupt(error)));
}
