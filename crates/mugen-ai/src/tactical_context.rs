//! [`TacticalContext`]: the situation a decision is made in, cut coarse enough that a fight
//! shows each of them many times.

use crate::commitment::{Distribution, CERTAIN};
use crate::Commitment;

/// One of eight situations: whether the opponent is near, whether it just made a move, and
/// whether the computer's own player is on the back foot.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct TacticalContext {
    index: u8,
}

const NEAR: u8 = 1;
const AFTER_THEIR_MOVE: u8 = 2;
const ON_THE_BACK_FOOT: u8 = 4;

impl TacticalContext {
    pub const COUNT: usize = 8;

    /// `near`: within the reach of the computer's useful attacks. `after_their_move`: the
    /// opponent was seen committing to something a moment ago. `on_the_back_foot`: the
    /// computer's player is being hit, guarding or getting up.
    pub const fn new(near: bool, after_their_move: bool, on_the_back_foot: bool) -> Self {
        let mut index = 0;
        if near {
            index |= NEAR;
        }
        if after_their_move {
            index |= AFTER_THEIR_MOVE;
        }
        if on_the_back_foot {
            index |= ON_THE_BACK_FOOT;
        }
        Self { index }
    }

    pub const fn from_index(index: usize) -> Self {
        Self {
            index: (index % Self::COUNT) as u8,
        }
    }

    pub const fn index(self) -> usize {
        self.index as usize
    }

    pub const fn is_near(self) -> bool {
        self.index & NEAR != 0
    }

    /// How likely each commitment is taken to be in this situation before anything is learned,
    /// which is all a player that doesn't learn ever goes by. A commitment the opponent's
    /// character has no move for gives its share to "nothing".
    pub fn known_beforehand(self, can: &[bool; Commitment::COUNT]) -> Distribution {
        let mut percents = KNOWN_BEFOREHAND[self.index()];
        for index in 1..Commitment::COUNT {
            if !can[index] {
                percents[Commitment::Nothing.index()] += percents[index];
                percents[index] = 0;
            }
        }
        let mut distribution = [0u16; Commitment::COUNT];
        for (share, percent) in distribution.iter_mut().zip(percents) {
            *share = (CERTAIN * percent as u32 / 100).max(1) as u16;
        }
        distribution
    }
}

/// In a hundred, in the order of [`Commitment`]: nothing, guard, strike, low, jump, ranged,
/// throw. Rows are in the order of [`TacticalContext::index`]. They are what fighting games
/// are generally like, set by hand: far away people jump and fire, up close they strike, go
/// low and throw, and they press on after a move and against someone on the back foot.
const KNOWN_BEFOREHAND: [[u8; Commitment::COUNT]; TacticalContext::COUNT] = [
    [55, 3, 7, 3, 20, 12, 0],
    [30, 15, 25, 12, 8, 2, 8],
    [50, 3, 10, 3, 17, 17, 0],
    [22, 15, 33, 15, 5, 2, 8],
    [45, 2, 10, 5, 23, 15, 0],
    [20, 5, 35, 20, 5, 2, 13],
    [40, 2, 13, 5, 20, 20, 0],
    [15, 5, 38, 22, 5, 2, 13],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_situation_adds_up_to_certain() {
        for row in KNOWN_BEFOREHAND {
            assert_eq!(row.iter().map(|percent| *percent as u32).sum::<u32>(), 100);
        }
    }

    #[test]
    fn a_character_without_a_throw_is_not_expected_to_throw() {
        let mut can = [true; Commitment::COUNT];
        can[Commitment::Throw.index()] = false;
        let context = TacticalContext::new(true, false, false);
        let all = context.known_beforehand(&[true; Commitment::COUNT]);
        let without = context.known_beforehand(&can);
        assert!(without[Commitment::Throw.index()] <= 1);
        assert!(without[Commitment::Nothing.index()] > all[Commitment::Nothing.index()]);
    }
}
