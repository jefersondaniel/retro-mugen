//! [`NetplayTransport`]: the host's side of the transport desk.

use netplay::{TransportDesk, TransportEvent, TransportFailure, TransportRequest};
use netplay_protocol::{LobbyReply, LARGEST_LOBBY_REPLY_BYTES};

use crate::closing_connections::ClosingConnections;
use crate::event_outbox::EventOutbox;
use crate::lobby_watch::{LobbyPurpose, LobbyStep, LobbyWatch};
use crate::peer_connection::{PeerConnection, PeerConnectionState};
use crate::peer_path::{PeerPath, SeatNote};
use crate::service_address::ServiceAddress;
use crate::web_socket::WebSocketConnection;

/// Carries a [`TransportDesk`] to the online service and to the peer, once a frame, without ever
/// waiting.
///
/// A request for a room or the queue opens the lobby's socket; the seat it brings opens the peer
/// connection. One thing is open at a time: a new room or queue request, or
/// [`TransportRequest::Leave`], closes what was open first, and nothing it had not told the game
/// yet is told afterwards. A peer connection left in the middle of its handshake is closed only
/// once the handshake is over (see `closing_connections`). Dropping the transport closes
/// everything; the threads it started on native end on their own, within the connect timeout at
/// worst, and on the web a handshake in flight is finished by a task of the page.
pub struct NetplayTransport {
    service: ServiceAddress,
    stage: TransportStage,
    /// A seat arrived since the host last asked.
    seat_note: Option<SeatNote>,
    outbox: EventOutbox,
    closing: ClosingConnections,
}

enum TransportStage {
    Idle,
    Lobby(LobbyStage),
    /// Boxed: a connection is several times the size of the other stages, and is made once.
    Peer(Box<PeerConnection>),
}

/// A room or queue request, waiting for its socket's replies.
struct LobbyStage {
    watch: LobbyWatch,
    connection: WebSocketConnection,
}

impl NetplayTransport {
    /// A transport to the service at `service`, its base address: `wss://host`, or
    /// `ws://127.0.0.1:8787` for one on this machine. Nothing is opened until the game asks.
    pub fn new(service: &str) -> Self {
        Self {
            service: ServiceAddress::new(service),
            stage: TransportStage::Idle,
            seat_note: None,
            outbox: EventOutbox::new(),
            closing: ClosingConnections::new(),
        }
    }

    /// Takes the requests the game left on `desk` and brings back what happened since the last
    /// call. Call it once a frame; `now_milliseconds` is any clock that only goes forward, which
    /// the transport's deadlines are measured on.
    ///
    /// The requests come first, so that a [`TransportRequest::Leave`] or a new room or queue
    /// request is obeyed before anything of what it closes is polled or told.
    pub fn carry(&mut self, desk: &mut TransportDesk, now_milliseconds: u64) {
        while let Some(request) = desk.next_request() {
            self.take_request(request, desk, now_milliseconds);
        }
        self.closing.drive(now_milliseconds);
        self.outbox.flush(desk);
        self.poll(desk, now_milliseconds);
        self.outbox.flush(desk);
    }

    /// Takes the requests the game left on `desk` since the last call, and brings back nothing
    /// else: for a host that calls it right after the game's update, so that a datagram the
    /// update wrote leaves in the same frame instead of waiting a frame for the next
    /// [`carry`](Self::carry), which must still be called once a frame. What a request fails
    /// with is told as `carry` tells it.
    pub fn send(&mut self, desk: &mut TransportDesk, now_milliseconds: u64) {
        while let Some(request) = desk.next_request() {
            self.take_request(request, desk, now_milliseconds);
        }
        if let TransportStage::Peer(peer) = &self.stage {
            peer.hand_over();
        }
        self.outbox.flush(desk);
    }

    /// Whether the connection to the other player is direct or relayed: nothing before the peer
    /// is connected, for about a second after, and on a host that cannot tell.
    pub fn peer_path(&self) -> Option<PeerPath> {
        match &self.stage {
            TransportStage::Peer(peer) => peer.path(),
            TransportStage::Idle | TransportStage::Lobby(_) => None,
        }
    }

    /// Once per seat the service gives: the relay it came with and what was left out of it. For
    /// the host's log; the game is not shown it.
    pub fn take_seat_note(&mut self) -> Option<SeatNote> {
        self.seat_note.take()
    }

