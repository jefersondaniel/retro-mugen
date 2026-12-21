//! Training's rules, on state code written here for each: nobody is knocked out and the timer
//! doesn't run, idle players fill up, one lying knocked out gets up, and the dummy is played as
//! its settings say.
//!
//! Every character is 320 wide in a game 320 wide, so their units are the game's.

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_expressions::{cell, MoveType};
use mugen_fight::{
    ButtonSource, DummyControl, DummyDistance, DummySettings, DummyStance, FightData, FightRules,
    FightScreenDefinition, FightState, RoundPhase, TrainingRules, MOST_ROOT_PLAYERS,
};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_stages::StageDefinition;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

const GAME_WIDTH: u32 = 320;
const NOTHING: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];
/// Longer than anything here takes.
const PATIENCE: usize = 900;
const FULL_POWER: i32 = 3000;
/// The difficulty the dummy's AI page starts at.
const DIFFICULTY: i32 = 4;
/// The person's slot and the dummy's.
const PERSON: usize = 0;
const DUMMY: usize = 1;
/// Training's waits. Follows Ikemen-GO's training script: a root player's power is refilled once
/// it has had control for 60 ticks in a row, its life once it has gone 60 in a row without being
/// hit, and a player lying knocked out is stood up once it has lain there 90.
const POWER_WAIT: usize = 60;
const LIFE_WAIT: usize = 60;
const LYING_WAIT: usize = 90;
/// A tick either way, for where in a tick training's rules run against the player's own states.
const TICK_EITHER_WAY: usize = 1;
/// Ticks the dummy's script has to answer a change of its menu or of what is held.
const REACTION_TICKS: usize = 10;
/// Life low enough to see it come back.
const LOW_LIFE: i32 = 100;
/// The states of standing, of lying knocked out, and of getting up.
const STANDING: i32 = 0;
const LYING: i32 = 5150;
const GETTING_UP: i32 = 5120;
/// Both players' `ground.front`, between their positions when their bodies touch.
const FRONTS: f64 = 32.0;
/// The gap between bodies the dummy keeps within at the Close distance, in 240p units, which a
/// character 320 wide has as its own. Follows Ikemen-GO.
const CLOSE_GAP: f64 = 10.0;
/// The variable each character keeps what `AILevel` answers it of its enemy in.
const ENEMY_LEVEL: usize = 5;
/// The variable that, set to 1, keeps a character attacking in state 300 from then on.
const BUSY: usize = 6;

const STAGE: &str = "\
[Camera]
boundleft = -100
boundright = 100
[PlayerInfo]
p1startx = -70
p1facing = 1
p2startx = 70
p2facing = -1
leftbound = -1000
rightbound = 1000
[BGdef]
";

/// Rounds that start at once.
const ROUND: &str = "\
[Round]
start.waittime = 1
ctrl.time = 0
callfight.time = 0
";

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

const ACTIONS: &str = "\
[Begin Action 0]
Clsn2Default: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
";

