//! What running a character's states does, on state code written here for each rule.

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_expressions::{cell, MoveType};
use mugen_fight::{
    Facing, FightData, FightScreenDefinition, FightSoundChannel, FightSoundFile, FightState, MoveTimes, PauseKind,
    PlayerInSlot, RoundPhase, StoppedSounds,
};
use mugen_geometry::{GameVector, Size};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_sounds::SoundId;
use mugen_stages::StageDefinition;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

/// The width of the game these fights are in.
const GAME_WIDTH: u32 = 320;
/// How near a value worked out from the constants, which are single precision, has to be.
const SINGLE_PRECISION: f64 = 1e-5;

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
walk.fwd = 2.4
walk.back = -2.2
jump.neu = 0, -8.4
[Movement]
airjump.num = 1
airjump.height = 35
yaccel = .44
stand.friction = .85
crouch.friction = .82
";

const COMMANDS: &str = "\
[Command]
name = \"holdfwd\"
command = /$F
[Command]
name = \"holddown\"
command = /$D
[Command]
name = \"buffered\"
command = x
buffer.time = 3
";

const ACTIONS: &str = "\
[Begin Action 0]
Clsn2Default: 1
 Clsn2[0] = -16, -60, 16, 0
0,0, 0,0, 4
[Begin Action 5]
5,0, 0,0, 3
[Begin Action 6]
6,0, 0,0, 3
[Begin Action 7]
7,0, 0,0, 2
7,1, 0,0, 3
[Begin Action 8]
8,0, 0,0, -1
[Begin Action 47]
47,0, 0,0, 3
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
tension = 60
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

/// What every test starts from: a state 0 and what a jump lands in.
const COMMON: &str = "\
[Statedef 0]
type = S
physics = S
[State 0, 1]
type = Null
trigger1 = 0
[Statedef 52]
type = S
physics = S
ctrl = 0
anim = 47
[State 52, 1]
type = VelSet
trigger1 = Time = 0
y = 0
[State 52, 2]
type = PosSet
trigger1 = Time = 0
y = 0
";

struct Fight {
    stage: StageDefinition,
    fight_screen: FightScreenDefinition,
    first: CharacterData,
    second: CharacterData,
}

fn character(states: &str, local_width: u32) -> CharacterData {
    character_commanded_by(COMMANDS, states, local_width)
}

/// A character of `states` whose `.cmd` is `commands`.
fn character_commanded_by(commands: &str, states: &str, local_width: u32) -> CharacterData {
    let commands = CommandList::from_text(&TextFile::parse(commands), mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    for file in [states, COMMON] {
        let mut cursor = StateFileCursor::new(TextFile::parse(file), true);
        builder.advance(&mut cursor, usize::MAX).unwrap();
    }
    let constants = TextFile::parse(CONSTANTS);
    CharacterData::new(
        Size::new(local_width, 240),
        CharacterSize::from_text(&constants, mugen_text::NO_LANGUAGE),
        PlayerConstants::from_text(&constants, local_width, mugen_text::NO_LANGUAGE).unwrap(),
        AnimationFile::from_text(&TextFile::parse(ACTIONS)),
        commands,
        builder.finish(),
        GAME_WIDTH,
    )
    .unwrap()
}

impl Fight {
    fn new(states: &str) -> Self {
        Self::of_size(states, 320)
    }

    fn of_size(states: &str, local_width: u32) -> Self {
        Self::between(
            character(states, local_width),
            character("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n", local_width),
        )
    }

    fn between(first: CharacterData, second: CharacterData) -> Self {
        Self {
            stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(FIGHT_SCREEN)),
            first,
            second,
        }
    }

    fn data(&self) -> FightData<'_> {
        FightData::versus(
            &self.stage,
            &self.fight_screen,
            [&self.first, &self.second],
            Size::new(GAME_WIDTH, 240),
        )
    }

    /// A fight past where it gives control: the intro skipped, and control on that tick.
    fn started(&self) -> FightState {
        let mut state = FightState::new(self.data(), Random::new(1), 99);
        state.skip_intro();
        state.tick(&self.data(), NOTHING);
        assert_eq!(
            state.round.phase(),
            RoundPhase::Fight,
            "the skip landed and the call took no time"
        );
        state
    }
}

const NOTHING: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];

/// The fight.def these fights read: a `[Round]` whose call takes no time and that gives control
/// on the fight's first tick, so that `Fight::started` has control on the tick a skipped intro
/// ends, before a test's first tick runs its states. Follows Ikemen-GO: a skipped intro lands in
/// the round's call, which this makes end on that same tick.
const FIGHT_SCREEN: &str = "[Round]\nctrl.time = 0\nround.time = 0\ncallfight.time = 0\n";

fn first_holds(buttons: &[PlayerButton]) -> [ButtonSet; 2] {
    let held = buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button));
    [held, ButtonSet::EMPTY]
}

fn variable(state: &FightState, index: usize) -> i32 {
    state.players[0].cells[cell::FIRST_VARIABLE + index]
}

/// A state 0 that counts in `var(0)` each time what is written fires.
fn counting(controller: &str) -> String {
    format!(
        "[Statedef 0]\ntype = S\nphysics = S\n[State 0, 1]\ntype = VarAdd\ntrigger1 = 1\nv = 0\nvalue = 1\n{controller}\n"
    )
}

/// More ticks than a round's intro takes with the `[Round]` defaults.
const INTRO_PATIENCE: usize = 1000;

/// A round starts in 5900, whose code here sends the player on to its intro state, 190, which
/// runs on the same tick. Under a fight.def that doesn't say when, control comes `ctrl.time`'s
/// default of 30 ticks into the fight, and with it state 0.
#[test]
fn a_round_starts_in_5900_and_control_comes_at_the_default_control_time() {
    let states = "\
[Statedef 5900]
type = S
[State 5900, intro]
type = ChangeState
trigger1 = Time = 0
value = 190
[Statedef 190]
type = S
ctrl = 0
[State 190, seen]
type = VarSet
trigger1 = Time = 0
v = 1
value = 1
";
    let mut fight = Fight::new(states);
    fight.fight_screen = FightScreenDefinition::from_text("fight.def", &TextFile::default());
    let control_time = fight.fight_screen.round.control_time;
    let control_time = control_time.expect("control is given");
    assert_eq!(control_time, 30, "what fight.def says when it doesn't say");
    let mut state = FightState::new(fight.data(), Random::new(1), 99);
    state.tick(&fight.data(), NOTHING);
    let player = &state.players[0];
    assert_eq!(player.state_number(), 190, "on from 5900 on the round's first tick");
    assert_eq!(player.cells[cell::PREVIOUS_STATE_NUMBER], 5900);
    assert_eq!(variable(&state, 1), 1, "190 ran on that tick");

    let fighting = (0..INTRO_PATIENCE).find(|_| {
        state.tick(&fight.data(), NOTHING);
        state.round.phase() == RoundPhase::Fight
    });
    assert!(fighting.is_some(), "the intro ends");
    assert!(!state.players[0].has_control(), "not on the fight's first tick");
    let mut ticks = 0;
    while !state.players[0].has_control() {
        assert_eq!(state.players[0].state_number(), 190, "still in its intro state");
        state.tick(&fight.data(), NOTHING);
        ticks += 1;
        assert!(ticks <= control_time, "no control by ctrl.time");
    }
    assert_eq!(ticks, control_time, "control at ctrl.time into the fight");
    assert_eq!(state.players[0].state_number(), 0, "and state 0 with it");
}

#[test]
fn a_change_of_state_runs_the_new_state_on_the_same_tick_and_ends_the_old_list() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = Var(0) = 0
value = 7
[State 0, 2]
type = VarSet
trigger1 = 1
v = 3
value = 1
[Statedef 7]
[State 7, 1]
type = VarSet
trigger1 = Time = 0
v = 4
value = 1
";
    let fight = Fight::new(states);
    let state = fight.started();
    assert_eq!(state.players[0].state_number(), 7);
    assert_eq!(state.players[0].cells[cell::PREVIOUS_STATE_NUMBER], 0);
    assert_eq!(variable(&state, 3), 0, "the rest of state 0 didn't run");
    assert_eq!(variable(&state, 4), 1, "state 7 did, at Time 0");
    assert_eq!(state.players[0].time(), 1, "and Time went up once");
}

#[test]
fn a_loop_of_changes_stops_the_players_tick_and_not_the_fight() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 7
[Statedef 7]
[State 7, 1]
type = ChangeState
trigger1 = 1
value = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.tick(&fight.data(), NOTHING);
    assert!(matches!(state.players[0].state_number(), 0 | 7));
}

#[test]
fn a_state_that_doesnt_exist_can_be_entered_and_does_nothing() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 777
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    assert_eq!(state.players[0].state_number(), 777);
    assert_eq!(state.players[0].time(), 1);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].time(), 2, "Time goes on");
}

#[test]
fn a_negative_state_number_means_state_0() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = Var(0) = 0
value = -5
[State 0, 2]
type = VarSet
trigger1 = 1
v = 0
value = 1
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 0);
}

