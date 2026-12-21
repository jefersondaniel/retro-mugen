//! [`SettingsKey`]: the name one game's saved settings are kept under.

use std::fmt;

/// What the key starts with, before the hash of `mugen.cfg`.
const KEY_PREFIX: &str = "settings-";

/// The 64-bit FNV-1a hash's starting value and multiplier, as the algorithm defines them
/// (Fowler, Noll and Vo; <http://www.isthe.com/chongo/tech/comp/fnv/>).
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// The name the saved settings of the game whose `mugen.cfg` holds these bytes are kept under:
/// `settings-` and the 16 hexadecimal digits of the bytes' 64-bit FNV-1a hash. Games with
/// different files keep their settings apart, and a changed file starts again from what it
/// writes. A game without `mugen.cfg` hashes no bytes.
///
/// It is made of letters, digits and `-`, 25 characters long, so it suits any key-value store.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct SettingsKey(String);

impl SettingsKey {
    /// The key of a game whose `mugen.cfg`, as loaded, is `config`.
    pub fn of_config(config: &[u8]) -> Self {
        Self(format!("{KEY_PREFIX}{:016x}", fnv1a_hash(config)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for SettingsKey {
    /// The key of a game without `mugen.cfg`.
    fn default() -> Self {
        Self::of_config(&[])
    }
}

impl fmt::Display for SettingsKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The 64-bit FNV-1a hash of `bytes`: each byte is mixed in by XOR, then multiplied by the prime.
fn fnv1a_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET_BASIS, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_as_fnv1a_defines() {
        // The algorithm's published values.
        assert_eq!(fnv1a_hash(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_hash(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_hash(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn keys_are_the_prefix_and_sixteen_hexadecimal_digits() {
        let key = SettingsKey::of_config(b"[Options]\nDifficulty = 4\n");
        let digits = key.as_str().strip_prefix("settings-").expect("the prefix");
        assert_eq!(digits.len(), 16);
        assert!(digits.chars().all(|digit| digit.is_ascii_hexdigit()));
        assert_eq!(SettingsKey::default().as_str(), "settings-cbf29ce484222325");
        assert_eq!(SettingsKey::of_config(b"a").to_string(), "settings-af63dc4c8601ec8c");
    }

    #[test]
    fn a_changed_file_has_another_key() {
        let stock = SettingsKey::of_config(b"[Options]\nDifficulty = 4\n");
        assert_eq!(stock, SettingsKey::of_config(b"[Options]\nDifficulty = 4\n"));
        assert_ne!(stock, SettingsKey::of_config(b"[Options]\nDifficulty = 5\n"));
        assert_ne!(stock, SettingsKey::default());
    }
}
