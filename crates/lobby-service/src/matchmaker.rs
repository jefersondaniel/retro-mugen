//! [`Matchmaker`]: one Durable Object per match key, holding the players who wait for a quick
//! match. Everyone it holds has the same key; who meets whom is the rule of
//! [`queue_pairing`](crate::queue_pairing): the same continent at once, anyone once both have
//! waited [`QUEUE_WIDENING_MILLISECONDS`](crate::queue_pairing::QUEUE_WIDENING_MILLISECONDS).
//!
//! The matchmaker applies the rule when a player arrives, and when a waiter widens: its alarm is
//! set for the next widening. The client says nothing on its socket and keeps no clock of the
//! queue's, so a hibernating socket is all a waiter needs.
//!
//! With a relay provider, a pair's seats are asked for once the room is made, and nobody is
//! reserved meanwhile: the pair is chosen again from the live queue once the provider has
//! answered, and a relay goes only to the waiter it was asked for (see
//! [`seat_relays`](crate::seat_relays)).

use std::cell::Cell;

use netplay_protocol::{LobbyReply, MatchKey, Refusal, RelayServer, Seat, LOBBY_PROTOCOL_VERSION};
use worker::{
    durable_object, wasm_bindgen, Date, DurableObject, Env, Error, Request, Response, ResponseBuilder, Result, State,
    WebSocket, WebSocketIncomingMessage, WebSocketPair,
};

use crate::close_codes::{MESSAGE_TOO_BIG, NORMAL_CLOSURE, SERVICE_RESTART, UNSUPPORTED_DATA};
use crate::ice_servers::seat_ice_servers;
use crate::limits::{LARGEST_TEXT_FRAME, QUEUE_CAPACITY};
use crate::lobby_socket::reply_and_close;
use crate::player_place::read_continent;
use crate::queue_pairing::{first_pair, next_widening, partners_for, retry_delay, Waiter};
use crate::relay_provider::{seconds_since_epoch, RelayProvider};
use crate::relay_provider_allowances::{AlarmAllowance, SEAT_CREDENTIALS_ALLOWANCE};
use crate::relay_provider_contract::ClientToken;
use crate::room_client::{create_room, CreatedRoom};
use crate::room_messages::{FIRST_SEAT, SECOND_SEAT};
use crate::seat_relays::{ask_pair, AskedRelays};
use crate::secrets::new_queue_entry_identifier;

/// The header of the Worker's request that carries the relay provider's token for the player who
/// enters the queue, never the player's address. Only the Worker reaches a Durable Object.
pub const CLIENT_TOKEN_HEADER: &str = "Relay-Client-Token";
/// The header beside it with the token's expiry, in seconds since the Unix epoch.
pub const CLIENT_TOKEN_EXPIRES_AT_HEADER: &str = "Relay-Client-Token-Expires-At";

const STATUS_SWITCHING_PROTOCOLS: u16 = 101;

/// One alarm pairs at most this many couples: every waiter once.
const MOST_PAIRS_PER_ALARM: usize = QUEUE_CAPACITY / 2;

/// A WebSocket's `readyState` while it can be written to (the WHATWG WebSockets standard).
const WEB_SOCKET_OPEN: u16 = 1;

#[durable_object]
pub struct Matchmaker {
    state: State,
    env: Env,
    /// How many wake-ups in a row have left a pair the rule allows unseated, for the backoff of
    /// [`retry_delay`]. Kept in memory only: an evicted matchmaker starts again from the shortest.
    failed_wake_ups: Cell<u32>,
}

impl DurableObject for Matchmaker {
    fn new(state: State, env: Env) -> Self {
        Self {
            state,
            env,
            failed_wake_ups: Cell::new(0),
        }
    }

