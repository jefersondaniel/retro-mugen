//! What a retro-mugen game and its online service share. How online play works as a
//! whole, for a newcomer, is in `crates/netplay/online-play.md`.
//!
//! - [`MatchKey`]: what two players must have in common to be matched, and its query string form.
//! - [`RoomCode`]: the six digits of an invite.
//! - [`LobbyReply`], [`Seat`], [`Refusal`]: what the service tells a client, as JSON text frames
//!   in serde's externally tagged form.
//! - [`IceServer`]: a STUN server, or a TURN relay with the credentials made for one seat, and
//!   [`IceUrl`], which reads their URLs strictly.
//! - [`ServiceInformation`]: what `GET /v1/info` answers.
//!
//! The crate reads no clock, file or socket, and builds for `wasm32-unknown-unknown`.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod game_data_digest;
mod ice_server;
mod ice_url;
mod lobby_reply;
mod match_key;
mod percent_encoding;
mod room_code;
mod service_information;

pub use game_data_digest::{GameDataDigest, MalformedGameDataDigest, GAME_DATA_DIGEST_LENGTH};
pub use ice_server::{
    usable_ice_servers, IceServer, MalformedIceServer, RelayServer, UsableIceServers, LONGEST_ICE_SERVER_TEXT,
    LONGEST_RELAY_CREDENTIAL, MOST_ICE_SERVERS,
};
pub use ice_url::{IceScheme, IceTransport, IceUrl, MalformedIceUrl};
pub use lobby_reply::{
    LobbyReply, Refusal, Seat, LARGEST_LOBBY_REPLY_BYTES, LOBBY_PROTOCOL_VERSION, LOBBY_VERSION_FIELD,
};
pub use match_key::{MalformedMatchKey, MatchKey, ENGINE_VERSION_MAXIMUM_LENGTH};
pub use room_code::{MalformedRoomCode, RoomCode};
pub use service_information::ServiceInformation;
