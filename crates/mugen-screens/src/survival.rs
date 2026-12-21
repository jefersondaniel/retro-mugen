//! Survival: the people against the computer's members, drawn one after another for one match
//! without end.
//!
//! - [`draw_survival_member`]: who the computer's team fights with next, drawn from its
//!   [`SurvivalRoster`], each character once before any comes again.
//! - [`SurvivalResultsDefinition`] and [`SurvivalResultsState`]: the motif's `[Survival Results
//!   Screen]`, on the stage of the run's fight once it is over.

mod results_screen;
mod survival_member;
mod survival_roster;

pub use results_screen::{SurvivalResultsDefinition, SurvivalResultsState};
pub use survival_member::{draw_survival_member, SurvivalMember};
pub use survival_roster::SurvivalRoster;
