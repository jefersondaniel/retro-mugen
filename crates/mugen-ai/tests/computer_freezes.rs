//! What a computer player is shown of a pause that freezes the fight, `Pause` or `SuperPause`,
//! and what that does to its punch, on characters written here. It is shown that the fight is
//! frozen and whether its own player is held: the player whose pause it is moves in it for the
//! ticks its controller says, and is held after. Its buttons don't go in while it is held: one
//! pressed then is pressed again once the freeze is over, and its punch comes out; and a press
//! that went nowhere in a freeze is never taken for a punch that doesn't come out.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{rehearse_moves, CharacterBriefs, ComputerSeats, Freeze, Policy, Sight};
use mugen_characters::CharacterData;
use mugen_expressions::cell;
use mugen_fight::{FightData, FightState, HIGHEST_AI_LEVEL, PERSON_AI_LEVEL};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

use synthetic_fight::{character_with, Fight, GAME_WIDTH, NOTHING};

/// How long each pause here lasts, and for how long of it its player moves.
const PAUSE_TICKS: usize = 10;
const MOVE_TICKS: usize = 4;
/// Longer than anything here takes to start.
const PATIENCE: usize = 600;
const ROUND_TIME: i32 = 99;
const SEED: i32 = 7;
/// The player that makes the pause.
const PAUSER: usize = 0;

/// A player that makes the pause `controller` once, as soon as the round is fought, lasting
/// [`PAUSE_TICKS`] and moving in it for [`MOVE_TICKS`]. Its states count its ticks of moving.
fn pausing(controller: &str) -> String {
    format!(
        "\
[Statedef -1]
[State -1, pause]
type = {controller}
trigger1 = RoundState = 2 && Var(0) = 0
time = {PAUSE_TICKS}
movetime = {MOVE_TICKS}
anim = -1
sound = -1
[State -1, once]
type = VarSet
trigger1 = RoundState = 2 && Var(0) = 0
var(0) = 1
"
    )
}

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

/// What the computer player of the root player in `slot` would be shown on the next tick.
fn shown_to(state: &FightState, computers: &ComputerSeats, data: &FightData, slot: usize) -> Sight {
    let seat = computers
        .seats()
        .iter()
        .find(|seat| seat.slot as usize == slot)
        .expect("a computer plays it");
    seat.sees(state, data)
}

/// What each player's computer is shown of a pause made by the first with `controller`, tick by
/// tick, from the tick before it is in force to the tick after it is over.
fn freezes_shown(controller: &str) -> [Vec<Freeze>; 2] {
    let fight = Fight::new(&pausing(controller), STANDS);
    let data = fight.data().with_ai_levels([HIGHEST_AI_LEVEL; 2]);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let paused = |state: &FightState| state.players[PAUSER].cells[cell::FIRST_VARIABLE] == 1;
    for _ in 0..PATIENCE {
        if paused(&state) {
            break;
        }
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
    }
    assert!(paused(&state), "it paused");
    let mut shown = [Vec::new(), Vec::new()];
    for _ in 0..PAUSE_TICKS + 2 {
        for (slot, shown) in shown.iter_mut().enumerate() {
            shown.push(shown_to(&state, &computers, &data, slot).freeze);
        }
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
    }
    shown
}

/// What a pause of either kind is seen as: nothing on the tick it is made, then frozen for
/// [`PAUSE_TICKS`], the player whose pause it is moving for [`MOVE_TICKS`] of them and held
/// for the rest, and the other held throughout; nothing once it is over.
fn expected() -> [Vec<Freeze>; 2] {
    let around = |during: Vec<Freeze>| [vec![Freeze::None], during, vec![Freeze::None]].concat();
    let pauser = [
        vec![Freeze::LetMove; MOVE_TICKS],
        vec![Freeze::Held; PAUSE_TICKS - MOVE_TICKS],
    ]
    .concat();
    [around(pauser), around(vec![Freeze::Held; PAUSE_TICKS])]
}

#[test]
fn a_super_pause_is_seen_frozen_and_holding_whoever_it_does_not_let_move() {
    assert_eq!(freezes_shown("SuperPause"), expected());
}

#[test]
fn a_pause_is_seen_frozen_and_holding_whoever_it_does_not_let_move() {
    assert_eq!(freezes_shown("Pause"), expected());
}

/// A body standing, and a punch that reaches forward on its fifth tick for three.
const ACTIONS: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 50, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
";

/// One button, the held directions, and the punch it makes standing free.
const COMMANDS: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Command]
name = \"holdfwd\"
command = /$F
time = 1
[Command]
name = \"holdback\"
command = /$B
time = 1
[Command]
name = \"holdup\"
command = /$U
time = 1
[Command]
name = \"holddown\"
command = /$D
time = 1
[Statedef -1]
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
";

