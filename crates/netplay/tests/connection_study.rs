//! A study, not a check: two sessions over a trip of 70 ms each way, on a clock in microseconds,
//! each advancing 60 times a second from when it began, as two hosts do; seat 1 begins about a
//! trip after seat 0, as it does on receiving `Start`. Variations make the trip jitter, let
//! datagrams go in bursts, or make seat 1's host stop once a second and then run the ticks due
//! one after the other. It prints what the sessions measured. Run it with
//! `cargo test -p netplay --release --test connection_study -- --ignored --nocapture`.

mod support;

use mugen_input::ButtonSet;
use netplay::{DatagramBytes, RollbackSession, SeatSet, SessionSeats, SessionSettings, INPUT_SEATS};

use support::peers::changing_buttons;
use support::toy_simulation::ToySimulation;

const MICROSECONDS_PER_MILLISECOND: u64 = 1_000;
/// A tick at 60 a second.
const TICK_MICROSECONDS: u64 = 16_667;
/// The probe's length.
const TICKS: u64 = 10_710;

/// How a run of the study is set up.
#[derive(Clone, Copy, Debug)]
struct Setup {
    /// Each way.
    trip_milliseconds: u64,
    /// When seat 1 begins, after seat 0.
    second_begins_after_milliseconds: u64,
    /// Each datagram's trip is longer by up to this, drawn anew for each.
    jitter_milliseconds: u64,
    /// When not 0, datagrams are let go together at multiples of this, as a transport that
    /// batches them does.
    burst_milliseconds: u64,
    /// When not 0, seat 1's host stops this long once a second (a slow frame, a collection), and
    /// then runs the ticks due one after the other, as a host's tick clock does.
    hiccup_milliseconds: u64,
    /// Whether a datagram waits for the receiver's next advance, as a game reads its transport once
    /// a frame, or is read as it comes, as the bot reads it every millisecond.
    read_at_advance: bool,
}

struct Side {
    session: RollbackSession<ToySimulation>,
    simulation: ToySimulation,
    outgoing: DatagramBytes,
    begins: u64,
    advances: u64,
    /// The averaged advantage at each advance, to count how often it changes.
    local_advantages: Vec<i8>,
    waiting_since_frame: Vec<(u64, Vec<u8>)>,
    hiccup_milliseconds: u64,
}

impl Side {
    fn next_advance(&self) -> u64 {
        let due = self.begins + self.advances * TICK_MICROSECONDS;
        if self.hiccup_milliseconds == 0 {
            return due;
        }
        // Once a second, from the side's beginning, the host is away for the hiccup.
        let second = 1_000 * MICROSECONDS_PER_MILLISECOND;
        let into_second = (due - self.begins) % second;
        let hiccup = self.hiccup_milliseconds * MICROSECONDS_PER_MILLISECOND;
        if into_second < hiccup {
            due - into_second + hiccup
        } else {
            due
        }
    }

    fn milliseconds(&self, time: u64) -> u64 {
        time.saturating_sub(self.begins) / MICROSECONDS_PER_MILLISECOND
    }
}

struct InFlight {
    arrives: u64,
    to: usize,
    bytes: Vec<u8>,
}

