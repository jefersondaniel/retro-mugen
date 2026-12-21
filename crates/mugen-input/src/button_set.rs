//! A set of player buttons, one bit each, so a tick's input is a small
//! `Copy` value that costs nothing to keep or compare.

use crate::PlayerButton;

/// A set of player buttons.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ButtonSet {
    bits: u16,
}

impl ButtonSet {
    pub const EMPTY: ButtonSet = ButtonSet { bits: 0 };

    pub fn contains(self, button: PlayerButton) -> bool {
        self.bits & button.bit() != 0
    }

    pub fn insert(&mut self, button: PlayerButton) {
        self.bits |= button.bit();
    }

    pub const fn with(mut self, button: PlayerButton) -> Self {
        self.bits |= button.bit();
        self
    }

    /// The set as one number, one bit per [`PlayerButton`], for what compares many at once.
    pub const fn bits(self) -> u16 {
        self.bits
    }

    /// One bit for each of the buttons a player has.
    const EVERY_BUTTON: u16 = (1 << PlayerButton::COUNT) - 1;

    /// The set [`bits`](Self::bits) gave. Bits that are no button's are left out.
    pub const fn from_bits(bits: u16) -> Self {
        ButtonSet {
            bits: bits & Self::EVERY_BUTTON,
        }
    }

    /// The buttons of this set that are among `buttons`.
    pub fn only(self, buttons: &[PlayerButton]) -> ButtonSet {
        let mut only = ButtonSet::EMPTY;
        for button in buttons {
            if self.contains(*button) {
                only.insert(*button);
            }
        }
        only
    }

    pub fn is_empty(self) -> bool {
        self.bits == 0
    }

    /// The buttons in either set.
    pub const fn union(self, other: ButtonSet) -> ButtonSet {
        ButtonSet {
            bits: self.bits | other.bits,
        }
    }

    /// The buttons in both sets.
    pub fn intersection(self, other: ButtonSet) -> ButtonSet {
        ButtonSet {
            bits: self.bits & other.bits,
        }
    }

    /// Whether every button of `other` is in this set.
    pub fn contains_all(self, other: ButtonSet) -> bool {
        self.bits & other.bits == other.bits
    }

    /// Whether any button of `other` is in this set.
    pub fn contains_any(self, other: ButtonSet) -> bool {
        self.bits & other.bits != 0
    }

    /// This set with [`Left`](PlayerButton::Left) and [`Right`](PlayerButton::Right)
    /// swapped when `facing_left`. What comes out has forward as `Right` and back as
    /// `Left`, whichever way the player looks, which is how a fight reads directions.
    pub fn relative_to_facing(self, facing_left: bool) -> ButtonSet {
        if !facing_left {
            return self;
        }
        let sideways = PlayerButton::Left.bit() | PlayerButton::Right.bit();
        let mut bits = self.bits & !sideways;
        if self.contains(PlayerButton::Left) {
            bits |= PlayerButton::Right.bit();
        }
        if self.contains(PlayerButton::Right) {
            bits |= PlayerButton::Left.bit();
        }
        ButtonSet { bits }
    }

    /// The buttons in this set and not in `other`.
    pub fn difference(self, other: ButtonSet) -> ButtonSet {
        ButtonSet {
            bits: self.bits & !other.bits,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_left_swaps_what_forward_and_back_are() {
        let held = ButtonSet::EMPTY.with(PlayerButton::Left).with(PlayerButton::Up);
        assert_eq!(held.relative_to_facing(false), held);
        let relative = held.relative_to_facing(true);
        assert!(relative.contains(PlayerButton::Right));
        assert!(!relative.contains(PlayerButton::Left));
        assert!(relative.contains(PlayerButton::Up));
        let both = held.with(PlayerButton::Right);
        assert_eq!(both.relative_to_facing(true), both);
    }

    #[test]
    fn it_compares_with_other_sets() {
        let held = ButtonSet::EMPTY.with(PlayerButton::A).with(PlayerButton::B);
        assert!(held.contains_all(ButtonSet::EMPTY.with(PlayerButton::A)));
        assert!(!held.contains_all(ButtonSet::EMPTY.with(PlayerButton::A).with(PlayerButton::C)));
        assert!(held.contains_any(ButtonSet::EMPTY.with(PlayerButton::A).with(PlayerButton::C)));
        assert!(!held.contains_any(ButtonSet::EMPTY.with(PlayerButton::C)));
        assert_eq!(
            held.intersection(ButtonSet::EMPTY.with(PlayerButton::B)),
            ButtonSet::EMPTY.with(PlayerButton::B)
        );
    }
}
