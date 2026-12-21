//! Two peers, each a session around a [`ToySimulation`] with a desk, joined by a
//! [`ScriptedTransport`], and what holds them to the run that never predicts.

use mugen_input::{ButtonSet, PlayerButton};
use netplay::{
    AdvanceReport, DatagramBytes, DatagramReceipt, NewTick, RollbackSession, ScriptedTransport, SeatSet, SessionEvent,
    SessionSeats, SessionSettings, SessionStatistics, TickDigest, TransportDesk, TransportEvent, TransportRequest,
    INPUT_SEATS, WIRE_VERSION,
};
use netplay_protocol::{GameDataDigest, LobbyReply, MatchKey};

use super::toy_simulation::{baseline, ToySimulation, ToyState};

/// A step of the scripted transport is a tick at 60 a second, near enough.
pub const MILLISECONDS_PER_STEP: u64 = 16;

/// The buttons a seat holds on a tick it runs, before the input delay.
pub type ButtonScript = fn(usize, u32) -> ButtonSet;

/// Buttons that change every few ticks, differently for each seat, so predictions are often
/// wrong.
pub fn changing_buttons(seat: usize, tick: u32) -> ButtonSet {
    /// Ticks the same buttons are held.
    const HELD_TICKS: u32 = 3;
    /// 2⁶⁴ over the golden ratio: multiplying by it scatters consecutive numbers.
    const SCATTERING: u64 = 0x9e37_79b9_7f4a_7c15;
    /// The product's high bits are the scattered ones; this keeps more than the buttons use.
    const KEPT_HIGH_BITS: u32 = 24;
    let phase = u64::from(tick / HELD_TICKS) * INPUT_SEATS as u64 + seat as u64 + 1;
    let mixed = phase.wrapping_mul(SCATTERING) >> (u64::BITS - KEPT_HIGH_BITS);
    ButtonSet::from_bits(mixed as u16)
}

pub fn the_test_key() -> MatchKey {
    MatchKey {
        protocol_version: u16::from(WIRE_VERSION),
        engine_version: "0.1.0".into(),
        game_data_digest: GameDataDigest::from_bytes([7; 32]),
    }
}

pub struct Peer {
    pub session: RollbackSession<ToySimulation>,
    pub simulation: ToySimulation,
    pub desk: TransportDesk,
    pub outgoing: DatagramBytes,
    pub buttons: ButtonScript,
    /// The buttons given on each tick this peer ran for the first time, by tick.
    pub given: Vec<[ButtonSet; INPUT_SEATS]>,
    pub reports: Vec<(u64, AdvanceReport)>,
    /// When a datagram was last accepted.
    pub last_heard_milliseconds: u64,
    pub digests: Vec<TickDigest>,
    /// The session's statistics after each advance, in the order of `reports`.
    pub statistics_after: Vec<SessionStatistics>,
}

impl Peer {
    pub fn new(settings: SessionSettings, local: SeatSet, remote: SeatSet, buttons: ButtonScript) -> Self {
        /// More ticks than the tests of a scripted transport run.
        const LOGGED_TICKS: usize = 4_000;
        Self::with_logged_ticks(settings, local, remote, buttons, LOGGED_TICKS)
    }

    /// A peer whose simulation keeps the state after each of its first `logged_ticks` ticks, for
    /// a run of that many at the most.
    pub fn with_logged_ticks(
        settings: SessionSettings,
        local: SeatSet,
        remote: SeatSet,
        buttons: ButtonScript,
        logged_ticks: usize,
    ) -> Self {
        let simulation = ToySimulation::new(logged_ticks);
        let session = RollbackSession::new(settings, SessionSeats { local, remote }, &simulation).unwrap();
        Self {
            session,
            simulation,
            desk: TransportDesk::new(),
            outgoing: DatagramBytes::new(),
            buttons,
            given: Vec::new(),
            reports: Vec::new(),
            last_heard_milliseconds: 0,
            digests: Vec::new(),
            statistics_after: Vec::new(),
        }
    }

    /// Hands every datagram on the desk to the session.
    pub fn receive(&mut self, now_milliseconds: u64) {
        while let Some(event) = self.desk.next_event() {
            if let TransportEvent::Datagram(datagram) = event {
                if self.session.receive(datagram.as_slice(), now_milliseconds) == DatagramReceipt::Accepted {
                    self.last_heard_milliseconds = now_milliseconds;
                }
            }
        }
    }

    /// Runs the tick that is due with the script's buttons for every seat, held or not.
    pub fn advance(&mut self, now_milliseconds: u64) -> AdvanceReport {
        let tick = self.session.current_tick();
        let buttons = std::array::from_fn(|seat| (self.buttons)(seat, tick));
        let report = self
            .session
            .advance(now_milliseconds, &buttons, &mut self.simulation, &mut self.outgoing);
        self.desk.send_datagram(&self.outgoing);
        if report.new_tick == NewTick::Ran {
            self.given.push(buttons);
        }
        self.reports.push((now_milliseconds, report));
        self.statistics_after.push(*self.session.statistics());
        if let Some(digest) = self.session.latest_confirmed_digest() {
            if self.digests.last() != Some(&digest) {
                self.digests.push(digest);
            }
        }
        let confirmed_until = self.session.confirmed_tick().map_or(0, |tick| tick + 1);
        assert!(
            self.session.current_tick() <= confirmed_until + self.session.settings().prediction_window,
            "tick {} runs past the window from {confirmed_until}",
            self.session.current_tick()
        );
        report
    }

