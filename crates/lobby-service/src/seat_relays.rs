//! A seat's relay, asked of the relay provider once the room has answered. A seat that gets none,
//! for whatever reason, is made with STUN only.
//!
//! A credential is asked for with a token alone, which the provider gives for a player's address,
//! country and coordinates. An invite's player is registered once the room has answered, from
//! their own request, and their credential asked for at once with the token, both calls within
//! the seat's allowance. A queued player is registered as they enter the queue, and the
//! matchmaker keeps the token instead of the address; a pair's two seats are then asked for
//! together, each with its waiter's token. A waiter without a token is asked nothing.
//!
//! Every credential is asked to last until the room ends; the provider may grant less, and the
//! expiry it answers is the one checked as the seat is made.

use std::time::Duration;

use futures_util::future::join;
use netplay_protocol::{RelayServer, RoomCode};
use worker::{Date, Env, Request};

use crate::player_client::player_client;
use crate::player_place::PlayerPlace;
use crate::queue_pairing::Waiter;
use crate::relay_provider::{seconds_since_epoch, RelayProvider};
use crate::relay_provider_allowances::{invite_credentials_allowance, CLIENT_REGISTRATION_ALLOWANCE};
use crate::relay_provider_contract::{CredentialsRequest, ProvidedRelay, ProvidedToken};
use crate::room_client::CreatedRoom;
use crate::room_messages::{FIRST_SEAT, SECOND_SEAT};

/// The relay for the player who made `request`, an invite's creator or joiner at `place`, in a
/// room that ends at `room_expires_at_seconds`: the player is registered, then their credential
/// asked for with the token, the two within [`SEAT_CREDENTIALS_ALLOWANCE`] together. Nothing
/// without a provider, when the room's end is unknown or too near, or when Cloudflare gave no
/// address; the player's address is read only when the provider is asked.
///
/// [`SEAT_CREDENTIALS_ALLOWANCE`]: crate::relay_provider_allowances::SEAT_CREDENTIALS_ALLOWANCE
pub async fn invite_relay(
    request: &Request,
    env: &Env,
    place: &PlayerPlace,
    room_expires_at_seconds: Option<u64>,
) -> Option<ProvidedRelay> {
    let provider = RelayProvider::configured(env)?;
    let room_ends_at = room_expires_at_seconds?;
    let client = player_client(request, place)?;
    let registering_at = Date::now().as_millis();
    let token = provider
        .register_client(&client, CLIENT_REGISTRATION_ALLOWANCE)
        .await?
        .token;
    let registration = Duration::from_millis(Date::now().as_millis().saturating_sub(registering_at));
    let allowance = invite_credentials_allowance(registration)?;
    let credentials = CredentialsRequest::until_room_ends(room_ends_at, seconds_since_epoch(), token)?;
    provider.relay(&credentials, allowance).await
}

/// The provider's token for the player who made `request` at `place` and enters the queue, or
/// nothing. The address and the place are read only when a provider is configured, and go no
/// further than it: the lobby keeps only the opaque token.
pub async fn queue_client_token(request: &Request, env: &Env, place: &PlayerPlace) -> Option<ProvidedToken> {
    let provider = RelayProvider::configured(env)?;
    let client = player_client(request, place)?;
    provider.register_client(&client, CLIENT_REGISTRATION_ALLOWANCE).await
}

/// A relay asked for one seat of one room, for one waiter.
#[derive(Clone, PartialEq, Debug)]
pub struct AskedRelay {
    pub code: RoomCode,
    pub seat: usize,
    /// The queue entry of the waiter it was asked for: the only one it may be given to.
    pub entry_identifier: String,
    pub relay: ProvidedRelay,
}

/// The relays asked for a pair, kept for the seats they were asked for. Waiters may come and go
/// while the provider answers: a relay goes only to the same room, the same seat and the same
/// queue entry, and any other seat is made with STUN only. A waiter without an entry identifier,
/// queued by an older version, is never given one.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct AskedRelays {
    relays: Vec<AskedRelay>,
}

impl AskedRelays {
    pub fn new(relays: impl IntoIterator<Item = AskedRelay>) -> Self {
        Self {
            relays: relays.into_iter().collect(),
        }
    }

    /// The relay asked for `waiter` at `seat` of room `code`, if one was and its credential still
    /// works at `now`, in seconds since the Unix epoch.
    pub fn relay_for(&self, code: RoomCode, seat: usize, waiter: &Waiter, now: u64) -> Option<RelayServer> {
        let entry_identifier = waiter.entry_identifier.as_deref()?;
        self.relays
            .iter()
            .find(|asked| asked.code == code && asked.seat == seat && asked.entry_identifier == entry_identifier)
            .and_then(|asked| asked.relay.usable_at(now))
    }
}

/// Asks, together, for the relays of a pair the queue chose for `created`: `older` at the first
/// seat, `younger` at the second. Each seat waits at most `allowance` and keeps its relay when the
/// other's is late. Nothing when the room's end is unknown, and nothing for a waiter without an
/// entry identifier, which could not be told from another, or without a token.
pub async fn ask_pair(
    provider: &RelayProvider,
    created: &CreatedRoom,
    older: &Waiter,
    younger: &Waiter,
    allowance: Duration,
) -> AskedRelays {
    let Some(room_ends_at) = created.expires_at_seconds else {
        return AskedRelays::default();
    };
    let (first, second) = join(
        ask_seat(provider, created.code, FIRST_SEAT, older, room_ends_at, allowance),
        ask_seat(provider, created.code, SECOND_SEAT, younger, room_ends_at, allowance),
    )
    .await;
    AskedRelays::new(first.into_iter().chain(second))
}