#[test]
fn persistent_0_fires_once_per_entry() {
    let fight = Fight::new(&counting("persistent = 0"));
    let mut state = fight.started();
    let before = variable(&state, 0);
    for _ in 0..5 {
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(variable(&state, 0), before, "it had fired already");
    assert_eq!(before, 1, "on the first tick there");
}

#[test]
fn persistent_n_fires_every_n_ticks() {
    let fight = Fight::new(&counting("persistent = 3"));
    let mut state = fight.started();
    let mut counts = vec![variable(&state, 0)];
    for _ in 0..6 {
        state.tick(&fight.data(), NOTHING);
        counts.push(variable(&state, 0));
    }
    // It fires at Time 0, then waits for 3 ticks to have gone by, and so on.
    assert_eq!(counts, [1, 1, 1, 2, 2, 2, 3]);
}

#[test]
fn a_controller_held_back_doesnt_run_its_triggers() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = Null
trigger1 = Var(1) := Var(1) + 1
persistent = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    for _ in 0..5 {
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(variable(&state, 1), 1, "what its trigger does happens once");
}

#[test]
fn entering_a_state_again_lets_persistent_fire_again() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = VarAdd
trigger1 = 1
v = 0
value = 1
persistent = 0
[State 0, 2]
type = ChangeState
trigger1 = Time = 2
value = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    for _ in 0..4 {
        state.tick(&fight.data(), NOTHING);
    }
    // Once on each of the three entries: Time 0 of the start, and twice at Time 2 on from there.
    assert_eq!(variable(&state, 0), 3);
}

#[test]
fn negative_states_run_on_every_tick_whatever_persistent_says() {
    let states = "\
[Statedef -3]
[State -3, 1]
type = VarAdd
trigger1 = 1
v = 0
value = 1
persistent = 0
[Statedef -2]
[State -2, 1]
type = VarAdd
trigger1 = 1
v = 1
value = 1
[Statedef -1]
[State -1, 1]
type = VarAdd
trigger1 = 1
v = 2
value = 1
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    let before: Vec<i32> = (0..3).map(|index| variable(&state, index)).collect();
    for _ in 0..3 {
        state.tick(&fight.data(), NOTHING);
    }
    for (index, before) in before.into_iter().enumerate() {
        assert_eq!(variable(&state, index), before + 3);
    }
}

/// `persistent` is read only in states numbered 0 and up, so in -2 a controller that writes 0
/// and one that writes 3 both fire on every tick. Follows Ikemen-GO.
#[test]
fn in_state_minus_2_persistent_0_and_3_fire_on_every_tick() {
    let states = "\
[Statedef -2]
[State -2, once]
type = VarAdd
trigger1 = 1
v = 0
value = 1
persistent = 0
[State -2, every third]
type = VarAdd
trigger1 = 1
v = 1
value = 1
persistent = 3
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    for _ in 0..6 {
        let before = [variable(&state, 0), variable(&state, 1)];
        state.tick(&fight.data(), NOTHING);
        assert_eq!(variable(&state, 0), before[0] + 1, "persistent = 0");
        assert_eq!(variable(&state, 1), before[1] + 1, "persistent = 3");
    }
}

#[test]
fn a_change_of_state_in_a_negative_state_ends_only_its_list() {
    let states = "\
[Statedef -3]
[State -3, 1]
type = ChangeState
trigger1 = StateNo != 7
value = 7
[State -3, 2]
type = VarSet
trigger1 = 1
v = 0
value = 9
[Statedef -1]
[State -1, 1]
type = VarSet
trigger1 = StateNo = 7 && Time = 0
v = 1
value = 1
[Statedef 7]
type = C
[State 7, 1]
type = VarSet
trigger1 = Time = 0
v = 2
value = 1
";
    let fight = Fight::new(states);
    let state = fight.started();
    assert_eq!(variable(&state, 1), 1, "-1 saw it, at Time 0");
    assert_eq!(variable(&state, 2), 1, "and it ran");
    assert_eq!(state.players[0].state_type(), mugen_expressions::StateType::Crouching);
}

#[test]
fn a_state_applies_what_it_says_on_entry_and_u_leaves_things_alone() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 7
[Statedef 7]
type = C
movetype = A
physics = N
anim = 7
velset = 3, -2
ctrl = 0
sprpriority = 4
poweradd = 100
[State 7, 1]
type = ChangeState
trigger1 = Time = 1
value = 8
[Statedef 8]
type = U
movetype = U
physics = U
[State 8, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    let player = &state.players[0];
    assert_eq!(player.state_type(), mugen_expressions::StateType::Crouching);
    assert_eq!(player.move_type(), mugen_expressions::MoveType::Attack);
    assert_eq!(player.animation_number(), 7);
    assert!(!player.has_control());
    assert_eq!(player.sprite_priority, 4);
    assert_eq!(player.power(), 100);
    assert_eq!(player.velocity, GameVector::new(3.0, -2.0));
    state.tick(&fight.data(), NOTHING);
    state.tick(&fight.data(), NOTHING);
    let player = &state.players[0];
    assert_eq!(player.state_number(), 8);
    assert_eq!(player.state_type(), mugen_expressions::StateType::Crouching);
    assert_eq!(player.move_type(), mugen_expressions::MoveType::Attack);
    assert_eq!(player.physics, mugen_states::Physics::None);
}

/// `anim` of `ChangeState` is the number of one of the character's actions, as the documentation
/// gives it: `anim = 5` plays action 5.
#[test]
fn a_change_of_state_with_anim_5_plays_action_5() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 7
anim = 5
[Statedef 7]
[State 7, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(states);
    let state = fight.started();
    let player = &state.players[0];
    assert_eq!(player.state_number(), 7);
    assert_eq!(player.animation_number(), 5);
}

#[test]
fn a_statedef_anim_of_minus_one_or_two_keeps_the_animation_and_other_negatives_play_action_0() {
    for (negative, expected) in [(-1, 7), (-2, 7), (-3, 0), (-100, 0)] {
        let states = format!(
            "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 7
[Statedef 7]
anim = 7
[State 7, 1]
type = ChangeState
trigger1 = Time = 1
value = 8
[Statedef 8]
anim = {negative}
[State 8, 1]
type = Null
trigger1 = 0
"
        );
        let fight = Fight::new(&states);
        let mut state = fight.started();
        assert_eq!(state.players[0].animation_number(), 7);
        state.tick(&fight.data(), NOTHING);
        state.tick(&fight.data(), NOTHING);
        let player = &state.players[0];
        assert_eq!(player.state_number(), 8);
        assert_eq!(
            player.animation_number(),
            expected,
            "anim = {negative} plays action {expected}"
        );
    }
}

#[test]
fn walking_comes_from_what_is_held_and_ends_when_it_stops() {
    let states = "\
[Statedef 20]
type = S
physics = S
[State 20, 1]
type = VelSet
trigger1 = command = \"holdfwd\"
x = const(velocity.walk.fwd.x)
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    let start = state.players[0].position.x;
    state.tick(&fight.data(), first_holds(&[PlayerButton::Right]));
    let player = &state.players[0];
    assert_eq!(player.state_number(), 20, "before any state code");
    assert_eq!(player.time(), 1, "it ran on the tick it started");
    // The velocity its state set moved it on that tick, then standing friction slowed it. Single
    // precision is all the constants have, so that is all compared.
    let walk = 2.4;
    let stand_friction = 0.85;
    assert!(
        (player.position.x - (start + walk)).abs() < SINGLE_PRECISION,
        "moved by the walk: {} from {start}",
        player.position.x
    );
    assert!(
        (player.velocity.x - walk * stand_friction).abs() < SINGLE_PRECISION,
        "then slowed: {}",
        player.velocity.x
    );
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 0);
    assert_eq!(state.players[0].cells[cell::PREVIOUS_STATE_NUMBER], 20);
}

/// The velocity along x, in the units of a character `local_width` wide, that a tick leaves a
/// player in a state of type and physics `physics` that sets it to `velocity` on that tick.
/// `movement` is added to the character's `[Movement]`.
fn slowed(physics: char, velocity: f64, local_width: u32, movement: &str) -> f64 {
    let states = format!(
        "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 900
[Statedef 900]
type = {physics}
physics = {physics}
ctrl = 0
[State 900, 1]
type = VelSet
trigger1 = 1
x = {velocity}
"
    );
    let mut fight = Fight::of_size(&states, local_width);
    fight.first.constants = PlayerConstants::from_text(
        &TextFile::parse(&format!("{CONSTANTS}{movement}")),
        local_width,
        mugen_text::NO_LANGUAGE,
    )
    .unwrap();
    let mut state = fight.started();
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 900);
    state.players[0].velocity.x * f64::from(local_width) / f64::from(GAME_WIDTH)
}

/// Follows Ikemen-GO: standing friction stops a player it leaves slower than a unit of a screen
/// 320 wide, which is 4 of a character 1280 wide, whatever `stand.friction.threshold` says.
#[test]
fn standing_friction_stops_a_player_slower_than_one_unit_of_a_screen_320_wide() {
    const STAND_FRICTION: f64 = 0.85;
    // Slowed to 1.02 and 0.9945.
    const JUST_ABOVE: f64 = 1.2;
    const JUST_BELOW: f64 = 1.17;
    for movement in ["", "stand.friction.threshold = 0\n", "stand.friction.threshold = 50\n"] {
        for (local_width, unit) in [(320, 1.0), (1280, 4.0)] {
            for direction in [1.0, -1.0] {
                let what = format!("{local_width} wide, towards {direction}, {movement:?}");
                let above = JUST_ABOVE * unit * direction;
                let kept = slowed('S', above, local_width, movement);
                assert!(
                    (kept - above * STAND_FRICTION).abs() < SINGLE_PRECISION,
                    "{what}: {kept}"
                );
                let below = JUST_BELOW * unit * direction;
                assert_eq!(slowed('S', below, local_width, movement), 0.0, "{what}");
            }
        }
    }
}

