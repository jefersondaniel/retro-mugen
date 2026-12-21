//! The input of the PCX, RLE8, RLE5 and LZ5 decoders.

use crate::Palette;

/// A sprite's encoded bytes, read in order. Reading past the end keeps
/// giving the last byte, as Ikemen-GO does: a stream that stops early never
/// fails, and the pixels it still owes come from that byte. An empty stream
/// reads as transparent pixels.
pub(crate) struct EncodedInput<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> EncodedInput<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    pub fn next_byte(&mut self) -> u8 {
        let byte = self
            .bytes
            .get(self.position)
            .copied()
            .unwrap_or(Palette::TRANSPARENT_INDEX);
        if !self.is_at_last() {
            self.position += 1;
        }
        byte
    }

    /// Whether the next byte is the last one, so every read from here on
    /// gives the same byte.
    pub fn is_at_last(&self) -> bool {
        self.position + 1 >= self.bytes.len()
    }
}
