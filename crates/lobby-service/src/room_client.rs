//! Asking a [`Room`](crate::Room) to be made, to seat someone, or to open a signal socket.

use netplay_protocol::{MatchKey, RoomCode};
use worker::wasm_bindgen::JsValue;
use worker::{Env, Headers, Method, Request, RequestInit, Response, Result, Stub};

use crate::limits::ROOM_CODE_ATTEMPTS;
use crate::room_messages::{
    CreateOutcome, CreateRoom, JoinOutcome, JoinRoom, CREATE_PATH, JOIN_PATH, ROOM_ORIGIN, SEATS, SIGNAL_PATH,
    TOKEN_FIELD,
};
use crate::secrets::new_room_code;

const ROOM_BINDING: &str = "ROOM";

/// A room that was just made: its code and its seats' tokens, the first seat's first.
pub struct CreatedRoom {
    pub code: RoomCode,
    pub tokens: [String; SEATS],
    /// When the room ends, in seconds since the Unix epoch, when the room said.
    pub expires_at_seconds: Option<u64>,
}

fn room(env: &Env, code: RoomCode) -> Result<Stub> {
    env.durable_object(ROOM_BINDING)?.get_by_name(&code.to_string())
}

async fn post<Body: serde::Serialize>(stub: &Stub, path: &str, body: &Body) -> Result<Response> {
    let mut init = RequestInit::new();
    init.with_method(Method::Post)
        .with_body(Some(JsValue::from_str(&serde_json::to_string(body)?)));
    stub.fetch_with_request(Request::new_with_init(&format!("{ROOM_ORIGIN}{path}"), &init)?)
        .await
}

/// Makes a room under a fresh code, or nothing when every code tried was in use.
pub async fn create_room(env: &Env, match_key: &MatchKey, quick_match: bool) -> Result<Option<CreatedRoom>> {
    let request = CreateRoom {
        match_key: match_key.clone(),
        quick_match,
    };
    for _ in 0..ROOM_CODE_ATTEMPTS {
        let code = new_room_code()?;
        let outcome: CreateOutcome = post(&room(env, code)?, CREATE_PATH, &request).await?.json().await?;
        if let CreateOutcome::Created {
            tokens,
            expires_at_seconds,
        } = outcome
        {
            return Ok(Some(CreatedRoom {
                code,
                tokens,
                expires_at_seconds,
            }));
        }
    }
    Ok(None)
}

pub async fn join_room(env: &Env, code: RoomCode, match_key: &MatchKey) -> Result<JoinOutcome> {
    let request = JoinRoom {
        match_key: match_key.clone(),
    };
    post(&room(env, code)?, JOIN_PATH, &request).await?.json().await
}

/// Hands a signal socket to the room. Only the upgrade and the token go on: none of the client's
/// headers, its address included, reach the room.
pub async fn open_signal_socket(env: &Env, code: RoomCode, token: &str) -> Result<Response> {
    let mut url = worker::Url::parse(&format!("{ROOM_ORIGIN}{SIGNAL_PATH}"))?;
    url.query_pairs_mut().append_pair(TOKEN_FIELD, token);
    room(env, code)?
        .fetch_with_request(upgrade_request(url.as_str())?)
        .await
}

/// A bare WebSocket upgrade request to a Durable Object.
pub fn upgrade_request(url: &str) -> Result<Request> {
    let headers = Headers::new();
    headers.set("Upgrade", "websocket")?;
    let mut init = RequestInit::new();
    init.with_headers(headers);
    Request::new_with_init(url, &init)
}
