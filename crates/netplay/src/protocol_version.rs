//! [`WIRE_PROTOCOL_VERSION`]: the one version of what two peers exchange.

/// The version of everything two peers exchange: the match flow's messages on the reliable lane, the
/// session's datagrams on the unreliable one, and the link that has the two lanes. It is the
/// `protocol_version` of a match key, so peers that differ are never matched, and the first byte of
/// every datagram. A change an older peer would misread raises it.
pub const WIRE_PROTOCOL_VERSION: u16 = 4;

/// The version as the datagram's first byte carries it.
pub(crate) const WIRE_PROTOCOL_VERSION_BYTE: u8 = {
    assert!(
        WIRE_PROTOCOL_VERSION <= u8::MAX as u16,
        "a datagram carries the protocol version in one byte"
    );
    WIRE_PROTOCOL_VERSION as u8
};
