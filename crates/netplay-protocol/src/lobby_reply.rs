//! [`LobbyReply`]: what the service sends a client on a lobby socket, one JSON text frame each.
//!
//! The JSON is serde's externally tagged form: `"Queued"`, `{"Seated":{…}}`,
//! `{"Refused":"RoomFull"}`, `{"Refused":{"EngineVersionDiffers":{"room":"0.1.0+3cd1ecb2"}}}`.

use serde::{Deserialize, Serialize};

use crate::ice_server::{bounded_ice_servers, IceServer};
use crate::room_code::RoomCode;

/// The version of what a client and the service say to each other: the sockets, their query
/// strings and these replies. A change that an older client or service would misread raises it.
///
/// 2: a seat's ICE servers may include a relay with credentials, an object among the strings.
/// 3: a client says its version, [`LOBBY_VERSION_FIELD`], when it asks for a seat; the service
/// refuses one that says none or an older one with [`Refusal::ProtocolDiffers`], which every
/// version reads, instead of seating it with a seat it cannot read.
pub const LOBBY_PROTOCOL_VERSION: u16 = 3;

/// The query field a client puts its [`LOBBY_PROTOCOL_VERSION`] in, on the sockets that ask for a
/// seat: `rooms/new`, `rooms/<code>/join` and `queue`.
pub const LOBBY_VERSION_FIELD: &str = "lobby";

/// The longest lobby reply a client reads, in bytes, checked before decoding: a seat with the most
/// servers at their longest is about ten kilobytes. The service's own frames from clients are held
/// to the same.
pub const LARGEST_LOBBY_REPLY_BYTES: usize = 16 * 1024;

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum LobbyReply {
    /// The client waits in the queue; a [`LobbyReply::Seated`] follows when someone is found.
    Queued,
    Seated(Seat),
    Refused(Refusal),
}

/// A place in a room, and what opens its signal socket.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Seat {
    pub code: RoomCode,
    /// 0 created the room, or was first in the queue; 1 joined.
    pub seat: u8,
    /// Opens the room's signal socket for this seat, and only this seat.
    pub token: String,
    /// The servers the peers find a path with: STUN, and a TURN relay with credentials for this
    /// seat when the service has one.
    #[serde(deserialize_with = "bounded_ice_servers")]
    pub ice_servers: Vec<IceServer>,
    /// Paired by the queue: the stage is random and the rules are the game's.
    pub quick_match: bool,
}

impl Seat {
    /// The name of the relay the service gave this seat, if it gave one.
    pub fn relay_name(&self) -> Option<&str> {
        self.ice_servers.iter().find_map(|server| match server {
            IceServer::Relay(relay) => Some(relay.name.as_str()),
            IceServer::Open(_) => None,
        })
    }
}

/// Why the service did not seat a client.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Refusal {
    RoomNotFound,
    RoomFull,
    ProtocolDiffers {
        room: u16,
    },
    EngineVersionDiffers {
        room: String,
    },
    GameDataDiffers,
    /// A limit was reached.
    Busy,
    BadRequest,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(reply: &LobbyReply) -> String {
        serde_json::to_string(reply).unwrap()
    }

    #[test]
    fn writes_the_forms_of_the_design() {
        assert_eq!(json(&LobbyReply::Queued), r#""Queued""#);
        assert_eq!(
            json(&LobbyReply::Refused(Refusal::RoomFull)),
            r#"{"Refused":"RoomFull"}"#
        );
        assert_eq!(
            json(&LobbyReply::Refused(Refusal::EngineVersionDiffers {
                room: "0.1.0".into()
            })),
            r#"{"Refused":{"EngineVersionDiffers":{"room":"0.1.0"}}}"#
        );
        let seated = LobbyReply::Seated(Seat {
            code: RoomCode::from_number(42).unwrap(),
            seat: 1,
            token: "token".into(),
            ice_servers: vec![IceServer::Open("stun:stun.cloudflare.com:3478".into())],
            quick_match: false,
        });
        let text = json(&seated);
        assert_eq!(
            text,
            r#"{"Seated":{"code":"000042","seat":1,"token":"token","ice_servers":["stun:stun.cloudflare.com:3478"],"quick_match":false}}"#
        );
        assert_eq!(serde_json::from_str::<LobbyReply>(&text).unwrap(), seated);
    }

    #[test]
    fn refuses_a_malformed_code_in_a_seat() {
        let text = r#"{"Seated":{"code":"42","seat":1,"token":"t","ice_servers":[],"quick_match":false}}"#;
        assert!(serde_json::from_str::<LobbyReply>(text).is_err());
    }
}
