//! A rehearsal finds the modes of a character: a flight that held directions steer, and a
//! transformation kept in a variable. A pose that changes nothing, and a counter, are no mode.
//! A computer player that plays the flier flies at an opponent nothing reaches from the floor,
//! and allocates nothing in its ticks while it does; it strikes from the flight with less power
//! than the strike takes, as the strike comes out all the same. The characters are written here.

#[path = "../../mugen-fight/tests/support/counting_allocator.rs"]
mod counting_allocator;
#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{
    rehearse_moves, CharacterBriefs, ComputerSeats, Policy, Rehearsal, MODE_PLAYER_TICKS, REHEARSAL_PLAYER_TICKS,
};
use mugen_characters::{CharacterData, ModeEnding, ModeSign, MoveMode, MODE_SCALE_WHOLE};
use mugen_fight::{FightState, HIGHEST_AI_LEVEL, PERSON_AI_LEVEL};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

use counting_allocator::allocations;
use synthetic_fight::{character_with, Fight, GAME_WIDTH};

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

/// The buttons, the held directions, and a punch made standing free.
const COMMANDS: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Command]
name = \"y\"
command = y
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
";

const PUNCH_COMMAND: &str = "\
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
";

const PUNCH: &str = "\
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
damage = 40
guardflag = MA
pausetime = 0,0
ground.hittime = 5
[State 200, end]
type = ChangeState
trigger1 = Time = 12
value = 0
ctrl = 1
";

/// One button takes off, and the same lands; another strikes, only from the flight.
const FLIGHT_COMMANDS: &str = "\
[State -1, strike from the flight]
type = ChangeState
value = 920
triggerall = command = \"x\"
trigger1 = stateno = 910
[State -1, land]
type = ChangeState
value = 930
triggerall = command = \"y\"
trigger1 = stateno = 910
[State -1, take off]
type = ChangeState
value = 900
triggerall = command = \"y\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// Ten ticks of rising at 4 a tick, then a state it stays in with no control, where each held
/// direction moves it and nothing held leaves it where it is.
const FLIGHT: &str = "\
[Statedef 900]
type = A
movetype = I
physics = N
ctrl = 0
anim = 0
velset = 0,-4
[State 900, up there]
type = ChangeState
trigger1 = Time = 10
value = 910
[Statedef 910]
type = A
movetype = I
physics = N
ctrl = 0
anim = 0
velset = 0,0
[State 910, still]
type = VelSet
trigger1 = 1
x = 0
y = 0
[State 910, forward]
type = VelSet
trigger1 = command = \"holdfwd\"
x = 3
[State 910, back]
type = VelSet
trigger1 = command = \"holdback\"
x = -3
[State 910, up]
type = VelSet
trigger1 = command = \"holdup\"
y = -2
[State 910, down]
type = VelSet
trigger1 = command = \"holddown\"
trigger1 = Pos Y < -8
y = 2
[Statedef 920]
type = A
movetype = A
physics = N
ctrl = 0
anim = 200
velset = 0,0
[State 920, hit]
type = HitDef
trigger1 = Time = 0
attr = A, NA
damage = 25
guardflag = HA
pausetime = 0,0
ground.hittime = 5
[State 920, back to the flight]
type = ChangeState
trigger1 = Time = 12
value = 910
[Statedef 930]
type = A
movetype = I
physics = N
ctrl = 0
anim = 0
velset = 0,8
[State 930, floor]
type = PosSet
trigger1 = Pos Y >= 0
y = 0
[State 930, landed]
type = ChangeState
trigger1 = Pos Y >= 0
value = 0
ctrl = 1
";

/// A button that transforms: from then on a variable holds 1, and its hits take twice as much.
const TRANSFORM_COMMANDS: &str = "\
[State -1, transform]
type = ChangeState
value = 800
triggerall = command = \"y\"
trigger1 = statetype = S
trigger1 = ctrl
trigger1 = var(3) = 0
";

