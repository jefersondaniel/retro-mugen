//! A move made in the air isn't begun when its player lands before its buttons are in, nor
//! pressed as a string's follow-up once its player has landed or will have before they are in,
//! and is given up when its player lands on the way to them: they would make what they make
//! on the ground. On the character of [`test_character`], with a kick made in the air and its
//! jumps measured.
//!
//! [`test_character`]: crate::test_character

use mugen_characters::{JumpArc, Mobility, MoveCatalog, MoveMeasurements};
use mugen_expressions::StateType;
use mugen_input::PlayerButton;

use super::*;
use crate::test_character::{
    catalog_with_an_air_kick, catalog_with_an_air_kick_and_motion, move_to, AIR_KICK_STATE, AIR_MOTION_STATE,
};
use crate::{FollowUp, FollowUps, MOTION_FRACTION};

/// Its jumps: half a second up to sixty game units, and as long down.
const JUMP: JumpArc = JumpArc {
    take_off_ticks: 3,
    rise_ticks: 30,
    air_ticks: 60,
    peak_height: 60,
    travel: 0,
};
/// Falling, a few game units above the floor, and at the top of a jump.
const LOW: i32 = 4;
const FALLING: i32 = 4;
const HIGH: i32 = 60;
/// More ticks than letting go and pressing a one-button move take.
const MOST_TICKS: usize = 8;

fn measured_catalog() -> MoveCatalog {
    measured_catalog_of(catalog_with_an_air_kick())
}

/// `catalog` with its jumps measured.
fn measured_catalog_of(mut catalog: MoveCatalog) -> MoveCatalog {
    catalog.take_measurements(MoveMeasurements {
        mobility: Mobility {
            jump_up: Some(JUMP),
            ..Mobility::default()
        },
        ..MoveMeasurements::default()
    });
    catalog
}

/// Its player free in the air, `height` game units up and falling `falling` game units a tick.
fn in_the_air(height: i32, falling: i32) -> Situation {
    let mut situation = Situation::default();
    situation.me.control = true;
    situation.me.body.state_type = StateType::Air;
    situation.me.body.in_own_states = true;
    situation.me.body.spot.y = -height;
    situation.me.body.motion.y = (falling * MOTION_FRACTION) as i16;
    situation.facing_opponent = true;
    situation
}

/// What the hands do from `situation` on, for as long as they are busy: whether the kick's
/// button went in, and how it ended.
fn pressed_from(situation: &Situation) -> (bool, Progress) {
    let mine = measured_catalog();
    let mut execution = Execution::default();
    execution.start(
        Plan {
            action: Action::Move(move_to(&mine, AIR_KICK_STATE)),
            ..Plan::default()
        },
        1,
    );
    let mut pressed = false;
    for _ in 0..MOST_TICKS {
        let (held, progress) = execution.step(situation, &mine, None);
        execution.held(held);
        pressed |= held.contains(PlayerButton::Z);
        if progress != Progress::Busy || pressed {
            return (pressed, progress);
        }
    }
    (pressed, Progress::Busy)
}

#[test]
fn an_air_move_whose_player_lands_before_its_buttons_are_in_is_given_up() {
    let (pressed, progress) = pressed_from(&in_the_air(LOW, FALLING));
    assert!(!pressed, "nothing pressed a few units up, falling");
    assert_eq!(progress, Progress::GivenUp);
}

#[test]
fn an_air_move_high_enough_is_pressed() {
    let (pressed, _) = pressed_from(&in_the_air(HIGH, 0));
    assert!(pressed, "pressed at the top of a jump");
}

/// The state a player lands in, standing, without control.
const LANDING_STATE: i32 = 52;
/// The tick of the kick's state on which the kick that follows it begins.
const FOLLOWS_AT: u8 = 4;

/// Where its player is while in the air after the kick's button went in: at the top of a
/// jump, or a few game units up and falling.
#[derive(Clone, Copy)]
enum Up {
    High,
    Falling,
}

/// What the hands do in a kick pressed from the top of a jump and followed on [`FOLLOWS_AT`]
/// by the move in `follows_with`, with its player in the kick's state in the air, as `up`
/// says, until `lands_at` ticks into it, then landed: whether the kick's button went in
/// again, alone or ending a motion.
fn followed_up(follows_with: i32, up: Up, lands_at: u16) -> bool {
    let mine = measured_catalog_of(catalog_with_an_air_kick_and_motion());
    let kick = move_to(&mine, AIR_KICK_STATE);
    let mut string = FollowUps::default();
    string.push(FollowUp {
        index: move_to(&mine, follows_with),
        begins_at: FOLLOWS_AT,
        is_a_motion: follows_with != AIR_KICK_STATE,
    });
    let mut execution = Execution::default();
    execution.start(
        Plan {
            action: Action::Move(kick),
            string,
            ..Plan::default()
        },
        1,
    );
    let mut situation = in_the_air(HIGH, 0);
    let mut pressed_at = None;
    let mut let_go = false;
    for tick in 0..MOST_TICKS as u16 * 3 {
        let (held, _) = execution.step(&situation, &mine, None);
        execution.held(held);
        let kicks = held.contains(PlayerButton::Z);
        if kicks && let_go {
            return true;
        }
        let_go |= pressed_at.is_some() && !kicks;
        if kicks && pressed_at.is_none() {
            pressed_at = Some(tick);
        }
        // The kick's state from the tick after its button went in.
        let Some(at) = pressed_at.filter(|at| tick > *at) else {
            continue;
        };
        let into_it = tick - at - 1;
        situation.me.control = false;
        situation.me.body.state = AIR_KICK_STATE;
        situation.me.body.state_time = into_it;
        situation.me.body.move_type = MoveType::Attack;
        if let Up::Falling = up {
            situation.me.body.spot.y = -LOW;
            situation.me.body.motion.y = (FALLING * MOTION_FRACTION) as i16;
        }
        if into_it >= lands_at {
            situation.me.body.state = LANDING_STATE;
            situation.me.body.state_time = into_it - lands_at;
            situation.me.body.state_type = StateType::Standing;
            situation.me.body.move_type = MoveType::Idle;
            situation.me.body.spot.y = 0;
            situation.me.body.motion.y = 0;
        }
    }
    false
}

/// Never, as far as these tests go.
const NEVER: u16 = u16::MAX;

#[test]
fn an_air_move_of_a_string_isnt_pressed_once_its_player_has_landed() {
    assert!(followed_up(AIR_KICK_STATE, Up::High, NEVER), "followed up in the air");
    assert!(
        !followed_up(AIR_KICK_STATE, Up::High, 1),
        "landed before it is due: its button would make the plain attack of the ground"
    );
}

#[test]
fn an_air_motion_of_a_string_is_given_up_when_its_player_lands_before_its_button() {
    assert!(
        followed_up(AIR_MOTION_STATE, Up::High, NEVER),
        "its button goes in, in the air"
    );
    // Begun in the air on its tick, landed on the next, before its last frame.
    assert!(
        !followed_up(AIR_MOTION_STATE, Up::High, FOLLOWS_AT as u16 + 1),
        "landed on the way to its button: that would make the plain attack of the ground"
    );
}

#[test]
fn an_air_move_of_a_string_isnt_begun_when_its_player_will_land_before_its_buttons_are_in() {
    assert!(
        !followed_up(AIR_MOTION_STATE, Up::Falling, NEVER),
        "a few units up and falling, it would land before its button"
    );
}
