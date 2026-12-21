//! What the decoders are checked against in tests: an image written a pixel at a time, with
//! nothing done for speed, and streams made up to decode into it. Each decoder's tests write its
//! format's rules over [`ReferenceWriter`] as plainly as they can be written, and compare.

use mugen_geometry::Size;

use super::pixel_count;
use crate::{Palette, SpriteError};

/// An image written one pixel at a time. Pixels past its end are dropped, a copy repeats the
/// pixel `distance` back for each pixel it writes, and what is never written is transparent.
pub(crate) struct ReferenceWriter {
    pixels: Vec<u8>,
    pixel_count: usize,
}

impl ReferenceWriter {
    pub fn new(size: Size) -> Result<Self, SpriteError> {
        Ok(Self {
            pixels: Vec::new(),
            pixel_count: pixel_count(size)?,
        })
    }

    pub fn is_full(&self) -> bool {
        self.pixels.len() == self.pixel_count
    }

    pub fn push(&mut self, index: u8) {
        if !self.is_full() {
            self.pixels.push(index);
        }
    }

    pub fn push_run(&mut self, index: u8, count: usize) {
        for _ in 0..count {
            self.push(index);
        }
    }

    pub fn copy_earlier(&mut self, distance: usize, length: usize) -> Result<(), SpriteError> {
        if distance == 0 || distance > self.pixels.len() {
            return Err(SpriteError::Corrupt("copy from before the start of the image"));
        }
        for _ in 0..length {
            let index = self.pixels[self.pixels.len() - distance];
            self.push(index);
        }
        Ok(())
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.pixels.resize(self.pixel_count, Palette::TRANSPARENT_INDEX);
        self.pixels
    }
}

/// Image sizes, in pixels, that streams are decoded into: empty, one pixel, either side of the
/// eight bytes a short packet may be written as, and larger.
pub(crate) const PIXEL_COUNTS: [u32; 14] = [0, 1, 2, 7, 8, 9, 15, 16, 17, 31, 63, 64, 65, 1000];

/// Numbers that look random and are the same on every run, for making up streams: Marsaglia's
/// xorshift (2003), with his shifts 13, 7 and 17 for 64 bits.
pub(crate) struct MadeUpNumbers {
    state: u64,
}

impl MadeUpNumbers {
    pub fn new(seed: u64) -> Self {
        // Any state but zero works; zero would stay zero.
        Self { state: seed | 1 }
    }

    fn next(&mut self) -> u64 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        self.state
    }

    /// A number from 0 to `bound`, not including it. `bound` is not 0.
    pub fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    pub fn byte(&mut self) -> u8 {
        self.next() as u8
    }

    /// True `percent` times in a hundred.
    pub fn chance(&mut self, percent: usize) -> bool {
        const HUNDRED: usize = 100;
        self.below(HUNDRED) < percent
    }

    /// `bytes` cut at a place chosen at random, sometimes: a stream that ends early.
    pub fn maybe_cut(&mut self, mut bytes: Vec<u8>, percent: usize) -> Vec<u8> {
        if !bytes.is_empty() && self.chance(percent) {
            let length = self.below(bytes.len());
            bytes.truncate(length);
        }
        bytes
    }
}
