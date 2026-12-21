//! [`HeldDifference`]: how one reading of a frame's buttons differs from another.

use crate::ButtonSet;

/// How a player's buttons in another reading of a frame differ from what a fight reads: the
/// buttons it leaves out, and the ones it holds besides. A reading that is the fight's has none.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct HeldDifference {
    /// Held in a fight, and not in this reading.
    pub left_out: ButtonSet,
    /// Held in this reading, and not in a fight.
    pub added: ButtonSet,
}

impl HeldDifference {
    /// No difference: the reading is the fight's.
    pub const NONE: HeldDifference = HeldDifference {
        left_out: ButtonSet::EMPTY,
        added: ButtonSet::EMPTY,
    };

    /// The difference from `held`, what a fight reads, to `other`.
    pub fn between(held: ButtonSet, other: ButtonSet) -> HeldDifference {
        HeldDifference {
            left_out: held.difference(other),
            added: other.difference(held),
        }
    }

    /// What this reading holds, when a fight holds `held`.
    pub fn applied_to(self, held: ButtonSet) -> ButtonSet {
        held.difference(self.left_out).union(self.added)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PlayerButton;

    #[test]
    fn a_difference_gives_back_the_other_reading() {
        let held = ButtonSet::EMPTY.with(PlayerButton::B).with(PlayerButton::Up);
        let other = ButtonSet::EMPTY.with(PlayerButton::A).with(PlayerButton::Up);
        let difference = HeldDifference::between(held, other);
        assert_eq!(difference.left_out, ButtonSet::EMPTY.with(PlayerButton::B));
        assert_eq!(difference.added, ButtonSet::EMPTY.with(PlayerButton::A));
        assert_eq!(difference.applied_to(held), other);
        assert_eq!(HeldDifference::between(held, held), HeldDifference::NONE);
        assert_eq!(HeldDifference::NONE.applied_to(held), held);
    }
}
