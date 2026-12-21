//! [`Action`]: what a computer player can decide to do, and [`Plan`]: how it sets about it,
//! with the moves it means to follow its move with ([`FollowUps`]).

use mugen_characters::{MoveCatalog, MoveRole};

use crate::contact::ContactGuess;

/// Something to do. The plain ones every character has; a move is one of its catalog's.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Action {
    /// Hold nothing.
    #[default]
    Wait,
    /// Hold back: guard standing when attacked, walk back when not.
    GuardBack,
    /// Hold down and back: guard crouching, and stay put.
    GuardLow,
    WalkForward,
    JumpForward,
    JumpBack,
    JumpUp,
    /// The move at this place in its character's catalog.
    Move(u16),
}

/// How many plain actions there are.
const PLAIN_ACTIONS: usize = 7;
/// A player steering in a mode that rests off the floor keeps this far above it, in game
/// units: nearer, a flight lands, which ends it.
pub(crate) const STEER_CLEARANCE: i32 = 24;

impl Action {
    /// How many kinds of action there are: each plain one, and each role a move has.
    pub const KINDS: usize = PLAIN_ACTIONS + MoveRole::COUNT;

    /// Its kind, which is what learning about one action shares with others like it.
    pub fn kind(self, catalog: &MoveCatalog) -> usize {
        match self {
            Action::Wait => 0,
            Action::GuardBack => 1,
            Action::GuardLow => 2,
            Action::WalkForward => 3,
            Action::JumpForward => 4,
            Action::JumpBack => 5,
            Action::JumpUp => 6,
            Action::Move(index) => {
                let role = catalog
                    .moves()
                    .get(index as usize)
                    .map_or(MoveRole::Utility, |profile| profile.role);
                PLAIN_ACTIONS + role.index()
            }
        }
    }

    /// A number for it that orders actions the same everywhere: plain ones first, then moves in
    /// the order of their catalog.
    pub const fn order(self) -> u32 {
        match self {
            Action::Wait => 0,
            Action::GuardBack => 1,
            Action::GuardLow => 2,
            Action::WalkForward => 3,
            Action::JumpForward => 4,
            Action::JumpBack => 5,
            Action::JumpUp => 6,
            Action::Move(index) => PLAIN_ACTIONS as u32 + index as u32,
        }
    }

    pub const fn is_move(self) -> bool {
        matches!(self, Action::Move(_))
    }

    /// Whether it is a guard, standing or crouching.
    pub const fn is_guard(self) -> bool {
        matches!(self, Action::GuardBack | Action::GuardLow)
    }
}

/// What has to be so before a move's buttons are pressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Preparation {
    /// Nothing: it is pressed from where its player is.
    #[default]
    None,
    /// Crouch first.
    Crouch,
    /// Jump at the opponent, and press on the way down.
    JumpIn,
    /// It follows the move its player is in: press now.
    Cancel,
    /// Leave the ground, and press as soon as its player is up and free: how a move that is
    /// made in the air and enters a mode is set about from the ground.
    TakeOff,
    /// It is made from the mode its player is in: press from there, whether or not the mode
    /// gives control.
    FromMode,
    /// The same, after steering there with held directions, in a mode they move its player
    /// in: until the opponent is this near, axis to axis, and its player's feet are this
    /// high above the floor, in game units.
    SteerTo { within: i32, height: i32 },
}

impl Preparation {
    /// Whether what it prepares is made from a mode its player is in.
    pub const fn is_from_a_mode(self) -> bool {
        matches!(self, Self::FromMode | Self::SteerTo { .. })
    }

    /// Numbers for it, for telling two computer players apart: which it is, in the order
    /// they are listed, and where it steers to when it does.
    pub fn fold(self, mut fold: impl FnMut(u32)) {
        match self {
            Self::None => fold(0),
            Self::Crouch => fold(1),
            Self::JumpIn => fold(2),
            Self::Cancel => fold(3),
            Self::TakeOff => fold(4),
            Self::FromMode => fold(5),
            Self::SteerTo { within, height } => {
                fold(6);
                fold(within as u32);
                fold(height as u32);
            }
        }
    }
}

/// How many moves at most a plan says beforehand that it follows its move with: as many as
/// the hardest level cancels.
pub const MOST_FOLLOW_UPS: usize = 3;

