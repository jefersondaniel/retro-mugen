//! [`MatchEvent`]: what the flow tells the game, and [`EndReason`]: every way the flow ends.

use crate::match_flow::after_choice::{AfterChoice, AfterOutcome};
use crate::match_flow::loaded_digests::DifferingData;
use crate::match_flow::match_description::{MatchDescription, Pick};
use crate::match_flow::match_message::{MessageKind, PeerKind};
use crate::match_flow::match_phase::MatchPhase;
use crate::match_flow::match_result::MatchResult;
use crate::match_flow::match_rules::MatchRules;
use crate::match_flow::refusal_reason::{KeyPart, RefusalReason};

/// What the other peer did, and what the two did together. What this peer's game asked for
/// itself is not told back, except the end, which is always told.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MatchEvent {
    /// The peer's key is equal to this one's.
    PeerGreeted {
        kind: PeerKind,
        name: String,
    },
    /// Seat 1: seat 0's rules.
    RulesReceived(MatchRules),
    PeerCursorMoved {
        cell: u32,
    },
    PeerPicked(Pick),
    /// Seat 1: seat 0's stage cursor.
    StageCursorMoved {
        index: u32,
    },
    /// Seat 1: seat 0's stage.
    StagePicked {
        index: u32,
    },
    /// Seat 1: the match to load, which this peer adopted.
    Agreed(MatchDescription),
    /// Both peers loaded; `difference` is what differs, or nothing when the two are equal. A
    /// difference is followed by [`EndReason::DataDiffers`].
    PeerLoaded {
        difference: Option<DifferingData>,
    },
    /// Seat 1: the fight begins at tick 0.
    Started,
    /// Both peers gave a result; the peer's, and whether it equals this one's. A peer's result
    /// that comes while this one's fight still runs is kept until this one's is given. Unequal
    /// results are followed by [`EndReason::ResultsDiffer`].
    PeerResult {
        result: MatchResult,
        equal: bool,
    },
    PeerChoseAfter(AfterChoice),
    /// What the two choices after a match make. A rematch waits for seat 0's new description; a
    /// change of characters is back on the select screen; leaving is followed by the end.
    AfterDecided(AfterOutcome),
    /// The flow is over; nothing more is sent or taken.
    Ended(EndReason),
}

/// Why the flow ended.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EndReason {
    /// The two match keys differ in that part.
    KeyDiffers(KeyPart),
    /// The two peers loaded different data for the match.
    DataDiffers(DifferingData),
    ResultsDiffer,
    /// The session found the digests of a confirmed tick to differ, on this peer or on the other.
    OutOfSync {
        tick: u32,
    },
    /// This peer's game left.
    Left,
    /// The peer left, or the transport to it closed.
    PeerLeft,
    /// The peer ended the flow, and said why.
    PeerRefused(RefusalReason),
    /// The peer was waited for too long in that phase.
    Timeout(MatchPhase),
    ProtocolError(ProtocolError),
}

impl EndReason {
    /// What this peer tells the other when it ends the flow for this reason, if anything.
    pub(crate) fn refusal(self) -> Option<RefusalReason> {
        match self {
            EndReason::KeyDiffers(part) => Some(RefusalReason::KeyDiffers(part)),
            EndReason::DataDiffers(data) => Some(RefusalReason::DataDiffers(data)),
            EndReason::ResultsDiffer => Some(RefusalReason::ResultsDiffer),
            EndReason::OutOfSync { tick } => Some(RefusalReason::OutOfSync { tick }),
            EndReason::Timeout(phase) => Some(RefusalReason::Timeout(phase)),
            EndReason::ProtocolError(_) => Some(RefusalReason::ProtocolError),
            EndReason::Left | EndReason::PeerLeft | EndReason::PeerRefused(_) => None,
        }
    }
}

/// What was wrong with what the peer sent.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ProtocolError {
    /// Not a message, or something after one.
    Malformed,
    /// Longer than [`MAXIMUM_MESSAGE_LENGTH`](crate::MAXIMUM_MESSAGE_LENGTH), or rules longer
    /// than theirs.
    TooLarge,
    /// A message out of order, repeated, or that the phase does not take.
    Unexpected(MessageKind),
    /// A message only seat 0 sends, from seat 1.
    NotTheOwner(MessageKind),
    /// A description whose picks, stage or rules are not those chosen.
    DescriptionDisagrees,
    /// A description with an input delay or prediction window no session takes.
    SettingsOutOfRange,
    /// A description whose match sequence is not greater than the last agreed: replayed or stale.
    StaleMatchSequence,
}
