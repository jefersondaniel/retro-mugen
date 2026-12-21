//! Percent-encoding of a query string value (RFC 3986, section 2.1).

use std::fmt::Write;

/// A percent sign is followed by two hexadecimal digits.
const ESCAPE_LENGTH: usize = 3;
const HEXADECIMAL_RADIX: u32 = 16;
/// A hexadecimal digit holds four bits.
const BITS_PER_HEXADECIMAL_DIGIT: u32 = 4;

/// Appends `value` to `out`, every byte but the unreserved ones (RFC 3986, section 2.3) written as
/// `%XX`. A `+` is escaped too, so no reader takes it for a space.
pub(crate) fn percent_encode_into(value: &str, out: &mut String) {
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            // Writing to a String does not fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
}

/// The text `value` stands for, or nothing when an escape is broken or the bytes are not UTF-8.
/// A `+` stays a `+`.
pub(crate) fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let escape = bytes.get(index + 1..index + ESCAPE_LENGTH)?;
            let high = char::from(escape[0]).to_digit(HEXADECIMAL_RADIX)?;
            let low = char::from(escape[1]).to_digit(HEXADECIMAL_RADIX)?;
            decoded.push(((high << BITS_PER_HEXADECIMAL_DIGIT) | low) as u8);
            index += ESCAPE_LENGTH;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_what_it_writes() {
        let mut encoded = String::new();
        percent_encode_into("0.1.0+3cd1ecb é&=", &mut encoded);
        assert_eq!(encoded, "0.1.0%2B3cd1ecb%20%C3%A9%26%3D");
        assert_eq!(percent_decode(&encoded).as_deref(), Some("0.1.0+3cd1ecb é&="));
    }

    #[test]
    fn refuses_broken_escapes() {
        for text in ["%", "%2", "%zz", "a%2", "%C3"] {
            assert_eq!(percent_decode(text), None, "{text:?}");
        }
    }
}
