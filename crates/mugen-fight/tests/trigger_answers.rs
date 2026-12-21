//! What triggers answer about the fight and about the actions a player plays, on state code
//! written here.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_expressions::cell;
use mugen_fight::FightState;
use mugen_input::{ButtonSet, PlayerButton};

use synthetic_fight::{character, character_with, Fight, ACTIONS, NOTHING};

/// Ticks enough to go from the round's start into the fight, and on.
const TICKS_WATCHED: usize = 40;

/// Writes down `GameTime` in `var(0)` every tick.
const ASKS_GAME_TIME: &str = "\
[Statedef -2]
[State -2, time]
type = VarSet
trigger1 = 1
v = 0
value = GameTime
";

fn variable(state: &FightState, slot: usize, index: usize) -> i32 {
    state.players[slot].cells[cell::FIRST_VARIABLE + index]
}

/// Follows Ikemen-GO: `GameTime` counts the fight's ticks, 0 on its first, the intro's included,
/// and the round's start doesn't set it back.
#[test]
fn game_time_counts_every_tick_of_the_fight_from_0() {
    let fight = Fight::new(ASKS_GAME_TIME, ASKS_GAME_TIME);
    let mut state = fight.start();
    for _ in 0..TICKS_WATCHED {
        state.tick(&fight.data(), NOTHING);
        let ticks_before_this_one = state.tick as i32 - 1;
        for slot in 0..2 {
            assert_eq!(variable(&state, slot, 0), ticks_before_this_one, "player {slot}");
        }
    }
}

/// An action that only the first player's character has.
const ONLY_THE_FIRST_HAS: i32 = 77;

/// Writes down in `var(0)` whether `AnimExist` finds [`ONLY_THE_FIRST_HAS`], and in `var(1)`
/// whether `SelfAnimExist` does.
fn asks_whether_it_exists() -> String {
    format!(
        "\
[Statedef -2]
[State -2, playing]
type = VarSet
trigger1 = 1
v = 0
value = AnimExist({ONLY_THE_FIRST_HAS})
[State -2, own]
type = VarSet
trigger1 = 1
v = 1
value = SelfAnimExist({ONLY_THE_FIRST_HAS})
"
    )
}

/// Follows Ikemen-GO: `AnimExist` looks among the actions of the character whose actions the
/// player plays, as in a custom state an attacker gives it, and `SelfAnimExist` among its own.
#[test]
fn anim_exist_looks_among_the_actions_played_and_self_anim_exist_among_its_own() {
    let actions = format!("{ACTIONS}[Begin Action {ONLY_THE_FIRST_HAS}]\n0,0, 0,0, -1\n");
    let fight = Fight {
        first: character_with("", &asks_whether_it_exists(), &actions),
        second: character(&asks_whether_it_exists()),
        ..Fight::new("", "")
    };
    let mut state = fight.start();
    state.tick(&fight.data(), NOTHING);
    assert_eq!(
        [variable(&state, 1, 0), variable(&state, 1, 1)],
        [0, 0],
        "its own actions"
    );
    // As in a custom state, the second player plays the first's actions from now on. The first's
    // file begins as the second's does, so what it plays stays the same.
    state.players[1].animation_owner = 0;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[1].animation_owner, 0, "still the first's");
    assert_eq!(
        [variable(&state, 1, 0), variable(&state, 1, 1)],
        [1, 0],
        "the first's actions, then its own"
    );
    assert_eq!(
        [variable(&state, 0, 0), variable(&state, 0, 1)],
        [1, 1],
        "the first plays its own"
    );
}

/// Writes down `Random` in `var(0)` every tick, for the one player that draws.
const ASKS_RANDOM: &str = "\
[Statedef -2]
[State -2, random]
type = VarSet
trigger1 = 1
v = 0
value = Random
";
const RANDOM_TICKS: usize = 2000;

