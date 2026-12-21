//! The Worker's entry: it reads a request's path and query and hands it to the right piece.
//!
//! The `#[event(fetch)]` function has to be somewhere in the crate; it lives here, not in `lib.rs`,
//! and only calls [`route`].

use netplay_protocol::{
    LobbyReply, MatchKey, Refusal, RoomCode, Seat, ServiceInformation, LOBBY_PROTOCOL_VERSION, LOBBY_VERSION_FIELD,
};
use sha2::{Digest, Sha256};
use worker::{event, Context, Cors, Env, Method, Request, Response, Result, Url};

use crate::ice_servers::{ice_servers, seat_ice_servers};
use crate::lobby_socket::reply_and_close;
use crate::matchmaker::{CLIENT_TOKEN_EXPIRES_AT_HEADER, CLIENT_TOKEN_HEADER};
use crate::player_place::{player_place, write_continent, PlayerPlace};
use crate::relay_provider::seconds_since_epoch;
use crate::relay_provider_contract::ProvidedRelay;
use crate::request_limits::{too_many_requests, within_limit, LimitedRequest};
use crate::room_client::{create_room, join_room, open_signal_socket, upgrade_request};
use crate::room_messages::{JoinOutcome, FIRST_SEAT, SECOND_SEAT, TOKEN_FIELD};
use crate::seat_relays::{invite_relay, queue_client_token};

const MATCHMAKER_BINDING: &str = "MATCHMAKER";
/// Any host: a Durable Object stub only reads the path and query.
const MATCHMAKER_ORIGIN: &str = "https://matchmaker";

/// How long a browser may keep the answer to a preflight: a day.
const PREFLIGHT_CACHE_SECONDS: u32 = 24 * 60 * 60;

const STATUS_NO_CONTENT: u16 = 204;
const STATUS_NOT_FOUND: u16 = 404;
const STATUS_METHOD_NOT_ALLOWED: u16 = 405;
const STATUS_UPGRADE_REQUIRED: u16 = 426;

#[event(fetch)]
async fn fetch(request: Request, env: Env, _context: Context) -> Result<Response> {
    route(request, env).await
}

/// The paths of the service, all under `/v1`.
enum Route {
    Information,
    NewRoom,
    JoinRoom(String),
    Signal(String),
    Queue,
}

impl Route {
    fn read(path: &str) -> Option<Self> {
        let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        match segments.as_slice() {
            ["v1", "info"] => Some(Self::Information),
            ["v1", "rooms", "new"] => Some(Self::NewRoom),
            ["v1", "rooms", code, "join"] => Some(Self::JoinRoom(code.to_string())),
            ["v1", "rooms", code, "signal"] => Some(Self::Signal(code.to_string())),
            ["v1", "queue"] => Some(Self::Queue),
            _ => None,
        }
    }

    /// The limit of a request that asks for a seat, the only kind that is limited.
    fn limited(&self) -> Option<LimitedRequest> {
        match self {
            Self::NewRoom => Some(LimitedRequest::Invite),
            Self::JoinRoom(_) => Some(LimitedRequest::Join),
            Self::Queue => Some(LimitedRequest::QueueEntry),
            Self::Information | Self::Signal(_) => None,
        }
    }
}

pub async fn route(request: Request, env: Env) -> Result<Response> {
    let Some(route) = Route::read(&request.path()) else {
        return Response::error("not found", STATUS_NOT_FOUND);
    };
    if let Route::Information = route {
        return information(&request, &env);
    }
    let upgrading = request
        .headers()
        .get("Upgrade")?
        .is_some_and(|upgrade| upgrade.eq_ignore_ascii_case("websocket"));
    let limited = route.limited();
    // First of all, so every seat request counts, and before any Durable Object is woken or a
    // relay provider asked.
    if let Some(limited) = limited {
        if !within_limit(&request, &env, limited).await {
            return too_many_requests(upgrading);
        }
    }
    if !upgrading {
        return Response::error("a WebSocket is expected", STATUS_UPGRADE_REQUIRED);
    }
    let url = request.url()?;
    let query = url.query().unwrap_or_default();
    if limited.is_some() && !reads_this_lobby(&url) {
        return refuse(Refusal::ProtocolDiffers {
            room: LOBBY_PROTOCOL_VERSION,
        });
    }
    match route {
        Route::Information => unreachable!("answered above"),
        Route::NewRoom => new_room(&request, &env, query, &player_place(&request, &env, &url)).await,
        Route::JoinRoom(code) => join(&request, &env, &code, query, &player_place(&request, &env, &url)).await,
        Route::Signal(code) => signal(&env, &code, &url).await,
        Route::Queue => queue(&request, &env, &url).await,
    }
}

