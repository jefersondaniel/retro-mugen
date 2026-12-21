//! [`MatchResult`]: how a match ended, as each peer saw it on its last confirmed tick.

use serde::{Deserialize, Serialize};

/// Who won the match.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Winner {
    FirstSide,
    SecondSide,
    Draw,
}

/// Sent when the tick the match ended on is confirmed. The two peers' must be equal.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct MatchResult {
    /// The tick the match ended on.
    pub tick: u32,
    /// The digest of the state on that tick.
    pub digest: u64,
    pub winner: Winner,
}
