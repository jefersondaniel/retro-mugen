//! [`ReliableInbox`]: the peer's messages held until the game takes them, within bounds, so that a
//! peer cannot make this side hold unlimited memory or spend unlimited time in a frame.
//!
//! Only the game's data counts. A message longer than [`LARGEST_GAME_MESSAGE_BYTES`] lets the peer
//! go: [`TransportEvent::PeerLeft`] once the game knows it,
//! [`TransportFailure::CannotReachPeer`](netplay::TransportFailure::CannotReachPeer) while
//! greeting. An inbox at [`MOST_WAITING_MESSAGES`] or [`MOST_WAITING_BYTES`] holds the next message
//! back until the game takes some: reading pauses, and a peer that keeps it paused is let go as one
//! that keeps the transport behind (see `reliable_reader`). Nothing is cut short in silence. The
//! transport's own packets are never held and never a reason to let a peer go, however often they
//! repeat: a side not polled for seconds finds many "ready"s waiting, all of them legitimate.

use std::collections::VecDeque;

use netplay::match_flow::MAXIMUM_MESSAGE_LENGTH;
use netplay::{TransportEvent, TRANSPORT_QUEUE_CAPACITY};

use crate::event_outbox::EventOutbox;
use crate::peer_watch::{PeerStep, PeerWatch};
use crate::reliable_packet::ReliablePacket;

/// The longest game message the transport takes: four times the match flow's longest
/// ([`MAXIMUM_MESSAGE_LENGTH`]), and what a webrtc-rs data channel delivers in one message.
pub const LARGEST_GAME_MESSAGE_BYTES: usize = 16 * 1024;

const _: () = assert!(LARGEST_GAME_MESSAGE_BYTES >= MAXIMUM_MESSAGE_LENGTH);

/// The most messages held while the game does not take them: as many as its desk holds.
pub const MOST_WAITING_MESSAGES: usize = TRANSPORT_QUEUE_CAPACITY;

/// The most bytes held while the game does not take them: a few of the longest messages. A
/// match sends a handful of short ones.
pub const MOST_WAITING_BYTES: usize = 4 * LARGEST_GAME_MESSAGE_BYTES;

/// Room for the few messages that come together when a match starts.
const USUAL_WAITING_MESSAGES: usize = 8;

/// A message the inbox may not hold: too long, or too many waiting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct InboxOverflow;

/// What one reliable packet asks of the transport.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PacketOutcome<Peer> {
    pub(crate) step: PeerStep,
    /// Answer a "ready" of this peer.
    pub(crate) acknowledge: Option<Peer>,
    /// A game message the inbox has no room for yet: read it again once the game took some.
    pub(crate) held_back: bool,
}

pub(crate) struct ReliableInbox {
    messages: VecDeque<Vec<u8>>,
    bytes: usize,
}

impl ReliableInbox {
    pub(crate) fn new() -> Self {
        Self {
            messages: VecDeque::with_capacity(USUAL_WAITING_MESSAGES),
            bytes: 0,
        }
    }

    /// Reads one reliable `packet` from `sender`: the greeting's packets go to `watch`, the game's
    /// messages are held.
    pub(crate) fn read_packet<Peer: Copy + Eq>(
        &mut self,
        watch: &mut PeerWatch<Peer>,
        sender: Peer,
        packet: &[u8],
    ) -> PacketOutcome<Peer> {
        let wait = PacketOutcome {
            step: PeerStep::Wait,
            acknowledge: None,
            held_back: false,
        };
        // matchbox can deliver a packet before it reports its sender connected, and a "ready"
        // then is dropped: the peer says it again.
        if Some(sender) != watch.linked_peer() {
            return wait;
        }
        match ReliablePacket::read(packet) {
            // Only a message no inbox could hold lets the peer go; a full one waits for the game.
            Some(ReliablePacket::GameMessage(message)) if message.len() > LARGEST_GAME_MESSAGE_BYTES => PacketOutcome {
                step: watch.bounds_broken(),
                ..wait
            },
            Some(ReliablePacket::GameMessage(message)) => match self.admit(message) {
                Ok(()) => wait,
                Err(InboxOverflow) => PacketOutcome {
                    held_back: true,
                    ..wait
                },
            },
            // Every "ready" is answered: one whose answer was lost is said again.
            Some(ReliablePacket::Ready) => PacketOutcome {
                step: watch.ready_received(),
                acknowledge: Some(sender),
                held_back: false,
            },
            Some(ReliablePacket::ReadyAcknowledged) => PacketOutcome {
                step: watch.acknowledgement_received(),
                ..wait
            },
            None => wait,
        }
    }

    /// Holds `message` after the others, or refuses it when it breaks a bound.
    pub(crate) fn admit(&mut self, message: &[u8]) -> Result<(), InboxOverflow> {
        let bytes = self.bytes + message.len();
        if message.len() > LARGEST_GAME_MESSAGE_BYTES
            || self.messages.len() >= MOST_WAITING_MESSAGES
            || bytes > MOST_WAITING_BYTES
        {
            return Err(InboxOverflow);
        }
        self.messages.push_back(message.to_vec());
        self.bytes = bytes;
        Ok(())
    }

