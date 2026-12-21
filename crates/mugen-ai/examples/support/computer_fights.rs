//! The scripted fight of `mugen-fight`'s examples played by the computer: what compares platforms
//! with computer players in the fight, and what a benchmark times of them.

use mugen_ai::{CharacterBriefs, ComputerSeats, Policy};
use mugen_fight::{FightData, FightState};
use mugen_input::ButtonSet;

use crate::scripted_fight::{fold_state, new_fight, simul_data, FightScript, TICKS};

/// The levels the computer plays the two sides at in its fight.
pub const COMPUTER_LEVELS: [i32; 2] = [4, 8];
const NOTHING_HELD: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];

/// The fight with the computer playing both sides, at [`COMPUTER_LEVELS`].
pub fn computer_data(data: FightData) -> FightData {
    data.with_ai_levels(COMPUTER_LEVELS)
}

/// The computer players of `state`, as a game seats them.
pub fn seats_of(state: &FightState, data: &FightData) -> ComputerSeats {
    ComputerSeats::for_state(state, data, Policy::Adaptive)
}

/// Folds what a tick decided into `checksum`, bit for bit, as [`fold_state`] does, and then all a
/// computer player knows and is doing, with what its seat keeps to tell it what a tick took: two
/// fights that fold the same have computers that play the same from here.
pub fn fold_state_and_seats(checksum: u32, state: &FightState, computers: &ComputerSeats) -> u32 {
    let mut checksum = fold_state(checksum, state);
    computers.fold(|value| checksum = checksum.rotate_left(CHECKSUM_ROTATION) ^ value);
    checksum
}

/// What [`fold_state`] turns its checksum by for each value it folds.
const CHECKSUM_ROTATION: u32 = 7;

/// The checksum of a whole fight of `data`, the script pressing for its people and the
/// computer playing everyone else.
fn checksum_with_computers(data: FightData, mut held: impl FnMut() -> [ButtonSet; 2]) -> u32 {
    let mut state = new_fight(data);
    let mut computers = seats_of(&state, &data);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut checksum = 0;
    for _ in 0..TICKS {
        state.tick_with(&data, held(), &mut computers.lent(&briefs));
        checksum = fold_state_and_seats(checksum, &state, &computers);
    }
    checksum
}

/// The same length of fight with the computer playing both sides and no one pressing anything.
pub fn computer_fight_checksum(data: FightData) -> u32 {
    checksum_with_computers(computer_data(data), || NOTHING_HELD)
}

/// The checksum of the scripted fight played two against two, the partners by the computer.
pub fn simul_fight_checksum(data: FightData) -> u32 {
    let mut script = FightScript::new();
    checksum_with_computers(simul_data(data), || script.next())
}

/// A fight with its computer players: everything a rollback of a fight the computer plays in
/// saves and restores.
#[derive(PartialEq, Debug)]
pub struct SeatedFight {
    pub fight: FightState,
    pub computers: ComputerSeats,
}

impl SeatedFight {
    /// The scripted fight of `data`, seated as a game seats it.
    pub fn new(data: FightData) -> Self {
        let fight = new_fight(data);
        let computers = seats_of(&fight, &data);
        Self { fight, computers }
    }

    /// One tick, with what the people hold and what the computer holds for everyone else, lent
    /// `briefs`, those of the characters of `data`.
    pub fn tick(&mut self, data: &FightData, briefs: &CharacterBriefs, held: [ButtonSet; 2]) {
        self.fight.tick_with(data, held, &mut self.computers.lent(briefs));
    }
}

impl Clone for SeatedFight {
    fn clone(&self) -> Self {
        Self {
            fight: self.fight.clone(),
            computers: self.computers.clone(),
        }
    }

    /// Over an older copy of the same fight, which has the room: nothing is allocated.
    fn clone_from(&mut self, source: &Self) {
        self.fight.clone_from(&source.fight);
        self.computers.clone_from(&source.computers);
    }
}
