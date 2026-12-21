//! [`PlayerNotes`]: what a computer player last decided, and what its last finished action
//! came to.
//!
//! They are for whoever keeps a record of how the computer played, such as a log of a match
//! someone played against it. No decision reads them, and they are in no checksum: they say
//! again what the player already did.

use crate::{EnemyBody, EnemyIdentity, Plan, RestedNote, TacticalContext};

/// The last decision of a computer player.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DecisionNote {
    /// The enemy it was made against: the one its player faced, or the one the move it cancels
    /// from was chosen against. Nobody, with no one to face.
    pub against: EnemyIdentity,
    /// The situation it was made in.
    pub context: TacticalContext,
    /// What it set about, after its hands slipped when they did.
    pub plan: Plan,
    /// The kind of action, as learning counts kinds.
    pub kind: u8,
    /// The level picked a runner-up.
    pub runner_up: bool,
    /// A player that doesn't learn would have ranked another candidate first.
    pub differs_from_unlearned: bool,
    /// Its hands slipped on a motion, and only its last frame went in, its buttons or its
    /// directions: what it set about is what that was taken for.
    pub slipped: bool,
    pub candidates_weighed: u8,
    /// The attacks that were no candidates, for having been started too often lately.
    pub rested: RestedNote,
    /// It wasn't setting about an attack just then, and defending didn't occur to it: what
    /// its level makes of it ([`Willingness`](crate::Willingness)).
    pub hesitated: bool,
    pub off_guard: bool,
    /// It was made while its player could do nothing
    /// ([`OwnSight::is_helpless`](crate::OwnSight::is_helpless)): being hit, lying down or
    /// thrown. Whatever it set about then changed nothing until control came back.
    pub helpless: bool,
    /// It was chosen for getting up: weighed while its player could do nothing, for when
    /// control came back, and set about as its player got up or was free again. Its
    /// expectations are of the opponent as it was seen when it was weighed.
    pub for_getting_up: bool,
}

/// What the last action a computer player finished came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OutcomeNote {
    /// The enemy the action was chosen against: what it took off that enemy is what it dealt.
    pub against: EnemyIdentity,
    /// The situation it was decided in, and its kind.
    pub context: TacticalContext,
    pub kind: u8,
    /// What it was expected to be worth, and what it was worth.
    pub expected: i32,
    pub came_to: i32,
    /// What it took off the opponent's life bar and what its player lost, in thousandths of
    /// a bar.
    pub dealt: i32,
    pub taken: i32,
}

/// The last decision and the last outcome of a computer player.
/// [`PlayerCounters`](crate::PlayerCounters) says when each is new: its `decisions` and its
/// `outcomes` go up.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PlayerNotes {
    pub decision: DecisionNote,
    pub outcome: OutcomeNote,
}

/// The body of an enemy a computer player read on a tick, late as its level reads, for whoever
/// traces what it decided from
/// ([`ComputerPlayer::read_late_of`](crate::ComputerPlayer::read_late_of)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReadLate {
    /// How many ticks before the tick it was read on the body was seen.
    pub ticks_ago: u32,
    pub body: EnemyBody,
}