    /// The oldest message held.
    pub(crate) fn take(&mut self) -> Option<Vec<u8>> {
        let message = self.messages.pop_front()?;
        self.bytes -= message.len();
        Some(message)
    }

    /// What `departed` sent before it left: what the inbox holds, then what is still unread
    /// (`packets`), in order, into the outbox ahead of the `PeerLeft` the caller adds. `packets`
    /// is bounded by its caller
    /// ([`ReliableReader::last_packets`](crate::reliable_reader::ReliableReader::last_packets)),
    /// and what it adds by [`MOST_WAITING_BYTES`]; the transport's packets are skipped, and past a
    /// bound the rest is not read.
    pub(crate) fn keep_last_messages<Peer: Eq, Bytes: AsRef<[u8]>>(
        &mut self,
        packets: impl Iterator<Item = (Peer, Bytes)>,
        departed: Option<Peer>,
        outbox: &mut EventOutbox,
    ) {
        while let Some(message) = self.take() {
            outbox.push(TransportEvent::Message(message));
        }
        let mut bytes = 0;
        for (sender, packet) in packets {
            if Some(&sender) != departed.as_ref() {
                continue;
            }
            if let Some(ReliablePacket::GameMessage(message)) = ReliablePacket::read(packet.as_ref()) {
                bytes += message.len();
                if message.len() > LARGEST_GAME_MESSAGE_BYTES || bytes > MOST_WAITING_BYTES {
                    break;
                }
                outbox.push(TransportEvent::Message(message.to_vec()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use netplay::TransportDesk;

    use super::*;
    use crate::reliable_packet::READY_PACKET;

    const PEER: u8 = 1;
    const OTHER_PEER: u8 = 2;

    fn events(outbox: &mut EventOutbox) -> Vec<TransportEvent> {
        let mut desk = TransportDesk::new();
        outbox.flush(&mut desk);
        std::iter::from_fn(|| desk.next_event()).collect()
    }

    #[test]
    fn keeps_what_the_departed_peer_sent_last_in_order() {
        let mut inbox = ReliableInbox::new();
        inbox.admit(&[1]).unwrap();
        let packets = vec![
            (PEER, ReliablePacket::game_message(&[2])),
            (PEER, READY_PACKET.to_vec()),
            (OTHER_PEER, ReliablePacket::game_message(&[9])),
            (PEER, ReliablePacket::game_message(&[3])),
        ];
        let mut outbox = EventOutbox::new();
        inbox.keep_last_messages(packets.into_iter(), Some(PEER), &mut outbox);
        assert_eq!(
            events(&mut outbox),
            [1, 2, 3].map(|byte| TransportEvent::Message(vec![byte]))
        );
    }

    #[test]
    fn a_hundred_readies_do_not_end_the_connection() {
        const READIES: usize = 100;
        for greeted in [false, true] {
            let mut watch = PeerWatch::new(true);
            watch.peer_changed(PEER, true, 0);
            if greeted {
                watch.acknowledgement_received();
            }
            let mut inbox = ReliableInbox::new();
            for _ in 0..READIES {
                let outcome = inbox.read_packet(&mut watch, PEER, &READY_PACKET);
                assert!(matches!(outcome.step, PeerStep::Wait | PeerStep::Connected));
                assert_eq!(outcome.acknowledge, Some(PEER));
            }
            assert_eq!(watch.connected_peer(), greeted.then_some(PEER));
            assert_eq!(inbox.take(), None);
        }
    }

    #[test]
    fn game_data_past_a_bound_lets_the_peer_go() {
        let mut watch = PeerWatch::new(true);
        watch.peer_changed(PEER, true, 0);
        watch.ready_received();
        watch.acknowledgement_received();
        let mut inbox = ReliableInbox::new();
        let too_long = ReliablePacket::game_message(&[0; LARGEST_GAME_MESSAGE_BYTES + 1]);
        assert_eq!(inbox.read_packet(&mut watch, PEER, &too_long).step, PeerStep::Left);
    }

    #[test]
    fn refuses_a_message_too_long() {
        let mut inbox = ReliableInbox::new();
        assert!(inbox.admit(&[0; LARGEST_GAME_MESSAGE_BYTES]).is_ok());
        let mut inbox = ReliableInbox::new();
        assert_eq!(inbox.admit(&[0; LARGEST_GAME_MESSAGE_BYTES + 1]), Err(InboxOverflow));
    }

    #[test]
    fn holds_so_many_messages_and_bytes_and_no_more() {
        let mut inbox = ReliableInbox::new();
        for _ in 0..MOST_WAITING_MESSAGES {
            inbox.admit(&[0]).unwrap();
        }
        assert_eq!(inbox.admit(&[0]), Err(InboxOverflow));
        inbox.take();
        assert!(inbox.admit(&[0]).is_ok());

        let mut inbox = ReliableInbox::new();
        let longest = vec![0; LARGEST_GAME_MESSAGE_BYTES];
        for _ in 0..MOST_WAITING_BYTES / LARGEST_GAME_MESSAGE_BYTES {
            inbox.admit(&longest).unwrap();
        }
        assert_eq!(inbox.admit(&[0]), Err(InboxOverflow));
        inbox.take();
        assert!(inbox.admit(&longest).is_ok());
    }
}