/// Follows Ikemen-GO: crouching friction slows a player and never stops it.
#[test]
fn crouching_friction_only_slows_a_player() {
    for direction in [1.0, -1.0] {
        let kept = slowed('C', 0.5 * direction, 320, "");
        assert!((kept - 0.41 * direction).abs() < SINGLE_PRECISION, "{kept}");
    }
}

#[test]
fn with_forward_and_back_both_held_a_walk_neither_starts_nor_goes_on() {
    let fight = Fight::new("[Statedef 900]\ntype = S\n[State 900, 1]\ntype = Null\ntrigger1 = 0\n");
    let mut state = fight.started();
    let both = [PlayerButton::Right, PlayerButton::Left];
    state.tick(&fight.data(), first_holds(&both));
    assert_eq!(state.players[0].state_number(), 0, "no walk starts");
    state.tick(&fight.data(), first_holds(&[PlayerButton::Right]));
    assert_eq!(state.players[0].state_number(), 20);
    state.tick(&fight.data(), first_holds(&both));
    assert_eq!(state.players[0].state_number(), 0, "nor goes on");
    state.tick(
        &fight.data(),
        first_holds(&[PlayerButton::Right, PlayerButton::Left, PlayerButton::Down]),
    );
    assert_eq!(state.players[0].state_number(), 10, "down still crouches");
}

#[test]
fn no_walk_keeps_a_walker_walking_while_it_holds_on() {
    let states = "\
[Statedef 20]
type = S
physics = S
[State 20, 1]
type = AssertSpecial
trigger1 = 1
flag = NoWalk
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.tick(&fight.data(), first_holds(&[PlayerButton::Right]));
    assert_eq!(state.players[0].state_number(), 20);
    state.tick(&fight.data(), first_holds(&[PlayerButton::Right]));
    assert_eq!(state.players[0].state_number(), 20, "already there, and held");
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 0);
    state.tick(&fight.data(), NOTHING);
    let states_no_walk_in_0 = "\
[Statedef 0]
type = S
physics = S
[State 0, 1]
type = AssertSpecial
trigger1 = 1
flag = NoWalk
";
    let fight = Fight::new(states_no_walk_in_0);
    let mut state = fight.started();
    state.tick(&fight.data(), first_holds(&[PlayerButton::Right]));
    assert_eq!(state.players[0].state_number(), 0, "read from the tick before");
}

#[test]
fn crouching_stops_a_player_and_letting_go_stands_it_up() {
    let states = "\
[Statedef 10]
type = C
physics = C
[State 10, 1]
type = Null
trigger1 = 0
[Statedef 11]
type = C
physics = C
[State 11, 1]
type = Null
trigger1 = 0
[Statedef 12]
type = S
physics = S
[State 12, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.players[0].velocity.x = 3.0;
    state.tick(&fight.data(), first_holds(&[PlayerButton::Down]));
    assert_eq!(state.players[0].state_number(), 10);
    assert_eq!(state.players[0].velocity.x, 0.0);
    assert_eq!(state.players[0].physics, mugen_states::Physics::Crouching);
    state.tick(&fight.data(), first_holds(&[PlayerButton::Down]));
    assert_eq!(state.players[0].state_number(), 10, "it doesn't start over");
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 12);
}

#[test]
fn turning_only_flips_and_shows_an_action_and_keeps_going_the_same_way() {
    let fight = Fight::new("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n");
    let mut state = fight.started();
    state.players[0].position.x = 100.0;
    state.players[0].velocity.x = 1.5;
    state.tick(&fight.data(), NOTHING);
    let player = &state.players[0];
    assert_eq!(player.facing, Facing::Left);
    assert_eq!(player.state_number(), 0, "there is no state for it");
    assert_eq!(player.animation_number(), 5);
    assert_eq!(player.cells[cell::FACING], -1);
    assert!(player.velocity.x >= 0.0, "it keeps moving the same way on the screen");
}

/// Commands that hold forward, hold back, and press back.
const HOLDS_AND_PRESSES: &str = "\
[Command]
name = \"holdfwd\"
command = /$F
[Command]
name = \"holdback\"
command = /$B
[Command]
name = \"back\"
command = B
";

/// A direction held through a `Turn` is read the other way from the next tick: forward becomes
/// back, and, as the player now holds back where it held forward, it is a new press of back.
/// The turn comes after its tick's buttons were read. Follows Ikemen-GO, which works out back
/// and forward again from the facing on each tick.
#[test]
fn a_turn_with_a_direction_held_swaps_forward_and_back_and_presses_back() {
    // State 900 stands still without control, so the engine neither walks nor turns it. It turns
    // once `var(8)` says so, and writes what the commands read: holding forward in `var(1)`,
    // holding back in `var(2)`, and each press of back counted in `var(3)`.
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, still]
type = ChangeState
trigger1 = 1
value = 900
[Statedef 900]
type = S
physics = N
ctrl = 0
[State 900, turn]
type = Turn
trigger1 = Var(8) = 1
[State 900, turned]
type = VarSet
trigger1 = Var(8) = 1
v = 8
value = 2
[State 900, forward]
type = VarSet
trigger1 = 1
v = 1
value = command = \"holdfwd\"
[State 900, back]
type = VarSet
trigger1 = 1
v = 2
value = command = \"holdback\"
[State 900, pressed]
type = VarAdd
trigger1 = command = \"back\"
v = 3
value = 1
";
    let fight = Fight::between(
        character_commanded_by(HOLDS_AND_PRESSES, states, GAME_WIDTH),
        character("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n", GAME_WIDTH),
    );
    let mut state = fight.started();
    assert_eq!(state.players[0].state_number(), 900);
    let right = first_holds(&[PlayerButton::Right]);
    let read = |state: &FightState| [1, 2, 3].map(|index| variable(state, index));
    for _ in 0..2 {
        state.tick(&fight.data(), right);
    }
    assert_eq!(read(&state), [1, 0, 0], "facing right, right is forward");
    state.players[0].cells[cell::FIRST_VARIABLE + 8] = 1;
    state.tick(&fight.data(), right);
    assert_eq!(state.players[0].facing, Facing::Left);
    assert_eq!(read(&state), [1, 0, 0], "the turn came after the buttons were read");
    state.tick(&fight.data(), right);
    assert_eq!(read(&state), [0, 1, 1], "right is back now, and newly pressed");
    state.tick(&fight.data(), right);
    assert_eq!(read(&state), [0, 1, 1], "held on, it is pressed once");
}

#[test]
fn at_the_same_place_nobody_turns() {
    let fight = Fight::new("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n");
    let mut state = fight.started();
    state.players[0].position.x = 0.0;
    state.players[1].position.x = 0.0;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].facing, Facing::Right);
    assert_eq!(state.players[1].facing, Facing::Left);
}

#[test]
fn a_stage_that_doesnt_say_autoturn_turns_players() {
    let mut fight = Fight::new("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n");
    fight.stage = StageDefinition::from_text(
        "a.def",
        &TextFile::parse(&STAGE.replace("autoturn = 1", "")),
        mugen_text::NO_LANGUAGE,
    );
    let mut state = fight.started();
    state.players[0].position.x = 100.0;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].facing, Facing::Left);
}

#[test]
fn a_stage_that_says_autoturn_0_doesnt_turn_anyone() {
    let mut fight = Fight::new("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n");
    fight.stage = StageDefinition::from_text(
        "a.def",
        &TextFile::parse(&STAGE.replace("autoturn = 1", "autoturn = 0")),
        mugen_text::NO_LANGUAGE,
    );
    let mut state = fight.started();
    state.players[0].position.x = 100.0;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].facing, Facing::Right);
}

#[test]
fn players_are_held_within_the_stages_leftbound_and_rightbound() {
    let mut fight = Fight::new("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n");
    let stage = STAGE
        .replace("leftbound = -1000", "leftbound = -30")
        .replace("rightbound = 1000", "rightbound = 40");
    fight.stage = StageDefinition::from_text("a.def", &TextFile::parse(&stage), mugen_text::NO_LANGUAGE);
    let mut state = fight.started();
    // Past the bounds, and well within the screen's edges, so only the bounds hold them.
    state.players[0].position.x = -60.0;
    state.players[1].position.x = 60.0;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].position.x, -30.0);
    assert_eq!(state.players[1].position.x, 40.0);
}

#[test]
fn facing_the_opponent_on_entering_a_state_shows_no_action() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = AssertSpecial
trigger1 = 1
flag = NoAutoTurn
[State 0, 2]
type = ChangeState
trigger1 = Time = 1
value = 7
[Statedef 7]
facep2 = 1
[State 7, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.players[0].position.x = 100.0;
    let shown = state.players[0].animation_number();
    state.tick(&fight.data(), NOTHING);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 7);
    assert_eq!(state.players[0].facing, Facing::Left);
    assert_eq!(state.players[0].animation_number(), shown);
}

#[test]
fn a_jump_lands_on_the_floor_and_moves_once_on_that_tick() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 50
[Statedef 50]
type = A
physics = A
velset = 1, -1
[State 50, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    let mut landed = None;
    for tick in 0..20 {
        let before = state.players[0].position.x;
        state.tick(&fight.data(), NOTHING);
        if state.players[0].state_number() == 52 {
            landed = Some((tick, state.players[0].position.x - before));
            break;
        }
    }
    let (_, moved) = landed.expect("it landed");
    assert_eq!(moved, 1.0, "state 52's code runs, and doesn't move it again");
    let player = &state.players[0];
    assert_eq!(player.position.y, 0.0);
    assert_eq!(player.velocity.y, 0.0);
    assert_eq!(player.time(), 1, "Time still goes up once");
    assert_eq!(player.physics, mugen_states::Physics::Standing);
}

