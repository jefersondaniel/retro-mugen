//! [`TransportEvent`]: what the host brings back from the network.

use netplay_protocol::LobbyReply;

use crate::transport::datagram_bytes::DatagramBytes;
use crate::transport::transport_queue::Droppable;

/// Datagrams stay inline, however much larger than the rest, so that carrying them never
/// allocates.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TransportEvent {
    /// What the service answered a room or queue request.
    Lobby(LobbyReply),
    /// The peer can be reached on both lanes.
    PeerConnected,
    /// The peer closed the connection, or it was lost.
    PeerLeft,
    Failed(TransportFailure),
    /// Bytes from the peer on the reliable lane.
    Message(Vec<u8>),
    /// Bytes from the peer on the unreliable lane.
    Datagram(DatagramBytes),
}

impl Droppable for TransportEvent {
    fn is_datagram(&self) -> bool {
        matches!(self, TransportEvent::Datagram(_))
    }
}

/// Why the host could not do what was asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TransportFailure {
    /// The service did not answer, or no service is configured.
    ServiceUnreachable,
    /// The service's certificate is not valid at the time this machine has, which most likely is
    /// wrong: a console that lay without power starts years ago.
    WrongClock,
    /// The service closed the socket before it answered, or before the two games were connected.
    ServiceClosed,
    /// The two peers found no path to each other.
    CannotReachPeer,
    /// A message was left for a peer while none was connected.
    NoPeer,
}
