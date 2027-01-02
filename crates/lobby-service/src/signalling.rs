//! The messages of a room's signal socket. The game puts the signals of its own link in `data`. The
//! frames are those of `matchbox_socket` 0.15, so a stock matchbox client can use a room too. Serde's externally
//! tagged JSON, as matchbox writes it:
//!
//! - from a peer: `{"Signal":{"receiver":"<uuid>","data":…}}` or `"KeepAlive"`;
//! - to a peer: `{"IdAssigned":"<uuid>"}`, `{"NewPeer":"<uuid>"}`, `{"PeerLeft":"<uuid>"}` or
//!   `{"Signal":{"sender":"<uuid>","data":…}}`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Deserialize)]
pub enum PeerRequest {
    Signal { receiver: String, data: Value },
    KeepAlive,
}

#[derive(Serialize)]
pub enum PeerEvent<'a> {
    /// The peer's own id, sent before anything else.
    IdAssigned(&'a str),
    /// The other seat has opened its socket.
    NewPeer(&'a str),
    PeerLeft(&'a str),
    Signal {
        sender: &'a str,
        data: Value,
    },
}

/// What a signal socket remembers through hibernation.
#[derive(Serialize, Deserialize)]
pub struct SignalPeer {
    pub seat: usize,
    pub peer_id: String,
}
