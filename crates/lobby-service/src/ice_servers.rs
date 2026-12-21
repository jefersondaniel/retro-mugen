//! The ICE servers the service hands out: the open ones from `ICE_SERVERS`, and, for a seat, the
//! relay a relay provider gave that player, if any.

use netplay_protocol::{IceScheme, IceServer, IceUrl, RelayServer, LONGEST_ICE_SERVER_TEXT, MOST_ICE_SERVERS};
use std::sync::atomic::AtomicBool;

use worker::Env;

use crate::configuration_faults::log_once;

const ICE_SERVERS_VARIABLE: &str = "ICE_SERVERS";
/// An entry of `ICE_SERVERS` was left out: logged once per isolate, not on every seat.
static LEFT_OUT_ENTRY_LOGGED: AtomicBool = AtomicBool::new(false);
/// Cloudflare's public STUN server, used when the variable is not set.
const DEFAULT_ICE_SERVER: &str = "stun:stun.cloudflare.com:3478";

/// The entries of a comma separated variable, or nothing when it is unset.
fn list(env: &Env, name: &str) -> Vec<String> {
    let configured = env.var(name).map(|variable| variable.to_string()).unwrap_or_default();
    configured
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(String::from)
        .collect()
}

/// The STUN servers of a list, and whether any entry was left out.
#[derive(Clone, PartialEq, Eq, Debug)]
struct StunServersRead {
    servers: Vec<String>,
    left_out: bool,
}

/// The usable `stun:` URLs of `entries`, lower-cased, or the default when none is.
fn read_stun_servers(entries: &[String]) -> StunServersRead {
    let mut servers = Vec::new();
    let mut left_out = false;
    for entry in entries {
        let usable = IceUrl::parse(entry)
            .ok()
            .filter(|url| entry.len() <= LONGEST_ICE_SERVER_TEXT && url.scheme == IceScheme::Stun);
        match usable {
            Some(url) => servers.push(url.text),
            None => left_out = true,
        }
    }
    if servers.is_empty() {
        servers.push(DEFAULT_ICE_SERVER.to_string());
    }
    StunServersRead { servers, left_out }
}

/// The servers in `ICE_SERVERS`, or the default when it is unset or has none usable. Only valid
/// `stun:` URLs are kept, the others left out, logged once per isolate: a browser refuses a whole
/// configuration for one bad URL, and a `turn:` URL needs credentials. They need none, so
/// `GET /v1/info` shows them.
pub fn ice_servers(env: &Env) -> Vec<String> {
    let read = read_stun_servers(&list(env, ICE_SERVERS_VARIABLE));
    if read.left_out {
        // No entry is quoted: one may carry what should not be in a log.
        log_once(
            &LEFT_OUT_ENTRY_LOGGED,
            "ICE_SERVERS: entries that are not stun: URLs are left out",
        );
    }
    read.servers
}

/// A seat's servers: the open ones, then the relay, at most [`MOST_ICE_SERVERS`] in all as the
/// game accepts. The relay is kept and open servers are left out to make room.
fn seat_servers(open: Vec<String>, relay: Option<RelayServer>) -> Vec<IceServer> {
    let room_for_open = MOST_ICE_SERVERS - usize::from(relay.is_some());
    let mut servers: Vec<IceServer> = open.into_iter().take(room_for_open).map(IceServer::Open).collect();
    servers.extend(relay.map(IceServer::Relay));
    servers
}

/// What one seat is given: the open servers, then `relay`, the one the relay provider gave this
/// player for this seat, when it gave one.
pub fn seat_ice_servers(env: &Env, relay: Option<RelayServer>) -> Vec<IceServer> {
    seat_servers(ice_servers(env), relay)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(count: usize) -> Vec<String> {
        (0..count)
            .map(|index| format!("stun:stun{index}.example.org"))
            .collect()
    }

    fn relay() -> RelayServer {
        RelayServer {
            name: "sa".into(),
            urls: vec!["turn:relay-sa.example.org:3478?transport=udp".into()],
            username: "an-opaque-username".into(),
            credential: "c".into(),
        }
    }

    #[test]
    fn a_seat_never_carries_more_servers_than_the_game_accepts() {
        let servers = seat_servers(open(MOST_ICE_SERVERS), Some(relay()));
        assert_eq!(servers.len(), MOST_ICE_SERVERS);
        assert_eq!(servers.last(), Some(&IceServer::Relay(relay())));
        assert_eq!(
            servers[MOST_ICE_SERVERS - 2],
            IceServer::Open(open(MOST_ICE_SERVERS)[MOST_ICE_SERVERS - 2].clone())
        );
        assert_eq!(seat_servers(open(MOST_ICE_SERVERS + 3), None).len(), MOST_ICE_SERVERS);
        assert_eq!(seat_servers(open(1), Some(relay())).len(), 2);
    }

    #[test]
    fn keeps_stun_urls_and_says_when_one_was_left_out() {
        let entries = |texts: &[&str]| texts.iter().map(|text| text.to_string()).collect::<Vec<_>>();
        let read = read_stun_servers(&entries(&[
            "STUN:stun.example.org:3478",
            "turn:relay.example.org",
            "stun:",
        ]));
        assert_eq!(read.servers, ["stun:stun.example.org:3478"]);
        assert!(read.left_out);
        let read = read_stun_servers(&entries(&["stun:stun.example.org"]));
        assert!(!read.left_out);
        let read = read_stun_servers(&[]);
        assert_eq!(
            (read.servers, read.left_out),
            (vec![DEFAULT_ICE_SERVER.to_string()], false)
        );
        assert!(read_stun_servers(&entries(&["turn:relay.example.org"])).left_out);
    }
}
