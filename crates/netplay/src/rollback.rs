//! The rollback session: what lets two peers play one fight over a network that loses, delays,
//! repeats and reorders.
//!
//! - [`Simulation`] is anything that can save, restore, advance and digest itself. The session
//!   knows nothing else about a fight.
//! - [`RollbackSession`] numbers ticks from 0. It plays this peer's buttons a few ticks late (the
//!   input delay), predicts the other peer's as the last ones known, and when the real ones
//!   differ it restores the snapshot of that tick and runs the ticks again. Tick `t`'s snapshot
//!   is the state before tick `t` ran.
//! - A seat's input is confirmed up to the highest tick such that every tick up to it has
//!   arrived. The session's confirmed tick is the least of its seats'. It never runs a tick more
//!   than the prediction window past it: it stalls, and keeps sending.
//! - The peers agree on checkpoints, ticks at most every digest interval apart, and each takes a
//!   [`TickDigest`] of the state after one once it is settled and compares it with the other's: a
//!   difference is [`SessionEvent::OutOfSync`]. A checkpoint stays open until both have
//!   compared it, so one is always compared however long the trip.
//! - A tick is settled once every seat's buttons are confirmed through it and the simulation has
//!   run it with them: [`RollbackSession::settled_tick`]. Results are taken there.
//! - The wire is one datagram per tick, laid out by hand in little-endian into
//!   [`DatagramBytes`]; see `wire.rs` for the layout. Malformed datagrams are dropped.

mod checkpoint_exchange;
mod confirmed_timeline;
mod rollback_session;
mod seat_set;
mod seat_timeline;
mod session_event;
mod session_settings;
mod session_statistics;
mod simulation;
mod snapshot_ring;
mod time_sync;
mod time_tally;
mod wire;

pub use checkpoint_exchange::TickDigest;
pub use confirmed_timeline::{ConfirmedInput, CONFIRMED_HISTORY_TICKS};
pub use rollback_session::{DatagramReceipt, RollbackSession, SessionSeats, SessionSetupError, LAST_SESSION_TICK};
pub use seat_set::SeatSet;
pub use session_event::{AdvanceReport, NewTick, SessionEvent, SessionEvents};
pub use session_settings::{
    SessionSettings, DEFAULT_DIGEST_INTERVAL, DEFAULT_INPUT_DELAY, DEFAULT_NOTICE_MILLISECONDS,
    DEFAULT_PREDICTION_WINDOW, DEFAULT_TIMEOUT_MILLISECONDS, MAXIMUM_DIGEST_INTERVAL, MAXIMUM_INPUT_DELAY,
    MAXIMUM_PREDICTION_WINDOW,
};
pub use session_statistics::{
    CorrectionCounts, DatagramCounts, PredictionCounts, RoundTrip, SessionStatistics, StatisticsLine, StatisticsPeaks,
    StutterCounts, TimeSyncReading, CORRECTION_DEPTHS, LONG_GAP_MILLISECONDS,
};
pub use simulation::{Simulation, INPUT_SEATS};
pub use time_tally::TimeTally;
pub use wire::{LARGEST_DATAGRAM, MAXIMUM_SENT_TICKS, WIRE_VERSION};
