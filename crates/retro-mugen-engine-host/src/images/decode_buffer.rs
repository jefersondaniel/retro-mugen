//! [`DecodeBuffer`]: the memory sprites are decoded into, one after another, while their images
//! are made.
//!
//! The engine copies a sprite's indices into its atlas page or its own texture, so once the
//! image is made they are free for the next sprite. Decoding into memory already in use saves
//! the allocation, and on the devices that load slowest it saves more: their allocators give a
//! freed buffer of 64 KB (a Cortex-A7 with a Mali-450) or 4 KB (a Cortex-A53 with an
//! Adreno 308) and up back to the system, so a new one is fresh memory again, and writing fresh
//! memory faults in every page of it.

use mugen_sprites::{Sprite, SpritePixels};

/// The most memory a buffer is kept with: past it, it goes with the sprite it held. It holds
/// the 99.9th percentile of character sprites at hand (927 thousand pixels); larger ones are a
/// stage's backgrounds, or rare, and a buffer that large isn't kept for the small sprites
/// after them.
const LARGEST_KEPT_BYTES: usize = 1 << 20;

/// One buffer, lent to decode a sprite into and given back once its image is made. It lives as
/// long as what holds it (a screen's images, a fight's sprite cache), and is no larger than the
/// largest sprite made there, up to [`LARGEST_KEPT_BYTES`].
#[derive(Default)]
pub(crate) struct DecodeBuffer {
    buffer: Vec<u8>,
}

impl DecodeBuffer {
    /// The buffer, to decode a sprite into; empty when none was given back.
    pub(crate) fn lend(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.buffer)
    }

    /// The buffer, for a decoder that takes it when it decodes a sprite into it and leaves it
    /// otherwise.
    pub(crate) fn held(&mut self) -> &mut Vec<u8> {
        &mut self.buffer
    }

    /// The indices of a decoded sprite no image is made of (one of no pixels), for the next.
    pub(crate) fn give_back_unmade(&mut self, sprite: Sprite) {
        if let SpritePixels::Indexed { indices, .. } = sprite.pixels {
            self.give_back(indices);
        }
    }

    /// A decoded sprite's indices, once its image is made, for the next sprite.
    pub(crate) fn give_back(&mut self, indices: Vec<u8>) {
        if indices.capacity() <= LARGEST_KEPT_BYTES && indices.capacity() >= self.buffer.capacity() {
            self.buffer = indices;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffer_given_back_is_lent_again_unless_too_large() {
        let mut buffer = DecodeBuffer::default();
        assert_eq!(buffer.lend().capacity(), 0);
        buffer.give_back(Vec::with_capacity(LARGEST_KEPT_BYTES));
        assert_eq!(buffer.lend().capacity(), LARGEST_KEPT_BYTES);
        buffer.give_back(Vec::with_capacity(LARGEST_KEPT_BYTES + 1));
        assert_eq!(buffer.lend().capacity(), 0);
    }

    #[test]
    fn of_two_given_back_the_larger_is_kept() {
        let mut buffer = DecodeBuffer::default();
        buffer.give_back(Vec::with_capacity(100));
        buffer.give_back(Vec::with_capacity(10));
        assert_eq!(buffer.lend().capacity(), 100);
    }
}
