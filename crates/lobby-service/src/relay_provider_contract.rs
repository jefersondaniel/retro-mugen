//! What the lobby and a relay provider say to each other (the contract is in this crate's
//! `operator-guide.md`): the bodies the lobby posts, and how it reads the answers. Nothing here makes a
//! request; [`relay_provider`](crate::relay_provider) does.
//!
//! The lobby trusts nothing a provider answers: every entry of an answer is read through the same
//! bounded reader a game reads a seat's servers with and must be a relay a browser can use, the
//! first must also serve a native player, and the answer's expiry must not outlive the room. Anything
//! else is no relay.
//!
//! The contract has two steps. A player is registered first, with their address, country and
//! coordinates, for an opaque token; a credential is then asked for with that token
//! alone, never with an address. The provider decides which relay a player gets and how long its
//! credential works: the lobby names no relay, asks for a lifetime, and keeps the expiry the
//! provider answers.

use std::fmt;

use netplay_protocol::{usable_ice_servers, IceServer, IceUrl, RelayServer};
use serde::{Deserialize, Serialize};

/// Where a player is registered, with what the lobby knows of them, for a token that carries it.
pub const CLIENTS_PATH: &str = "/v1/clients";
/// Where a seat's relay and its credential are asked for, with a token.
pub const CREDENTIALS_PATH: &str = "/v1/credentials";

/// The most entries the contract lets an answer's `ice_servers` hold.
pub const MOST_PROVIDED_ICE_SERVERS: usize = 4;
/// The largest answer the lobby reads, in bytes, counted while it arrives. The largest the contract
/// allows (four entries of eight long URLs, with a username and a credential of 256 bytes each) is
/// under ten kilobytes with its JSON.
pub const LARGEST_PROVIDER_ANSWER_BYTES: usize = 16 * 1024;
/// The longest client token the contract allows, in bytes.
pub const LONGEST_CLIENT_TOKEN: usize = 512;
/// The shortest lifetime the contract lets a request ask for, in seconds.
const SHORTEST_TIME_TO_LIVE_SECONDS: u64 = 1;
/// How much shorter than the room's remaining time a credential is asked to last, in seconds. The
/// provider counts the lifetime from its own clock, which reads the request up to an allowance
/// after the lobby sent it, in whole seconds, and may run a little ahead of the lobby's: the margin
/// keeps an answer that grants the whole lifetime within the room's end, which an expiry is checked
/// against.
pub const TIME_TO_LIVE_MARGIN_SECONDS: u64 = 60;
/// The name a seat gives the relay a provider answered. The contract names no relay, and the game
/// reads a relay's name only for its logs ("relay provided"); the relay's URLs say where it is.
pub const PROVIDED_RELAY_NAME: &str = "provided";

/// Whether `text` is 1 to `longest` bytes of `[A-Za-z0-9_-]`, the alphabet of the contract's
/// tokens.
fn opaque_text(text: &str, longest: usize) -> bool {
    (1..=longest).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// The token a provider gave for a client: opaque to the lobby, which cannot read the address and
/// the place sealed in it, and good for 30 minutes, for as many credentials as it is used for.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ClientToken(String);

impl ClientToken {
    pub fn new(text: &str) -> Option<Self> {
        opaque_text(text, LONGEST_CLIENT_TOKEN).then(|| Self(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Not printed: a token stands for a player's address while it lasts.
impl fmt::Debug for ClientToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ClientToken(…)")
    }
}

/// A text that is not a client token.
#[derive(Debug)]
pub struct MalformedClientToken;

impl fmt::Display for MalformedClientToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "a client token is 1 to {LONGEST_CLIENT_TOKEN} bytes of letters, digits, - and _"
        )
    }
}

impl TryFrom<String> for ClientToken {
    type Error = MalformedClientToken;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::new(&text).ok_or(MalformedClientToken)
    }
}