    /// A newcomer, whose key the Worker has read already. It meets the oldest waiter the rule
    /// allows, or waits.
    ///
    /// Nobody is reserved across the await that makes the room: other newcomers may arrive and
    /// waiters may leave meanwhile, so the waiters are read again once the room exists. Two
    /// newcomers who saw the same waiter both make a room; the one who comes back second finds
    /// nobody, waits, and its room expires unused. The same holds across the await for the pair's
    /// relays.
    async fn fetch(&self, request: Request) -> Result<Response> {
        let url = request.url()?;
        let Ok(match_key) = MatchKey::from_query(url.query().unwrap_or_default()) else {
            return reply_and_close(&LobbyReply::Refused(Refusal::BadRequest));
        };
        let client_token = request
            .headers()
            .get(CLIENT_TOKEN_HEADER)?
            .and_then(|token| ClientToken::new(&token));
        let client_token_expires_at = request
            .headers()
            .get(CLIENT_TOKEN_EXPIRES_AT_HEADER)?
            .and_then(|expires_at| expires_at.parse().ok());
        let newcomer = Waiter {
            arrived_at: Date::now().as_millis(),
            seated: false,
            continent: read_continent(&url),
            match_key,
            // The Worker queues only clients that read this version.
            lobby_version: LOBBY_PROTOCOL_VERSION,
            client_token,
            client_token_expires_at,
            entry_identifier: Some(new_queue_entry_identifier()?),
        };

        if self.has_partner_for(&newcomer) {
            let Ok(Some(created)) = create_room(&self.env, &newcomer.match_key, true).await else {
                return reply_and_close(&LobbyReply::Refused(Refusal::Busy));
            };
            let relays = self.ask_newcomer_pair(&newcomer, &created).await;
            if let Some(response) = self.seat_newcomer(&newcomer, created, &relays)? {
                return Ok(response);
            }
        }
        if self.available_waiters().len() >= QUEUE_CAPACITY {
            return reply_and_close(&LobbyReply::Refused(Refusal::Busy));
        }

        let pair = WebSocketPair::new()?;
        self.state.accept_web_socket(&pair.server);
        pair.server.serialize_attachment(&newcomer)?;
        pair.server.send_with_str(serde_json::to_string(&LobbyReply::Queued)?)?;
        self.schedule_wake_up().await?;
        Ok(ResponseBuilder::new()
            .with_status(STATUS_SWITCHING_PROTOCOLS)
            .with_websocket(pair.client)
            .empty())
    }

    /// A waiter has widened, or an earlier wake-up left a pair unseated: pairs everyone the rule
    /// now allows, oldest first, then sets the next wake-up. A room that cannot be made stops the
    /// pairing; the next wake-up comes after a backoff, for as long as a pair waits. Pairs are
    /// asked their relays within the alarm's allowances; once those run out, the pairs left are
    /// seated with STUN only.
    async fn alarm(&self) -> Result<Response> {
        let provider = RelayProvider::configured(&self.env);
        let mut allowance = AlarmAllowance::new(Date::now().as_millis());
        for _ in 0..MOST_PAIRS_PER_ALARM {
            let (_, waiters) = self.available_waiters_split();
            let Some((older, _)) = first_pair(&waiters, Date::now().as_millis()) else {
                break;
            };
            let Ok(Some(created)) = create_room(&self.env, &waiters[older].match_key, true).await else {
                break;
            };
            let relays = match &provider {
                Some(provider) => self.ask_first_pair(provider, &created, &mut allowance).await,
                None => AskedRelays::default(),
            };
            // A waiter that cannot be told is closed, so the next pass skips it.
            self.seat_first_pair(created, &relays)?;
        }
        self.schedule_wake_up().await?;
        Response::empty()
    }

    async fn websocket_message(&self, socket: WebSocket, message: WebSocketIncomingMessage) -> Result<()> {
        // A waiting client has nothing to say; only the limits apply.
        match message {
            WebSocketIncomingMessage::Binary(_) => {
                let _ = socket.close(Some(UNSUPPORTED_DATA), Some("text only"));
            }
            WebSocketIncomingMessage::String(text) if text.len() > LARGEST_TEXT_FRAME => {
                let _ = socket.close(Some(MESSAGE_TOO_BIG), Some("frame too large"));
            }
            WebSocketIncomingMessage::String(_) => {}
        }
        Ok(())
    }

    /// A client that closes leaves the queue: the runtime forgets its socket.
    async fn websocket_close(&self, socket: WebSocket, _code: usize, _reason: String, _was_clean: bool) -> Result<()> {
        let _ = socket.close(Some(NORMAL_CLOSURE), Some("left the queue"));
        Ok(())
    }

    async fn websocket_error(&self, socket: WebSocket, _error: Error) -> Result<()> {
        let _ = socket.close(Some(NORMAL_CLOSURE), Some("left the queue"));
        Ok(())
    }
}

