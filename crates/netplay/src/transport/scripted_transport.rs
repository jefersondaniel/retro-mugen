//! [`ScriptedTransport`]: two desks joined in memory, for tests and for two games in one process.
//!
//! Time is counted in steps: each [`step`](ScriptedTransport::step) takes every request both desks
//! hold, and delivers what is due. The reliable lane keeps its order and loses nothing; the
//! unreliable lane loses, repeats, delays and reorders datagrams as the [`TransportScript`] says,
//! drawn from a seed, so a run is the same every time. A lobby request on each desk seats the two
//! peers and connects them, as the service would.
//!
//! It allocates as it carries; a game's per-tick code never runs it outside tests.

use mugen_random::Random;

use crate::transport::scripted_lobby::{LobbyAnswer, ScriptedLobby, Side};
use crate::transport::transport_desk::TransportDesk;
use crate::transport::transport_event::{TransportEvent, TransportFailure};
use crate::transport::transport_request::TransportRequest;

/// The most a percentage is.
const ALL_PERCENT: u32 = 100;

/// From `shortest` to `longest` steps, both included.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StepRange {
    pub shortest: u32,
    pub longest: u32,
}

/// What the unreliable lane does to datagrams, and how late the reliable lane is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TransportScript {
    /// Of every hundred datagrams, how many are lost.
    pub loss_percent: u32,
    /// Of every hundred datagrams that are not lost, how many arrive twice.
    pub duplicate_percent: u32,
    /// How many steps after it is sent a datagram arrives.
    pub datagram_delay: StepRange,
    /// Whether a datagram may arrive before one sent earlier. When not, a datagram drawn to
    /// arrive sooner than the one before it waits for it.
    pub reorder: bool,
    /// How many steps after it is sent a message arrives.
    pub message_delay: u32,
}

impl TransportScript {
    /// Everything arrives on the next step, once and in order.
    pub const PERFECT: TransportScript = TransportScript {
        loss_percent: 0,
        duplicate_percent: 0,
        datagram_delay: StepRange {
            shortest: 1,
            longest: 1,
        },
        reorder: false,
        message_delay: 1,
    };
}

struct InFlight {
    due_step: u64,
    /// Breaks ties between what is due on the same step: what was sent first arrives first.
    sequence: u64,
    to: Side,
    event: TransportEvent,
}

pub struct ScriptedTransport {
    script: TransportScript,
    random: Random,
    step: u64,
    sequence: u64,
    in_flight: Vec<InFlight>,
    /// The step the latest message to each side is due, so that none overtakes another.
    last_message_due: [u64; 2],
    /// The same for datagrams, when they are not reordered.
    last_datagram_due: [u64; 2],
    lobby: ScriptedLobby,
    connected: bool,
}

impl ScriptedTransport {
    pub fn new(seed: i32, script: TransportScript) -> Self {
        Self {
            script,
            random: Random::new(seed),
            step: 0,
            sequence: 0,
            in_flight: Vec::new(),
            last_message_due: [0; 2],
            last_datagram_due: [0; 2],
            lobby: ScriptedLobby::new(),
            connected: false,
        }
    }

    /// Changes what the lanes do from now on, as a network that worsens or recovers.
    pub fn set_script(&mut self, script: TransportScript) {
        self.script = script;
    }

    /// Whether the two peers are connected.
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// Steps since the transport was made.
    pub fn steps(&self) -> u64 {
        self.step
    }

    /// Takes every request from both desks, then delivers what is due.
    pub fn step(&mut self, first: &mut TransportDesk, second: &mut TransportDesk) {
        self.step += 1;
        while let Some(request) = first.next_request() {
            self.carry(Side::First, request);
        }
        while let Some(request) = second.next_request() {
            self.carry(Side::Second, request);
        }
        self.deliver_due(first, second);
    }

    fn carry(&mut self, from: Side, request: TransportRequest) {
        let answers = match request {
            TransportRequest::CreateRoom { key } => self.lobby.create_room(from, key, &mut self.random),
            TransportRequest::JoinRoom { code, key } => self.lobby.join_room(from, code, &key),
            TransportRequest::JoinQueue { key } => self.lobby.join_queue(from, key, &mut self.random),
            TransportRequest::Leave => {
                self.lobby.leave();
                if std::mem::replace(&mut self.connected, false) {
                    self.send_now(from.other(), TransportEvent::PeerLeft);
                }
                return;
            }
            TransportRequest::Message(bytes) => {
                if !self.connected {
                    self.send_now(from, TransportEvent::Failed(TransportFailure::NoPeer));
                    return;
                }
                let to = from.other();
                let due = (self.step + u64::from(self.script.message_delay)).max(self.last_message_due[to.index()]);
                self.last_message_due[to.index()] = due;
                self.send(due, to, TransportEvent::Message(bytes));
                return;
            }
            TransportRequest::Datagram(datagram) => {
                if self.connected && !self.happens(self.script.loss_percent) {
                    let copies = if self.happens(self.script.duplicate_percent) {
                        2
                    } else {
                        1
                    };
                    for _ in 0..copies {
                        self.send_datagram(from.other(), TransportEvent::Datagram(datagram));
                    }
                }
                return;
            }
        };
        for LobbyAnswer { to, event } in answers {
            if event == TransportEvent::PeerConnected {
                self.connected = true;
            }
            self.send_now(to, event);
        }
    }

    fn happens(&mut self, percent: u32) -> bool {
        let drawn = self.random.new_int(0, ALL_PERCENT as i32 - 1);
        (drawn as u32) < percent
    }

    fn send_datagram(&mut self, to: Side, event: TransportEvent) {
        let delay = self.script.datagram_delay;
        let drawn = self.random.new_int(delay.shortest as i32, delay.longest as i32);
        let mut due = self.step + drawn.max(0) as u64;
        if !self.script.reorder {
            due = due.max(self.last_datagram_due[to.index()]);
            self.last_datagram_due[to.index()] = due;
        }
        self.send(due, to, event);
    }

    fn send_now(&mut self, to: Side, event: TransportEvent) {
        self.send(self.step, to, event);
    }

    fn send(&mut self, due_step: u64, to: Side, event: TransportEvent) {
        self.sequence += 1;
        self.in_flight.push(InFlight {
            due_step,
            sequence: self.sequence,
            to,
            event,
        });
    }

    /// Delivers what is due, oldest first. A message a full desk refuses waits, and so does
    /// everything after it for that desk, so the reliable lane keeps its order.
    fn deliver_due(&mut self, first: &mut TransportDesk, second: &mut TransportDesk) {
        self.in_flight
            .sort_by_key(|in_flight| (in_flight.due_step, in_flight.sequence));
        let mut blocked = [false; 2];
        let in_flight = std::mem::take(&mut self.in_flight);
        for item in in_flight {
            let index = item.to.index();
            if item.due_step > self.step || blocked[index] {
                self.in_flight.push(item);
                continue;
            }
            let desk = match item.to {
                Side::First => &mut *first,
                Side::Second => &mut *second,
            };
            let is_datagram = matches!(item.event, TransportEvent::Datagram(_));
            if desk.deliver(item.event.clone()).is_err() && !is_datagram {
                blocked[index] = true;
                self.in_flight.push(item);
            }
        }
    }
}
