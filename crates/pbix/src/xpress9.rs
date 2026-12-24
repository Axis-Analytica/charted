//! `crates/xpress9`, with this crate's errors.

use crate::Error;

/// One stream's decoder: its chunks share a history, so they go through it in order.
pub(crate) struct Stream(charted_xpress9::Decoder);

impl Stream {
    pub fn new() -> Result<Self, Error> {
        charted_xpress9::Decoder::new()
            .map(Self)
            .map_err(|_| Error::Damaged("the model's decompressor didn't start"))
    }

    /// Decodes a chunk that fills `out` exactly.
    pub fn decode(&mut self, compressed: &[u8], out: &mut [u8]) -> Result<(), Error> {
        self.0
            .decode_chunk(compressed, out)
            .map_err(|_| Error::Damaged("the model doesn't decompress"))
    }
}
