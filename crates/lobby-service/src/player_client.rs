//! [`PlayerClient`]: who a player is to a relay provider, the address, the country and the
//! coordinates Cloudflare saw their request come from. It is read only when a relay provider is
//! configured, sent only to that provider, and never stored.

use std::net::IpAddr;

use serde::Serialize;
use worker::Request;

use crate::player_place::{Coordinates, PlayerPlace};

/// The header Cloudflare puts the address of the client in. A client cannot set it: Cloudflare
/// replaces whatever the request carried.
pub const CONNECTING_ADDRESS_HEADER: &str = "CF-Connecting-IP";
/// A country is two capital letters, as Cloudflare writes it (ISO 3166-1 alpha-2), or a letter and
/// a digit for its own codes (`T1` for Tor).
const COUNTRY_LENGTH: usize = 2;

/// A player's address, country and coordinates, as the relay provider's contract names them: the
/// provider chooses the player's relay by them.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct PlayerClient {
    /// The address, written as Rust writes an `IpAddr`: canonical, whatever the header held.
    pub address: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// `latitude` and `longitude`, both or neither, as the contract wants them.
    #[serde(flatten)]
    pub coordinates: Option<Coordinates>,
}

impl PlayerClient {
    /// A client from the header's text, Cloudflare's country and the player's coordinates, or
    /// nothing when the text is not an address. A country that is not two capital letters or
    /// digits is left out.
    pub fn new(address: &str, country: Option<String>, coordinates: Option<Coordinates>) -> Option<Self> {
        let address: IpAddr = address.trim().parse().ok()?;
        let country = country.filter(|country| {
            country.len() == COUNTRY_LENGTH
                && country
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
        });
        Some(Self {
            address: address.to_string(),
            country,
            coordinates,
        })
    }
}

/// The client who made `request`, at `place`, or nothing when Cloudflare gave no address.
pub fn player_client(request: &Request, place: &PlayerPlace) -> Option<PlayerClient> {
    let address = request.headers().get(CONNECTING_ADDRESS_HEADER).ok()??;
    let country = request.cf().and_then(|properties| properties.country());
    PlayerClient::new(&address, country, place.coordinates)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_address_and_keeps_a_well_formed_country() {
        let client = PlayerClient::new(" 203.0.113.7 ", Some("BR".into()), None).unwrap();
        assert_eq!(
            serde_json::to_string(&client).unwrap(),
            r#"{"address":"203.0.113.7","country":"BR"}"#
        );
        let client = PlayerClient::new("2001:DB8:0:0::1", Some("Brazil".into()), None).unwrap();
        assert_eq!(serde_json::to_string(&client).unwrap(), r#"{"address":"2001:db8::1"}"#);
        assert_eq!(
            PlayerClient::new("2001:db8::1", Some("T1".into()), None)
                .unwrap()
                .country
                .as_deref(),
            Some("T1")
        );
    }

    #[test]
    fn refuses_what_is_not_an_address() {
        for text in [
            "",
            "localhost",
            "203.0.113.7, 198.51.100.1",
            "203.0.113.7:443",
            "[2001:db8::1]",
        ] {
            assert_eq!(PlayerClient::new(text, None, None), None, "{text:?}");
        }
    }

    /// The contract wants the coordinates beside the address, both or neither.
    #[test]
    fn writes_the_coordinates_beside_the_address() {
        let client = PlayerClient::new("203.0.113.7", Some("BR".into()), Coordinates::new(-23.5, -46.6)).unwrap();
        assert_eq!(
            serde_json::to_string(&client).unwrap(),
            r#"{"address":"203.0.113.7","country":"BR","latitude":-23.5,"longitude":-46.6}"#
        );
    }
}
