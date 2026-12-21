//! [`TeamProgress`]: how far a side's team has got through its members in a match, and the order
//! they fight in.

use mugen_input::{ButtonSet, PlayerButton};

use crate::MOST_TEAM_MEMBERS;

/// What holding forward turns the order of the members left by, as 1.1's documentation says:
/// "by one member forwards".
const FORWARD_TURN: usize = 1;
/// What holding up turns it by, when four are left: "by 2 members".
const UP_TURN: usize = 2;
/// How many members have to be left for up to turn the order.
const MEMBERS_LEFT_FOR_UP: usize = 4;
/// The fewest members left that have an order to turn.
const FEWEST_TO_TURN: usize = 2;
/// The side that faces right as a match starts, for which forward is right; the other faces left.
const SIDE_FACING_RIGHT: usize = 0;

/// Where a side's team is in a match: the order its members fight in, which of them fights now,
/// and those before it, which have been knocked out. A side that doesn't fight in turns has one
/// member, which fights the whole match. A plain value, which a rollback copies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TeamProgress {
    /// The members' indexes, in the order they fight. Past `count`, nothing.
    order: [usize; MOST_TEAM_MEMBERS],
    count: usize,
    /// Where the member fighting now is in `order`.
    fighting: usize,
    /// Survival's computer team, whose members take its seats in turn without end: the member
    /// is its seat, and one always waits.
    endless: bool,
}

impl TeamProgress {
    /// A team of `count` members, about to fight in the order they were picked.
    pub fn new(count: usize) -> Self {
        assert!(
            (1..=MOST_TEAM_MEMBERS).contains(&count),
            "from 1 to {MOST_TEAM_MEMBERS} members"
        );
        Self {
            order: std::array::from_fn(|index| index),
            count,
            fighting: 0,
            endless: false,
        }
    }

    /// An endless team of `seats`, its first member in the first.
    pub fn endless(seats: usize) -> Self {
        Self {
            endless: true,
            ..Self::new(seats)
        }
    }

    /// Every member's index, in the order they fight: those knocked out, the one fighting, then
    /// those waiting. It is the order as it was turned around, and stays so after the match.
    pub fn order(&self) -> &[usize] {
        &self.order[..self.count]
    }

    /// The index of the member fighting now.
    pub fn fighting_member(&self) -> usize {
        self.order[self.fighting]
    }

    /// The members knocked out so far, in the order they fought.
    pub fn knocked_out(&self) -> &[usize] {
        &self.order[..self.fighting]
    }

    /// The members still to fight after the one fighting now, in their order.
    pub fn waiting(&self) -> &[usize] {
        &self.order[self.fighting + 1..self.count]
    }

    /// How many members are left: the one fighting and those waiting.
    pub fn members_left(&self) -> usize {
        self.count - self.fighting
    }

    /// Whether a member waits to come in: always, for an endless team.
    pub fn has_next_member(&self) -> bool {
        self.endless || self.fighting + 1 < self.count
    }

    /// The next member comes in: the one fighting is out. An endless team's comes into the next
    /// seat, after the last the first.
    pub(crate) fn bring_in_next_member(&mut self) {
        assert!(self.has_next_member(), "a member waits to come in");
        self.fighting = if self.endless {
            (self.fighting + 1) % self.count
        } else {
            self.fighting + 1
        };
    }

    /// Turns the order of the members left as a person of `side` holding `held` does, as 1.1's
    /// documentation says: forward moves it by one member, back by one the other way, and up,
    /// with four left, by two. Forward and back are right and left for the first side and the
    /// other way round for the second. The member at the
    /// front of the turned order fights next. Whether a person may turn it is the caller's to
    /// say.
    ///
    /// Our own rule for several directions held, which nothing public describes: up wins where
    /// it turns the order, with four left; otherwise forward wins over back. It turns once.
    pub(crate) fn turn_order(&mut self, held: ButtonSet, side: usize) {
        let left = self.members_left();
        if left < FEWEST_TO_TURN || self.endless {
            return;
        }
        let relative = held.relative_to_facing(side != SIDE_FACING_RIGHT);
        let forward = if relative.contains(PlayerButton::Up) && left == MEMBERS_LEFT_FOR_UP {
            Some(UP_TURN)
        } else if relative.contains(PlayerButton::Right) {
            Some(FORWARD_TURN)
        } else if relative.contains(PlayerButton::Left) {
            Some(left - FORWARD_TURN)
        } else {
            None
        };
        if let Some(by) = forward {
            self.order[self.fighting..self.count].rotate_left(by);
        }
    }
}

