//! The transport desk: what the game leaves for its host to carry over the network, and what the
//! host brings back. The game never awaits; the host empties and fills the desk each frame, as it
//! does for files.
//!
//! - [`TransportDesk`] holds two bounded queues, [`TransportRequest`]s from the game and
//!   [`TransportEvent`]s for it. Datagrams are fixed arrays ([`DatagramBytes`]), so carrying them
//!   allocates nothing; when a queue is full the oldest datagram makes room, since datagrams repeat
//!   what came before. A reliable message is never dropped: pushing one onto a full queue fails.
//! - [`ScriptedTransport`] carries two desks in memory, for tests: the reliable lane in order and
//!   never lost, the unreliable lane as lossy as its [`TransportScript`] says, and the lobby's
//!   part.

mod datagram_bytes;
mod scripted_lobby;
mod scripted_transport;
mod transport_desk;
mod transport_event;
mod transport_queue;
mod transport_request;

pub use datagram_bytes::{DatagramBytes, DATAGRAM_CAPACITY};
pub use scripted_transport::{ScriptedTransport, StepRange, TransportScript};
pub use transport_desk::{TransportDesk, TransportDeskFull, TRANSPORT_QUEUE_CAPACITY};
pub use transport_event::{TransportEvent, TransportFailure};
pub use transport_request::TransportRequest;
