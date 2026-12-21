//! [`Room`]: one Durable Object per invite code. It holds the match key, the two seats' tokens and
//! the seats' signal sockets, and deletes itself [`ROOM_LIFETIME`] after it was made.

use netplay_protocol::{MatchKey, Refusal};
use serde::{Deserialize, Serialize};
use worker::{
    durable_object, wasm_bindgen, Date, DurableObject, Env, Error, Request, Response, ResponseBuilder, Result, State,
    WebSocket, WebSocketIncomingMessage, WebSocketPair,
};

use crate::close_codes::{
    GOING_AWAY, MESSAGE_TOO_BIG, NORMAL_CLOSURE, POLICY_VIOLATION, SERVICE_RESTART, UNSUPPORTED_DATA,
};
use crate::limits::{LARGEST_TEXT_FRAME, ROOM_LIFETIME};
use crate::room_messages::{
    CreateOutcome, CreateRoom, JoinOutcome, JoinRoom, CREATE_PATH, FIRST_SEAT, JOIN_PATH, SEATS, SECOND_SEAT,
    SIGNAL_PATH, TOKEN_FIELD,
};
use crate::secrets::{new_peer_id, new_seat_token, tokens_match};
use crate::signalling::{PeerEvent, PeerRequest, SignalPeer};

/// The storage key of the room's [`RoomRecord`].
const RECORD_KEY: &str = "room";
/// The tag each signal socket carries for its seat, so the room finds the other seat's socket.
const SEAT_TAGS: [&str; SEATS] = ["seat-0", "seat-1"];

const STATUS_SWITCHING_PROTOCOLS: u16 = 101;
const STATUS_BAD_REQUEST: u16 = 400;
const STATUS_FORBIDDEN: u16 = 403;
const STATUS_NOT_FOUND: u16 = 404;
const STATUS_CONFLICT: u16 = 409;

/// What a room keeps in its storage.
#[derive(Serialize, Deserialize)]
struct RoomRecord {
    match_key: MatchKey,
    tokens: [String; SEATS],
    quick_match: bool,
    second_seat_taken: bool,
    /// When the room's alarm deletes it, in seconds since the Unix epoch. Absent in a room an
    /// older version made.
    #[serde(default)]
    expires_at_seconds: Option<u64>,
}

#[durable_object]
pub struct Room {
    state: State,
}

impl DurableObject for Room {
    fn new(state: State, _env: Env) -> Self {
        Self { state }
    }

    async fn fetch(&self, mut request: Request) -> Result<Response> {
        match request.path().as_str() {
            CREATE_PATH => self.create(request.json().await?).await,
            JOIN_PATH => self.join(request.json().await?).await,
            SIGNAL_PATH => self.open_signal_socket(&request).await,
            _ => Response::error("not found", STATUS_NOT_FOUND),
        }
    }

    async fn alarm(&self) -> Result<Response> {
        for socket in self.state.get_websockets() {
            let _ = socket.close(Some(GOING_AWAY), Some("the room has closed"));
        }
        self.state.storage().delete_all().await?;
        Response::empty()
    }

    async fn websocket_message(&self, socket: WebSocket, message: WebSocketIncomingMessage) -> Result<()> {
        let text = match message {
            WebSocketIncomingMessage::String(text) => text,
            WebSocketIncomingMessage::Binary(_) => return close(&socket, UNSUPPORTED_DATA, "text only"),
        };
        if text.len() > LARGEST_TEXT_FRAME {
            return close(&socket, MESSAGE_TOO_BIG, "frame too large");
        }
        let Ok(request) = serde_json::from_str::<PeerRequest>(&text) else {
            return close(&socket, POLICY_VIOLATION, "not a signalling message");
        };
        let PeerRequest::Signal { receiver, data } = request else {
            return Ok(());
        };
        let Some(sender) = readable_peer(&socket) else {
            return Ok(());
        };
        let event = serde_json::to_string(&PeerEvent::Signal {
            sender: &sender.peer_id,
            data,
        })?;
        for (other, peer) in self.other_seat_peers(sender.seat) {
            if peer.peer_id == receiver {
                let _ = other.send_with_str(&event);
            }
        }
        Ok(())
    }

    async fn websocket_close(&self, socket: WebSocket, _code: usize, _reason: String, _was_clean: bool) -> Result<()> {
        self.leave(&socket)
    }

    async fn websocket_error(&self, socket: WebSocket, _error: Error) -> Result<()> {
        self.leave(&socket)
    }
}

impl Room {
    async fn record(&self) -> Result<Option<RoomRecord>> {
        self.state.storage().get(RECORD_KEY).await
    }

    /// When the room's alarm rings, in seconds since the Unix epoch, when it can be read.
    async fn alarm_seconds(&self) -> Option<u64> {
        let milliseconds = self.state.storage().get_alarm().await.ok().flatten()?;
        u64::try_from(milliseconds)
            .ok()
            .map(|milliseconds| milliseconds / MILLISECONDS_PER_SECOND)
    }

    async fn create(&self, request: CreateRoom) -> Result<Response> {
        if self.record().await?.is_some() {
            return Response::from_json(&CreateOutcome::CodeInUse);
        }
        let tokens = [new_seat_token()?, new_seat_token()?];
        let expires_at_seconds = now_seconds().saturating_add(ROOM_LIFETIME.as_secs());
        let record = RoomRecord {
            match_key: request.match_key,
            tokens: tokens.clone(),
            quick_match: request.quick_match,
            second_seat_taken: request.quick_match,
            expires_at_seconds: Some(expires_at_seconds),
        };
        // The expiry first: if writing the record then fails, the alarm finds nothing to delete,
        // and no record is ever left without an expiry.
        self.state.storage().set_alarm(ROOM_LIFETIME).await?;
        self.state.storage().put(RECORD_KEY, &record).await?;
        Response::from_json(&CreateOutcome::Created {
            tokens,
            expires_at_seconds: Some(expires_at_seconds),
        })
    }