#[test]
fn a_held_up_only_jumps_in_the_air_on_a_new_press_and_high_enough() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 40
[Statedef 40]
ctrl = 1
physics = N
velset = 0, 0
[State 40, 1]
type = PosSet
trigger1 = 1
y = -100
[State 40, 2]
type = StateTypeSet
trigger1 = Time = 1
statetype = A
[State 40, 3]
type = ChangeState
trigger1 = Time = 2
value = 50
[Statedef 45]
type = A
[State 45, 1]
type = Null
trigger1 = 0
[Statedef 50]
type = A
physics = N
[State 50, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    for _ in 0..5 {
        state.tick(&fight.data(), first_holds(&[]));
    }
    assert_eq!(state.players[0].state_number(), 50);
    assert_eq!(state.players[0].air_jumps, 1, "state 40 gave it its air jumps");
    state.tick(&fight.data(), first_holds(&[PlayerButton::Up]));
    assert_eq!(state.players[0].state_number(), 45);
    assert_eq!(state.players[0].air_jumps, 0);
}

#[test]
fn how_high_an_air_jump_needs_is_in_the_characters_own_units() {
    // Written for 1280, where its 35 is under 9 game units, and it stands 25 above the floor.
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 40
[Statedef 40]
ctrl = 1
physics = N
velset = 0, 0
[State 40, 1]
type = PosSet
trigger1 = 1
y = -100
[State 40, 2]
type = StateTypeSet
trigger1 = Time = 1
statetype = A
[State 40, 3]
type = ChangeState
trigger1 = Time = 2
value = 50
[Statedef 45]
type = A
[State 45, 1]
type = Null
trigger1 = 0
[Statedef 50]
type = A
physics = N
[State 50, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::of_size(states, 1280);
    let mut state = fight.started();
    for _ in 0..5 {
        state.tick(&fight.data(), first_holds(&[]));
    }
    assert_eq!(state.players[0].position.y, -25.0);
    state.tick(&fight.data(), first_holds(&[PlayerButton::Up]));
    assert_eq!(state.players[0].state_number(), 45);
}

#[test]
fn holding_up_doesnt_start_a_jump_over_and_over() {
    // A jump's start that keeps control, as nothing stops a character writing.
    let states = "\
[Statedef 40]
type = S
ctrl = 1
[State 40, 1]
type = VarAdd
trigger1 = Time = 0
v = 0
value = 1
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    for _ in 0..5 {
        state.tick(&fight.data(), first_holds(&[PlayerButton::Up]));
    }
    assert_eq!(state.players[0].state_number(), 40);
    assert_eq!(variable(&state, 0), 1, "it entered the state once");
    assert_eq!(state.players[0].time(), 5, "and its time went on");
}

#[test]
fn a_player_that_left_the_ground_any_way_has_its_air_jumps() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 41
[Statedef 41]
type = A
ctrl = 1
physics = N
velset = 0, 0
[State 41, 1]
type = PosSet
trigger1 = 1
y = -100
[Statedef 45]
type = A
[State 45, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 41);
    state.tick(&fight.data(), first_holds(&[PlayerButton::Up]));
    assert_eq!(state.players[0].state_number(), 45);
    assert_eq!(state.players[0].air_jumps, 0);
}

#[test]
fn margins_wider_than_the_screen_meet_in_the_middle() {
    let mut fight = Fight::new("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n");
    fight.stage = StageDefinition::from_text(
        "a.def",
        &TextFile::parse(
            &STAGE
                .replace("screenleft = 15", "screenleft = 200")
                .replace("screenright = 15", "screenright = 200"),
        ),
        mugen_text::NO_LANGUAGE,
    );
    let mut state = fight.started();
    state.tick(&fight.data(), NOTHING);
    let camera = state.camera.position().x;
    assert_eq!(
        state.players[0].position.x, state.players[1].position.x,
        "neither side wins"
    );
    assert!(
        (state.players[0].position.x - camera).abs() < 1.0,
        "{}",
        state.players[0].position.x
    );
}

#[test]
fn leaving_the_screen_also_leaves_the_stage_whatever_the_version() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = ScreenBound
trigger1 = 1
value = 0
[State 0, 2]
type = PosSet
trigger1 = 1
x = 5000
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.tick(&fight.data(), NOTHING);
    assert!(state.players[0].position.x > 1000.0, "{}", state.players[0].position.x);
}

#[test]
fn a_change_of_state_doesnt_turn_a_player_once_the_round_is_over() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = AssertSpecial
trigger1 = 1
flag = NoAutoTurn
[State 0, 2]
type = ChangeState
trigger1 = Time = 1
value = 7
[Statedef 7]
ctrl = 1
[State 7, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.players[0].position.x = 100.0;
    state.players[0].cells[mugen_expressions::cell::ROUND_STATE] = 3;
    state.tick(&fight.data(), NOTHING);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 7);
    assert_eq!(state.players[0].facing, Facing::Right);
}

#[test]
fn p2bodydist_counts_widths_and_what_faces_the_player_at_the_same_place() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = VarSet
trigger1 = 1
v = 0
value = P2BodyDist X
[State 0, 2]
type = PlayerPush
trigger1 = 1
value = 0
[State 0, 3]
type = Width
trigger1 = Var(1) = 1
player = 10, 0
[State 0, 4]
type = VarSet
trigger1 = Var(1) = 1
v = 0
value = P2BodyDist X
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.players[0].position.x = 0.0;
    state.players[1].position.x = 0.0;
    state.tick(&fight.data(), NOTHING);
    // Facing each other at the same place: their fronts of 16 overlap by all of both.
    assert_eq!(variable(&state, 0), -32);
    state.players[0].position.x = 0.0;
    state.players[1].position.x = 100.0;
    state.players[0].cells[mugen_expressions::cell::FIRST_VARIABLE + 1] = 1;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(variable(&state, 0), 100 - 16 - 16 - 10);
}

#[test]
fn the_screen_holds_a_player_within_where_the_camera_is() {
    let fight = Fight::new("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n");
    let mut state = fight.started();
    state.players[0].position.x = -500.0;
    state.tick(&fight.data(), NOTHING);
    // 15 in from an edge at -160 - no further, as the other player holds the camera.
    assert!(state.players[0].position.x >= state.camera.left as f64 + 15.0 - 0.001);
    assert_eq!(state.players[0].velocity.x, 0.0);
}

#[test]
fn width_controllers_move_the_bound_for_one_tick() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, 1]
type = Width
trigger1 = Time < 2
edge = 40, 20
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].width.edge_front, 40);
    assert_eq!(state.players[0].width.edge_back, 20);
    for _ in 0..3 {
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(state.players[0].width.edge_front, 0);
}

#[test]
fn a_position_and_velocity_read_back_as_written_at_any_size() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = VelSet
trigger1 = 1
x = 2.5
y = -3
[State 0, 2]
type = VarSet
trigger1 = Time = 1
v = 0
value = (vel x = 2.5) && (vel y = -3)
[State 0, 3]
type = PosSet
trigger1 = 1
y = -10
[State 0, 4]
type = VarSet
trigger1 = 1
v = 1
value = pos y = -10
[Statedef 7]
[State 7, 1]
type = Null
trigger1 = 0
";
    for local_width in [320, 640, 100] {
        let fight = Fight::of_size(states, local_width);
        let state = fight.started();
        assert_eq!(variable(&state, 1), 1, "at {local_width}");
        let scale = 320.0 / local_width as f64;
        assert_eq!(
            state.players[0].position.y,
            -10.0 * scale + -3.0 * scale,
            "at {local_width}"
        );
    }
}

#[test]
fn variables_go_where_each_controller_says() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = VarSet
trigger1 = Time = 0
var(2) = 7.9
[State 0, 2]
type = VarSet
trigger1 = Time = 0
fvar(1) = 2.5
[State 0, 3]
type = VarAdd
trigger1 = Time = 0
fvar(1) = 1
[State 0, 4]
type = VarSet
trigger1 = Time = 0
sysvar(3) = 4
[State 0, 5]
type = VarSet
trigger1 = Time = 0
sysfvar(2) = .5
[State 0, 6]
type = VarSet
trigger1 = Time = 0
var(99) = 1
[State 0, 7]
type = VarRangeSet
trigger1 = Time = 1
first = 10
last = 12
value = 5
[State 0, 8]
type = VarRandom
trigger1 = Time = 1
v = 20
range = 3, 3
[Statedef 9]
[State 9, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(states);
    let mut state = FightState::new(fight.data(), Random::new(1), 99);
    state.skip_intro();
    for _ in 0..4 {
        state.tick(&fight.data(), NOTHING);
    }
    let player = &state.players[0];
    assert_eq!(variable(&state, 2), 7, "an int cuts what it is given");
    assert_eq!(player.float_variables[1], 3.5);
    assert_eq!(player.cells[cell::FIRST_SYSTEM_VARIABLE + 3], 4);
    assert_eq!(player.system_float_variables[2], 0.5);
    assert_eq!(variable(&state, 10), 5);
    assert_eq!(variable(&state, 12), 5);
    assert_eq!(variable(&state, 13), 0);
    assert_eq!(variable(&state, 20), 3);
}

