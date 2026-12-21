//! [`StageSelectState`]: the stage cursor.

use mugen_input::{PlayerButton, PlayerInput};

use crate::{SelectData, StageBag, StageReference};

/// The up and down buttons move this many stages at once.
const STAGE_PAGE: i32 = 10;
/// The place in the stage cursor's order before the first stage.
const RANDOM_PLACE: i32 = -1;
/// What each direction moves the stage cursor by, in the order that decides which counts when
/// several are pressed on one tick.
const STAGE_STEPS: [StageStep; 4] = [
    StageStep {
        button: PlayerButton::Left,
        places: -1,
    },
    StageStep {
        button: PlayerButton::Right,
        places: 1,
    },
    StageStep {
        button: PlayerButton::Up,
        places: -STAGE_PAGE,
    },
    StageStep {
        button: PlayerButton::Down,
        places: STAGE_PAGE,
    },
];

/// A direction of the stage cursor, and how many places it moves it, back when negative.
#[derive(Clone, Copy)]
struct StageStep {
    button: PlayerButton,
    places: i32,
}

/// What the stage cursor is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StageChoice {
    Random,
    Stage(StageReference),
}

/// The stage cursor. The select screen starts it on the stage its session's last visit chose,
/// else on Random.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StageSelectState {
    pub choice: StageChoice,
    pub done: bool,
}

impl Default for StageSelectState {
    fn default() -> Self {
        Self {
            choice: StageChoice::Random,
            done: false,
        }
    }
}

impl StageSelectState {
    /// Follows the directions pressed: left and right step through the list and Random, up and down
    /// page through it, [`STAGE_PAGE`] steps at a time, every step going round past either end
    /// through Random. One direction counts a tick, the first pressed of left, right, up and down.
    /// Says whether one was pressed, which plays `stage.move.snd` even where the cursor comes
    /// back to where it was. With no stage offered, nothing moves. Follows Ikemen-GO.
    pub(crate) fn follow_input(&mut self, input: &PlayerInput, data: &SelectData) -> bool {
        let offered = data.offered_stage_count() as i32;
        if offered == 0 {
            return false;
        }
        let Some(step) = STAGE_STEPS.into_iter().find(|step| input.was_pressed(step.button)) else {
            return false;
        };
        let place = match self.choice {
            StageChoice::Random => RANDOM_PLACE,
            StageChoice::Stage(stage) => stage.0 as i32,
        };
        // The places are Random's, then each stage's.
        let places = offered + 1;
        let moved = (place - RANDOM_PLACE + step.places).rem_euclid(places) + RANDOM_PLACE;
        self.choice = if moved == RANDOM_PLACE {
            StageChoice::Random
        } else {
            StageChoice::Stage(StageReference(moved as usize))
        };
        true
    }

    /// The stage to play: one drawn from `bag` when the choice is Random, or the start
    /// stage when none is offered.
    pub(crate) fn resolve(
        &self,
        data: &SelectData,
        bag: &mut StageBag,
        random: &mut mugen_random::Random,
    ) -> StageReference {
        match self.choice {
            StageChoice::Stage(stage) => stage,
            StageChoice::Random => data.random_stage(bag, random),
        }
    }
}
