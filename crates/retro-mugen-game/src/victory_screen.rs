//! [`VictoryScreen`]: the victory screen, and what follows it.

use mugen_screens::{GameParameters, VictoryScreenState};

/// Where the game goes once the victory screen ends.
// One value lives at a time, inside the screen, so no variant needs a box.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AfterVictory {
    /// Versus, team versus and watch modes choose again.
    Select,
    /// Arcade mode's next match, which loads while the screen shows.
    Versus(GameParameters),
}

#[derive(Clone, PartialEq, Debug)]
pub struct VictoryScreen {
    pub state: VictoryScreenState,
    pub then: AfterVictory,
}
