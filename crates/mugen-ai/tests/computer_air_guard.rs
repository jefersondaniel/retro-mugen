//! Holding back in the air against an attack that can be guarded standing and not in the air,
//! and against one that can be guarded in the air and not standing: what the fight does, and
//! what the computer's reading of the attacker's files says a guard in the air does, on state
//! code written here. The two have to agree: the computer chooses to guard in the air by what
//! its reading says.
//!
//! Both characters are 320 wide in a game 320 wide, so their units are the game's. The attacker
//! strikes with `x`: a box from 10 to 40 in front of it, 40 to 50 above the floor, whose
//! `HitDef` comes on the tick after the button, so that the other sees it coming. The other
//! goes up with `y` into a state in the air that holds it there, free, 20 above the floor,
//! within reach of the box.

use mugen_ai::{CharacterBrief, ThreatMove};
use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_expressions::{cell, StateType};
use mugen_fight::{FightData, FightScreenDefinition, FightState};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_stages::StageDefinition;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

const GAME_WIDTH: u32 = 320;
const FULL_LIFE: i32 = 1000;
const ATTACK_DAMAGE: i32 = 50;
const GUARD_DAMAGE: i32 = 10;
/// Close enough for the attack to reach the other.
const FIRST_X: f64 = 30.0;
const SECOND_X: f64 = 70.0;
const STANDING: i32 = 0;
/// The attacker's attack, and the state in the air the other holds back in.
const ATTACKING: i32 = 200;
const UP_THERE: i32 = 600;
/// How high the other is held in the air, in game units.
const UP_BY: i32 = 20;

const CONSTANTS: &str = "\
[Data]
life = 1000
power = 3000
attack = 100
defence = 100
fall.defence_up = 50
liedown.time = 60
airjuggle = 15
[Size]
ground.back = 15
ground.front = 16
air.back = 12
air.front = 12
height = 60
[Velocity]
walk.fwd = 0
walk.back = 0
[Movement]
yaccel = .44
stand.friction = .85
crouch.friction = .82
";

/// The buttons both characters read, and the attacker's way into its attack.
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
name = \"holdback\"
command = /$B
time = 1
[Statedef -1]
[State -1, attack]
type = ChangeState
trigger1 = command = \"x\"
trigger1 = ctrl
value = 200
";

/// The attacker: standing, and its attack, guarded as `guard_flags` says.
fn attacker_states(guard_flags: &str) -> String {
    format!(
        "\
[Statedef 0]
type = S
movetype = I
physics = S
anim = 0
ctrl = 1
[State 0, 1]
type = Null
trigger1 = 0
[Statedef 200]
type = S
movetype = A
physics = S
anim = 200
ctrl = 0
[State 200, hit]
type = HitDef
trigger1 = Time = 1
attr = S, NA
damage = {ATTACK_DAMAGE}, {GUARD_DAMAGE}
hitflag = MAF
guardflag = {guard_flags}
pausetime = 0, 0
ground.velocity = 0
air.velocity = 0, 0
ground.hittime = 60
guard.velocity = 0
sparkno = -1
guard.sparkno = -1
[State 200, done]
type = ChangeState
trigger1 = Time = 3
value = 0
ctrl = 1
"
    )
}

/// The other: standing, up in the air with `y` and held there, free, and guarding, guarded and
/// hit where it is, which in the air is staying up there.
const HOLDER_STATES: &str = "\
[Statedef 0]
type = S
movetype = I
physics = S
anim = 0
ctrl = 1
[State 0, up]
type = ChangeState
trigger1 = command = \"y\"
value = 600
ctrl = 1
[Statedef 600]
type = A
movetype = I
physics = N
anim = 0
ctrl = 1
[State 600, up]
type = PosSet
trigger1 = Time = 0
y = -20
[State 600, still]
type = VelSet
trigger1 = 1
x = 0
y = 0
[Statedef 120]
type = U
movetype = I
physics = U
[State 120, in the air]
type = ChangeState
trigger1 = StateType = A
value = 132
[State 120, standing]
type = ChangeState
trigger1 = 1
value = 130
[Statedef 130]
type = S
movetype = I
physics = S
anim = 0
[State 130, 1]
type = Null
trigger1 = 0
[Statedef 132]
type = A
movetype = I
physics = N
anim = 0
[State 132, still]
type = VelSet
trigger1 = 1
x = 0
y = 0
[Statedef 154]
type = A
movetype = H
physics = N
anim = 0
[State 154, still]
type = VelSet
trigger1 = 1
x = 0
y = 0
[Statedef 5020]
type = A
movetype = H
physics = N
anim = 0
[State 5020, still]
type = VelSet
trigger1 = 1
x = 0
y = 0
";

const ACTIONS: &str = "\
[Begin Action 0]
Clsn2Default: 1
 Clsn2[0] = -16, -60, 16, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2Default: 1
 Clsn2[0] = -16, -60, 16, 0
