//! [`MatchPhase`]: where the two peers are in a match, and how long each phase waits for the
//! other peer.

use serde::{Deserialize, Serialize};

/// How long a peer waits for the other's `Hello`.
pub const GREETING_TIMEOUT_MILLISECONDS: u64 = 10_000;
/// How long seat 1 waits for seat 0's rules, which seat 0's game sends at once.
pub const RULES_TIMEOUT_MILLISECONDS: u64 = 10_000;
/// How long the select screen waits without any message from the peer while it is the peer's
/// turn to choose.
pub const PICKING_TIMEOUT_MILLISECONDS: u64 = 180_000;
/// How long seat 1 waits for seat 0's new description after both chose a rematch.
pub const AGREEING_TIMEOUT_MILLISECONDS: u64 = 10_000;
/// How long a peer waits for the other to load the match. A slow device reading a large
/// character from a slow disk, or the web fetching it, takes well under this.
pub const LOADING_TIMEOUT_MILLISECONDS: u64 = 90_000;
/// How long seat 1 waits for seat 0's `Start` once both loaded the same. Seat 0 sends it when
/// its own versus screen is over, which some motifs hold for many seconds: the host's
/// presentation decides when it goes out, not the network, so the wait is generous.
pub const READY_TIMEOUT_MILLISECONDS: u64 = 120_000;
/// How long a peer that sent its result waits for the other's. The clock starts when this
/// peer's result is given: until then its own fight runs.
pub const RESULT_TIMEOUT_MILLISECONDS: u64 = 15_000;
/// How long a peer that chose what comes next waits for the other's choice. The clock starts
/// when this peer's choice is sent: two players may sit on the result screen as long as they
/// like.
pub const AFTER_TIMEOUT_MILLISECONDS: u64 = 60_000;

/// The phases of a match, in the order they come.
///
/// ```text
/// Greeting ─▶ Rules ─▶ Picking ─▶ Loading ─▶ Ready ─▶ Fighting ─▶ Result ─▶ After
///                         ▲          ▲                                        │
///                         │          └── Agreeing ◀── both chose a rematch ───┤
///                         └──────────── either chose to change characters ────┘
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum MatchPhase {
    /// Both send `Hello`; the keys must be equal.
    Greeting,
    /// Seat 0 sends the rules.
    Rules,
    /// Cursors and picks, and seat 0's stage in a room, until seat 0 sends the description.
    Picking,
    /// Both chose a rematch; seat 0 sends a new description.
    Agreeing,
    /// Each loads the match and sends what it loaded.
    Loading,
    /// Both loaded the same; seat 0 sends `Start`.
    Ready,
    /// The session runs the fight; it watches the peer, the flow does not.
    Fighting,
    /// This peer gave how the match ended, and waits for the other's.
    Result,
    /// Each chooses what comes next.
    After,
}

impl MatchPhase {
    /// How long the phase waits for the other peer, or nothing for the fight.
    pub fn timeout_milliseconds(self) -> Option<u64> {
        match self {
            MatchPhase::Greeting => Some(GREETING_TIMEOUT_MILLISECONDS),
            MatchPhase::Rules => Some(RULES_TIMEOUT_MILLISECONDS),
            MatchPhase::Picking => Some(PICKING_TIMEOUT_MILLISECONDS),
            MatchPhase::Agreeing => Some(AGREEING_TIMEOUT_MILLISECONDS),
            MatchPhase::Loading => Some(LOADING_TIMEOUT_MILLISECONDS),
            MatchPhase::Ready => Some(READY_TIMEOUT_MILLISECONDS),
            MatchPhase::Fighting => None,
            MatchPhase::Result => Some(RESULT_TIMEOUT_MILLISECONDS),
            MatchPhase::After => Some(AFTER_TIMEOUT_MILLISECONDS),
        }
    }
}
