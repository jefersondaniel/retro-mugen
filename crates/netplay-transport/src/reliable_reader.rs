//! [`ReliableReader`]: how much of the reliable lane a frame reads, and when a peer that keeps
//! the transport behind is let go.
//!
//! matchbox queues what the peer sends without a bound, below anything the transport can count. The
//! transport reads [`MOST_RELIABLE_PACKETS_PER_FRAME`] a frame, far more than an honest peer sends,
//! so that an honest backlog (the "ready"s of seconds without polling) clears in one frame. A peer
//! that still leaves more waiting after [`MOST_FRAMES_BEHIND`] frames in a row sends faster than
//! the transport reads, and is let go; dropping the socket frees what matchbox queued. Memory is
//! therefore bounded by what a peer can send in that second, not absolutely.
//!
//! A full inbox pauses the reading the same way: the packet it could not take waits for the next
//! frame, and the frame counts as behind. An honest backlog drains as the game takes its
//! messages; a peer whose data the game never catches up with, or a game that stopped taking its
//! events, ends the connection after the same second.

/// The most reliable packets read in one frame: about a thousand. The transport's own packets cost
/// a byte's look each; game data is held only within the inbox's bounds.
pub const MOST_RELIABLE_PACKETS_PER_FRAME: usize = 1024;

/// How many frames in a row may end with packets still waiting before the peer counts as
/// flooding: about a second at 60 frames a second. One busy frame, or a few after a suspended
/// tab, are not enough.
pub const MOST_FRAMES_BEHIND: u32 = 60;

/// The most packets read after the peer left, to find its last messages. There is no frame after
/// this one, so it is the whole of that work.
pub const MOST_PACKETS_READ_AFTER_LEAVING: usize = MOST_RELIABLE_PACKETS_PER_FRAME;

/// What a packet asks of the reading.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PacketFlow<Stop> {
    /// Read the next one.
    Next,
    /// It cannot be taken yet: keep it, and read it first next frame.
    HoldBack,
    Stop(Stop),
}

/// How a frame's reading ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FrameRead<Stop> {
    /// Nothing more waits.
    CaughtUp,
    /// The budget ran out, or a packet was held back, with more waiting, which the next frame
    /// reads first.
    Behind,
    /// Behind [`MOST_FRAMES_BEHIND`] frames in a row.
    Flooding,
    /// A packet stopped the reading.
    Stopped(Stop),
}

/// Reads packets of type `Item` a frame at a time.
pub(crate) struct ReliableReader<Item> {
    /// The packet that showed more was waiting when the budget ran out, or that was held back;
    /// read first next frame.
    carried: Option<Item>,
    frames_behind: u32,
}

impl<Item> ReliableReader<Item> {
    pub(crate) fn new() -> Self {
        Self {
            carried: None,
            frames_behind: 0,
        }
    }

    /// Reads from `source` until it is empty, `handle` stops or holds a packet back, or the
    /// budget runs out.
    pub(crate) fn read_frame<Stop>(
        &mut self,
        mut source: impl FnMut() -> Option<Item>,
        mut handle: impl FnMut(&Item) -> PacketFlow<Stop>,
    ) -> FrameRead<Stop> {
        let mut read = 0;
        loop {
            let Some(item) = self.carried.take().or_else(&mut source) else {
                self.frames_behind = 0;
                return FrameRead::CaughtUp;
            };
            if read == MOST_RELIABLE_PACKETS_PER_FRAME {
                return self.fall_behind(item);
            }
            read += 1;
            match handle(&item) {
                PacketFlow::Next => {}
                PacketFlow::HoldBack => return self.fall_behind(item),
                PacketFlow::Stop(stop) => return FrameRead::Stopped(stop),
            }
        }
    }

    fn fall_behind<Stop>(&mut self, waiting: Item) -> FrameRead<Stop> {
        self.carried = Some(waiting);
        self.frames_behind += 1;
        if self.frames_behind >= MOST_FRAMES_BEHIND {
            FrameRead::Flooding
        } else {
            FrameRead::Behind
        }
    }

    /// What is left once the peer is gone: the carried packet, then at most
    /// [`MOST_PACKETS_READ_AFTER_LEAVING`] from `source`.
    pub(crate) fn last_packets<'reader>(
        &'reader mut self,
        source: impl FnMut() -> Option<Item> + 'reader,
    ) -> impl Iterator<Item = Item> + 'reader {
        self.carried
            .take()
            .into_iter()
            .chain(std::iter::from_fn(source).take(MOST_PACKETS_READ_AFTER_LEAVING))
    }
}

#[cfg(test)]
mod tests {
    use netplay::{TransportDesk, TransportEvent};

    use super::*;
    use crate::event_outbox::desk_has_room;
    use crate::peer_watch::{PeerStep, PeerWatch};
    use crate::reliable_inbox::{ReliableInbox, MOST_WAITING_MESSAGES};
    use crate::reliable_packet::{ReliablePacket, READY_PACKET};

    const PEER: u8 = 1;

    type Queued = (u8, Vec<u8>);

    fn keep_reading(_item: &u32) -> PacketFlow<()> {
        PacketFlow::Next
    }

    /// A connected peer's watch, greeted both ways.
    fn connected_watch() -> PeerWatch<u8> {
        let mut watch = PeerWatch::new(true);
        watch.peer_changed(PEER, true, 0);
        watch.ready_received();
        watch.acknowledgement_received();
        watch
    }

