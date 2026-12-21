//! [`GameDataDigest`]: the SHA-256 of a game's manifest, written as hexadecimal in text.

use std::fmt;
use std::str::FromStr;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A SHA-256 digest is 32 bytes.
pub const GAME_DATA_DIGEST_LENGTH: usize = 32;
/// Each byte is two hexadecimal digits in text.
const HEXADECIMAL_DIGITS_PER_BYTE: usize = 2;
/// The length of the digest in text.
pub(crate) const GAME_DATA_DIGEST_TEXT_LENGTH: usize = GAME_DATA_DIGEST_LENGTH * HEXADECIMAL_DIGITS_PER_BYTE;
/// A hexadecimal digit holds four bits.
const BITS_PER_HEXADECIMAL_DIGIT: u32 = 4;
const HEXADECIMAL_RADIX: u32 = 16;

/// The digest of the game data a fight is parsed from: one entry per character, per stage, for the
/// roster, for the fight screen and for the rules. Two players meet only when theirs are equal.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GameDataDigest {
    bytes: [u8; GAME_DATA_DIGEST_LENGTH],
}

/// Text that is not 64 hexadecimal digits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MalformedGameDataDigest;

impl GameDataDigest {
    pub fn from_bytes(bytes: [u8; GAME_DATA_DIGEST_LENGTH]) -> Self {
        Self { bytes }
    }

    pub fn bytes(&self) -> &[u8; GAME_DATA_DIGEST_LENGTH] {
        &self.bytes
    }
}

impl FromStr for GameDataDigest {
    type Err = MalformedGameDataDigest;

    /// Exactly 64 hexadecimal digits, in either case.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let digits = text.as_bytes();
        if digits.len() != GAME_DATA_DIGEST_TEXT_LENGTH {
            return Err(MalformedGameDataDigest);
        }
        let mut bytes = [0; GAME_DATA_DIGEST_LENGTH];
        for (byte, pair) in bytes.iter_mut().zip(digits.chunks_exact(HEXADECIMAL_DIGITS_PER_BYTE)) {
            let high = hexadecimal_value(pair[0])?;
            let low = hexadecimal_value(pair[1])?;
            *byte = (high << BITS_PER_HEXADECIMAL_DIGIT) | low;
        }
        Ok(Self { bytes })
    }
}

fn hexadecimal_value(digit: u8) -> Result<u8, MalformedGameDataDigest> {
    char::from(digit)
        .to_digit(HEXADECIMAL_RADIX)
        .map(|value| value as u8)
        .ok_or(MalformedGameDataDigest)
}

impl fmt::Display for GameDataDigest {
    /// Lower-case hexadecimal, two digits per byte.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.bytes {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Display for MalformedGameDataDigest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "a game data digest is {GAME_DATA_DIGEST_TEXT_LENGTH} hexadecimal digits"
        )
    }
}

impl std::error::Error for MalformedGameDataDigest {}

impl Serialize for GameDataDigest {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for GameDataDigest {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(GameDataDigestVisitor)
    }
}

struct GameDataDigestVisitor;

impl Visitor<'_> for GameDataDigestVisitor {
    type Value = GameDataDigest;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{GAME_DATA_DIGEST_TEXT_LENGTH} hexadecimal digits")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<GameDataDigest, E> {
        text.parse()
            .map_err(|_| E::invalid_value(de::Unexpected::Str(text), &self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_what_it_writes() {
        let digest = GameDataDigest::from_bytes(std::array::from_fn(|index| index as u8 * 7));
        let text = digest.to_string();
        assert_eq!(text.len(), GAME_DATA_DIGEST_TEXT_LENGTH);
        assert_eq!(text.parse(), Ok(digest));
        assert_eq!(text.to_uppercase().parse(), Ok(digest));
    }

    #[test]
    fn refuses_the_wrong_length_or_digits() {
        assert_eq!("ab".parse::<GameDataDigest>(), Err(MalformedGameDataDigest));
        assert_eq!("g".repeat(64).parse::<GameDataDigest>(), Err(MalformedGameDataDigest));
        assert_eq!("0".repeat(65).parse::<GameDataDigest>(), Err(MalformedGameDataDigest));
        // Multi-byte characters must not split a digit pair or panic.
        assert_eq!("é".repeat(32).parse::<GameDataDigest>(), Err(MalformedGameDataDigest));
    }
}
