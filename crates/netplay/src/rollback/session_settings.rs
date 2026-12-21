//! [`SessionSettings`]: the numbers a session is made with. Both peers must use the same input
//! delay; the match description carries it.

/// Ticks between a button being pressed and the tick that plays it. Two ticks at 60 a second
/// hide 33 ms of the way to the other peer at no cost in rollbacks.
pub const DEFAULT_INPUT_DELAY: u32 = 2;

/// How many ticks the session runs ahead of the last one it has every seat's buttons for.
/// Eight ticks at 60 a second cover a one-way trip of a little over 160 ms with the delay.
pub const DEFAULT_PREDICTION_WINDOW: u32 = 8;

/// A digest of the state is compared every half second at 60 ticks a second.
pub const DEFAULT_DIGEST_INTERVAL: u32 = 30;

/// Silence that long is worth telling the player about.
pub const DEFAULT_NOTICE_MILLISECONDS: u64 = 1_000;

/// Silence that long ends the match.
pub const DEFAULT_TIMEOUT_MILLISECONDS: u64 = 5_000;

/// The longest input delay a session takes. A quarter of a second is more than anyone plays
/// with; the bound keeps the session's rings small.
pub const MAXIMUM_INPUT_DELAY: u32 = 15;

/// The longest prediction window a session takes, half a second. The bound keeps the session's
/// rings small.
pub const MAXIMUM_PREDICTION_WINDOW: u32 = 30;

/// The longest digest interval a session takes: a minute at 60 ticks a second. Past it, a
/// match could end before its first checkpoint, and a difference would go unseen.
pub const MAXIMUM_DIGEST_INTERVAL: u32 = 3_600;

/// What a session is made with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SessionSettings {
    /// Ticks between a local button and the tick that plays it, from 0 to
    /// [`MAXIMUM_INPUT_DELAY`].
    pub input_delay: u32,
    /// Ticks the session may run past its confirmed tick, from 1 to
    /// [`MAXIMUM_PREDICTION_WINDOW`].
    pub prediction_window: u32,
    /// Checkpoints are ticks whose next tick is a multiple of this, at most one open at a
    /// time, so they come this often or less. From 1 to [`MAXIMUM_DIGEST_INTERVAL`]: a match is
    /// always checked.
    pub digest_interval: u32,
    /// Silence longer than this is [`SessionEvent::PeerQuiet`](crate::SessionEvent::PeerQuiet).
    pub notice_milliseconds: u64,
    /// Silence longer than this is [`SessionEvent::PeerLost`](crate::SessionEvent::PeerLost).
    pub timeout_milliseconds: u64,
    /// Which match of a connection this is, the same on both peers and different for each
    /// match the connection carries: datagrams of any other are dropped. Ticks start again at 0
    /// in a rematch, so a late datagram of the match before would otherwise be taken for this
    /// one's.
    pub match_identifier: u32,
}

impl Default for SessionSettings {
    fn default() -> Self {
        Self {
            input_delay: DEFAULT_INPUT_DELAY,
            prediction_window: DEFAULT_PREDICTION_WINDOW,
            digest_interval: DEFAULT_DIGEST_INTERVAL,
            notice_milliseconds: DEFAULT_NOTICE_MILLISECONDS,
            timeout_milliseconds: DEFAULT_TIMEOUT_MILLISECONDS,
            match_identifier: 0,
        }
    }
}