    fn poll(&mut self, desk: &mut TransportDesk, now: u64) {
        let next_stage = match &mut self.stage {
            TransportStage::Idle => None,
            TransportStage::Lobby(lobby) => {
                let next_stage = lobby.poll(&self.service, &mut self.outbox, now);
                if let Some(TransportStage::Peer(peer)) = &next_stage {
                    self.seat_note = Some(peer.seat_note());
                }
                next_stage
            }
            TransportStage::Peer(peer) => match peer.poll(desk, &mut self.outbox, now) {
                PeerConnectionState::Open => None,
                PeerConnectionState::Ended => Some(TransportStage::Idle),
            },
        };
        if let Some(stage) = next_stage {
            self.replace_stage(stage, now);
        }
    }

    /// Moves to `stage`, closing what was open: a peer connection through `closing`.
    fn replace_stage(&mut self, stage: TransportStage, now: u64) {
        if let TransportStage::Peer(connection) = std::mem::replace(&mut self.stage, stage) {
            self.closing.retire(*connection, now);
        }
    }

    fn take_request(&mut self, request: TransportRequest, desk: &mut TransportDesk, now: u64) {
        match request {
            TransportRequest::CreateRoom { key } => {
                let address = self.service.create_room(&key);
                self.open_lobby(LobbyPurpose::Room, address, desk, now);
            }
            TransportRequest::JoinRoom { code, key } => {
                let address = self.service.join_room(code, &key);
                self.open_lobby(LobbyPurpose::Room, address, desk, now);
            }
            TransportRequest::JoinQueue { key } => {
                let address = self.service.queue(&key);
                self.open_lobby(LobbyPurpose::Queue, address, desk, now);
            }
            TransportRequest::Leave => self.leave(now),
            TransportRequest::Message(message) => {
                let sent = match &mut self.stage {
                    TransportStage::Peer(peer) => peer.send_message(message),
                    TransportStage::Idle | TransportStage::Lobby(_) => Err(TransportFailure::NoPeer),
                };
                if let Err(failure) = sent {
                    self.outbox.push(TransportEvent::Failed(failure));
                }
            }
            TransportRequest::Datagram(datagram) => {
                if let TransportStage::Peer(peer) = &mut self.stage {
                    peer.send_datagram(&datagram);
                }
            }
        }
    }

    /// Closes what is open and forgets what it had not told the game yet.
    fn leave(&mut self, now: u64) {
        self.replace_stage(TransportStage::Idle, now);
        self.outbox.clear();
    }

    /// Starts a new attempt. Every event still on the desk was brought before the request, by
    /// what it replaces or by an attempt that ended unread, so none of it is the new attempt's: a
    /// stale `PeerLeft` would end it.
    fn open_lobby(&mut self, purpose: LobbyPurpose, address: String, desk: &mut TransportDesk, now: u64) {
        self.leave(now);
        desk.discard_waiting_events();
        self.stage = TransportStage::Lobby(LobbyStage {
            watch: LobbyWatch::new(purpose, now),
            connection: WebSocketConnection::open(address, LARGEST_LOBBY_REPLY_BYTES),
        });
    }
}

#[cfg(target_arch = "wasm32")]
impl Drop for NetplayTransport {
    fn drop(&mut self) {
        let mut closing = std::mem::replace(&mut self.closing, ClosingConnections::new());
        if let TransportStage::Peer(connection) = std::mem::replace(&mut self.stage, TransportStage::Idle) {
            // The task's clock starts at zero.
            closing.retire(*connection, 0);
        }
        crate::closing_connections::finish_in_background(closing);
    }
}

impl LobbyStage {
    /// The stage that follows, once the lobby is done with.
    fn poll(&mut self, service: &ServiceAddress, outbox: &mut EventOutbox, now: u64) -> Option<TransportStage> {
        while let Some(event) = self.connection.next_event() {
            let step = self.watch.socket_event(event, now);
            if let Some(stage) = self.take_step(step, service, outbox) {
                return Some(stage);
            }
        }
        let step = self.watch.tick(now);
        self.take_step(step, service, outbox)
    }

