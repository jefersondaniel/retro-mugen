//! [`FightTick`]: what one tick of a fight runs on and hands its requests to, and the one way a
//! tick runs, offline, online, and run again by a rollback alike.

use mugen_ai::{CharacterBriefs, ComputerSeats};
use mugen_fight::{FightData, FightState, PERSON_COUNT};
use mugen_input::ButtonSet;

use crate::fight_requests::{CarriedOutRequests, FightRequests};

/// A fight, its computer players and its data, with the memory of what its ticks have had
/// carried out and where what they ask for anew goes.
pub struct FightTick<'a> {
    pub fight: &'a mut FightState,
    /// The buttons of the root players no person plays.
    pub computers: &'a mut ComputerSeats,
    pub data: FightData<'a>,
    /// The briefs of the characters of `data`, lent to the computer players with it.
    pub briefs: &'a CharacterBriefs,
    pub carried_out: &'a mut CarriedOutRequests,
    pub requests: &'a mut dyn FightRequests,
}

impl FightTick<'_> {
    /// Runs one tick with the buttons each person holds, then hands over what it asked for that
    /// hasn't been carried out: a tick run again asks for what it asked the first time, and only
    /// what is new in it is heard.
    pub fn run(&mut self, held: [ButtonSet; PERSON_COUNT]) {
        self.fight
            .tick_with(&self.data, held, &mut self.computers.lent(self.briefs));
        self.carried_out.hand_over_new(self.fight, &mut *self.requests);
    }
}
