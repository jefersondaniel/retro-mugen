//! [`IceUrl`]: a STUN or TURN server's URL, read strictly, so that nothing a browser would refuse
//! reaches a peer connection (a browser refuses the whole configuration for one bad URL).
//!
//! `stun:<host>[:<port>]`, `turn:<host>[:<port>][?transport=udp|tcp]` and the same with `turns:`
//! (RFC 7064 and RFC 7065). The host is a name, an IPv4 address or an IPv6 address in brackets.
//! Nothing else: no user, no path, no other query. The scheme, the host and the transport are read
//! in any case, as RFC 3986 says, and forwarded lower-cased; a name may end in a dot, fully
//! qualified. A name under `.local` is refused: it is a multicast DNS name, which browsers take
//! out of a configuration (WebKit) and a relay cannot be reached by.

use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};

/// The longest host name (RFC 1035, section 2.3.4), and the longest label in it.
const LONGEST_HOST_NAME: usize = 253;
const LONGEST_LABEL: usize = 63;
/// The one query a TURN URL may carry, after its `?`.
const TRANSPORT_FIELD: &str = "transport=";
/// The multicast DNS domain (RFC 6762), the last label of a name nobody outside the network can
/// reach.
const MULTICAST_DOMAIN: &str = "local";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IceScheme {
    Stun,
    Turn,
    /// TURN over TLS: browsers use it; native players' WebRTC skips it.
    TurnSecure,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IceTransport {
    Udp,
    Tcp,
}

/// A URL that passed [`IceUrl::parse`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IceUrl {
    /// The URL as a peer connection is given it: the text read, lower-cased.
    pub text: String,
    pub scheme: IceScheme,
    pub port: Option<u16>,
    /// Only a TURN URL may name one.
    pub transport: Option<IceTransport>,
}

/// Why a text is not an ICE URL.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MalformedIceUrl;

impl fmt::Display for MalformedIceUrl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "an ICE URL is stun:, turn: or turns:, a host that is not under .local, maybe a port, and for TURN maybe ?transport=udp or tcp"
        )
    }
}

impl std::error::Error for MalformedIceUrl {}

impl IceUrl {
    pub fn parse(text: &str) -> Result<IceUrl, MalformedIceUrl> {
        let text = text.to_ascii_lowercase();
        let (scheme, rest) = if let Some(rest) = text.strip_prefix("stun:") {
            (IceScheme::Stun, rest)
        } else if let Some(rest) = text.strip_prefix("turn:") {
            (IceScheme::Turn, rest)
        } else if let Some(rest) = text.strip_prefix("turns:") {
            (IceScheme::TurnSecure, rest)
        } else {
            return Err(MalformedIceUrl);
        };
        let (address, transport) = match rest.split_once('?') {
            None => (rest, None),
            Some(_) if scheme == IceScheme::Stun => return Err(MalformedIceUrl),
            Some((address, query)) => {
                let transport = match query.strip_prefix(TRANSPORT_FIELD) {
                    Some("udp") => IceTransport::Udp,
                    Some("tcp") => IceTransport::Tcp,
                    _ => return Err(MalformedIceUrl),
                };
                (address, Some(transport))
            }
        };
        let (host, port) = split_port(address)?;
        if !valid_host(host) {
            return Err(MalformedIceUrl);
        }
        Ok(IceUrl {
            text,
            scheme,
            port,
            transport,
        })
    }

    /// TURN over plain UDP, the one kind of relay every player's WebRTC can use.
    pub fn is_turn_over_udp(&self) -> bool {
        self.scheme == IceScheme::Turn && self.transport != Some(IceTransport::Tcp)
    }
}

/// The host and the port of `address`, `host`, `host:port`, `[v6]` or `[v6]:port`.
fn split_port(address: &str) -> Result<(&str, Option<u16>), MalformedIceUrl> {
    let (host, port) = if address.starts_with('[') {
        let end = address.find(']').ok_or(MalformedIceUrl)?;
        let (host, after) = address.split_at(end + 1);
        match after {
            "" => (host, None),
            _ => (host, Some(after.strip_prefix(':').ok_or(MalformedIceUrl)?)),
        }
    } else {
        match address.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (address, None),
        }
    };
    let port = match port {
        None => None,
        Some(digits) => {
            let well_formed = !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit());
            let number: u16 = digits.parse().map_err(|_| MalformedIceUrl)?;
            if !well_formed || number == 0 {
                return Err(MalformedIceUrl);
            }
            Some(number)
        }
    };
    Ok((host, port))
}

