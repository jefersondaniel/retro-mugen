//! [`GameParameters`]: what the select screen hands on.

use crate::{CharacterReference, SelectedMember, SelectedTeam, StageReference};

/// A character a player chose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SelectedCharacter {
    pub reference: CharacterReference,
    /// From 0.
    pub palette: u8,
}

/// What a match starts from. Every choice is settled: no "random" is left. It holds
/// no engine handles, paths or device state, and it doesn't change during a match,
/// so a rollback snapshot doesn't need it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GameParameters {
    /// The first side's team, then the second's, each with who plays its characters.
    pub teams: [SelectedTeam; 2],
    pub selected_stage: StageReference,
    /// The side `IsHomeTeam` answers 1 for: the first in versus mode, the computer's in arcade.
    pub home_side: usize,
    /// Arcade mode's match number, from 1, which the versus screen shows. `None` in other modes.
    pub match_number: Option<i32>,
    /// The character whose `select.def` line's `music` plays in place of the stage's: arcade
    /// mode's opponent.
    pub music_from: Option<CharacterReference>,
}

impl GameParameters {
    /// `side`'s first pick: the one alone, Simul's leader, or the first member in Turns.
    pub fn leader(&self, side: usize) -> SelectedMember {
        self.teams[side].leader()
    }
}
