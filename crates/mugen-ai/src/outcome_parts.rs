//! [`OutcomeParts`]: what some ticks of a fight came to for a player, and what that is worth
//! in the units the planner scores in.
//!
//! A computer player sums up each action it carried out this way, to learn how far off its
//! expectation was. Whoever measures the planner from outside sums up what a candidate came to
//! the same way, so that the two are held against the same expectation.

/// What each part weighs: a thousandth of a life bar taken from the opponent, a thousandth
/// lost, and a tick spent in a move that had touched nothing. As in the planner.
const DEALT_WEIGHT: i32 = 8;
const TAKEN_WEIGHT: i32 = 10;
const OPEN_TICK_WEIGHT: i32 = 2;
/// How much power is worth one point of score.
const POWER_PER_POINT: i32 = 50;
/// How many game units nearer the range a player wants is worth one point, and how far where
/// it stands can weigh, either way.
const SPACE_UNITS_PER_POINT: i32 = 2;
const MOST_SPACE_VALUE: i32 = 32;

/// What some ticks came to for a player.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OutcomeParts {
    /// What the opponent lost and what the player lost, in thousandths of a life bar.
    pub dealt: i32,
    pub taken: i32,
    /// Ticks spent in a move that had touched nothing.
    pub open_ticks: i32,
    pub power_spent: i32,
    /// How much better the player stands at the end than at the start, as
    /// [`standing_worth`](Self::standing_worth) counts it.
    pub standing_gained: i32,
}

impl OutcomeParts {
    /// What it is worth, in the planner's score.
    pub fn worth(&self) -> i32 {
        let standing = self.standing_gained.clamp(-MOST_SPACE_VALUE, MOST_SPACE_VALUE);
        DEALT_WEIGHT * self.dealt
            - TAKEN_WEIGHT * self.taken
            - self.power_spent / POWER_PER_POINT
            - OPEN_TICK_WEIGHT * self.open_ticks
            + standing
    }

    /// How well a player stands with the opponent `gap` game units away, axis to axis, when it
    /// wants it `wanted` away: the nearer that, the better.
    pub fn standing_worth(gap: i32, wanted: i32) -> i32 {
        -(gap - wanted).abs() / SPACE_UNITS_PER_POINT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn life_taken_counts_for_a_little_less_than_life_lost() {
        let trade = OutcomeParts {
            dealt: 50,
            taken: 50,
            ..OutcomeParts::default()
        };
        assert!(trade.worth() < 0);
    }

    #[test]
    fn where_a_player_stands_weighs_only_so_much() {
        let far = OutcomeParts {
            standing_gained: OutcomeParts::standing_worth(0, 0) - OutcomeParts::standing_worth(400, 0),
            ..OutcomeParts::default()
        };
        assert_eq!(far.worth(), MOST_SPACE_VALUE);
    }
}