impl From<ClientToken> for String {
    fn from(token: ClientToken) -> Self {
        token.0
    }
}

/// The body of `POST /v1/credentials`: the token and the lifetime asked, nothing else. The player
/// is known by the token alone, and the relay and the expiry are the provider's to choose; the
/// provider refuses any other member.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct CredentialsRequest {
    client_token: ClientToken,
    /// The lifetime asked for, in whole seconds. The provider may grant less; its answer's expiry
    /// is the one kept.
    ttl: u64,
    /// When the request was made, in seconds since the Unix epoch: an answer must expire after it.
    #[serde(skip)]
    asked_at: u64,
    /// The latest expiry the lobby accepts, in seconds since the Unix epoch: the room's end.
    #[serde(skip)]
    latest_expires_at: u64,
}

impl CredentialsRequest {
    /// A request made at `now` for a credential that works until the room ends at `room_ends_at`
    /// (both in seconds since the Unix epoch), less [`TIME_TO_LIVE_MARGIN_SECONDS`]; nothing when
    /// the room ends too soon to ask.
    pub fn until_room_ends(room_ends_at: u64, now: u64, client_token: ClientToken) -> Option<Self> {
        let ttl = room_ends_at
            .saturating_sub(now)
            .saturating_sub(TIME_TO_LIVE_MARGIN_SECONDS);
        if ttl < SHORTEST_TIME_TO_LIVE_SECONDS {
            return None;
        }
        Some(Self {
            client_token,
            ttl,
            asked_at: now,
            latest_expires_at: room_ends_at,
        })
    }

    pub fn asked_at(&self) -> u64 {
        self.asked_at
    }

    /// The latest expiry accepted: the room's end.
    pub fn latest_expires_at(&self) -> u64 {
        self.latest_expires_at
    }
}

/// A token the provider gave, with the moment it stops being honoured. A player who waits past
/// it, with no request of theirs to register them again by, gets no relay.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
pub struct ProvidedToken {
    #[serde(rename = "client_token")]
    pub token: ClientToken,
    /// In seconds since the Unix epoch.
    pub expires_at: u64,
}

impl ProvidedToken {
    /// The token, when the provider still honours it at `now`, in seconds since the Unix epoch.
    pub fn usable_at(&self, now: u64) -> Option<ClientToken> {
        (now < self.expires_at).then(|| self.token.clone())
    }
}

/// The token in a `200` answer to `POST /v1/clients` read at `now`, in seconds since the Unix
/// epoch, or nothing: for any other body, and for a token that has expired already.
pub fn read_client_answer(body: &[u8], now: u64) -> Option<ProvidedToken> {
    if body.len() > LARGEST_PROVIDER_ANSWER_BYTES {
        return None;
    }
    serde_json::from_slice::<ProvidedToken>(body)
        .ok()
        .filter(|provided| provided.usable_at(now).is_some())
}

/// The `200` answer to `POST /v1/credentials`. Its `reason`, when it has no entry, is not read:
/// every reason is no relay.
#[derive(Deserialize)]
struct CredentialsAnswer {
    ice_servers: Vec<ProvidedIceServer>,
    expires_at: Option<u64>,
}

/// One entry of an answer's `ice_servers`, before it is read as a seat's relay.
#[derive(Deserialize)]
struct ProvidedIceServer {
    urls: Vec<String>,
    username: String,
    credential: String,
}

impl ProvidedIceServer {
    /// The entry as a seat's relay, read as a game reads one: by `netplay-protocol`'s bounded
    /// reader (one to eight URLs, no text over its limit), then [`usable_ice_servers`], keeping
    /// only the URLs a browser accepts. Nothing when it is not a relay a browser can use.
    fn read(self) -> Option<RelayServer> {
        let as_a_seat_carries_it = serde_json::json!({
            "name": PROVIDED_RELAY_NAME,
            "urls": self.urls,
            "username": self.username,
            "credential": self.credential,
        });
        let relay = serde_json::from_value::<IceServer>(as_a_seat_carries_it).ok()?;
        let usable = usable_ice_servers(std::slice::from_ref(&relay));
        match usable.servers.as_slice() {
            [IceServer::Relay(relay)] => Some(relay.clone()),
            _ => None,
        }
    }
}