fn study(setup: Setup) {
    let settings = SessionSettings::default();
    let seats = |local, remote| SessionSeats {
        local: SeatSet::one(local),
        remote: SeatSet::one(remote),
    };
    let side = |index: usize, begins: u64, hiccup_milliseconds: u64| {
        let simulation = ToySimulation::new(0);
        Side {
            session: RollbackSession::new(settings, seats(index, 1 - index), &simulation).unwrap(),
            simulation,
            outgoing: DatagramBytes::new(),
            begins,
            advances: 0,
            local_advantages: Vec::new(),
            waiting_since_frame: Vec::new(),
            hiccup_milliseconds,
        }
    };
    let mut sides = [
        side(0, 0, 0),
        side(
            1,
            setup.second_begins_after_milliseconds * MICROSECONDS_PER_MILLISECOND,
            setup.hiccup_milliseconds,
        ),
    ];
    let mut in_flight: Vec<InFlight> = Vec::new();
    let mut gap_samples = Vec::new();
    let mut random = mugen_random::Random::new(17);
    loop {
        let next_advance = (0..2).min_by_key(|index| sides[*index].next_advance()).unwrap();
        let advance_time = sides[next_advance].next_advance();
        if sides[0].advances >= TICKS && sides[1].advances >= TICKS {
            break;
        }
        // Everything that arrives before then is taken first.
        in_flight.sort_by_key(|flight| flight.arrives);
        while in_flight.first().is_some_and(|flight| flight.arrives <= advance_time) {
            let flight = in_flight.remove(0);
            let receiver = &mut sides[flight.to];
            if flight.arrives < receiver.begins {
                continue;
            }
            if setup.read_at_advance {
                receiver.waiting_since_frame.push((flight.arrives, flight.bytes));
            } else {
                let now = receiver.milliseconds(flight.arrives);
                receiver.session.receive(&flight.bytes, now);
            }
        }
        let side = &mut sides[next_advance];
        let now = side.milliseconds(advance_time);
        for (_, bytes) in std::mem::take(&mut side.waiting_since_frame) {
            side.session.receive(&bytes, now);
        }
        let tick = side.session.current_tick();
        let buttons: [ButtonSet; INPUT_SEATS] = std::array::from_fn(|seat| changing_buttons(seat, tick));
        side.session
            .advance(now, &buttons, &mut side.simulation, &mut side.outgoing);
        side.local_advantages
            .push(side.session.statistics().time_sync.local_advantage);
        side.advances += 1;
        let jitter = random.new_int(0, setup.jitter_milliseconds as i32) as u64;
        let mut arrives = advance_time + (setup.trip_milliseconds + jitter) * MICROSECONDS_PER_MILLISECOND;
        if setup.burst_milliseconds != 0 {
            let burst = setup.burst_milliseconds * MICROSECONDS_PER_MILLISECOND;
            arrives = arrives.div_ceil(burst) * burst;
        }
        in_flight.push(InFlight {
            arrives,
            to: 1 - next_advance,
            bytes: side.outgoing.as_slice().to_vec(),
        });
        if next_advance == 0 && sides[1].advances > 0 {
            gap_samples.push(i64::from(sides[0].session.current_tick()) - i64::from(sides[1].session.current_tick()));
        }
    }
    println!("\n{setup:?}");
    for (index, side) in sides.iter().enumerate() {
        let statistics = side.session.statistics();
        let flaps = side
            .local_advantages
            .windows(2)
            .filter(|pair| pair[0] != pair[1])
            .count();
        println!(
            "  seat {index}: rtt {} ms; ahead {} (local {} remote {}); predicted {:.2} avg, {} most; \
             run again {} in {} corrections, deepest {}; stalls {} (window {}), skips {} (last at local {} \
             remote {}); advantage changed {flaps} times",
            statistics.round_trip.smoothed_milliseconds(),
            statistics.time_sync.ticks_ahead,
            statistics.time_sync.local_advantage,
            statistics.time_sync.remote_advantage,
            statistics.average_predicted_ticks(),
            statistics.peaks.most_predicted_ticks,
            statistics.corrections.ticks,
            statistics.corrections.corrections,
            statistics.peaks.deepest_correction,
            statistics.stutters.stalls(),
            statistics.stutters.waiting_for_peer,
            statistics.stutters.skips,
            statistics.time_sync_at_last_skip.local_advantage,
            statistics.time_sync_at_last_skip.remote_advantage,
        );
    }
    let late = &gap_samples[gap_samples.len() / 2..];
    let (least, most) = (late.iter().min().unwrap(), late.iter().max().unwrap());
    println!("  seat 0 minus seat 1, second half: from {least} to {most}");
}

#[test]
#[ignore = "a study that prints numbers"]
fn seventy_milliseconds_each_way() {
    for read_at_advance in [false, true] {
        for second_begins_after_milliseconds in [0, 5, 70, 75] {
            study(Setup {
                trip_milliseconds: 70,
                second_begins_after_milliseconds,
                jitter_milliseconds: 0,
                burst_milliseconds: 0,
                hiccup_milliseconds: 0,
                read_at_advance,
            });
        }
    }
    for (jitter_milliseconds, burst_milliseconds) in [(10, 0), (30, 0), (60, 0), (0, 50), (0, 100), (20, 50)] {
        study(Setup {
            trip_milliseconds: 70,
            second_begins_after_milliseconds: 75,
            jitter_milliseconds,
            burst_milliseconds,
            hiccup_milliseconds: 0,
            read_at_advance: false,
        });
    }
    for hiccup_milliseconds in [34, 50, 84, 100, 150] {
        study(Setup {
            trip_milliseconds: 70,
            second_begins_after_milliseconds: 75,
            jitter_milliseconds: 0,
            burst_milliseconds: 0,
            hiccup_milliseconds,
            read_at_advance: false,
        });
    }
}
