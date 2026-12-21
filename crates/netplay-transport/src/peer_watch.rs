//! [`PeerWatch`]: what the peer connection's changes, the transport's own greeting and the clock
//! mean for the game, without the connection. matchbox gives a handshake no deadline of its own;
//! this is where it gets one.
//!
//! When matchbox says the peer connected, the transport does not believe it yet: on native, the
//! first message the side that connects first sends can be lost (see `peer_connection`). Each side
//! sends a transport-level "ready" on the reliable lane, again every [`READY_REPEAT_MILLISECONDS`],
//! and answers each "ready" it gets with an acknowledgement. A side that has the peer's "ready" and
//! an acknowledgement of its own is connected, and only then is the game told.

use netplay::TransportFailure;

/// How long the peer may take to connect once it is known to be there, the greeting included. A
/// direct connection between two machines that can reach each other takes a second or two; a
/// browser gives up on a path it cannot find after 20 to 40 seconds.
pub const PEER_CONNECT_DEADLINE_MILLISECONDS: u64 = 30_000;

/// How often a side says "ready" again while its greeting is not done: a few round trips of a
/// distant peer, so that a lost one costs little and a slow one is not flooded.
pub(crate) const READY_REPEAT_MILLISECONDS: u64 = 100;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PeerPhase<Peer> {
    Waiting,
    /// matchbox connected `peer`; the two sides greet each other.
    Greeting(Greeting<Peer>),
    Connected(Peer),
    /// The peer left, could not be reached, or the signalling ended: the connection is done.
    Ended,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Greeting<Peer> {
    peer: Peer,
    since: u64,
    ready_sent_at: u64,
    /// The peer said "ready".
    peer_ready: bool,
    /// The peer acknowledged this side's "ready".
    acknowledged: bool,
}

/// What the transport does after a change, a packet or a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PeerStep {
    Wait,
    /// Say "ready" to the peer.
    SendReady,
    Connected,
    Left,
    Failed(TransportFailure),
}

/// One seat's connection to the other seat, identified by `Peer`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PeerWatch<Peer> {
    /// The lobby said the other seat is taken: the peer will come without being announced.
    expects_peer: bool,
    signal_opened_at: Option<u64>,
    announced_at: Option<u64>,
    phase: PeerPhase<Peer>,
    /// The peer matchbox had connected when the connection ended, whose last messages still
    /// count.
    departed_peer: Option<Peer>,
}

impl<Peer: Copy + Eq> PeerWatch<Peer> {
    /// `expects_peer` when the seat was taken second, or from the queue, which seats two at once.
    pub(crate) fn new(expects_peer: bool) -> Self {
        Self {
            expects_peer,
            signal_opened_at: None,
            announced_at: None,
            phase: PeerPhase::Waiting,
            departed_peer: None,
        }
    }

    pub(crate) fn signal_opened(&mut self, now: u64) {
        self.signal_opened_at.get_or_insert(now);
    }

    pub(crate) fn peer_announced(&mut self, now: u64) {
        self.announced_at.get_or_insert(now);
    }

    /// The peer the game knows: greeted both ways.
    pub(crate) fn connected_peer(&self) -> Option<Peer> {
        match self.phase {
            PeerPhase::Connected(peer) => Some(peer),
            PeerPhase::Waiting | PeerPhase::Greeting(_) | PeerPhase::Ended => None,
        }
    }

    /// The peer matchbox connected, greeted or not: the one whose packets count.
    pub(crate) fn linked_peer(&self) -> Option<Peer> {
        match self.phase {
            PeerPhase::Greeting(greeting) => Some(greeting.peer),
            PeerPhase::Connected(peer) => Some(peer),
            PeerPhase::Waiting | PeerPhase::Ended => None,
        }
    }

    /// The peer that was linked when the connection ended: what it sent before it went still
    /// reaches the game.
    pub(crate) fn departed_peer(&self) -> Option<Peer> {
        self.departed_peer
    }

