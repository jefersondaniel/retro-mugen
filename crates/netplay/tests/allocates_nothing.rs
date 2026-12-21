//! Once made, a session allocates nothing: not to advance, not to receive, not to roll back.

#[path = "support/counting_allocator.rs"]
mod counting_allocator;
#[path = "support/toy_simulation.rs"]
#[allow(dead_code)]
mod toy_simulation;

use mugen_input::ButtonSet;
use netplay::{DatagramBytes, NewTick, RollbackSession, SeatSet, SessionSeats, SessionSettings, INPUT_SEATS};

use counting_allocator::allocations;
use toy_simulation::ToySimulation;

/// Steps a datagram takes to arrive: past the input delay, so the other side predicts.
const TRIP_STEPS: usize = 4;
/// One datagram in this many is lost.
const LOST_EVERY: usize = 5;
const MILLISECONDS_PER_STEP: u64 = 16;
const WARM_STEPS: usize = 300;
const MEASURED_STEPS: usize = 600;

struct Side {
    session: RollbackSession<ToySimulation>,
    simulation: ToySimulation,
    outgoing: DatagramBytes,
    /// What is on its way to the other side, by the step it arrives on.
    on_the_way: [DatagramBytes; TRIP_STEPS],
}

impl Side {
    fn new(local: SeatSet, remote: SeatSet) -> Self {
        let simulation = ToySimulation::new(WARM_STEPS + MEASURED_STEPS);
        let session =
            RollbackSession::new(SessionSettings::default(), SessionSeats { local, remote }, &simulation).unwrap();
        Self {
            session,
            simulation,
            outgoing: DatagramBytes::new(),
            on_the_way: [DatagramBytes::new(); TRIP_STEPS],
        }
    }
}

fn buttons(step: usize) -> [ButtonSet; INPUT_SEATS] {
    std::array::from_fn(|seat| ButtonSet::from_bits(((step / 3 + seat) % 7) as u16))
}

/// Runs both sides one step; gives the allocations the sessions made and the ticks replayed.
fn step(sides: &mut [Side; 2], step: usize) -> (usize, u32) {
    let now = step as u64 * MILLISECONDS_PER_STEP;
    let slot = step % TRIP_STEPS;
    let mut allocated = 0;
    let mut replayed = 0;
    for index in 0..2 {
        let arriving = sides[1 - index].on_the_way[slot];
        let side = &mut sides[index];
        let before = allocations();
        if !arriving.is_empty() {
            side.session.receive(arriving.as_slice(), now);
        }
        let report = side
            .session
            .advance(now, &buttons(step + index), &mut side.simulation, &mut side.outgoing);
        allocated += allocations() - before;
        replayed += report.replayed_ticks;
        assert_ne!(report.new_tick, NewTick::Stalled);
    }
    for side in sides.iter_mut() {
        side.on_the_way[slot] = if step.is_multiple_of(LOST_EVERY) {
            DatagramBytes::new()
        } else {
            side.outgoing
        };
    }
    (allocated, replayed)
}

#[test]
fn advancing_receiving_and_rolling_back_allocate_nothing() {
    let mut sides = [
        Side::new(SeatSet::one(0), SeatSet::one(1)),
        Side::new(SeatSet::one(1), SeatSet::one(0)),
    ];
    for index in 0..WARM_STEPS {
        step(&mut sides, index);
    }
    let mut allocated = 0;
    let mut replayed = 0;
    for index in WARM_STEPS..WARM_STEPS + MEASURED_STEPS {
        let (step_allocated, step_replayed) = step(&mut sides, index);
        allocated += step_allocated;
        replayed += step_replayed;
    }
    assert!(replayed > 0, "rollbacks ran");
    assert_eq!(allocated, 0);
}