const TRANSFORM: &str = "\
[Statedef 800]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
[State 800, changed]
type = VarSet
trigger1 = Time = 0
v = 3
value = 1
[State 800, end]
type = ChangeState
trigger1 = Time = 8
value = 0
ctrl = 1
[Statedef -2]
[State -2, stronger]
type = AttackMulSet
trigger1 = var(3) = 1
value = 2
";

/// A button that strikes a pose it stays in, where nothing is different.
const POSE_COMMANDS: &str = "\
[State -1, pose]
type = ChangeState
value = 700
triggerall = command = \"y\"
trigger1 = statetype = S
trigger1 = ctrl
";

const POSE: &str = "\
[Statedef 700]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
[State 700, nothing]
type = Null
trigger1 = 0
";

/// A button that counts how often it was pressed, and changes nothing else.
const COUNTER: &str = "\
[Statedef 800]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
[State 800, counted]
type = VarAdd
trigger1 = Time = 0
v = 3
value = 1
[State 800, end]
type = ChangeState
trigger1 = Time = 8
value = 0
ctrl = 1
";

fn rehearsed(move_commands: &[&str], states: &[&str]) -> CharacterData {
    let commands = format!("{COMMANDS}{}", move_commands.concat());
    let mut character = character_with(&commands, &states.concat(), ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    rehearse_moves(&mut character, GAME_WIDTH);
    character
}

fn flier() -> CharacterData {
    rehearsed(&[FLIGHT_COMMANDS, PUNCH_COMMAND], &[PUNCH, FLIGHT])
}

/// What the strike from the flight takes of its player's power on entering its state. Nothing
/// asks for that power to strike: with less, the strike comes out all the same and leaves the
/// bar empty.
const STRIKE_TAKES_POWER: &str = "poweradd = -100\n";

/// The flier, whose strike from the flight takes power.
fn flier_whose_strike_takes_power() -> CharacterData {
    let strike = "[Statedef 920]\ntype = A\n";
    assert!(FLIGHT.contains(strike));
    let flight = FLIGHT.replace(strike, &format!("{strike}{STRIKE_TAKES_POWER}"));
    rehearsed(&[FLIGHT_COMMANDS, PUNCH_COMMAND], &[PUNCH, &flight])
}

/// The place in the catalog of the move that leads to `state`.
fn move_to(character: &CharacterData, state: i32) -> u16 {
    let moves = character.moves.moves();
    moves
        .iter()
        .position(|profile| profile.state == state)
        .expect("a move to the state") as u16
}

fn only_mode(character: &CharacterData) -> &MoveMode {
    let modes = character.moves.modes();
    assert_eq!(modes.len(), 1, "{modes:?}");
    &modes[0]
}

#[test]
fn a_flight_is_found_with_how_it_is_steered_what_comes_out_in_it_and_how_it_is_left() {
    let character = flier();
    let mode = only_mode(&character);
    assert_eq!(mode.sign, ModeSign::of_state(910));
    assert_eq!(mode.entered_by, move_to(&character, 900));
    assert_eq!(mode.enter_ticks, 10);
    assert!(mode.airborne && !mode.control);
    // Ten ticks of rising at 4, from the floor.
    assert_eq!((mode.height, mode.rise), (40, 40));
    assert_eq!(mode.power_spent, 0);
    assert_eq!(mode.power_drain, 0);
    // Each direction, in sixteenths of a unit a tick.
    let steering = mode.steering;
    assert_eq!((steering.forward, steering.back), (48, 48));
    assert_eq!((steering.up, steering.down), (32, 32));
    assert_eq!(steering.sinks, 0);
    assert!(
        matches!(mode.ending, ModeEnding::Outlasts { ticks } if ticks >= 120),
        "{:?}",
        mode.ending
    );
    // The strike comes out only there, and stays in the flight; landing leaves it.
    let strike = move_to(&character, 920);
    let land = move_to(&character, 930);
    let kept = |index: u16| mode.moves.iter().find(|kept| kept.move_index == index).expect("kept");
    assert!(kept(strike).unlocked && !kept(strike).leaves);
    let seen = kept(strike).seen.expect("what it hit with was seen");
    assert_eq!(seen.first_hostile_tick(), Some(4));
    assert!(kept(land).leaves);
    assert_eq!(mode.left_by, Some(land));
    assert!(mode.leave_ticks > 0);
    assert!(!mode.has_move(move_to(&character, 200)), "the punch asks to stand");
    // The catalog says what the planner asks of it.
    let catalog = &character.moves;
    assert!(catalog.is_made_only_in_a_mode(strike));
    assert!(!catalog.is_made_only_in_a_mode(move_to(&character, 200)));
    assert_eq!(catalog.mode_seen_in_state(910), Some(0));
    assert_eq!(catalog.mode_seen_in_state(0), None);
    assert_eq!(catalog.mode_shown(910, &[], &[]), Some(0));
    let counters = catalog.measurements().counters;
    assert_eq!(counters.mode_candidates, 1);
    assert!(counters.finished);
    assert!(counters.mode_player_ticks <= MODE_PLAYER_TICKS);
    assert!(counters.player_ticks <= REHEARSAL_PLAYER_TICKS + MODE_PLAYER_TICKS);
}

#[test]
fn a_transformation_is_found_by_its_variable_and_what_a_hit_takes_in_it() {
    let character = rehearsed(&[TRANSFORM_COMMANDS, PUNCH_COMMAND], &[PUNCH, TRANSFORM]);
    let mode = only_mode(&character);
    assert_eq!(mode.sign, ModeSign::Variable { index: 3, plain: 0 });
    assert_eq!(mode.entered_by, move_to(&character, 800));
    assert!(mode.control && !mode.airborne);
    assert_eq!(mode.attack_scale, 2 * MODE_SCALE_WHOLE);
    assert_eq!(mode.defence_scale, MODE_SCALE_WHOLE);
    assert_eq!(
        mode.damage_scale,
        Some(2 * MODE_SCALE_WHOLE),
        "the punch took 80 for 40"
    );
    assert_eq!(mode.damage_in_it(), 2 * MODE_SCALE_WHOLE);
    assert!(!mode.sign.replaces_moves());
    let catalog = &character.moves;
    let mut variables = [0; 8];
    assert_eq!(catalog.mode_shown(0, &variables, &[]), None);
    variables[3] = 1;
    assert_eq!(catalog.mode_shown(0, &variables, &[]), Some(0));
    assert_eq!(catalog.mode_seen_in_state(0), None, "nobody else is shown a variable");
}

#[test]
fn a_pose_and_a_counter_are_no_mode() {
    let pose = rehearsed(&[POSE_COMMANDS, PUNCH_COMMAND], &[PUNCH, POSE]);
    assert!(pose.moves.modes().is_empty(), "{:?}", pose.moves.modes());
    assert_eq!(
        pose.moves.measurements().counters.mode_candidates,
        1,
        "it was looked into"
    );
    // The same button as the transformation, with no condition on the variable.
    let counts = TRANSFORM_COMMANDS.replace("trigger1 = var(3) = 0\n", "");
    let counter = rehearsed(&[counts.as_str(), PUNCH_COMMAND], &[PUNCH, COUNTER]);
    assert!(counter.moves.modes().is_empty(), "{:?}", counter.moves.modes());
}

#[test]
fn a_character_with_no_mode_is_looked_into_for_none() {
    let character = rehearsed(&[PUNCH_COMMAND], &[PUNCH]);
    assert!(character.moves.modes().is_empty());
    assert_eq!(character.moves.measurements().counters.mode_candidates, 0);
}

#[test]
fn modes_measure_the_same_however_the_rehearsal_is_cut_into_runs() {
    let commands = format!("{COMMANDS}{FLIGHT_COMMANDS}{PUNCH_COMMAND}");
    let mut character = character_with(&commands, &[PUNCH, FLIGHT].concat(), ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    let in_runs_of = |ticks: u32| {
        let mut rehearsal = Rehearsal::new(&character, GAME_WIDTH);
        while !rehearsal.advance(&character, ticks) {}
        rehearsal.into_measurements()
    };
    let whole = in_runs_of(u32::MAX);
    assert_eq!(whole.modes.len(), 1);
    for ticks in [1, 7, 100] {
        let sliced = in_runs_of(ticks);
        assert_eq!(sliced.digest(), whole.digest(), "in runs of {ticks}");
        assert_eq!(sliced, whole);
    }
}

/// How long the computer is given to get at an opponent that flies.
const CHASE_TICKS: usize = 1_500;
/// When the opponent takes off, and until when it then holds up: long enough to be over
/// anything made from the floor.
const TAKE_OFF_TICK: usize = 20;
const CLIMB_UNTIL_TICK: usize = 70;
const ROUND_TIME: i32 = 99;
const SEED: i32 = 1;
const FLIGHT_STATE: i32 = 910;

/// What the computer at the hardest level, playing a flier, comes to against a person who takes
/// off and climbs out of reach of the floor: the life the person has left, for how many ticks
/// the computer was in its flight, and how many allocations the ticks made.
fn chase_of_a_flier(ignores_modes: bool) -> (i32, usize, usize) {
    chase_by(flier(), ignores_modes)
}

/// The same chase, the computer playing `chaser`.
fn chase_by(chaser: CharacterData, ignores_modes: bool) -> (i32, usize, usize) {
    let fight = Fight {
        first: chaser,
        second: flier(),
        ..Fight::new(PUNCH, PUNCH)
    };
    let data = fight.data().with_ai_levels([HIGHEST_AI_LEVEL, PERSON_AI_LEVEL]);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    computers.set_ignores_modes(0, ignores_modes);
    let mut flying = 0;
    let before = allocations();
    for tick in 0..CHASE_TICKS {
        let theirs = match tick {
            TAKE_OFF_TICK => ButtonSet::EMPTY.with(PlayerButton::Y),
            tick if tick > TAKE_OFF_TICK && tick < CLIMB_UNTIL_TICK => ButtonSet::EMPTY.with(PlayerButton::Up),
            _ => ButtonSet::EMPTY,
        };
        state.tick_with(&data, [ButtonSet::EMPTY, theirs], &mut computers.lent(&briefs));
        flying += (state.players.roots()[0].state_number() == FLIGHT_STATE) as usize;
    }
    (state.players.roots()[1].life(), flying, allocations() - before)
}

#[test]
fn the_computer_flies_at_an_opponent_nothing_reaches_from_the_floor_unless_it_ignores_modes() {
    let (life_left, flying, allocated) = chase_of_a_flier(false);
    assert!(flying > 0, "it never flew");
    assert_eq!(
        allocated, 0,
        "planning with a mode and steering in one allocate nothing"
    );
    assert!(
        life_left < 1000,
        "it never hit the flier: {life_left} left after {flying} ticks flying"
    );
    let (life_left, flying, _) = chase_of_a_flier(true);
    assert_eq!((life_left, flying), (1000, 0), "playing as if it had no flight");
}

#[test]
fn the_computer_strikes_from_its_flight_with_power_short_of_what_the_strike_takes() {
    let chaser = flier_whose_strike_takes_power();
    let strike = move_to(&chaser, 920);
    assert_eq!(chaser.moves.moves()[strike as usize].power_cost, 100);
    // A fight begins with no power: the first strike takes more than there is.
    let (life_left, flying, allocated) = chase_by(chaser, false);
    assert!(flying > 0, "it never flew");
    assert_eq!(allocated, 0);
    assert!(
        life_left < 1000,
        "it never struck from the flight: {life_left} left after {flying} ticks flying"
    );
}