    /// The peer sent more than the transport holds for it: a connected peer is let go as if it
    /// left, one still greeting could not be reached.
    pub(crate) fn bounds_broken(&mut self) -> PeerStep {
        match self.phase {
            PeerPhase::Connected(_) => self.end(PeerStep::Left),
            PeerPhase::Waiting | PeerPhase::Greeting(_) => {
                self.end(PeerStep::Failed(TransportFailure::CannotReachPeer))
            }
            PeerPhase::Ended => PeerStep::Wait,
        }
    }

    /// matchbox says `peer` connected (`true`) or disconnected (`false`).
    pub(crate) fn peer_changed(&mut self, peer: Peer, connected: bool, now: u64) -> PeerStep {
        match (self.phase, connected) {
            (PeerPhase::Waiting, true) => {
                self.phase = PeerPhase::Greeting(Greeting {
                    peer,
                    since: now,
                    ready_sent_at: now,
                    peer_ready: false,
                    acknowledged: false,
                });
                PeerStep::SendReady
            }
            // A handshake that failed, or a peer that left before it connected or greeted.
            (PeerPhase::Waiting, false) => self.end(PeerStep::Failed(TransportFailure::CannotReachPeer)),
            (PeerPhase::Greeting(greeting), false) if greeting.peer == peer => {
                self.end(PeerStep::Failed(TransportFailure::CannotReachPeer))
            }
            (PeerPhase::Connected(connected_peer), false) if connected_peer == peer => self.end(PeerStep::Left),
            // A room has two seats: no other peer is the game's.
            _ => PeerStep::Wait,
        }
    }

    /// The peer said "ready". The caller acknowledges it whatever the phase, so that a peer
    /// whose acknowledgement was lost hears it again.
    pub(crate) fn ready_received(&mut self) -> PeerStep {
        if let PeerPhase::Greeting(greeting) = &mut self.phase {
            greeting.peer_ready = true;
        }
        self.greeted()
    }

    /// The peer acknowledged this side's "ready". After the greeting, a late one is ignored.
    pub(crate) fn acknowledgement_received(&mut self) -> PeerStep {
        if let PeerPhase::Greeting(greeting) = &mut self.phase {
            greeting.acknowledged = true;
        }
        self.greeted()
    }

    fn greeted(&mut self) -> PeerStep {
        match self.phase {
            PeerPhase::Greeting(greeting) if greeting.peer_ready && greeting.acknowledged => {
                self.phase = PeerPhase::Connected(greeting.peer);
                PeerStep::Connected
            }
            _ => PeerStep::Wait,
        }
    }

    /// matchbox's loop ended: the socket is closed for good.
    pub(crate) fn signalling_ended(&mut self) -> PeerStep {
        match self.phase {
            PeerPhase::Waiting if self.signal_opened_at.is_some() => {
                self.end(PeerStep::Failed(TransportFailure::ServiceClosed))
            }
            PeerPhase::Waiting => self.end(PeerStep::Failed(TransportFailure::ServiceUnreachable)),
            PeerPhase::Greeting(_) => self.end(PeerStep::Failed(TransportFailure::CannotReachPeer)),
            PeerPhase::Connected(_) => self.end(PeerStep::Left),
            PeerPhase::Ended => PeerStep::Wait,
        }
    }

    /// The deadline: the peer has not connected and greeted [`PEER_CONNECT_DEADLINE_MILLISECONDS`]
    /// after it was known to be there. And while greeting, the next "ready".
    pub(crate) fn tick(&mut self, now: u64) -> PeerStep {
        let opened_with_a_peer = if self.expects_peer { self.signal_opened_at } else { None };
        let greeting_since = match self.phase {
            PeerPhase::Greeting(greeting) => Some(greeting.since),
            _ => None,
        };
        let expected_since = [self.announced_at, opened_with_a_peer, greeting_since]
            .into_iter()
            .flatten()
            .min();
        let past_deadline =
            expected_since.is_some_and(|since| now.saturating_sub(since) >= PEER_CONNECT_DEADLINE_MILLISECONDS);
        match &mut self.phase {
            PeerPhase::Waiting | PeerPhase::Greeting(_) if past_deadline => {
                self.end(PeerStep::Failed(TransportFailure::CannotReachPeer))
            }
            PeerPhase::Greeting(greeting)
                if now.saturating_sub(greeting.ready_sent_at) >= READY_REPEAT_MILLISECONDS =>
            {
                greeting.ready_sent_at = now;
                PeerStep::SendReady
            }
            _ => PeerStep::Wait,
        }
    }

