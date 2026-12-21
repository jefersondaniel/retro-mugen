//! [`AfterChoice`]: what each player chose once a match was over, and [`AfterOutcome`]: what the
//! two choices make.

use serde::{Deserialize, Serialize};

/// What a player chose after a match.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum AfterChoice {
    Rematch,
    ChangeCharacters,
    Leave,
}

/// What both choices make: a rematch when both chose one, back to the select screen when either
/// chose to change characters, and the end when either left.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AfterOutcome {
    Rematch,
    ChangeCharacters,
    Left,
}
