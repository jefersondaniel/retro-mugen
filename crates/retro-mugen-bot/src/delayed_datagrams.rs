//! [`DelayedDatagrams`]: the fight's datagrams held back a while before they go, to try the bot
//! over a network slower than the one it is on.

use std::collections::VecDeque;

use netplay::{DatagramBytes, TransportDesk};

/// Room for the datagrams held back at once, made before the fight: four seconds of ticks at 60
/// a second. When it is full the oldest goes at once, as datagrams repeat what came before.
const HELD_DATAGRAMS: usize = 240;

/// A datagram and when it may go, in milliseconds into the fight.
struct HeldDatagram {
    due: u64,
    datagram: DatagramBytes,
}

/// The fight's datagrams on their way to the desk, each after the same wait.
pub struct DelayedDatagrams {
    delay_milliseconds: u64,
    held: VecDeque<HeldDatagram>,
}

impl DelayedDatagrams {
    /// Datagrams that wait `delay_milliseconds` each; none wait when it is 0.
    pub fn new(delay_milliseconds: u64) -> Self {
        let room = if delay_milliseconds == 0 { 0 } else { HELD_DATAGRAMS };
        Self {
            delay_milliseconds,
            held: VecDeque::with_capacity(room),
        }
    }

    /// Sends `datagram`, written `now_milliseconds` into the fight, once its wait is over.
    pub fn send(&mut self, datagram: &DatagramBytes, now_milliseconds: u64, desk: &mut TransportDesk) {
        if self.delay_milliseconds == 0 {
            desk.send_datagram(datagram);
            return;
        }
        if self.held.len() == HELD_DATAGRAMS {
            if let Some(oldest) = self.held.pop_front() {
                desk.send_datagram(&oldest.datagram);
            }
        }
        self.held.push_back(HeldDatagram {
            due: now_milliseconds + self.delay_milliseconds,
            datagram: *datagram,
        });
        self.send_due(now_milliseconds, desk);
    }

    /// Sends every datagram whose wait is over at `now_milliseconds`.
    pub fn send_due(&mut self, now_milliseconds: u64, desk: &mut TransportDesk) {
        while self.held.front().is_some_and(|held| held.due <= now_milliseconds) {
            if let Some(held) = self.held.pop_front() {
                desk.send_datagram(&held.datagram);
            }
        }
    }
}