/// What each character runs: `AILevel` into var(0), and the enemy's into var(5); var(1) = 1 takes
/// all its life; var(2) = 1 has it attack for ten ticks; var(3) = 1 lays it down in 5150; var(4)
/// makes a helper: 1 one that attacks, 2 one that stands idle, 3 one that lies in 5150.
const STATES: &str = "\
[Statedef -1]
[State -1, level]
type = VarSet
trigger1 = 1
v = 0
value = AILevel
[State -1, the enemy's level]
type = VarSet
trigger1 = 1
v = 5
value = enemy, AILevel
[State -1, hurt]
type = LifeAdd
trigger1 = var(1) = 1
value = -5000
[State -1, hurt done]
type = VarSet
trigger1 = var(1) = 1
v = 1
value = 0
[State -1, act]
type = ChangeState
trigger1 = var(2) = 1 && StateNo = 0
value = 200
[State -1, lie]
type = ChangeState
trigger1 = var(3) = 1 && StateNo = 0
value = 5150
[State -1, helper]
type = Helper
trigger1 = var(4) = 1 && NumHelper(9) = 0
id = 9
stateno = 300
[State -1, idle helper]
type = Helper
trigger1 = var(4) = 2 && NumHelper(8) = 0
id = 8
stateno = 0
[State -1, lying helper]
type = Helper
trigger1 = var(4) = 3 && NumHelper(7) = 0
id = 7
stateno = 5150
[State -1, busy]
type = ChangeState
trigger1 = var(6) = 1 && StateNo = 0
value = 300
[Statedef 0]
type = S
movetype = I
ctrl = 1
anim = 0
[State 0, 1]
type = Null
trigger1 = 0
[Statedef 200]
type = S
movetype = A
ctrl = 0
[State 200, done]
type = VarSet
trigger1 = Time = 0
v = 2
value = 0
[State 200, back]
type = ChangeState
trigger1 = Time >= 9
value = 0
ctrl = 1
[Statedef 5150]
type = L
movetype = H
physics = N
ctrl = 0
[State 5150, done]
type = VarSet
trigger1 = Time = 0
v = 3
value = 0
[Statedef 300]
type = S
movetype = A
ctrl = 0
[State 300, stay]
type = Null
trigger1 = 0
[Statedef 5120]
type = S
movetype = I
physics = S
[State 5120, up]
type = ChangeState
trigger1 = Time >= 5
value = 0
ctrl = 1
";

fn character() -> CharacterData {
    let commands = CommandList::from_text(&TextFile::default(), mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    let mut cursor = StateFileCursor::new(TextFile::parse(STATES), true);
    builder.advance(&mut cursor, usize::MAX).unwrap();
    let constants = TextFile::parse(CONSTANTS);
    CharacterData::new(
        Size::new(GAME_WIDTH, GAME_WIDTH * 3 / 4),
        CharacterSize::from_text(&constants, mugen_text::NO_LANGUAGE),
        PlayerConstants::from_text(&constants, GAME_WIDTH, mugen_text::NO_LANGUAGE).unwrap(),
        AnimationFile::from_text(&TextFile::parse(ACTIONS)),
        commands,
        builder.finish(),
        GAME_WIDTH,
    )
    .unwrap()
}

struct Training {
    stage: StageDefinition,
    fight_screen: FightScreenDefinition,
    character: CharacterData,
}

impl Training {
    fn new() -> Self {
        Self {
            stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(ROUND)),
            character: character(),
        }
    }

    fn data(&self) -> FightData<'_> {
        FightData::versus(
            &self.stage,
            &self.fight_screen,
            [&self.character, &self.character],
            Size::new(GAME_WIDTH, GAME_WIDTH * 3 / 4),
        )
    }

    /// The person on the first side, the dummy on the second, with the stock 99 counts that
    /// training doesn't use.
    fn start(&self) -> FightState {
        let rules = FightRules {
            training: Some(TrainingRules {
                dummy_side: DUMMY,
                dummy_level: DIFFICULTY,
            }),
            ..FightRules::default()
        };
        let mut state = FightState::new(self.data(), Random::new(1), 99).with_rules(self.data(), rules);
        for _ in 0..PATIENCE {
            state.tick(&self.data(), NOTHING);
            if state.round.fight_ticks().is_some_and(|ticks| ticks > 1) {
                return state;
            }
        }
        panic!("never fighting");
    }

    fn ticks(&self, state: &mut FightState, ticks: usize) {
        for _ in 0..ticks {
            state.tick(&self.data(), NOTHING);
        }
    }
}

/// Whoever plays the dummy when the computer does, as far as the fight can tell: buttons for it
/// from outside, here a few that follow the fight's tick, so that a fight gone back to an earlier
/// tick is pressed the same again.
struct OtherHands;

impl OtherHands {
    fn holds(tick: u32) -> ButtonSet {
        match tick % 24 {
            0..=5 => ButtonSet::EMPTY.with(PlayerButton::Right),
            6..=9 => ButtonSet::EMPTY.with(PlayerButton::Down).with(PlayerButton::B),
            10..=11 => ButtonSet::EMPTY.with(PlayerButton::Up),
            _ => ButtonSet::EMPTY,
        }
    }
}

impl ButtonSource for OtherHands {
    fn hold(&mut self, fight: &FightState, _data: &FightData, by_root: &mut [ButtonSet; MOST_ROOT_PLAYERS]) {
        if fight
            .training_dummy()
            .is_some_and(|dummy| dummy.control == DummyControl::Computer)
        {
            by_root[DUMMY] = Self::holds(fight.tick);
        }
    }
}

fn var(state: &FightState, slot: usize, index: usize) -> i32 {
    state.players[slot].cells[cell::FIRST_VARIABLE + index]
}

fn set_var(state: &mut FightState, slot: usize, index: usize, value: i32) {
    state.players[slot].cells[cell::FIRST_VARIABLE + index] = value;
}

/// Ticks until `done`, giving how many it took.
fn ticks_until(training: &Training, state: &mut FightState, what: &str, done: impl Fn(&FightState) -> bool) -> usize {
    for count in 1..=PATIENCE {
        state.tick(&training.data(), NOTHING);
        if done(state) {
            return count;
        }
    }
    panic!("never {what}");
}

