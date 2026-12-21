//! The service's random values: room codes, seat tokens, signalling peer ids, and the identifiers
//! of queue entries.

use netplay_protocol::RoomCode;
use std::fmt::Write;
use worker::{Error, Result};

/// A seat token is 128 random bits, as hexadecimal: too many to guess.
const TOKEN_BYTES: usize = 16;
/// A queue entry's identifier is 128 random bits, as hexadecimal, like a seat token: no two
/// waiters share one.
const QUEUE_ENTRY_IDENTIFIER_BYTES: usize = 16;
/// A peer id is a UUID: 16 bytes.
const UUID_BYTES: usize = 16;
/// Where the version and the variant of a UUID sit (RFC 9562, section 4).
const UUID_VERSION_BYTE: usize = 6;
const UUID_VARIANT_BYTE: usize = 8;
/// Version 4, a random UUID, in the high four bits.
const UUID_VERSION_4: u8 = 0x40;
const UUID_VERSION_MASK: u8 = 0x0f;
/// The RFC 9562 variant, `10` in the high two bits.
const UUID_VARIANT_RFC_9562: u8 = 0x80;
const UUID_VARIANT_MASK: u8 = 0x3f;
/// The bytes after which a UUID's text has a hyphen: 8-4-4-4-12 digits.
const UUID_HYPHEN_AFTER: [usize; 4] = [4, 6, 8, 10];
/// The largest multiple of the number of codes that a `u32` holds: a draw above it is drawn again,
/// so every code is equally likely.
const ROOM_CODE_DRAW_LIMIT: u32 = u32::MAX - u32::MAX % RoomCode::COUNT;

fn random_bytes<const LENGTH: usize>() -> Result<[u8; LENGTH]> {
    let mut bytes = [0; LENGTH];
    getrandom::fill(&mut bytes).map_err(|error| Error::RustError(error.to_string()))?;
    Ok(bytes)
}

fn hexadecimal(bytes: &[u8], text: &mut String) {
    for byte in bytes {
        // Writing to a String does not fail.
        let _ = write!(text, "{byte:02x}");
    }
}

pub fn new_room_code() -> Result<RoomCode> {
    loop {
        let draw = u32::from_le_bytes(random_bytes()?);
        if draw < ROOM_CODE_DRAW_LIMIT {
            if let Some(code) = RoomCode::from_number(draw % RoomCode::COUNT) {
                return Ok(code);
            }
        }
    }
}

pub fn new_seat_token() -> Result<String> {
    let mut token = String::new();
    hexadecimal(&random_bytes::<TOKEN_BYTES>()?, &mut token);
    Ok(token)
}

/// The identifier of one entry into the queue, made as the player enters it: a relay asked for a
/// waiter is given only to the waiter with this identifier.
pub fn new_queue_entry_identifier() -> Result<String> {
    let mut identifier = String::new();
    hexadecimal(&random_bytes::<QUEUE_ENTRY_IDENTIFIER_BYTES>()?, &mut identifier);
    Ok(identifier)
}

/// A random UUID in its usual text form, as matchbox's `PeerId` reads it.
pub fn new_peer_id() -> Result<String> {
    let mut bytes = random_bytes::<UUID_BYTES>()?;
    bytes[UUID_VERSION_BYTE] = (bytes[UUID_VERSION_BYTE] & UUID_VERSION_MASK) | UUID_VERSION_4;
    bytes[UUID_VARIANT_BYTE] = (bytes[UUID_VARIANT_BYTE] & UUID_VARIANT_MASK) | UUID_VARIANT_RFC_9562;
    let mut text = String::new();
    let mut start = 0;
    for end in UUID_HYPHEN_AFTER {
        hexadecimal(&bytes[start..end], &mut text);
        text.push('-');
        start = end;
    }
    hexadecimal(&bytes[start..], &mut text);
    Ok(text)
}

/// Whether two tokens are equal, taking as long whichever byte differs, so the time a refusal takes
/// tells nothing about the token.
pub fn tokens_match(expected: &str, given: &str) -> bool {
    if expected.len() != given.len() {
        return false;
    }
    let difference = expected
        .bytes()
        .zip(given.bytes())
        .fold(0, |difference, (left, right)| difference | (left ^ right));
    difference == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peer_ids_are_version_4_uuids() {
        let id = new_peer_id().unwrap();
        let groups: Vec<&str> = id.split('-').collect();
        assert_eq!(
            groups.iter().map(|group| group.len()).collect::<Vec<_>>(),
            [8, 4, 4, 4, 12]
        );
        assert!(groups[2].starts_with('4'));
        assert!(matches!(groups[3].as_bytes()[0], b'8' | b'9' | b'a' | b'b'));
    }

    #[test]
    fn tokens_are_unguessable_and_compared_whole() {
        let token = new_seat_token().unwrap();
        // Two hexadecimal digits a byte.
        assert_eq!(token.len(), TOKEN_BYTES * 2);
        assert_ne!(token, new_seat_token().unwrap());
        assert!(tokens_match(&token, &token.clone()));
        assert!(!tokens_match(&token, &token[1..]));
        assert!(!tokens_match(&token, ""));
    }

    #[test]
    fn queue_entry_identifiers_are_random() {
        let identifier = new_queue_entry_identifier().unwrap();
        assert_eq!(identifier.len(), QUEUE_ENTRY_IDENTIFIER_BYTES * 2);
        assert_ne!(identifier, new_queue_entry_identifier().unwrap());
    }
}