    /// One frame of reading as the peer connection does it.
    fn read_like_the_transport(
        reader: &mut ReliableReader<Queued>,
        queued: &mut impl Iterator<Item = Queued>,
        watch: &mut PeerWatch<u8>,
        inbox: &mut ReliableInbox,
    ) -> FrameRead<PeerStep> {
        reader.read_frame(
            || queued.next(),
            |(sender, packet)| {
                let outcome = inbox.read_packet(watch, *sender, packet);
                match outcome.step {
                    _ if outcome.held_back => PacketFlow::HoldBack,
                    PeerStep::Wait | PeerStep::Connected => PacketFlow::Next,
                    step => PacketFlow::Stop(step),
                }
            },
        )
    }

    #[test]
    fn a_hundred_queued_readies_pass_in_one_frame() {
        const READIES: usize = 100;
        let mut watch = PeerWatch::new(true);
        watch.peer_changed(PEER, true, 0);
        let mut inbox = ReliableInbox::new();
        let mut queued = (0..READIES).map(|_| (PEER, READY_PACKET.to_vec()));
        let mut reader = ReliableReader::new();
        let read = read_like_the_transport(&mut reader, &mut queued, &mut watch, &mut inbox);
        assert_eq!(read, FrameRead::CaughtUp);
        assert_eq!(watch.linked_peer(), Some(PEER));
    }

    #[test]
    fn two_hundred_queued_messages_reach_the_desk_in_order() {
        const MESSAGES: u8 = 200;
        let mut watch = connected_watch();
        let mut inbox = ReliableInbox::new();
        let mut queued = (0..MESSAGES).map(|number| (PEER, ReliablePacket::game_message(&[number])));
        let mut reader = ReliableReader::new();
        let mut desk = TransportDesk::new();
        let mut taken = Vec::new();
        for _ in 0..MOST_FRAMES_BEHIND {
            let read = read_like_the_transport(&mut reader, &mut queued, &mut watch, &mut inbox);
            assert!(matches!(read, FrameRead::CaughtUp | FrameRead::Behind), "{read:?}");
            while desk_has_room(&desk) {
                let Some(message) = inbox.take() else { break };
                desk.deliver(TransportEvent::Message(message)).unwrap();
            }
            taken.extend(std::iter::from_fn(|| desk.next_event()));
        }
        let expected: Vec<TransportEvent> = (0..MESSAGES)
            .map(|number| TransportEvent::Message(vec![number]))
            .collect();
        assert_eq!(taken, expected);
        assert_eq!(watch.connected_peer(), Some(PEER));
    }

    #[test]
    fn a_game_that_takes_nothing_ends_the_connection_after_a_second() {
        let mut watch = connected_watch();
        let mut inbox = ReliableInbox::new();
        let mut queued = (0..=MOST_WAITING_MESSAGES).map(|_| (PEER, ReliablePacket::game_message(&[0])));
        let mut reader = ReliableReader::new();
        for _ in 1..MOST_FRAMES_BEHIND {
            assert_eq!(
                read_like_the_transport(&mut reader, &mut queued, &mut watch, &mut inbox),
                FrameRead::Behind
            );
        }
        assert_eq!(
            read_like_the_transport(&mut reader, &mut queued, &mut watch, &mut inbox),
            FrameRead::Flooding
        );
    }

    #[test]
    fn a_source_that_always_has_more_is_let_go_after_a_second_of_frames() {
        let mut counter = 0;
        let mut endless = || {
            counter += 1;
            Some(counter)
        };
        let mut reader = ReliableReader::new();
        for _ in 1..MOST_FRAMES_BEHIND {
            assert_eq!(reader.read_frame(&mut endless, keep_reading), FrameRead::Behind);
        }
        assert_eq!(reader.read_frame(&mut endless, keep_reading), FrameRead::Flooding);
    }

    #[test]
    fn an_honest_backlog_resets_the_count() {
        let mut reader = ReliableReader::new();
        for _ in 0..2 * MOST_FRAMES_BEHIND {
            let mut backlog = 0..MOST_RELIABLE_PACKETS_PER_FRAME as u32 + 1;
            assert_eq!(reader.read_frame(|| backlog.next(), keep_reading), FrameRead::Behind);
            // The carried packet, then nothing.
            assert_eq!(reader.read_frame(|| backlog.next(), keep_reading), FrameRead::CaughtUp);
        }
    }

    #[test]
    fn nothing_is_lost_across_frames_and_the_last_reading_is_bounded() {
        let total = MOST_RELIABLE_PACKETS_PER_FRAME as u32 + MOST_PACKETS_READ_AFTER_LEAVING as u32 + 10;
        let mut source = 0..total;
        let mut reader = ReliableReader::new();
        let mut seen = Vec::new();
        reader.read_frame(
            || source.next(),
            |item| {
                seen.push(*item);
                PacketFlow::<()>::Next
            },
        );
        seen.extend(reader.last_packets(|| source.next()));
        let expected: Vec<u32> = (0..seen.len() as u32).collect();
        assert_eq!(seen, expected);
        assert_eq!(
            seen.len(),
            MOST_RELIABLE_PACKETS_PER_FRAME + 1 + MOST_PACKETS_READ_AFTER_LEAVING
        );
    }
}
