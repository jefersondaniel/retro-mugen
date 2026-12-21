//! [`IntegerKeyHasher`]: a cheap hash for keys made of a few integers, such as sprite numbers,
//! that something finds things by on every frame.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// A map from keys made of a few integers, hashed with [`IntegerKeyHasher`].
pub type IntegerKeyMap<K, V> = HashMap<K, V, BuildHasherDefault<IntegerKeyHasher>>;

/// How far the hash turns before each word is mixed in, as rustc's own hasher (FxHash) does, so
/// that the bits a multiply leaves alone come round to where the next one mixes them.
const TURN: u32 = 5;
/// An odd number near 2³² divided by the golden ratio: multiplying by it carries each bit into
/// every bit above it.
const WORD_SPREAD: u32 = 0x9E37_79B9;
/// The same for 64 bits, which carries the final hash into the high bits a hash table takes its
/// tags from, on 32-bit and 64-bit hosts alike.
const FINAL_SPREAD: u64 = 0x9E37_79B9_7F4A_7C15;
/// How far the high half of the hash is folded onto its low half before the final spread, so
/// that the low bits a hash table picks its bucket with depend on every bit.
const FOLD: u32 = 16;
const WORD_BYTES: usize = 4;

/// A hash for keys made of a few integers: each 32-bit word is mixed in with a turn, an
/// exclusive or and a multiply. The standard map's default hash resists keys chosen by an
/// attacker, which costs far more on 32-bit ARM, above all in a browser: about 7 µs a lookup on
/// a low-end device. Keys hashed here are sprite numbers and the slots the game gives its own
/// files, read from content the player installed, so nobody chooses them to collide.
#[derive(Default, Clone, Copy)]
pub struct IntegerKeyHasher {
    hash: u32,
}

impl Hasher for IntegerKeyHasher {
    fn finish(&self) -> u64 {
        let folded = self.hash ^ (self.hash >> FOLD);
        u64::from(folded).wrapping_mul(FINAL_SPREAD)
    }

    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(WORD_BYTES) {
            let mut word = [0; WORD_BYTES];
            word[..chunk.len()].copy_from_slice(chunk);
            self.write_u32(u32::from_le_bytes(word));
        }
    }

    fn write_u8(&mut self, value: u8) {
        self.write_u32(u32::from(value));
    }

    fn write_u16(&mut self, value: u16) {
        self.write_u32(u32::from(value));
    }

    fn write_u32(&mut self, value: u32) {
        self.hash = (self.hash.rotate_left(TURN) ^ value).wrapping_mul(WORD_SPREAD);
    }

    fn write_u64(&mut self, value: u64) {
        // Its low word, then its high one.
        self.write_u32(value as u32);
        self.write_u32((value >> u32::BITS) as u32);
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

#[cfg(test)]
mod tests {
    use std::hash::BuildHasher;

    use mugen_sprites::SpriteId;

    use super::*;

    /// How many of `hashes`' values of `bits` differ.
    fn distinct(hashes: &[u64], bits: impl Fn(u64) -> u64) -> usize {
        let mut seen: Vec<u64> = hashes.iter().map(|&hash| bits(hash)).collect();
        seen.sort_unstable();
        seen.dedup();
        seen.len()
    }

    #[test]
    fn sprite_numbers_spread_over_buckets_and_tags_on_both_widths() {
        let build = BuildHasherDefault::<IntegerKeyHasher>::default();
        // Groups of a few images each, as a character's sprite file numbers them.
        let groups = 512;
        let images = 8;
        let hashes: Vec<u64> = (0..groups)
            .flat_map(|group| (0..images).map(move |image| SpriteId::new(group, image)))
            .map(|id| build.hash_one(id))
            .collect();
        let buckets = 4096;
        // A table of 4096 buckets picks one with the low bits, and a 7-bit tag from the top of
        // the 64 bits or, on a 32-bit host, of the low 32.
        let bucket = |hash: u64| hash % buckets;
        let wide_tag = |hash: u64| hash >> 57;
        let narrow_tag = |hash: u64| (hash & u64::from(u32::MAX)) >> 25;
        assert!(distinct(&hashes, bucket) > buckets as usize / 2);
        assert!(distinct(&hashes, wide_tag) > 64);
        assert!(distinct(&hashes, narrow_tag) > 64);
    }

    #[test]
    fn a_map_finds_what_it_was_given() {
        let mut map: IntegerKeyMap<SpriteId, i32> = IntegerKeyMap::default();
        for image in 0..1000 {
            map.insert(SpriteId::new(image % 7, image), image);
        }
        for image in 0..1000 {
            assert_eq!(map.get(&SpriteId::new(image % 7, image)), Some(&image));
        }
        assert_eq!(map.get(&SpriteId::new(1, 0)), None);
    }
}
