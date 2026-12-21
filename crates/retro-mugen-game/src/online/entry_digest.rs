//! [`EntryDigest`]: the SHA-256 of one entry's files, written as hexadecimal in text.

use std::fmt;
use std::str::FromStr;

/// A SHA-256 digest is 32 bytes.
pub const ENTRY_DIGEST_LENGTH: usize = 32;
const HEXADECIMAL_RADIX: u32 = 16;
/// A hexadecimal digit holds four bits.
const BITS_PER_HEXADECIMAL_DIGIT: u32 = 4;
/// The lower digit of a byte.
const LOWER_DIGIT_MASK: u8 = 0x0f;

/// The SHA-256 of one entry's files, framed as [`EntryHasher`](super::entry_hasher) frames them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EntryDigest {
    bytes: [u8; ENTRY_DIGEST_LENGTH],
}

/// Text that is not 64 hexadecimal digits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MalformedEntryDigest;

impl EntryDigest {
    pub fn from_bytes(bytes: [u8; ENTRY_DIGEST_LENGTH]) -> Self {
        Self { bytes }
    }

    pub fn bytes(&self) -> &[u8; ENTRY_DIGEST_LENGTH] {
        &self.bytes
    }
}

impl FromStr for EntryDigest {
    type Err = MalformedEntryDigest;

    fn from_str(text: &str) -> Result<Self, MalformedEntryDigest> {
        let digits = text.as_bytes();
        if digits.len() != ENTRY_DIGEST_LENGTH * 2 {
            return Err(MalformedEntryDigest);
        }
        let mut bytes = [0; ENTRY_DIGEST_LENGTH];
        for (byte, pair) in bytes.iter_mut().zip(digits.chunks_exact(2)) {
            let digit = |character: u8| {
                char::from(character)
                    .to_digit(HEXADECIMAL_RADIX)
                    .ok_or(MalformedEntryDigest)
            };
            *byte = (digit(pair[0])? << BITS_PER_HEXADECIMAL_DIGIT | digit(pair[1])?) as u8;
        }
        Ok(Self { bytes })
    }
}

impl fmt::Display for EntryDigest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.bytes {
            for digit in [byte >> BITS_PER_HEXADECIMAL_DIGIT, byte & LOWER_DIGIT_MASK] {
                let character = char::from_digit(u32::from(digit), HEXADECIMAL_RADIX).expect("a digit under 16");
                write!(formatter, "{character}")?;
            }
        }
        Ok(())
    }
}
