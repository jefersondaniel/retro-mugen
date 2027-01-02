//! [`IceConfiguration`]: a seat's ICE servers as the link takes them.
//!
//! The service may send up to eight servers, and a relay among them up to eight URLs of its own. A
//! link takes at most [`MOST_PLAIN_SERVERS`] that are spoken to over plain UDP, as each costs it
//! packets; the others, over TCP or TLS, only a browser uses, and they don't count. So repeats are
//! dropped, and every server's first plain URL goes in before any server's second one: no relay is
//! left out because another has many URLs.
//!
//! Only what a browser accepts goes in (`netplay_protocol::usable_ice_servers`), because a browser
//! refuses the whole list for one bad URL. It may still refuse what that reader accepts (WebKit takes
//! out URLs on ports it blocks, and refuses a list left empty), and the link would end. So on the web
//! the list is first tried on a connection that is closed at once, and given up when it is refused:
//! the link then tries with this machine's own addresses.

use engine_net::Server;
use netplay_protocol::{usable_ice_servers, IceScheme, IceServer, IceUrl};

use crate::seat_note::SeatNote;

/// The most servers over plain UDP a link takes. `engine_net` refuses more.
const MOST_PLAIN_SERVERS: usize = 8;

/// The link's servers, and what the host's log says of them.
#[derive(Debug)]
pub(crate) struct IceConfiguration {
    pub(crate) servers: Vec<Server>,
    pub(crate) note: SeatNote,
}

/// A URL of a seat's server, and the login it needs.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ServerUrl<'a> {
    url: &'a str,
    login: Option<Login<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Login<'a> {
    username: &'a str,
    credential: &'a str,
}

impl ServerUrl<'_> {
    /// Whether the link counts it: STUN, and TURN over UDP.
    fn is_plain(&self) -> bool {
        IceUrl::parse(self.url).is_ok_and(|url| url.scheme == IceScheme::Stun || url.is_turn_over_udp())
    }
}

pub(crate) fn ice_configuration(servers: &[IceServer]) -> IceConfiguration {
    let usable = usable_ice_servers(servers);
    let urls = chosen_urls(&usable.servers);
    let relay = usable.servers.iter().find_map(|server| match server {
        IceServer::Relay(relay) => Some(relay.name.clone()),
        IceServer::Open(_) => None,
    });
    if let Some(refusal) = browser_refusal(&urls) {
        return IceConfiguration {
            servers: Vec::new(),
            note: SeatNote {
                relay: None,
                unusable_ice_servers: servers.len(),
                browser_refusal: Some(refusal),
                ice_servers: Vec::new(),
            },
        };
    }
    IceConfiguration {
        servers: urls.iter().map(link_server).collect(),
        note: SeatNote {
            relay,
            unusable_ice_servers: usable.left_out,
            browser_refusal: None,
            ice_servers: urls.iter().map(|server| server.url.to_string()).collect(),
        },
    }
}

/// Every different URL of `servers`, without the plain ones there is no room for.
fn chosen_urls(servers: &[IceServer]) -> Vec<ServerUrl<'_>> {
    let mut first_plain = Vec::new();
    let mut others = Vec::new();
    for server in servers {
        let login = match server {
            IceServer::Open(_) => None,
            IceServer::Relay(relay) => Some(Login {
                username: &relay.username,
                credential: &relay.credential,
            }),
        };
        let mut plain_found = false;
        for url in server.urls() {
            let url = ServerUrl { url, login };
            if url.is_plain() && !plain_found {
                plain_found = true;
                first_plain.push(url);
            } else {
                others.push(url);
            }
        }
    }
    let mut chosen = Vec::new();
    let mut plain = 0;
    for url in first_plain.into_iter().chain(others) {
        if chosen.contains(&url) || (url.is_plain() && plain == MOST_PLAIN_SERVERS) {
            continue;
        }
        plain += usize::from(url.is_plain());
        chosen.push(url);
    }
    chosen
}

fn link_server(server: &ServerUrl) -> Server {
    match server.login {
        None => Server::stun(server.url),
        Some(login) => Server::turn(server.url, login.username, login.credential),
    }
}

