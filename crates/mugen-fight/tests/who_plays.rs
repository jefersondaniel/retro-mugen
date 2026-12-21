//! What `AILevel` answers, on state code written here: 0 to a character's own computer player,
//! which no fight runs, and who plays whom to a controller that asks who plays the enemy, which
//! is a game asking what kind of fight it is in.
//!
//! The documentation has it answer the level everywhere. That it doesn't is our own rule.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_expressions::cell;
use mugen_fight::{FightState, PERSON_AI_LEVEL, SIDE_COUNT};

use synthetic_fight::{Fight, NOTHING};

/// Enough ticks for the fight to be on and each helper to have run.
const TICKS: usize = 30;
const FIRST: usize = 0;
const SECOND: usize = 1;
/// The level the computer plays a side at in these fights, and another for the other side.
const LEVEL: i32 = 6;
const OTHER_LEVEL: i32 = 3;

/// The variables the state code below answers into.
const PLAYS_BY_ITSELF: usize = 0;
const ENEMY_LEVEL: usize = 1;
const COMPUTER_AGAINST_A_PERSON: usize = 2;
const PERSON_AGAINST_THE_COMPUTER: usize = 3;
const HELPER_ASKED_OF_ITS_ROOT_ALONE: usize = 4;
const HELPER_ASKED_OF_BOTH: usize = 5;
const ASKED_OF_THE_ENEMY_IN_A_PARAMETER: usize = 6;
/// What the controller of [`COMPUTER_AGAINST_A_PERSON`] adds its own level to.
const MARK: i32 = 10;
const NOT_ASKED: i32 = -1;

/// A character whose own computer player would set var(0), and that asks what kind of fight it
/// is in every way a game does: of the enemy alone, of both sides in its triggers and in a
/// parameter, and from a helper.
const STATES: &str = "\
[Statedef -1]
[State -1, its own computer player]
type = VarSet
trigger1 = AILevel > 0
v = 0
value = 1
[State -1, who the enemy is]
type = VarSet
trigger1 = 1
v = 1
value = enemy, AILevel
[State -1, the computer against a person]
type = VarSet
trigger1 = AILevel > 0 && enemy, AILevel = 0
v = 2
value = 10 + AILevel
[State -1, a person against the computer]
type = VarSet
trigger1 = AILevel = 0
trigger1 = enemynear, AILevel > 0
v = 3
value = 1
[State -1, asked in a parameter alone]
type = VarSet
trigger1 = 1
v = 6
value = cond(AILevel > 0, enemy, AILevel, -1)
[State -1, helper]
type = Helper
trigger1 = NumHelper(9) = 0
id = 9
stateno = 300
[Statedef 300]
type = S
[State 300, of its root alone]
type = ParentVarSet
trigger1 = 1
v = 4
value = root, AILevel
[State 300, of both]
type = ParentVarSet
trigger1 = enemy, AILevel >= 0
v = 5
value = root, AILevel
";

fn after_some_ticks(levels: [i32; SIDE_COUNT]) -> FightState {
    let fight = Fight::new(STATES, STATES);
    let data = fight.data().with_ai_levels(levels);
    let mut state = FightState::new(data, mugen_random::Random::new(1), 99);
    for _ in 0..TICKS {
        state.tick(&data, NOTHING);
    }
    state
}

fn var(state: &FightState, slot: usize, index: usize) -> i32 {
    state.players[slot].cells[cell::FIRST_VARIABLE + index]
}

#[test]
fn a_characters_own_computer_player_is_never_told_to_play() {
    for levels in [[PERSON_AI_LEVEL, LEVEL], [OTHER_LEVEL, LEVEL]] {
        let state = after_some_ticks(levels);
        for slot in [FIRST, SECOND] {
            assert_eq!(state.players[slot].cells[cell::AI_LEVEL], 0);
            assert_eq!(var(&state, slot, PLAYS_BY_ITSELF), 0, "`AILevel` asked alone");
            assert_eq!(
                var(&state, slot, HELPER_ASKED_OF_ITS_ROOT_ALONE),
                0,
                "nor a helper asking of its root alone"
            );
        }
    }
}

#[test]
fn a_controller_that_asks_who_plays_the_enemy_is_told_who_plays_whom() {
    let state = after_some_ticks([PERSON_AI_LEVEL, LEVEL]);
    assert_eq!(var(&state, FIRST, ENEMY_LEVEL), LEVEL, "the person fights the computer");
    assert_eq!(var(&state, SECOND, ENEMY_LEVEL), 0, "the computer fights a person");
    assert_eq!(var(&state, FIRST, PERSON_AGAINST_THE_COMPUTER), 1);
    assert_eq!(var(&state, SECOND, PERSON_AGAINST_THE_COMPUTER), 0);
    assert_eq!(var(&state, FIRST, COMPUTER_AGAINST_A_PERSON), 0);
    assert_eq!(
        var(&state, SECOND, COMPUTER_AGAINST_A_PERSON),
        MARK + LEVEL,
        "its own level too, in the trigger and in the parameter"
    );
    assert_eq!(var(&state, FIRST, ASKED_OF_THE_ENEMY_IN_A_PARAMETER), NOT_ASKED);
    assert_eq!(
        var(&state, SECOND, ASKED_OF_THE_ENEMY_IN_A_PARAMETER),
        0,
        "asked in a parameter alone is asked"
    );
    assert_eq!(
        var(&state, FIRST, HELPER_ASKED_OF_BOTH),
        0,
        "a helper asks of its root's"
    );
    assert_eq!(var(&state, SECOND, HELPER_ASKED_OF_BOTH), LEVEL);
}

#[test]
fn each_side_is_told_the_others_level_when_the_computer_plays_both() {
    let state = after_some_ticks([OTHER_LEVEL, LEVEL]);
    assert_eq!(var(&state, FIRST, ENEMY_LEVEL), LEVEL);
    assert_eq!(var(&state, SECOND, ENEMY_LEVEL), OTHER_LEVEL);
    assert_eq!(var(&state, FIRST, ASKED_OF_THE_ENEMY_IN_A_PARAMETER), LEVEL);
    assert_eq!(var(&state, SECOND, ASKED_OF_THE_ENEMY_IN_A_PARAMETER), OTHER_LEVEL);
    for slot in [FIRST, SECOND] {
        assert_eq!(var(&state, slot, COMPUTER_AGAINST_A_PERSON), 0);
        assert_eq!(var(&state, slot, PERSON_AGAINST_THE_COMPUTER), 0);
    }
}

#[test]
fn between_people_nobody_is_told_of_a_computer() {
    let state = after_some_ticks([PERSON_AI_LEVEL; SIDE_COUNT]);
    for slot in [FIRST, SECOND] {
        assert_eq!(var(&state, slot, ENEMY_LEVEL), 0);
        assert_eq!(var(&state, slot, COMPUTER_AGAINST_A_PERSON), 0);
        assert_eq!(var(&state, slot, PERSON_AGAINST_THE_COMPUTER), 0);
        assert_eq!(var(&state, slot, ASKED_OF_THE_ENEMY_IN_A_PARAMETER), NOT_ASKED);
        assert_eq!(var(&state, slot, HELPER_ASKED_OF_BOTH), 0);
    }
}
