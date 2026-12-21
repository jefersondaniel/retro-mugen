//! [`RoomCode`]: the six decimal digits a player reads to a friend to invite them.

use std::fmt;
use std::str::FromStr;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A code is six decimal digits, leading zeros included.
const ROOM_CODE_DIGITS: usize = 6;
const DECIMAL_RADIX: u32 = 10;

/// The code of a room, from `000000` to `999999`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RoomCode {
    number: u32,
}

/// Text that is not six decimal digits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MalformedRoomCode;

impl RoomCode {
    /// How many codes there are: every number of six digits.
    pub const COUNT: u32 = 1_000_000;

    /// The code for a number below [`RoomCode::COUNT`], or nothing.
    pub fn from_number(number: u32) -> Option<Self> {
        (number < Self::COUNT).then_some(Self { number })
    }

    pub fn number(&self) -> u32 {
        self.number
    }
}

impl FromStr for RoomCode {
    type Err = MalformedRoomCode;

    /// Exactly six ASCII decimal digits; no sign, no spaces.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.len() != ROOM_CODE_DIGITS || !text.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(MalformedRoomCode);
        }
        let number = text
            .bytes()
            .fold(0, |number, digit| number * DECIMAL_RADIX + u32::from(digit - b'0'));
        Ok(Self { number })
    }
}

impl fmt::Display for RoomCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:0width$}", self.number, width = ROOM_CODE_DIGITS)
    }
}

impl fmt::Display for MalformedRoomCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "a room code is {ROOM_CODE_DIGITS} decimal digits")
    }
}

impl std::error::Error for MalformedRoomCode {}

/// A code is a string in JSON, so its leading zeros survive.
impl Serialize for RoomCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for RoomCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(RoomCodeVisitor)
    }
}

struct RoomCodeVisitor;

impl Visitor<'_> for RoomCodeVisitor {
    type Value = RoomCode;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{ROOM_CODE_DIGITS} decimal digits")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<RoomCode, E> {
        text.parse()
            .map_err(|_| E::invalid_value(de::Unexpected::Str(text), &self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_leading_zeros() {
        let code = RoomCode::from_number(4_207).unwrap();
        assert_eq!(code.to_string(), "004207");
        assert_eq!("004207".parse(), Ok(code));
    }

    #[test]
    fn refuses_anything_but_six_digits() {
        for text in ["", "12345", "1234567", "12345a", "+12345", " 12345", "١٢٣٤٥٦", "-00001"] {
            assert_eq!(text.parse::<RoomCode>(), Err(MalformedRoomCode), "{text:?}");
        }
        assert_eq!(RoomCode::from_number(RoomCode::COUNT), None);
        assert!(RoomCode::from_number(RoomCode::COUNT - 1).is_some());
    }
}
