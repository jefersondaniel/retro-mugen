//! [`SelectFileHash`]: which `select.def` a select cache was made from.

use std::fmt;

use mugen_text::FromValue;
use sha2::{Digest, Sha256};

/// The bytes of a SHA-256.
const HASH_LENGTH: usize = 32;
/// Hexadecimal digits a byte is written with.
const DIGITS_PER_BYTE: usize = 2;
const HEXADECIMAL: u32 = 16;

/// The SHA-256 of a `select.def` file's bytes, as fetched.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SelectFileHash([u8; HASH_LENGTH]);

impl SelectFileHash {
    pub fn of(select_file_bytes: &[u8]) -> Self {
        Self(Sha256::digest(select_file_bytes).into())
    }
}

/// 64 hexadecimal digits, in either case.
impl FromValue for SelectFileHash {
    fn from_value(value: &str) -> Option<Self> {
        let value = value.trim();
        if value.len() != HASH_LENGTH * DIGITS_PER_BYTE || !value.is_ascii() {
            return None;
        }
        let mut bytes = [0; HASH_LENGTH];
        for (byte, digits) in bytes.iter_mut().zip(value.as_bytes().chunks_exact(DIGITS_PER_BYTE)) {
            let digits = std::str::from_utf8(digits).ok()?;
            *byte = u8::from_str_radix(digits, HEXADECIMAL).ok()?;
        }
        Some(Self(bytes))
    }
}

/// Lowercase hexadecimal, as the file holds it.
impl fmt::Display for SelectFileHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_what_it_writes() {
        let hash = SelectFileHash::of(b"[Characters]\nkfm\n");
        let written = hash.to_string();
        assert_eq!(written.len(), 64);
        assert_eq!(SelectFileHash::from_value(&written), Some(hash));
        assert_eq!(SelectFileHash::from_value(&written.to_uppercase()), Some(hash));
        assert_eq!(SelectFileHash::from_value(&written[1..]), None);
    }
}
