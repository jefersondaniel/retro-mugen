//! [`ReliablePacket`]: what travels on the reliable lane. Its first byte says whose it is: the
//! game's message, or one of the transport's own greeting packets (see `peer_watch`). Nothing of
//! the transport's reaches the game, and no game message is taken for the transport's.
//!
//! Both ends must speak the same packets, which the match key's protocol version guarantees: two
//! builds that differ here are never matched.

/// The first byte of a game message; the rest is the message.
const GAME_MESSAGE_PREFIX: u8 = 0;
/// "Ready": this side's lanes are open.
const READY_PREFIX: u8 = 1;
/// "Your ready came".
const READY_ACKNOWLEDGED_PREFIX: u8 = 2;

pub(crate) const READY_PACKET: [u8; 1] = [READY_PREFIX];
pub(crate) const READY_ACKNOWLEDGED_PACKET: [u8; 1] = [READY_ACKNOWLEDGED_PREFIX];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReliablePacket<'packet> {
    GameMessage(&'packet [u8]),
    Ready,
    ReadyAcknowledged,
}

impl<'packet> ReliablePacket<'packet> {
    /// The packet `bytes` hold, or nothing for an empty packet or an unknown first byte.
    pub(crate) fn read(bytes: &'packet [u8]) -> Option<Self> {
        let (prefix, rest) = bytes.split_first()?;
        match (*prefix, rest.is_empty()) {
            (GAME_MESSAGE_PREFIX, _) => Some(Self::GameMessage(rest)),
            (READY_PREFIX, true) => Some(Self::Ready),
            (READY_ACKNOWLEDGED_PREFIX, true) => Some(Self::ReadyAcknowledged),
            _ => None,
        }
    }

    /// The packet that carries the game's `message`.
    pub(crate) fn game_message(message: &[u8]) -> Vec<u8> {
        let mut packet = Vec::with_capacity(message.len() + 1);
        packet.push(GAME_MESSAGE_PREFIX);
        packet.extend_from_slice(message);
        packet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_what_it_writes() {
        for message in [&[][..], &[READY_PREFIX], &[READY_ACKNOWLEDGED_PREFIX, 7], &[1, 2, 3]] {
            let packet = ReliablePacket::game_message(message);
            assert_eq!(
                ReliablePacket::read(&packet),
                Some(ReliablePacket::GameMessage(message))
            );
        }
        assert_eq!(ReliablePacket::read(&READY_PACKET), Some(ReliablePacket::Ready));
        assert_eq!(
            ReliablePacket::read(&READY_ACKNOWLEDGED_PACKET),
            Some(ReliablePacket::ReadyAcknowledged)
        );
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        assert_eq!(ReliablePacket::read(&[]), None);
        assert_eq!(ReliablePacket::read(&[READY_PREFIX, 0]), None);
        assert_eq!(ReliablePacket::read(&[u8::MAX]), None);
    }
}