    async fn join(&self, request: JoinRoom) -> Result<Response> {
        let Some(mut record) = self.record().await? else {
            return Response::from_json(&JoinOutcome::Refused(Refusal::RoomNotFound));
        };
        if record.second_seat_taken {
            return Response::from_json(&JoinOutcome::Refused(Refusal::RoomFull));
        }
        if let Some(refusal) = record.match_key.refusal_to_join(&request.match_key) {
            return Response::from_json(&JoinOutcome::Refused(refusal));
        }
        record.second_seat_taken = true;
        self.state.storage().put(RECORD_KEY, &record).await?;
        // A room an older version made has no expiry of its own: its alarm is when it ends. When
        // that cannot be read either, the seat gets no relay rather than one that outlives it.
        let expires_at_seconds = match record.expires_at_seconds {
            Some(expires_at_seconds) => Some(expires_at_seconds),
            None => self.alarm_seconds().await,
        };
        Response::from_json(&JoinOutcome::Joined {
            token: record.tokens[SECOND_SEAT].clone(),
            expires_at_seconds,
        })
    }

    /// A seat's signal socket. Refused before the upgrade: a bad token with 403, a seat that already
    /// has a socket with 409. The newcomer is told its id; the seat already there is told about it.
    async fn open_signal_socket(&self, request: &Request) -> Result<Response> {
        let Some(record) = self.record().await? else {
            return Response::error("no such room", STATUS_NOT_FOUND);
        };
        let url = request.url()?;
        let Some((_, token)) = url.query_pairs().find(|(name, _)| name == TOKEN_FIELD) else {
            return Response::error("no token", STATUS_BAD_REQUEST);
        };
        let seat = match (
            tokens_match(&record.tokens[FIRST_SEAT], &token),
            tokens_match(&record.tokens[SECOND_SEAT], &token),
        ) {
            (true, _) => FIRST_SEAT,
            (_, true) if record.second_seat_taken => SECOND_SEAT,
            _ => return Response::error("bad token", STATUS_FORBIDDEN),
        };
        if !self.seat_peers(seat).is_empty() {
            return Response::error("the seat is connected already", STATUS_CONFLICT);
        }

        let pair = WebSocketPair::new()?;
        let peer_id = new_peer_id()?;
        self.state.accept_websocket_with_tags(&pair.server, &[SEAT_TAGS[seat]]);
        pair.server.serialize_attachment(SignalPeer {
            seat,
            peer_id: peer_id.clone(),
        })?;
        pair.server
            .send_with_str(serde_json::to_string(&PeerEvent::IdAssigned(&peer_id))?)?;
        let arrival = serde_json::to_string(&PeerEvent::NewPeer(&peer_id))?;
        for (other, _) in self.other_seat_peers(seat) {
            let _ = other.send_with_str(&arrival);
        }
        Ok(ResponseBuilder::new()
            .with_status(STATUS_SWITCHING_PROTOCOLS)
            .with_websocket(pair.client)
            .empty())
    }

    /// A seat's signal sockets that this version can read. One it cannot read is closed, so it never
    /// holds the seat against its client connecting again.
    /// Nothing for a seat outside the room.
    fn seat_peers(&self, seat: usize) -> Vec<(WebSocket, SignalPeer)> {
        let Some(tag) = SEAT_TAGS.get(seat) else {
            return Vec::new();
        };
        self.state
            .get_websockets_with_tag(tag)
            .into_iter()
            .filter_map(|socket| readable_peer(&socket).map(|peer| (socket, peer)))
            .collect()
    }

    /// The signal sockets of the seat that is not `seat`; nothing for a seat outside the room.
    fn other_seat_peers(&self, seat: usize) -> Vec<(WebSocket, SignalPeer)> {
        match (SEATS - 1).checked_sub(seat) {
            Some(other_seat) => self.seat_peers(other_seat),
            None => Vec::new(),
        }
    }

    /// Tells the other seat that this socket's peer has gone, and finishes the close.
    fn leave(&self, socket: &WebSocket) -> Result<()> {
        if let Some(peer) = readable_peer(socket) {
            let departure = serde_json::to_string(&PeerEvent::PeerLeft(&peer.peer_id))?;
            for (other, _) in self.other_seat_peers(peer.seat) {
                let _ = other.send_with_str(&departure);
            }
        }
        let _ = socket.close(Some(NORMAL_CLOSURE), Some("closed"));
        Ok(())
    }
}

/// What a signal socket remembers, or nothing when it was written by a version of the service that
/// this one cannot read: that socket is closed and its client connects again.
fn readable_peer(socket: &WebSocket) -> Option<SignalPeer> {
    match socket.deserialize_attachment::<SignalPeer>() {
        Ok(Some(peer)) if peer.seat < SEATS => Some(peer),
        _ => {
            let _ = socket.close(Some(SERVICE_RESTART), Some("the service was updated; connect again"));
            None
        }
    }
}

const MILLISECONDS_PER_SECOND: u64 = 1_000;

fn now_seconds() -> u64 {
    Date::now().as_millis() / MILLISECONDS_PER_SECOND
}

/// Closes a socket that broke the protocol or a limit.
fn close(socket: &WebSocket, code: u16, reason: &str) -> Result<()> {
    let _ = socket.close(Some(code), Some(reason));
    Ok(())
}