#[test]
fn walking_into_each_other_stops_at_their_widths() {
    let states = "\
[Statedef 20]
type = S
physics = S
[State 20, 1]
type = VelSet
trigger1 = command = \"holdfwd\"
x = const(velocity.walk.fwd.x)
";
    let fight = Fight {
        second: character(states, 320),
        ..Fight::new(states)
    };
    let mut state = fight.started();
    let right = ButtonSet::EMPTY.with(PlayerButton::Right);
    let left = ButtonSet::EMPTY.with(PlayerButton::Left);
    for _ in 0..80 {
        state.tick(&fight.data(), [right, left]);
    }
    let distance = state.players[1].position.x - state.players[0].position.x;
    // Each one's front is 16: they walk 4.8 closer and are pushed back as far on each tick.
    assert_eq!(distance, 32.0, "{:?}", state.players[0].position);
    assert_eq!(state.players[0].position.x, -16.0);
}

#[test]
fn against_a_corner_the_other_player_takes_all_of_the_push() {
    let fight = Fight::new("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n");
    let mut state = fight.started();
    // The screen holds the second player where it is, 15 in from its edge at 160.
    state.players[0].position.x = 135.0;
    state.players[1].position.x = 145.0;
    state.tick(&fight.data(), NOTHING);
    let distance = state.players[1].position.x - state.players[0].position.x;
    assert_eq!(distance, 32.0, "{:?}", state.players[0].position);
}

#[test]
fn from_the_same_place_they_end_exactly_their_widths_apart() {
    let fight = Fight::new("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n");
    let mut state = fight.started();
    state.players[0].position.x = 0.0;
    state.players[1].position.x = 0.0;
    state.tick(&fight.data(), NOTHING);
    // Facing each other, their bodies of 15 behind and 16 in front overlap by 30 at first, and
    // each moves half of it.
    let distance = state.players[1].position.x - state.players[0].position.x;
    assert_eq!(distance, 30.0);
    state.tick(&fight.data(), NOTHING);
    let distance = state.players[1].position.x - state.players[0].position.x;
    assert_eq!(distance, 32.0, "then by what is left of their fronts");
}

#[test]
fn nobody_is_pushed_by_a_player_showing_no_boxes_or_saying_not_to() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = PlayerPush
trigger1 = 1
value = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.players[0].position.x = 0.0;
    state.players[1].position.x = 5.0;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[1].position.x, 5.0);
}

#[test]
fn saving_and_going_on_never_shares_or_loses_what_a_player_changes() {
    let fight = Fight::new(&counting("persistent = 2"));
    let mut state = fight.started();
    for _ in 0..5 {
        state.tick(&fight.data(), NOTHING);
    }
    let mut saved = state.clone();
    let cells = saved.players[0].cells.as_ptr();
    state.tick(&fight.data(), first_holds(&[PlayerButton::Right]));
    assert_ne!(saved, state);
    saved.clone_from(&state);
    assert_eq!(saved, state);
    assert_eq!(
        saved.players[0].cells.as_ptr(),
        cells,
        "saving over an older copy allocates nothing"
    );
}

const PAUSING: &str = "\
[Statedef 0]
type = S
physics = S
[State 0, 1]
type = Pause
trigger1 = Var(0) = 0 && Time = 2
time = 5
movetime = 2
[State 0, 2]
type = VarSet
trigger1 = Time = 2
var(0) = 1
[State 0, 3]
type = VarAdd
trigger1 = 1
var(1) = 1
";

#[test]
fn a_pause_stops_everyone_but_for_the_move_time_of_who_started_it() {
    let fight = Fight::new(PAUSING);
    let data = fight.data();
    let mut state = fight.started();
    let mut counts = Vec::new();
    let other_time = |state: &FightState| state.players[1].cells[cell::TIME];
    let mut other = Vec::new();
    for _ in 0..12 {
        state.tick(&data, NOTHING);
        counts.push(variable(&state, 1));
        other.push(other_time(&state));
    }
    // Control came with time 0, so the second tick here has time 2, and starts the pause while both
    // run. It lasts 5 ticks: the player that started it moves in the first 2, and the other in none.
    let first = counts[0];
    let moved: Vec<i32> = counts.iter().map(|count| count - first).collect();
    assert_eq!(moved, [0, 1, 2, 3, 3, 3, 3, 4, 5, 6, 7, 8]);
    let first = other[0];
    let moved: Vec<i32> = other.iter().map(|time| time - first).collect();
    assert_eq!(moved, [0, 1, 1, 1, 1, 1, 1, 2, 3, 4, 5, 6]);
}

#[test]
fn a_super_pause_counts_first_and_a_pause_waits_for_it() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, 1]
type = Pause
trigger1 = Time = 0
time = 3
[State 0, 2]
type = PowerAdd
trigger1 = Time = 0
value = 300
[State 0, 3]
type = SuperPause
trigger1 = Time = 0
time = 4
poweradd = -100
";
    let fight = Fight::new(states);
    let data = fight.data();
    // The tick that gave control ran time 0.
    let mut state = fight.started();
    assert_eq!(state.players[0].power(), 200);
    let time = state.players[1].cells[cell::TIME];
    for _ in 0..7 {
        state.tick(&data, NOTHING);
    }
    assert_eq!(
        state.players[1].cells[cell::TIME],
        time,
        "4 of super pause, then 3 of pause"
    );
    state.tick(&data, NOTHING);
    assert_eq!(state.players[1].cells[cell::TIME], time + 1);
}

#[test]
fn a_sound_is_asked_for_once_with_what_its_controller_says() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, 1]
type = PlaySnd
trigger1 = Time = 1
value = 3, 4
channel = 2
volumescale = 50
freqmul = 1.5
loop = 1
lowpriority = 1
[State 0, 2]
type = PlaySnd
trigger1 = Time = 2
value = F 7, 1
[State 0, 3]
type = PlaySnd
trigger1 = Time = 3
value = S9, 1
[State 0, 4]
type = PlaySnd
trigger1 = Time = 4
value = -1, 0
[State 0, 5]
type = PlaySnd
trigger1 = Time = 5
value = 1, 1
channel = 99
";
    let fight = Fight::new(states);
    let data = fight.data();
    let mut state = FightState::new(data, Random::new(1), 99);
    state.skip_intro();
    let mut heard = Vec::new();
    for _ in 0..12 {
        state.tick(&data, NOTHING);
        heard.extend_from_slice(&state.sounds);
    }
    assert_eq!(heard.len(), 4, "a group of -1 is no sound: {heard:?}");
    assert_eq!(heard[0].sound, SoundId::new(3, 4));
    assert_eq!(heard[0].channel.map(|channel| channel.number), Some(2));
    assert_eq!(
        heard[0].channel.map(|channel| channel.player),
        Some(PlayerInSlot {
            slot: 0,
            id: state.players[0].id()
        }),
        "the channel of the player who asked"
    );
    assert_eq!(heard[0].volume, 0.5);
    assert_eq!(heard[0].frequency_multiplier, 1.5);
    assert!(heard[0].looping && heard[0].low_priority);
    assert_eq!(heard[1].sound, SoundId::new(7, 1));
    assert_eq!(heard[1].file, FightSoundFile::Common);
    assert_eq!(heard[2].sound, SoundId::new(9, 1));
    assert_eq!(heard[2].file, FightSoundFile::Character(0));
    assert_eq!(heard[3].channel, None, "a channel that doesn't exist is none");
}

#[test]
fn stop_snd_stops_a_channel_or_everything_and_takes_back_what_the_tick_asked_for() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, 1]
type = PlaySnd
trigger1 = Time = 1
value = 3, 4
channel = 6
loop = 1
[State 0, 2]
type = StopSnd
trigger1 = Time = 2
channel = 6
[State 0, 3]
type = PlaySnd
trigger1 = Time = 3
value = 3, 4
channel = 6
[State 0, 4]
type = StopSnd
trigger1 = Time = 3
channel = 6
[State 0, 5]
type = StopSnd
trigger1 = Time = 4
channel = -1
[State 0, 6]
type = StopSnd
trigger1 = Time = 5
channel = 32
";
    let fight = Fight::new(states);
    let data = fight.data();
    let mut state = FightState::new(data, Random::new(1), 99);
    state.skip_intro();
    // Follows Ikemen-GO: the skip lands on the first tick and stops every sound the players
    // made, before state 0 starts again.
    state.tick(&data, NOTHING);
    let landing: Vec<StoppedSounds> = state.sound_stops.iter().map(|stop| stop.stopped).collect();
    assert_eq!(landing, [StoppedSounds::All], "the skip stops every sound");
    let mut heard = Vec::new();
    let mut stopped = Vec::new();
    for _ in 0..12 {
        state.tick(&data, NOTHING);
        heard.extend_from_slice(&state.sounds);
        stopped.extend(state.sound_stops.iter().map(|stop| stop.stopped));
    }
    assert_eq!(
        heard.len(),
        1,
        "the sound asked for before a stop on its tick is taken back"
    );
    let channel = StoppedSounds::Channel(FightSoundChannel {
        player: PlayerInSlot {
            slot: 0,
            id: state.players[0].id(),
        },
        number: 6,
    });
    assert_eq!(
        stopped,
        [channel, channel, StoppedSounds::All],
        "a channel past 31 stops nothing"
    );
}