    pub fn replayed_ticks(&self) -> u32 {
        self.reports.iter().map(|(_, report)| report.replayed_ticks).sum()
    }

    pub fn count(&self, new_tick: NewTick) -> usize {
        self.reports
            .iter()
            .filter(|(_, report)| report.new_tick == new_tick)
            .count()
    }

    /// When each event was reported.
    pub fn events(&self) -> Vec<(u64, SessionEvent)> {
        self.reports
            .iter()
            .flat_map(|(now, report)| report.events.iter().map(move |event| (*now, event)))
            .collect()
    }

    /// Ticks below this are confirmed.
    pub fn confirmed_until(&self) -> u32 {
        self.session.confirmed_tick().map_or(0, |tick| tick + 1)
    }
}

/// Seats `first` in a room it makes, and `second` in it by its code, through the scripted lobby.
pub fn connect(transport: &mut ScriptedTransport, first: &mut TransportDesk, second: &mut TransportDesk) {
    first
        .request(TransportRequest::CreateRoom { key: the_test_key() })
        .unwrap();
    transport.step(first, second);
    let Some(TransportEvent::Lobby(LobbyReply::Seated(seat))) = first.next_event() else {
        panic!("the room's maker is seated");
    };
    second
        .request(TransportRequest::JoinRoom {
            code: seat.code,
            key: the_test_key(),
        })
        .unwrap();
    transport.step(first, second);
    assert!(matches!(
        second.next_event(),
        Some(TransportEvent::Lobby(LobbyReply::Seated(_)))
    ));
    assert_eq!(first.next_event(), Some(TransportEvent::PeerConnected));
    assert_eq!(second.next_event(), Some(TransportEvent::PeerConnected));
}

/// One step: the transport carries, then each peer takes what came and runs its tick. A peer that
/// is `frozen` does neither, as if its process stopped.
pub fn step(transport: &mut ScriptedTransport, first: &mut Peer, second: &mut Peer, second_frozen: bool) {
    transport.step(&mut first.desk, &mut second.desk);
    let now = transport.steps() * MILLISECONDS_PER_STEP;
    first.receive(now);
    first.advance(now);
    if !second_frozen {
        second.receive(now);
        second.advance(now);
    }
}

/// The buttons the run that never predicts gives each tick: those its holder gave,
/// `input_delay` ticks late, on the seats someone holds.
pub fn expected_buttons(peers: [&Peer; 2], tick: u32) -> [ButtonSet; INPUT_SEATS] {
    let delay = peers[0].session.settings().input_delay;
    std::array::from_fn(|seat| {
        let holder = peers.iter().find(|peer| peer.session.seats().local.contains(seat));
        match holder {
            Some(peer) if tick >= delay => peer.given[(tick - delay) as usize][seat],
            _ => ButtonSet::EMPTY,
        }
    })
}

/// Holds `peer` to the run that never predicts on every tick it has settled, which a datagram
/// taken after its last advance may leave short of the confirmed ones: the state after the tick,
/// the confirmed buttons, and every digest it took.
pub fn assert_matches_baseline(peer: &Peer, peers: [&Peer; 2]) {
    let confirmed_until = peer.confirmed_until();
    let checked = peer.session.settled_tick().map_or(0, |tick| tick + 1);
    let expected: Vec<ToyState> = baseline(checked, |tick| expected_buttons(peers, tick));
    for tick in 0..checked {
        assert_eq!(
            peer.simulation.after_tick[tick as usize], expected[tick as usize],
            "after tick {tick}"
        );
    }
    let mut confirmed = 0;
    for input in peer.session.confirmed_inputs(0..confirmed_until) {
        assert_eq!(
            input.buttons,
            expected_buttons(peers, input.tick),
            "buttons of tick {}",
            input.tick
        );
        confirmed += 1;
    }
    assert_eq!(confirmed, confirmed_until - peer.session.oldest_confirmed_input());
    assert!(!peer.digests.is_empty(), "digests were taken");
    for digest in &peer.digests {
        assert_eq!(
            digest.digest,
            expected[digest.tick as usize].digest(),
            "digest of tick {}",
            digest.tick
        );
    }
}

/// Buttons held for a third of a second or so, differently for each seat: about as often as a
/// player's change, so a correction is the exception.
pub fn buttons_held_a_while(seat: usize, tick: u32) -> ButtonSet {
    /// Ticks the same buttons are held.
    const HELD_TICKS: u32 = 19;
    /// The two seats change on different ticks.
    const SEAT_OFFSET_TICKS: u32 = 7;
    changing_buttons(seat, (tick + seat as u32 * SEAT_OFFSET_TICKS) / HELD_TICKS)
}

/// A press of A on one tick only, for seat 0.
pub fn one_press_at_tick_100(seat: usize, tick: u32) -> ButtonSet {
    /// The tick of the press.
    const PRESS_TICK: u32 = 100;
    if seat == 0 && tick == PRESS_TICK {
        ButtonSet::EMPTY.with(PlayerButton::A)
    } else {
        ButtonSet::EMPTY
    }
}
