//! A move's state is taken as entered when its player is seen in it, or in a state it came to
//! from it since the move's buttons went in, as after a throw that touches at once. A state its
//! player was already in as the buttons went in was come to from the move before. On the
//! character of [`test_character`].
//!
//! [`test_character`]: crate::test_character

use mugen_expressions::StateType;

use super::*;
use mugen_characters::MoveCatalog;

use crate::test_character::{catalog, move_to, PUNCH_STATE};

/// More ticks than pressing a one-button move takes.
const MOST_TICKS: usize = 12;
/// The common state of standing, and a state the punch's player is taken to come to from it.
const STANDING_STATE: i32 = 0;
const AFTER_THE_PUNCH_STATE: i32 = 205;

/// Its player free and standing, facing its opponent, in `state` for no tick yet, having come
/// there from `previous`: as a hit's pause shows a state, its time stopped.
fn standing_in(state: i32, previous: i32) -> Situation {
    let mut situation = Situation::default();
    situation.me.control = true;
    situation.me.body.state_type = StateType::Standing;
    situation.me.body.state = state;
    situation.me.body.state_time = 0;
    situation.me.previous_state = previous;
    situation.me.body.in_own_states = true;
    situation.facing_opponent = true;
    situation
}

/// The punch set about from `pressed_in`: the execution once its buttons are in, its state
/// looked for.
fn punch_pressed_in(mine: &MoveCatalog, pressed_in: &Situation) -> Execution {
    let mut execution = Execution::default();
    execution.start(
        Plan {
            action: Action::Move(move_to(mine, PUNCH_STATE)),
            ..Plan::default()
        },
        1,
    );
    for _ in 0..MOST_TICKS {
        let (held, progress) = execution.step(pressed_in, mine, None);
        execution.held(held);
        assert_eq!(progress, Progress::Busy);
        if matches!(execution.phase, Phase::LookingForState { .. }) {
            return execution;
        }
    }
    panic!("the punch's buttons never went in");
}

#[test]
fn a_move_isnt_taken_as_entered_while_its_player_stays_where_it_came_from_its_state_before_the_buttons() {
    let mine = catalog();
    // Its player had left a punch before, and stands still in the state it came to then.
    let left_the_punch_before = standing_in(STANDING_STATE, PUNCH_STATE);
    let mut execution = punch_pressed_in(&mine, &left_the_punch_before);
    // Every tick its state is looked for but the last.
    for _ in 1..LOOK_FOR_STATE_TICKS {
        let (_, progress) = execution.step(&left_the_punch_before, &mine, None);
        assert_eq!(
            progress,
            Progress::Busy,
            "the state it was in before the buttons isn't their outcome"
        );
    }
    // The punch comes out once the pause is over, on the last.
    let punching = standing_in(PUNCH_STATE, STANDING_STATE);
    assert_eq!(execution.step(&punching, &mine, None).1, Progress::Entered);
}

#[test]
fn a_move_is_taken_as_entered_when_its_player_is_seen_already_past_its_state() {
    let mine = catalog();
    let standing = standing_in(STANDING_STATE, STANDING_STATE);
    let mut execution = punch_pressed_in(&mine, &standing);
    // The punch touched at once and led on before its player was seen in it.
    let past_the_punch = standing_in(AFTER_THE_PUNCH_STATE, PUNCH_STATE);
    execution.seen_in_a_new_state();
    assert_eq!(execution.step(&past_the_punch, &mine, None).1, Progress::Entered);
}

#[test]
fn a_move_pressed_in_its_own_state_isnt_taken_as_entered_by_its_player_leaving_that_state() {
    let mine = catalog();
    // The buttons go in as a punch before is held by its hit.
    let in_the_punch_before = standing_in(PUNCH_STATE, STANDING_STATE);
    let mut execution = punch_pressed_in(&mine, &in_the_punch_before);
    // That punch is over, and its player stands where it came to from it.
    let left_the_punch_before = standing_in(STANDING_STATE, PUNCH_STATE);
    execution.seen_in_a_new_state();
    assert_eq!(execution.step(&left_the_punch_before, &mine, None).1, Progress::Busy);
}