/// The service's protocol and ICE servers. It is public, so a page from any origin may read it.
fn information(request: &Request, env: &Env) -> Result<Response> {
    let cors = Cors::new()
        .with_origins(["*"])
        .with_methods([Method::Get, Method::Options])
        .with_allowed_headers(["*"])
        .with_max_age(PREFLIGHT_CACHE_SECONDS);
    match request.method() {
        Method::Get => Response::from_json(&ServiceInformation {
            lobby_protocol: LOBBY_PROTOCOL_VERSION,
            ice_servers: ice_servers(env),
        })?
        .with_cors(&cors),
        Method::Options => Ok(Response::empty()?.with_status(STATUS_NO_CONTENT).with_cors(&cors)?),
        _ => Response::error("method not allowed", STATUS_METHOD_NOT_ALLOWED),
    }
}

/// Whether the client says it reads this service's lobby protocol (`lobby=<version>`). One that
/// says none, or an older version, would not read the seat: it is refused with
/// `ProtocolDiffers`, which every version reads, before it is seated or paired.
fn reads_this_lobby(url: &Url) -> bool {
    url.query_pairs()
        .find(|(name, _)| name == LOBBY_VERSION_FIELD)
        .and_then(|(_, version)| version.parse::<u16>().ok())
        .is_some_and(|version| version >= LOBBY_PROTOCOL_VERSION)
}

fn refuse(refusal: Refusal) -> Result<Response> {
    reply_and_close(&LobbyReply::Refused(refusal))
}

/// An invite's seat, with `relay` when the provider gave one whose credential still works now.
fn seat(env: &Env, code: RoomCode, seat: usize, token: String, relay: Option<ProvidedRelay>) -> LobbyReply {
    let relay = relay.and_then(|relay| relay.usable_at(seconds_since_epoch()));
    LobbyReply::Seated(Seat {
        code,
        seat: seat as u8,
        token,
        ice_servers: seat_ice_servers(env, relay),
        quick_match: false,
    })
}

/// The creator is seated before anyone joins, so its relay is asked for from its own request.
async fn new_room(request: &Request, env: &Env, query: &str, place: &PlayerPlace) -> Result<Response> {
    let Ok(match_key) = MatchKey::from_query(query) else {
        return refuse(Refusal::BadRequest);
    };
    match create_room(env, &match_key, false).await? {
        Some(created) => {
            let [first_token, _] = created.tokens;
            let relay = invite_relay(request, env, place, created.expires_at_seconds).await;
            reply_and_close(&seat(env, created.code, FIRST_SEAT, first_token, relay))
        }
        None => refuse(Refusal::Busy),
    }
}

async fn join(request: &Request, env: &Env, code: &str, query: &str, place: &PlayerPlace) -> Result<Response> {
    let (Ok(code), Ok(match_key)) = (code.parse::<RoomCode>(), MatchKey::from_query(query)) else {
        return refuse(Refusal::BadRequest);
    };
    match join_room(env, code, &match_key).await? {
        JoinOutcome::Joined {
            token,
            expires_at_seconds,
        } => {
            let relay = invite_relay(request, env, place, expires_at_seconds).await;
            reply_and_close(&seat(env, code, SECOND_SEAT, token, relay))
        }
        JoinOutcome::Refused(refusal) => refuse(refusal),
    }
}

async fn signal(env: &Env, code: &str, url: &Url) -> Result<Response> {
    let Ok(code) = code.parse::<RoomCode>() else {
        return Response::error("not found", STATUS_NOT_FOUND);
    };
    let token = url
        .query_pairs()
        .find(|(name, _)| name == TOKEN_FIELD)
        .map(|(_, token)| token.into_owned())
        .unwrap_or_default();
    open_signal_socket(env, code, &token).await
}

/// Hands the socket to the matchmaker of the key, named by the SHA-256 of the key, with the
/// continent Cloudflare put the request on, which the queue pairs by. With a relay provider, the
/// player's address, country and coordinates go to the provider, and only the token it answers
/// goes to the matchmaker, in a header: never in the URL, never the address or the coordinates.
async fn queue(request: &Request, env: &Env, url: &Url) -> Result<Response> {
    let query = url.query().unwrap_or_default();
    let Ok(match_key) = MatchKey::from_query(query) else {
        return refuse(Refusal::BadRequest);
    };
    let place = player_place(request, env, url);
    let canonical_key = match_key.to_query();
    let mut name = String::new();
    for byte in Sha256::digest(canonical_key.as_bytes()) {
        name.push_str(&format!("{byte:02x}"));
    }
    let mut address = Url::parse(&format!("{MATCHMAKER_ORIGIN}/queue?{canonical_key}"))?;
    write_continent(&place, &mut address);
    let handed_on = upgrade_request(address.as_str())?;
    if let Some(provided) = queue_client_token(request, env, &place).await {
        handed_on.headers().set(CLIENT_TOKEN_HEADER, provided.token.as_str())?;
        handed_on
            .headers()
            .set(CLIENT_TOKEN_EXPIRES_AT_HEADER, &provided.expires_at.to_string())?;
    }
    let matchmaker = env.durable_object(MATCHMAKER_BINDING)?.get_by_name(&name)?;
    matchmaker.fetch_with_request(handed_on).await
}
