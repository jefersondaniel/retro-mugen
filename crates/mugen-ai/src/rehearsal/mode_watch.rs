//! [`ModeWatch`]: what a move that hits nothing left its player in, watched with nothing held.
//!
//! Most such moves are over and leave their player as they found it: standing free, with the
//! variables it had. One that doesn't may have left it in a mode ([`MoveMode`]): in a state it
//! stays in, as a character that flies does, or standing free with a variable changed, as one
//! that transformed does. Which it is, is only a candidate here: a pose and a counter look the
//! same until something is tried in them.
//!
//! [`MoveMode`]: mugen_characters::MoveMode

use mugen_characters::ModeSign;
use mugen_expressions::{cell, MoveType};

use mugen_expressions::FLOAT_VARIABLE_COUNT;
use mugen_fight::Player;

/// How long a player that isn't back where it stood is watched, with nothing held, before
/// the state it is in counts as one it stays in. Longer than a fall from a jump.
const MODE_WATCH_TICKS: i32 = 120;
/// For how many ticks on end it has to have been in that one state by then, and for how many
/// ticks a variable has to have stayed changed on a player standing free again.
const MODE_SETTLE_TICKS: i32 = 60;

/// The variables of a player that change by themselves while it stands and does nothing: a bit
/// for each. Timers and counters, which tell no mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Restless {
    variables: u64,
    float_variables: u64,
}

impl Restless {
    /// Takes in `me`, some ticks after it stood as `start` does, having done nothing since:
    /// what differs changes by itself.
    pub fn watch(&mut self, me: &Player, start: &Player) {
        for index in 0..cell::VARIABLE_COUNT {
            let at = cell::FIRST_VARIABLE + index;
            self.variables |= ((me.cells[at] != start.cells[at]) as u64) << index;
        }
        for index in 0..FLOAT_VARIABLE_COUNT {
            let differs = me.float_variables[index].to_bits() != start.float_variables[index].to_bits();
            self.float_variables |= (differs as u64) << index;
        }
    }

    /// Takes `sign` as telling no mode from here on: a variable that a move changed for good
    /// and that changed nothing else.
    pub fn dismiss(&mut self, sign: &ModeSign) {
        match *sign {
            ModeSign::Variable { index, .. } => self.variables |= 1 << index,
            ModeSign::FloatVariable { index, .. } => self.float_variables |= 1 << index,
            ModeSign::States { .. } => {}
        }
    }

    /// The first variable of `me` that isn't what it is on `start` and doesn't change by
    /// itself, as the sign of a mode: an int variable before a float one.
    fn changed(&self, me: &Player, start: &Player) -> Option<ModeSign> {
        for index in 0..cell::VARIABLE_COUNT {
            let at = cell::FIRST_VARIABLE + index;
            if self.variables >> index & 1 == 0 && me.cells[at] != start.cells[at] {
                return Some(ModeSign::Variable {
                    index: index as u8,
                    plain: start.cells[at],
                });
            }
        }
        for index in 0..FLOAT_VARIABLE_COUNT {
            let plain_bits = start.float_variables[index].to_bits();
            if self.float_variables >> index & 1 == 0 && me.float_variables[index].to_bits() != plain_bits {
                return Some(ModeSign::FloatVariable {
                    index: index as u8,
                    plain_bits,
                });
            }
        }
        None
    }
}

/// How a watch ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WatchEnd {
    /// The player is as it was before the move.
    Plain,
    /// The player may be in a mode told by this sign.
    Candidate(ModeSign),
}

/// A player being watched after a move that hits nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ModeWatch {
    /// The move's place in the catalog, the move's own tick when the watch began, and how
    /// high its player was when the move came out.
    index: u16,
    entered_for: i32,
    entered_height: i32,
    ticks: i32,
    /// For how many ticks on end the player has stood free where it started, with a variable
    /// changed.
    changed_ticks: i32,
}

impl ModeWatch {
    pub fn start(index: u16, entered_for: i32, entered_height: i32) -> Self {
        Self {
            index,
            entered_for,
            entered_height,
            ticks: 0,
            changed_ticks: 0,
        }
    }

    pub fn index(&self) -> u16 {
        self.index
    }

    /// The move's own tick when the watch began.
    pub fn entered_for(&self) -> i32 {
        self.entered_for
    }

    /// How high above where it stood its player was when the move came out, in game units.
    pub fn entered_height(&self) -> i32 {
        self.entered_height
    }

    /// For how many ticks it has watched.
    pub fn ticks(&self) -> i32 {
        self.ticks
    }

    /// Takes in the tick that has just run with nothing held: `me` now, and as it stood
    /// before the move. Says how the watch ended, once it has.
    pub fn observe(&mut self, me: &Player, start: &Player, restless: &Restless) -> Option<WatchEnd> {
        self.ticks += 1;
        let in_own_states = me.state_owner == me.character;
        if !in_own_states || me.move_type() == MoveType::BeingHit {
            return Some(WatchEnd::Plain);
        }
        let stands_free = me.state_number() == start.state_number() && me.has_control();
        if stands_free {
            // Back where it stood: a mode shows only in what its variables hold, and only
            // when that stays.
            let Some(sign) = restless.changed(me, start) else {
                return Some(WatchEnd::Plain);
            };
            self.changed_ticks += 1;
            return (self.changed_ticks >= MODE_SETTLE_TICKS).then_some(WatchEnd::Candidate(sign));
        }
        self.changed_ticks = 0;
        if self.ticks < MODE_WATCH_TICKS {
            return None;
        }
        // Somewhere else for this long with nothing held: a state it stays in, when it has
        // been in that one for a while and isn't in the middle of an attack.
        let stays = me.time() >= MODE_SETTLE_TICKS && me.move_type() == MoveType::Idle;
        Some(if stays {
            WatchEnd::Candidate(ModeSign::of_state(me.state_number()))
        } else {
            WatchEnd::Plain
        })
    }
}