#[test]
fn snd_pan_pans_a_channel_from_the_player_or_the_screen_in_the_characters_units() {
    // A character 160 wide in a game 320 wide: each of its units is two of the game's. The
    // first player stands at -70, facing right, with the screen's middle at 0.
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, 1]
type = SndPan
trigger1 = Time = 1
channel = 3
pan = 10
[State 0, 2]
type = SndPan
trigger1 = Time = 1
channel = 3
abspan = 10
[State 0, 3]
type = SndPan
trigger1 = Time = 1
channel = 3
abspan = 10
pan = -5
[State 0, 4]
type = SndPan
trigger1 = Time = 1
channel = 4
[State 0, 5]
type = SndPan
trigger1 = Time = 1
channel = -1
pan = 5
[State 0, 6]
type = SndPan
trigger1 = Time = 1
channel = 32
pan = 5
[State 0, 7]
type = Turn
trigger1 = Time = 2
[State 0, 8]
type = SndPan
trigger1 = Time = 2
channel = 9
pan = 10
";
    let fight = Fight::of_size(states, 160);
    let data = fight.data();
    let mut state = FightState::new(data, Random::new(1), 99);
    state.skip_intro();
    let mut pans = Vec::new();
    for _ in 0..12 {
        state.tick(&data, NOTHING);
        pans.extend_from_slice(&state.sound_pans);
    }
    let placed: Vec<(Option<u8>, i32)> = pans.iter().map(|pan| (pan.channel, pan.screen_x)).collect();
    // Follows Ikemen-GO: an `abspan` is in game units from the middle of the screen, not in the
    // character's.
    assert_eq!(
        placed.iter().filter(|&&pan| pan == (Some(3), 10)).count(),
        2,
        "with both written, abspan gives the value and counts from the middle: {placed:?}"
    );
    assert!(
        !placed.contains(&(Some(3), -10)) && !placed.contains(&(Some(3), -80)),
        "pan is not used when abspan is written too: {placed:?}"
    );
    assert!(
        placed.contains(&(Some(4), -70)),
        "with neither, it pans to the player: {placed:?}"
    );
    for expected in [(Some(3), -50), (Some(3), 10), (Some(9), -90)] {
        assert!(
            placed.contains(&expected),
            "-70 + 2 × 10; 10 from the middle; turned to the left: {placed:?}"
        );
    }
    // Channel -1 pans every channel of the player's, as Ikemen-GO does, in one request: -70 + 2 ×
    // 5. Channel 32 is none of its channels.
    assert_eq!(
        placed.iter().filter(|&&pan| pan == (None, -60)).count(),
        1,
        "channel -1 pans every channel: {placed:?}"
    );
    assert_eq!(
        placed.len(),
        6,
        "one request for each SndPan but channel 32's: {placed:?}"
    );
    assert!(
        !placed.iter().any(|&(channel, _)| channel == Some(32)),
        "channel 32 pans nothing: {placed:?}"
    );
    let first = PlayerInSlot {
        slot: 0,
        id: state.players[0].id(),
    };
    assert!(pans.iter().all(|pan| pan.player == first));
    assert!(state.sounds.is_empty(), "nothing is played again");
}

#[test]
fn sounds_and_pans_keep_the_order_they_were_asked_for() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, 1]
type = SndPan
trigger1 = Time = 1
channel = 5
[State 0, 2]
type = SndPan
trigger1 = Time = 1
channel = 7
[State 0, 3]
type = PlaySnd
trigger1 = Time = 1
value = 1, 0
channel = 5
[State 0, 4]
type = PlaySnd
trigger1 = Time = 1
value = 1, 0
channel = 6
[State 0, 5]
type = SndPan
trigger1 = Time = 1
channel = 6
[State 0, 6]
type = PlaySnd
trigger1 = Time = 1
value = 1, 0
channel = 8
";
    let fight = Fight::new(states);
    let data = fight.data();
    let mut state = FightState::new(data, Random::new(1), 99);
    state.skip_intro();
    let mut pans = Vec::new();
    let mut sounds = Vec::new();
    for _ in 0..12 {
        state.tick(&data, NOTHING);
        pans.extend_from_slice(&state.sound_pans);
        sounds.extend_from_slice(&state.sounds);
    }
    let pans: Vec<(Option<u8>, u16)> = pans.iter().map(|pan| (pan.channel, pan.order)).collect();
    let sounds: Vec<(Option<u8>, u16)> = sounds
        .iter()
        .map(|sound| (sound.channel.map(|channel| channel.number), sound.order))
        .collect();
    assert_eq!(
        pans,
        [(Some(5), 0), (Some(7), 1), (Some(6), 4)],
        "each pan where it was asked for"
    );
    assert_eq!(
        sounds,
        [(Some(5), 2), (Some(6), 3), (Some(8), 5)],
        "and each sound, so whoever plays them can keep that order"
    );
}

#[test]
fn a_redirected_text_trigger_compares_with_what_its_own_expression_wrote() {
    // The second character's states compare with no text at all, so only the first's expressions
    // hold the texts.
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, 1]
type = VarSet
trigger1 = 1
v = 1
value = enemy,Name = \"Second\"
[State 0, 2]
type = VarSet
trigger1 = 1
v = 2
value = enemy,Name = \"First\"
[State 0, 3]
type = VarSet
trigger1 = 1
v = 3
value = enemy,AuthorName = \"Someone else\"
[State 0, 4]
type = VarSet
trigger1 = 1
v = 4
value = enemy,StageVar(info.name) = \"a\"
[State 0, 5]
type = VarSet
trigger1 = 1
v = 5
value = Name = \"First\" && P2Name = \"second\"
";
    let mut fight = Fight::new(states);
    fight.first.name = "First".to_string();
    fight.second.name = "Second".to_string();
    fight.second.author = "Someone Else".to_string();
    let state = fight.started();
    let answers: Vec<i32> = (1..=5).map(|index| variable(&state, index)).collect();
    assert_eq!(answers, [1, 0, 1, 1, 1]);
}

#[test]
fn var_random_takes_any_two_ints_as_its_range() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, wide]
type = VarRandom
trigger1 = 1
v = 1
range = -2147483647 - 1, 0
[State 0, widest]
type = VarRandom
trigger1 = 1
v = 2
range = -2147483647 - 1, 2147483647
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    for _ in 0..20 {
        state.tick(&fight.data(), NOTHING);
        assert!(variable(&state, 1) <= 0, "{} is in its range", variable(&state, 1));
    }
}

#[test]
fn a_command_is_true_for_every_tick_of_its_buffer() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, 1]
type = VarSet
trigger1 = 1
v = 1
value = Command = \"buffered\"
[State 0, 2]
type = VarSet
trigger1 = 1
v = 2
value = Command != \"buffered\"
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    let mut seen = Vec::new();
    for buttons in [first_holds(&[PlayerButton::X]), NOTHING, NOTHING, NOTHING] {
        state.tick(&fight.data(), buttons);
        seen.push((variable(&state, 1), variable(&state, 2)));
    }
    assert_eq!(seen, [(1, 0), (1, 0), (1, 0), (0, 1)], "buffer.time = 3");
}

#[test]
fn a_redirected_command_the_other_player_does_not_have_is_never_true() {
    let first = "\
[Statedef -2]
[State -2, escape]
type = VarAdd
trigger1 = Enemy, Command = \"escape\"
v = 1
value = 1
[State -2, base]
type = VarSet
trigger1 = 1
v = 2
value = Enemy, Command = \"base\"
";
    // Its first persistence cell comes where the first player's second command is.
    let second = "\
[Statedef 0]
type = S
physics = S
[State 0, once]
type = VarSet
trigger1 = 1
persistent = 0
v = 1
value = 1
";
    let base = "[Command]\nname = \"base\"\ncommand = x\n";
    let base_and_escape = format!("{base}[Command]\nname = \"escape\"\ncommand = y\n");
    let fight = Fight::between(
        character_commanded_by(&base_and_escape, first, GAME_WIDTH),
        character_commanded_by(base, second, GAME_WIDTH),
    );
    let mut state = fight.started();
    let second_holds_x = [ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::X)];
    let mut seen = Vec::new();
    for buttons in [NOTHING, NOTHING, second_holds_x, NOTHING, NOTHING, NOTHING] {
        state.tick(&fight.data(), buttons);
        seen.push(variable(&state, 2));
    }
    assert_eq!(variable(&state, 1), 0, "the second player has no \"escape\"");
    assert_eq!(
        state.players[1].cells[cell::FIRST_VARIABLE + 1],
        1,
        "its controller ran"
    );
    assert_eq!(seen, [0, 0, 1, 0, 0, 0], "its own command reads as it does for it");
}

#[test]
fn num_explod_without_an_argument_counts_every_explod() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, make]
type = Explod
trigger1 = Var(9) = 0
anim = 0
id = 42
removetime = -1
[State 0, made]
type = VarSet
trigger1 = 1
v = 9
value = 1
[State 0, count]
type = VarSet
trigger1 = 1
v = 1
value = NumExplod + NumExplod(42) * 10 + NumExplod(0) * 100 + NumExplod(-1) * 1000
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.tick(&fight.data(), NOTHING);
    assert_eq!(variable(&state, 1), 1 + 10 + 1000);
}

