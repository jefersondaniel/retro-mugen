//! The output of the PCX, run-length and LZ5 decoders: exactly one image of palette indices,
//! whatever the input says.
//!
//! Their packets are short: PCX and RLE8 average about six pixels a packet, and most of LZ5's
//! runs and copies are eight or fewer. A call to fill or copy so few bytes costs more than writing
//! them, natively and above all in WebAssembly, where each is a call out of the module. So a
//! packet of up to [`SHORT_PACKET_LENGTH`] pixels is written as one store of that many bytes when
//! the image has room, and a longer one as a fill or a copy.
//!
//! The writer says how many pixels each packet wrote, so that a decoder can keep the largest
//! index, which an engine would otherwise find by reading every pixel again: one comparison a
//! packet ([`largest_after`]). The decoder keeps it in a local of its own loop rather than the
//! writer in a field: in PCX's loop the field went to the stack and back on every packet. Kept
//! by the writer, the largest index cost PCX decoding 1.4 ns a pixel on two Cortex-A53 phones
//! (Mali-T720 and Adreno 308), and RLE8 0.5; kept by the decoder, 0.6 and 0.3 (measured).

use mugen_geometry::Size;

use super::{buffer_of_length, pixel_count, DecodedIndices};
use crate::{Palette, SpriteError};

/// A packet of up to this many pixels is written as one store of this many bytes: two word
/// stores on 32-bit ARM, one on 64-bit targets and in WebAssembly. Measured over the sprite
/// files at hand, 63 to 80% of packets are this short.
const SHORT_PACKET_LENGTH: usize = 8;

/// `largest` once `written` pixels of `index` are written: a packet that writes nothing doesn't
/// count.
#[inline(always)]
pub(crate) fn largest_after(largest: u8, index: u8, written: usize) -> u8 {
    if written == 0 {
        largest
    } else {
        largest.max(index)
    }
}

/// Writes decoded palette indices in order, up to the image's pixel count. Pixels past the end
/// are dropped, so a corrupt stream can't grow the image.
///
/// The image is its full size from the start. Every pixel before `written` is decoded; from
/// `written` on, a pixel holds what it held, or what a short packet's store wrote past the
/// packet's end, until a later packet writes it or [`finish`](Self::finish) makes it
/// transparent. So the image can start in memory that holds anything, such as a decoded
/// sprite's given back, and is never zeroed first.
///
/// What `push` and `push_run` return counts the pixels before `written` only: a packet cut at
/// the end of the image counts only what it writes, and what a short store writes past its
/// packet doesn't count. A copy repeats pixels already written, and what `finish` fills is
/// index 0, the least, so neither changes the largest index.
pub(crate) struct PixelWriter {
    pixels: Vec<u8>,
    written: usize,
}

impl PixelWriter {
    /// A writer of an image of `size`, in `buffer`'s memory when it has room.
    pub fn new(size: Size, buffer: Vec<u8>) -> Result<Self, SpriteError> {
        Ok(Self {
            pixels: buffer_of_length(buffer, pixel_count(size)?),
            written: 0,
        })
    }

    /// Whether every pixel is written; decoders stop reading here.
    pub fn is_full(&self) -> bool {
        self.written == self.pixels.len()
    }

    /// How many pixels are still to be written.
    pub fn remaining(&self) -> usize {
        self.pixels.len() - self.written
    }

    /// Writes one pixel if the image has room; how many it wrote.
    pub fn push(&mut self, index: u8) -> usize {
        match self.pixels.get_mut(self.written) {
            Some(pixel) => {
                *pixel = index;
                self.written += 1;
                1
            }
            None => 0,
        }
    }

    /// Writes `count` pixels of `index`, as many as the image has room for; how many it wrote.
    pub fn push_run(&mut self, index: u8, count: usize) -> usize {
        if count <= SHORT_PACKET_LENGTH {
            if let Some(window) = self.pixels.get_mut(self.written..self.written + SHORT_PACKET_LENGTH) {
                window.copy_from_slice(&[index; SHORT_PACKET_LENGTH]);
                self.written += count;
                return count;
            }
        }
        let written = count.min(self.remaining());
        self.pixels[self.written..self.written + written].fill(index);
        self.written += written;
        written
    }

    /// Repeats `length` pixels starting `distance` pixels back. When the
    /// copy overlaps what it writes, the pixels it just wrote repeat. A copy
    /// from before the image is an error here; Ikemen-GO crashes on it.
    pub fn copy_earlier(&mut self, distance: usize, length: usize) -> Result<(), SpriteError> {
        if distance == 0 || distance > self.written {
            return Err(SpriteError::Corrupt("copy from before the start of the image"));
        }
        let start = self.written - distance;
        // From at least a short packet's length back, the store reads only decoded pixels.
        if length <= SHORT_PACKET_LENGTH && distance >= SHORT_PACKET_LENGTH && self.remaining() >= SHORT_PACKET_LENGTH {
            let source: [u8; SHORT_PACKET_LENGTH] = self.pixels[start..start + SHORT_PACKET_LENGTH]
                .try_into()
                .expect("a short packet's length of pixels");
            self.pixels[self.written..self.written + SHORT_PACKET_LENGTH].copy_from_slice(&source);
            self.written += length;
            return Ok(());
        }
        let length = length.min(self.remaining());
        if distance >= length {
            let (before, after) = self.pixels.split_at_mut(self.written);
            after[..length].copy_from_slice(&before[start..start + length]);
        } else {
            for offset in 0..length {
                self.pixels[self.written + offset] = self.pixels[start + offset];
            }
        }
        self.written += length;
        Ok(())
    }

    /// The image, with pixels the input never reached left transparent, and the largest index
    /// the decoder kept of what `push` and `push_run` wrote.
    pub fn finish(mut self, largest_index: u8) -> DecodedIndices {
        let written = self.written;
        self.pixels[written..].fill(Palette::TRANSPARENT_INDEX);
        DecodedIndices {
            indices: self.pixels,
            largest_index: Some(largest_index),
        }
    }
}
