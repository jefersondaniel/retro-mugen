//! What a rehearsal measured of a character's jump-ins: each air move pressed on a plain forward
//! jump at a few ticks of it, and its idle crouch and the body it stands ready in. No part of the
//! digest. A computer player reckons a jump-in from it ([`crate::MoveCatalog::jump_ins`]).
//!
//! Every tick is counted on one clock, the press clock: the updates since the first update its
//! player is seen in the air, 0 being that one; the first update its hands can press on in the air
//! is 1. An option's press tick is the update on that clock
//! on which the first frame of the move's recipe was given to the game, by the same hands a
//! computer player presses with. Every place is counted from where its player took off, facing
//! toward where it jumped: forward positive, up negative, as a catalog's reach is.

/// How many air moves of a catalog are rehearsed this way, in the catalog's order: a budget, so
/// that every host rehearses the same moves; the rest are counted as not rehearsed.
pub const MOST_JUMP_IN_MOVES: usize = 12;
/// How many press ticks of one jump each move is tried at: the usual one and up to three later ones.
pub const MOST_PRESS_OPTIONS: usize = 4;
/// How many ticks of an attack's boxes are kept from its first active tick, gaps counted: past
/// that, the option is incomplete.
pub const MOST_TIMELINE_TICKS: i32 = 20;
/// How many ticks before touchdown the last later press must still have its first active tick.
pub const LEAST_ACTIVE_BEFORE_TOUCHDOWN: i32 = 2;

/// One box, as the measurement keeps it: forward is positive, up negative, counted from where its
/// player took off and facing toward where it jumped.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct KeptBox {
    pub back: i16,
    pub front: i16,
    pub top: i16,
    pub bottom: i16,
}

impl KeptBox {
    /// The box around both.
    pub fn around(self, other: KeptBox) -> KeptBox {
        KeptBox {
            back: self.back.min(other.back),
            front: self.front.max(other.front),
            top: self.top.min(other.top),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// One tick on which the attack could hit: an attack definition was active and its player showed
/// attack boxes. Ticks on which it couldn't are kept as gaps: they have no record.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ActiveTick {
    /// On the press clock.
    pub tick: i16,
    /// Where its boxes are among the move's kept boxes, and how many.
    pub first_box: u16,
    pub box_count: u8,
    /// Where its player's axis was, forward of where it took off.
    pub forward: i16,
}

/// What became of one option.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum OptionStatus {
    /// Measured whole: offered.
    Complete,
    /// Its active ticks went on past [`MOST_TIMELINE_TICKS`], or it never came down: not offered
    /// as measured; the reckoning from the jump's arc stands for it.
    #[default]
    Incomplete,
    /// Its move's state wasn't entered: not offered.
    DidNotComeOut,
    /// Its state was entered and nothing of it could hit before touchdown: not offered.
    NeverHits,
    /// Its player was stopped by the edge of the room or touched the other player: not offered.
    LeftTheBounds,
}

impl OptionStatus {
    pub fn code(self) -> char {
        match self {
            Self::Complete => 'C',
            Self::Incomplete => 'I',
            Self::DidNotComeOut => 'D',
            Self::NeverHits => 'N',
            Self::LeftTheBounds => 'B',
        }
    }
}

/// One move pressed at one tick of a forward jump.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PressOption {
    /// The press tick asked of the hands, and the one the first frame actually went in on.
    pub asked: i16,
    pub pressed: i16,
    pub status: OptionStatus,
    /// The update its state was entered on, its first and last active ticks, touchdown, and the
    /// first update after touchdown read with control: all on the press clock. `-1` for never.
    pub came_out: i16,
    pub first_active: i16,
    pub last_active: i16,
    pub touchdown: i16,
    pub control: i16,
    /// The state it landed in.
    pub landing_state: i32,
    /// Where its player came down, forward of where it took off.
    pub landed_forward: i16,
    /// Its active ticks among the move's kept ticks, in order.
    pub first_tick: u16,
    pub tick_count: u16,
}

