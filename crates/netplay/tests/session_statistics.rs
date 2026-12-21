//! What a session measures: the round trip over a transport of a known delay, counters that add up
//! to what `advance` reported, and stalls counted under their cause.

mod support;

use netplay::{NewTick, ScriptedTransport, SeatSet, SessionSettings, StepRange, TransportScript};

use support::peers::{changing_buttons, connect, step, Peer, MILLISECONDS_PER_STEP};

/// Steps a datagram takes each way.
const TRIP_STEPS: u32 = 4;

fn peers_over(script: TransportScript, seed: i32) -> (Peer, Peer, ScriptedTransport) {
    let settings = SessionSettings::default();
    let mut first = Peer::new(settings, SeatSet::one(0), SeatSet::one(1), changing_buttons);
    let mut second = Peer::new(settings, SeatSet::one(1), SeatSet::one(0), changing_buttons);
    let mut transport = ScriptedTransport::new(seed, script);
    connect(&mut transport, &mut first.desk, &mut second.desk);
    (first, second, transport)
}

fn steady_trip() -> TransportScript {
    TransportScript {
        datagram_delay: StepRange {
            shortest: TRIP_STEPS,
            longest: TRIP_STEPS,
        },
        ..TransportScript::PERFECT
    }
}

#[test]
fn the_round_trip_is_the_transport_s() {
    let (mut first, mut second, mut transport) = peers_over(steady_trip(), 1);
    for _ in 0..300 {
        step(&mut transport, &mut first, &mut second, false);
    }
    // A datagram written on a step leaves the desk on the next and arrives the trip after; the
    // answer is written on the step it arrives, as the peer reads before it runs.
    let expected = u64::from(2 * (TRIP_STEPS + 1)) * MILLISECONDS_PER_STEP;
    for peer in [&first, &second] {
        let round_trip = peer.session.statistics().round_trip;
        assert!(round_trip.samples > 200);
        let measured = u64::from(round_trip.smoothed_milliseconds());
        assert!(
            measured.abs_diff(expected) <= MILLISECONDS_PER_STEP,
            "{measured} ms, {expected} expected"
        );
        let peaks = peer.session.statistics().peaks;
        assert!(peaks.least_round_trip_milliseconds <= round_trip.smoothed_milliseconds());
        assert!(peaks.most_round_trip_milliseconds >= round_trip.smoothed_milliseconds());
    }
}

#[test]
fn the_counters_add_up_to_what_advance_reported() {
    let lossy = TransportScript {
        loss_percent: 20,
        duplicate_percent: 10,
        datagram_delay: StepRange {
            shortest: 1,
            longest: 6,
        },
        reorder: true,
        message_delay: 3,
    };
    let (mut first, mut second, mut transport) = peers_over(lossy, 7);
    for _ in 0..600 {
        step(&mut transport, &mut first, &mut second, false);
    }
    for peer in [&first, &second] {
        let statistics = peer.session.statistics();
        let corrections = peer
            .reports
            .iter()
            .filter(|(_, report)| report.replayed_ticks > 0)
            .count();
        assert_eq!(statistics.prediction.new_ticks as usize, peer.count(NewTick::Ran));
        assert_eq!(statistics.stutters.stalls() as usize, peer.count(NewTick::Stalled));
        assert_eq!(statistics.stutters.skips as usize, peer.count(NewTick::Skipped));
        assert_eq!(statistics.corrections.ticks, peer.replayed_ticks());
        assert_eq!(statistics.corrections.corrections as usize, corrections);
        assert_eq!(
            statistics.corrections.by_depth.iter().sum::<u32>() as usize,
            corrections
        );
        assert!(statistics.corrections.corrections > 0);
        assert!(statistics.datagrams.late > 0, "the transport reorders");
        assert!(statistics.peaks.deepest_correction <= SessionSettings::default().prediction_window);
        assert!(statistics.average_predicted_ticks() > 0.0);

        // An interval is the growth of the counters.
        let interval = statistics.since(&peer.statistics_after[299]);
        assert_eq!(
            interval.prediction.new_ticks as usize,
            peer.reports[300..]
                .iter()
                .filter(|(_, report)| report.new_tick == NewTick::Ran)
                .count()
        );
    }
}

#[test]
fn a_silent_peer_is_waited_for() {
    let (mut first, mut second, mut transport) = peers_over(TransportScript::PERFECT, 3);
    for _ in 0..60 {
        step(&mut transport, &mut first, &mut second, false);
    }
    for _ in 0..120 {
        step(&mut transport, &mut first, &mut second, true);
    }
    let stutters = first.session.statistics().stutters;
    assert!(stutters.waiting_for_peer > 100);
    assert_eq!(stutters.waiting_for_peer as usize, first.count(NewTick::Stalled));
    assert_eq!(stutters.no_room_for_local + stutters.tick_limit, 0);
    let gap = first.session.statistics().peaks.longest_gap_milliseconds;
    assert!(
        gap < 2 * MILLISECONDS_PER_STEP,
        "no datagram came, so no long gap was seen yet: {gap}"
    );
    for _ in 0..10 {
        step(&mut transport, &mut first, &mut second, false);
    }
    let statistics = first.session.statistics();
    assert!(statistics.peaks.longest_gap_milliseconds >= 120 * MILLISECONDS_PER_STEP);
    assert!(statistics.datagrams.long_gaps >= 1);
    first.session.restart_recent_peaks();
    assert_eq!(first.session.statistics().recent_peaks.longest_gap_milliseconds, 0);
}