/// What the browser says when it refuses a connection with `servers`.
#[cfg(target_arch = "wasm32")]
fn browser_refusal(servers: &[ServerUrl]) -> Option<String> {
    use wasm_bindgen::JsValue;
    use web_sys::js_sys::{Array, Error};
    use web_sys::{RtcConfiguration, RtcIceServer, RtcPeerConnection};

    let entries = Array::new();
    for server in servers {
        let entry = RtcIceServer::new();
        entry.set_urls(&JsValue::from_str(server.url));
        if let Some(login) = server.login {
            entry.set_username(login.username);
            entry.set_credential(login.credential);
        }
        entries.push(&entry);
    }
    let configuration = RtcConfiguration::new();
    configuration.set_ice_servers(&entries);
    match RtcPeerConnection::new_with_configuration(&configuration) {
        Ok(connection) => {
            connection.close();
            None
        }
        Err(error) => Some(Error::from(error).message().into()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn browser_refusal(_servers: &[ServerUrl]) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use engine_net::{Event, Link, LinkConfig, Side};
    use netplay_protocol::{RelayServer, MOST_ICE_SERVERS};

    use super::*;

    fn relay(name: &str, urls: Vec<String>) -> IceServer {
        IceServer::Relay(RelayServer {
            name: name.into(),
            urls,
            username: format!("player at {name}"),
            credential: "secret".into(),
        })
    }

    #[test]
    fn a_usual_seat_keeps_all_it_was_given() {
        let urls = ["turn:192.0.2.9:3478?transport=udp", "turns:192.0.2.9:5349"];
        let configuration = ice_configuration(&[
            IceServer::Open("stun:192.0.2.8:3478".into()),
            IceServer::Open("stun:".into()),
            relay("near", urls.map(String::from).to_vec()),
        ]);
        let all = ["stun:192.0.2.8:3478", urls[0], urls[1]];
        assert_eq!(configuration.note.ice_servers, all);
        assert_eq!(configuration.note.relay.as_deref(), Some("near"));
        assert_eq!(configuration.note.unusable_ice_servers, 1);
        assert_eq!(configuration.servers.len(), all.len());
        assert!(ice_configuration(&[]).servers.is_empty());
    }

    #[test]
    fn a_repeat_goes_in_once() {
        let stun = IceServer::Open("stun:192.0.2.8".into());
        let servers = [stun.clone(), IceServer::Open("STUN:192.0.2.8".into()), stun];
        assert_eq!(ice_configuration(&servers).note.ice_servers, ["stun:192.0.2.8"]);
    }

    /// The largest reply the protocol allows: a link takes what is made of it, and each relay is
    /// still there.
    #[test]
    fn the_largest_reply_makes_a_link_with_every_relay() {
        let servers: Vec<IceServer> = (0..MOST_ICE_SERVERS)
            .map(|number| {
                let url = |port: usize| match port {
                    0 => format!("turns:192.0.2.{number}:5349"),
                    _ => format!("turn:192.0.2.{number}:{}", 3000 + port),
                };
                relay(&number.to_string(), (0..MOST_ICE_SERVERS).map(url).collect())
            })
            .collect();
        let configuration = ice_configuration(&servers);
        let count = |start: &str| {
            let urls = configuration.note.ice_servers.iter();
            urls.filter(|url| url.starts_with(start)).count()
        };
        assert_eq!(
            (count("turn:"), count("turns:")),
            (MOST_PLAIN_SERVERS, MOST_ICE_SERVERS)
        );
        for number in 0..MOST_ICE_SERVERS {
            assert_eq!(count(&format!("turn:192.0.2.{number}:")), 1);
        }

        let mut config = LinkConfig::new(Side::Offer);
        config.servers = configuration.servers;
        let mut link = Link::new(config);
        let limit = Instant::now() + Duration::from_secs(5);
        let first = loop {
            if let Some(event) = link.poll() {
                break event;
            }
            assert!(Instant::now() < limit, "the link says nothing");
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(matches!(first, Event::Signal(_)), "{first:?}");
    }
}
