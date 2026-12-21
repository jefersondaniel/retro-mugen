//! What a move's buttons were seen to come out as instead of the move.
//!
//! Buttons are pressed for one move and the character's files decide what comes of them: a
//! throw pressed from a step too far is the plain attack of its button, a move with not enough
//! power for it is the one its motion ends in. A computer player that counted only the starts
//! it meant would start such an attack as often as it liked, by way of the other move. So
//! each pair seen in a fight is kept here, the move whose buttons were pressed and the attack
//! that came out, and the move [rests](crate::RestRule) whenever that attack does.
//!
//! Nothing is forgotten during a fight. There is room for [`OUTCOMES_KEPT`] pairs, more than
//! a character was seen to have; a move with a pair there was no room for is marked instead,
//! and rests whenever any attack does. A move made by the very buttons of another, from the
//! same stance, is known beforehand to come out as that one, and rests with it before any pair
//! is seen ([`Rested::holds_the_buttons_of`]). Any other first time a pair is seen can't be
//! told beforehand: that start is counted like any other, and may be one too many.

use crate::recent_starts::{AttackStart, Rested};

/// How many pairs are kept as they were seen.
pub const OUTCOMES_KEPT: usize = 32;
/// Moves with a pair there was no room for are marked by their place in the catalog, counted
/// round after this many: two moves that share a mark both rest, which is the careful side.
const MOVES_MARKED: usize = 256;
const BITS_A_WORD: usize = u32::BITS as usize;
const MARK_WORDS: usize = MOVES_MARKED / BITS_A_WORD;

/// A move, by its place in the catalog, and an attack its buttons came out as.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct OtherOutcome {
    move_index: u16,
    attack: AttackStart,
}

/// The moves marked for a pair there was no room for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MarkedMoves {
    words: [u32; MARK_WORDS],
}

impl MarkedMoves {
    fn mark(&mut self, move_index: u16) {
        let place = move_index as usize % MOVES_MARKED;
        self.words[place / BITS_A_WORD] |= 1 << (place % BITS_A_WORD);
    }

    pub fn holds(&self, move_index: u16) -> bool {
        let place = move_index as usize % MOVES_MARKED;
        self.words[place / BITS_A_WORD] & (1 << (place % BITS_A_WORD)) != 0
    }
}

/// The pairs a computer player saw in this fight.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OtherOutcomes {
    seen: [OtherOutcome; OUTCOMES_KEPT],
    count: u8,
    marked: MarkedMoves,
}

impl Default for OtherOutcomes {
    fn default() -> Self {
        Self {
            seen: [OtherOutcome::default(); OUTCOMES_KEPT],
            count: 0,
            marked: MarkedMoves::default(),
        }
    }
}

impl OtherOutcomes {
    /// The buttons of the move at `move_index` were pressed, and `attack` came out.
    pub fn note(&mut self, move_index: u16, attack: AttackStart) {
        let pair = OtherOutcome { move_index, attack };
        if self.seen[..self.count as usize].contains(&pair) {
            return;
        }
        if (self.count as usize) < OUTCOMES_KEPT {
            self.seen[self.count as usize] = pair;
            self.count += 1;
        } else {
            self.marked.mark(move_index);
        }
    }

    /// The moves that rest with `rested` for what their buttons come out as. Worked out once
    /// a decision.
    pub fn resting_with(&self, rested: &Rested) -> RestedMoves {
        let mut moves = RestedMoves::NONE;
        for pair in &self.seen[..self.count as usize] {
            if rested.holds(pair.attack) {
                moves.indices[moves.count as usize] = pair.move_index;
                moves.count += 1;
            }
        }
        if rested.note().is_anything() {
            moves.marked = self.marked;
        }
        moves
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        for pair in &self.seen[..self.count as usize] {
            fold((pair.move_index as u32) << 1 | pair.attack.ranged as u32);
            fold(pair.attack.state as u32);
        }
        for word in self.marked.words {
            fold(word);
        }
    }
}

/// The moves that rest at one decision for what their buttons come out as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RestedMoves {
    indices: [u16; OUTCOMES_KEPT],
    count: u8,
    /// The moves that rest because anything does: the marked ones, when anything does.
    marked: MarkedMoves,
}

impl RestedMoves {
    pub const NONE: Self = Self {
        indices: [0; OUTCOMES_KEPT],
        count: 0,
        marked: MarkedMoves { words: [0; MARK_WORDS] },
    };

    pub fn holds(&self, move_index: u16) -> bool {
        self.indices[..self.count as usize].contains(&move_index) || self.marked.holds(move_index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recent_starts::{RecentStarts, RestRule};

    const PUNCH: AttackStart = AttackStart {
        state: 210,
        ranged: false,
    };
    const KICK: AttackStart = AttackStart {
        state: 240,
        ranged: false,
    };
    const THROW: u16 = 31;
    const UPPERCUT: u16 = 12;

    /// What rests after `attack` was started as often as one may be.
    fn resting(attack: AttackStart) -> Rested {
        let mut starts = RecentStarts::default();
        for tick in 0..RestRule::FAIR.most_starts as u32 {
            starts.note(attack, tick);
        }
        starts.rested(RestRule::FAIR.most_starts as u32, &RestRule::FAIR)
    }

    #[test]
    fn a_move_rests_with_the_attack_its_buttons_came_out_as() {
        let mut outcomes = OtherOutcomes::default();
        outcomes.note(THROW, PUNCH);
        let moves = outcomes.resting_with(&resting(PUNCH));
        assert!(moves.holds(THROW));
        assert!(!moves.holds(UPPERCUT));
        // While another attack rests it is free.
        assert!(!outcomes.resting_with(&resting(KICK)).holds(THROW));
        assert!(!outcomes.resting_with(&Rested::NOTHING).holds(THROW));
    }

    #[test]
    fn a_pair_is_never_forgotten_however_many_more_are_seen() {
        let mut outcomes = OtherOutcomes::default();
        outcomes.note(THROW, PUNCH);
        for other in 0..4 * OUTCOMES_KEPT as u16 {
            outcomes.note(100 + other, KICK);
        }
        assert!(outcomes.resting_with(&resting(PUNCH)).holds(THROW));
    }

    #[test]
    fn a_move_with_a_pair_there_was_no_room_for_rests_whenever_anything_does() {
        let mut outcomes = OtherOutcomes::default();
        for other in 0..OUTCOMES_KEPT as u16 {
            outcomes.note(100 + other, KICK);
        }
        outcomes.note(THROW, PUNCH);
        // The punch itself doesn't rest, and nothing says which attack the throw was seen
        // to come out as: it rests with whatever does.
        assert!(outcomes.resting_with(&resting(KICK)).holds(THROW));
        assert!(!outcomes.resting_with(&resting(KICK)).holds(UPPERCUT));
        assert!(!outcomes.resting_with(&Rested::NOTHING).holds(THROW));
    }

    #[test]
    fn the_same_pair_seen_again_takes_no_more_room() {
        let mut outcomes = OtherOutcomes::default();
        for _ in 0..4 * OUTCOMES_KEPT {
            outcomes.note(THROW, PUNCH);
        }
        assert_eq!(outcomes.count, 1);
    }
}
