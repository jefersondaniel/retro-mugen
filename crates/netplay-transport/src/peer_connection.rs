//! [`PeerConnection`]: the connection to the other seat, from the room's signal socket to the link's
//! end.
//!
//! The link is `engine_net`'s, which runs on its own: on a thread on native hosts, in the browser on
//! the web. This is what the game adds to it:
//!
//! - **Who waits how long.** A seat whose room has the other player already expects them, and has
//!   [`PEER_CONNECT_DEADLINE_MILLISECONDS`] from the moment its signal socket opens. The one who made
//!   the room waits as long as they like, and the deadline starts when the other player comes.
//! - **The signal socket** ([`RoomSignalling`] reads it). Losing it before the two games are
//!   connected ends the attempt at once: the room tells the other game, which gives up too. Once they
//!   are connected they go on without it. It stays open until the end, though, because the other game
//!   may connect a moment later than this one.
//! - **Order.** A message the link has no room for waits and keeps its place. What the other player
//!   sent reaches the game before the news that they left.
//! - **Leaving.** Messages the link took arrive before it ends ([`PeerConnection::leave`]).
//!
//! The connection log is written here, each line `online play: …`. `crates/netplay/online-play.md`
//! says how to read it.

use std::collections::VecDeque;
use std::time::Duration;

use engine_net::{CloseReason, Event, Link, LinkConfig, Path, SendError, Server, Side};
use netplay::{DatagramBytes, TransportDesk, TransportEvent, TransportFailure};
use netplay_protocol::Seat;

use crate::event_outbox::EventOutbox;
use crate::room_signalling::{RoomEvent, RoomRequest, RoomSignalling, RoomStep};
use crate::web_socket::{WebSocketConnection, WebSocketEvent, WEB_SOCKET_CONNECT_TIMEOUT};

/// How long the peer may take to connect once it is known to be there. A direct connection between
/// two machines that can reach each other takes a second or two.
pub const PEER_CONNECT_DEADLINE_MILLISECONDS: u64 = 30_000;

/// How long the link may hear nothing of the other game. It is as long as the longest step of a match
/// with a limit, picking a character, because a browser may stop a page that is out of sight. The
/// match has its own, shorter limits for a player who does nothing. A player whose machine or network
/// is gone is noticed in about half a minute all the same: no packet gets through to them.
const SILENCE_LIMIT: Duration = Duration::from_secs(180);

/// How long a connection that is left may take to hand over its last messages.
const FAREWELL_LIMIT_MILLISECONDS: u64 = 2_000;

/// How often the room hears from this seat.
const KEEP_ALIVE_INTERVAL_MILLISECONDS: u64 = 10_000;

/// How often the link is asked which way its packets go. It can change during a match.
const PATH_LOOK_INTERVAL_MILLISECONDS: u64 = 1_000;

/// The longest signalling frame read. The service passes on frames of at most 16 KiB from the
/// other seat (`LARGEST_TEXT_FRAME` in `lobby-service`), wrapped with the sender's id.
const LARGEST_SIGNAL_FRAME_BYTES: usize = 32 * 1024;

/// How many events may wait for the game before the link is read no further. It then lets the other
/// side wait, and keeps only the newest datagrams.
const MOST_WAITING_EVENTS: usize = 64;

const SOCKET_TIMEOUT_MILLISECONDS: u64 = WEB_SOCKET_CONNECT_TIMEOUT.as_millis() as u64;

/// What a frame's polling found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PeerConnectionState {
    Open,
    /// The peer left, could not be reached, or the signalling ended; the events say which.
    Ended,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SignalSocket {
    Opening { since: u64 },
    Open { next_keep_alive: u64 },
    Lost,
}

pub(crate) struct PeerConnection {
    socket: WebSocketConnection,
    socket_state: SignalSocket,
    /// Why the signal socket was lost, until the link was asked whether that matters.
    socket_failure: Option<TransportFailure>,
    room: RoomSignalling,
    /// The other seat is taken already.
    expects_peer: bool,
    /// When the peer was known to be there.
    peer_known_at: Option<u64>,
    /// The peer's signal socket closed.
    peer_gone: bool,
    servers: Vec<Server>,
    /// From the moment the peer is there.
    link: Option<Link>,
    connected: bool,
    /// The game has taken [`TransportEvent::PeerConnected`]: no datagram may come before.
    connected_told: bool,
    /// Messages the link had no room for yet, in order.
    unsent: VecDeque<Vec<u8>>,
    path: Option<Path>,
    next_path_look: u64,
    /// The link was asked to end, once `unsent` is empty.
    finish_asked: bool,
    leave_by: u64,
}

impl PeerConnection {
    /// Starts connecting to the other seat of `seat`'s room through its signal socket at
    /// `signal_address`, over `servers`, and returns at once.
    pub(crate) fn open(signal_address: String, seat: &Seat, servers: Vec<Server>, now: u64) -> Self {
        let socket = WebSocketConnection::open(signal_address, LARGEST_SIGNAL_FRAME_BYTES);
        // The second seat, and both seats of a queue, find the other seat taken already.
        Self::over(socket, seat.seat != 0 || seat.quick_match, servers, now)
    }

