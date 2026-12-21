//! The match flow: the few messages two peers exchange on the reliable lane, before, around and
//! after the fight, to agree on one match, and the state machine each peer runs over them.
//!
//! - [`MatchMessage`] is every step of the flow, encoded with `postcard`. Decoding untrusted bytes
//!   never panics: anything malformed, oversized or out of order ends the flow with a
//!   [`ProtocolError`].
//! - [`MatchFlow`] is one peer's side. The game tells it what the local player did, and it leaves
//!   the message for the peer on the [`TransportDesk`](crate::TransportDesk); the game hands it
//!   what arrived and the time, and it reports [`MatchEvent`]s. Seat 0 owns what has one owner: the
//!   rules, the stage, the match description and the start.
//! - [`ReplayRecord`] is the agreed description and the confirmed buttons of every tick.
//!
//! The flow does no I/O and reads no clock, and knows nothing of fights or screens: rules and
//! picks are what the game says they are.

mod after_choice;
mod flow;
mod loaded_digests;
mod match_action_error;
mod match_description;
mod match_event;
mod match_message;
mod match_phase;
mod match_result;
mod match_rules;
mod match_seat;
mod refusal_reason;
mod replay_record;

pub use after_choice::{AfterChoice, AfterOutcome};
pub use flow::{MatchFlow, MatchFlowSetup};
pub use loaded_digests::{ComponentDigest, DifferingData, LoadedComponent, LoadedDigests};
pub use match_action_error::MatchActionError;
pub use match_description::{EntryDigest, MatchDescription, Pick, ENTRY_DIGEST_LENGTH};
pub use match_event::{EndReason, MatchEvent, ProtocolError};
pub use match_message::{MatchMessage, MessageKind, PeerKind, MAXIMUM_MESSAGE_LENGTH, MAXIMUM_NAME_LENGTH};
pub use match_phase::{
    MatchPhase, AFTER_TIMEOUT_MILLISECONDS, AGREEING_TIMEOUT_MILLISECONDS, GREETING_TIMEOUT_MILLISECONDS,
    LOADING_TIMEOUT_MILLISECONDS, PICKING_TIMEOUT_MILLISECONDS, READY_TIMEOUT_MILLISECONDS,
    RESULT_TIMEOUT_MILLISECONDS, RULES_TIMEOUT_MILLISECONDS,
};
pub use match_result::{MatchResult, Winner};
pub use match_rules::{MatchRules, RulesTooLarge, MAXIMUM_RULES_LENGTH};
pub use match_seat::{MatchSeat, MATCH_SEATS};
pub use refusal_reason::{KeyPart, RefusalReason};
pub use replay_record::{MalformedReplay, ReplayError, ReplayRecord, MAXIMUM_REPLAY_TICKS};