Clsn1: 1
 Clsn1[0] = 10, -50, 40, -40
200,0, 0,0, -1
";

const STAGE: &str = "\
[Info]
name = a
[StageInfo]
localcoord = 320,240
zoffset = 200
autoturn = 1
[Camera]
boundleft = -1000
boundright = 1000
[PlayerInfo]
p1startx = -70
p2startx = 70
p1facing = 1
p2facing = -1
leftbound = -1000
rightbound = 1000
[Bound]
screenleft = 15
screenright = 15
";

/// A character of `states`, its moves catalogued as the computer reads them.
fn character(states: &str) -> CharacterData {
    let command_file = TextFile::parse(COMMANDS);
    let commands = CommandList::from_text(&command_file, mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    for file in [TextFile::parse(states), command_file] {
        let mut cursor = StateFileCursor::new(file, true);
        builder.advance(&mut cursor, usize::MAX).unwrap();
    }
    let constants = TextFile::parse(CONSTANTS);
    let mut character = CharacterData::new(
        Size::new(GAME_WIDTH, GAME_WIDTH * 3 / 4),
        CharacterSize::from_text(&constants, mugen_text::NO_LANGUAGE),
        PlayerConstants::from_text(&constants, GAME_WIDTH, mugen_text::NO_LANGUAGE).unwrap(),
        AnimationFile::from_text(&TextFile::parse(ACTIONS)),
        commands,
        builder.finish(),
        GAME_WIDTH,
    )
    .unwrap();
    character.catalog_moves(GAME_WIDTH);
    character
}

fn held(buttons: &[PlayerButton]) -> ButtonSet {
    buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button))
}

const X: &[PlayerButton] = &[PlayerButton::X];
const Y: &[PlayerButton] = &[PlayerButton::Y];
const NONE: &[PlayerButton] = &[];
/// Back, for the second player, who faces left.
const BACK: &[PlayerButton] = &[PlayerButton::Right];

/// What the attack, guarded as `guard_flags` says, takes off the other held up in the air
/// holding back: what a guard lets through, or what a hit takes.
fn taken_holding_back_in_the_air(guard_flags: &str) -> i32 {
    let stage = StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE);
    let fight_screen = FightScreenDefinition::from_text("fight.def", &TextFile::default());
    let (first, second) = (character(&attacker_states(guard_flags)), character(HOLDER_STATES));
    let data = || FightData::versus(&stage, &fight_screen, [&first, &second], Size::new(GAME_WIDTH, 240));
    let mut state = FightState::new(data(), Random::new(1), 99);
    state.skip_intro();
    let tick = |state: &mut FightState, first: &[PlayerButton], second: &[PlayerButton]| {
        state.tick(&data(), [held(first), held(second)]);
    };
    for _ in 0..3 {
        tick(&mut state, NONE, NONE);
    }
    state.players[0].position.x = FIRST_X;
    state.players[1].position.x = SECOND_X;
    assert_eq!(state.players[0].state_number(), STANDING);
    tick(&mut state, NONE, Y);
    tick(&mut state, NONE, BACK);
    assert_eq!(state.players[1].state_number(), UP_THERE);
    assert_eq!(state.players[1].position.y, -UP_BY as f64);
    tick(&mut state, X, BACK);
    assert_eq!(state.players[0].state_number(), ATTACKING);
    tick(&mut state, NONE, BACK);
    tick(&mut state, NONE, BACK);
    assert_eq!(state.players[1].state_type(), StateType::Air, "it stayed up there");
    FULL_LIFE - state.players[1].cells[cell::LIFE]
}

/// The attack, guarded as `guard_flags` says, as the computer reads it from the attacker's
/// files.
fn read_as(guard_flags: &str) -> ThreatMove {
    let attacker = character(&attacker_states(guard_flags));
    let brief = CharacterBrief::of(&attacker.moves);
    *brief
        .strike
        .known()
        .iter()
        .find(|threat| threat.state == ATTACKING)
        .expect("the attack is read as a strike")
}

#[test]
fn holding_back_in_the_air_against_what_is_guarded_only_standing_is_hit_and_is_read_so() {
    // High and low: standing and crouching, not in the air.
    assert_eq!(taken_holding_back_in_the_air("HL"), ATTACK_DAMAGE, "the fight hits it");
    let read = read_as("HL");
    assert!(read.stopped_standing, "a standing guard stops it");
    assert!(
        !read.stopped_in_the_air,
        "and one in the air doesn't, as the fight has it"
    );
}

#[test]
fn holding_back_in_the_air_against_what_is_guarded_only_in_the_air_is_guarded_and_is_read_so() {
    assert_eq!(taken_holding_back_in_the_air("A"), GUARD_DAMAGE, "the fight guards it");
    let read = read_as("A");
    assert!(!read.stopped_standing, "a standing guard doesn't stop it");
    assert!(read.stopped_in_the_air, "and one in the air does, as the fight has it");
}
