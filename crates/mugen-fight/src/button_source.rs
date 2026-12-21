//! [`ButtonSource`]: whoever holds the buttons of the root players no person at this machine
//! plays.
//!
//! A fight reads its people's buttons itself, by the keys each root player's [`Controller`]
//! names. Every other root player's buttons come from a source the fight is handed for the
//! tick: the computer, a script, or, later, a player over the network. The fight never asks who
//! it is. It asks once a tick, on the ticks that read buttons, as the tick begins and before
//! anything of it has run, so a source sees the fight as a person sees the screen then.
//!
//! [`Controller`]: crate::Controller

use mugen_input::ButtonSet;

use crate::{FightData, FightState, MOST_ROOT_PLAYERS};

/// Whoever holds the buttons of the root players no person plays.
pub trait ButtonSource {
    /// Puts into `by_root`, by slot, what it holds on this tick for the root players it plays.
    /// The fight has put there already what its people and training's script hold; a source
    /// changes only the slots it plays.
    fn hold(&mut self, fight: &FightState, data: &FightData, by_root: &mut [ButtonSet; MOST_ROOT_PLAYERS]);
}

/// No one besides the fight's people: a root player no person plays holds nothing.
pub struct NoOtherButtons;

impl ButtonSource for NoOtherButtons {
    fn hold(&mut self, _fight: &FightState, _data: &FightData, _by_root: &mut [ButtonSet; MOST_ROOT_PLAYERS]) {}
}
