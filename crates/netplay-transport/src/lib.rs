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
//! - The peer: a seat opens a WebRTC connection to the other seat through `matchbox_socket`,
//!   signalled through the room. Channel 0 is reliable and ordered, for messages; channel 1 is
//!   unreliable and unordered, for datagrams. The transport gives the handshake a deadline, which
//!   matchbox does not.
//! - The greeting: once matchbox says the peer connected, the two transports greet each other on
//!   the reliable lane ("ready", and an acknowledgement of each), and the game is told
//!   `PeerConnected` only when both ways are done. Until then nothing of the game's crosses. Every
//!   reliable packet starts with a byte that says whether it is the game's message or the
//!   transport's own.
//! - Bounds: a peer's messages are held within [`LARGEST_GAME_MESSAGE_BYTES`] each, and
//!   [`MOST_WAITING_MESSAGES`] and [`MOST_WAITING_BYTES`] in all. A peer whose game data goes
//!   past one is let go: `PeerLeft` once the game knows it, `Failed(CannotReachPeer)` while
//!   greeting. The transport's own packets never count. At most [`MOST_RELIABLE_PACKETS_PER_FRAME`]
//!   are read in a frame, the rest the next; a peer that still leaves more waiting after
//!   [`MOST_FRAMES_BEHIND`] frames in a row is let go the same way, and after it leaves at most
//!   [`MOST_PACKETS_READ_AFTER_LEAVING`] more are read. matchbox queues what arrives without a
//!   bound of its own, below the transport, so memory is bounded by what a peer can send in those
//!   frames (about a second), not absolutely.
//! - The connection log, through `log`, every line `online play: …`: the signaller writes the
//!   handshake's steps as their frames pass (`handshake_timeline`, the candidates only counted by
//!   `candidate_summary`, never an address), the peer connection its outcome, and in a browser
//!   `browser_peer_watch` follows the browser's own peer connections. How to read it is in
//!   `crates/netplay/online-play.md`, "Reading the connection log".
//!
//! What two transports say to each other is part of the online protocol: two builds whose
//! transports differ must carry different match key protocol versions
//! (`netplay::WIRE_PROTOCOL_VERSION`), so that they are never matched.
//!
//! It builds for native hosts, with rustls and no OpenSSL, and for `wasm32-unknown-unknown` in a
//! browser. It knows nothing of fights.
//!
//! On Android before 7.0 (API 24) the system cannot list its network interfaces, which a peer
//! connection needs: [`can_discover_network_interfaces`] says so, and a host there offers no online
//! play. The crate defines `getifaddrs` itself on Android, so that it still loads there.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

#[cfg(target_arch = "wasm32")]
mod browser_peer_watch;
mod candidate_summary;
mod closing_connections;
mod event_outbox;
mod handshake_timeline;
mod ice_configuration;
mod lobby_watch;
mod message_loop;
mod netplay_transport;
mod network_interfaces;
mod peer_connection;
mod peer_path;
mod peer_watch;
mod reliable_inbox;
mod reliable_packet;
mod reliable_reader;
mod service_address;
mod service_signaller;
mod transport_clock;
mod web_socket;

pub use lobby_watch::LOBBY_REPLY_TIMEOUT_MILLISECONDS;
pub use netplay_transport::NetplayTransport;
pub use network_interfaces::can_discover_network_interfaces;
pub use peer_path::{PeerPath, SeatNote};
pub use peer_watch::PEER_CONNECT_DEADLINE_MILLISECONDS;
pub use reliable_inbox::{LARGEST_GAME_MESSAGE_BYTES, MOST_WAITING_BYTES, MOST_WAITING_MESSAGES};
pub use reliable_reader::{MOST_FRAMES_BEHIND, MOST_PACKETS_READ_AFTER_LEAVING, MOST_RELIABLE_PACKETS_PER_FRAME};
pub use web_socket::WEB_SOCKET_CONNECT_TIMEOUT;
