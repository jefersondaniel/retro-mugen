//! [`RehearsalWork`]: a character's rehearsal, done away from the game's thread a step at a
//! time ([`RehearsalSteps`]).

use std::sync::Arc;

use mugen_ai::{JumpInRehearsal, Rehearsal, WindowMeasurement};
use mugen_characters::jump_in_facts::JumpInFacts;
use mugen_characters::landing_facts::LandingFacts;
use mugen_characters::{CharacterData, MoveCatalog};

use super::background_work::{Rehearsed, WorkSteps, WorkedOut};

/// How much of a rehearsal one step runs, in ticks of its fight counted once for each player
/// and helper in it. A worker heeds nothing while a step runs, so a step is kept to what the
/// slowest phone gets through in well under a second: a player-tick of a rehearsal costs 1 to
/// 12 µs on a desktop, by fourteen characters measured, and that phone is some
/// 24 times slower, which makes this many 0.06 to 0.6 s there. What a rehearsal measures
/// doesn't depend on how it is cut into steps.
const REHEARSAL_STEP_PLAYER_TICKS: u32 = 2048;

/// A character's rehearsal to do: the character whole, with the catalog its files give in it,
/// and the width of the game it was read for. It is the character its fight will share, so
/// where a worker has the game's memory nothing is copied, and where it has a memory of its
/// own the character crosses as bytes, with everything a tick reads.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct RehearsalWork {
    pub character: Arc<CharacterData>,
    pub game_width: u32,
}

/// A rehearsal under way. It holds its character until what it measured is handed over, and
/// no longer.
pub(crate) struct RehearsalSteps {
    character: Arc<CharacterData>,
    game_width: u32,
    rehearsal: Rehearsal,
    /// Once the rehearsal itself is over, the catalog as it will be, which the jump-ins and the
    /// landings are rehearsed on, and what of them is done.
    after: Option<Box<After>>,
}

/// What the steps after the rehearsal work on.
struct After {
    catalog: MoveCatalog,
    /// The landings, once rehearsed.
    landing: Option<LandingFacts>,
    /// The jump-in rehearsal under way, once started: nothing where the two never stood ready.
    jump_ins: Option<JumpInRehearsal>,
    jump_ins_started: bool,
    /// The finishing windows its commands propose, measured last, once the jump-ins are done.
    windows: Option<WindowMeasurement>,
    jump_ins_done: Option<JumpInFacts>,
}

impl RehearsalSteps {
    pub fn new(work: RehearsalWork) -> Self {
        Self {
            rehearsal: Rehearsal::new(&work.character, work.game_width),
            game_width: work.game_width,
            character: work.character,
            after: None,
        }
    }
}

impl WorkSteps for RehearsalSteps {
    /// The rehearsal's steps, then the landings in one step of their own, as `rehearse_moves`
    /// does them all at once, then the jump-ins and then the finishing windows by the same steps
    /// `rehearse_moves` takes, each of the same share of player-ticks as the rehearsal's own; all
    /// on the catalog as it will be. A character whose commands propose no window takes no step
    /// for them.
    fn step(&mut self) -> Option<WorkedOut> {
        let Some(after) = self.after.as_mut() else {
            if self.rehearsal.advance(&self.character, REHEARSAL_STEP_PLAYER_TICKS) {
                self.after = Some(Box::new(After {
                    catalog: self.rehearsal.catalog_as_it_will_be(&self.character),
                    landing: None,
                    jump_ins: None,
                    jump_ins_started: false,
                    windows: None,
                    jump_ins_done: None,
                }));
            }
            return None;
        };
        if after.landing.is_none() {
            after.landing = Some(self.rehearsal.rehearse_landings(&self.character, &after.catalog));
            return None;
        }
        if !after.jump_ins_started {
            after.jump_ins = self.rehearsal.start_jump_ins(&self.character, &after.catalog);
            after.jump_ins_started = true;
        }
        if let Some(jump_ins) = after.jump_ins.as_mut() {
            let over =
                self.rehearsal
                    .advance_jump_ins(&self.character, &after.catalog, jump_ins, REHEARSAL_STEP_PLAYER_TICKS);
            if !over {
                return None;
            }
        }
        if after.jump_ins_done.is_none() {
            let jump_ins = after.jump_ins.take();
            after.jump_ins_done = Some(jump_ins.map_or_else(JumpInFacts::default, JumpInRehearsal::into_facts));
            let windows = WindowMeasurement::new(&self.character, &after.catalog, self.game_width);
            if !windows.is_over() {
                after.windows = Some(windows);
                return None;
            }
        }
        if let Some(windows) = after.windows.as_mut() {
            if !windows.advance(&self.character, &after.catalog, REHEARSAL_STEP_PLAYER_TICKS) {
                return None;
            }
        }
        let mut measurements = self.rehearsal.measurements().clone();
        measurements.finishing_windows = after
            .windows
            .take()
            .map_or_else(Default::default, WindowMeasurement::into_facts);
        Some(WorkedOut::Rehearsal(Rehearsed {
            measurements,
            jump_ins: after.jump_ins_done.take().unwrap_or_default(),
            landing: after.landing.take().unwrap_or_default(),
        }))
    }
}