/// A relay the provider gave, with the moment its credential stops working.
#[derive(Clone, PartialEq, Debug)]
pub struct ProvidedRelay {
    pub relay: RelayServer,
    /// The expiry the provider answered, in seconds since the Unix epoch: the provider decides
    /// it, and may cut the lifetime asked for.
    pub expires_at: u64,
    /// The latest expiry the lobby accepts: the room's end.
    pub latest_expires_at: u64,
}

impl ProvidedRelay {
    /// The relay, when its credential still works at `now`, in seconds since the Unix epoch, and
    /// expires no later than the room; nothing otherwise. Checked as the seat is made, since an
    /// answer may wait for its partner's.
    pub fn usable_at(&self, now: u64) -> Option<RelayServer> {
        let in_time = now < self.expires_at && self.expires_at <= self.latest_expires_at;
        in_time.then(|| self.relay.clone())
    }
}

/// Whether `relay` keeps a `turn:` URL over UDP, the only kind native players' WebRTC uses.
fn serves_native_players(relay: &RelayServer) -> bool {
    relay
        .urls
        .iter()
        .filter_map(|url| IceUrl::parse(url).ok())
        .any(|url| url.is_turn_over_udp())
}

/// The relay in a `200` answer to `POST /v1/credentials`, asked at `asked_at` for a credential
/// expiring no later than `latest_expires_at` (both in seconds since the Unix epoch), or nothing.
///
/// The answer holds at most [`MOST_PROVIDED_ICE_SERVERS`] entries, each a relay a browser can use
/// ([`ProvidedIceServer::read`]); one that is not makes the whole answer no relay, as an answer
/// outside the contract. A seat carries one relay, so only the first entry is given: it is the one
/// the contract says serves native players, and must keep a `turn:` URL over UDP. The answer's
/// expiry must come after the request and no later than `latest_expires_at`.
pub fn read_credentials_answer(body: &[u8], latest_expires_at: u64, asked_at: u64) -> Option<ProvidedRelay> {
    if body.len() > LARGEST_PROVIDER_ANSWER_BYTES {
        return None;
    }
    let answer: CredentialsAnswer = serde_json::from_slice(body).ok()?;
    if answer.ice_servers.len() > MOST_PROVIDED_ICE_SERVERS {
        return None;
    }
    let expires_at = answer
        .expires_at
        .filter(|&expires_at| asked_at < expires_at && expires_at <= latest_expires_at)?;
    let relays = answer
        .ice_servers
        .into_iter()
        .map(ProvidedIceServer::read)
        .collect::<Option<Vec<RelayServer>>>()?;
    let first = relays.into_iter().next()?;
    serves_native_players(&first).then_some(ProvidedRelay {
        relay: first,
        expires_at,
        latest_expires_at,
    })
}

#[cfg(test)]
mod tests {
    use netplay_protocol::{LONGEST_ICE_SERVER_TEXT, LONGEST_RELAY_CREDENTIAL, MOST_ICE_SERVERS};
    use serde_json::{json, Value};

    use super::*;

    /// The room's end the tests ask for: two hours after November 2023 began, roughly.
    const ROOM_ENDS_AT: u64 = 1_700_007_200;
    /// When the tests ask: when that room was made.
    const ASKED_AT: u64 = 1_700_000_000;
    /// The lifetime the tests' requests ask for.
    const TIME_TO_LIVE: u64 = ROOM_ENDS_AT - ASKED_AT - TIME_TO_LIVE_MARGIN_SECONDS;

    const UDP: &str = "turn:relay-sa.example.org:3478?transport=udp";