/// One air move's options.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct JumpInMove {
    pub move_index: u16,
    /// Updates from the jump's first held button until its player is first seen in the air.
    pub take_off: i16,
    pub options: Vec<PressOption>,
    pub ticks: Vec<ActiveTick>,
    pub boxes: Vec<KeptBox>,
}

impl JumpInMove {
    pub fn ticks_of(&self, option: &PressOption) -> &[ActiveTick] {
        &self.ticks[option.first_tick as usize..(option.first_tick + option.tick_count) as usize]
    }

    pub fn boxes_of(&self, tick: &ActiveTick) -> &[KeptBox] {
        &self.boxes[tick.first_box as usize..tick.first_box as usize + tick.box_count as usize]
    }

    /// The option asked to press on `tick`.
    pub fn option_at(&self, tick: i16) -> Option<&PressOption> {
        self.options.iter().find(|option| option.asked == tick)
    }
}

/// The body of the character's idle crouch: its hurt boxes, counted from its axis, facing right,
/// up negative. Witnessed in one setup: down held from standing ready, watched for
/// [`CROUCH_WATCH_TICKS`] after it first crouches with control, every tick the same.
pub const CROUCH_WATCH_TICKS: i32 = 30;

#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CrouchProfile {
    pub state: i32,
    pub boxes: Vec<KeptBox>,
}

/// All of it.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct JumpInFacts {
    pub rehearsed: bool,
    pub moves: Vec<JumpInMove>,
    /// Air moves made from a plain jump past the budget: not rehearsed.
    pub left_out: u16,
    /// `None` where no idle crouch was witnessed, or its boxes changed while it was watched.
    pub crouch: Option<CrouchProfile>,
    /// Why there is no crouch profile: 0 there is one, 1 never crouched with control, 2 its boxes
    /// changed, 3 it showed no body.
    pub crouch_missing: u8,
    pub player_ticks: u32,
    pub runs: u32,
    /// Moves whose usual press, asked again of the timed hands, didn't come to the same press or
    /// the same active ticks: should be none.
    pub timed_mismatches: u16,
    /// How the plain forward jump the moves were rehearsed on leaves the
    /// ground from standing ready, and from walking forward; whether the walk's take-off is the
    /// same one ([`Launch::matches`]); and the moves' own runs whose take-off wasn't the standing
    /// one (should be none).
    pub stand_launch: Option<Launch>,
    pub walk_launch: Option<Launch>,
    pub walk_matches: bool,
    pub launch_mismatches: u16,
    /// The body it stands ready in, its hurt boxes as the crouch profile
    /// keeps them: what an opponent lying down is taken to be once it is up.
    pub stand: Option<CrouchProfile>,
    /// The same air moves rehearsed again from each other launch
    /// the rehearsal could make (walking forward; just out of a run, where the character has one),
    /// each from where that launch asks for the jump. `moves` above are the standing launch's.
    pub launched: Vec<LaunchedJumpIns>,
}

/// Which launch a jump-in was rehearsed from.
pub mod launch_kind {
    /// From standing ready, about still: the launch `JumpInFacts::moves` were rehearsed on.
    pub const STANDING: u8 = 1;
    /// After walking forward for a while, at the walk's pace.
    pub const WALKING: u8 = 2;
    /// On the first update its player is back in the state it stands ready in after a run forward
    /// was let go, still sliding from it.
    pub const AFTER_A_RUN: u8 = 3;
}

/// The jump-ins rehearsed from one launch other than standing:
/// the plain jump from it and every move pressed on that jump, as the standing ones are.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LaunchedJumpIns {
    /// A [`launch_kind`].
    pub kind: u8,
    pub launch: Launch,
    pub moves: Vec<JumpInMove>,
    /// The moves' own runs whose take-off wasn't this launch's plain jump: should be none.
    pub launch_mismatches: u16,
}

/// How a jump left the ground, seen on the first update its player is in
/// the air.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Launch {
    /// The state its player was in on the update its jump was asked for, and its speed forward
    /// then, in sixteenths of a game unit a tick.
    pub from_state: i32,
    pub from_speed: i16,
    /// The state of the first update in the air, the speed forward and down then (sixteenths;
    /// up is negative), its height (game units, up negative), and how far forward of where the
    /// jump was asked its player is.
    pub state: i32,
    pub speed_forward: i16,
    pub speed_down: i16,
    pub height: i16,
    pub forward: i16,
    /// Updates from the jump's first held button until its player is first seen in the air.
    pub take_off: i16,
}

