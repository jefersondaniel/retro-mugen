//! Helpers on state code written here: how they are made, run, read and change their family, hold
//! to it, and go.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_expressions::cell;
use mugen_fight::{FightRules, FightState, PlayerInSlot, SoundSource, WinIcon, SIDE_COUNT};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_sounds::SoundId;
use mugen_states::HelperType;

use synthetic_fight::{Fight, GAME_WIDTH, NOTHING};

const PATIENCE: usize = 600;
/// More ticks than the second helper of a test takes to be made and to hit.
const SECOND_HELPER_TICKS: usize = 80;
/// Life no greater than what guarding the helper's attack costs.
const LAST_LIFE: i32 = 10;
/// The first helper slot, after the sides' own players.
const FIRST_HELPER: usize = SIDE_COUNT;
/// The `ID` of the first helper of a match with the stock `HelperMax` of 56: after 56 helper
/// slots and the two sides' players.
const FIRST_HELPER_ID: i32 = 58;

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

/// Runs `controllers` once, on the first tick the fight is on, then sets `var(0)`. `extra` is
/// more states.
fn once(controllers: &str, extra: &str) -> String {
    format!(
        "\
[Statedef -1]
{controllers}
[State -1, done]
type = VarSet
trigger1 = RoundState = 2 && Var(0) = 0
v = 0
value = 1
{extra}"
    )
}

/// A `Helper` that fires with the others of `once`.
fn helper(parameters: &str) -> String {
    format!("[State -1, make]\ntype = Helper\ntrigger1 = RoundState = 2 && Var(0) = 0\n{parameters}\n")
}

fn var(state: &FightState, slot: usize, index: usize) -> i32 {
    state.players[slot].cells[cell::FIRST_VARIABLE + index]
}

fn until_made(fight: &Fight, state: &mut FightState) {
    fight.until(state, PATIENCE, "fighting", |state| var(state, 0, 0) == 1);
}

/// A helper that counts its ticks in `var(1)`, and tells its parent its `ID` in the parent's
/// `var(5)` on its first.
const COUNTS: &str = "\
[Statedef 1000]
type = S
ctrl = 0
[State 1000, count]
type = VarAdd
trigger1 = 1
v = 1
value = 1
[State 1000, tell]
type = ParentVarSet
trigger1 = Time = 0
v = 5
value = ID
[State 1000, family]
type = VarSet
trigger1 = Time = 0
v = 2
value = (IsHelper) + (IsHelper(7)) * 10 + (Root, ID) * 100 + (Parent, Var(0)) * 100000
";

/// A helper that writes `IsHelper`, `IsHelper(0)` and `IsHelper(7)` in `var(2)`, as digits.
const ASKS_WHICH_HELPER: &str = "\
[Statedef 1001]
type = S
ctrl = 0
[State 1001, ask]
type = VarSet
trigger1 = 1
v = 2
value = IsHelper + IsHelper(0) * 10 + IsHelper(7) * 100
";

/// `IsHelper` with an ID asks whether the helper's ID is that one.
#[test]
fn is_helper_with_an_id_asks_for_that_id_and_0_is_one() {
    for (id, answers) in [(7, 1 + 100), (0, 1 + 10)] {
        let made = helper(&format!("stateno = 1001\nid = {id}"));
        let fight = Fight::new(&once(&made, ASKS_WHICH_HELPER), STANDS);
        let mut state = fight.start();
        until_made(&fight, &mut state);
        assert_eq!(var(&state, FIRST_HELPER, 2), answers, "helper {id}");
    }
}

/// `RoundsExisted` read by a helper is its player's, however late the helper is made. Follows
/// Ikemen-GO, where the count is the side's.
#[test]
fn a_helper_reads_its_players_rounds_existed() {
    const ASKS_ROUNDS: &str = "\
[Statedef 1001]
type = S
ctrl = 0
[State 1001, ask]
type = VarSet
trigger1 = 1
v = 2
value = RoundsExisted
";
    let fight = Fight::new(&once(&helper("stateno = 1001\nid = 7"), ASKS_ROUNDS), STANDS);
    let mut state = fight.start();
    state.players[0].cells[cell::ROUNDS_EXISTED] = 2;
    until_made(&fight, &mut state);
    assert_eq!(var(&state, FIRST_HELPER, 2), 2);
}

