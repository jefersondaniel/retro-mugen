//! [`FightSimulation`]: a fight as the rollback session runs it, made for one call to the
//! session and let go after it.

use mugen_ai::ComputerSeats;
use mugen_fight::{FightState, StateHasher, PERSON_COUNT};
use mugen_input::ButtonSet;
use netplay::{Simulation, INPUT_SEATS};

use crate::fight_tick::FightTick;

// Seat `i` of the session is the fight's person input `i`.
const _: () = assert!(PERSON_COUNT <= INPUT_SEATS, "every person of a fight has a seat");

/// How the match ended in the timeline the fight is on: the tick, counted as the session counts
/// them, its state's digest, and the side that won.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MatchEnd {
    pub tick: u32,
    /// The digest of the state after that tick, what [`Simulation::digest`] gives.
    pub digest: u64,
    pub winner: Option<usize>,
}

/// Where the fight is in the session's ticks, and where its match ended in this timeline, if it
/// has. Saved and restored with the fight, so a correction that goes back before the end
/// forgets it, and the ticks run again find it anew, or not.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FightTimeline {
    /// The session's tick the fight runs next.
    pub next_tick: u32,
    pub end: Option<MatchEnd>,
}

impl FightTimeline {
    /// Moves on past the tick that just ran, noting the end of the match if it came on it.
    fn follow(&mut self, fight: &FightState, computers: &ComputerSeats) {
        if self.end.is_none() && fight.score.is_over() {
            self.end = Some(MatchEnd {
                tick: self.next_tick,
                digest: state_digest(fight, computers),
                winner: fight.score.winner,
            });
        }
        self.next_tick += 1;
    }
}

/// A saved fight: its state, its computer players and its timeline. Made once, cloned from the
/// starting state so every buffer has its room; saving over it then allocates nothing.
#[derive(Clone, PartialEq, Debug)]
pub struct FightSaved {
    pub fight: FightState,
    pub computers: ComputerSeats,
    pub timeline: FightTimeline,
}

/// A fight and what it hands its requests to, with its timeline, for one call to the session.
pub struct FightSimulation<'fight, 'timeline> {
    pub fight_tick: FightTick<'fight>,
    pub timeline: &'timeline mut FightTimeline,
}

impl Simulation for FightSimulation<'_, '_> {
    type Saved = FightSaved;

    fn new_saved(&self) -> FightSaved {
        FightSaved {
            fight: self.fight_tick.fight.clone(),
            computers: self.fight_tick.computers.clone(),
            timeline: *self.timeline,
        }
    }

    fn save(&self, into: &mut FightSaved) {
        into.fight.clone_from(self.fight_tick.fight);
        into.computers.clone_from(self.fight_tick.computers);
        into.timeline = *self.timeline;
    }

    fn restore(&mut self, from: &FightSaved) {
        self.fight_tick.fight.clone_from(&from.fight);
        self.fight_tick.computers.clone_from(&from.computers);
        *self.timeline = from.timeline;
    }

    /// Runs the tick through the path offline play takes, so what a tick run again asks for
    /// passes the same memory and is heard once; what it asks for anew is heard. A sound already
    /// heard from a prediction that turned out wrong isn't taken back.
    fn advance(&mut self, buttons: &[ButtonSet; INPUT_SEATS], _replayed: bool) {
        let held = std::array::from_fn(|person| buttons[person]);
        self.fight_tick.run(held);
        self.timeline.follow(self.fight_tick.fight, self.fight_tick.computers);
    }

    fn digest(&self) -> u64 {
        state_digest(self.fight_tick.fight, self.fight_tick.computers)
    }
}

/// The digest of a fight and its computer players together: what the session compares, and what
/// two peers compare of the state before tick 0.
pub fn state_digest(fight: &FightState, computers: &ComputerSeats) -> u64 {
    let mut hasher = StateHasher::new();
    hasher.write_word(fight.digest());
    hasher.write_word(computers.digest());
    hasher.finish()
}
