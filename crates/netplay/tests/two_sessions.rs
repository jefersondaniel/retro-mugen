//! Two sessions through a scripted transport, held to a run that never predicts.

mod support;

use mugen_input::{ButtonSet, PlayerButton};
use netplay::rollback::MAXIMUM_PREDICTION_WINDOW;
use netplay::{
    DatagramReceipt, NewTick, ScriptedTransport, SeatSet, SessionEvent, SessionSettings, StepRange, TransportScript,
    INPUT_SEATS,
};

use support::peers::{
    assert_matches_baseline, changing_buttons, connect, one_press_at_tick_100, step, ButtonScript, Peer,
    MILLISECONDS_PER_STEP,
};

/// Seat 1 here; seats 0 and 2 there; seat 3 nobody's.
fn seats_apart() -> (SeatSet, SeatSet) {
    (SeatSet::one(1), SeatSet::one(0).with(2))
}

fn two_peers(settings: SessionSettings, buttons: ButtonScript) -> (Peer, Peer) {
    let (first_seats, second_seats) = seats_apart();
    (
        Peer::new(settings, first_seats, second_seats, buttons),
        Peer::new(settings, second_seats, first_seats, buttons),
    )
}

fn connected_transport(seed: i32, script: TransportScript, first: &mut Peer, second: &mut Peer) -> ScriptedTransport {
    let mut transport = ScriptedTransport::new(seed, script);
    connect(&mut transport, &mut first.desk, &mut second.desk);
    transport
}

/// A network that loses a fifth, repeats a tenth, and delays by up to six ticks in any order.
const BAD_NETWORK: TransportScript = TransportScript {
    loss_percent: 20,
    duplicate_percent: 10,
    datagram_delay: StepRange {
        shortest: 1,
        longest: 6,
    },
    reorder: true,
    message_delay: 3,
};

#[test]
fn a_perfect_transport_matches_the_run_that_never_predicts() {
    let (mut first, mut second) = two_peers(SessionSettings::default(), changing_buttons);
    let mut transport = connected_transport(1, TransportScript::PERFECT, &mut first, &mut second);
    for _ in 0..600 {
        step(&mut transport, &mut first, &mut second, false);
    }
    for peer in [&first, &second] {
        assert_matches_baseline(peer, [&first, &second]);
        assert_eq!(peer.replayed_ticks(), 0, "nothing arrives late");
        assert_eq!(peer.count(NewTick::Ran), 600);
        assert!(peer.confirmed_until() > 590);
        assert_eq!(peer.simulation.buttons_seen[3], ButtonSet::EMPTY, "nobody holds seat 3");
        assert!(peer.events().is_empty());
    }
}

#[test]
fn the_first_ticks_of_the_delay_have_no_buttons() {
    let (mut first, mut second) = two_peers(SessionSettings::default(), changing_buttons);
    let mut transport = connected_transport(1, TransportScript::PERFECT, &mut first, &mut second);
    for _ in 0..10 {
        step(&mut transport, &mut first, &mut second, false);
    }
    let delay = SessionSettings::default().input_delay;
    let early: Vec<_> = first.session.confirmed_inputs(0..delay).collect();
    assert_eq!(early.len(), delay as usize);
    assert!(early
        .iter()
        .all(|input| input.buttons == [ButtonSet::EMPTY; INPUT_SEATS]));
    let played = first.session.confirmed_inputs(delay..delay + 1).next().unwrap();
    assert_eq!(
        played.buttons[1],
        changing_buttons(1, 0),
        "tick 0's buttons play on tick {delay}"
    );
}

#[test]
fn a_bad_network_still_matches_it_and_rolls_back() {
    for seed in [3, 17, 2024] {
        let (mut first, mut second) = two_peers(SessionSettings::default(), changing_buttons);
        let mut transport = connected_transport(seed, BAD_NETWORK, &mut first, &mut second);
        for _ in 0..900 {
            step(&mut transport, &mut first, &mut second, false);
        }
        for peer in [&first, &second] {
            assert_matches_baseline(peer, [&first, &second]);
            assert!(peer.replayed_ticks() > 0, "predictions were corrected");
            assert!(peer.simulation.replayed_runs > 0);
            assert!(peer.confirmed_until() > 700, "the match moves on");
            assert!(peer.events().is_empty(), "{:?}", peer.events());
        }
    }
}