impl Matchmaker {
    /// The waiters not yet seated whose sockets are open, the one who has waited longest first.
    /// The runtime still lists a socket that is closing; it is left out. A socket whose attachment
    /// this version cannot read is closed, so its client hears of it and queues again, and is not
    /// counted.
    fn available_waiters(&self) -> Vec<(WebSocket, Waiter)> {
        let mut waiters: Vec<(WebSocket, Waiter)> = self
            .state
            .get_websockets()
            .into_iter()
            .filter(is_open)
            .filter_map(|socket| match socket.deserialize_attachment::<Waiter>() {
                Ok(Some(waiter)) if waiter.lobby_version >= LOBBY_PROTOCOL_VERSION => Some((socket, waiter)),
                // A client queued by an older version would not read the seat: it is told to
                // update, in a refusal every version reads, and never paired.
                Ok(Some(_)) => {
                    refuse_and_close(
                        &socket,
                        Refusal::ProtocolDiffers {
                            room: LOBBY_PROTOCOL_VERSION,
                        },
                    );
                    None
                }
                _ => {
                    let _ = socket.close(Some(SERVICE_RESTART), Some("the service was updated; queue again"));
                    None
                }
            })
            .filter(|(_, waiter)| !waiter.seated)
            .collect();
        waiters.sort_by_key(|(_, waiter)| waiter.arrived_at);
        waiters
    }

    /// [`Self::available_waiters`] as two lists in the same order: the sockets, and what each
    /// remembers.
    fn available_waiters_split(&self) -> (Vec<WebSocket>, Vec<Waiter>) {
        self.available_waiters().into_iter().unzip()
    }

    fn has_partner_for(&self, newcomer: &Waiter) -> bool {
        let (_, waiters) = self.available_waiters_split();
        let found = partners_for(newcomer, &waiters, Date::now().as_millis())
            .next()
            .is_some();
        found
    }

    /// Asks the relays of the pair the newcomer would make now with the oldest waiter it may
    /// meet, for the seats of `created`. Nothing without a provider or such a waiter.
    async fn ask_newcomer_pair(&self, newcomer: &Waiter, created: &CreatedRoom) -> AskedRelays {
        let Some(provider) = RelayProvider::configured(&self.env) else {
            return AskedRelays::default();
        };
        let (_, waiters) = self.available_waiters_split();
        let Some(partner) = partners_for(newcomer, &waiters, Date::now().as_millis()).next() else {
            return AskedRelays::default();
        };
        ask_pair(
            &provider,
            created,
            &waiters[partner],
            newcomer,
            SEAT_CREDENTIALS_ALLOWANCE,
        )
        .await
    }

    /// Asks the relays of the first pair the rule allows now, for the seats of `created`, within
    /// what is left of the alarm's `allowance`. Nothing once it has run out.
    async fn ask_first_pair(
        &self,
        provider: &RelayProvider,
        created: &CreatedRoom,
        allowance: &mut AlarmAllowance,
    ) -> AskedRelays {
        let now = Date::now().as_millis();
        let (_, waiters) = self.available_waiters_split();
        let Some((older, younger)) = first_pair(&waiters, now) else {
            return AskedRelays::default();
        };
        let Some(wait) = allowance.take_pair(now) else {
            return AskedRelays::default();
        };
        ask_pair(provider, created, &waiters[older], &waiters[younger], wait).await
    }

    /// Gives the first seat of `created` to the oldest waiter the newcomer may meet and that can
    /// still be told, and the second to the newcomer. Nothing when no waiter can be told: the
    /// newcomer waits instead, and the empty room expires. It never awaits, so no other event runs
    /// in between. A seat carries a relay of `relays` only when it was asked for that waiter.
    fn seat_newcomer(&self, newcomer: &Waiter, created: CreatedRoom, relays: &AskedRelays) -> Result<Option<Response>> {
        let (sockets, waiters) = self.available_waiters_split();
        let now = seconds_since_epoch();
        for partner in partners_for(newcomer, &waiters, Date::now().as_millis()) {
            let partner_relay = relays.relay_for(created.code, FIRST_SEAT, &waiters[partner], now);
            let first_seat = self.seat(&created, FIRST_SEAT, partner_relay);
            if tell_seat(&sockets[partner], &waiters[partner], &first_seat) {
                let newcomer_relay = relays.relay_for(created.code, SECOND_SEAT, newcomer, now);
                return reply_and_close(&self.seat(&created, SECOND_SEAT, newcomer_relay)).map(Some);
            }
        }
        Ok(None)
    }