    fn over(socket: WebSocketConnection, expects_peer: bool, servers: Vec<Server>, now: u64) -> Self {
        Self {
            socket,
            socket_state: SignalSocket::Opening { since: now },
            socket_failure: None,
            room: RoomSignalling::default(),
            expects_peer,
            peer_known_at: None,
            peer_gone: false,
            servers,
            link: None,
            connected: false,
            connected_told: false,
            unsent: VecDeque::new(),
            path: None,
            next_path_look: now,
            finish_asked: false,
            leave_by: 0,
        }
    }

    /// Which way the packets go, once the link knows.
    pub(crate) fn path(&self) -> Option<Path> {
        self.path
    }

    /// Brings in what came since the last frame.
    pub(crate) fn poll(&mut self, desk: &mut TransportDesk, outbox: &mut EventOutbox, now: u64) -> PeerConnectionState {
        self.poll_socket(now);
        self.send_unsent();
        // The link first: it may have connected since the last frame, and then needs no socket.
        let closed = self.poll_link(desk, outbox, now);
        let ended = closed.or_else(|| self.socket_lost()).or_else(|| self.overdue(now));
        if let Some(event) = ended {
            outbox.push(event);
            return PeerConnectionState::Ended;
        }
        self.look_at_path(now);
        PeerConnectionState::Open
    }

    /// Reads the signal socket, and keeps it open.
    fn poll_socket(&mut self, now: u64) {
        while let Some(event) = self.socket.next_event() {
            match event {
                WebSocketEvent::Opened => {
                    log::info!("online play: the signal socket is open");
                    self.socket_state = SignalSocket::Open {
                        next_keep_alive: now + KEEP_ALIVE_INTERVAL_MILLISECONDS,
                    };
                    if self.expects_peer {
                        self.peer_known_at.get_or_insert(now);
                    }
                }
                WebSocketEvent::Text(text) => match serde_json::from_str::<RoomEvent>(&text) {
                    Ok(event) => self.room_event(event, now),
                    Err(_) => log::warn!("online play: a frame of the signal socket was not understood"),
                },
                WebSocketEvent::WrongClock => self.lose_socket(TransportFailure::WrongClock),
                WebSocketEvent::TooLong(_) | WebSocketEvent::Closed | WebSocketEvent::Failed => {
                    self.lose_socket(match self.socket_state {
                        SignalSocket::Opening { .. } => TransportFailure::ServiceUnreachable,
                        SignalSocket::Open { .. } | SignalSocket::Lost => TransportFailure::ServiceClosed,
                    });
                }
            }
        }
        match &mut self.socket_state {
            SignalSocket::Opening { since } if now.saturating_sub(*since) >= SOCKET_TIMEOUT_MILLISECONDS => {
                self.lose_socket(TransportFailure::ServiceUnreachable);
            }
            SignalSocket::Open { next_keep_alive } if now >= *next_keep_alive => {
                *next_keep_alive = now + KEEP_ALIVE_INTERVAL_MILLISECONDS;
                self.tell_room(&RoomRequest::KeepAlive);
            }
            _ => {}
        }
    }

    fn lose_socket(&mut self, failure: TransportFailure) {
        if self.socket_state != SignalSocket::Lost {
            self.socket_state = SignalSocket::Lost;
            self.socket_failure = Some(failure);
        }
    }

    /// The end of an attempt whose signal socket was lost before the two games were connected.
    fn socket_lost(&mut self) -> Option<TransportEvent> {
        let failure = self.socket_failure.take()?;
        if self.connected {
            log::info!("online play: the signal socket closed; the connection goes on without it");
            return None;
        }
        log::warn!("online play: the signal socket was lost before the two games were connected: {failure:?}");
        Some(TransportEvent::Failed(failure))
    }

    fn room_event(&mut self, event: RoomEvent, now: u64) {
        match self.room.event(event) {
            RoomStep::Wait => {}
            RoomStep::Meet { side, signal } => {
                let does = match side {
                    Side::Offer => "offers",
                    Side::Answer => "answers",
                };
                log::info!("online play: the other player is there; this game {does} the connection");
                let known_at = *self.peer_known_at.get_or_insert(now);
                let passed = now.saturating_sub(known_at);
                let mut config = LinkConfig::new(side);
                config.connect_timeout =
                    Duration::from_millis(PEER_CONNECT_DEADLINE_MILLISECONDS.saturating_sub(passed));
                config.silence_timeout = SILENCE_LIMIT;
                config.servers = std::mem::take(&mut self.servers);
                let link = self.link.insert(Link::new(config));
                if let Some(signal) = signal {
                    link.signal(&signal);
                }
            }
            RoomStep::Signal(signal) => {
                if let Some(link) = &mut self.link {
                    link.signal(&signal);
                }
            }
            RoomStep::PeerGone => self.peer_gone = true,
        }
    }

    fn tell_room(&self, request: &RoomRequest) {
        if let Ok(text) = serde_json::to_string(request) {
            let _ = self.socket.outgoing.unbounded_send(text);
        }
    }