/// Follows Ikemen-GO: `Random` is the generator's draw from 0 to 999, as the docs give its range.
#[test]
fn random_draws_from_0_to_999() {
    let fight = Fight::new(ASKS_RANDOM, "");
    let mut state = fight.start();
    let mut seen = Vec::with_capacity(RANDOM_TICKS);
    for _ in 0..RANDOM_TICKS {
        let mut generator = state.random;
        state.tick(&fight.data(), NOTHING);
        let drawn = variable(&state, 0, 0);
        assert_eq!(drawn, generator.new_int(0, 999));
        seen.push(drawn);
    }
    assert!(seen.iter().all(|drawn| (0..=999).contains(drawn)));
    assert!(seen.iter().any(|drawn| *drawn < 50) && seen.iter().any(|drawn| *drawn > 949));
}

/// Stands over the other player and hits it once, up and away.
const HITS_UPWARD: &str = "\
[Statedef -1]
[State -1, over the other]
type = PosSet
trigger1 = RoundState = 2 && Var(1) = 0
x = 0
[State -1, no push]
type = PlayerPush
trigger1 = 1
value = 0
[State -1, attack]
type = ChangeState
trigger1 = RoundState = 2 && StateNo = 0 && Var(1) = 0
value = 200
[Statedef 200]
type = S
movetype = A
anim = 500
ctrl = 0
[State 200, once]
type = VarSet
trigger1 = Time = 0
v = 1
value = 1
[State 200, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 10
pausetime = 0, 0
sparkno = -1
ground.velocity = -3, -4
";

/// Writes down `HitVel` once hit: `Y` in `fvar(1)` and `Z` in `fvar(2)`.
const READS_HIT_VELOCITY: &str = "\
[Statedef -2]
[State -2, stand there]
type = PosSet
trigger1 = RoundState = 2 && MoveType != H
x = 0
[State -2, no push]
type = PlayerPush
trigger1 = 1
value = 0
[State -2, up]
type = VarSet
trigger1 = MoveType = H
fv = 1
value = HitVel Y
[State -2, depth]
type = VarSet
trigger1 = MoveType = H
fv = 2
value = HitVel Z
[State -2, read]
type = VarSet
trigger1 = MoveType = H
v = 0
value = 1
";

/// A hit pushes up and away, and never along the depth a fight doesn't have.
#[test]
fn hit_vel_z_is_0_when_a_hit_pushes_up() {
    let fight = Fight::new(HITS_UPWARD, READS_HIT_VELOCITY);
    let mut state = fight.start();
    fight.until(&mut state, TICKS_WATCHED, "hit", |state| variable(state, 1, 0) == 1);
    let read = &state.players[1].float_variables;
    assert_eq!([read[1], read[2]], [-4.0, 0.0]);
}

/// Lies down for good once the round is fought.
const LIES_DOWN: &str = "\
[Statedef -1]
[State -1, lie down]
type = ChangeState
trigger1 = RoundState = 2 && StateNo != 5110
value = 5110
[Statedef 5110]
type = L
movetype = H
physics = N
[State 5110, 1]
type = Null
trigger1 = 0
";
const LYING_DOWN_STATE: i32 = 5110;
/// What is left of the time lying down before the press.
const TIME_LEFT: i32 = 40;

/// Follows Ikemen-GO: a press takes from 1 tick to half of what is left off the time lying down,
/// drawn by the generator, beside the tick that passes.
#[test]
fn a_press_while_lying_down_takes_up_to_half_of_the_time_left() {
    let fight = Fight::new(LIES_DOWN, "");
    let mut state = fight.start();
    fight.until(&mut state, TICKS_WATCHED, "lying down", |state| {
        state.players[0].state_number() == LYING_DOWN_STATE && state.players[0].time() > 1
    });
    state.players[0].get_hit.recover_time = TIME_LEFT;
    let mut generator = state.random;
    let press = [ButtonSet::EMPTY.with(PlayerButton::A), ButtonSet::EMPTY];
    state.tick(&fight.data(), press);
    let cut = generator.new_int(1, TIME_LEFT / 2);
    assert_eq!(state.players[0].get_hit.recover_time, TIME_LEFT - cut - 1);
}
