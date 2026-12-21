//! [`RefusalReason`]: why a peer ends the flow, told to the other before it leaves.

use serde::{Deserialize, Serialize};

use crate::match_flow::loaded_digests::DifferingData;
use crate::match_flow::match_phase::MatchPhase;

/// The part of two match keys that differs. The first difference counts, in the order protocol,
/// engine, data, so that a player is told to update before being told their game differs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum KeyPart {
    ProtocolVersion,
    EngineVersion,
    GameData,
}

/// Why a peer refused to go on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum RefusalReason {
    KeyDiffers(KeyPart),
    DataDiffers(DifferingData),
    ResultsDiffer,
    /// It waited too long for this peer in that phase.
    Timeout(MatchPhase),
    /// Something this peer sent was malformed, oversized, out of order or not this peer's to send.
    ProtocolError,
    /// The digests of a confirmed tick differ: the two peers no longer play the same fight.
    OutOfSync {
        tick: u32,
    },
}