fn valid_host(host: &str) -> bool {
    if let Some(inside) = host.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        return inside.parse::<Ipv6Addr>().is_ok();
    }
    // A host of digits and dots only is an IPv4 address, or nothing.
    if host.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.') {
        return host.parse::<Ipv4Addr>().is_ok();
    }
    let name = host.strip_suffix('.').unwrap_or(host);
    let label_well_formed = |label: &str| {
        !label.is_empty()
            && label.len() <= LONGEST_LABEL
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    name.len() <= LONGEST_HOST_NAME
        && name.split('.').all(label_well_formed)
        && name.rsplit('.').next() != Some(MULTICAST_DOMAIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_urls_a_service_hands_out() {
        let read = |text: &str| IceUrl::parse(text).unwrap_or_else(|_| panic!("{text:?}"));
        assert_eq!(read("stun:stun.cloudflare.com:3478").scheme, IceScheme::Stun);
        let relay = read("turn:relay-sa.example.org:3478?transport=udp");
        assert_eq!((relay.port, relay.transport), (Some(3478), Some(IceTransport::Udp)));
        assert!(relay.is_turn_over_udp());
        assert!(read("turn:203.0.113.10").is_turn_over_udp());
        assert!(!read("turn:relay.example.org?transport=tcp").is_turn_over_udp());
        assert!(!read("turns:relay.example.org:5349").is_turn_over_udp());
        assert_eq!(read("stun:[2001:db8::1]:3478").port, Some(3478));
        assert_eq!(read("turn:[::1]").port, None);
        assert!(read("turn:relay.example.org.:3478").is_turn_over_udp());
    }

    #[test]
    fn reads_any_case_and_forwards_lower_case() {
        let relay = IceUrl::parse("TURN:Relay-SA.Example.org:3478?Transport=UDP").unwrap();
        assert_eq!(relay.text, "turn:relay-sa.example.org:3478?transport=udp");
        assert!(relay.is_turn_over_udp());
        assert_eq!(IceUrl::parse("Stun:[2001:DB8::1]").unwrap().text, "stun:[2001:db8::1]");
    }

    #[test]
    fn refuses_hostile_and_broken_urls() {
        for text in [
            "",
            "turn:",
            "stun:",
            "turn::3478",
            "turn:?transport=udp",
            "turn:relay.local",
            "turn:relay.LOCAL.",
            "turn:local",
            "turn:relay.local:3478?transport=udp",
            "turn:relay.example.org..",
            "http://relay.example.org",
            "turn://relay.example.org",
            "turn:user@relay.example.org",
            "turn:relay.example.org/path",
            "turn:relay.example.org:0",
            "turn:relay.example.org:65536",
            "turn:relay.example.org:+80",
            "turn:relay.example.org:",
            "turn:relay.example.org:3478:3478",
            "turn:relay.example.org?transport=sctp",
            "turn:relay.example.org?transport=udp&x=1",
            "turn:relay.example.org?foo=udp",
            "stun:stun.example.org?transport=udp",
            "turn:relay..example.org",
            "turn:-relay.example.org",
            "turn:relay_example.org",
            "turn:relay example.org",
            "turn:300.0.0.1",
            "turn:1.2.3",
            "turn:[2001:db8::zz]",
            "turn:[2001:db8::1",
            "turn:2001:db8::1",
            "turn:[::1]x",
            "turn:relay.example.org\n",
            "turn:réseau.example.org",
            &format!("turn:{}.org", "a".repeat(LONGEST_LABEL + 1)),
            &format!("turn:{}", ["a"; 130].join(".")),
        ] {
            assert_eq!(IceUrl::parse(text), Err(MalformedIceUrl), "{text:?}");
        }
    }
}
