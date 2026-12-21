//! [`ServiceInformation`]: what `GET /v1/info` answers, so a game can tell whether it speaks the
//! service's protocol before it opens a socket.

use serde::{Deserialize, Serialize};

/// `{"lobby_protocol":2,"ice_servers":["stun:…"]}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ServiceInformation {
    /// The service's [`LOBBY_PROTOCOL_VERSION`](crate::LOBBY_PROTOCOL_VERSION).
    pub lobby_protocol: u16,
    /// The servers that need no credentials, which the service hands out with each seat. A relay
    /// is only in a seat, with credentials made for it.
    pub ice_servers: Vec<String>,
}