    fn end(&mut self, step: PeerStep) -> PeerStep {
        self.departed_peer = self.linked_peer();
        self.phase = PeerPhase::Ended;
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 5_000;
    const PEER: u8 = 1;
    const OTHER_PEER: u8 = 2;

    /// A watch whose peer matchbox connected at `START`, greeted both ways.
    fn connected_watch() -> PeerWatch<u8> {
        let mut watch = PeerWatch::new(true);
        watch.signal_opened(START);
        assert_eq!(watch.peer_changed(PEER, true, START), PeerStep::SendReady);
        assert_eq!(watch.ready_received(), PeerStep::Wait);
        assert_eq!(watch.acknowledgement_received(), PeerStep::Connected);
        watch
    }

    #[test]
    fn connects_then_leaves() {
        let mut watch = connected_watch();
        assert_eq!(watch.connected_peer(), Some(PEER));
        assert_eq!(watch.peer_changed(OTHER_PEER, true, START), PeerStep::Wait);
        assert_eq!(watch.peer_changed(OTHER_PEER, false, START), PeerStep::Wait);
        assert_eq!(
            watch.tick(START + 10 * PEER_CONNECT_DEADLINE_MILLISECONDS),
            PeerStep::Wait
        );
        assert_eq!(watch.peer_changed(PEER, false, START), PeerStep::Left);
        assert_eq!(watch.connected_peer(), None);
        assert_eq!(watch.departed_peer(), Some(PEER));
        assert_eq!(watch.signalling_ended(), PeerStep::Wait);
    }

    #[test]
    fn the_game_hears_of_the_peer_only_once_greeted_both_ways() {
        for acknowledgement_first in [false, true] {
            let mut watch = PeerWatch::new(true);
            watch.peer_changed(PEER, true, START);
            assert_eq!(watch.connected_peer(), None);
            assert_eq!(watch.linked_peer(), Some(PEER));
            let first = if acknowledgement_first {
                watch.acknowledgement_received()
            } else {
                watch.ready_received()
            };
            assert_eq!(first, PeerStep::Wait);
            assert_eq!(watch.connected_peer(), None);
            let second = if acknowledgement_first {
                watch.ready_received()
            } else {
                watch.acknowledgement_received()
            };
            assert_eq!(second, PeerStep::Connected);
            assert_eq!(watch.connected_peer(), Some(PEER));
            // Late repeats change nothing.
            assert_eq!(watch.ready_received(), PeerStep::Wait);
            assert_eq!(watch.acknowledgement_received(), PeerStep::Wait);
        }
    }

    #[test]
    fn says_ready_again_until_greeted() {
        let mut watch = PeerWatch::<u8>::new(true);
        watch.peer_changed(PEER, true, START);
        assert_eq!(watch.tick(START + READY_REPEAT_MILLISECONDS - 1), PeerStep::Wait);
        assert_eq!(watch.tick(START + READY_REPEAT_MILLISECONDS), PeerStep::SendReady);
        assert_eq!(watch.tick(START + READY_REPEAT_MILLISECONDS + 1), PeerStep::Wait);
        watch.acknowledgement_received();
        assert_eq!(watch.tick(START + 2 * READY_REPEAT_MILLISECONDS), PeerStep::SendReady);
        watch.ready_received();
        assert_eq!(watch.tick(START + 3 * READY_REPEAT_MILLISECONDS), PeerStep::Wait);
    }

    #[test]
    fn a_greeting_that_never_ends_cannot_reach_the_peer() {
        let mut watch = PeerWatch::<u8>::new(false);
        watch.peer_changed(PEER, true, START);
        watch.ready_received();
        let mut now = START;
        while now < START + PEER_CONNECT_DEADLINE_MILLISECONDS - READY_REPEAT_MILLISECONDS {
            now += READY_REPEAT_MILLISECONDS;
            assert_eq!(watch.tick(now), PeerStep::SendReady);
        }
        assert_eq!(
            watch.tick(START + PEER_CONNECT_DEADLINE_MILLISECONDS),
            PeerStep::Failed(TransportFailure::CannotReachPeer)
        );
    }

    #[test]
    fn a_peer_lost_while_greeting_could_not_be_reached() {
        let mut watch = PeerWatch::<u8>::new(true);
        watch.peer_changed(PEER, true, START);
        assert_eq!(
            watch.peer_changed(PEER, false, START),
            PeerStep::Failed(TransportFailure::CannotReachPeer)
        );
        let mut watch = PeerWatch::<u8>::new(true);
        watch.peer_changed(PEER, true, START);
        assert_eq!(
            watch.signalling_ended(),
            PeerStep::Failed(TransportFailure::CannotReachPeer)
        );
    }

    #[test]
    fn a_peer_that_breaks_the_bounds_is_let_go() {
        let mut watch = connected_watch();
        assert_eq!(watch.bounds_broken(), PeerStep::Left);
        assert_eq!(watch.departed_peer(), Some(PEER));
        let mut watch = PeerWatch::<u8>::new(true);
        watch.peer_changed(PEER, true, START);
        assert_eq!(
            watch.bounds_broken(),
            PeerStep::Failed(TransportFailure::CannotReachPeer)
        );
    }

    #[test]
    fn the_end_of_the_loop_is_the_end_of_a_connected_peer() {
        let mut watch = connected_watch();
        assert_eq!(watch.signalling_ended(), PeerStep::Left);
    }

    #[test]
    fn a_creator_waits_for_its_friend_without_a_deadline() {
        let mut watch = PeerWatch::<u8>::new(false);
        watch.signal_opened(START);
        assert_eq!(
            watch.tick(START + 100 * PEER_CONNECT_DEADLINE_MILLISECONDS),
            PeerStep::Wait
        );

        let announced = START + 100 * PEER_CONNECT_DEADLINE_MILLISECONDS;
        watch.peer_announced(announced);
        assert_eq!(
            watch.tick(announced + PEER_CONNECT_DEADLINE_MILLISECONDS - 1),
            PeerStep::Wait
        );
        assert_eq!(
            watch.tick(announced + PEER_CONNECT_DEADLINE_MILLISECONDS),
            PeerStep::Failed(TransportFailure::CannotReachPeer)
        );
        assert_eq!(
            watch.tick(announced + 2 * PEER_CONNECT_DEADLINE_MILLISECONDS),
            PeerStep::Wait
        );
    }

    #[test]
    fn a_seat_with_a_peer_counts_from_the_signal_socket() {
        let mut watch = PeerWatch::<u8>::new(true);
        assert_eq!(watch.tick(START + PEER_CONNECT_DEADLINE_MILLISECONDS), PeerStep::Wait);
        watch.signal_opened(START);
        watch.peer_announced(START + 1_000);
        assert_eq!(
            watch.tick(START + PEER_CONNECT_DEADLINE_MILLISECONDS),
            PeerStep::Failed(TransportFailure::CannotReachPeer)
        );
    }

    #[test]
    fn a_failed_handshake_is_a_peer_that_cannot_be_reached() {
        let mut watch = PeerWatch::new(true);
        watch.signal_opened(START);
        assert_eq!(
            watch.peer_changed(PEER, false, START),
            PeerStep::Failed(TransportFailure::CannotReachPeer)
        );
    }

    #[test]
    fn signalling_that_ends_first_is_the_service() {
        let mut watch = PeerWatch::<u8>::new(true);
        watch.signal_opened(START);
        assert_eq!(
            watch.signalling_ended(),
            PeerStep::Failed(TransportFailure::ServiceClosed)
        );

        let mut watch = PeerWatch::<u8>::new(true);
        assert_eq!(
            watch.signalling_ended(),
            PeerStep::Failed(TransportFailure::ServiceUnreachable)
        );
    }
}
