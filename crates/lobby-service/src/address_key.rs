//! [`address_key`]: what a client's requests are counted under by the request limits. An IPv4
//! address counts alone; an IPv6 address counts with the rest of its /64, the smallest network a
//! subscriber is given, since one subscriber can pick any address inside it (RFC 4291's interface
//! identifiers are 64 bits).

use std::net::{IpAddr, Ipv6Addr};

/// The bits of an IPv6 address that name its network: a /64.
const IPV6_NETWORK_BITS: u32 = 64;

/// The key the requests from the address in `header` are counted under: the IPv4 address, or the
/// IPv6 network written as `<network>/64`. An IPv6 address that carries an IPv4 one
/// (`::ffff:203.0.113.7`) counts as that IPv4 address. Nothing when the text is not an address.
pub fn address_key(header: &str) -> Option<String> {
    let address: IpAddr = header.trim().parse().ok()?;
    let key = match address {
        IpAddr::V4(address) => address.to_string(),
        IpAddr::V6(address) => match address.to_ipv4_mapped() {
            Some(address) => address.to_string(),
            None => format!("{}/{IPV6_NETWORK_BITS}", network(address)),
        },
    };
    Some(key)
}

/// The address with every bit after its network cleared.
fn network(address: Ipv6Addr) -> Ipv6Addr {
    let host_mask = u128::MAX >> IPV6_NETWORK_BITS;
    Ipv6Addr::from(address.to_bits() & !host_mask)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ipv4_address_counts_alone() {
        assert_eq!(address_key("203.0.113.7").as_deref(), Some("203.0.113.7"));
        assert_eq!(address_key(" 203.0.113.7 ").as_deref(), Some("203.0.113.7"));
        assert_ne!(address_key("203.0.113.7"), address_key("203.0.113.8"));
    }

    #[test]
    fn an_ipv6_address_counts_with_its_64() {
        assert_eq!(
            address_key("2001:db8:1:2:3:4:5:6").as_deref(),
            Some("2001:db8:1:2::/64")
        );
        // Any address of the same /64 is the same client, whatever its spelling.
        assert_eq!(address_key("2001:DB8:1:2::ffff"), address_key("2001:db8:1:2:3:4:5:6"));
        // The next network is another.
        assert_ne!(address_key("2001:db8:1:3::1"), address_key("2001:db8:1:2::1"));
        assert_eq!(address_key("2001:db8::1").as_deref(), Some("2001:db8::/64"));
    }

    #[test]
    fn an_ipv6_address_carrying_an_ipv4_one_counts_as_it() {
        assert_eq!(address_key("::ffff:203.0.113.7"), address_key("203.0.113.7"));
    }

    #[test]
    fn what_is_not_an_address_has_no_key() {
        for text in [
            "",
            "localhost",
            "203.0.113.7, 198.51.100.1",
            "203.0.113.7:443",
            "[2001:db8::1]",
            "2001:db8::/64",
            "203.0.113.256",
        ] {
            assert_eq!(address_key(text), None, "{text:?}");
        }
    }
}
