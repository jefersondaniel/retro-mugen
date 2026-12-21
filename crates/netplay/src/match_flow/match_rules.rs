//! [`MatchRules`]: the settings a fight reads, as the game encodes them.

use serde::{Deserialize, Serialize};

/// The most bytes a game's rules may take. Life, round time, game speed and the other settings a
/// fight reads fit in a few dozen; the bound keeps a message from a peer small.
pub const MAXIMUM_RULES_LENGTH: usize = 1024;

/// The rules of a match. The flow does not know what a fight's rules are: the game encodes them,
/// and both peers' games read them back. Seat 0 sends them; in a queue match they are the game's
/// own defaults, ignoring saved settings.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct MatchRules {
    bytes: Vec<u8>,
}

/// Rules longer than [`MAXIMUM_RULES_LENGTH`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RulesTooLarge;

impl MatchRules {
    pub fn new(bytes: Vec<u8>) -> Result<Self, RulesTooLarge> {
        if bytes.len() > MAXIMUM_RULES_LENGTH {
            return Err(RulesTooLarge);
        }
        Ok(Self { bytes })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Whether rules read from a peer keep to the bound.
    pub(crate) fn is_within_bound(&self) -> bool {
        self.bytes.len() <= MAXIMUM_RULES_LENGTH
    }
}
