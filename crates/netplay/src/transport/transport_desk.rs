//! [`TransportDesk`]: where the game and its host leave each other what crosses the network.

use crate::transport::datagram_bytes::DatagramBytes;
use crate::transport::transport_event::TransportEvent;
use crate::transport::transport_queue::TransportQueue;
use crate::transport::transport_request::TransportRequest;

pub use crate::transport::transport_queue::TransportDeskFull;

/// How many requests, and how many events, wait on a desk at most. A second of datagrams at 60
/// ticks a second, and room for the few messages a match sends.
pub const TRANSPORT_QUEUE_CAPACITY: usize = 64;

/// Two bounded queues: requests from the game for the host, events from the host for the game.
pub struct TransportDesk {
    requests: TransportQueue<TransportRequest>,
    events: TransportQueue<TransportEvent>,
}

impl TransportDesk {
    pub fn new() -> Self {
        Self {
            requests: TransportQueue::new(TRANSPORT_QUEUE_CAPACITY),
            events: TransportQueue::new(TRANSPORT_QUEUE_CAPACITY),
        }
    }

    /// The game leaves a request. On a full desk the oldest datagram waiting makes room for a
    /// new datagram; anything else, and a datagram on a desk full of other requests, is refused.
    /// A [`TransportRequest::Leave`] the desk takes also drops every event waiting: they are of the
    /// transport being left, and none must reach the next attempt. One refused leaves them, as the
    /// transport stays.
    pub fn request(&mut self, request: TransportRequest) -> Result<(), TransportDeskFull> {
        let leaving = request == TransportRequest::Leave;
        self.requests.push(request)?;
        if leaving {
            self.discard_waiting_events();
        }
        Ok(())
    }

    /// Drops every event waiting, for when a connection is left or replaced by a new attempt:
    /// what it brought must not reach the next one.
    pub fn discard_waiting_events(&mut self) {
        while self.events.pop().is_some() {}
    }

    /// The game leaves a datagram for the peer. Losing one is what the unreliable lane does
    /// anyway, so a refusal is not reported.
    pub fn send_datagram(&mut self, datagram: &DatagramBytes) {
        let _ = self.requests.push(TransportRequest::Datagram(*datagram));
    }

    /// The game takes the oldest event.
    pub fn next_event(&mut self) -> Option<TransportEvent> {
        self.events.pop()
    }

    /// The host takes the oldest request.
    pub fn next_request(&mut self) -> Option<TransportRequest> {
        self.requests.pop()
    }

    /// The host leaves an event, with the same rule as [`request`](Self::request).
    pub fn deliver(&mut self, event: TransportEvent) -> Result<(), TransportDeskFull> {
        self.events.push(event)
    }

    pub fn waiting_requests(&self) -> usize {
        self.requests.len()
    }

    pub fn waiting_events(&self) -> usize {
        self.events.len()
    }
}

impl Default for TransportDesk {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn datagram(byte: u8) -> DatagramBytes {
        DatagramBytes::from_slice(&[byte]).unwrap()
    }

    #[test]
    fn a_full_desk_drops_its_oldest_datagram() {
        let mut desk = TransportDesk::new();
        desk.deliver(TransportEvent::Message(vec![7])).unwrap();
        for byte in 0..TRANSPORT_QUEUE_CAPACITY as u8 {
            let _ = desk.deliver(TransportEvent::Datagram(datagram(byte)));
        }
        assert_eq!(desk.waiting_events(), TRANSPORT_QUEUE_CAPACITY);
        assert_eq!(desk.next_event(), Some(TransportEvent::Message(vec![7])));
        assert_eq!(desk.next_event(), Some(TransportEvent::Datagram(datagram(1))));
    }

    #[test]
    fn leaving_drops_the_events_of_the_transport_left() {
        let mut desk = TransportDesk::new();
        desk.deliver(TransportEvent::PeerConnected).unwrap();
        desk.deliver(TransportEvent::Message(vec![7])).unwrap();
        desk.deliver(TransportEvent::Datagram(datagram(1))).unwrap();
        desk.request(TransportRequest::Leave).unwrap();
        assert_eq!(desk.waiting_events(), 0);
        assert_eq!(desk.next_request(), Some(TransportRequest::Leave));
        desk.deliver(TransportEvent::PeerLeft).unwrap();
        assert_eq!(desk.next_event(), Some(TransportEvent::PeerLeft));
    }

    #[test]
    fn a_refused_leave_keeps_the_events_of_the_transport_that_stays() {
        let mut desk = TransportDesk::new();
        for _ in 0..TRANSPORT_QUEUE_CAPACITY {
            desk.request(TransportRequest::Message(vec![1])).unwrap();
        }
        desk.deliver(TransportEvent::Message(vec![7])).unwrap();
        assert_eq!(desk.request(TransportRequest::Leave), Err(TransportDeskFull));
        assert_eq!(desk.next_event(), Some(TransportEvent::Message(vec![7])));
    }

    #[test]
    fn discarding_waiting_events_keeps_the_requests() {
        let mut desk = TransportDesk::new();
        desk.request(TransportRequest::Message(vec![1])).unwrap();
        desk.deliver(TransportEvent::PeerConnected).unwrap();
        desk.deliver(TransportEvent::Message(vec![7])).unwrap();
        desk.discard_waiting_events();
        assert_eq!(desk.waiting_events(), 0);
        assert_eq!(desk.next_request(), Some(TransportRequest::Message(vec![1])));
        desk.deliver(TransportEvent::PeerLeft).unwrap();
        assert_eq!(desk.next_event(), Some(TransportEvent::PeerLeft));
    }

    #[test]
    fn a_full_desk_refuses_a_message() {
        let mut desk = TransportDesk::new();
        for byte in 0..TRANSPORT_QUEUE_CAPACITY as u8 {
            desk.send_datagram(&datagram(byte));
        }
        assert_eq!(desk.request(TransportRequest::Message(vec![1])), Err(TransportDeskFull));
        for _ in 0..TRANSPORT_QUEUE_CAPACITY {
            desk.next_request();
        }
        for _ in 0..TRANSPORT_QUEUE_CAPACITY {
            desk.request(TransportRequest::Message(vec![1])).unwrap();
        }
        assert_eq!(
            desk.request(TransportRequest::Datagram(datagram(0))),
            Err(TransportDeskFull)
        );
        assert_eq!(desk.waiting_requests(), TRANSPORT_QUEUE_CAPACITY);
    }
}