/// A helper made with a negative `stateno` starts in state 0, and before any hit what it was hit
/// with reads a hit's defaults: its stun over, and a hit's `yaccel` and `fall.yvelocity` in the
/// game's units. Follows Ikemen-GO.
#[test]
fn a_helper_made_with_a_negative_stateno_starts_in_state_0_with_a_hits_defaults() {
    const NO_STUN: i32 = -1;
    const Y_ACCELERATION: f64 = 0.35;
    const FALL_VELOCITY_Y: f64 = -4.5;
    let fight = Fight::new(&once(&helper("stateno = -5\nid = 7"), ""), STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    let made = &state.players[FIRST_HELPER];
    assert!(made.in_use);
    assert_eq!(made.state_number(), 0);
    assert_eq!(made.get_hit.hit_time, NO_STUN);
    // The game is as wide as the 320 these defaults are in.
    assert_eq!(made.get_hit.y_acceleration, Y_ACCELERATION);
    assert_eq!(made.get_hit.fall_velocity_y, FALL_VELOCITY_Y);
}

#[test]
fn a_helper_takes_the_first_free_slot_and_runs_on_the_tick_it_is_made() {
    let fight = Fight::new(&once(&helper("stateno = 1000\nid = 7\npos = 20, -5"), COUNTS), STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    let made = &state.players[FIRST_HELPER];
    assert!(made.in_use);
    assert_eq!(made.side, 0);
    assert_eq!(made.cells[cell::ID], FIRST_HELPER_ID);
    assert_eq!(made.state_number(), 1000);
    assert_eq!(var(&state, FIRST_HELPER, 1), 1, "its state ran on the tick it was made");
    assert_eq!(var(&state, 0, 5), FIRST_HELPER_ID, "it wrote its parent's variable");
    // IsHelper, IsHelper(7), the root's ID 56, and the parent's var(0), which the parent set
    // before the helper's turn came.
    assert_eq!(var(&state, FIRST_HELPER, 2), 1 + 10 + 56 * 100 + 100000);
    let root = &state.players[0];
    assert_eq!(made.position.x, root.position.x + 20.0, "in front of its parent");
    assert_eq!(made.position.y, root.position.y - 5.0);
    assert_eq!(made.facing, root.facing);
    assert!(state.players[FIRST_HELPER + 1..].iter().all(|player| !player.in_use));
    state.tick(&fight.data(), NOTHING);
    assert_eq!(var(&state, FIRST_HELPER, 1), 2);
    assert_eq!(var(&state, 0, 5), FIRST_HELPER_ID, "only on its first tick");
}

#[test]
fn a_side_reads_its_helpers_and_finds_them_by_id() {
    let parent = once(
        &format!(
            "{}{}[State -1, read]\ntype = VarSet\ntrigger1 = 1\nv = 3\nvalue = NumHelper + NumHelper(7) * 10 + \
             NumHelper(8) * 100 + (Helper(8), Var(1)) * 1000 + PlayerIDExist({FIRST_HELPER_ID}) * 100000\n",
            helper("stateno = 1000\nid = 7"),
            helper("stateno = 1000\nid = 8"),
        ),
        COUNTS,
    );
    let fight = Fight::new(&parent, STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    state.tick(&fight.data(), NOTHING);
    // Two, one with 7, one with 8, which has counted two ticks when the parent's -1 reads it on
    // the next, and the first helper's ID.
    assert_eq!(var(&state, 0, 3), 2 + 10 + 100 + 1000 + 100000);
    assert_eq!(state.players[FIRST_HELPER + 1].cells[cell::ID], FIRST_HELPER_ID + 1);
}

#[test]
fn a_helper_that_destroys_itself_runs_nothing_after_and_frees_its_slot() {
    let goes = "\
[Statedef 1000]
type = S
[State 1000, before]
type = ParentVarSet
trigger1 = Time = 2
v = 6
value = 1
[State 1000, go]
type = DestroySelf
trigger1 = Time = 2
[State 1000, after]
type = ParentVarSet
trigger1 = Time = 2
v = 7
value = 1
";
    let fight = Fight::new(&once(&helper("stateno = 1000"), goes), STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    fight.until(&mut state, 5, "destroyed", |state| !state.players[FIRST_HELPER].in_use);
    assert_eq!(var(&state, 0, 6), 1);
    assert_eq!(var(&state, 0, 7), 0, "nothing after DestroySelf runs");
}

#[test]
fn ids_are_never_taken_again_though_slots_are() {
    let again = "\
[Statedef 1000]
type = S
[State 1000, go]
type = DestroySelf
trigger1 = Time = 1
";
    let parent = format!(
        "\
[Statedef -1]
[State -1, count]
type = VarAdd
trigger1 = RoundState = 2 && NumHelper = 0 && Var(0) < 2
v = 0
value = 1
[State -1, make]
type = Helper
trigger1 = RoundState = 2 && NumHelper = 0 && Var(0) <= 2 && Var(1) != Var(0)
stateno = 1000
[State -1, made]
type = VarSet
trigger1 = 1
v = 1
value = Var(0)
{again}"
    );
    let fight = Fight::new(&parent, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "made", |state| var(state, 0, 0) == 1);
    assert_eq!(state.players[FIRST_HELPER].cells[cell::ID], FIRST_HELPER_ID);
    fight.until(&mut state, PATIENCE, "made again", |state| var(state, 0, 0) == 2);
    let made = &state.players[FIRST_HELPER];
    assert!(made.in_use, "the first free slot again");
    assert_eq!(made.cells[cell::ID], FIRST_HELPER_ID + 1, "a new ID");
}

#[test]
fn with_no_free_slot_a_helper_isnt_made() {
    let many = (0..6).map(|_| helper("stateno = 1000")).collect::<String>();
    let fight = Fight::new(&once(&many, COUNTS), STANDS);
    let rules = FightRules {
        helper_maximum: 4,
        ..FightRules::default()
    };
    let mut state = fight.start().with_rules(fight.data(), rules);
    until_made(&fight, &mut state);
    assert_eq!(state.players.len(), SIDE_COUNT + 4);
    assert!(state.players.iter().all(|player| player.in_use));
    assert_eq!(
        state.players[0].cells[cell::ID],
        4,
        "the sides' players come after the slots"
    );
    assert_eq!(state.players[FIRST_HELPER].cells[cell::ID], 6);
}

#[test]
fn a_helper_bound_to_its_parent_follows_it_after_everyone_moves() {
    let bound = "\
[Statedef 1000]
type = S
[State 1000, bind]
type = BindToParent
trigger1 = 1
pos = 30, -10
facing = -1
";
    let walks = "\
[State -1, walk]
type = PosAdd
trigger1 = RoundState = 2
x = 2
";
    let fight = Fight::new(&once(&format!("{}{walks}", helper("stateno = 1000")), bound), STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    for _ in 0..3 {
        state.tick(&fight.data(), NOTHING);
        let (parent, made) = (&state.players[0], &state.players[FIRST_HELPER]);
        assert_eq!(made.position.x, parent.position.x + 30.0);
        assert_eq!(made.position.y, parent.position.y - 10.0);
        assert_ne!(made.facing, parent.facing, "the other way round");
    }
}

#[test]
fn a_helpers_power_is_its_sides_and_its_projectiles_its_sides_players() {
    let fires = "\
[Statedef 1000]
type = S
[State 1000, power]
type = PowerAdd
trigger1 = Time = 0
value = 500
[State 1000, fire]
type = Projectile
trigger1 = Time = 0
projanim = 500
[State 1000, read]
type = VarSet
trigger1 = Time = 0
v = 1
value = Power + NumProj * 10000
";
    let fight = Fight::new(&once(&helper("stateno = 1000"), fires), STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    assert_eq!(state.players[0].power(), 500);
    assert_eq!(state.players[0].projectiles.len(), 1, "the side's player's list");
    assert!(state.players[FIRST_HELPER].projectiles.is_empty());
    assert_eq!(
        var(&state, FIRST_HELPER, 1),
        500,
        "a helper has no projectiles of its own"
    );
}

#[test]
fn a_helpers_attack_hits_the_other_side() {
    let attacks = "\
[Statedef 1000]
type = S
movetype = A
anim = 500
[State 1000, hit]
type = HitDef
trigger1 = 1
attr = S, NA
damage = 30
p2stateno = 5000
";
    let fight = Fight::new(&once(&helper("stateno = 1000\npostype = p2"), attacks), STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    fight.until(&mut state, 10, "hit", |state| state.players[1].life() < 1000);
    assert_eq!(state.players[1].life(), 970);
    assert_eq!(state.players[1].state_number(), 5000);
    let made = &state.players[FIRST_HELPER];
    assert_eq!(made.cells[cell::MOVE_HIT], 1, "its own MoveHit");
    assert_eq!(state.players[0].cells[cell::MOVE_HIT], 0);
}

#[test]
fn a_helpers_attack_that_takes_the_last_life_through_a_guard_wins_for_its_side() {
    let attacks = "\
[Statedef 1000]
type = S
movetype = A
anim = 500
[State 1000, hit]
type = HitDef
trigger1 = Time = 3
attr = S, NA
damage = 30, 10
guardflag = MA
p2stateno = 5000
";
    let fight = Fight::new(&once(&helper("stateno = 1000\npostype = p2"), attacks), STANDS);
    let mut state = fight.start();
    // The second player faces left: back is right. It holds it from before the helper is made.
    let back = ButtonSet::EMPTY.with(PlayerButton::Right);
    for _ in 0..PATIENCE {
        state.players[1].cells[cell::LIFE] = LAST_LIFE;
        state.tick(&fight.data(), [ButtonSet::EMPTY, back]);
        if state.players[1].life() != LAST_LIFE {
            break;
        }
    }
    assert_eq!(state.players[1].life(), 0, "what the guard would cost takes it all");
    // The round's end waits 900 ticks for the second player, which stays in the hit's state.
    fight.until(&mut state, 2 * PATIENCE, "a win icon", |state| {
        state.win_shown(0, 0).is_some()
    });
    let won = state.win_shown(0, 0).expect("the helper's side won the round");
    assert_eq!(won.icon, WinIcon::Cheese);
}

#[test]
fn a_fight_restored_from_a_save_numbers_the_next_helpers_attacks_as_the_saved_one_does() {
    // A helper that hits once and goes, and another made after it, which takes its slot.
    let states = "\
[Statedef -1]
[State -1, first]
type = Helper
trigger1 = RoundState = 2 && Var(0) = 0
stateno = 1000
postype = p2
[State -1, made]
type = VarSet
trigger1 = RoundState = 2 && Var(0) = 0
v = 0
value = 1
[State -1, count]
type = VarAdd
trigger1 = Var(0) = 1
v = 1
value = 1
[State -1, second]
type = Helper
trigger1 = Var(1) = 40
stateno = 1000
postype = p2
[Statedef 1000]
type = S
movetype = A
anim = 500
[State 1000, hit]
type = HitDef
trigger1 = Time = 3
attr = S, NA
damage = 30
p2stateno = 5000
[State 1000, go]
type = DestroySelf
trigger1 = Time = 10
";
    let fight = Fight::new(states, STANDS);
    let mut state = fight.start();
    // A copy with another past: nothing has happened in it yet.
    let mut restored = state.clone();
    fight.until(
        &mut state,
        PATIENCE,
        "hit by the first helper, which is gone",
        |state| state.players[1].life() == 970 && !state.players[FIRST_HELPER].in_use,
    );
    restored.clone_from(&state);
    for _ in 0..SECOND_HELPER_TICKS {
        state.tick(&fight.data(), NOTHING);
        restored.tick(&fight.data(), NOTHING);
    }
    assert_eq!(
        state.players[1].life(),
        940,
        "the second helper's attack is another attack"
    );
    assert_eq!(
        restored.players[1].life(),
        940,
        "and it is in the fight restored from the save"
    );
}

#[test]
fn a_normal_helper_runs_no_negative_states_and_a_key_controlled_one_runs_minus_one() {
    // The parent's -1 makes the helpers; a helper's -1 would count in its var(4).
    let parent = format!(
        "\
[Statedef -1]
[State -1, make]
type = Helper
trigger1 = RoundState = 2 && Var(0) = 0 && !IsHelper
stateno = 1000
id = 1
[State -1, make keys]
type = Helper
trigger1 = RoundState = 2 && Var(0) = 0 && !IsHelper
stateno = 1000
id = 2
keyctrl = 1
[State -1, done]
type = VarSet
trigger1 = RoundState = 2 && !IsHelper
v = 0
value = 1
[State -1, helper]
type = VarAdd
trigger1 = IsHelper
v = 4
value = 1
{COUNTS}"
    );
    let fight = Fight::new(&parent, STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(var(&state, FIRST_HELPER, 4), 0);
    assert_eq!(var(&state, FIRST_HELPER + 1, 4), 2, "on the tick it was made too");
}

#[test]
fn a_helper_type_player_is_followed_by_the_camera_and_kept_on_screen() {
    let away = "\
[Statedef 1000]
type = S
[State 1000, away]
type = PosAdd
trigger1 = 1
x = 400
";
    let normal = Fight::new(&once(&helper("stateno = 1000"), away), STANDS);
    let player = Fight::new(&once(&helper("stateno = 1000\nhelpertype = player"), away), STANDS);
    let mut normal_state = normal.start();
    let mut player_state = player.start();
    until_made(&normal, &mut normal_state);
    until_made(&player, &mut player_state);
    assert_eq!(
        player_state.players[FIRST_HELPER].helper.unwrap().helper_type,
        HelperType::Player
    );
    let normal_x = normal_state.players[FIRST_HELPER].position.x;
    let player_x = player_state.players[FIRST_HELPER].position.x;
    assert!(player_x < normal_x, "held on the screen: {player_x} against {normal_x}");
}

#[test]
fn a_new_round_has_no_helpers() {
    let fight = Fight::new(&once(&helper("stateno = 1000"), COUNTS), STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    state.players[1].cells[cell::LIFE] = 0;
    let round = state.score.round_number;
    fight.until(&mut state, 2000, "the next round", |state| {
        state.score.round_number > round
    });
    assert!(state.players[FIRST_HELPER..].iter().all(|player| !player.in_use));
}

#[test]
fn skipping_the_intro_takes_away_its_helpers() {
    // Follows Ikemen-GO: only an intro a character asserts can be skipped.
    let intro_helper = "\
[Statedef -1]
[State -1, intro]
type = AssertSpecial
trigger1 = RoundState = 1
flag = Intro
[State -1, make]
type = Helper
trigger1 = RoundState = 1 && Var(0) = 0
stateno = 1000
[State -1, made]
type = VarSet
trigger1 = RoundState = 1 && Var(0) = 0
v = 0
value = 1
";
    let fight = Fight::new(&format!("{intro_helper}{COUNTS}"), STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "a helper in the intro", |state| {
        state.players[FIRST_HELPER].in_use
    });
    state.skip_intro();
    fight.until(&mut state, PATIENCE, "the intro's helper gone", |state| {
        !state.players[FIRST_HELPER].in_use
    });
    assert!(state.players[FIRST_HELPER..].iter().all(|player| !player.in_use));
}

/// What rollback does, with helpers coming and going: save, go on, go back, and go on again.
#[test]
fn a_restored_tick_replays_to_the_same_states_with_helpers() {
    let comes_and_goes = "\
[Statedef 1000]
type = S
[State 1000, child]
type = Helper
trigger1 = Time = 3
stateno = 1001
[State 1000, go]
type = DestroySelf
trigger1 = Time = 9
[Statedef 1001]
type = S
[State 1001, move]
type = PosAdd
trigger1 = 1
x = 1
[State 1001, go]
type = DestroySelf
trigger1 = Time = 15
";
    let parent = "\
[Statedef -1]
[State -1, make]
type = Helper
trigger1 = RoundState = 2 && GameTime % 7 = 0
stateno = 1000
";
    let fight = Fight::new(&format!("{parent}{comes_and_goes}"), STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fighting", |state| {
        state.round.phase() == mugen_fight::RoundPhase::Fight
    });
    for _ in 0..20 {
        state.tick(&fight.data(), NOTHING);
    }
    let mut saved = state.clone();
    let mut first_run = Vec::new();
    for _ in 0..40 {
        state.tick(&fight.data(), NOTHING);
        first_run.push(state.clone());
    }
    assert!(
        first_run.iter().any(|state| state.players[FIRST_HELPER + 2].in_use),
        "helpers of helpers"
    );
    state.clone_from(&saved);
    for (tick, expected) in first_run.iter().enumerate() {
        state.tick(&fight.data(), NOTHING);
        assert_eq!(&state, expected, "tick {tick}");
    }
    saved.clone_from(&state);
    assert_eq!(saved, state);
}

/// `LifeSet` of 0 from a helper's own state code leaves it no life, a normal helper as a
/// `player` one: life is held within 0 and the most for every player. Follows Ikemen-GO.
#[test]
fn life_set_0_from_its_own_state_code_leaves_any_helper_no_life() {
    let sets = "\
[Statedef 1000]
type = S
ctrl = 0
[State 1000, none]
type = LifeSet
trigger1 = Time = 1
value = 0
";
    for helper_type in ["normal", "player"] {
        let made = helper(&format!("stateno = 1000\nhelpertype = {helper_type}"));
        let fight = Fight::new(&once(&made, sets), STANDS);
        let mut state = fight.start();
        until_made(&fight, &mut state);
        for _ in 0..3 {
            state.tick(&fight.data(), NOTHING);
        }
        assert!(state.players[FIRST_HELPER].in_use);
        assert_eq!(state.players[FIRST_HELPER].life(), 0, "a {helper_type} helper");
        assert_eq!(state.players[0].life(), 1000, "its root keeps its own");
    }
}

/// The tick of its own state on which a knocked-out player's state code writes its life.
const WRITES_LIFE_AT: i32 = 20;
/// The state of its own a hit knocks the first side's player or its helper out into.
const KNOCKED_OUT_INTO: i32 = 1100;

/// The second side's player, which hits once what stands on it, for all its life, and sends it
/// to its own [`KNOCKED_OUT_INTO`]. `fall` is more of the hit.
fn knocks_out_what_stands_on_it(fall: &str) -> String {
    format!(
        "\
[Statedef -1]
[State -1, attack]
type = ChangeState
trigger1 = RoundState = 2 && Var(0) = 0
value = 300
[State -1, through]
type = PlayerPush
trigger1 = 1
value = 0
[Statedef 300]
type = S
movetype = A
anim = 500
[State 300, once]
type = VarSet
trigger1 = Time = 0
v = 0
value = 1
[State 300, hit]
type = HitDef
trigger1 = Time = 2
attr = S, NA
damage = 9999
p2stateno = {KNOCKED_OUT_INTO}
p2getp1state = 0
{fall}
"
    )
}

/// [`KNOCKED_OUT_INTO`], being hit: it runs
/// `controller` on its [`WRITES_LIFE_AT`]th tick.
fn writes_life(controller: &str) -> String {
    format!(
        "\
[Statedef {KNOCKED_OUT_INTO}]
type = S
movetype = H
ctrl = 0
[State {KNOCKED_OUT_INTO}, write]
type = {controller}
trigger1 = Time = {WRITES_LIFE_AT}
"
    )
}

/// What the first side's player, or its normal helper made on the second side's player, is left
/// with once knocked out and its state code has written its life: its life and its `Alive`.
fn life_after_a_knockout(knocked_out: usize, controller: &str, fall: &str) -> (i32, i32) {
    let states = writes_life(controller);
    let first = if knocked_out == FIRST_HELPER {
        once(&helper("stateno = 1000\npostype = p2"), &format!("{COUNTS}{states}"))
    } else {
        let through = "[State -1, through]\ntype = PlayerPush\ntrigger1 = 1\nvalue = 0\n";
        format!("{}{states}", once(through, ""))
    };
    let fight = Fight::new(&first, &knocks_out_what_stands_on_it(fall));
    let mut state = fight.start();
    if knocked_out != FIRST_HELPER {
        // Standing on the second side's player, to be hit.
        fight.until(&mut state, PATIENCE, "fighting", |state| var(state, 0, 0) == 1);
        state.players[0].position = state.players[1].position;
    }
    fight.until(&mut state, PATIENCE, "knocked out", |state| {
        state.players[knocked_out].in_use && state.players[knocked_out].life() == 0
    });
    let player = &state.players[knocked_out];
    assert_eq!(player.cells[cell::ALIVE], 0, "knocked out");
    fight.until(&mut state, PATIENCE, "its life written", |state| {
        let player = &state.players[knocked_out];
        player.state_number() == KNOCKED_OUT_INTO && player.cells[cell::TIME] > WRITES_LIFE_AT
    });
    let player = &state.players[knocked_out];
    (player.life(), player.cells[cell::ALIVE])
}

/// The first side's root player, and its normal helper.
const KNOCKED_OUT: [usize; 2] = [0, FIRST_HELPER];

/// `LifeAdd` of nothing changes nothing, with or without `kill`: a knocked-out player stays at
/// none, a normal helper as a root player. Follows Ikemen-GO.
#[test]
fn life_add_of_nothing_leaves_a_knocked_out_player_at_none() {
    for knocked_out in KNOCKED_OUT {
        for kill in [0, 1] {
            assert_eq!(
                life_after_a_knockout(knocked_out, &format!("LifeAdd\nvalue = 0\nkill = {kill}"), ""),
                (0, 0),
                "slot {knocked_out}, kill = {kill}"
            );
        }
    }
}

/// `LifeAdd` that takes life gives a knocked-out player a point back without `kill`, and leaves
/// it at none with it; it stays knocked out either way. The same for a normal helper and a root
/// player. Follows Ikemen-GO, for characters not made for it.
#[test]
fn life_add_without_kill_gives_a_knocked_out_player_a_point_and_with_kill_none() {
    for knocked_out in KNOCKED_OUT {
        assert_eq!(
            life_after_a_knockout(knocked_out, "LifeAdd\nvalue = -10\nkill = 0", ""),
            (1, 0),
            "slot {knocked_out}, without kill"
        );
        assert_eq!(
            life_after_a_knockout(knocked_out, "LifeAdd\nvalue = -10\nkill = 1", ""),
            (0, 0),
            "slot {knocked_out}, with kill"
        );
    }
}

/// `HitFallDamage` takes the fall's damage as `LifeAdd` does, with `fall.kill`: a fall of no damage
/// changes nothing, and one of some damage gives a knocked-out player a point back unless
/// `fall.kill` says it can kill. The same for a normal helper and a root player. Follows
/// Ikemen-GO.
#[test]
fn hit_fall_damage_takes_life_as_life_add_does_with_fall_kill() {
    for knocked_out in KNOCKED_OUT {
        for (fall, life) in [
            ("fall.damage = 0", 0),
            ("fall.damage = 30\nfall.kill = 0", 1),
            ("fall.damage = 30\nfall.kill = 1", 0),
        ] {
            assert_eq!(
                life_after_a_knockout(knocked_out, "HitFallDamage", fall),
                (life, 0),
                "slot {knocked_out}, {fall}"
            );
        }
    }
}

/// A knocked-out normal helper whose life nothing writes stays at none.
#[test]
fn a_knocked_out_normal_helper_whose_life_nothing_writes_stays_at_none() {
    assert_eq!(life_after_a_knockout(FIRST_HELPER, "Null", ""), (0, 0));
}

/// The sound of a knockout, from the player's own sounds.
const KNOCK_OUT_SOUND: SoundId = SoundId::new(11, 0);
/// How long a knocked-out helper is watched after its knockout.
const AFTER_THE_KNOCKOUT: i32 = 30;

/// The first side's normal helper, made on the second side's player, whose own
/// [`KNOCKED_OUT_INTO`] gives it control on entering and counts its ticks there in `var(3)`.
/// `extra` is more of that state.
fn helper_knocked_out_into(extra: &str) -> String {
    let knocked_out_into = format!(
        "\
[Statedef {KNOCKED_OUT_INTO}]
type = S
movetype = H
ctrl = 1
[State {KNOCKED_OUT_INTO}, count]
type = VarAdd
trigger1 = 1
v = 3
value = 1
{extra}"
    );
    once(
        &helper("stateno = 1000\npostype = p2"),
        &format!("{COUNTS}{knocked_out_into}"),
    )
}

/// A hit for more than a normal helper's life takes it to none and knocks it out: `Alive` 0, no
/// control, and its knockout sound. It isn't destroyed and isn't sent anywhere: it stays in the
/// fight, in the state the hit sent it to, and goes on running it. Follows Ikemen-GO.
#[test]
fn a_hit_for_more_than_a_normal_helpers_life_knocks_it_out_where_it_is() {
    let fight = Fight::new(&helper_knocked_out_into(""), &knocks_out_what_stands_on_it(""));
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "knocked out", |state| {
        state.players[FIRST_HELPER].in_use && state.players[FIRST_HELPER].life() == 0
    });
    let helper = &state.players[FIRST_HELPER];
    assert_eq!(helper.cells[cell::ALIVE], 0);
    assert_eq!(
        helper.cells[cell::CONTROL],
        0,
        "its state gave it control and the knockout took it"
    );
    let from_first_helper = SoundSource::Player {
        player: PlayerInSlot {
            slot: FIRST_HELPER,
            id: state.players[FIRST_HELPER].id(),
        },
        offset: 0.0,
    };
    assert!(
        state
            .sounds
            .iter()
            .any(|sound| sound.source == from_first_helper && sound.sound == KNOCK_OUT_SOUND),
        "its knockout sound, from it"
    );
    let counted = var(&state, FIRST_HELPER, 3);
    for _ in 0..AFTER_THE_KNOCKOUT {
        state.tick(&fight.data(), NOTHING);
    }
    let helper = &state.players[FIRST_HELPER];
    assert!(helper.in_use, "not destroyed");
    assert_eq!(
        helper.state_number(),
        KNOCKED_OUT_INTO,
        "in the state the hit sent it to"
    );
    assert_eq!(var(&state, FIRST_HELPER, 3), counted + AFTER_THE_KNOCKOUT, "running it");
    assert_eq!((helper.life(), helper.cells[cell::ALIVE]), (0, 0));
    assert!(state.round.result().is_none(), "a helper's knockout wins nothing");
}

/// A normal helper whose states destroy it once it has no life left is destroyed by a hit for all
/// its life, whether they ask for `Life <= 0` or `Life <= 1`. Follows Ikemen-GO.
#[test]
fn a_normal_helper_that_checks_for_no_life_left_can_destroy_itself() {
    for check in ["Life <= 0", "Life <= 1"] {
        let destroys = format!("[State {KNOCKED_OUT_INTO}, gone]\ntype = DestroySelf\ntrigger1 = {check}\n");
        let fight = Fight::new(&helper_knocked_out_into(&destroys), &knocks_out_what_stands_on_it(""));
        let mut state = fight.start();
        until_made(&fight, &mut state);
        assert!(state.players[FIRST_HELPER].in_use, "{check}");
        fight.until(&mut state, PATIENCE, "destroyed", |state| {
            !state.players[FIRST_HELPER].in_use
        });
        assert_eq!(state.players[0].life(), 1000, "its root keeps its own: {check}");
    }
}

/// `LifeAdd` with `kill = 0` takes no more than all but a point of a normal helper's life, and it
/// stays standing. Follows Ikemen-GO, as the documentation says.
#[test]
fn life_add_without_kill_leaves_a_normal_helper_a_point() {
    let takes_all = "\
[Statedef 1000]
type = S
ctrl = 0
[State 1000, all]
type = LifeAdd
trigger1 = Time = 1
value = -5000
kill = 0
";
    let fight = Fight::new(&once(&helper("stateno = 1000"), takes_all), STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    for _ in 0..3 {
        state.tick(&fight.data(), NOTHING);
    }
    let helper = &state.players[FIRST_HELPER];
    assert!(helper.in_use);
    assert_eq!((helper.life(), helper.cells[cell::ALIVE]), (1, 1));
}

/// The first side's player attacks where it stands, once the fight is on: a guard costs
/// [`LAST_LIFE`], and `guard_kill` is more of the attack.
fn attacks_where_it_stands(guard_kill: &str) -> String {
    format!(
        "\
[Statedef -1]
[State -1, attack]
type = ChangeState
trigger1 = RoundState = 2 && Var(0) = 0
value = 300
[State -1, through]
type = PlayerPush
trigger1 = 1
value = 0
[Statedef 300]
type = S
movetype = A
anim = 500
[State 300, once]
type = VarSet
trigger1 = Time = 0
v = 0
value = 1
[State 300, hit]
type = HitDef
trigger1 = Time = 3
attr = S, NA
damage = 30, {LAST_LIFE}
guardflag = MA
{guard_kill}
"
    )
}

/// The second side's player makes a normal helper that reads its buttons, standing where the
/// first side's player stands and facing as it does.
const MAKES_A_HELPER_THAT_GUARDS: &str = "\
[Statedef -1]
[State -1, make]
type = Helper
trigger1 = !IsHelper && RoundState = 2 && NumHelper = 0
stateno = 0
postype = p2
keyctrl = 1
";

/// The fight once the second side's helper, held to [`LAST_LIFE`] and holding back, has taken
/// the first side's attack, whose `guard_kill` is more of it.
fn a_helper_guards_its_last_life(guard_kill: &str) -> FightState {
    let fight = Fight::new(&attacks_where_it_stands(guard_kill), MAKES_A_HELPER_THAT_GUARDS);
    let mut state = fight.start();
    // The helper faces as the first side's player it is made on, right: its back is left.
    let back = ButtonSet::EMPTY.with(PlayerButton::Left);
    for _ in 0..PATIENCE {
        let made = &mut state.players[FIRST_HELPER];
        // Watched from the tick after it is made, which starts it with all its life.
        let watched = made.in_use;
        if watched {
            made.cells[cell::LIFE] = LAST_LIFE;
        }
        state.tick(&fight.data(), [ButtonSet::EMPTY, back]);
        let made = &state.players[FIRST_HELPER];
        if watched && made.in_use && made.life() != LAST_LIFE {
            return state;
        }
    }
    panic!("the helper never took the attack");
}

/// A guard that would take the last of a normal helper's life is a hit that knocks it out when the
/// attack's `guard.kill` lets it, as for any player, whatever the hit's own `kill` says; and a
/// guard that leaves it a point when it doesn't. Its knockout wins its attacker's side nothing.
/// Follows Ikemen-GO.
#[test]
fn a_guard_that_would_take_a_normal_helpers_last_life_is_a_hit_when_guard_kill_allows() {
    // A hit of its own, with `kill = 0`, would leave it a point.
    let state = a_helper_guards_its_last_life("kill = 0\nguard.kill = 1");
    let made = &state.players[FIRST_HELPER];
    assert!(!made.get_hit.guarded, "a hit, not a guard");
    assert_eq!(made.state_number(), 5000, "the hit's state");
    assert_eq!((made.life(), made.cells[cell::ALIVE]), (0, 0), "knocked out");
    assert!(state.round.result().is_none(), "a helper's knockout wins nothing");

    let state = a_helper_guards_its_last_life("guard.kill = 0");
    let made = &state.players[FIRST_HELPER];
    assert!(made.get_hit.guarded, "a guard");
    assert_eq!((made.life(), made.cells[cell::ALIVE]), (1, 1), "a point left");
}

/// Not a helper's: `StageVar` reads the stage's `[Info]`, any case, as the state code that asks.
#[test]
fn stage_var_reads_the_stages_name_and_author() {
    let asks = once(
        "[State -1, ask]\ntype = VarSet\ntrigger1 = RoundState = 2 && Var(0) = 0\nv = 3\nvalue = (StageVar(info.author) = \"dirt\") + (StageVar(info.name) = \"Synthetic\") * 10 + (StageVar(info.displayname) != \"Synthetic\") * 100\n",
        "",
    );
    let fight = Fight::new(&asks, STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    assert_eq!(var(&state, 0, 3), 11);
}

/// `Const` reads the size a helper goes by: its parent's, with what its `size.*` replaced.
#[test]
fn const_reads_the_size_a_helper_goes_by() {
    let reads = "\
[Statedef 1000]
type = S
ctrl = 0
[State 1000, read]
type = VarSet
trigger1 = 1
v = 1
value = Const(size.ground.front) + Const(size.ground.back) * 100
";
    let asks = format!(
        "{}[State -1, own]\ntype = VarSet\ntrigger1 = 1\nv = 1\nvalue = Const(size.ground.front)\n",
        helper("stateno = 1000\nsize.ground.front = 37")
    );
    let fight = Fight::new(&once(&asks, reads), STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    assert_eq!(
        var(&state, FIRST_HELPER, 1),
        37 + 15 * 100,
        "its own front, its parent's back"
    );
    assert_eq!(var(&state, 0, 1), 16, "its parent's is its character's");
}

/// A helper's `size.shadowoffset`, `size.head.pos` and `size.mid.pos` are whole numbers.
#[test]
fn a_helpers_size_positions_are_whole_numbers() {
    let fight = Fight::new(
        &once(
            &helper("stateno = 1000\nsize.head.pos = 10.9, -20.9\nsize.mid.pos = 5.9, -6.9\nsize.shadowoffset = 7.9"),
            COUNTS,
        ),
        STANDS,
    );
    let mut state = fight.start();
    until_made(&fight, &mut state);
    let size = state.players[FIRST_HELPER].size;
    assert_eq!((size.head_position.x, size.head_position.y), (10.0, -20.0));
    assert_eq!((size.mid_position.x, size.mid_position.y), (5.0, -6.0));
    assert_eq!(size.shadow_offset, 7.0);
}

/// A helper standing 5 short of the other side's player, its body and that player's both 16 wide
/// in front: `extra` is more of its state.
fn beside_the_other_side(helper_type: &str, extra: &str) -> (Fight, FightState) {
    let stands_there =
        format!("[Statedef 1000]\ntype = S\nanim = 0\n[State 1000, stay]\ntype = Null\ntrigger1 = 0\n{extra}");
    let fight = Fight::new(
        &once(
            &helper(&format!("stateno = 1000\npos = 135, 0\n{helper_type}")),
            &stands_there,
        ),
        STANDS,
    );
    let mut state = fight.start();
    until_made(&fight, &mut state);
    (fight, state)
}

/// Where the other side's player stands at the start.
const SECOND_START_X: f64 = 70.0;
/// Where the helper is put, 135 in front of the first side's player at -70.
const HELPER_START_X: f64 = 65.0;
/// What each moves: two fronts of 16 less the 5 between them, split between the two.
const HALF_OVERLAP: f64 = (32.0 - 5.0) / 2.0;

/// A `player` helper pushes the other side's players as a root player does, on the tick it is
/// made: each moves half of what they overlap by.
#[test]
fn a_player_helper_pushes_the_other_side() {
    let (_, state) = beside_the_other_side("helpertype = player", "");
    assert_eq!(state.players[FIRST_HELPER].position.x, HELPER_START_X - HALF_OVERLAP);
    assert_eq!(state.players[1].position.x, SECOND_START_X + HALF_OVERLAP);
}

/// A normal helper pushes no one, unless `PlayerPush` says so on its tick.
#[test]
fn a_normal_helper_pushes_only_on_a_tick_its_player_push_says_so() {
    let (fight, mut state) = beside_the_other_side("", "");
    assert_eq!(
        state.players[1].position.x, SECOND_START_X,
        "a normal helper passes through"
    );
    assert_eq!(state.players[FIRST_HELPER].position.x, HELPER_START_X);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[1].position.x, SECOND_START_X);

    let pushes = "[State 1000, push]\ntype = PlayerPush\ntrigger1 = Time = 1\nvalue = 1\n";
    let (fight, mut state) = beside_the_other_side("", pushes);
    assert_eq!(state.players[1].position.x, SECOND_START_X, "not on its first tick");
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[1].position.x, SECOND_START_X + HALF_OVERLAP);
    assert_eq!(state.players[FIRST_HELPER].position.x, HELPER_START_X - HALF_OVERLAP);
}

/// A `player` helper that tells itself not to push passes through, and its own side's player
/// never pushes it.
#[test]
fn a_player_helper_without_player_push_and_its_own_side_pass_through() {
    let stops = "[State 1000, stop]\ntype = PlayerPush\ntrigger1 = 1\nvalue = 0\n";
    let (_, state) = beside_the_other_side("helpertype = player", stops);
    assert_eq!(state.players[1].position.x, SECOND_START_X);

    // Made on its parent, overlapping it all the way.
    let fight = Fight::new(
        &once(
            &helper("stateno = 1000\nhelpertype = player"),
            "[Statedef 1000]\ntype = S\nanim = 0\n",
        ),
        STANDS,
    );
    let mut state = fight.start();
    until_made(&fight, &mut state);
    assert_eq!(state.players[FIRST_HELPER].position.x, state.players[0].position.x);
}

/// A helper gone from the fight pushes no one, though its slot still holds what it was.
#[test]
fn a_helper_gone_from_its_slot_pushes_no_one() {
    let goes = "[State 1000, go]\ntype = DestroySelf\ntrigger1 = Time = 1\n";
    let (fight, mut state) = beside_the_other_side("helpertype = player", goes);
    assert_eq!(state.players[1].position.x, SECOND_START_X + HALF_OVERLAP);
    // Back to where it stood, beside where the helper was.
    state.players[1].position.x = SECOND_START_X;
    state.tick(&fight.data(), NOTHING);
    assert!(!state.players[FIRST_HELPER].in_use);
    assert_eq!(state.players[1].position.x, SECOND_START_X);
}

/// `postype = right` counts a helper's `pos` from the screen's right edge, and `postype = left`
/// from its left edge, as the camera shows them. Follows Ikemen-GO.
#[test]
fn a_helper_counts_its_pos_from_the_screens_edges() {
    const FROM_THE_EDGE: f64 = 60.0;
    let made = format!(
        "{}{}",
        helper(&format!(
            "stateno = 1000\nid = 1\npostype = right\npos = {}, 0",
            -FROM_THE_EDGE
        )),
        helper(&format!(
            "stateno = 1000\nid = 2\npostype = left\npos = {FROM_THE_EDGE}, 0"
        )),
    );
    let fight = Fight::new(&once(&made, COUNTS), STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    let camera_x = state.camera.position().x;
    let half_width = state.camera.half_width(GAME_WIDTH);
    let [right, left] = [FIRST_HELPER, FIRST_HELPER + 1].map(|slot| state.players[slot].position.x);
    assert_eq!(right, camera_x + half_width - FROM_THE_EDGE, "from the right edge");
    assert_eq!(left, camera_x - half_width + FROM_THE_EDGE, "from the left edge");
}

/// A helper that takes the next number of its root's `var(10)` in its own `var(1)` as its first
/// turn comes: the order helpers take their first turns in.
const TAKES_A_NUMBER: &str = "\
[State 1100, number]
type = VarSet
trigger1 = Time = 0
v = 1
value = Root, Var(10)
[State 1100, next]
type = ParentVarAdd
trigger1 = Time = 0
v = 10
value = 1
";

/// The slots of the helpers with `id`, in the order they were made.
fn helpers_of(state: &FightState, id: i32) -> Vec<usize> {
    let mut slots: Vec<usize> = state
        .players
        .in_use()
        .filter(|slot| state.players[*slot].helper.is_some_and(|helper| helper.id == id))
        .collect();
    slots.sort_unstable_by_key(|slot| state.players[*slot].cells[cell::ID]);
    slots
}

/// A helper made in the slot of one destroyed on the tick, before that one's turn came, waits for
/// its own turn as any made during the tick: after the others, in the order they were made.
/// Follows Ikemen-GO.
#[test]
fn a_helper_made_in_the_slot_of_one_destroyed_runs_in_its_own_turn() {
    // The first helper makes another, then attacks, so that it runs before its root; on the tick
    // `var(1)` of the root is 1 it goes and takes the other with it, whose turn is still to come.
    // The root, which runs next, makes two in their slots.
    let states = format!(
        "\
[Statedef -1]
[State -1, parent]
type = Helper
trigger1 = !IsHelper && RoundState = 2 && Var(0) = 0
stateno = 1000
id = 1
[State -1, made]
type = VarAdd
trigger1 = !IsHelper && RoundState = 2 && Var(0) < 6
v = 0
value = 1
[State -1, two]
type = Helper
trigger1 = !IsHelper && Var(0) = 5
stateno = 1100
id = 7
[State -1, two]
type = Helper
trigger1 = !IsHelper && Var(0) = 5
stateno = 1100
id = 7
[Statedef 1000]
type = S
movetype = A
ctrl = 0
[State 1000, child]
type = Helper
trigger1 = Time = 0
stateno = 1050
id = 2
[State 1000, both go]
type = DestroySelf
trigger1 = Root, Var(0) = 4
recursive = 1
[Statedef 1050]
type = S
ctrl = 0
[State 1050, 1]
type = Null
trigger1 = 0
[Statedef 1100]
type = S
ctrl = 0
{TAKES_A_NUMBER}"
    );
    let fight = Fight::new(&states, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "both helpers", |state| {
        state.players[FIRST_HELPER].in_use && state.players[FIRST_HELPER + 1].in_use
    });
    let mut before = state.clone();
    fight.until(&mut state, PATIENCE, "two made in their slots", |state| {
        helpers_of(state, 7).len() == 2
    });
    assert_eq!(
        helpers_of(&state, 7),
        [FIRST_HELPER, FIRST_HELPER + 1],
        "the slots freed"
    );
    assert!(helpers_of(&state, 1).is_empty() && helpers_of(&state, 2).is_empty());
    let turns: Vec<i32> = helpers_of(&state, 7).iter().map(|slot| var(&state, *slot, 1)).collect();
    assert_eq!(turns, [0, 1], "in the order they were made");
    // From a save of before the tick, into a copy that went on, the same.
    while before.tick < state.tick {
        before.tick(&fight.data(), NOTHING);
    }
    assert_eq!(before, state);
    assert_eq!(before.digest(), state.digest());
}

/// Helpers made by two players on one tick have `ID`s in the order their makers run: one that
/// attacks runs before one that doesn't, whatever their own `ID`s. Follows Ikemen-GO.
#[test]
fn a_helper_made_by_an_attacker_is_made_before_the_others() {
    let makes = |move_type: &str| {
        format!(
            "\
[Statedef -1]
[State -1, ready]
type = ChangeState
trigger1 = !IsHelper && RoundState = 2 && StateNo = 0
value = 800
[Statedef 800]
type = S
movetype = {move_type}
ctrl = 0
[State 800, make]
type = Helper
trigger1 = Time = 2
stateno = 1050
id = 7
[Statedef 1050]
type = S
"
        )
    };
    for (first, second) in [("I", "A"), ("A", "I"), ("I", "I")] {
        let fight = Fight::new(&makes(first), &makes(second));
        let mut state = fight.start();
        fight.until(&mut state, PATIENCE, "made", |state| helpers_of(state, 7).len() == 2);
        let makers: Vec<usize> = helpers_of(&state, 7)
            .iter()
            .map(|slot| state.players[*slot].side)
            .collect();
        let expected = if second == "A" { [1, 0] } else { [0, 1] };
        assert_eq!(makers, expected, "movetype {first} and {second}");
    }
}

/// A helper made by a helper on its first tick runs on that tick too, and so does the one it
/// makes as it goes, each in its own turn. Follows Ikemen-GO.
#[test]
fn helpers_that_each_make_the_next_and_go_all_run_on_one_tick() {
    let makes_the_next_and_goes = |state: i32| {
        format!(
            "\
[Statedef {state}]
type = S
ctrl = 0
[State {state}, next one]
type = Helper
trigger1 = 1
stateno = {}
id = 7
[State {state}, go]
type = DestroySelf
trigger1 = 1
",
            state + 1
        )
    };
    let chain = format!(
        "{}{}[Statedef 1102]\ntype = S\nctrl = 0\n",
        makes_the_next_and_goes(1100),
        makes_the_next_and_goes(1101)
    );
    let fight = Fight::new(&once(&helper("stateno = 1100\nid = 7"), &chain), STANDS);
    let mut state = fight.start();
    until_made(&fight, &mut state);
    let left = helpers_of(&state, 7);
    assert_eq!(left.len(), 1, "the last of three, on the tick the first was made");
    let last = &state.players[left[0]];
    assert_eq!(last.state_number(), 1102);
    assert_eq!(last.cells[cell::ID], FIRST_HELPER_ID + 2);
    assert_eq!(last.time(), 1, "it ran on that tick");
}

/// A helper made at `p2` by a player with no opponent, its only one lying knocked out, is placed
/// from the stage's middle and faces right, as an explod is. Follows Ikemen-GO, but that `pos`
/// still counts, our own rule.
#[test]
fn a_helper_at_p2_with_no_opponent_is_placed_from_the_stages_middle() {
    let makes = "\
[Statedef -1]
[State -1, make]
type = Helper
trigger1 = RoundState = 2 && Var(0) = 3
stateno = 1000
postype = p2
pos = 30, -20
[State -1, count]
type = VarAdd
trigger1 = RoundState = 2 && Var(0) < 4
v = 0
value = 1
[Statedef 1000]
type = A
[State 1000, 1]
type = Null
trigger1 = 0
";
    let lies_down = "\
[Statedef -1]
[State -1, down]
type = ChangeState
trigger1 = RoundState = 2 && StateNo = 0
value = 5150
[Statedef 5150]
type = L
[State 5150, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(makes, lies_down);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "made", |state| state.players[FIRST_HELPER].in_use);
    assert_eq!(state.players[0].opponent, None, "its only opponent lies knocked out");
    let made = &state.players[FIRST_HELPER];
    assert_eq!((made.position.x, made.position.y), (30.0, -20.0));
    assert!(!made.facing.is_left());
}
