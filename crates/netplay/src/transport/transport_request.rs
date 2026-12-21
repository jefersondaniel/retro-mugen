//! [`TransportRequest`]: what the game asks its host to do on the network.

use netplay_protocol::{MatchKey, RoomCode};

use crate::transport::datagram_bytes::DatagramBytes;
use crate::transport::transport_queue::Droppable;

/// Datagrams stay inline, however much larger than the rest, so that carrying them never
/// allocates.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TransportRequest {
    /// Make a room for a friend to join with its code.
    CreateRoom { key: MatchKey },
    /// Join the room of `code`.
    JoinRoom { code: RoomCode, key: MatchKey },
    /// Wait in the queue for anyone with the same key.
    JoinQueue { key: MatchKey },
    /// Close whatever is open: the queue, the room, the peer.
    Leave,
    /// Bytes for the peer on the reliable lane, which keeps them in order and never loses them.
    Message(Vec<u8>),
    /// Bytes for the peer on the unreliable lane, which may lose, repeat or reorder them.
    Datagram(DatagramBytes),
}

impl Droppable for TransportRequest {
    fn is_datagram(&self) -> bool {
        matches!(self, TransportRequest::Datagram(_))
    }
}
