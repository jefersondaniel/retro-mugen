//! [`TickScratch`]: what a tick works in, kept with the fight from one tick to the next.

use mugen_expressions::Machine;

use crate::MOST_PLAYER_SLOTS;

/// Room a tick works in, kept from one tick to the next so that a tick doesn't make and clear it
/// again: on the slowest targets, where a tick's data starts out of the caches, those cleared
/// bytes are cache lines it would otherwise not have to bring in. It holds nothing from one tick
/// to another, so a save doesn't copy it, and two states with different ones are the same.
pub(crate) struct TickScratch {
    /// The [`Machine`] state code is evaluated in.
    pub machine: Machine,
    /// Where each player was along x as the tick began. Only the slots up to the reach the tick
    /// began with are written; past it, a player made during the tick began nowhere, at 0.
    pub starting_x: [f64; MOST_PLAYER_SLOTS],
}

impl Default for TickScratch {
    fn default() -> Self {
        Self {
            machine: Machine::new(),
            starting_x: [0.0; MOST_PLAYER_SLOTS],
        }
    }
}

impl Clone for TickScratch {
    fn clone(&self) -> Self {
        Self::default()
    }

    fn clone_from(&mut self, _: &Self) {}
}

impl PartialEq for TickScratch {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for TickScratch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("TickScratch")
    }
}