/// Whether `ticks` is training's `wait`, give or take where in a tick its rules run.
fn is_the_wait(ticks: usize, wait: usize) -> bool {
    (wait - TICK_EITHER_WAY..=wait + TICK_EITHER_WAY).contains(&ticks)
}

/// Whether, within the ticks its script has to answer, what the dummy holds comes to what `holds`
/// asks for, the people holding `held` meanwhile.
fn dummy_holds_within(
    training: &Training,
    state: &mut FightState,
    held: [ButtonSet; 2],
    holds: impl Fn(ButtonSet) -> bool,
) -> bool {
    for _ in 0..REACTION_TICKS {
        state.tick(&training.data(), held);
        if holds(state.input.players[DUMMY].held) {
            return true;
        }
    }
    false
}

#[test]
fn nobody_is_knocked_out_and_the_round_never_ends() {
    let training = Training::new();
    let mut state = training.start();
    assert_eq!(state.round.time_left, -1, "no time limit");
    // What would take all its life takes it all, and knocks no one out. Follows Ikemen-GO, which
    // keeps no floor under life in training.
    set_var(&mut state, DUMMY, 1, 1);
    training.ticks(&mut state, 1);
    assert_eq!(state.players[DUMMY].life(), 0);
    assert_eq!(state.players[DUMMY].cells[cell::ALIVE], 1);
    training.ticks(&mut state, PATIENCE);
    assert_eq!(state.round.phase(), RoundPhase::Fight);
    assert_eq!(state.round.result(), None);
    assert_eq!(state.score.wins, [0, 0]);
    assert_eq!(state.score.round_number, 1);
    assert_eq!(state.players[DUMMY].cells[cell::ALIVE], 1);
}

/// A player gets its power back once it has had control for training's wait, which an attack,
/// without control, starts again; and its life once it has gone the wait without being hit,
/// which lying hit, longer than the wait, starts again.
#[test]
fn idle_players_get_their_power_and_life_back_after_training_waits() {
    let training = Training::new();
    let mut state = training.start();
    state.players[PERSON].cells[cell::POWER] = 0;
    set_var(&mut state, PERSON, 2, 1);
    ticks_until(&training, &mut state, "attacking", |state| {
        state.players[PERSON].state_number() == 200
    });
    ticks_until(&training, &mut state, "back in control", |state| {
        state.players[PERSON].has_control()
    });
    assert_eq!(state.players[PERSON].power(), 0, "none while it attacked");
    let waited = ticks_until(&training, &mut state, "its power back", |state| {
        state.players[PERSON].power() == FULL_POWER
    });
    assert!(
        is_the_wait(waited, POWER_WAIT),
        "power back after {waited} ticks in control"
    );

    set_var(&mut state, PERSON, 3, 1);
    ticks_until(&training, &mut state, "lying", |state| {
        state.players[PERSON].state_number() == LYING
    });
    state.players[PERSON].cells[cell::LIFE] = LOW_LIFE;
    ticks_until(&training, &mut state, "no longer hit", |state| {
        state.players[PERSON].move_type() != MoveType::BeingHit
    });
    assert_eq!(state.players[PERSON].life(), LOW_LIFE, "none while it lay hit");
    let full = state.players[PERSON].life_maximum();
    let waited = ticks_until(&training, &mut state, "its life back", |state| {
        state.players[PERSON].life() == full
    });
    assert!(is_the_wait(waited, LIFE_WAIT), "life back after {waited} ticks unhit");
}

#[test]
fn power_given_back_is_the_sides_and_its_helpers_read_it() {
    let training = Training::new();
    let mut state = training.start();
    set_var(&mut state, PERSON, 4, 1);
    training.ticks(&mut state, 1);
    let helper = state
        .players
        .in_use()
        .find(|&slot| state.players[slot].helper.is_some_and(|helper| helper.id == 9))
        .expect("its helper");
    state.players[PERSON].cells[cell::POWER] = 0;
    state.players[helper].cells[cell::POWER] = 0;
    for _ in 0..PATIENCE {
        training.ticks(&mut state, 1);
        if state.players[PERSON].power() == FULL_POWER {
            break;
        }
    }
    assert_eq!(state.players[PERSON].power(), FULL_POWER);
    assert_eq!(
        state.players[helper].power(),
        FULL_POWER,
        "the helper reads its side's power"
    );
}