    /// Seats the first pair the rule allows, from the live queue. Both sockets were open when
    /// read, and nothing runs in between. Neither is closed until both are told: when the older
    /// cannot be told, the younger is told nothing and stays at its place in the queue; only a
    /// failure on the younger after the older was told leaves the older a room that expires
    /// unused, and its client queues again when nobody comes. A seat carries a relay of `relays`
    /// only when it was asked for that waiter.
    fn seat_first_pair(&self, created: CreatedRoom, relays: &AskedRelays) -> Result<()> {
        let (sockets, waiters) = self.available_waiters_split();
        let Some((older, younger)) = first_pair(&waiters, Date::now().as_millis()) else {
            return Ok(());
        };
        let now = seconds_since_epoch();
        let older_relay = relays.relay_for(created.code, FIRST_SEAT, &waiters[older], now);
        let younger_relay = relays.relay_for(created.code, SECOND_SEAT, &waiters[younger], now);
        let first_seat = self.seat(&created, FIRST_SEAT, older_relay);
        let second_seat = self.seat(&created, SECOND_SEAT, younger_relay);
        if send_seat(&sockets[older], &waiters[older], &first_seat) {
            send_seat(&sockets[younger], &waiters[younger], &second_seat);
            let _ = sockets[younger].close(Some(NORMAL_CLOSURE), Some("seated"));
        }
        let _ = sockets[older].close(Some(NORMAL_CLOSURE), Some("seated"));
        Ok(())
    }

    /// Seat `seat` of a room the queue made, with `relay` when the provider gave one for it.
    fn seat(&self, created: &CreatedRoom, seat: usize, relay: Option<RelayServer>) -> LobbyReply {
        LobbyReply::Seated(Seat {
            code: created.code,
            seat: seat as u8,
            token: created.tokens[seat].clone(),
            ice_servers: seat_ice_servers(&self.env, relay),
            quick_match: true,
        })
    }

    /// Sets the alarm for the next moment pairing may succeed: soon, after a backoff, when a pair
    /// the rule allows is still waiting; otherwise the next waiter's widening. An alarm set sooner
    /// already is kept.
    async fn schedule_wake_up(&self) -> Result<()> {
        let now = Date::now().as_millis();
        let (_, waiters) = self.available_waiters_split();
        let retry = if first_pair(&waiters, now).is_some() {
            let failures = self.failed_wake_ups.get();
            self.failed_wake_ups.set(failures.saturating_add(1));
            Some(now.saturating_add(retry_delay(failures)))
        } else {
            self.failed_wake_ups.set(0);
            None
        };
        let Some(wake_up) = [retry, next_widening(&waiters, now)].into_iter().flatten().min() else {
            return Ok(());
        };
        let storage = self.state.storage();
        let set_sooner = storage
            .get_alarm()
            .await?
            .is_some_and(|alarm| alarm > 0 && (alarm as u64) <= wake_up);
        if !set_sooner {
            // At least a millisecond ahead, so the alarm is always in the future.
            let offset = wake_up.saturating_sub(now).max(1);
            storage.set_alarm(offset as i64).await?;
        }
        Ok(())
    }
}

fn refuse_and_close(socket: &WebSocket, refusal: Refusal) {
    if let Ok(text) = serde_json::to_string(&LobbyReply::Refused(refusal)) {
        let _ = socket.send_with_str(text);
    }
    let _ = socket.close(Some(NORMAL_CLOSURE), Some("refused"));
}

fn is_open(socket: &WebSocket) -> bool {
    let raw: &worker::web_sys::WebSocket = socket.as_ref();
    raw.ready_state() == WEB_SOCKET_OPEN
}

/// Sends a waiter its seat, marking it seated first, without closing it. False when it could not
/// be told; it is then closed, so it is never tried again.
fn send_seat(socket: &WebSocket, waiter: &Waiter, seat: &LobbyReply) -> bool {
    let mut seated = waiter.clone();
    seated.seated = true;
    let told = serde_json::to_string(seat)
        .is_ok_and(|text| socket.serialize_attachment(&seated).is_ok() && socket.send_with_str(&text).is_ok());
    if !told {
        let _ = socket.close(Some(NORMAL_CLOSURE), Some("could not be seated"));
    }
    told
}

/// Tells a waiter its seat and closes its socket. False when it could not be told.
fn tell_seat(socket: &WebSocket, waiter: &Waiter, seat: &LobbyReply) -> bool {
    let told = send_seat(socket, waiter, seat);
    if told {
        let _ = socket.close(Some(NORMAL_CLOSURE), Some("seated"));
    }
    told
}
