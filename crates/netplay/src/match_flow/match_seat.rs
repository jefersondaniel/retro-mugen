//! [`MatchSeat`]: which of the two peers this is.

/// A match has two peers, one seat each.
pub const MATCH_SEATS: usize = 2;

/// Seat 0 made the room, or was first in the queue; seat 1 joined. Seat 0 owns what has one owner.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MatchSeat {
    First,
    Second,
}

impl MatchSeat {
    /// The seat the service gave, 0 or 1.
    pub fn from_index(index: u8) -> Option<Self> {
        match index {
            0 => Some(MatchSeat::First),
            1 => Some(MatchSeat::Second),
            _ => None,
        }
    }

    pub fn index(self) -> usize {
        match self {
            MatchSeat::First => 0,
            MatchSeat::Second => 1,
        }
    }

    pub fn other(self) -> Self {
        match self {
            MatchSeat::First => MatchSeat::Second,
            MatchSeat::Second => MatchSeat::First,
        }
    }

    /// Whether this seat owns the rules, the stage, the description and the start.
    pub fn is_owner(self) -> bool {
        self == MatchSeat::First
    }
}
