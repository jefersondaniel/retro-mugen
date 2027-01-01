//! [`EventOutbox`]: the events the transport must not lose, held until the desk has room for them.

use std::collections::VecDeque;

use netplay::{TransportDesk, TransportEvent, TRANSPORT_QUEUE_CAPACITY};

/// Room for what one frame brings in the usual case (a reply, a connection, a failure); more only
/// when the game stops taking its events.
const USUAL_WAITING_EVENTS: usize = 8;

/// Everything but datagrams, in order. Those go straight to the desk, where a new one takes the
/// place of the oldest when there is no room.
pub(crate) struct EventOutbox {
    waiting: VecDeque<TransportEvent>,
}

impl EventOutbox {
    pub(crate) fn new() -> Self {
        Self {
            waiting: VecDeque::with_capacity(USUAL_WAITING_EVENTS),
        }
    }

    pub(crate) fn push(&mut self, event: TransportEvent) {
        self.waiting.push_back(event);
    }

    pub(crate) fn len(&self) -> usize {
        self.waiting.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Moves what waits onto the desk, oldest first, while it has room.
    pub(crate) fn flush(&mut self, desk: &mut TransportDesk) {
        while desk_has_room(desk) {
            let Some(event) = self.waiting.pop_front() else {
                return;
            };
            // Cannot fail: the desk has room for one more of anything.
            let _ = desk.deliver(event);
        }
    }

    /// Forgets what waits, for a transport that starts afresh.
    pub(crate) fn clear(&mut self) {
        self.waiting.clear();
    }
}

/// Whether the desk takes one more event of any kind.
fn desk_has_room(desk: &TransportDesk) -> bool {
    desk.waiting_events() < TRANSPORT_QUEUE_CAPACITY
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_what_the_desk_has_no_room_for() {
        let mut desk = TransportDesk::new();
        for _ in 0..TRANSPORT_QUEUE_CAPACITY {
            desk.deliver(TransportEvent::PeerConnected).unwrap();
        }
        let mut outbox = EventOutbox::new();
        outbox.push(TransportEvent::Message(vec![1]));
        outbox.push(TransportEvent::PeerLeft);
        outbox.flush(&mut desk);
        assert!(!outbox.is_empty());

        desk.next_event();
        outbox.flush(&mut desk);
        assert!(!outbox.is_empty());
        while desk.next_event() != Some(TransportEvent::Message(vec![1])) {}
        outbox.flush(&mut desk);
        assert!(outbox.is_empty());
        assert_eq!(desk.next_event(), Some(TransportEvent::PeerLeft));
    }
}
