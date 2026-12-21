//! [`MatchKey`]: what two players must have in common to be matched, and how it travels in a
//! query string.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::game_data_digest::GameDataDigest;
use crate::lobby_reply::Refusal;
use crate::percent_encoding::{percent_decode, percent_encode_into};

/// The longest engine version a key may carry, in bytes. A release and a commit fit with room to
/// spare ("0.1.0+3cd1ecb2" is 14); the limit keeps what a room stores small.
pub const ENGINE_VERSION_MAXIMUM_LENGTH: usize = 64;

const PROTOCOL_FIELD: &str = "protocol";
const ENGINE_FIELD: &str = "engine";
const DATA_FIELD: &str = "data";

/// Two peers are matched only when their keys are equal.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct MatchKey {
    /// The version of `netplay`'s wire.
    pub protocol_version: u16,
    /// The release and the commit built, always both, released or not: `"0.1.0+3cd1ecb2"`. A build
    /// that cannot name its commit has no engine version and makes no key.
    pub engine_version: String,
    pub game_data_digest: GameDataDigest,
}

/// Why a query string does not hold a match key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MalformedMatchKey {
    /// One of `protocol`, `engine` or `data` is not there.
    MissingField(&'static str),
    /// One of them is there twice.
    RepeatedField(&'static str),
    /// `protocol` is not a decimal number that fits in 16 bits.
    ProtocolVersion,
    /// `engine` is empty, too long, badly escaped, or holds anything but visible ASCII.
    EngineVersion,
    /// `data` is not 64 hexadecimal digits.
    GameDataDigest,
}

impl MatchKey {
    /// The key as `protocol=<n>&engine=<text>&data=<64 hex digits>`, the engine version
    /// percent-encoded.
    pub fn to_query(&self) -> String {
        let mut query = format!("{PROTOCOL_FIELD}={}&{ENGINE_FIELD}=", self.protocol_version);
        percent_encode_into(&self.engine_version, &mut query);
        query.push('&');
        query.push_str(DATA_FIELD);
        query.push('=');
        query.push_str(&self.game_data_digest.to_string());
        query
    }

    /// The key a query string carries. Other fields, such as `region`, are left for the caller;
    /// each of the key's fields must be there once and well formed.
    pub fn from_query(query: &str) -> Result<Self, MalformedMatchKey> {
        let mut protocol = None;
        let mut engine = None;
        let mut data = None;
        for pair in query.split('&').filter(|pair| !pair.is_empty()) {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let (field, slot) = match name {
                PROTOCOL_FIELD => (PROTOCOL_FIELD, &mut protocol),
                ENGINE_FIELD => (ENGINE_FIELD, &mut engine),
                DATA_FIELD => (DATA_FIELD, &mut data),
                _ => continue,
            };
            if slot.replace(value).is_some() {
                return Err(MalformedMatchKey::RepeatedField(field));
            }
        }
        let protocol = protocol.ok_or(MalformedMatchKey::MissingField(PROTOCOL_FIELD))?;
        let engine = engine.ok_or(MalformedMatchKey::MissingField(ENGINE_FIELD))?;
        let data = data.ok_or(MalformedMatchKey::MissingField(DATA_FIELD))?;
        Ok(Self {
            protocol_version: read_protocol_version(protocol)?,
            engine_version: read_engine_version(engine)?,
            game_data_digest: data.parse().map_err(|_| MalformedMatchKey::GameDataDigest)?,
        })
    }

    /// Why a player with `joining` may not join a room made with this key, or nothing when the
    /// keys are equal. The first difference counts, in the order protocol, engine, data, so that a
    /// player is told to update before being told their game differs.
    pub fn refusal_to_join(&self, joining: &MatchKey) -> Option<Refusal> {
        if self.protocol_version != joining.protocol_version {
            Some(Refusal::ProtocolDiffers {
                room: self.protocol_version,
            })
        } else if self.engine_version != joining.engine_version {
            Some(Refusal::EngineVersionDiffers {
                room: self.engine_version.clone(),
            })
        } else if self.game_data_digest != joining.game_data_digest {
            Some(Refusal::GameDataDiffers)
        } else {
            None
        }
    }
}

/// Decimal digits only: `u16::from_str` would also take a leading `+`.
fn read_protocol_version(text: &str) -> Result<u16, MalformedMatchKey> {
    if text.is_empty() || !text.bytes().all(|digit| digit.is_ascii_digit()) {
        return Err(MalformedMatchKey::ProtocolVersion);
    }
    text.parse().map_err(|_| MalformedMatchKey::ProtocolVersion)
}

fn read_engine_version(text: &str) -> Result<String, MalformedMatchKey> {
    let version = percent_decode(text).ok_or(MalformedMatchKey::EngineVersion)?;
    let visible = version.bytes().all(|byte| byte.is_ascii_graphic());
    if version.is_empty() || version.len() > ENGINE_VERSION_MAXIMUM_LENGTH || !visible {
        return Err(MalformedMatchKey::EngineVersion);
    }
    Ok(version)
}

impl fmt::Display for MalformedMatchKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingField(field) => write!(formatter, "the match key has no `{field}`"),
            Self::RepeatedField(field) => write!(formatter, "the match key has `{field}` more than once"),
            Self::ProtocolVersion => write!(formatter, "the protocol version is not a number from 0 to 65535"),
            Self::EngineVersion => write!(
                formatter,
                "the engine version is not 1 to {ENGINE_VERSION_MAXIMUM_LENGTH} visible ASCII characters"
            ),
            Self::GameDataDigest => write!(formatter, "the game data digest is not 64 hexadecimal digits"),
        }
    }
}

