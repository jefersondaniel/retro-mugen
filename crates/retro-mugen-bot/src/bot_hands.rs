//! [`BotHands`]: the bot's buttons, chosen by a computer player that watches the fight from
//! outside it, as a person at a pad would.

use mugen_ai::{CharacterBriefs, ComputerSeat, Policy};
use mugen_fight::{FightData, FightState};
use mugen_input::ButtonSet;

/// The computer player of the bot's own root player, and what it holds now.
///
/// It is kept outside the fight's saved state and is never rolled back: it looks at
/// the fight only after each new tick, as the fight is then on this machine, predictions of the
/// other player included, which is what a person sees on their screen. What it holds then is
/// what the bot sends for the next tick due, and once sent it is final; a correction that runs
/// ticks again runs them with the buttons already sent. To every fight, this one's included,
/// the bot's player is a person.
pub struct BotHands {
    seat: ComputerSeat,
    held: ButtonSet,
}

impl BotHands {
    /// Hands for the root player in `slot`, playing at `level`, drawing their random numbers from
    /// `seed`. They learn the other player's habits as the fight goes, from nothing.
    pub fn new(slot: usize, level: i32, seed: i32) -> Self {
        Self {
            seat: ComputerSeat::new(slot, level, Policy::Adaptive, seed),
            held: ButtonSet::EMPTY,
        }
    }

    /// What they hold now: what the bot gives the session for the tick due.
    pub fn held(&self) -> ButtonSet {
        self.held
    }

    /// Look at `fight` as it is after a new tick, and choose what to hold next, lent `briefs`,
    /// those of the characters of `data`. The computer player only acts while the round is
    /// fought.
    pub fn look(&mut self, fight: &FightState, data: &FightData, briefs: &CharacterBriefs) {
        self.held = self.seat.hold(fight, data, briefs, fight.is_fought());
    }
}