#[test]
fn controllers_read_their_parameters_in_order() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, range]
type = VarRangeSet
trigger1 = Time = 0
first = (var(0) := 1)
last = 1
value = var(0)
[State 0, pause]
type = SuperPause
trigger1 = Time = 0
anim = (var(2) := 1) - 2
unhittable = var(2)
time = 5
[State 0, random]
type = VarRandom
trigger1 = Time = 0
v = 99
range = (var(3) := 1), 5
";
    let fight = Fight::new(states);
    let mut state = FightState::new(fight.data(), Random::new(1), 99);
    state.skip_intro();
    state.tick(&fight.data(), NOTHING);
    assert_eq!(variable(&state, 1), 1, "the range before the value");
    assert_eq!(
        variable(&state, 3),
        1,
        "VarRandom reads its range even when v names no variable"
    );
    assert!(state.players[0].get_hit.unhittable_time > 0, "anim before unhittable");
}

/// Out of a pause, a controller that runs in hit pauses keeps the same beat as one that doesn't,
/// even in a state the engine changed to by itself: here 5120, from lying down in 5110.
#[test]
fn persistence_keeps_time_in_a_state_the_engine_enters() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, lie]
type = ChangeState
trigger1 = 1
value = 5110
[Statedef 5110]
type = L
movetype = H
physics = N
[State 5110, 1]
type = Null
trigger1 = 0
[Statedef 5120]
type = S
movetype = I
physics = N
[State 5120, plain]
type = VarAdd
trigger1 = 1
v = 0
value = 1
persistent = 2
[State 5120, through pauses]
type = VarAdd
trigger1 = 1
v = 1
value = 1
persistent = 2
ignorehitpause = 1
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    for _ in 0..200 {
        if state.players[0].state_number() == 5120 {
            break;
        }
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(state.players[0].state_number(), 5120, "got up");
    for _ in 0..4 {
        state.tick(&fight.data(), NOTHING);
        assert_eq!(
            state.players[0].cells[cell::FIRST_VARIABLE + 1],
            state.players[0].cells[cell::FIRST_VARIABLE],
            "the same count, tick by tick"
        );
    }
    assert_eq!(
        state.players[0].cells[cell::FIRST_VARIABLE],
        3,
        "on entry, then every second tick"
    );
}

/// A `PosFreeze` with `ignorehitpause` holds a player for the hit pause it runs in. On the first
/// tick out of the pause the player moves, unless the controller runs again. Follows Ikemen-GO.
#[test]
fn a_pos_freeze_run_in_a_hit_pause_ends_with_it() {
    let states = "\
[Statedef 0]
type = S
movetype = I
physics = N
[State 0, moves]
type = VelSet
trigger1 = 1
x = 3
[State 0, frozen]
type = PosFreeze
trigger1 = Var(0)
ignorehitpause = 1
";
    let fight = Fight::new(states);
    let moved_after_a_pause = |still_frozen: bool| {
        let mut state = fight.started();
        state.tick(&fight.data(), NOTHING);
        state.players[0].cells[cell::FIRST_VARIABLE] = 1;
        state.players[0].cells[cell::HIT_PAUSE_TIME] = 4;
        while state.players[0].cells[cell::HIT_PAUSE_TIME] > 0 {
            state.tick(&fight.data(), NOTHING);
        }
        state.players[0].cells[cell::FIRST_VARIABLE] = still_frozen as i32;
        let before = state.players[0].position.x;
        state.tick(&fight.data(), NOTHING);
        state.players[0].position.x - before
    };
    assert_eq!(moved_after_a_pause(false), 3.0, "free once the pause is over");
    assert_eq!(moved_after_a_pause(true), 0.0, "frozen again by the tick's own");
}

#[test]
fn a_persistent_controller_that_runs_in_hit_pauses_counts_down_in_them() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, count]
type = VarAdd
trigger1 = 1
v = 0
value = 1
persistent = 2
ignorehitpause = 1
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    let before = variable(&state, 0);
    let time = state.players[0].cells[cell::TIME];
    state.players[0].cells[cell::HIT_PAUSE_TIME] = 6;
    for _ in 0..6 {
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(state.players[0].cells[cell::TIME], time, "Time stood still");
    assert_eq!(variable(&state, 0) - before, 3, "every second tick of the six");
}

/// A statedef's `juggle` is taken as written, a negative one too; only one that isn't written
/// keeps what the state before said. Follows Ikemen-GO.
#[test]
fn a_negative_statedef_juggle_is_taken_as_written() {
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 7
[Statedef 7]
juggle = 5
[State 7, 1]
type = ChangeState
trigger1 = Time = 1
value = 8
[Statedef 8]
juggle = -3
[State 8, 1]
type = ChangeState
trigger1 = Time = 1
value = 9
[Statedef 9]
[State 9, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    assert_eq!(state.players[0].state_number(), 7);
    assert_eq!(state.players[0].attack.juggle, 5);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 8);
    assert_eq!(state.players[0].attack.juggle, -3, "as written");
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 9);
    assert_eq!(state.players[0].attack.juggle, -3, "not written, so kept");
}

#[test]
fn entering_a_state_that_doesnt_exist_clears_nothing() {
    // Follows Ikemen-GO: a state that doesn't exist has no statedef, so none of its
    // hitcountpersist or movehitpersist clears what the last state left.
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, go]
type = ChangeState
trigger1 = Var(9) = 1
value = 777
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.players[0].cells[cell::HIT_COUNT] = 7;
    state.players[0].cells[cell::MOVE_HIT] = 1;
    state.players[0].cells[cell::FIRST_VARIABLE + 9] = 1;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 777);
    assert_eq!(state.players[0].cells[cell::HIT_COUNT], 7);
    assert_ne!(state.players[0].cells[cell::MOVE_HIT], 0);
}

#[test]
fn a_statedef_velset_sets_each_component_it_writes_and_leaves_the_other() {
    // State 7 writes both, a very large negative one included; state 8 writes only x, so the y
    // state 7 gave stays.
    let states = "\
[Statedef 0]
[State 0, 1]
type = ChangeState
trigger1 = 1
value = 7
[Statedef 7]
physics = N
velset = -99999, -3
[State 7, 1]
type = ChangeState
trigger1 = Time = 1
value = 8
[Statedef 8]
physics = N
velset = 0
[State 8, 1]
type = Null
trigger1 = 0
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    assert_eq!(state.players[0].velocity, GameVector::new(-99999.0, -3.0));
    state.tick(&fight.data(), NOTHING);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 8);
    assert_eq!(state.players[0].velocity, GameVector::new(0.0, -3.0));
}

#[test]
fn width_writes_all_four_widths_each_time() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, both]
type = Width
trigger1 = 1
value = 30, 40
[State 0, edge]
type = Width
trigger1 = 1
edge = 5, 6
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.tick(&fight.data(), NOTHING);
    let width = state.players[0].width;
    assert_eq!((width.edge_front, width.edge_back), (5, 6));
    assert_eq!((width.player_front, width.player_back), (0, 0), "not written, so 0");
}

#[test]
fn attack_dist_is_a_whole_number() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, distance]
type = AttackDist
trigger1 = 1
value = 20.9
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].attack.guard_distance, 20.0);
}

/// A state 0 that sends a player on to state `number` with control, of type `state_type`, and
/// that state, in which nothing happens and nothing slows the player.
fn goes_on_to(number: i32, state_type: char) -> String {
    format!(
        "\
[Statedef 0]
type = S
physics = S
[State 0, on]
type = ChangeState
trigger1 = 1
value = {number}
ctrl = 1
[Statedef {number}]
type = {state_type}
physics = N
[State {number}, 1]
type = Null
trigger1 = 0
[Statedef 10]
type = C
physics = N
[State 10, 1]
type = Null
trigger1 = 0
"
    )
}

/// The state a run forward goes on in, which crouching doesn't stop.
const RUNNING_STATE: i32 = 100;

/// Follows Ikemen-GO: down held crouches a standing player that has control, stopping it, but
/// for one that runs forward, which goes on at its speed.
#[test]
fn crouching_from_a_run_keeps_the_runs_speed() {
    for (number, kept) in [(RUNNING_STATE, 3.0), (7, 0.0)] {
        let fight = Fight::new(&goes_on_to(number, 'S'));
        let mut state = fight.started();
        assert_eq!(state.players[0].state_number(), number);
        state.players[0].velocity.x = 3.0;
        state.tick(&fight.data(), first_holds(&[PlayerButton::Down]));
        assert_eq!(state.players[0].state_number(), 10, "from {number}");
        assert_eq!(state.players[0].velocity.x, kept, "from {number}");
    }
}

/// Follows Ikemen-GO: a crouching player with control that lets go of down stands up in state 12,
/// unless it is in 12 already, which it doesn't start over.
#[test]
fn letting_go_of_down_in_a_crouching_state_12_doesnt_start_it_over() {
    let fight = Fight::new(&goes_on_to(12, 'C'));
    let mut state = fight.started();
    assert_eq!(state.players[0].state_number(), 12);
    for _ in 0..3 {
        let time = state.players[0].time();
        state.tick(&fight.data(), NOTHING);
        assert_eq!(state.players[0].state_number(), 12);
        assert_eq!(state.players[0].time(), time + 1, "it goes on");
    }
}

/// A state 0 that turns nothing by itself and pushes no one, going on to state 7, which faces
/// the opponent on entry, on its third tick.
const FACES_P2_LATER: &str = "\
[Statedef 0]
[State 0, 1]
type = AssertSpecial
trigger1 = 1
flag = NoAutoTurn
[State 0, 2]
type = PlayerPush
trigger1 = 1
value = 0
[State 0, 3]
type = ChangeState
trigger1 = Time = 2
value = 7
[Statedef 7]
facep2 = 1
[State 7, 1]
type = PlayerPush
trigger1 = 1
value = 0
";