    /// Reads the link while the game keeps up. Returns the event that ends the connection.
    fn poll_link(&mut self, desk: &mut TransportDesk, outbox: &mut EventOutbox, now: u64) -> Option<TransportEvent> {
        while outbox.len() < MOST_WAITING_EVENTS {
            let Some(event) = self.link.as_mut().and_then(Link::poll) else {
                break;
            };
            match event {
                Event::Signal(signal) => {
                    if let Some(request) = self.room.request(signal) {
                        self.tell_room(&request);
                    }
                }
                Event::Connected => {
                    let took = now.saturating_sub(self.peer_known_at.unwrap_or(now));
                    log::info!(
                        "online play: connected to the other player, {took} ms after they were known to be there"
                    );
                    self.connected = true;
                    self.next_path_look = now;
                    outbox.push(TransportEvent::PeerConnected);
                }
                Event::Message(message) => outbox.push(TransportEvent::Message(message)),
                Event::Datagram(datagram) => {
                    let datagram = DatagramBytes::from_slice(&datagram).filter(|_| self.connected_told);
                    if let Some(datagram) = datagram {
                        let _ = desk.deliver(TransportEvent::Datagram(datagram));
                    }
                }
                Event::Closed(reason) => return Some(self.link_closed(&reason)),
            }
            outbox.flush(desk);
            self.connected_told |= self.connected && outbox.is_empty();
        }
        None
    }

    fn link_closed(&self, reason: &CloseReason) -> TransportEvent {
        if self.connected {
            log::info!("online play: the connection to the other player ended: {reason}");
            return TransportEvent::PeerLeft;
        }
        log::warn!("online play: the other player was not reached: {reason}");
        TransportEvent::Failed(TransportFailure::CannotReachPeer)
    }

    /// The end of an attempt that did not connect: the peer went away, or never came. A link has
    /// the same deadline itself, and says more about it.
    fn overdue(&self, now: u64) -> Option<TransportEvent> {
        let deadline = self.peer_known_at? + PEER_CONNECT_DEADLINE_MILLISECONDS;
        let reason = match self.link {
            _ if self.connected => return None,
            _ if self.peer_gone => "they left before the connection was made",
            None if now >= deadline => "they did not come to the room in time",
            _ => return None,
        };
        log::warn!("online play: the other player was not reached: {reason}");
        Some(TransportEvent::Failed(TransportFailure::CannotReachPeer))
    }

    fn look_at_path(&mut self, now: u64) {
        if !self.connected || now < self.next_path_look {
            return;
        }
        self.next_path_look = now + PATH_LOOK_INTERVAL_MILLISECONDS;
        let path = self.link.as_mut().and_then(Link::path);
        if path.is_some() && path != self.path {
            self.path = path;
            match path {
                Some(Path::Relayed) => log::info!("online play: the connection goes through a relay"),
                _ => log::info!("online play: the connection is direct"),
            }
        }
    }

    /// Sends `message`, or says there is no peer to send it to.
    pub(crate) fn send_message(&mut self, message: Vec<u8>) -> Result<(), TransportFailure> {
        if !self.connected {
            return Err(TransportFailure::NoPeer);
        }
        self.unsent.push_back(message);
        self.send_unsent();
        Ok(())
    }

    /// Gives the link the messages that wait, as many as it takes now.
    fn send_unsent(&mut self) {
        let Some(link) = &mut self.link else {
            return;
        };
        while let Some(message) = self.unsent.front() {
            match link.send_message(message) {
                Ok(()) => {
                    self.unsent.pop_front();
                }
                Err(error) => {
                    if matches!(error, SendError::TooLarge { .. }) {
                        // No message may be missing between two others.
                        log::error!("online play: a message can't be sent: {error}");
                        link.close();
                    }
                    return;
                }
            }
        }
    }

    /// Sends `datagram`, or drops it while there is no peer.
    pub(crate) fn send_datagram(&mut self, datagram: &DatagramBytes) {
        if let Some(link) = self.link.as_mut().filter(|_| self.connected) {
            let _ = link.send_datagram(datagram.as_slice());
        }
    }

    /// Starts to end the connection, for a game that is done with it. It has to be driven with
    /// [`drive_out`](Self::drive_out) from then on.
    pub(crate) fn leave(&mut self, now: u64) {
        self.leave_by = now + FAREWELL_LIMIT_MILLISECONDS;
    }

    /// Hands over the last messages of a connection that was left, and says whether it may be
    /// dropped. One that never connected has none.
    pub(crate) fn drive_out(&mut self, now: u64) -> bool {
        self.send_unsent();
        let Some(link) = self.link.as_mut().filter(|_| self.connected) else {
            return true;
        };
        if self.unsent.is_empty() && !self.finish_asked {
            self.finish_asked = true;
            link.finish(Duration::from_millis(self.leave_by.saturating_sub(now)));
        }
        let closed = std::iter::from_fn(|| link.poll()).any(|event| matches!(event, Event::Closed(_)));
        closed || now >= self.leave_by
    }
}

#[cfg(test)]
#[path = "peer_connection/tests.rs"]
mod tests;