/// A player lying knocked out is sent to its get-up state once it has lain training's wait, by a
/// change of state as any other, with the life it had: only the life wait gives it more.
/// Follows Ikemen-GO.
#[test]
fn one_lying_knocked_out_gets_up_after_training_wait() {
    let training = Training::new();
    let mut state = training.start();
    set_var(&mut state, DUMMY, 3, 1);
    ticks_until(&training, &mut state, "lying", |state| {
        state.players[DUMMY].state_number() == LYING
    });
    state.players[DUMMY].cells[cell::LIFE] = LOW_LIFE;
    let lain = ticks_until(&training, &mut state, "getting up", |state| {
        state.players[DUMMY].state_number() == GETTING_UP
    });
    assert!(is_the_wait(lain, LYING_WAIT), "up after {lain} ticks lying");
    let player = &state.players[DUMMY];
    assert_eq!(
        player.cells[cell::PREVIOUS_STATE_NUMBER],
        LYING,
        "changed from where it lay"
    );
    assert!(player.time() <= 1, "its time starts again: {}", player.time());
    assert_eq!(player.life(), LOW_LIFE, "with the life it had");
    ticks_until(&training, &mut state, "standing", |state| {
        state.players[DUMMY].state_number() == STANDING
    });
}

#[test]
fn the_dummy_answers_ai_level_and_is_played_as_its_settings_say() {
    let training = Training::new();
    let mut state = training.start();
    let settings = state.training_dummy().unwrap();
    // Until the menu says otherwise, the dummy's script plays it. Follows Ikemen-GO, whose menu
    // starts on Cooperative.
    assert_eq!(settings.control, DummyControl::Cooperative);
    assert_eq!(settings.ai_level, DIFFICULTY);
    assert_eq!(var(&state, DUMMY, 0), 0);
    // Manual: the other person's keys.
    state.set_training_dummy(DummySettings {
        control: DummyControl::Manual,
        ..settings
    });
    let second_crouches = [ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::Down)];
    state.tick(&training.data(), second_crouches);
    assert!(state.input.players[DUMMY].held.contains(PlayerButton::Down));
    assert_eq!(var(&state, PERSON, ENEMY_LEVEL), 0, "a person plays the dummy");

    // The computer: whatever holds the buttons of root players no person plays, at the AI page's
    // level, which `AILevel` doesn't answer the dummy. Who asks of its enemy is told.
    state.set_training_dummy(DummySettings {
        control: DummyControl::Computer,
        ai_level: 6,
        ..settings
    });
    let pressed = OtherHands::holds(state.tick);
    state.tick_with(&training.data(), second_crouches, &mut OtherHands);
    assert_eq!(state.input.players[DUMMY].held, pressed, "not the other person's keys");
    assert_eq!(var(&state, DUMMY, 0), 0);
    assert_eq!(var(&state, PERSON, ENEMY_LEVEL), 6, "the AI page's level");
    assert_eq!(var(&state, DUMMY, ENEMY_LEVEL), 0, "a person plays the other");

    // Cooperative: the script holds the menu's stance while the other person holds no direction,
    // and lets a direction the other person holds go first. Follows Ikemen-GO.
    state.set_training_dummy(DummySettings {
        control: DummyControl::Cooperative,
        stance: DummyStance::Crouch,
        ..settings
    });
    assert!(
        dummy_holds_within(&training, &mut state, NOTHING, |held| {
            held.contains(PlayerButton::Down)
        }),
        "crouching"
    );
    // The dummy faces left: right is back.
    let second_backs = [ButtonSet::EMPTY, ButtonSet::EMPTY.with(PlayerButton::Right)];
    assert!(
        dummy_holds_within(&training, &mut state, second_backs, |held| {
            held.contains(PlayerButton::Right) && !held.contains(PlayerButton::Down)
        }),
        "the other person's direction instead"
    );

    // Close: it walks forward, to its left, while more than the gap lies between their bodies,
    // and stops within it. Follows Ikemen-GO.
    state.set_training_dummy(DummySettings {
        control: DummyControl::Cooperative,
        stance: DummyStance::Stand,
        distance: DummyDistance::Close,
        ..settings
    });
    assert!(
        dummy_holds_within(&training, &mut state, NOTHING, |held| {
            held.contains(PlayerButton::Left)
        }),
        "forward, from afar"
    );
    let person_x = state.players[PERSON].position.x;
    state.players[DUMMY].position.x = person_x + FRONTS + CLOSE_GAP / 2.0;
    assert!(
        dummy_holds_within(&training, &mut state, NOTHING, |held| {
            !held.contains(PlayerButton::Left) && !held.contains(PlayerButton::Right)
        }),
        "close enough"
    );
}

