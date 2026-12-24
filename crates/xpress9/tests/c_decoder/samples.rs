//! Real files: the data of every `.pbix` in the folder `CHARTED_PBIX_SAMPLES` names, for
//! example a checkout of github.com/microsoft/powerbi-desktop-samples. None is in this
//! repository.
//!
//! ```sh
//! CHARTED_PBIX_SAMPLES=~/pbix bin/heavy cargo test --release -p charted-xpress9 samples \
//!     -- --ignored --nocapture
//! ```

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::Block;

const SIGNATURE: &str = "This backup was created using XPress9 compression.";

fn word(bytes: &[u8], at: usize, size: usize) -> usize {
    let bytes = &bytes[at..at + size];
    bytes.iter().rev().fold(0, |n, b| n << 8 | usize::from(*b))
}

/// The `DataModel` entry of a zip, which is stored without the zip's own compression.
fn data_model(zip: &[u8]) -> Option<&[u8]> {
    let end = zip.windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let mut at = word(zip, end + 16, 4);
    for _ in 0..word(zip, end + 10, 2) {
        let name = &zip[at + 46..at + 46 + word(zip, at + 28, 2)];
        if name == b"DataModel" {
            assert_eq!(word(zip, at + 10, 2), 0, "DataModel is compressed");
            let (size, local) = (word(zip, at + 24, 4), word(zip, at + 42, 4));
            let start = local + 30 + word(zip, local + 26, 2) + word(zip, local + 28, 2);
            return Some(&zip[start..start + size]);
        }
        at += 46 + name.len() + word(zip, at + 30, 2) + word(zip, at + 32, 2);
    }
    None
}

/// The chunks of a single-threaded backup: the two sizes, then the block.
fn chunks(model: &[u8]) -> Vec<Block> {
    let signature: Vec<u8> = SIGNATURE
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert!(model.starts_with(&signature), "not an XPress9 backup");
    let mut chunks = Vec::new();
    let mut at = 102;
    while at < model.len() {
        let (size, compressed) = (word(model, at, 4), word(model, at + 4, 4));
        let bytes = model[at + 8..at + 8 + compressed].to_vec();
        chunks.push(Block { bytes, size });
        at += 8 + compressed;
    }
    chunks
}

fn pbix_files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(pbix_files(&path));
        } else if path.extension().is_some_and(|e| e == "pbix") {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// The fastest of a few runs over a whole stream.
fn time(
    chunks: &[Block],
    out: &mut [u8],
    mut decode: impl FnMut(usize, &[u8], &mut [u8]),
) -> Duration {
    let run = |_| {
        let start = Instant::now();
        let mut at = 0;
        for (index, chunk) in chunks.iter().enumerate() {
            decode(index, &chunk.bytes, &mut out[at..at + chunk.size]);
            at += chunk.size;
        }
        start.elapsed()
    };
    (0..15).map(run).min().unwrap()
}

#[test]
#[ignore = "needs CHARTED_PBIX_SAMPLES, a folder of .pbix files"]
fn samples_decode_as_with_the_c_decoder() {
    let folder = std::env::var_os("CHARTED_PBIX_SAMPLES").expect("CHARTED_PBIX_SAMPLES isn't set");
    let files = pbix_files(Path::new(&folder));
    assert!(!files.is_empty(), "no .pbix files");
    for path in files {
        let name = path.file_name().unwrap().display();
        let zip = std::fs::read(&path).unwrap();
        let Some(model) = data_model(&zip) else {
            println!("{name}: no DataModel");
            continue;
        };
        let chunks = chunks(model);
        let size = chunks.iter().map(|c| c.size).sum();
        let (mut ours, mut theirs) = (vec![0; size], vec![1; size]);

        let mut decoder = None;
        let our_time = time(&chunks, &mut ours, |index, chunk, out| {
            if index == 0 {
                decoder = Some(charted_xpress9::Decoder::new().unwrap());
            }
            decoder.as_mut().unwrap().decode_chunk(chunk, out).unwrap();
        });
        let mut decoder = None;
        let their_time = time(&chunks, &mut theirs, |index, chunk, out| {
            if index == 0 {
                decoder = Some(ripbi_xpress9::Decoder::new().unwrap());
            }
            decoder.as_mut().unwrap().decode_chunk(chunk, out).unwrap();
        });
        assert!(ours == theirs, "{name}: different output");
        let speed = |time: Duration| size as f64 / 1e6 / time.as_secs_f64();
        println!(
            "{name}: {} chunks, {} to {size} bytes, the same; {our_time:.1?} ({:.0} MB/s), C {their_time:.1?} ({:.0} MB/s)",
            chunks.len(),
            chunks.iter().map(|c| c.bytes.len()).sum::<usize>(),
            speed(our_time),
            speed(their_time),
        );
    }
}