/// How far two launches' forward and down speeds may differ, in sixteenths of a game unit a tick,
/// and still be one take-off: two sixteenths over a jump of forty ticks are five game units, half
/// the margin a reach is given.
pub const LAUNCH_SPEED_TOLERANCE: i16 = 2;
/// How far two launches' places may differ, in game units, and still be one take-off: half the
/// margin a reach is given.
pub const LAUNCH_PLACE_TOLERANCE: i16 = 5;

impl Launch {
    /// Whether `other` leaves the ground as this does: the same state in the air, on the same
    /// update, at speeds and a place within the tolerances.
    pub fn matches(&self, other: &Launch) -> bool {
        self.state == other.state
            && self.take_off == other.take_off
            && (self.speed_forward - other.speed_forward).abs() <= LAUNCH_SPEED_TOLERANCE
            && (self.speed_down - other.speed_down).abs() <= LAUNCH_SPEED_TOLERANCE
            && (self.height - other.height).abs() <= LAUNCH_PLACE_TOLERANCE
            && (self.forward - other.forward).abs() <= LAUNCH_PLACE_TOLERANCE
    }
}

impl JumpInFacts {
    pub fn of_move(&self, index: u16) -> Option<&JumpInMove> {
        self.moves.iter().find(|kept| kept.move_index == index)
    }

    /// The move at `index` as rehearsed from the launch `kind`.
    pub fn of_move_from(&self, kind: u8, index: u16) -> Option<&JumpInMove> {
        if kind == launch_kind::STANDING {
            return self.of_move(index);
        }
        self.launched
            .iter()
            .find(|launched| launched.kind == kind)
            .and_then(|launched| launched.moves.iter().find(|kept| kept.move_index == index))
    }

    /// The launch `kind` was rehearsed from, where it was.
    pub fn launched_from(&self, kind: u8) -> Option<&LaunchedJumpIns> {
        self.launched.iter().find(|launched| launched.kind == kind)
    }

    /// The bytes it keeps, as laid out: what it costs the shared character data.
    pub fn bytes(&self) -> usize {
        let of_moves = |moves: &[JumpInMove]| -> usize {
            moves
                .iter()
                .map(|kept| {
                    std::mem::size_of::<JumpInMove>()
                        + kept.options.len() * std::mem::size_of::<PressOption>()
                        + kept.ticks.len() * std::mem::size_of::<ActiveTick>()
                        + kept.boxes.len() * std::mem::size_of::<KeptBox>()
                })
                .sum()
        };
        let launched: usize = self
            .launched
            .iter()
            .map(|launched| std::mem::size_of::<LaunchedJumpIns>() + of_moves(&launched.moves))
            .sum();
        let moves = of_moves(&self.moves) + launched;
        let crouch = self.crouch.as_ref().map_or(0, |crouch| {
            std::mem::size_of::<CrouchProfile>() + crouch.boxes.len() * std::mem::size_of::<KeptBox>()
        });
        std::mem::size_of::<Self>() + moves + crouch
    }

    /// A hash of everything measured, the same on every host: what tells a harness's facts from a
    /// game's for whoever checks they agree.
    pub fn checksum(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = crate::stable_hasher::StableHasher::default();
        self.hash(&mut hasher);
        hasher.finish()
    }

    /// How many moves were rehearsed as jump-ins, and how many of
    /// their options were measured whole.
    /// Of the standing launch only, as before; [`Self::launched`] has its own.
    pub fn measured_counts(&self) -> (usize, usize) {
        measured_counts_of(&self.moves)
    }
}

/// How many of `moves` there are, and how many of their options
/// were measured whole.
pub fn measured_counts_of(moves: &[JumpInMove]) -> (usize, usize) {
    let complete = moves
        .iter()
        .flat_map(|kept| &kept.options)
        .filter(|option| option.status == OptionStatus::Complete)
        .count();
    (moves.len(), complete)
}