/// Follows Ikemen-GO: `facep2` turns a player only when its opponent is behind it, not at its
/// very place.
#[test]
fn facing_p2_doesnt_turn_a_player_at_the_opponents_very_place() {
    let fight = Fight::new(FACES_P2_LATER);
    let mut state = fight.started();
    state.players[0].position.x = state.players[1].position.x;
    state.tick(&fight.data(), NOTHING);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 7);
    assert_eq!(
        state.players[0].position.x, state.players[1].position.x,
        "nobody pushed"
    );
    assert_eq!(state.players[0].facing, Facing::Right);
}

/// The state an opponent lies knocked out in, and how long it has lain there.
const LYING_KNOCKED_OUT: i32 = 5150;
const LAIN: i32 = 3;

/// Follows Ikemen-GO: with no `P2`, as when its opponent lies knocked out, `facep2` faces the
/// last opponent the player had.
#[test]
fn facing_p2_with_none_faces_the_last_opponent() {
    let fight = Fight::new(FACES_P2_LATER);
    let mut state = fight.started();
    state.players[0].position.x = state.players[1].position.x + 30.0;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].opponent, Some(1));
    assert_eq!(state.players[0].facing, Facing::Right, "nothing turned it yet");
    state.players[1].cells[cell::STATE_NUMBER] = LYING_KNOCKED_OUT;
    state.players[1].cells[cell::TIME] = LAIN;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 7, "entered once its opponent lies");
    assert_eq!(state.players[0].opponent, None, "it lies knocked out");
    assert_eq!(state.players[0].last_opponent.map(|last| last.slot), Some(1));
    assert_eq!(state.players[0].facing, Facing::Left);
}

/// Follows Ikemen-GO, which keeps the last opponent by `ID`: a player that takes its slot after
/// it has gone isn't taken for it, so `facep2` with no `P2` turns to no one.
#[test]
fn facing_p2_with_none_doesnt_face_whoever_took_the_last_opponents_slot() {
    /// How far the `ID` of the one that takes the slot is from the last opponent's.
    const ANOTHER_ID: i32 = 100;
    let fight = Fight::new(&FACES_P2_LATER.replace("Time = 2", "Time = 3"));
    let mut state = fight.started();
    state.players[0].position.x = state.players[1].position.x + 30.0;
    state.tick(&fight.data(), NOTHING);
    state.players[1].cells[cell::STATE_NUMBER] = LYING_KNOCKED_OUT;
    state.players[1].cells[cell::TIME] = LAIN;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].opponent, None, "it lies knocked out");
    assert_eq!(
        state.players[0].faced_opponent(&state.players),
        Some(1),
        "the last opponent"
    );
    // Another player in its slot, lying as it did.
    state.players[1].cells[cell::ID] += ANOTHER_ID;
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].state_number(), 7);
    assert_eq!(state.players[0].last_opponent, None);
    assert_eq!(state.players[0].facing, Facing::Right, "it faced no one");
}

/// Counts in `var(0)` every tick it runs, and pauses as `pauses` says on the tick it says.
fn counts_and_pauses(pauses: &str) -> String {
    counting(pauses)
}

/// Follows Ikemen-GO: a super pause's `movetime` is how many of its ticks its player runs, from
/// the first after it was given.
#[test]
fn a_super_pause_lets_its_player_run_for_its_move_time() {
    let states =
        counts_and_pauses("[State 0, pause]\ntype = SuperPause\ntrigger1 = Time = 0\ntime = 10\nmovetime = 3\n");
    let fight = Fight::new(&states);
    let mut state = fight.started();
    assert_eq!(variable(&state, 0), 1);
    for _ in 0..10 {
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(variable(&state, 0), 4, "3 ticks of the pause's 10");
    state.tick(&fight.data(), NOTHING);
    assert_eq!(variable(&state, 0), 5, "the pause is over");
}

/// Follows Ikemen-GO: a super pause given while another holds the fight gives a tick less of
/// moving through it.
#[test]
fn a_super_pause_given_during_one_gives_a_tick_less_of_move_time() {
    let states = counts_and_pauses(
        "\
[State 0, first]
type = SuperPause
trigger1 = Time = 0
time = 10
movetime = 1
[State 0, second]
type = SuperPause
trigger1 = Time = 1
time = 10
movetime = 3
",
    );
    let fight = Fight::new(&states);
    let mut state = fight.started();
    for _ in 0..11 {
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(variable(&state, 0), 4, "1 tick of the first, 2 of the second");
    state.tick(&fight.data(), NOTHING);
    assert_eq!(variable(&state, 0), 5, "the second is over");
}

/// What a player has left of moving through pauses, the same for both kinds.
const MOVE_TIME_LEFT: MoveTimes = MoveTimes::in_both(4);

/// Follows Ikemen-GO: with no pause holding the fight, a player being hit loses what it had left
/// of moving through pauses; one that isn't keeps it.
#[test]
fn being_hit_out_of_a_pause_loses_what_was_left_of_move_time() {
    let fight = Fight::new("[Statedef 1]\n[State 1, 1]\ntype = Null\ntrigger1 = 0\n");
    let mut state = fight.started();
    state.players[0].move_times = MOVE_TIME_LEFT;
    state.players[1].move_times = MOVE_TIME_LEFT;
    state.players[0].cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::BeingHit);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].move_times, MoveTimes::NONE);
    assert_eq!(state.players[1].move_times, MOVE_TIME_LEFT);
}

/// Follows Ikemen-GO: `VarRangeSet` sets from `first`, 0 unless written, to `last`, the last
/// variable unless written, as far as there are variables; it sets nothing with a `first` below
/// 0 or past `last`, though its value is still worked out; and system variables are left alone.
#[test]
fn var_range_set_sets_what_there_is_of_its_range_and_nothing_of_a_wrong_one() {
    let states = "\
[Statedef 0]
type = S
physics = S
[State 0, system]
type = VarSet
trigger1 = Time = 0
sysvar(0) = 3
[State 0, everything]
type = VarRangeSet
trigger1 = Time = 0
value = 7
[State 0, floats past the last]
type = VarRangeSet
trigger1 = Time = 0
first = 38
last = 99
fvalue = 2.5
[State 0, below 0]
type = VarRangeSet
trigger1 = Time = 1
first = -1
last = 2
value = (var(59) := 9)
[State 0, first past last]
type = VarRangeSet
trigger1 = Time = 1
first = 5
last = 4
value = 1
[State 0, past every variable]
type = VarRangeSet
trigger1 = Time = 1
first = 60
last = 70
value = 1
";
    let fight = Fight::new(states);
    let mut state = fight.started();
    let player = &state.players[0];
    assert!((0..cell::VARIABLE_COUNT).all(|index| variable(&state, index) == 7));
    assert_eq!(
        player.cells[cell::FIRST_SYSTEM_VARIABLE],
        3,
        "a system variable is left alone"
    );
    assert_eq!(player.float_variables[37], 0.0);
    assert_eq!(&player.float_variables[38..], [2.5, 2.5], "the last two");
    state.tick(&fight.data(), NOTHING);
    assert_eq!(variable(&state, 59), 9, "the value was worked out");
    assert!(
        (0..59).all(|index| variable(&state, index) == 7),
        "nothing else was set"
    );
}

/// A state 0 that gives power and then a super pause with `parameters`.
fn super_pause_with(parameters: &str) -> String {
    format!(
        "\
[Statedef 0]
type = S
physics = S
[State 0, power]
type = PowerAdd
trigger1 = Time = 0
value = 500
[State 0, pause]
type = SuperPause
trigger1 = Time = 0
time = 5
{parameters}"
    )
}

/// Follows Ikemen-GO: a super pause adds its `poweradd`, plays its `sound` over every channel,
/// from `fight.snd` unless written `S`, and as the defaults say, darkens everything else and
/// can't be hit through it and on the tick after.
#[test]
fn a_super_pause_adds_power_plays_its_sound_and_does_what_it_is_told() {
    let fight = Fight::new(&super_pause_with(
        "poweradd = 250\nsound = S10, 2\nunhittable = 0\ndarken = 0\n",
    ));
    let mut state = fight.started();
    assert_eq!(state.players[0].power(), 750);
    let heard: Vec<_> = state
        .sounds
        .iter()
        .map(|sound| (sound.file, sound.sound, sound.channel))
        .collect();
    assert_eq!(heard, [(FightSoundFile::Character(0), SoundId::new(10, 2), None)]);
    assert_eq!(state.players[0].get_hit.unhittable_time, 0, "unhittable = 0");
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.pauses.kind_in_force(), Some(PauseKind::SuperPause));
    assert_eq!(state.pauses.darkened_by(), None, "darken = 0");

    let fight = Fight::new(&super_pause_with("sound = 10, 3\n"));
    let mut state = fight.started();
    assert_eq!(state.players[0].power(), 500);
    let heard: Vec<_> = state
        .sounds
        .iter()
        .map(|sound| (sound.file, sound.sound, sound.channel))
        .collect();
    assert_eq!(heard, [(FightSoundFile::Common, SoundId::new(10, 3), None)]);
    assert_eq!(
        state.players[0].get_hit.unhittable_time, 6,
        "its 5 ticks and the one after"
    );
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.pauses.darkened_by(), Some(0));
}
