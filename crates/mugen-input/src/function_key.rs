//! [`FunctionKey`] and [`FunctionKeySet`]: the keyboard's F1 to F4, which the options screens
//! answer to whatever the players' controls say, as they do to Esc.

use crate::KeyCode;

/// How many function keys the game reads.
pub const FUNCTION_KEY_COUNT: usize = 4;

/// A function key the options screens read: F1 and F2 lead to their pages and configurations.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FunctionKey {
    F1,
    F2,
    F3,
    F4,
}

impl FunctionKey {
    pub const ALL: [FunctionKey; FUNCTION_KEY_COUNT] =
        [FunctionKey::F1, FunctionKey::F2, FunctionKey::F3, FunctionKey::F4];

    /// The key it is.
    pub fn key(self) -> KeyCode {
        match self {
            FunctionKey::F1 => KeyCode::F1,
            FunctionKey::F2 => KeyCode::F2,
            FunctionKey::F3 => KeyCode::F3,
            FunctionKey::F4 => KeyCode::F4,
        }
    }

    /// Its place in [`FunctionKey::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// A set of function keys, one bit each.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct FunctionKeySet {
    bits: u8,
}

impl FunctionKeySet {
    pub const EMPTY: FunctionKeySet = FunctionKeySet { bits: 0 };

    pub fn contains(self, key: FunctionKey) -> bool {
        self.bits & key.bit() != 0
    }

    pub fn insert(&mut self, key: FunctionKey) {
        self.bits |= key.bit();
    }

    pub const fn with(mut self, key: FunctionKey) -> Self {
        self.bits |= key.bit();
        self
    }

    /// The keys in either set.
    pub const fn union(self, other: FunctionKeySet) -> FunctionKeySet {
        FunctionKeySet {
            bits: self.bits | other.bits,
        }
    }

    pub fn is_empty(self) -> bool {
        self.bits == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_key_has_its_own_place_and_key() {
        let set = FunctionKeySet::EMPTY.with(FunctionKey::F2);
        assert!(set.contains(FunctionKey::F2));
        assert!(!set.contains(FunctionKey::F1));
        assert_eq!(set.union(FunctionKeySet::EMPTY.with(FunctionKey::F4)).bits, 0b1010);
        for (index, key) in FunctionKey::ALL.into_iter().enumerate() {
            assert_eq!(key.index(), index);
        }
        assert_eq!(FunctionKey::F3.key(), KeyCode::F3);
    }
}