    fn take_step(
        &mut self,
        step: LobbyStep,
        service: &ServiceAddress,
        outbox: &mut EventOutbox,
    ) -> Option<TransportStage> {
        match step {
            LobbyStep::Wait => None,
            LobbyStep::Queued => {
                outbox.push(TransportEvent::Lobby(LobbyReply::Queued));
                None
            }
            LobbyStep::Seated(seat) => {
                let peer = PeerConnection::open(service.signal(seat.code, &seat.token), &seat);
                outbox.push(TransportEvent::Lobby(LobbyReply::Seated(seat)));
                Some(TransportStage::Peer(Box::new(peer)))
            }
            LobbyStep::Refused(refusal) => {
                outbox.push(TransportEvent::Lobby(LobbyReply::Refused(refusal)));
                Some(TransportStage::Idle)
            }
            LobbyStep::Failed(failure) => {
                outbox.push(TransportEvent::Failed(failure));
                Some(TransportStage::Idle)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use netplay_protocol::{GameDataDigest, MatchKey, Refusal};

    use super::*;
    use crate::web_socket::WebSocketEvent;

    const NOW: u64 = 1_000;

    /// A transport waiting on a lobby socket that is only a pair of channels, with `events` already
    /// on it.
    fn transport_with_lobby_events(events: &[WebSocketEvent]) -> NetplayTransport {
        let (outgoing, _sent) = futures::channel::mpsc::unbounded();
        let (incoming_sender, incoming) = futures::channel::mpsc::unbounded();
        for event in events {
            incoming_sender.unbounded_send(event.clone()).unwrap();
        }
        let mut transport = NetplayTransport::new("ws://127.0.0.1:8787");
        transport.stage = TransportStage::Lobby(LobbyStage {
            watch: LobbyWatch::new(LobbyPurpose::Room, NOW),
            connection: WebSocketConnection { outgoing, incoming },
        });
        transport
    }

    fn refused() -> WebSocketEvent {
        WebSocketEvent::Text(serde_json::to_string(&LobbyReply::Refused(Refusal::RoomFull)).unwrap())
    }

    #[test]
    fn delivers_a_reply_when_nothing_was_left() {
        let mut transport = transport_with_lobby_events(&[WebSocketEvent::Opened, refused()]);
        let mut desk = TransportDesk::new();
        transport.carry(&mut desk, NOW);
        assert_eq!(
            desk.next_event(),
            Some(TransportEvent::Lobby(LobbyReply::Refused(Refusal::RoomFull)))
        );
    }

    #[test]
    fn sending_takes_the_requests_and_brings_nothing() {
        let mut transport = transport_with_lobby_events(&[WebSocketEvent::Opened, refused()]);
        let mut desk = TransportDesk::new();
        desk.request(TransportRequest::Message(vec![1])).unwrap();
        transport.send(&mut desk, NOW);
        assert_eq!(desk.waiting_requests(), 0);
        // The request's failure is told; the lobby's reply waits for the next carry.
        assert_eq!(
            desk.next_event(),
            Some(TransportEvent::Failed(TransportFailure::NoPeer))
        );
        assert_eq!(desk.next_event(), None);
        transport.carry(&mut desk, NOW);
        assert_eq!(
            desk.next_event(),
            Some(TransportEvent::Lobby(LobbyReply::Refused(Refusal::RoomFull)))
        );
    }

    #[test]
    fn tells_nothing_of_what_was_left() {
        let mut transport = transport_with_lobby_events(&[WebSocketEvent::Opened, refused()]);
        let mut desk = TransportDesk::new();
        desk.request(TransportRequest::Leave).unwrap();
        transport.carry(&mut desk, NOW);
        transport.carry(&mut desk, NOW);
        assert_eq!(desk.next_event(), None);
        assert!(matches!(transport.stage, TransportStage::Idle));
    }

    #[test]
    fn a_new_attempt_does_not_see_the_events_of_the_last() {
        let mut transport = transport_with_lobby_events(&[WebSocketEvent::Opened]);
        let mut desk = TransportDesk::new();
        desk.deliver(TransportEvent::PeerLeft).unwrap();
        desk.request(TransportRequest::CreateRoom {
            key: MatchKey {
                protocol_version: 1,
                engine_version: "0.1.0".into(),
                game_data_digest: GameDataDigest::from_bytes([0; 32]),
            },
        })
        .unwrap();
        // An address that is not one: the new socket fails before it touches the network.
        transport.service = ServiceAddress::new("not an address");
        transport.carry(&mut desk, NOW);
        assert_ne!(desk.next_event(), Some(TransportEvent::PeerLeft));
    }

    #[test]
    fn forgets_what_waited_for_room_when_left() {
        let mut transport = transport_with_lobby_events(&[WebSocketEvent::Opened]);
        let mut desk = TransportDesk::new();
        for _ in 0..netplay::TRANSPORT_QUEUE_CAPACITY {
            desk.deliver(TransportEvent::PeerLeft).unwrap();
        }
        // No room on the desk: the failure waits in the transport.
        desk.request(TransportRequest::Message(vec![1])).unwrap();
        transport.carry(&mut desk, NOW);
        while desk.next_event().is_some() {}
        desk.request(TransportRequest::Leave).unwrap();
        transport.carry(&mut desk, NOW);
        assert_eq!(desk.next_event(), None);
    }
}
