//! [`ToySimulation`]: a state that every button of every seat on every tick changes, and the run
//! that never predicts, which the sessions are held to.

use mugen_input::ButtonSet;
use netplay::{Simulation, INPUT_SEATS};

/// FNV-1a's 64-bit prime: multiplying by it spreads every bit of the buttons over the hash.
const MIXING_PRIME: u64 = 0x0000_0100_0000_01b3;
/// FNV-1a's 64-bit offset basis, the hash before anything.
const FIRST_HASH: u64 = 0xcbf2_9ce4_8422_2325;
/// Bits a seat's buttons are moved by, so the same buttons on two seats mix differently.
const BITS_PER_SEAT: u32 = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ToyState {
    pub tick: u32,
    pub hash: u64,
}

impl ToyState {
    pub const START: ToyState = ToyState {
        tick: 0,
        hash: FIRST_HASH,
    };

    pub fn digest(&self) -> u64 {
        self.hash ^ u64::from(self.tick).rotate_left(BITS_PER_SEAT)
    }
}

pub struct ToySimulation {
    pub state: ToyState,
    /// The state after each tick, as last run: replays write over it.
    pub after_tick: Vec<ToyState>,
    /// Every button any seat was ever run with.
    pub buttons_seen: [ButtonSet; INPUT_SEATS],
    pub replayed_runs: u64,
    /// From this tick on, this simulation is not the other's: it changes its hash once more.
    pub differs_from_tick: Option<u32>,
}

impl ToySimulation {
    /// A simulation that keeps the state after each of the first `logged_ticks`, made now so that
    /// running allocates nothing.
    pub fn new(logged_ticks: usize) -> Self {
        Self {
            state: ToyState::START,
            after_tick: vec![ToyState::START; logged_ticks],
            buttons_seen: [ButtonSet::EMPTY; INPUT_SEATS],
            replayed_runs: 0,
            differs_from_tick: None,
        }
    }
}

impl Simulation for ToySimulation {
    type Saved = ToyState;

    fn new_saved(&self) -> ToyState {
        ToyState::START
    }

    fn save(&self, into: &mut ToyState) {
        *into = self.state;
    }

    fn restore(&mut self, from: &ToyState) {
        self.state = *from;
    }

    fn advance(&mut self, buttons: &[ButtonSet; INPUT_SEATS], replayed: bool) {
        for (seat, held) in buttons.iter().enumerate() {
            let value = u64::from(held.bits()) << (seat as u32 * BITS_PER_SEAT);
            self.state.hash = (self.state.hash ^ value).wrapping_mul(MIXING_PRIME);
            self.buttons_seen[seat] = self.buttons_seen[seat].union(*held);
        }
        if self.differs_from_tick.is_some_and(|tick| self.state.tick >= tick) {
            self.state.hash = self.state.hash.wrapping_mul(MIXING_PRIME);
        }
        if let Some(after) = self.after_tick.get_mut(self.state.tick as usize) {
            *after = ToyState {
                tick: self.state.tick + 1,
                hash: self.state.hash,
            };
        }
        self.state.tick += 1;
        if replayed {
            self.replayed_runs += 1;
        }
    }

    fn digest(&self) -> u64 {
        self.state.digest()
    }
}

/// The states after each of `ticks` ticks run once each with `buttons(tick)`, never predicted.
pub fn baseline(ticks: u32, buttons: impl Fn(u32) -> [ButtonSet; INPUT_SEATS]) -> Vec<ToyState> {
    let mut simulation = ToySimulation::new(ticks as usize);
    for tick in 0..ticks {
        simulation.advance(&buttons(tick), false);
    }
    simulation.after_tick
}
