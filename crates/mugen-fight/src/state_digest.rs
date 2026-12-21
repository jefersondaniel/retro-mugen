//! [`StateDigest`] and [`StateHasher`]: a hash of a fight's state that two machines playing the
//! same match can compare, to know they still hold the same fight.
//!
//! The hash is the same on every target: every number goes in as a 64-bit word, whatever the
//! size of `usize` there, and a float as its bits, with every NaN as one. Nothing in it is keyed
//! at random, so it is never the standard library's hasher.

/// Where a hash starts: FNV-1a's 64-bit offset basis.
const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// What each word is multiplied by once it is mixed in: 2⁶⁴ over the golden ratio, made odd, so
/// the multiplication can be undone and loses nothing of the word.
const MULTIPLIER: u64 = 0x9e37_79b9_7f4a_7c15;
/// How far the hash turns after each word, so that the high bits a multiplication fills come back
/// round to the low ones.
const ROTATION: u32 = 23;

/// What a word holding no value stands for, before an [`Option`] that holds one.
const NOTHING: u64 = 0;
const SOMETHING: u64 = 1;

/// A hash of plain values, a 64-bit word at a time. Each word is mixed in by steps that can each
/// be undone, so two runs of words that differ in a single one always end in different hashes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StateHasher {
    value: u64,
}

impl Default for StateHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl StateHasher {
    pub const fn new() -> Self {
        Self { value: OFFSET_BASIS }
    }

    /// Mixes in one word.
    pub fn write_word(&mut self, word: u64) {
        self.value = (self.value ^ word).wrapping_mul(MULTIPLIER).rotate_left(ROTATION);
    }

    /// Mixes in a 32-bit float's bits. Every NaN is the same, whatever bits the target's
    /// arithmetic gave it; -0 and 0 are not.
    pub fn write_f32(&mut self, value: f32) {
        let value = if value.is_nan() { f32::NAN } else { value };
        self.write_word(u64::from(value.to_bits()));
    }

    /// The same for a 64-bit float.
    pub fn write_f64(&mut self, value: f64) {
        let value = if value.is_nan() { f64::NAN } else { value };
        self.write_word(value.to_bits());
    }

    /// The hash of every word mixed in so far.
    pub fn finish(&self) -> u64 {
        self.value
    }
}

/// Something of a fight's state that mixes itself into a [`StateHasher`]: every value that decides
/// what the fight does next, in a fixed order. Two values that are equal give the same words.
pub trait StateDigest {
    fn digest_into(&self, hasher: &mut StateHasher);
}

/// Implements [`StateDigest`] for a struct by mixing in each of its fields, in the order given.
/// The struct is taken apart without `..`, so a field added to it and not to the list doesn't
/// compile.
macro_rules! digest_fields {
    ($type:ty { $($field:ident),+ $(,)? }) => {
        impl $crate::state_digest::StateDigest for $type {
            fn digest_into(&self, hasher: &mut $crate::state_digest::StateHasher) {
                let Self { $($field),+ } = self;
                $($crate::state_digest::StateDigest::digest_into($field, hasher);)+
            }
        }
    };
}
pub(crate) use digest_fields;

/// Implements [`StateDigest`] for an enum of variants without fields by mixing in the number
/// given to each. The match has no catch-all, so a variant added to the enum and not to the list
/// doesn't compile, and the numbers stay what they are when variants move.
macro_rules! digest_variants {
    ($type:ty { $($variant:ident => $number:literal),+ $(,)? }) => {
        impl $crate::state_digest::StateDigest for $type {
            fn digest_into(&self, hasher: &mut $crate::state_digest::StateHasher) {
                let number: u64 = match self {
                    $(Self::$variant => $number,)+
                };
                hasher.write_word(number);
            }
        }
    };
}
pub(crate) use digest_variants;

impl StateDigest for bool {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_word(u64::from(*self));
    }
}