#[test]
fn a_press_of_one_tick_is_never_lost() {
    let lossy = TransportScript {
        loss_percent: 50,
        ..BAD_NETWORK
    };
    for seed in 1..=8 {
        let (mut first, mut second) = two_peers(SessionSettings::default(), one_press_at_tick_100);
        let mut transport = connected_transport(seed, lossy, &mut first, &mut second);
        for _ in 0..300 {
            step(&mut transport, &mut first, &mut second, false);
        }
        // Seat 0 is the second peer's; the first must have its press.
        let delay = SessionSettings::default().input_delay;
        let pressed: Vec<_> = first
            .session
            .confirmed_inputs(0..first.confirmed_until())
            .filter(|input| input.buttons[0].contains(PlayerButton::A))
            .map(|input| input.tick)
            .collect();
        assert_eq!(pressed, [100 + delay], "seed {seed}");
        assert!(first.simulation.buttons_seen[0].contains(PlayerButton::A));
        assert_matches_baseline(&first, [&first, &second]);
    }
}

#[test]
fn a_silent_peer_stalls_the_session_which_recovers_and_levels() {
    let settings = SessionSettings::default();
    let (mut first, mut second) = two_peers(settings, changing_buttons);
    let mut transport = connected_transport(5, TransportScript::PERFECT, &mut first, &mut second);
    for _ in 0..120 {
        step(&mut transport, &mut first, &mut second, false);
    }
    // The second peer stops for six seconds.
    let frozen_steps = 6_000 / MILLISECONDS_PER_STEP;
    for _ in 0..frozen_steps {
        step(&mut transport, &mut first, &mut second, true);
    }
    let heard = first.last_heard_milliseconds;
    assert!(first.count(NewTick::Stalled) > 300, "it stalls rather than run on");
    assert!(first.session.current_tick() <= first.confirmed_until() + settings.prediction_window);
    let events = first.events();
    assert_eq!(events.len(), 2, "{events:?}");
    let (quiet_at, quiet) = events[0];
    let (lost_at, lost) = events[1];
    assert_eq!((quiet, lost), (SessionEvent::PeerQuiet, SessionEvent::PeerLost));
    assert!(quiet_at > heard + settings.notice_milliseconds);
    assert!(quiet_at <= heard + settings.notice_milliseconds + MILLISECONDS_PER_STEP);
    assert!(lost_at > heard + settings.timeout_milliseconds);
    assert!(lost_at <= heard + settings.timeout_milliseconds + MILLISECONDS_PER_STEP);

    // The second comes back; the first, ahead, waits for it.
    let stalled_before = first.count(NewTick::Stalled);
    for _ in 0..900 {
        step(&mut transport, &mut first, &mut second, false);
    }
    assert!(first.count(NewTick::Skipped) > 0, "the peer ahead skips");
    assert_eq!(second.count(NewTick::Skipped), 0, "the peer behind never does");
    assert_eq!(second.count(NewTick::Stalled), 0);
    let gap = i64::from(first.session.current_tick()) - i64::from(second.session.current_tick());
    assert!(gap.abs() <= 1, "level again, {gap} apart");
    let late_reports = &first.reports[first.reports.len() - 300..];
    assert!(late_reports.iter().all(|(_, report)| report.new_tick == NewTick::Ran));
    assert!(first.count(NewTick::Stalled) - stalled_before < 60);
    assert!(second.events().is_empty());
    for peer in [&first, &second] {
        assert_matches_baseline(peer, [&first, &second]);
    }
}

/// The out-of-sync events a peer reported.
fn out_of_sync(peer: &Peer) -> Vec<SessionEvent> {
    peer.events()
        .into_iter()
        .map(|(_, event)| event)
        .filter(|event| matches!(event, SessionEvent::OutOfSync { .. }))
        .collect()
}

/// Both peers report one out-of-sync, the same checkpoint seen from each side, at or after the
/// tick the simulations part.
fn assert_out_of_sync_on_both(first: &Peer, second: &Peer, parted_at: u32, interval: u32) {
    let (first_events, second_events) = (out_of_sync(first), out_of_sync(second));
    assert_eq!(first_events.len(), 1, "reported once");
    assert_eq!(second_events.len(), 1, "reported once");
    let SessionEvent::OutOfSync { tick, ours, theirs } = first_events[0] else {
        unreachable!()
    };
    assert!(tick >= parted_at, "checkpoint {tick} is after the simulations part");
    assert!((tick + 1).is_multiple_of(interval), "checkpoint {tick} is one");
    assert_eq!(
        second_events[0],
        SessionEvent::OutOfSync {
            tick,
            ours: theirs,
            theirs: ours
        }
    );
}

#[test]
fn a_simulation_that_differs_is_out_of_sync_on_both_sides() {
    const INTERVAL: u32 = 10;
    const PARTED_AT: u32 = 95;
    let settings = SessionSettings {
        digest_interval: INTERVAL,
        ..SessionSettings::default()
    };
    let (mut first, mut second) = two_peers(settings, changing_buttons);
    second.simulation.differs_from_tick = Some(PARTED_AT);
    let mut transport = connected_transport(9, BAD_NETWORK, &mut first, &mut second);
    for _ in 0..400 {
        step(&mut transport, &mut first, &mut second, false);
    }
    assert_out_of_sync_on_both(&first, &second, PARTED_AT, INTERVAL);
}

