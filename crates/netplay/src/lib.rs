//! Online play for retro-mugen: two peers that each run the whole fight and send each
//! other only the buttons of each tick and digests of the state. The crate's `online-play.md` explains
//! online play as a whole, and rollback, for a newcomer.
//!
//! - [`rollback`] is the session: it runs a [`Simulation`] ahead on predicted buttons, corrects
//!   it when the real ones arrive, stalls rather than run past what it can still correct, keeps
//!   the two peers level, and compares digests of confirmed ticks. It speaks the wire, a
//!   hand-written layout of [`DatagramBytes`].
//! - [`transport`] is the desk the game and its host share: what the game asks of the network
//!   ([`TransportRequest`]) and what the host brings back ([`TransportEvent`]).
//!   [`ScriptedTransport`] carries two desks in memory, losing, delaying, repeating and reordering
//!   as a seed says, for tests.
//! - [`match_flow`] is what two peers say on the reliable lane to agree on one match, before,
//!   around and after the fight: [`MatchMessage`]s, encoded with `postcard`, and the
//!   [`MatchFlow`] each peer runs over them. [`ReplayRecord`] keeps a match to play again.
//!
//! - [`WIRE_PROTOCOL_VERSION`] is the version of everything two peers exchange, the
//!   `protocol_version` of their match key.
//!
//! The crate does no I/O and reads no clock: time is given to it, in milliseconds since the
//! match began. It builds for `wasm32-unknown-unknown`, and a session allocates nothing per tick
//! once it is made.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

pub mod match_flow;
mod protocol_version;
pub mod rollback;
pub mod transport;

pub use match_flow::{
    AfterChoice, AfterOutcome, ComponentDigest, DifferingData, EndReason, EntryDigest, KeyPart, LoadedComponent,
    LoadedDigests, MalformedReplay, MatchActionError, MatchDescription, MatchEvent, MatchFlow, MatchFlowSetup,
    MatchMessage, MatchPhase, MatchResult, MatchRules, MatchSeat, MessageKind, PeerKind, Pick, ProtocolError,
    RefusalReason, ReplayError, ReplayRecord, RulesTooLarge, Winner, ENTRY_DIGEST_LENGTH, MATCH_SEATS,
    MAXIMUM_MESSAGE_LENGTH, MAXIMUM_NAME_LENGTH, MAXIMUM_REPLAY_TICKS, MAXIMUM_RULES_LENGTH,
};
pub use protocol_version::WIRE_PROTOCOL_VERSION;
pub use rollback::{
    AdvanceReport, ConfirmedInput, DatagramReceipt, NewTick, RollbackSession, SeatSet, SessionEvent, SessionEvents,
    SessionSeats, SessionSettings, SessionSetupError, SessionStatistics, Simulation, TickDigest, INPUT_SEATS,
    WIRE_VERSION,
};
pub use transport::{
    DatagramBytes, ScriptedTransport, StepRange, TransportDesk, TransportDeskFull, TransportEvent, TransportFailure,
    TransportRequest, TransportScript, DATAGRAM_CAPACITY, TRANSPORT_QUEUE_CAPACITY,
};
