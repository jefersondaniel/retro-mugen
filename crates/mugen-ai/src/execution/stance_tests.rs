//! A move is pressed only once its player is in a stance it can be made from: down let go of
//! leaves a crouching player crouching while that tick's commands are read, so a move made
//! standing waits for it to stand. On the character of [`test_character`].
//!
//! [`test_character`]: crate::test_character

use mugen_expressions::StateType;
use mugen_input::{ButtonSet, PlayerButton};

use super::*;
use mugen_characters::MoveCatalog;

use crate::test_character::{
    catalog, catalog_with_a_cancel, move_to, CROUCHING_PUNCH_STATE, PUNCH_STATE, STRONG_PUNCH_STATE,
};

/// More ticks than letting go and pressing a one-button move take.
const MOST_TICKS: usize = 12;
/// The ticks its player stays crouching after the move is set about: down let go of, it
/// stands up a tick or more later.
const CROUCHING_TICKS: usize = 3;

/// The common states of standing and of crouching.
const STANDING_STATE: i32 = 0;
const CROUCHING_STATE: i32 = 11;

/// Its player free, facing its opponent, in `state_type`, in the common state of it.
fn free_in(state_type: StateType) -> Situation {
    let mut situation = Situation::default();
    situation.me.control = true;
    situation.me.body.state_type = state_type;
    situation.me.body.state = if state_type == StateType::Crouching {
        CROUCHING_STATE
    } else {
        STANDING_STATE
    };
    situation.me.body.in_own_states = true;
    situation.facing_opponent = true;
    situation
}

fn move_plan(index: u16) -> Plan {
    Plan {
        action: Action::Move(index),
        ..Plan::default()
    }
}

/// What `execution` holds on each tick, its player crouching for the first `crouching` ticks
/// and standing after, until its buttons are in.
fn held_until_pressed(mut execution: Execution, mine: &MoveCatalog, crouching: usize) -> Vec<(ButtonSet, StateType)> {
    let mut held = Vec::new();
    // Down was held to crouch.
    execution.held(ButtonSet::EMPTY.with(PlayerButton::Down));
    for tick in 0..MOST_TICKS {
        let state_type = if tick < crouching {
            StateType::Crouching
        } else {
            StateType::Standing
        };
        let (now, progress) = execution.step(&free_in(state_type), mine, None);
        execution.held(now);
        held.push((now, state_type));
        if progress != Progress::Busy || matches!(execution.phase, Phase::LookingForState { .. }) {
            break;
        }
    }
    held
}

#[test]
fn a_move_made_standing_is_pressed_once_its_crouching_player_stands() {
    let mine = catalog();
    let punch = move_to(&mine, PUNCH_STATE);
    let mut execution = Execution::default();
    execution.start(move_plan(punch), 1);
    assert_pressed_once_standing(held_until_pressed(execution, &mine, CROUCHING_TICKS), PlayerButton::X);
}

/// A way that may be made in any stance, but only from a state of the player's own attack,
/// doesn't make a move made standing one that can be pressed crouching.
#[test]
fn a_move_made_standing_whose_other_way_follows_an_attack_waits_for_its_crouching_player_to_stand() {
    let mine = catalog_with_a_cancel();
    let strong = move_to(&mine, STRONG_PUNCH_STATE);
    let mut execution = Execution::default();
    execution.start(move_plan(strong), 1);
    assert_pressed_once_standing(held_until_pressed(execution, &mine, CROUCHING_TICKS), PlayerButton::Y);
}

fn assert_pressed_once_standing(held: Vec<(ButtonSet, StateType)>, button: PlayerButton) {
    let pressed = held
        .iter()
        .position(|(now, _)| now.contains(button))
        .unwrap_or_else(|| panic!("the move is pressed: {held:?}"));
    assert_eq!(held[pressed].1, StateType::Standing, "pressed standing: {held:?}");
    assert!(
        held[..pressed].iter().all(|(now, _)| now.is_empty()),
        "nothing held while it stands up, down let go of: {held:?}"
    );
}

#[test]
fn a_move_made_crouching_is_pressed_crouching_at_once() {
    let mine = catalog();
    let low = move_to(&mine, CROUCHING_PUNCH_STATE);
    let mut execution = Execution::default();
    execution.start(move_plan(low), 1);
    let held = held_until_pressed(execution, &mine, MOST_TICKS);
    assert!(
        held.first()
            .is_some_and(|(now, _)| now.contains(PlayerButton::X) && now.contains(PlayerButton::Down)),
        "pressed on the first tick, down still held: {held:?}"
    );
}
