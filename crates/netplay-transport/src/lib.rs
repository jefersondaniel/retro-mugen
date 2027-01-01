//! The network under retro-mugen's online play: carries a game's
//! [`TransportDesk`](netplay::TransportDesk) to the online service and to the other player. How
//! online play works as a whole, for a newcomer, is in `crates/netplay/online-play.md`.
//!
//! - [`NetplayTransport`] is all a host holds. Once a frame it takes the requests the game left on
//!   the desk and brings back events, and after the game's update it sends what the update wrote,
//!   so that a datagram leaves in the frame that wrote it; it never waits.
//! - The lobby: a room or queue request opens the service's WebSocket for it and brings back its
//!   JSON replies. A queued player keeps one socket until seated; the service widens the queue
//!   from the player's continent to everyone.
//! - The peer: a seat opens the room's signal socket, and the two games find each other through it.
//!   The link between them is `engine_net`'s, over WebRTC, with a lane for messages, reliable and in
//!   order, and one for datagrams. `peer_connection` adds the deadlines, the order of what the game
//!   hears, and an end that loses no message.
//! - Bounds: a message is at most [`LARGEST_GAME_MESSAGE_BYTES`]. What a peer sends and the game does
//!   not take waits in queues of the link that have limits; then the peer has to wait, or the link
//!   ends.
//! - The connection log, through `log`, every line `online play: …`, and never an address of a
//!   player. How to read it is in `crates/netplay/online-play.md`, "Reading the connection log".
//!
//! What two transports say to each other is part of the online protocol: two builds whose
//! transports differ must carry different match key protocol versions
//! (`netplay::WIRE_PROTOCOL_VERSION`), so that they are never matched.
//!
//! It builds for native hosts and the PlayStation Vita, with rustls and no OpenSSL, and for
//! `wasm32-unknown-unknown` in a browser. It knows nothing of fights.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod event_outbox;
mod ice_configuration;
mod lobby_watch;
mod netplay_transport;
mod peer_connection;
mod room_signalling;
mod seat_note;
mod service_address;
mod web_socket;

/// Whether packets go straight to the other player or through a relay.
pub use engine_net::Path as PeerPath;
/// The largest message a game may send, in bytes.
pub use engine_net::MESSAGE_LIMIT as LARGEST_GAME_MESSAGE_BYTES;
pub use lobby_watch::LOBBY_REPLY_TIMEOUT_MILLISECONDS;
pub use netplay_transport::NetplayTransport;
pub use peer_connection::PEER_CONNECT_DEADLINE_MILLISECONDS;
pub use seat_note::SeatNote;
pub use web_socket::WEB_SOCKET_CONNECT_TIMEOUT;