impl std::error::Error for MalformedMatchKey {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Any wire version: the key only carries it.
    const WIRE_VERSION: u16 = 3;

    fn key(engine_version: &str) -> MatchKey {
        MatchKey {
            protocol_version: WIRE_VERSION,
            engine_version: engine_version.into(),
            game_data_digest: GameDataDigest::from_bytes([0xab; 32]),
        }
    }

    #[test]
    fn reads_back_what_it_writes() {
        let original = key("0.1.0+3cd1ecb");
        let query = original.to_query();
        assert_eq!(
            query,
            format!("protocol=3&engine=0.1.0%2B3cd1ecb&data={}", "ab".repeat(32))
        );
        assert_eq!(MatchKey::from_query(&query), Ok(original.clone()));
        assert_eq!(MatchKey::from_query(&format!("region=near&{query}&")), Ok(original));
    }

    #[test]
    fn refuses_malformed_queries() {
        let data = "ab".repeat(32);
        let cases = [
            (String::new(), MalformedMatchKey::MissingField(PROTOCOL_FIELD)),
            (
                format!("protocol=1&data={data}"),
                MalformedMatchKey::MissingField(ENGINE_FIELD),
            ),
            (
                format!("protocol=1&protocol=1&engine=a&data={data}"),
                MalformedMatchKey::RepeatedField(PROTOCOL_FIELD),
            ),
            (
                format!("protocol=+1&engine=a&data={data}"),
                MalformedMatchKey::ProtocolVersion,
            ),
            (
                format!("protocol=65536&engine=a&data={data}"),
                MalformedMatchKey::ProtocolVersion,
            ),
            (
                format!("protocol=1&engine=&data={data}"),
                MalformedMatchKey::EngineVersion,
            ),
            (
                format!("protocol=1&engine=a%20b&data={data}"),
                MalformedMatchKey::EngineVersion,
            ),
            (
                format!("protocol=1&engine=%E2%82&data={data}"),
                MalformedMatchKey::EngineVersion,
            ),
            (
                format!("protocol=1&engine={}&data={data}", "a".repeat(65)),
                MalformedMatchKey::EngineVersion,
            ),
            (
                "protocol=1&engine=a&data=ab".to_string(),
                MalformedMatchKey::GameDataDigest,
            ),
        ];
        for (query, error) in cases {
            assert_eq!(MatchKey::from_query(&query), Err(error), "{query:?}");
        }
    }

    #[test]
    fn names_the_first_difference() {
        let room = key("0.1.0");
        assert_eq!(room.refusal_to_join(&room), None);

        let mut joining = key("0.2.0");
        joining.protocol_version = WIRE_VERSION + 1;
        joining.game_data_digest = GameDataDigest::from_bytes([0; 32]);
        assert_eq!(
            room.refusal_to_join(&joining),
            Some(Refusal::ProtocolDiffers { room: WIRE_VERSION })
        );

        joining.protocol_version = WIRE_VERSION;
        assert_eq!(
            room.refusal_to_join(&joining),
            Some(Refusal::EngineVersionDiffers { room: "0.1.0".into() })
        );

        joining.engine_version = "0.1.0".into();
        assert_eq!(room.refusal_to_join(&joining), Some(Refusal::GameDataDiffers));
    }
}
