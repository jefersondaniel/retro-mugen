//! [`MatchDescription`]: the one match both peers adopt, and the [`Pick`]s it is made from.

use serde::{Deserialize, Serialize};

use crate::match_flow::match_rules::MatchRules;
use crate::match_flow::match_seat::{MatchSeat, MATCH_SEATS};
use crate::rollback::{SessionSettings, MAXIMUM_INPUT_DELAY, MAXIMUM_PREDICTION_WINDOW};

/// An entry of the game manifest is a SHA-256 digest.
pub const ENTRY_DIGEST_LENGTH: usize = 32;

/// The digest of a manifest entry: a character's, a stage's, the fight screen's or the rules'.
pub type EntryDigest = [u8; ENTRY_DIGEST_LENGTH];

/// What one player chose on the select screen.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Pick {
    /// The character's place in the game's roster.
    pub roster_index: u32,
    /// The manifest digest of that character, so that a roster in another order is noticed.
    pub entry_digest: EntryDigest,
    pub palette: u32,
}

impl Pick {
    /// Whether two picks are of the same character, whatever the palette.
    pub fn same_character(&self, other: &Pick) -> bool {
        self.roster_index == other.roster_index && self.entry_digest == other.entry_digest
    }
}

/// The match seat 0 resolves from both picks, and both peers play.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct MatchDescription {
    /// Each seat's pick, by seat. Seat 0 resolved the palettes: it keeps a clashing palette, and
    /// seat 1 gets the next free one.
    pub picks: [Pick; MATCH_SEATS],
    /// The stage's place in the game's stage list. In a queue match seat 0's game drew it from the
    /// seed.
    pub stage: u32,
    /// What every random draw of the match starts from.
    pub seed: u64,
    pub rules: MatchRules,
    /// The session's input delay, from 0 to [`MAXIMUM_INPUT_DELAY`].
    pub input_delay: u32,
    /// The session's prediction window, from 1 to [`MAXIMUM_PREDICTION_WINDOW`].
    pub prediction_window: u32,
    /// Which match of the connection this is: seat 0 gives 1 to the first and one more to each
    /// later description. It is the session's match identifier, so that a late datagram of the
    /// match before a rematch is not taken for this one's. A description that does not carry a
    /// greater one than the last agreed is refused.
    pub match_sequence: u32,
}

impl MatchDescription {
    pub fn pick(&self, seat: MatchSeat) -> &Pick {
        &self.picks[seat.index()]
    }

    /// The session settings this match is played with: its input delay, its prediction window
    /// and its sequence as the match identifier, and the defaults for the rest.
    pub fn session_settings(&self) -> SessionSettings {
        SessionSettings {
            input_delay: self.input_delay,
            prediction_window: self.prediction_window,
            match_identifier: self.match_sequence,
            ..SessionSettings::default()
        }
    }

    /// Whether a session takes this input delay and prediction window.
    pub(crate) fn has_valid_settings(&self) -> bool {
        self.input_delay <= MAXIMUM_INPUT_DELAY
            && (1..=MAXIMUM_PREDICTION_WINDOW).contains(&self.prediction_window)
            && self.rules.is_within_bound()
    }
}