/// One move a plan follows its move with, said when the plan was made.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FollowUp {
    /// The move, by its place in its character's catalog.
    pub index: u16,
    /// The tick of the state of the move before it on which its buttons begin, counted from
    /// when that state began: worked out from when the catalog says that move can first
    /// touch, and from how long these buttons take.
    pub begins_at: u8,
    /// Its buttons are a motion, which hands can get wrong.
    pub is_a_motion: bool,
}

/// The moves a plan follows its move with, in their order: a string, as someone presses one
/// they know. They are chosen with the plan, before its move has touched anything, each with
/// the tick its buttons begin on, and the buttons go in on those ticks whether the move
/// before hit, was guarded or missed. What comes of them is the fight's to say, by the
/// character's own commands and triggers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FollowUps {
    moves: [FollowUp; MOST_FOLLOW_UPS],
    count: u8,
}

impl FollowUps {
    /// How many moves follow.
    pub const fn len(&self) -> usize {
        self.count as usize
    }

    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The move at `place` of the string, the first follow-up being at 0.
    pub fn get(&self, place: usize) -> Option<FollowUp> {
        self.as_slice().get(place).copied()
    }

    pub fn as_slice(&self) -> &[FollowUp] {
        &self.moves[..self.count as usize]
    }

    /// Adds `follow_up` after the others. Says whether there was room.
    pub fn push(&mut self, follow_up: FollowUp) -> bool {
        let Some(room) = self.moves.get_mut(self.count as usize) else {
            return false;
        };
        *room = follow_up;
        self.count += 1;
        true
    }

    /// Leaves the first `count` of them.
    pub fn cut_to(&mut self, count: usize) {
        self.count = self.count.min(count as u8);
        for dropped in &mut self.moves[self.count as usize..] {
            *dropped = FollowUp::default();
        }
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.count as u32);
        for follow_up in self.as_slice() {
            fold((follow_up.index as u32) << 16 | (follow_up.begins_at as u32) << 8 | follow_up.is_a_motion as u32);
        }
    }
}

/// An action and how to set about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Plan {
    pub action: Action,
    pub preparation: Preparation,
    /// The moves that follow its move, when it is one that others follow by plan.
    pub string: FollowUps,
    /// What it was expected to be worth when it was chosen.
    pub expected: i32,
    /// How much of that is what setting about its move has come to in this fight
    /// ([`MoveExperience::correction`](crate::MoveExperience::correction)). 0 for a plain
    /// action.
    pub from_experience: i32,
    /// What was guessed of whether its move would touch, for a move that hits.
    pub contact: ContactGuess,
    /// For a jump-in pressed on a chosen tick of its jump, that tick on the press
    /// clock (the first update its hands can press on in the air is 1); 0 for the usual press, on
    /// the way down. Only the jump-in rehearsal asks for one.
    pub press_at: u8,
    /// Its move was priced as a finisher of the window seen: what it comes to is learned of
    /// nothing.
    pub finishing: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn follow_up(index: u16) -> FollowUp {
        FollowUp {
            index,
            begins_at: index as u8 + 3,
            is_a_motion: index % 2 == 1,
        }
    }

    #[test]
    fn a_string_holds_its_moves_in_order_as_many_as_there_is_room_for() {
        let mut string = FollowUps::default();
        assert!(string.is_empty());
        assert_eq!(string.get(0), None);
        for index in 0..MOST_FOLLOW_UPS as u16 {
            assert!(string.push(follow_up(index)));
        }
        assert!(!string.push(follow_up(9)), "no room for one more");
        assert_eq!(string.len(), MOST_FOLLOW_UPS);
        assert_eq!(string.get(1), Some(follow_up(1)));
        assert_eq!(string.get(MOST_FOLLOW_UPS), None);
    }

    #[test]
    fn a_string_cut_short_is_the_same_as_one_that_was_never_longer() {
        let mut long = FollowUps::default();
        let mut short = FollowUps::default();
        for index in 0..MOST_FOLLOW_UPS as u16 {
            long.push(follow_up(index));
        }
        short.push(follow_up(0));
        long.cut_to(1);
        assert_eq!(long, short);
        let folded = |string: &FollowUps| {
            let mut sum = Vec::new();
            string.fold(|value| sum.push(value));
            sum
        };
        assert_eq!(folded(&long), folded(&short));
        // Cutting to more than it holds changes nothing.
        long.cut_to(MOST_FOLLOW_UPS);
        assert_eq!(long, short);
        long.cut_to(0);
        assert_eq!(long, FollowUps::default());
    }
}
