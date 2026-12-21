//! [`HabitsOfPeople`]: what computer players have learned of the characters people play, kept
//! from one fight to the next.
//!
//! A computer player learns what its opponent does while it fights it
//! ([`OpponentHabits`]), and a fight ends with what it learned. Someone who goes on with the
//! same character, against the next opponent of a run or in the fight after this one, goes on
//! with the same habits: so what was learned of a character a person plays is kept here, and
//! the computer player that meets that character next starts from it.
//!
//! Only the habits are kept, by the character they were learned about. What a computer player
//! learned of its own moves, and of how its actions fared, stays in its fight. The habits are
//! handed to a fight before it starts, as the buttons and the seed are, and are part of what
//! the fight saves: a fight played again from the same start, or gone back in, is the same
//! fight. Nothing is written anywhere.

use crate::OpponentHabits;

use mugen_fight::MOST_ROOT_PLAYERS;

/// How many characters' habits are kept: as many as a fight has root players, which is room
/// for the people of a fight, or for the members of a team one of them plays in turns.
const MOST_CHARACTERS_KEPT: usize = MOST_ROOT_PLAYERS;

/// What computer players have learned of the characters people play: the habits of each
/// character, the one learned of last first.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HabitsOfPeople {
    habits: [Option<OpponentHabits>; MOST_CHARACTERS_KEPT],
}

impl HabitsOfPeople {
    /// What was learned of the character whose move catalog has `digest`, if anything was.
    pub fn of_character(&self, digest: u64) -> Option<OpponentHabits> {
        self.habits
            .iter()
            .flatten()
            .find(|habits| habits.digest() == digest)
            .copied()
    }

    /// Keeps `habits` as what is known of their character, in the place of what was known of
    /// it before. With no room left, what was learned longest ago goes.
    pub fn keep(&mut self, habits: OpponentHabits) {
        let known = self
            .habits
            .iter()
            .position(|kept| kept.is_some_and(|kept| kept.digest() == habits.digest()));
        let last = known.unwrap_or(MOST_CHARACTERS_KEPT - 1);
        self.habits.copy_within(0..last, 1);
        self.habits[0] = Some(habits);
    }

    /// Lets go of the habits of every character `is_played` says no to, by its catalog's
    /// digest: what was learned of a character nobody plays any more.
    pub fn only_of(&mut self, mut is_played: impl FnMut(u64) -> bool) {
        let mut kept = [None; MOST_CHARACTERS_KEPT];
        let played = self.habits.iter().flatten().filter(|habits| is_played(habits.digest()));
        for (place, habits) in kept.iter_mut().zip(played) {
            *place = Some(*habits);
        }
        self.habits = kept;
    }

    /// Whether nothing is known of anyone.
    pub fn is_empty(&self) -> bool {
        self.habits.iter().all(Option::is_none)
    }

    /// Folds what is known into numbers, for telling two fights apart. Nothing, while
    /// nothing is known of anyone.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        for habits in self.habits.iter().flatten() {
            habits.fold(&mut fold);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{BodySight, Commitment, TacticalContext};

    use super::*;

    /// Habits of the character with `digest`, seen to go low `lows` times.
    fn habits(digest: u64, lows: usize) -> OpponentHabits {
        let mut habits = OpponentHabits::of_character(digest);
        let near = TacticalContext::new(true, false, false);
        for _ in 0..lows {
            habits.watch(near, &BodySight::default(), Some(Commitment::Low), false);
        }
        habits
    }

    #[test]
    fn what_is_kept_of_a_character_is_found_by_its_digest() {
        let mut people = HabitsOfPeople::default();
        assert!(people.is_empty());
        assert_eq!(people.of_character(7), None);
        people.keep(habits(7, 3));
        people.keep(habits(9, 1));
        assert_eq!(people.of_character(7), Some(habits(7, 3)));
        assert_eq!(people.of_character(9), Some(habits(9, 1)));
        assert_eq!(people.of_character(8), None);
        assert!(!people.is_empty());
    }

    #[test]
    fn what_is_learned_of_a_character_again_takes_the_place_of_what_was_known() {
        let mut people = HabitsOfPeople::default();
        people.keep(habits(7, 3));
        people.keep(habits(9, 1));
        people.keep(habits(7, 5));
        assert_eq!(people.of_character(7), Some(habits(7, 5)));
        assert_eq!(people.of_character(9), Some(habits(9, 1)));
        assert_eq!(people.habits.iter().flatten().count(), 2);
    }

    #[test]
    fn with_no_room_left_what_was_learned_longest_ago_goes() {
        let mut people = HabitsOfPeople::default();
        for digest in 1..=MOST_CHARACTERS_KEPT as u64 + 1 {
            people.keep(habits(digest, 1));
        }
        assert_eq!(people.of_character(1), None);
        for digest in 2..=MOST_CHARACTERS_KEPT as u64 + 1 {
            assert_eq!(people.of_character(digest), Some(habits(digest, 1)));
        }
    }

    #[test]
    fn the_habits_of_a_character_nobody_plays_any_more_are_let_go() {
        let mut people = HabitsOfPeople::default();
        people.keep(habits(7, 3));
        people.keep(habits(9, 1));
        people.keep(habits(11, 2));
        people.only_of(|digest| digest != 9);
        assert_eq!(people.of_character(9), None);
        assert_eq!(people.of_character(7), Some(habits(7, 3)));
        assert_eq!(people.of_character(11), Some(habits(11, 2)));
        people.only_of(|_| false);
        assert!(people.is_empty());
    }
}