impl StateDigest for u8 {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_word(u64::from(*self));
    }
}

impl StateDigest for u16 {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_word(u64::from(*self));
    }
}

impl StateDigest for u32 {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_word(u64::from(*self));
    }
}

impl StateDigest for u64 {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_word(*self);
    }
}

/// As 64 bits on every target.
impl StateDigest for usize {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_word(*self as u64);
    }
}

/// Signed numbers as their 64-bit two's complement.
impl StateDigest for i32 {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_word(i64::from(*self) as u64);
    }
}

impl StateDigest for i64 {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_word(*self as u64);
    }
}

impl StateDigest for f32 {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_f32(*self);
    }
}

impl StateDigest for f64 {
    fn digest_into(&self, hasher: &mut StateHasher) {
        hasher.write_f64(*self);
    }
}

/// Whether it holds a value, then the value.
impl<T: StateDigest> StateDigest for Option<T> {
    fn digest_into(&self, hasher: &mut StateHasher) {
        match self {
            None => hasher.write_word(NOTHING),
            Some(value) => {
                hasher.write_word(SOMETHING);
                value.digest_into(hasher);
            }
        }
    }
}

/// Each value: the length is the type's.
impl<T: StateDigest, const LENGTH: usize> StateDigest for [T; LENGTH] {
    fn digest_into(&self, hasher: &mut StateHasher) {
        for value in self {
            value.digest_into(hasher);
        }
    }
}

/// How many values there are, then each. What room is left past them is not the state's.
impl<T: StateDigest> StateDigest for [T] {
    fn digest_into(&self, hasher: &mut StateHasher) {
        self.len().digest_into(hasher);
        for value in self {
            value.digest_into(hasher);
        }
    }
}

impl<T: StateDigest> StateDigest for Vec<T> {
    fn digest_into(&self, hasher: &mut StateHasher) {
        self.as_slice().digest_into(hasher);
    }
}

impl<T: StateDigest + ?Sized> StateDigest for Box<T> {
    fn digest_into(&self, hasher: &mut StateHasher) {
        (**self).digest_into(hasher);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest_of(value: &impl StateDigest) -> u64 {
        let mut hasher = StateHasher::new();
        value.digest_into(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn every_nan_is_one_and_negative_zero_is_not_zero() {
        let quiet = f32::NAN;
        let other = f32::from_bits(quiet.to_bits() | 1);
        let negative = -f32::NAN;
        assert!(other.is_nan() && negative.is_nan());
        assert_eq!(digest_of(&quiet), digest_of(&other));
        assert_eq!(digest_of(&quiet), digest_of(&negative));
        assert_ne!(digest_of(&0.0f32), digest_of(&-0.0f32));
        assert_eq!(digest_of(&f64::NAN), digest_of(&f64::from_bits(f64::NAN.to_bits() | 1)));
        assert_ne!(digest_of(&0.0f64), digest_of(&-0.0f64));
    }

    #[test]
    fn a_list_is_told_apart_by_its_length_and_an_option_by_what_it_holds() {
        assert_ne!(digest_of(&vec![0u32]), digest_of(&Vec::<u32>::new()));
        assert_ne!(digest_of(&Some(0u32)), digest_of(&None::<u32>));
        assert_ne!(digest_of(&[1u32, 2]), digest_of(&[2u32, 1]));
    }

    #[test]
    fn the_same_words_give_the_same_hash_on_every_target() {
        // Worked out apart from this code, so that a change to the steps, or a target that
        // works them out differently, shows here.
        const EXPECTED: u64 = 0x1914_d65c_b425_e543;
        let mut hasher = StateHasher::new();
        hasher.write_word(0);
        1usize.digest_into(&mut hasher);
        (-1i32).digest_into(&mut hasher);
        1.5f32.digest_into(&mut hasher);
        (-f64::NAN).digest_into(&mut hasher);
        assert_eq!(hasher.finish(), EXPECTED);
    }
}
