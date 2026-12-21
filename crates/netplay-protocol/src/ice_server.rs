//! [`IceServer`]: a server a seat finds its way to the other seat with. A STUN server is its URL;
//! a TURN relay also carries the credentials the service got for that seat.
//!
//! In JSON a STUN server stays a string, as before relays existed, and a relay is an object:
//! `["stun:…", {"name":"sa","urls":["turn:…"],"username":"…","credential":"…"}]`.

use std::fmt;

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize};

use crate::ice_url::{IceScheme, IceUrl};

/// The longest URL, username or credential a client accepts from the service, in bytes. A TURN
/// URL with its transport is about fifty; a time-limited TURN username and its credential are
/// a few dozen each.
pub const LONGEST_ICE_SERVER_TEXT: usize = 512;

/// The longest TURN username, and the longest credential, in bytes. Browsers refuse a whole
/// configuration for one longer than 509 bytes (libwebrtc and WebKit); the service's are about
/// twenty and 28.
pub const LONGEST_RELAY_CREDENTIAL: usize = 256;

/// The most servers a seat may carry, and the most URLs one relay may have.
pub const MOST_ICE_SERVERS: usize = 8;

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(untagged, try_from = "IceServerFields")]
pub enum IceServer {
    /// A server that needs no credentials, by its URL: `stun:host:port`.
    Open(String),
    Relay(RelayServer),
}

/// A TURN relay, and the credentials made for one seat: they expire with the room.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct RelayServer {
    /// The operator's name for it, for logs: each player is given one relay, chosen for them.
    pub name: String,
    /// `turn:host:port?transport=udp`, `turns:host:port`…, all reached with the same credentials.
    pub urls: Vec<String>,
    pub username: String,
    pub credential: String,
}

/// The servers of a seat a peer connection may be given, and how many were left out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UsableIceServers {
    pub servers: Vec<IceServer>,
    pub left_out: usize,
}

/// Keeps what a browser would accept: an open server whose URL is a valid `stun:` one (a TURN URL
/// without credentials is refused), and a relay with credentials, keeping its valid `turn:` and
/// `turns:` URLs. A browser refuses the whole configuration for one bad entry. The URLs kept are
/// lower-cased, as [`IceUrl::text`].
pub fn usable_ice_servers(servers: &[IceServer]) -> UsableIceServers {
    let mut usable = Vec::with_capacity(servers.len());
    let mut left_out = 0;
    for server in servers {
        match server.usable() {
            Some(server) => usable.push(server),
            None => left_out += 1,
        }
    }
    UsableIceServers {
        servers: usable,
        left_out,
    }
}

impl IceServer {
    /// The server with only its usable URLs, or nothing when none is.
    fn usable(&self) -> Option<IceServer> {
        match self {
            IceServer::Open(url) => IceUrl::parse(url)
                .ok()
                .filter(|parsed| parsed.scheme == IceScheme::Stun)
                .map(|parsed| IceServer::Open(parsed.text)),
            IceServer::Relay(relay) => {
                let urls: Vec<String> = relay
                    .urls
                    .iter()
                    .filter_map(|url| IceUrl::parse(url).ok())
                    .filter(|parsed| parsed.scheme != IceScheme::Stun)
                    .map(|parsed| parsed.text)
                    .collect();
                let credential_fits = |text: &String| !text.is_empty() && text.len() <= LONGEST_RELAY_CREDENTIAL;
                let usable = !urls.is_empty() && credential_fits(&relay.username) && credential_fits(&relay.credential);
                usable.then(|| IceServer::Relay(RelayServer { urls, ..relay.clone() }))
            }
        }
    }

    /// Its URLs.
    pub fn urls(&self) -> &[String] {
        match self {
            IceServer::Open(url) => std::slice::from_ref(url),
            IceServer::Relay(relay) => &relay.urls,
        }
    }
}

/// What the JSON holds, before its lengths are checked.
#[derive(Deserialize)]
#[serde(untagged)]
enum IceServerFields {
    Open(String),
    Relay {
        name: String,
        urls: Vec<String>,
        username: String,
        credential: String,
    },
}

/// A server whose text is longer than [`LONGEST_ICE_SERVER_TEXT`], or a relay with no URL or more
/// than [`MOST_ICE_SERVERS`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MalformedIceServer;

impl fmt::Display for MalformedIceServer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "an ICE server has 1 to {MOST_ICE_SERVERS} URLs, and no text longer than {LONGEST_ICE_SERVER_TEXT} bytes"
        )
    }
}

impl std::error::Error for MalformedIceServer {}

fn short(text: &str) -> bool {
    text.len() <= LONGEST_ICE_SERVER_TEXT
}