/// The members in their order, and not what the places past them hold.
impl crate::StateDigest for TeamProgress {
    fn digest_into(&self, hasher: &mut crate::StateHasher) {
        let Self {
            order: _,
            count: _,
            fighting,
            endless,
        } = self;
        self.order().digest_into(hasher);
        fighting.digest_into(hasher);
        endless.digest_into(hasher);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(buttons: &[PlayerButton]) -> ButtonSet {
        buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button))
    }

    #[test]
    fn members_fight_in_the_order_they_were_picked() {
        let mut progress = TeamProgress::new(3);
        assert_eq!(progress.fighting_member(), 0);
        assert_eq!(progress.waiting(), [1, 2]);
        progress.bring_in_next_member();
        assert_eq!(progress.fighting_member(), 1);
        assert_eq!(progress.knocked_out(), [0]);
        assert_eq!(progress.members_left(), 2);
        progress.bring_in_next_member();
        assert!(!progress.has_next_member());
        assert_eq!(progress.order(), [0, 1, 2]);
    }

    #[test]
    fn forward_turns_the_order_by_one_and_back_the_other_way() {
        let mut progress = TeamProgress::new(3);
        progress.turn_order(held(&[PlayerButton::Right]), 0);
        assert_eq!(progress.order(), [1, 2, 0], "the second fights first");
        let mut progress = TeamProgress::new(3);
        progress.turn_order(held(&[PlayerButton::Left]), 0);
        assert_eq!(progress.order(), [2, 0, 1], "the last fights first");
    }

    #[test]
    fn the_second_side_faces_the_other_way() {
        let mut progress = TeamProgress::new(3);
        progress.turn_order(held(&[PlayerButton::Left]), 1);
        assert_eq!(progress.order(), [1, 2, 0]);
        let mut progress = TeamProgress::new(3);
        progress.turn_order(held(&[PlayerButton::Left, PlayerButton::Right]), 1);
        assert_eq!(progress.order(), [1, 2, 0], "forward wins over back");
        let mut progress = TeamProgress::new(3);
        progress.turn_order(held(&[PlayerButton::Left, PlayerButton::Right]), 0);
        assert_eq!(progress.order(), [1, 2, 0], "forward wins on the first side too");
    }

    #[test]
    fn up_turns_four_by_two_and_fewer_not_at_all() {
        let mut progress = TeamProgress::new(4);
        progress.turn_order(held(&[PlayerButton::Up]), 0);
        assert_eq!(progress.order(), [2, 3, 0, 1]);
        let mut progress = TeamProgress::new(4);
        progress.turn_order(held(&[PlayerButton::Up, PlayerButton::Left]), 0);
        assert_eq!(progress.order(), [2, 3, 0, 1], "up wins over a direction held with it");
        let mut progress = TeamProgress::new(3);
        progress.turn_order(held(&[PlayerButton::Up, PlayerButton::Left]), 0);
        assert_eq!(progress.order(), [2, 0, 1], "with three left, up leaves it to back");
        let mut progress = TeamProgress::new(3);
        progress.turn_order(held(&[PlayerButton::Up]), 0);
        assert_eq!(progress.order(), [0, 1, 2]);
    }

    #[test]
    fn only_the_members_left_turn() {
        let mut progress = TeamProgress::new(4);
        progress.bring_in_next_member();
        progress.turn_order(held(&[PlayerButton::Right]), 0);
        assert_eq!(progress.order(), [0, 2, 3, 1]);
        assert_eq!(progress.fighting_member(), 2);
        progress.bring_in_next_member();
        progress.bring_in_next_member();
        progress.turn_order(held(&[PlayerButton::Right]), 0);
        assert_eq!(progress.order(), [0, 2, 3, 1], "one left has nothing to turn");
    }

    #[test]
    fn an_endless_team_goes_round_its_seats() {
        let mut progress = TeamProgress::endless(3);
        let seats: Vec<usize> = (0..5)
            .map(|_| {
                progress.bring_in_next_member();
                progress.fighting_member()
            })
            .collect();
        assert_eq!(seats, [1, 2, 0, 1, 2]);
        assert!(progress.has_next_member());
    }
}