async fn ask_seat(
    provider: &RelayProvider,
    code: RoomCode,
    seat: usize,
    waiter: &Waiter,
    room_ends_at: u64,
    allowance: Duration,
) -> Option<AskedRelay> {
    let entry_identifier = waiter.entry_identifier.clone()?;
    // The provider knows the player's address and place by the token. A waiter who waited longer
    // than it lasts sent nothing the lobby could register them again with: it is asked nothing.
    let now = seconds_since_epoch();
    let token = waiter.usable_client_token(now)?;
    let credentials = CredentialsRequest::until_room_ends(room_ends_at, now, token)?;
    let relay = provider.relay(&credentials, allowance).await?;
    Some(AskedRelay {
        code,
        seat,
        entry_identifier,
        relay,
    })
}

#[cfg(test)]
mod tests {
    use netplay_protocol::{GameDataDigest, MatchKey, LOBBY_PROTOCOL_VERSION};

    use super::*;
    use crate::relay_provider_contract::PROVIDED_RELAY_NAME;

    /// A waiter of the version that matches relays by queue entry, without a client token: the
    /// provider was down when it entered, say.
    fn waiter(entry_identifier: Option<&str>) -> Waiter {
        Waiter {
            arrived_at: 1,
            seated: false,
            continent: Some("EU".into()),
            lobby_version: LOBBY_PROTOCOL_VERSION,
            match_key: MatchKey {
                protocol_version: 1,
                engine_version: "0.1.0".into(),
                game_data_digest: GameDataDigest::from_bytes([0; 32]),
            },
            client_token: None,
            client_token_expires_at: None,
            entry_identifier: entry_identifier.map(String::from),
        }
    }

    fn relay(username: &str) -> RelayServer {
        RelayServer {
            name: PROVIDED_RELAY_NAME.into(),
            urls: vec!["turn:relay-eu.example.org:3478?transport=udp".into()],
            username: username.into(),
            credential: "c".into(),
        }
    }

    /// When the tests make their seats, and when the relays they asked for expire: the room's end.
    const NOW: u64 = 1_700_000_000;
    const ROOM_ENDS_AT: u64 = 1_700_007_200;

    fn asked(code: RoomCode, seat: usize, entry_identifier: &str, username: &str) -> AskedRelay {
        AskedRelay {
            code,
            seat,
            entry_identifier: entry_identifier.into(),
            relay: ProvidedRelay {
                relay: relay(username),
                expires_at: ROOM_ENDS_AT,
                latest_expires_at: ROOM_ENDS_AT,
            },
        }
    }

    #[test]
    fn a_relay_goes_only_to_the_room_seat_and_queue_entry_it_was_asked_for() {
        let code = RoomCode::from_number(42).unwrap();
        let other_room = RoomCode::from_number(43).unwrap();
        let (first, second) = (waiter(Some("a")), waiter(Some("b")));
        let relays = AskedRelays::new([
            asked(code, FIRST_SEAT, "a", "for-a"),
            asked(code, SECOND_SEAT, "b", "for-b"),
        ]);
        assert_eq!(relays.relay_for(code, FIRST_SEAT, &first, NOW), Some(relay("for-a")));
        assert_eq!(relays.relay_for(code, SECOND_SEAT, &second, NOW), Some(relay("for-b")));
        // The second waiter moved to the first seat gets nothing, nor does another room.
        assert_eq!(relays.relay_for(code, FIRST_SEAT, &second, NOW), None);
        assert_eq!(relays.relay_for(other_room, FIRST_SEAT, &first, NOW), None);
        assert_eq!(AskedRelays::default().relay_for(code, FIRST_SEAT, &first, NOW), None);
    }

    /// A leaves while its relay is asked for; C, alike in everything it remembers but its entry,
    /// takes the seat: C must not get A's credential.
    #[test]
    fn a_replacement_alike_in_everything_else_gets_no_relay() {
        let code = RoomCode::from_number(42).unwrap();
        let (left, replacement) = (waiter(Some("a")), waiter(Some("c")));
        let mut without_entries = (left.clone(), replacement.clone());
        without_entries.0.entry_identifier = None;
        without_entries.1.entry_identifier = None;
        assert_eq!(without_entries.0, without_entries.1);
        let relays = AskedRelays::new([asked(code, FIRST_SEAT, "a", "for-a")]);
        assert_eq!(relays.relay_for(code, FIRST_SEAT, &replacement, NOW), None);
        assert_eq!(relays.relay_for(code, FIRST_SEAT, &left, NOW), Some(relay("for-a")));
    }

    /// A waiter an older version queued has no entry identifier: it is never given a relay, not
    /// even one asked under an empty identifier.
    #[test]
    fn a_waiter_without_an_entry_identifier_never_gets_a_relay() {
        let code = RoomCode::from_number(42).unwrap();
        let legacy = waiter(None);
        let relays = AskedRelays::new([asked(code, FIRST_SEAT, "", "for-nobody")]);
        assert_eq!(relays.relay_for(code, FIRST_SEAT, &legacy, NOW), None);
    }

    /// A fast answer waits for its partner's; by the time the seat is made, the lifetime the
    /// provider answered, shorter than the room's, may have run out.
    #[test]
    fn a_relay_that_expired_while_its_partner_was_asked_is_not_given() {
        let code = RoomCode::from_number(42).unwrap();
        let mut soon = asked(code, FIRST_SEAT, "a", "for-a");
        soon.relay.expires_at = NOW + 1;
        let relays = AskedRelays::new([soon]);
        let first = waiter(Some("a"));
        assert_eq!(relays.relay_for(code, FIRST_SEAT, &first, NOW), Some(relay("for-a")));
        assert_eq!(relays.relay_for(code, FIRST_SEAT, &first, NOW + 1), None);
    }
}
