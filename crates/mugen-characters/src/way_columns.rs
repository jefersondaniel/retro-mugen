//! What the ways of each move of a catalog ask at the least, one column a property, each a
//! plain array of small numbers by the move's place ([`WayColumns`]).
//!
//! A decision asks of every move of its player's catalog whether a way of it can be made from
//! where the player is, and on a character of hundreds of moves most can't: they follow a move
//! the player isn't in, or ask for more power than it has. The columns say so for a move
//! without its ways being read, as long as what they say only ever rules out a move none of
//! whose ways can be made from there. They are laid out for a reader that takes sixteen moves
//! at a time ([`COLUMN_RUN`]), as one comparison of a column with one number a property can.
//!
//! Worked out from the ways once the catalog's moves are all laid out, and again when a
//! rehearsal adds moves, so no part of the digest: the ways are.

use mugen_expressions::StateType;

use crate::{MoveCatalog, MoveWay};

/// How many moves a column is laid out in runs of: each column holds a whole number of runs,
/// those past the last move asking what nobody has, so that a reader may take any run whole.
pub const COLUMN_RUN: usize = 16;

/// Bits of [`WayColumns::kinds`]: what kinds of ways a move has.
pub mod way_kinds {
    /// A way that asks for a state to be made from, or for a move to have touched first: one
    /// that follows a move.
    pub const FOLLOWS_A_MOVE: u8 = 1 << 0;
    /// A way that follows a move and can be made in the air.
    pub const FOLLOWS_A_MOVE_IN_THE_AIR: u8 = 1 << 1;
    /// A way that follows no move and doesn't ask for no control.
    pub const PRESSED_WITH_CONTROL: u8 = 1 << 2;
    /// A way of those that can be made in the air.
    pub const PRESSED_WITH_CONTROL_IN_THE_AIR: u8 = 1 << 3;
}

/// What any way of each move asks at the least, by the move's place, in runs of
/// [`COLUMN_RUN`].
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WayColumns {
    /// The least power any of its ways asks. [`i32::MAX`] for a move with none.
    pub least_power: Vec<i32>,
    /// The lowest and the highest state any of its ways asks to be made from: none is made
    /// from a state outside them. [`i32::MIN`] and [`i32::MAX`] where one of its ways asks for
    /// no state.
    pub lowest_state: Vec<i32>,
    pub highest_state: Vec<i32>,
    /// What kinds of ways it has, one bit a kind ([`way_kinds`]). None for a move with no way.
    pub kinds: Vec<u8>,
}

/// One question to every column: whether a move has a way that asks no more power than
/// `power`, may be made from `state`, and is of one of the kinds `kinds`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WayQuestion {
    pub power: i32,
    pub state: i32,
    pub kinds: u8,
}

impl WayColumns {
    /// The columns of the ways of `catalog`'s moves.
    pub(crate) fn of(catalog: &MoveCatalog) -> Self {
        let moves = catalog.moves();
        let laid_out = moves.len().div_ceil(COLUMN_RUN) * COLUMN_RUN;
        let mut columns = Self {
            least_power: vec![i32::MAX; laid_out],
            lowest_state: vec![i32::MAX; laid_out],
            highest_state: vec![i32::MIN; laid_out],
            kinds: vec![0; laid_out],
        };
        for (place, profile) in moves.iter().enumerate() {
            for way in catalog.ways_of(profile) {
                columns.least_power[place] = columns.least_power[place].min(way.least_power);
                let (lowest, highest) = states_made_from(catalog, way);
                columns.lowest_state[place] = columns.lowest_state[place].min(lowest);
                columns.highest_state[place] = columns.highest_state[place].max(highest);
                columns.kinds[place] |= kinds_of(way);
            }
        }
        columns
    }

    /// Which of the [`COLUMN_RUN`] moves from the one at `first`, a multiple of it, may have a
    /// way `question` asks for, a bit each by its place from `first`. Every bit where the
    /// columns don't reach that far: they rule nothing out there.
    pub fn may_have(&self, question: &WayQuestion, first: usize) -> u16 {
        let end = first + COLUMN_RUN;
        let (Some(least_power), Some(lowest_state), Some(highest_state), Some(kinds)) = (
            self.least_power.get(first..end),
            self.lowest_state.get(first..end),
            self.highest_state.get(first..end),
            self.kinds.get(first..end),
        ) else {
            return u16::MAX;
        };
        let mut may = 0;
        for lane in 0..COLUMN_RUN {
            let holds = least_power[lane] <= question.power
                && lowest_state[lane] <= question.state
                && question.state <= highest_state[lane]
                && kinds[lane] & question.kinds != 0;
            may |= (holds as u16) << lane;
        }
        may
    }
}

/// The lowest and highest state `way` may be made from, as the states it asks to be in say;
/// any state where it asks for none.
fn states_made_from(catalog: &MoveCatalog, way: &MoveWay) -> (i32, i32) {
    let first = way.first_range as usize;
    let allowed = &catalog.ranges[first..first + way.allowed_count as usize];
    if allowed.is_empty() {
        return (i32::MIN, i32::MAX);
    }
    let lowest = allowed.iter().map(|range| range.low).min().unwrap_or(i32::MIN);
    let highest = allowed.iter().map(|range| range.high).max().unwrap_or(i32::MAX);
    (lowest, highest)
}

/// What kinds of way `way` is, as bits of [`way_kinds`].
fn kinds_of(way: &MoveWay) -> u8 {
    let in_the_air = way.state_types.contains(StateType::Air);
    let follows = way.allowed_count > 0 || way.after_contact;
    if follows {
        way_kinds::FOLLOWS_A_MOVE
            | if in_the_air {
                way_kinds::FOLLOWS_A_MOVE_IN_THE_AIR
            } else {
                0
            }
    } else if way.control != Some(false) {
        way_kinds::PRESSED_WITH_CONTROL
            | if in_the_air {
                way_kinds::PRESSED_WITH_CONTROL_IN_THE_AIR
            } else {
                0
            }
    } else {
        0
    }
}