/// What rollback does, with the dummy played from outside the fight, as the computer plays it,
/// then by its script.
#[test]
fn a_restored_training_tick_replays_to_the_same_states() {
    let training = Training::new();
    let mut state = training.start();
    let settings = state.training_dummy().unwrap();
    state.set_training_dummy(DummySettings {
        control: DummyControl::Computer,
        ..settings
    });
    training.ticks(&mut state, 40);
    let saved = state.clone();
    let mut first_run = Vec::new();
    for tick in 0..120 {
        if tick == 60 {
            state.set_training_dummy(DummySettings {
                control: DummyControl::Cooperative,
                stance: DummyStance::AirJump,
                ..settings
            });
        }
        state.tick_with(&training.data(), NOTHING, &mut OtherHands);
        first_run.push(state.clone());
    }
    state.clone_from(&saved);
    for (tick, expected) in first_run.iter().enumerate() {
        if tick == 60 {
            state.set_training_dummy(DummySettings {
                control: DummyControl::Cooperative,
                stance: DummyStance::AirJump,
                ..settings
            });
        }
        state.tick_with(&training.data(), NOTHING, &mut OtherHands);
        assert_eq!(&state, expected, "tick {tick}");
    }
}

/// The slot of the person's helper with `id`, made by setting the person's var(4) to `kind`.
fn made_helper(training: &Training, state: &mut FightState, kind: i32, id: i32) -> usize {
    set_var(state, PERSON, 4, kind);
    training.ticks(state, 1);
    state
        .players
        .in_use()
        .find(|&slot| state.players[slot].helper.is_some_and(|helper| helper.id == id))
        .expect("its helper")
}

/// Training refills root players only: an idle helper keeps the life it has. Follows Ikemen-GO.
#[test]
fn an_idle_helper_gets_none_of_its_life_back() {
    let training = Training::new();
    let mut state = training.start();
    let idle = made_helper(&training, &mut state, 2, 8);
    state.players[idle].cells[cell::LIFE] = LOW_LIFE;
    training.ticks(&mut state, LIFE_WAIT * 3);
    assert_eq!(state.players[idle].move_type(), MoveType::Idle, "idle all along");
    assert_eq!(state.players[idle].life(), LOW_LIFE);
}

/// A helper lying knocked out is stood up as a root player is, after the same wait, with the
/// life it had. Follows Ikemen-GO, whose rule for it isn't kept to root players.
#[test]
fn a_helper_lying_knocked_out_gets_up_as_a_root_player_does() {
    let training = Training::new();
    let mut state = training.start();
    let lying = made_helper(&training, &mut state, 3, 7);
    assert_eq!(state.players[lying].state_number(), LYING);
    state.players[lying].cells[cell::LIFE] = LOW_LIFE;
    let lain = ticks_until(&training, &mut state, "the helper getting up", |state| {
        state.players[lying].state_number() == GETTING_UP
    });
    assert!(is_the_wait(lain, LYING_WAIT), "up after {lain} ticks lying");
    assert_eq!(state.players[lying].cells[cell::PREVIOUS_STATE_NUMBER], LYING);
    ticks_until(&training, &mut state, "the helper standing", |state| {
        state.players[lying].state_number() == STANDING
    });
    training.ticks(&mut state, LIFE_WAIT * 2);
    assert_eq!(state.players[lying].life(), LOW_LIFE, "with the life it had, no more");
}

/// Only a root player's idleness fills its side's power: a helper idle while its root player
/// is kept busy fills none.
#[test]
fn a_helper_idle_while_its_root_player_is_busy_fills_no_power() {
    let training = Training::new();
    let mut state = training.start();
    set_var(&mut state, PERSON, BUSY, 1);
    let idle = made_helper(&training, &mut state, 2, 8);
    assert_eq!(state.players[PERSON].state_number(), 300, "busy");
    state.players[PERSON].cells[cell::POWER] = 0;
    state.players[idle].cells[cell::LIFE] = 1;
    training.ticks(&mut state, PATIENCE);
    assert_eq!(state.players[PERSON].move_type(), MoveType::Attack, "still busy");
    assert_eq!(state.players[idle].move_type(), MoveType::Idle, "still idle");
    assert_eq!(state.players[PERSON].power(), 0, "no power from the helper");
    assert_eq!(
        state.players[idle].life(),
        1,
        "nor its own life: training refills root players only"
    );
}
