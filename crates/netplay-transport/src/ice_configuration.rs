//! [`ice_configuration`]: a seat's ICE servers as the one server entry matchbox 0.15 takes.
//!
//! matchbox gives the peer connection a single `RTCIceServer`: one list of URLs and one username
//! and credential. So the seat's STUN servers and its first relay go into that entry together, with
//! the relay's credentials; STUN ignores them (WebRTC 1.0, `RTCIceServer`; webrtc-rs checks them
//! for `turn:` URLs only). A second relay, which would need credentials of its own, is left out:
//! the service hands out one.
//!
//! Only what a browser accepts goes in (`netplay_protocol::usable_ice_servers`): a browser refuses
//! the whole configuration for one bad URL, and matchbox 0.15 does not survive that refusal: it
//! unwraps the error of `new RTCPeerConnection`, which ends the game. A browser may still refuse
//! what the reader accepts (WebKit takes out URLs on ports it blocks, and refuses a list left
//! empty), so on the web the entry is first tried on a peer connection of its own, closed at once;
//! when the browser refuses it, the entry is given up and the reason kept for the log. With nothing
//! usable left, the entry has no URL: the peer connection still tries, with its own addresses
//! only.
//!
//! Nothing here sets the ICE transport policy, which stays "all": the peer connection gathers its
//! own addresses, those STUN finds and those of the relay, and ICE prefers the direct pairs by
//! priority, so the relay carries the match only when no direct pair works.

use matchbox_socket::RtcIceServerConfig;
use netplay_protocol::{usable_ice_servers, IceServer};

/// The entry for matchbox, the relay it holds by name, and how many of the seat's servers were
/// left out as unusable.
pub(crate) struct IceConfiguration {
    pub(crate) entry: RtcIceServerConfig,
    pub(crate) relay_name: Option<String>,
    pub(crate) left_out: usize,
    /// What the browser said when it refused the entry, which was then given up.
    pub(crate) browser_refusal: Option<String>,
}

pub(crate) fn ice_configuration(servers: &[IceServer]) -> IceConfiguration {
    let usable = usable_ice_servers(servers);
    let mut urls = Vec::new();
    let mut credentials = None;
    let mut relay_name = None;
    for server in &usable.servers {
        match server {
            IceServer::Open(url) => urls.push(url.clone()),
            IceServer::Relay(relay) if credentials.is_none() => {
                urls.extend(relay.urls.iter().cloned());
                credentials = Some((relay.username.clone(), relay.credential.clone()));
                relay_name = Some(relay.name.clone());
            }
            IceServer::Relay(_) => {}
        }
    }
    let (username, credential) = credentials.unzip();
    let entry = RtcIceServerConfig {
        urls,
        username,
        credential,
    };
    match browser_refusal(&entry) {
        None => IceConfiguration {
            entry,
            relay_name,
            left_out: usable.left_out,
            browser_refusal: None,
        },
        Some(refusal) => IceConfiguration {
            // Not matchbox's default, which names public STUN servers.
            entry: RtcIceServerConfig {
                urls: Vec::new(),
                username: None,
                credential: None,
            },
            relay_name: None,
            left_out: usable.servers.len() + usable.left_out,
            browser_refusal: Some(refusal),
        },
    }
}

/// What the browser says when it refuses a peer connection given `entry`, built as matchbox 0.15
/// builds its own (one server, empty strings for missing credentials, none without URLs).
#[cfg(target_arch = "wasm32")]
fn browser_refusal(entry: &RtcIceServerConfig) -> Option<String> {
    use web_sys::js_sys::Array;
    use web_sys::{RtcConfiguration, RtcIceServer, RtcPeerConnection};

    let servers = Array::new();
    if !entry.urls.is_empty() {
        let server = RtcIceServer::new();
        let urls: Array = entry
            .urls
            .iter()
            .map(|url| wasm_bindgen::JsValue::from_str(url))
            .collect();
        server.set_urls(&urls);
        server.set_username(entry.username.as_deref().unwrap_or_default());
        server.set_credential(entry.credential.as_deref().unwrap_or_default());
        servers.push(&server);
    }
    let configuration = RtcConfiguration::new();
    configuration.set_ice_servers(&servers);
    // Not the match's connection: the connection log does not follow it (`browser_peer_watch`).
    let tried = crate::browser_peer_watch::unwatched(|| RtcPeerConnection::new_with_configuration(&configuration));
    match tried {
        Ok(connection) => {
            connection.close();
            None
        }
        Err(error) => Some(
            web_sys::js_sys::Error::from(error)
                .message()
                .as_string()
                .unwrap_or_default(),
        ),
    }
}

/// Native WebRTC takes what the reader accepts; matchbox reports a bad entry there as an error.
#[cfg(not(target_arch = "wasm32"))]
fn browser_refusal(_entry: &RtcIceServerConfig) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use netplay_protocol::RelayServer;

    use super::*;

    fn relay(host: &str, username: &str) -> IceServer {
        IceServer::Relay(RelayServer {
            name: host.into(),
            urls: vec![format!("turn:{host}:3478?transport=udp"), format!("turns:{host}:5349")],
            username: username.into(),
            credential: format!("credential of {username}"),
        })
    }

    #[test]
    fn plain_servers_carry_no_credentials() {
        let configuration = ice_configuration(&[IceServer::Open("stun:stun.example:3478".into())]).entry;
        assert_eq!(configuration.urls, ["stun:stun.example:3478"]);
        assert_eq!((configuration.username, configuration.credential), (None, None));
    }

    #[test]
    fn unusable_servers_are_left_out_and_nothing_usable_is_no_url() {
        let configuration = ice_configuration(&[
            IceServer::Open("stun:".into()),
            relay("relay.example", "1700000000:000042-0"),
        ]);
        assert_eq!(configuration.left_out, 1);
        assert_eq!(configuration.relay_name.as_deref(), Some("relay.example"));
        let configuration = ice_configuration(&[IceServer::Open("turn:".into())]);
        assert_eq!((configuration.entry.urls.len(), configuration.left_out), (0, 1));
        assert_eq!(configuration.entry.username, None);
    }

    #[test]
    fn the_first_relay_joins_the_stun_servers_with_its_credentials() {
        let configuration = ice_configuration(&[
            IceServer::Open("stun:stun.example:3478".into()),
            relay("relay.example", "1700000000:000042-0"),
            relay("other.example", "another"),
        ])
        .entry;
        assert_eq!(
            configuration.urls,
            [
                "stun:stun.example:3478",
                "turn:relay.example:3478?transport=udp",
                "turns:relay.example:5349"
            ]
        );
        assert_eq!(configuration.username.as_deref(), Some("1700000000:000042-0"));
        assert_eq!(
            configuration.credential.as_deref(),
            Some("credential of 1700000000:000042-0")
        );
    }
}
