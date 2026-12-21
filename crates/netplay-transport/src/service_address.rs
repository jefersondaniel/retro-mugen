//! [`ServiceAddress`]: where the online service is, and the address of each of its sockets.

use netplay_protocol::{MatchKey, RoomCode, LOBBY_PROTOCOL_VERSION, LOBBY_VERSION_FIELD};

const SECURE_WEB_PREFIX: &str = "https://";
const PLAIN_WEB_PREFIX: &str = "http://";
const SECURE_SOCKET_PREFIX: &str = "wss://";
const PLAIN_SOCKET_PREFIX: &str = "ws://";

/// The service's base address as a WebSocket address, `wss://host` or `ws://127.0.0.1:8787`,
/// without a trailing slash.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct ServiceAddress {
    base: String,
}

impl ServiceAddress {
    /// The service at `base`. An `https://` or `http://` address is taken as the same host's
    /// `wss://` or `ws://`, since the service answers both on one address.
    pub(crate) fn new(base: &str) -> Self {
        let base = base.trim().trim_end_matches('/');
        let base = if let Some(host) = base.strip_prefix(SECURE_WEB_PREFIX) {
            format!("{SECURE_SOCKET_PREFIX}{host}")
        } else if let Some(host) = base.strip_prefix(PLAIN_WEB_PREFIX) {
            format!("{PLAIN_SOCKET_PREFIX}{host}")
        } else {
            base.to_string()
        };
        Self { base }
    }

    /// `/v1/rooms/new?<key>`: makes a room and seats the caller in it.
    pub(crate) fn create_room(&self, key: &MatchKey) -> String {
        format!("{}/v1/rooms/new?{}{}", self.base, key.to_query(), lobby_version())
    }

    /// `/v1/rooms/<code>/join?<key>`: seats the caller in the room of `code`.
    pub(crate) fn join_room(&self, code: RoomCode, key: &MatchKey) -> String {
        format!(
            "{}/v1/rooms/{code}/join?{}{}",
            self.base,
            key.to_query(),
            lobby_version()
        )
    }

    /// `/v1/queue?<key>`: waits for someone with the same key, on the same continent first.
    pub(crate) fn queue(&self, key: &MatchKey) -> String {
        format!("{}/v1/queue?{}{}", self.base, key.to_query(), lobby_version())
    }

    /// `/v1/rooms/<code>/signal?token=<token>`: the room's signalling, for one seat. The service's
    /// tokens are hexadecimal digits, so they need no escaping.
    pub(crate) fn signal(&self, code: RoomCode, token: &str) -> String {
        format!("{}/v1/rooms/{code}/signal?token={token}", self.base)
    }
}

/// `&lobby=<version>`: the service refuses a request for a seat that does not say it reads the
/// current lobby protocol.
fn lobby_version() -> String {
    format!("&{LOBBY_VERSION_FIELD}={LOBBY_PROTOCOL_VERSION}")
}

#[cfg(test)]
mod tests {
    use netplay_protocol::GameDataDigest;

    use super::*;

    fn key() -> MatchKey {
        MatchKey {
            protocol_version: 1,
            engine_version: "0.1.0+3cd1ecb".into(),
            game_data_digest: GameDataDigest::from_bytes([0xab; 32]),
        }
    }

    #[test]
    fn builds_each_socket_of_the_design() {
        let service = ServiceAddress::new("wss://online.example/");
        // The seat requests say the lobby version they read.
        let query = format!("{}&lobby={LOBBY_PROTOCOL_VERSION}", key().to_query());
        let code = RoomCode::from_number(4_207).unwrap();
        assert_eq!(
            service.create_room(&key()),
            format!("wss://online.example/v1/rooms/new?{query}")
        );
        assert_eq!(
            service.join_room(code, &key()),
            format!("wss://online.example/v1/rooms/004207/join?{query}")
        );
        assert_eq!(service.queue(&key()), format!("wss://online.example/v1/queue?{query}"));
        assert_eq!(
            service.signal(code, "00ff"),
            "wss://online.example/v1/rooms/004207/signal?token=00ff"
        );
    }

    #[test]
    fn takes_a_web_address_as_its_socket_address() {
        assert_eq!(
            ServiceAddress::new("https://online.example").base,
            "wss://online.example"
        );
        assert_eq!(
            ServiceAddress::new(" http://127.0.0.1:8787/ ").base,
            "ws://127.0.0.1:8787"
        );
        assert_eq!(ServiceAddress::new("ws://127.0.0.1:8787").base, "ws://127.0.0.1:8787");
    }
}