#[test]
fn a_difference_is_found_over_a_long_trip_with_a_digest_every_tick() {
    // Each datagram takes a third of a second, longer than any ring of digests would cover at
    // one a tick; the peers predict far ahead and play their buttons at once.
    const TRIP_STEPS: u32 = 20;
    const PARTED_AT: u32 = 40;
    let settings = SessionSettings {
        input_delay: 0,
        prediction_window: MAXIMUM_PREDICTION_WINDOW,
        digest_interval: 1,
        ..SessionSettings::default()
    };
    let long_trip = TransportScript {
        datagram_delay: StepRange {
            shortest: TRIP_STEPS,
            longest: TRIP_STEPS,
        },
        ..TransportScript::PERFECT
    };
    let (mut first, mut second) = two_peers(settings, changing_buttons);
    second.simulation.differs_from_tick = Some(PARTED_AT);
    let mut transport = connected_transport(10, long_trip, &mut first, &mut second);
    for _ in 0..600 {
        step(&mut transport, &mut first, &mut second, false);
    }
    assert_out_of_sync_on_both(&first, &second, PARTED_AT, 1);
}

#[test]
fn checkpoints_keep_being_compared_over_a_long_trip() {
    let settings = SessionSettings {
        input_delay: 0,
        prediction_window: MAXIMUM_PREDICTION_WINDOW,
        digest_interval: 1,
        ..SessionSettings::default()
    };
    let long_trip = TransportScript {
        datagram_delay: StepRange {
            shortest: 20,
            longest: 20,
        },
        ..TransportScript::PERFECT
    };
    let (mut first, mut second) = two_peers(settings, changing_buttons);
    let mut transport = connected_transport(11, long_trip, &mut first, &mut second);
    for _ in 0..600 {
        step(&mut transport, &mut first, &mut second, false);
    }
    for peer in [&first, &second] {
        assert!(peer.digests.len() > 5, "{} checkpoints", peer.digests.len());
        assert_matches_baseline(peer, [&first, &second]);
    }
}

#[test]
fn datagrams_of_another_match_are_dropped() {
    let rematch = |match_identifier| SessionSettings {
        match_identifier,
        ..SessionSettings::default()
    };
    let (first_seats, second_seats) = seats_apart();
    let mut old = Peer::new(rematch(1), first_seats, second_seats, changing_buttons);
    let mut same = Peer::new(rematch(2), first_seats, second_seats, changing_buttons);
    let mut new = Peer::new(rematch(2), second_seats, first_seats, changing_buttons);
    for step in 0..5 {
        old.advance(step * MILLISECONDS_PER_STEP);
        same.advance(step * MILLISECONDS_PER_STEP);
    }
    assert_eq!(
        new.session.receive(old.outgoing.as_slice(), 0),
        DatagramReceipt::Dropped
    );
    assert_eq!(
        new.session.confirmed_tick(),
        Some(SessionSettings::default().input_delay - 1)
    );
    assert_eq!(
        new.session.receive(same.outgoing.as_slice(), 0),
        DatagramReceipt::Accepted
    );
}

/// Seat 1 holds A on every tick.
fn always_a(_seat: usize, _tick: u32) -> ButtonSet {
    ButtonSet::EMPTY.with(PlayerButton::A)
}

#[test]
fn a_tick_is_settled_only_once_its_correction_has_run() {
    let settings = SessionSettings::default();
    let delay = settings.input_delay;
    let mut pressing = Peer::new(settings, SeatSet::one(1), SeatSet::one(0), always_a);
    let mut predicting = Peer::new(settings, SeatSet::one(0), SeatSet::one(1), changing_buttons);
    for step in 0..10 {
        pressing.advance(step * MILLISECONDS_PER_STEP);
    }
    // The second runs on, predicting no buttons for seat 1, then hears it held A from tick
    // `delay` on.
    for step in 0..6 {
        predicting.advance(step * MILLISECONDS_PER_STEP);
    }
    let settled_before = predicting.session.settled_tick();
    predicting.session.receive(pressing.outgoing.as_slice(), 0);
    assert!(
        predicting.session.confirmed_tick() >= Some(delay),
        "the press is confirmed"
    );
    assert!(predicting.session.settled_tick() < Some(delay), "but not settled");
    assert_eq!(predicting.session.settled_tick(), settled_before.max(Some(delay - 1)));
    let report = predicting.advance(6 * MILLISECONDS_PER_STEP);
    assert!(report.replayed_ticks > 0);
    assert!(
        predicting.session.settled_tick() >= Some(delay),
        "settled once replayed"
    );
}