impl TryFrom<IceServerFields> for IceServer {
    type Error = MalformedIceServer;

    fn try_from(fields: IceServerFields) -> Result<Self, Self::Error> {
        match fields {
            IceServerFields::Open(url) if short(&url) => Ok(IceServer::Open(url)),
            IceServerFields::Relay {
                name,
                urls,
                username,
                credential,
            } if (1..=MOST_ICE_SERVERS).contains(&urls.len())
                && short(&name)
                && urls.iter().all(|url| short(url))
                && short(&username)
                && short(&credential) =>
            {
                Ok(IceServer::Relay(RelayServer {
                    name,
                    urls,
                    username,
                    credential,
                }))
            }
            _ => Err(MalformedIceServer),
        }
    }
}

/// A seat's servers: at most [`MOST_ICE_SERVERS`].
pub(crate) fn bounded_ice_servers<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<IceServer>, D::Error> {
    let servers = Vec::<IceServer>::deserialize(deserializer)?;
    if servers.len() > MOST_ICE_SERVERS {
        let expected = format!("at most {MOST_ICE_SERVERS} ICE servers");
        return Err(de::Error::invalid_length(servers.len(), &expected.as_str()));
    }
    Ok(servers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stun_server_stays_a_string_and_a_relay_is_an_object() {
        let servers = vec![
            IceServer::Open("stun:stun.example:3478".into()),
            IceServer::Relay(RelayServer {
                name: "sa".into(),
                urls: vec!["turn:relay.example:3478?transport=udp".into()],
                username: "1700000000:000042-0".into(),
                credential: "c2VjcmV0".into(),
            }),
        ];
        let text = serde_json::to_string(&servers).unwrap();
        assert_eq!(
            text,
            r#"["stun:stun.example:3478",{"name":"sa","urls":["turn:relay.example:3478?transport=udp"],"username":"1700000000:000042-0","credential":"c2VjcmV0"}]"#
        );
        assert_eq!(serde_json::from_str::<Vec<IceServer>>(&text).unwrap(), servers);
        assert_eq!(servers[1].urls(), ["turn:relay.example:3478?transport=udp"]);
    }

    #[test]
    fn leaves_out_what_a_browser_would_refuse() {
        let relay = |urls: &[&str], credential: &str| {
            IceServer::Relay(RelayServer {
                name: "sa".into(),
                urls: urls.iter().map(|url| url.to_string()).collect(),
                username: "1700007200:000042-0".into(),
                credential: credential.into(),
            })
        };
        let usable = usable_ice_servers(&[
            IceServer::Open("stun:stun.example.org:3478".into()),
            IceServer::Open("stun:".into()),
            IceServer::Open("turn:relay.example.org".into()),
            relay(
                &[
                    "turn:",
                    "turn:relay.example.org:3478?transport=udp",
                    "stun:stun.example.org",
                ],
                "c",
            ),
            relay(&["turn:relay.example.org"], ""),
            relay(&["turn:?transport=udp"], "c"),
            relay(&["turn:relay.example.org"], &"c".repeat(LONGEST_RELAY_CREDENTIAL + 1)),
            relay(&["TURN:Relay.Example.org?transport=UDP"], "c"),
        ]);
        assert_eq!(usable.left_out, 5);
        assert_eq!(
            usable.servers,
            [
                IceServer::Open("stun:stun.example.org:3478".into()),
                relay(&["turn:relay.example.org:3478?transport=udp"], "c"),
                relay(&["turn:relay.example.org?transport=udp"], "c"),
            ]
        );
        assert_eq!(usable_ice_servers(&[]).servers, []);
    }

    #[test]
    fn refuses_what_is_too_long_or_empty() {
        let long = "x".repeat(LONGEST_ICE_SERVER_TEXT + 1);
        let relay = |urls: &str, username: &str| {
            format!(r#"{{"name":"n","urls":{urls},"username":"{username}","credential":"c"}}"#)
        };
        for text in [
            format!(r#""{long}""#),
            relay("[]", "u"),
            relay(&format!(r#"["{long}"]"#), "u"),
            relay(r#"["turn:a"]"#, &long),
            relay(
                &serde_json::to_string(&vec!["turn:a"; MOST_ICE_SERVERS + 1]).unwrap(),
                "u",
            ),
            r#"{"name":"n","urls":["turn:a"],"username":"u"}"#.to_string(),
            r#"{"urls":["turn:a"],"username":"u","credential":"c"}"#.to_string(),
            "7".to_string(),
        ] {
            assert!(serde_json::from_str::<IceServer>(&text).is_err(), "{text}");
        }
    }
}
