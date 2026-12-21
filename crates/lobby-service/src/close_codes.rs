//! WebSocket close codes the service sends (RFC 6455, section 7.4.1).

/// The socket did what it was opened for.
pub const NORMAL_CLOSURE: u16 = 1000;
/// The room is being deleted.
pub const GOING_AWAY: u16 = 1001;
/// A binary frame, where only text is spoken.
pub const UNSUPPORTED_DATA: u16 = 1003;
/// A frame that is not a message of the protocol.
pub const POLICY_VIOLATION: u16 = 1008;
/// The socket was opened by an older version of the service, whose memory of it this version
/// cannot read; the client connects again (1012, Service Restart, in IANA's registry of close codes).
pub const SERVICE_RESTART: u16 = 1012;
/// A frame over [`LARGEST_TEXT_FRAME`](crate::limits::LARGEST_TEXT_FRAME).
pub const MESSAGE_TOO_BIG: u16 = 1009;