const PUNCH: i32 = 200;
/// The punching computer's slot, against a person who presses nothing.
const COMPUTER: usize = 0;

/// The punch in its state, over in twelve ticks; and where a jump would begin, which ends at
/// once: nobody here leaves the floor.
const PUNCH_STATES: &str = "\
[Statedef 200]
type = S
movetype = A
physics = S
ctrl = 0
anim = 200
[State 200, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 10
guardflag = MA
pausetime = 0,0
ground.hittime = 5
[State 200, end]
type = ChangeState
trigger1 = Time = 12
value = 0
ctrl = 1
[Statedef 40]
type = S
physics = S
ctrl = 1
[State 40, back down]
type = ChangeState
trigger1 = Time = 0
value = 0
ctrl = 1
";

/// How often the opponent freezes the fight, holding everyone, itself among them, and for how
/// long: often enough that some of the computer's presses fall in a freeze before it can see
/// it, and long enough that it sees some.
const FREEZE_EVERY: usize = 47;
const FREEZE_TICKS: usize = 25;

fn freezing_every_so_often() -> String {
    format!(
        "\
[Statedef -1]
[State -1, freeze]
type = SuperPause
trigger1 = RoundState = 2 && GameTime % {FREEZE_EVERY} = 0
time = {FREEZE_TICKS}
anim = -1
sound = -1
darken = 0
"
    )
}

fn puncher() -> CharacterData {
    let mut character = character_with(COMMANDS, PUNCH_STATES, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    rehearse_moves(&mut character, GAME_WIDTH);
    character
}

/// The place in the catalog of the punch.
fn the_punch(character: &CharacterData) -> u16 {
    let moves = character.moves.moves();
    moves
        .iter()
        .position(|profile| profile.state == PUNCH)
        .expect("a move to the punch") as u16
}

/// How long the computer fights.
const FIGHT_TICKS: usize = 1500;
/// Where the two stand, near enough for the punch.
const STANDING_AT: [f64; 2] = [-25.0, 25.0];
/// How soon after a freeze is over its punch is looked for, in ticks: the hardest level's
/// delay, a decision and a press, and the look for its state.
const COMES_OUT_WITHIN: usize = 30;

#[test]
fn a_press_in_a_freeze_is_pressed_again_after_it_and_never_taken_for_a_punch_that_does_not_come_out() {
    let fight = Fight {
        first: puncher(),
        ..Fight::new(STANDS, &freezing_every_so_often())
    };
    let punch = the_punch(&fight.first);
    let data = fight.data().with_ai_levels([HIGHEST_AI_LEVEL, PERSON_AI_LEVEL]);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    // Whether the computer's player was held by a freeze on each tick, whether its button was
    // held then, and whether it was in its punch.
    let mut held = Vec::new();
    let mut pressed = Vec::new();
    let mut punching = Vec::new();
    for _ in 0..FIGHT_TICKS {
        for (root, x) in state.players.roots_mut().iter_mut().zip(STANDING_AT) {
            root.position.x = x;
        }
        state.tick_with(&data, [ButtonSet::EMPTY; 2], &mut computers.lent(&briefs));
        held.push(shown_to(&state, &computers, &data, COMPUTER).freeze.holds_its_player());
        pressed.push(state.input.players[COMPUTER].held.contains(PlayerButton::X));
        punching.push(state.players[COMPUTER].cells[cell::STATE_NUMBER] == PUNCH);
    }
    // The freezes in which its button was held, and whether the punch came out after each.
    let mut pressed_in_a_freeze = 0;
    let mut came_out_after = 0;
    let mut tick = 0;
    while tick < FIGHT_TICKS {
        if !held[tick] {
            tick += 1;
            continue;
        }
        let begun = tick;
        while tick < FIGHT_TICKS && held[tick] {
            tick += 1;
        }
        if (begun..tick).any(|during| pressed[during]) && !punching[begun] {
            pressed_in_a_freeze += 1;
            let after = &punching[tick..(tick + COMES_OUT_WITHIN).min(FIGHT_TICKS)];
            came_out_after += after.iter().any(|punching| *punching) as usize;
        }
    }
    assert!(pressed_in_a_freeze > 0, "its button was held in some freeze");
    assert_eq!(came_out_after, pressed_in_a_freeze, "the punch came out after each");
    let computer = computers.player(COMPUTER).expect("a computer plays the first side");
    let tried = computer.experience_of(punch);
    assert!(tried.accepted > 0, "it punched");
    assert_eq!(
        tried.attempted, tried.accepted,
        "no press in a freeze is taken for a punch that didn't come out"
    );
}
