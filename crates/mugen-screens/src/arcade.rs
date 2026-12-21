//! Arcade mode: one player against a series of computer opponents.
//!
//! - [`ArcadeRoster`]: the opponents, in the order they are fought.
//! - [`ArcadeRun`]: how far a run has come, and the next match.
//! - [`ArcadeStoryboards`]: what the motif plays as a run ends.
//! - [`ContinueScreenState`] and [`WinScreenState`]: the screens on the stage of the last
//!   match.

mod arcade_run;
mod continue_screen;
mod roster;
mod storyboards;
mod win_screen;

pub use arcade_run::{ArcadeMatch, ArcadeRun};
pub use continue_screen::{
    ContinueChoice, ContinueScreenDefinition, ContinueScreenEvent, ContinueScreenState, BUILT_IN_NO, BUILT_IN_QUESTION,
    BUILT_IN_YES,
};
pub use roster::ArcadeRoster;
pub use storyboards::ArcadeStoryboards;
pub use win_screen::{WinScreenDefinition, WinScreenState};

#[cfg(test)]
mod tests;