    fn read(body: &[u8]) -> Option<RelayServer> {
        read_credentials_answer(body, ROOM_ENDS_AT, ASKED_AT).map(|provided| provided.relay)
    }

    fn entry(urls: &[&str], username: &str, credential: &str) -> Value {
        json!({"urls": urls, "username": username, "credential": credential})
    }

    fn answer(entries: &[Value], expires_at: u64) -> Vec<u8> {
        json!({"ice_servers": entries, "expires_at": expires_at})
            .to_string()
            .into_bytes()
    }

    fn usable() -> Value {
        entry(&[UDP], "u", "c")
    }

    fn token() -> ClientToken {
        ClientToken::new("opaque_token-1").unwrap()
    }

    /// A player is known by the token alone: no address, no place, no label, no expiry, no relay.
    #[test]
    fn writes_the_contracts_credentials_request() {
        let request = CredentialsRequest::until_room_ends(ROOM_ENDS_AT, ASKED_AT, token()).unwrap();
        assert_eq!(
            serde_json::to_string(&request).unwrap(),
            format!(r#"{{"client_token":"opaque_token-1","ttl":{TIME_TO_LIVE}}}"#)
        );
    }

    /// The lifetime asked is the room's remaining time, less a margin for the provider's clock;
    /// the expiry accepted is the room's end.
    #[test]
    fn asks_for_the_rooms_remaining_time_and_nothing_when_it_ends_too_soon() {
        let request = CredentialsRequest::until_room_ends(ROOM_ENDS_AT, ASKED_AT, token()).unwrap();
        assert_eq!((request.ttl, request.asked_at()), (TIME_TO_LIVE, ASKED_AT));
        assert_eq!(request.latest_expires_at(), ROOM_ENDS_AT);
        let last_moment = ROOM_ENDS_AT - TIME_TO_LIVE_MARGIN_SECONDS - SHORTEST_TIME_TO_LIVE_SECONDS;
        let request = CredentialsRequest::until_room_ends(ROOM_ENDS_AT, last_moment, token());
        assert_eq!(request.map(|request| request.ttl), Some(SHORTEST_TIME_TO_LIVE_SECONDS));
        for now in [last_moment + 1, ROOM_ENDS_AT, ROOM_ENDS_AT + 60] {
            let request = CredentialsRequest::until_room_ends(ROOM_ENDS_AT, now, token());
            assert_eq!(request, None, "asked at {now}");
        }
    }

    #[test]
    fn reads_a_usable_relay() {
        let given = read(&answer(&[usable()], ROOM_ENDS_AT)).unwrap();
        assert_eq!(given.urls, [UDP]);
        assert_eq!((given.username.as_str(), given.credential.as_str()), ("u", "c"));
        // The contract names no relay: the seat's name is the lobby's.
        assert_eq!(given.name, PROVIDED_RELAY_NAME);
        // A lifetime cut short is the provider's to choose; unknown fields are ignored.
        let cut = json!({"ice_servers": [usable()], "expires_at": ASKED_AT + 60, "note": 1}).to_string();
        let provided = read_credentials_answer(cut.as_bytes(), ROOM_ENDS_AT, ASKED_AT).unwrap();
        assert_eq!(provided.expires_at, ASKED_AT + 60);
        // URLs are read in any case and kept lower-cased; one a browser refuses is left out alone.
        let mixed = entry(
            &["TURN:Relay-SA.example.org:3478?Transport=UDP", "turn:relay.local"],
            "u",
            "c",
        );
        assert_eq!(read(&answer(&[mixed], ROOM_ENDS_AT)).unwrap().urls, [UDP]);
    }

    /// A seat carries one relay: of the four entries the contract allows, the first is given; the
    /// others need not serve native players, but must be relays a browser can use.
    #[test]
    fn gives_the_first_of_several_entries() {
        let others = [
            entry(&["turns:relay-eu.example.org:5349"], "u2", "c2"),
            entry(&["turn:relay-eu.example.org?transport=tcp"], "u3", "c3"),
            entry(&["turn:relay-af.example.org:3478"], "u4", "c4"),
        ];
        let entries = [vec![entry(&[UDP], "first", "c")], others.to_vec()].concat();
        let given = read(&answer(&entries, ROOM_ENDS_AT)).unwrap();
        assert_eq!(
            (given.urls.as_slice(), given.username.as_str()),
            ([UDP.to_string()].as_slice(), "first")
        );
    }

    #[test]
    fn anything_else_is_no_relay() {
        let too_many: Vec<&str> = vec![UDP; MOST_ICE_SERVERS + 1];
        let long_username = "u".repeat(LONGEST_RELAY_CREDENTIAL + 1);
        let long_url = format!("turn:{}.example.org", "a".repeat(LONGEST_ICE_SERVER_TEXT));
        let first_bad = [entry(&["turn:relay.local"], "u", "c"), usable()];
        let later_bad = [usable(), entry(&[UDP], "u", "")];
        let five = vec![usable(); MOST_PROVIDED_ICE_SERVERS + 1];
        for body in [
            answer(&[entry(&too_many, "u", "c")], ROOM_ENDS_AT),
            answer(&[entry(&["turns:relay-sa.example.org:5349"], "u", "c")], ROOM_ENDS_AT),
            answer(&[entry(&["turn:relay-sa.example.org?transport=tcp"], "u", "c")], ROOM_ENDS_AT),
            answer(&[entry(&[UDP], &long_username, "c")], ROOM_ENDS_AT),
            answer(&[entry(&[UDP], "u", "")], ROOM_ENDS_AT),
            answer(&[entry(&[&long_url], "u", "c")], ROOM_ENDS_AT),
            answer(&[entry(&[], "u", "c")], ROOM_ENDS_AT),
            // The first entry unusable, a later one usable: the seat's relay is the first.
            answer(&first_bad, ROOM_ENDS_AT),
            // A later entry outside the contract: the answer is trusted for nothing.
            answer(&later_bad, ROOM_ENDS_AT),
            answer(&five, ROOM_ENDS_AT),
            answer(&[], ROOM_ENDS_AT),
            // Later than the room: a provider that stretched the lifetime asked.
            answer(&[usable()], ROOM_ENDS_AT + 1),
            answer(&[usable()], 0),
            answer(&[usable()], ASKED_AT),
            answer(&[usable()], ASKED_AT - 60),
            answer(&[json!("stun:stun.example.org")], ROOM_ENDS_AT),
            answer(&[Value::Null], ROOM_ENDS_AT),
            answer(&[json!({"urls": [UDP], "username": "u"})], ROOM_ENDS_AT),
            answer(&[json!({"urls": UDP, "username": "u", "credential": "c"})], ROOM_ENDS_AT),
            json!({"ice_servers": [usable()]}).to_string().into_bytes(),
            json!({"ice_servers": [usable()], "expires_at": "soon"}).to_string().into_bytes(),
            json!({"ice_servers": null, "expires_at": ROOM_ENDS_AT}).to_string().into_bytes(),
            br#"{"ice_servers":[],"reason":"no_relays"}"#.to_vec(),
            // A single named relay: a shape the contract does not have.
            json!({"relay": {"name": "sa", "urls": [UDP], "username": "u", "credential": "c"}, "expires_at": ROOM_ENDS_AT})
                .to_string()
                .into_bytes(),
            b"not json".to_vec(),
            b"".to_vec(),
            [
                answer(&[usable()], ROOM_ENDS_AT),
                b" ".repeat(LARGEST_PROVIDER_ANSWER_BYTES),
            ]
            .concat(),
        ] {
            assert_eq!(read(&body), None, "{}", String::from_utf8_lossy(&body));
        }
    }

    /// The largest answer the contract allows fits within what the lobby reads.
    #[test]
    fn the_largest_answer_of_the_contract_is_read() {
        let urls: Vec<String> = (0..MOST_ICE_SERVERS)
            .map(|index| format!("turn:relay-{index}.provider-region.example.org:3478?transport=udp"))
            .collect();
        let urls: Vec<&str> = urls.iter().map(String::as_str).collect();
        let longest = "x".repeat(LONGEST_RELAY_CREDENTIAL);
        let entries = vec![entry(&urls, &longest, &longest); MOST_PROVIDED_ICE_SERVERS];
        let body = answer(&entries, ROOM_ENDS_AT);
        assert!(body.len() <= LARGEST_PROVIDER_ANSWER_BYTES, "{} bytes", body.len());
        assert_eq!(read(&body).unwrap().urls.len(), MOST_ICE_SERVERS);
    }

    /// When the tests' tokens stop being honoured: half an hour after they were asked for.
    const TOKEN_EXPIRES_AT: u64 = ASKED_AT + 30 * 60;

    #[test]
    fn reads_a_client_token_and_nothing_else() {
        let provided =
            read_client_answer(br#"{"client_token":"abc_DEF-123","expires_at":1700001800}"#, ASKED_AT).unwrap();
        assert_eq!(provided.token.as_str(), "abc_DEF-123");
        assert_eq!(provided.expires_at, TOKEN_EXPIRES_AT);
        let long = "a".repeat(LONGEST_CLIENT_TOKEN + 1);
        for body in [
            r#"{"client_token":"","expires_at":1700001800}"#.to_string(),
            r#"{"client_token":"not opaque","expires_at":1700001800}"#.to_string(),
            r#"{"client_token":"a/b","expires_at":1700001800}"#.to_string(),
            format!(r#"{{"client_token":"{long}","expires_at":1700001800}}"#),
            r#"{"client_token":7,"expires_at":1700001800}"#.to_string(),
            // Without its expiry, or with one already past.
            r#"{"client_token":"abc"}"#.to_string(),
            format!(r#"{{"client_token":"abc","expires_at":{ASKED_AT}}}"#),
            r#"{"client_token":"abc","expires_at":0}"#.to_string(),
            r#"{"client_token":"abc","expires_at":"soon"}"#.to_string(),
            r#"{}"#.to_string(),
            "[".to_string(),
        ] {
            assert!(read_client_answer(body.as_bytes(), ASKED_AT).is_none(), "{body}");
        }
        assert!(format!("{provided:?}").find("abc").is_none());
    }

    #[test]
    fn a_token_is_used_only_while_the_provider_honours_it() {
        let provided = ProvidedToken {
            token: token(),
            expires_at: TOKEN_EXPIRES_AT,
        };
        assert_eq!(provided.usable_at(ASKED_AT), Some(token()));
        assert_eq!(provided.usable_at(TOKEN_EXPIRES_AT - 1), Some(token()));
        assert_eq!(provided.usable_at(TOKEN_EXPIRES_AT), None);
    }

    #[test]
    fn a_relay_expiring_by_the_time_its_seat_is_made_is_not_given() {
        let provided = read_credentials_answer(&answer(&[usable()], ASKED_AT + 1), ROOM_ENDS_AT, ASKED_AT).unwrap();
        assert_eq!(provided.expires_at, ASKED_AT + 1);
        assert!(provided.usable_at(ASKED_AT).is_some());
        // Its partner's answer kept the seat waiting past the expiry.
        assert_eq!(provided.usable_at(ASKED_AT + 1), None);
        assert_eq!(provided.usable_at(ASKED_AT + 60), None);
        // An expiry later than the room's end is never given, whenever the seat is made.
        let stretched = ProvidedRelay {
            expires_at: ROOM_ENDS_AT + 1,
            ..provided
        };
        assert_eq!(stretched.usable_at(ASKED_AT), None);
    }
}
