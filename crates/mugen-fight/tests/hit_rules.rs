//! The rules for which hits land, and what they do, on state code written here for each rule:
//! priority when two attacks meet, juggle points, `HitOverride`, `NotHitBy`, reversals, knockouts
//! and a guard that would kill.
//!
//! Both characters are 320 wide in a game 320 wide, so their units are the game's. Each attacks
//! with `x`: a box from 10 to 40 in front of it, on a body from -16 to 16, whose `HitDef` comes
//! on the tick after the button, so that an opponent sees it coming and can guard. They stand 40
//! apart, so each reaches the other.

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_expressions::{cell, MoveType, StateType};
use mugen_fight::{
    FightData, FightScreenDefinition, FightSoundChannel, FightSoundFile, FightState, HoldTime, PauseKind, PlayerInSlot,
    RoundPhase, StoppedSounds, WinIcon,
};
use mugen_geometry::{GameVector, Size};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_sounds::SoundId;
use mugen_stages::StageDefinition;
use mugen_states::{HitType, StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

const GAME_WIDTH: u32 = 320;
const FULL_LIFE: i32 = 1000;
/// `airjuggle` below.
const AIR_JUGGLE: i32 = 15;
const ATTACK_DAMAGE: i32 = 50;
const GUARD_DAMAGE: i32 = 10;
/// Close enough for each one's attack to reach the other.
const FIRST_X: f64 = 30.0;
const SECOND_X: f64 = 70.0;
const STANDING: i32 = 0;
const ATTACKING: i32 = 200;
const HIT_SHAKE: i32 = 5000;
const GUARD_SHAKE: i32 = 150;
const OVERRIDDEN: i32 = 900;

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

/// What both characters have: standing, being hit, guarding, and an attack whose priority, cost
/// in juggle points and what it can hit are filled in.
fn states(priority: &str, juggle: i32, extra_state_0: &str) -> String {
    states_with(priority, juggle, extra_state_0, "")
}

/// [`states`], with `extra_state_200` run in the attack's state after its `HitDef`.
fn states_with(priority: &str, juggle: i32, extra_state_0: &str, extra_state_200: &str) -> String {
    format!(
        "\
[Statedef 0]
type = S
movetype = I
physics = S
anim = 0
[State 0, attack]
type = ChangeState
trigger1 = command = \"x\"
value = 200
{extra_state_0}
[Statedef 200]
type = S
movetype = A
physics = S
anim = 200
ctrl = 0
juggle = {juggle}
[State 200, hit]
type = HitDef
trigger1 = Time = 1
attr = S, NA
damage = {ATTACK_DAMAGE}, {GUARD_DAMAGE}
priority = {priority}
hitflag = MAF
guardflag = MA
pausetime = 0, 0
ground.velocity = 0
ground.hittime = 60
guard.velocity = 0
sparkno = -1
guard.sparkno = -1
fall = 1
{extra_state_200}
[State 200, done]
type = ChangeState
trigger1 = Time = 3
value = 0
ctrl = 1
[Statedef 5000]
type = S
movetype = H
physics = S
anim = 0
[State 5000, 1]
type = ChangeState
trigger1 = HitOver
value = 0
ctrl = 1
[Statedef 120]
type = S
movetype = I
physics = S
[State 120, 1]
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
[Statedef 150]
type = S
movetype = H
physics = S
anim = 0
[State 150, 1]
type = ChangeState
trigger1 = HitOver
value = 130
[Statedef 900]
type = S
movetype = I
physics = S
anim = 0
[State 900, 1]
type = Null
trigger1 = 0
"
    )
}

fn character(states: &str) -> CharacterData {
    character_with_commands(states, COMMANDS)
}

/// [`character`], with its own `.cmd`.
fn character_with_commands(states: &str, commands: &str) -> CharacterData {
    character_in(states, commands, GAME_WIDTH)
}

/// [`character`], `local_width` units wide, so each unit is `GAME_WIDTH / local_width` of the
/// game's.
fn character_in(states: &str, commands: &str, local_width: u32) -> CharacterData {
    let commands = CommandList::from_text(&TextFile::parse(commands), mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    let mut cursor = StateFileCursor::new(TextFile::parse(states), true);
    builder.advance(&mut cursor, usize::MAX).unwrap();
    let constants = TextFile::parse(CONSTANTS);
    CharacterData::new(
        Size::new(local_width, local_width * 3 / 4),
        CharacterSize::from_text(&constants, mugen_text::NO_LANGUAGE),
        PlayerConstants::from_text(&constants, local_width, mugen_text::NO_LANGUAGE).unwrap(),
        AnimationFile::from_text(&TextFile::parse(ACTIONS)),
        commands,
        builder.finish(),
        GAME_WIDTH,
    )
    .unwrap()
}

/// A `[Round]` whose call takes no time and that gives control on the fight's first tick. Follows
/// Ikemen-GO: a skipped intro lands in the round's call, which this makes end on that same tick.
const CONTROL_AT_ONCE: &str = "[Round]\nctrl.time = 0\nround.time = 0\ncallfight.time = 0\n";

/// A `[Round]` whose call takes no time, with control given as `ctrl.time`'s default says. Follows
/// Ikemen-GO: a skipped intro lands in the round's call, which this makes end on that same tick.
const CALL_AT_ONCE: &str = "[Round]\nround.time = 0\ncallfight.time = 0\n";

struct Fight {
    stage: StageDefinition,
    fight_screen: FightScreenDefinition,
    first: CharacterData,
    second: CharacterData,
}

impl Fight {
    fn new(first: &str, second: &str) -> Self {
        Self {
            stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
            // Control comes as the fight starts: written, so the tests don't hang on the default.
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(CONTROL_AT_ONCE)),
            first: character(first),
            second: character(second),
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

    /// Both standing in control, close enough to reach each other.
    fn started(&self) -> FightState {
        let mut state = FightState::new(self.data(), Random::new(1), 99);
        state.skip_intro();
        for _ in 0..3 {
            state.tick(&self.data(), [ButtonSet::EMPTY; 2]);
        }
        state.players[0].position.x = FIRST_X;
        state.players[1].position.x = SECOND_X;
        assert_eq!(state.players[0].state_number(), STANDING);
        assert_eq!(state.players[1].state_number(), STANDING);
        state
    }

    /// Both standing in control once the round's fight has started, close enough to reach each
    /// other: for the tests of guarding, which needs control.
    fn fighting(&self) -> FightState {
        let mut state = FightState::new(self.data(), Random::new(1), 99);
        state.skip_intro();
        let in_control = |state: &FightState| {
            state.round.phase() == RoundPhase::Fight && (0..2).all(|side| state.players[side].has_control())
        };
        for _ in 0..UNTIL_THE_FIGHT {
            if in_control(&state) {
                break;
            }
            state.tick(&self.data(), [ButtonSet::EMPTY; 2]);
        }
        assert!(in_control(&state), "the fight never started");
        state.players[0].position.x = FIRST_X;
        state.players[1].position.x = SECOND_X;
        assert_eq!(state.players[0].state_number(), STANDING);
        assert_eq!(state.players[1].state_number(), STANDING);
        state
    }
}

/// The most ticks [`Fight::fighting`] waits for the round's fight to start.
const UNTIL_THE_FIGHT: usize = 600;

fn held(buttons: &[PlayerButton]) -> ButtonSet {
    buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button))
}

const X: &[PlayerButton] = &[PlayerButton::X];
const NONE: &[PlayerButton] = &[];
/// Back, for the second player, who faces left.
const BACK: &[PlayerButton] = &[PlayerButton::Right];

fn tick(fight: &Fight, state: &mut FightState, first: &[PlayerButton], second: &[PlayerButton]) {
    state.tick(&fight.data(), [held(first), held(second)]);
}

fn life(state: &FightState, side: usize) -> i32 {
    state.players[side].cells[cell::LIFE]
}

fn move_hit(state: &FightState, side: usize) -> i32 {
    state.players[side].cells[cell::MOVE_HIT]
}

/// The button, then the tick its `HitDef` comes on, which is when it can hit.
fn attack(fight: &Fight, state: &mut FightState, first: &[PlayerButton], second: &[PlayerButton]) {
    tick(fight, state, first, second);
    tick(fight, state, NONE, if second == X { NONE } else { second });
}

/// Who was hit when both attack on the same tick, with these priorities.
fn trade(first_priority: &str, second_priority: &str) -> [bool; 2] {
    let fight = Fight::new(&states(first_priority, 0, ""), &states(second_priority, 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, X, X);
    assert_eq!(state.players[0].state_number(), ATTACKING);
    assert_eq!(state.players[1].state_number(), ATTACKING);
    tick(&fight, &mut state, NONE, NONE);
    [0, 1].map(|side| state.players[side].state_number() == HIT_SHAKE)
}

#[test]
fn two_attacks_that_meet_trade_or_not_by_their_priority() {
    assert_eq!(trade("4, Hit", "4, Hit"), [true, true], "equal hits trade");
    assert_eq!(trade("5, Hit", "4, Hit"), [false, true], "the higher wins");
    assert_eq!(trade("4, Hit", "5, Hit"), [true, false], "the higher wins");
    assert_eq!(trade("4, Hit", "4, Miss"), [false, true], "a hit beats a miss");
    assert_eq!(trade("4, Miss", "4, Miss"), [false, false], "misses miss each other");
    assert_eq!(trade("4, Hit", "4, Dodge"), [false, false], "a dodge stops both");
    assert_eq!(trade("4, Dodge", "4, Dodge"), [false, false]);
    assert_eq!(
        trade("5, Miss", "4, Hit"),
        [false, true],
        "priority first, whatever the kind"
    );
}

/// [`hit_with`], whose attack is a throw.
fn throwing_with(parameters: &str) -> String {
    hit_with(parameters).replacen("attr = S, NA", "attr = S, NT", 1)
}

/// The fight on the tick both attacks reach each other, with `random` deciding what chance does.
fn both_attack(first: &str, second: &str, random: Random) -> FightState {
    let fight = Fight::new(first, second);
    let mut state = fight.started();
    tick(&fight, &mut state, X, X);
    assert_eq!([0, 1].map(|side| state.players[side].state_number()), [ATTACKING; 2]);
    state.random = random;
    tick(&fight, &mut state, NONE, NONE);
    state
}

/// Whether each side's attack landed as a hit.
fn landed(state: &FightState) -> [bool; 2] {
    [0, 1].map(|side| move_hit(state, side) != 0)
}

/// Two generators whose next number falls in the low half and the high half of its range.
fn generators_of_both_halves() -> [Random; 2] {
    let generators = [1, 100_000].map(Random::new);
    let halves = generators.map(|mut random| random.new_int(0, 1));
    assert_eq!(halves, [0, 1]);
    generators
}

/// Follows the documentation: in a tie where nobody hits, both `HitDef`s stay enabled.
#[test]
fn attacks_that_miss_each_other_stay_on() {
    for class in ["Miss", "Dodge"] {
        let states = states(&format!("4, {class}"), 0, "");
        let state = both_attack(&states, &states, Random::new(1));
        assert_eq!(landed(&state), [false, false], "{class}");
        assert!(state.players[..2].iter().all(|player| player.attack.active), "{class}");
    }
}

/// Follows Ikemen-GO: being hit costs a player none of its targets.
#[test]
fn two_players_that_hit_each_other_each_have_the_other_as_their_target() {
    let states = states("4, Hit", 0, "");
    let fight = Fight::new(&states, &states);
    let mut state = both_attack(&states, &states, Random::new(1));
    for moment in ["as they hit", "on the tick after"] {
        let targets = [0, 1].map(|side| {
            let targets = &state.players[side].attack.targets;
            targets.iter().map(|target| target.id).collect::<Vec<_>>()
        });
        let [first_id, second_id] = [0, 1].map(|side| state.players[side].id());
        assert_eq!(targets, [vec![second_id], vec![first_id]], "{moment}");
        tick(&fight, &mut state, NONE, NONE);
    }
}

/// Follows Ikemen-GO: of two throws of class `Hit`, either can land, and only one does, whichever
/// side threw first.
#[test]
fn of_two_throws_that_reach_each_other_chance_lets_one_land() {
    let throws = throwing_with("p1stateno = 900\np2stateno = 900\np2getp1state = 0");
    let results = generators_of_both_halves().map(|random| landed(&both_attack(&throws, &throws, random)));
    assert_eq!(results, [[false, true], [true, false]]);

    // A throw of a higher priority needs no chance, and neither do two that miss each other.
    for random in generators_of_both_halves() {
        let higher = throws.replacen("4, Hit", "5, Hit", 1);
        assert_eq!(landed(&both_attack(&higher, &throws, random)), [true, false]);
        assert_eq!(landed(&both_attack(&throws, &higher, random)), [false, true]);
        let missing = throws.replacen("4, Hit", "4, Miss", 1);
        assert_eq!(landed(&both_attack(&missing, &missing, random)), [false, false]);
    }
}

/// Follows Ikemen-GO: an attack of `hitonce = 1` tried before a throw gets past it by chance too.
#[test]
fn a_hitonce_attack_gets_past_the_throw_tried_after_it_by_chance() {
    let hits_once = hit_with("hitonce = 1");
    let throws = throwing_with("p1stateno = 900");
    let results = generators_of_both_halves().map(|random| landed(&both_attack(&hits_once, &throws, random)));
    assert_eq!(results, [[false, true], [true, false]]);
}

/// The generator is drawn from once for two throws and not at all for other attacks, so what
/// state code reads of `Random` afterwards doesn't hang on attacks that needed no chance.
#[test]
fn only_attacks_left_to_chance_draw_from_the_fights_generator() {
    let hits = states("4, Hit", 0, "");
    let throws = throwing_with("");
    let before = Random::new(1);
    let mut drawn_once = before;
    drawn_once.random();
    assert_eq!(both_attack(&throws, &throws, before).random, drawn_once);
    assert_eq!(both_attack(&hits, &hits, before).random, before);
    assert_eq!(both_attack(&throws, &hits, before).random, before);
    assert_eq!(both_attack(&hits, &throws, before).random, before);
}

/// Follows Ikemen-GO: the lower `ID` is tried first. Once it lands, it is changing to its
/// `p1stateno` and no hit of another's takes it out of there; and an attack with `p1stateno` is
/// lost once its player is hit.
#[test]
fn an_attack_with_p1stateno_never_trades() {
    let plain = states("4, Hit", 0, "");
    let changes_state = hit_with("p1stateno = 900");
    let states_after = |first: &str, second: &str| {
        let state = both_attack(first, second, Random::new(1));
        [0, 1].map(|side| state.players[side].state_number())
    };
    assert_eq!(states_after(&changes_state, &plain), [OVERRIDDEN, HIT_SHAKE]);
    assert_eq!(states_after(&plain, &changes_state), [ATTACKING, HIT_SHAKE]);
    assert_eq!(states_after(&changes_state, &changes_state), [OVERRIDDEN, HIT_SHAKE]);
    assert_eq!(
        states_after(&plain, &throwing_with("p1stateno = 900")),
        [ATTACKING, HIT_SHAKE],
        "a throw tried after a hit"
    );
}

/// A projectile misses a target that a hit's `p2stateno` put in a state on the same tick, the
/// target's own state too. Follows Ikemen-GO.
#[test]
fn a_projectile_misses_a_target_a_hit_has_just_put_in_a_state() {
    const PROJECTILE_DAMAGE: i32 = 7;
    let fires = format!(
        "[State 200, fire]\ntype = Projectile\ntrigger1 = Time = 1\nprojanim = 200\nattr = S, NP\n\
         damage = {PROJECTILE_DAMAGE}\nhitflag = MAF\npausetime = 0, 0\nsparkno = -1\n"
    );
    for (given, state_after, projectile_lands) in [
        ("", HIT_SHAKE, true),
        ("p2stateno = 900\np2getp1state = 0", OVERRIDDEN, false),
        ("p2stateno = 900", OVERRIDDEN, false),
    ] {
        let attacker =
            states_with("4, Hit", 0, "", &fires).replacen("attr = S, NA", &format!("attr = S, NA\n{given}"), 1);
        let fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
        let mut state = fight.started();
        attack(&fight, &mut state, X, NONE);
        assert_eq!(state.players[1].state_number(), state_after, "{given:?}");
        // What this tick's hits take, which comes off the life on the next.
        let taken = ATTACK_DAMAGE + if projectile_lands { PROJECTILE_DAMAGE } else { 0 };
        assert_eq!(state.players[1].get_hit.damage, taken, "{given:?}");
    }
}

#[test]
fn each_hit_that_makes_a_target_fall_costs_its_juggle_points() {
    // Each attack costs 10 of the 15 points the target starts with: the first lands, which
    // leaves 5, and the second can't.
    let fight = Fight::new(&states("4, Hit", 10, ""), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
    let target = state.players[0].attack.targets[0];
    assert_eq!(target.juggle_points, AIR_JUGGLE - 10);
    for _ in 0..4 {
        tick(&fight, &mut state, NONE, NONE);
    }
    assert_eq!(state.players[0].state_number(), STANDING);
    let life_after_one = life(&state, 1);
    assert_eq!(life_after_one, FULL_LIFE - ATTACK_DAMAGE);
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[0].state_number(), ATTACKING);
    assert_eq!(move_hit(&state, 0), 0, "out of juggle points");
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(life(&state, 1), life_after_one);

    // Costing 5 each, three land, which use all 15, and the fourth can't.
    let fight = Fight::new(&states("4, Hit", 5, ""), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    for round in 1..=4 {
        attack(&fight, &mut state, X, NONE);
        let landed = move_hit(&state, 0) != 0;
        assert_eq!(landed, round <= 3, "attack {round} of 5 points each, from 15");
        for _ in 0..4 {
            tick(&fight, &mut state, NONE, NONE);
        }
    }
    assert_eq!(life(&state, 1), FULL_LIFE - 3 * ATTACK_DAMAGE);
}

#[test]
fn a_hit_override_takes_the_target_to_its_own_state_without_damage() {
    let override_hits = "\
[State 0, override]
type = HitOverride
trigger1 = 1
attr = SCA, NA
stateno = 900
";
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, override_hits));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), OVERRIDDEN);
    assert_eq!(move_hit(&state, 0), 1, "the attacker hit");
    for _ in 0..3 {
        tick(&fight, &mut state, NONE, NONE);
    }
    assert_eq!(life(&state, 1), FULL_LIFE, "no damage in a state that isn't being hit");

    // One that only takes special attacks lets a normal one through.
    let special_only = override_hits.replace("SCA, NA", "SCA, SA");
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, &special_only));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
}

#[test]
fn not_hit_by_lets_through_only_what_it_doesnt_name() {
    let not_standing = "\
[State 0, not hit by]
type = NotHitBy
trigger1 = 1
value = S
";
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, not_standing));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), STANDING, "a standing attack misses");
    assert_eq!(move_hit(&state, 0), 0);

    let not_crouching = not_standing.replace("value = S", "value = C");
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, &not_crouching));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);

    let only_crouching = not_standing
        .replace("NotHitBy", "HitBy")
        .replace("value = S", "value = C");
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, &only_crouching));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(
        state.players[1].state_number(),
        STANDING,
        "only crouching attacks hit it"
    );
}

#[test]
fn a_hit_that_takes_the_last_life_knocks_out() {
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    state.players[1].cells[cell::LIFE] = ATTACK_DAMAGE - 1;
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
    let voice = StoppedSounds::Channel(FightSoundChannel {
        player: PlayerInSlot {
            slot: 1,
            id: state.players[1].id(),
        },
        number: 0,
    });
    assert!(
        state.sound_stops.iter().any(|stop| stop.stopped == voice),
        "a hit stops the target's voice"
    );
    // The damage lands after the target's next states, and so does the knockout.
    tick(&fight, &mut state, NONE, NONE);
    assert!(
        !state.sound_stops.iter().any(|stop| stop.stopped == voice),
        "the knockout itself stops nothing, as in Ikemen-GO"
    );
    assert_eq!(life(&state, 1), 0);
    assert_eq!(state.players[1].cells[cell::ALIVE], 0);
    assert_eq!(state.players[1].cells[cell::CONTROL], 0);
    let knock_out = state
        .sounds
        .iter()
        .find(|sound| sound.file == FightSoundFile::Character(1))
        .map(|sound| sound.sound);
    assert_eq!(knock_out, Some(SoundId::new(11, 0)));
}

/// `GetHitVar(groundtype)` reads 0, no type, before any hit. Follows Ikemen-GO.
#[test]
fn ground_type_reads_none_before_any_hit() {
    let reads = "[State 0, read]\ntype = VarSet\ntrigger1 = 1\nv = 1\nvalue = GetHitVar(groundtype) + 10\n";
    let fight = Fight::new(&states("4, Hit", 0, reads), &states("4, Hit", 0, ""));
    let state = fight.started();
    assert_eq!(state.players[0].cells[cell::FIRST_VARIABLE + 1], 10);
    assert_eq!(state.players[0].get_hit.ground_type, HitType::None.number());
}

/// A hit that knocks out leaves for `GetHitVar(damage)` the life that was left, not its whole
/// damage.
#[test]
fn get_hit_var_damage_reads_the_life_a_knockout_took() {
    const LIFE_LEFT: i32 = 1;
    let reads = states("4, Hit", 0, "").replacen(
        "[State 5000, 1]",
        "[State 5000, read]\ntype = VarSet\ntrigger1 = 1\npersistent = 0\nv = 1\nvalue = GetHitVar(damage)\n[State 5000, 1]",
        1,
    );
    let fight = Fight::new(&states("4, Hit", 0, ""), &reads);
    let mut state = fight.started();
    state.players[1].cells[cell::LIFE] = LIFE_LEFT;
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[1].cells[cell::ALIVE], 0, "knocked out");
    assert_eq!(state.players[1].cells[cell::FIRST_VARIABLE + 1], LIFE_LEFT);
}

/// A hit that takes the last life of a helper that isn't of `helpertype = player` knocks it out,
/// as it does any player: crouching, it goes to the standing hit state a knockout gives, not to
/// its crouching one, and is left no life and not alive. Follows Ikemen-GO.
#[test]
fn a_hit_that_takes_a_normal_helpers_last_life_knocks_it_out() {
    /// The first slot after the two root players.
    const FIRST_HELPER: usize = 2;
    const HELPER_STATE: i32 = 1000;
    const CROUCHING_HIT_SHAKE: i32 = 5010;
    const LIFE_LEFT: i32 = 1;
    let makes_a_crouching_helper = format!(
        "[State 0, make]
type = Helper
trigger1 = !IsHelper && NumHelper = 0
stateno = {HELPER_STATE}
[Statedef {HELPER_STATE}]
type = C
movetype = I
physics = N
anim = 0
[State {HELPER_STATE}, life]
type = LifeSet
trigger1 = 1
value = {LIFE_LEFT}
[Statedef {CROUCHING_HIT_SHAKE}]
type = C
movetype = H
physics = N
anim = 0
[State {CROUCHING_HIT_SHAKE}, 1]
type = Null
trigger1 = 0"
    );
    let fight = Fight::new(
        &states("4, Hit", 0, ""),
        &states("4, Hit", 0, &makes_a_crouching_helper),
    );
    let mut state = fight.started();
    fight_until(&fight, &mut state, |state| {
        state.players[FIRST_HELPER].in_use && state.players[FIRST_HELPER].state_number() == HELPER_STATE
    });
    state.players[0].position.x = FIRST_X;
    state.players[1].position.x = SECOND_X;
    state.players[FIRST_HELPER].position.x = SECOND_X;
    attack(&fight, &mut state, X, NONE);
    assert_eq!(
        state.players[FIRST_HELPER].state_number(),
        HIT_SHAKE,
        "knocked out, so standing"
    );
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(life(&state, FIRST_HELPER), 0, "no life left");
    assert_eq!(state.players[FIRST_HELPER].cells[cell::ALIVE], 0);
    assert!(state.players[FIRST_HELPER].in_use, "still in the fight");
}

/// Life low enough that a guard's damage would take all of it.
const GUARD_WOULD_KILL: i32 = GUARD_DAMAGE / 2;
/// Ticks the tests of a guard that would take the last life wait for what follows it: enough for
/// the win poses of a knockout, which bring its win icon, to have started.
const AFTER_THE_GUARD: usize = 200;

/// What became of a guard that would take the last life.
struct LastLifeGuard {
    /// The second player's state on the tick the attack landed.
    landed_in: i32,
    /// The fight [`AFTER_THE_GUARD`] ticks later.
    after: FightState,
}

/// The second player, with [`GUARD_WOULD_KILL`] life and `guarding` as its states, holds back
/// through an attack of `attacker`'s that it would guard.
fn guarding_the_last_life(attacker: &str, guarding: &str) -> LastLifeGuard {
    let fight = Fight::new(attacker, guarding);
    let mut state = fight.started();
    state.players[1].cells[cell::LIFE] = GUARD_WOULD_KILL;
    attack(&fight, &mut state, X, BACK);
    let landed_in = state.players[1].state_number();
    for _ in 0..AFTER_THE_GUARD {
        tick(&fight, &mut state, NONE, BACK);
    }
    LastLifeGuard {
        landed_in,
        after: state,
    }
}

/// A guard whose damage would take all the life left is a hit instead. It knocks out by the
/// guard's `kill`, whatever the hit's own says, and wins with the cheese icon. Follows Ikemen-GO.
#[test]
fn a_guard_that_would_take_the_last_life_is_a_hit_that_knocks_out() {
    for attacker in [states("4, Hit", 0, ""), hit_with("kill = 0")] {
        let guard = guarding_the_last_life(&attacker, &states("4, Hit", 0, ""));
        assert_eq!(guard.landed_in, HIT_SHAKE, "a hit, not a guard");
        assert_eq!(life(&guard.after, 1), 0);
        assert_eq!(guard.after.players[1].cells[cell::ALIVE], 0, "knocked out");
        let won = guard.after.win_shown(0, 0).expect("the attacker won the round");
        assert_eq!(won.icon, WinIcon::Cheese);
    }
}

/// An attack guarded the right way goes by its `guard.kill`, and one a `HitOverride` takes, which
/// lands as a hit, still does. Follows Ikemen-GO.
#[test]
fn an_override_takes_an_attack_guarded_right_by_its_guard_kill() {
    // It lasts, as a player holding back leaves the state that sets it.
    let overriding =
        "[State 0, override]\ntype = HitOverride\ntrigger1 = 1\nattr = SCA, NA\nstateno = 5000\ntime = -1\n";
    let life_left = |holding: &[PlayerButton]| {
        let fight = Fight::new(&hit_with("kill = 1\nguard.kill = 0"), &states("4, Hit", 0, overriding));
        let mut state = fight.started();
        state.players[1].cells[cell::LIFE] = GUARD_WOULD_KILL;
        attack(&fight, &mut state, X, holding);
        assert_eq!(state.players[1].state_number(), HIT_SHAKE);
        assert!(!state.players[1].get_hit.guarded, "a hit, guarded or not");
        tick(&fight, &mut state, NONE, holding);
        life(&state, 1)
    };
    assert_eq!(life_left(NONE), 0, "the hit's kill");
    assert_eq!(life_left(BACK), 1, "the guard's");
}

/// A guard that would take the last life stays a guard when it can't knock out: when the
/// attack's `guard.kill` is 0, and when the guarding player asserts `NoKO`. Follows Ikemen-GO.
#[test]
fn a_guard_that_cant_knock_out_stays_a_guard() {
    let guard = guarding_the_last_life(&hit_with("guard.kill = 0"), &states("4, Hit", 0, ""));
    assert_eq!(guard.landed_in, GUARD_SHAKE);
    assert_eq!(life(&guard.after, 1), 1, "the guard leaves its last point");
    assert_eq!(guard.after.players[1].cells[cell::ALIVE], 1);

    let no_knockout = format!(
        "{}[Statedef -1]\n[State -1, no knockout]\ntype = AssertSpecial\ntrigger1 = 1\nflag = NoKO\n",
        states("4, Hit", 0, "")
    );
    let guard = guarding_the_last_life(&states("4, Hit", 0, ""), &no_knockout);
    assert_eq!(guard.landed_in, GUARD_SHAKE);
    assert_eq!(guard.after.players[1].cells[cell::ALIVE], 1, "not knocked out");
}

/// The attack of [`states`] with `guardflag` written `guard_flags`, and a guard that lasts long
/// enough for a second attack to land while the first is guarded.
fn guarded_as(guard_flags: &str) -> String {
    states("4, Hit", 0, "")
        .replacen("guardflag = MA\n", &format!("guardflag = {guard_flags}\n"), 1)
        .replacen("guard.velocity = 0", "guard.velocity = 0\nguard.hittime = 30", 1)
}

/// A `guardflag` goes by the target's state type alone, so `F` changes nothing: a target that is
/// being hit with a falling hit, held in a guard's shake and holding back, guards an attack whose
/// `guardflag` is `MA` as one whose `guardflag` is `MAF`. Follows Ikemen-GO.
#[test]
fn a_guardflag_without_f_is_guarded_by_a_falling_target_being_hit() {
    for guard_flags in ["MA", "MAF"] {
        let fight = Fight::new(&guarded_as(guard_flags), &states("4, Hit", 0, ""));
        let mut state = fight.fighting();
        attack(&fight, &mut state, X, BACK);
        assert_eq!(state.players[1].state_number(), GUARD_SHAKE, "{guard_flags}");
        // The attacker stands again; the target is still in the guard's shake.
        fight_until(&fight, &mut state, |state| state.players[0].state_number() == STANDING);
        assert_eq!(state.players[1].state_number(), GUARD_SHAKE, "{guard_flags}");
        state.players[1].get_hit.fall = true;
        tick(&fight, &mut state, X, BACK);
        state.players[1].get_hit.fall = true;
        tick(&fight, &mut state, NONE, BACK);
        assert_eq!(move_hit(&state, 0), 0, "{guard_flags}: no hit");
        assert_ne!(state.players[0].cells[cell::MOVE_GUARDED], 0, "{guard_flags}: guarded");
        assert!(state.players[1].get_hit.guarded, "{guard_flags}");
    }
}

/// `+` and `-` in a `guardflag` change nothing: an attack whose `guardflag` is `MA+` is guarded by
/// a target that isn't being hit. Follows Ikemen-GO.
#[test]
fn a_guardflag_with_plus_is_guarded_by_a_target_not_being_hit() {
    let fight = Fight::new(&guarded_as("MA+"), &states("4, Hit", 0, ""));
    let mut state = fight.fighting();
    attack(&fight, &mut state, X, BACK);
    assert_eq!(state.players[1].state_number(), GUARD_SHAKE);
    assert!(state.players[1].get_hit.guarded);
}

/// A guarded attack of no type gives its attacker the guard's pause, and is no contact; who guards
/// stays as it was. Follows Ikemen-GO.
#[test]
fn a_guard_of_an_attack_of_no_type_only_pauses_its_attacker() {
    let fight = Fight::new(
        &hit_with("ground.type = None\nguard.pausetime = 6, 6"),
        &states("4, Hit", 0, ""),
    );
    let mut state = fight.fighting();
    attack(&fight, &mut state, X, BACK);
    assert_eq!(state.players[1].state_number(), GUARD_STANDING);
    assert_eq!(life(&state, 1), FULL_LIFE);
    let attacker = &state.players[0];
    assert!(attacker.cells[cell::HIT_PAUSE_TIME] > 0);
    assert_eq!(attacker.cells[cell::MOVE_CONTACT], 0);
    assert_eq!(attacker.cells[cell::MOVE_GUARDED], 0);
}

/// One a pause stops guards by what it holds on each tick, not by what it held as the pause
/// started. Follows Ikemen-GO.
#[test]
fn a_player_a_pause_stops_guards_by_what_it_holds_now() {
    let pauses = "[State 200, pause]\ntype = Pause\ntrigger1 = Time = 0\ntime = 20\nmovetime = 20\n";
    for (before, during, expected) in [(BACK, NONE, HIT_SHAKE), (NONE, BACK, GUARD_SHAKE)] {
        let fight = Fight::new(&states_with("4, Hit", 0, "", pauses), &states("4, Hit", 0, ""));
        let mut state = fight.fighting();
        tick(&fight, &mut state, X, before);
        tick(&fight, &mut state, NONE, during);
        assert_eq!(state.players[1].state_number(), expected, "{before:?}, then {during:?}");
    }
}

/// Nobody guards lying down, whatever the `guardflag` says: not one that holds back with control,
/// and not one held in a guard state, which guards whatever it holds, once its state code has made
/// it lie down. Follows Ikemen-GO.
#[test]
fn a_target_lying_down_never_guards() {
    let attacker = guarded_as("MAD").replacen("hitflag = MAF", "hitflag = MAFD", 1);
    let lies = "[State 0, lie]\ntype = StateTypeSet\ntrigger1 = 1\nstatetype = L\n";
    let fight = Fight::new(&attacker, &states("4, Hit", 0, lies));
    let mut state = fight.fighting();
    attack(&fight, &mut state, X, BACK);
    assert_eq!(move_hit(&state, 0), 1, "a hit");
    assert_eq!(state.players[0].cells[cell::MOVE_GUARDED], 0, "not guarded");
    assert!(!state.players[1].get_hit.guarded);

    // Guarding by its state, which it goes to itself, so only the `guardflag` can keep it from
    // guarding.
    let guards_lying_down = format!(
        "{}[Statedef -1]\n[State -1, guard]\ntype = ChangeState\ntrigger1 = command = \"holdback\"\n\
         trigger1 = StateNo != {GUARD_STANDING}\nvalue = {GUARD_STANDING}\n",
        states("4, Hit", 0, "").replacen(
            "[State 130, 1]",
            "[State 130, lie]\ntype = StateTypeSet\ntrigger1 = 1\nstatetype = L\n[State 130, 1]",
            1,
        )
    );
    let fight = Fight::new(&attacker, &guards_lying_down);
    let mut state = fight.fighting();
    tick(&fight, &mut state, NONE, BACK);
    tick(&fight, &mut state, NONE, BACK);
    let target = &state.players[1];
    assert_eq!(target.state_number(), GUARD_STANDING);
    assert_eq!(target.state_type(), StateType::LyingDown);
    assert!(target.guarding, "a guard state guards whatever it holds");
    attack(&fight, &mut state, X, BACK);
    assert_eq!(move_hit(&state, 0), 1, "a hit");
    assert_eq!(state.players[0].cells[cell::MOVE_GUARDED], 0, "not guarded");
    assert!(!state.players[1].get_hit.guarded);
}

/// A player without control that stands in a state of its own, back held, guards a hit where the
/// state has the number of a common guard state, and is hit at the numbers between them. Follows
/// the documentation and Ikemen-GO.
#[test]
fn a_characters_own_state_guards_only_at_the_number_of_a_common_guard_state() {
    let struck_in = |state_number: i32| {
        let goes_there = format!(
            "[Statedef -1]\n[State -1, go]\ntype = ChangeState\ntrigger1 = ctrl && command = \"holdback\"\n\
             value = {state_number}\n"
        );
        // Written first, so it stands in for a common one of its number.
        let own = format!("[Statedef {state_number}]\ntype = S\nphysics = N\nanim = 0\nctrl = 0\n");
        let states = states("4, Hit", 0, "");
        let fight = Fight::new(&guarded_as("MA"), &format!("{own}{states}{goes_there}"));
        let mut state = fight.fighting();
        tick(&fight, &mut state, NONE, BACK);
        tick(&fight, &mut state, NONE, BACK);
        assert_eq!(state.players[1].state_number(), state_number);
        attack(&fight, &mut state, X, BACK);
        (move_hit(&state, 0), state.players[0].cells[cell::MOVE_GUARDED])
    };
    assert_eq!(struck_in(130), (0, 1), "state 130 guards");
    for own in [125, 135, 145, 1125] {
        assert_eq!(struck_in(own), (1, 0), "state {own} is hit");
    }
}

#[test]
fn a_reversal_stops_the_attack_it_touches_and_takes_its_own_state() {
    // The second player stands in its attack's action, so its box is out, ready to reverse
    // standing normal attacks.
    let reversing = "\
[State 0, action]
type = ChangeAnim
trigger1 = anim != 200
value = 200
[State 0, reversal]
type = ReversalDef
trigger1 = 1
reversal.attr = SCA, NA
p1stateno = 900
";
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, reversing));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(
        state.players[1].state_number(),
        OVERRIDDEN,
        "the reverser takes its p1stateno"
    );
    assert_eq!(state.players[0].cells[cell::MOVE_REVERSED], 1);
    assert_eq!(move_hit(&state, 0), 0);
    assert_eq!(move_hit(&state, 1), 1);
    // Its pausetime is left at 0,0, so, as with a hit, neither side is stopped.
    let paused = |state: &FightState| [0, 1].map(|side| state.players[side].cells[cell::HIT_PAUSE_TIME] > 0);
    assert_eq!(paused(&state), [false, false]);
    for _ in 0..3 {
        tick(&fight, &mut state, NONE, NONE);
        assert_eq!(paused(&state), [false, false], "a reversal of no pause stops nobody");
    }
    assert_eq!(life(&state, 1), FULL_LIFE, "the reversed attack doesn't land");

    // One that reverses only special attacks lets a normal one hit.
    let specials_only = reversing.replace("SCA, NA", "SCA, SA");
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, &specials_only));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
}

/// A throw that lands keeps both its sides out of reach of hits for a while, from the tick it
/// lands on: the thrown player's own attack, of the same priority, lands after it, as its attacker
/// has the higher `ID`, and misses the thrower. Follows Ikemen-GO.
#[test]
fn a_throw_keeps_the_thrower_out_of_reach_of_a_hit_later_in_its_tick() {
    let throws = states("4, Hit", 0, "").replacen("attr = S, NA", "attr = S, NT", 1);
    let fight = Fight::new(&throws, &states("4, Hit", 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, X, X);
    assert_eq!(state.players[0].state_number(), ATTACKING);
    assert_eq!(state.players[1].state_number(), ATTACKING);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE, "the throw lands");
    assert_eq!(state.players[0].state_number(), ATTACKING, "the hit after it misses");
}

/// A throw protects its attacker however it lands, and whom it hits unless it is guarded: one an
/// override takes and one a projectile throws too. Follows Ikemen-GO.
#[test]
fn every_landing_of_a_throw_protects_whom_it_should() {
    // The attacker's pause of 5, and one more.
    const PROTECTED: i32 = 6;
    let throws = states("4, Hit", 0, "")
        .replacen("attr = S, NA", "attr = S, NT", 1)
        .replacen("pausetime = 0, 0", "pausetime = 5, 0", 1);
    let overriding = "[State 0, override]\ntype = HitOverride\ntrigger1 = 1\nattr = SCA, AT\nstateno = 5000\n";
    let protected = |state: &FightState| [0, 1].map(|side| state.players[side].get_hit.unhittable_time);
    let thrown = |extra: &str, holding: &[PlayerButton]| {
        let fight = Fight::new(&throws, &states("4, Hit", 0, extra));
        let mut state = fight.started();
        attack(&fight, &mut state, X, holding);
        protected(&state)
    };
    assert_eq!(thrown("", NONE), [PROTECTED; 2], "a hit");
    assert_eq!(thrown(overriding, NONE), [PROTECTED; 2], "one an override takes");
    assert_eq!(thrown("", BACK), [PROTECTED, 0], "one guarded");

    let fires = "
[State 0, fire]
type = Projectile
trigger1 = command = \"y\"
projanim = 200
attr = S, NT
damage = 10
pausetime = 5, 0
";
    let fight = Fight::new(&states("4, Hit", 0, fires), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, &[PlayerButton::Y], NONE);
    fight_until(&fight, &mut state, |state| state.players[1].state_number() == HIT_SHAKE);
    assert_eq!(
        protected(&state),
        [0, PROTECTED],
        "a projectile's target, not its owner"
    );
}

#[test]
fn an_attacker_reads_its_targets_and_its_attack() {
    // In its attack, it notes how many targets it has, the life of the first, and whether its
    // attack is a standing normal one, and not a special one.
    let reading = "\
[State 200, targets]
type = VarSet
trigger1 = 1
v = 1
value = NumTarget
[State 200, life]
type = VarSet
trigger1 = NumTarget
v = 2
value = target, Life
[State 200, normal]
type = VarSet
trigger1 = 1
v = 3
value = HitDefAttr = SA, NA
[State 200, special]
type = VarSet
trigger1 = 1
v = 4
value = HitDefAttr = SA, SA
[State 200, done]";
    let first = states("4, Hit", 0, "").replace("[State 200, done]", reading);
    let fight = Fight::new(&first, &states("4, Hit", 0, ""));
    let mut state = fight.started();
    let variable = |state: &FightState, index: usize| state.players[0].cells[cell::FIRST_VARIABLE + index];
    attack(&fight, &mut state, X, NONE);
    assert_eq!(variable(&state, 1), 0, "its states run before the hit lands");
    assert_eq!(variable(&state, 3), 1);
    assert_eq!(variable(&state, 4), 0);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(variable(&state, 1), 1);
    // The damage lands after the target's states, which run after the attacker's.
    assert_eq!(variable(&state, 2), FULL_LIFE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(variable(&state, 2), FULL_LIFE - ATTACK_DAMAGE);
}

/// What the attacker runs once its attack has hit.
fn after_its_hit(controller: &str, parameters: &str) -> String {
    states_with(
        "4, Hit",
        0,
        "",
        &format!("[State 200, after]\ntype = {controller}\ntrigger1 = MoveHit = 1\n{parameters}\n"),
    )
}

/// The attacker's states with `controller` run in its standing state on every tick.
fn standing_with(controller: &str, parameters: &str) -> String {
    states(
        "4, Hit",
        0,
        &format!("[State 0, with]\ntype = {controller}\ntrigger1 = 1\n{parameters}\n"),
    )
}

#[test]
fn attack_mul_set_multiplies_the_damage_of_what_lands() {
    let fight = Fight::new(&standing_with("AttackMulSet", "value = 2"), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(life(&state, 1), FULL_LIFE - 2 * ATTACK_DAMAGE);
}

#[test]
fn attack_dist_sets_how_near_an_attack_makes_its_target_guard() {
    let fight = Fight::new(&standing_with("AttackDist", "value = 7"), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[0].attack.guard_distance, 7.0);
}

#[test]
fn life_add_without_kill_leaves_a_point_and_life_set_stays_within_the_most() {
    let fight = Fight::new(
        &standing_with("LifeAdd", "value = -5000\nkill = 0"),
        &standing_with("LifeSet", "value = 5000"),
    );
    let mut state = fight.started();
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(life(&state, 0), 1);
    assert_eq!(life(&state, 1), FULL_LIFE);
}

#[test]
fn life_add_without_kill_gives_a_point_back_to_a_player_at_none() {
    let fight = Fight::new(
        &standing_with("LifeAdd", "value = -1\nkill = 0\nabsolute = 1"),
        &states("4, Hit", 0, ""),
    );
    let mut state = fight.started();
    state.players[0].cells[cell::LIFE] = 0;
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(life(&state, 0), 1);
}

#[test]
fn hit_add_counts_hits_and_move_hit_reset_forgets_the_contact() {
    let fight = Fight::new(
        &states_with(
            "4, Hit",
            0,
            "",
            "[State 200, add]\ntype = HitAdd\ntrigger1 = MoveHit = 1\nvalue = 3\n[State 200, reset]\ntype = MoveHitReset\ntrigger1 = MoveHit = 1\n",
        ),
        &states("4, Hit", 0, ""),
    );
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[0].cells[cell::HIT_COUNT], 1 + 3);
    assert_eq!(move_hit(&state, 0), 0);
}

#[test]
fn target_power_add_and_target_vel_set_change_the_target() {
    let fight = Fight::new(
        &states_with(
            "4, Hit",
            0,
            "",
            "[State 200, power]\ntype = TargetPowerAdd\ntrigger1 = MoveHit = 1 && Var(1) = 0\nvalue = 500\n[State 200, velocity]\ntype = TargetVelSet\ntrigger1 = MoveHit = 1\nx = 3\n[State 200, once]\ntype = VarSet\ntrigger1 = MoveHit = 1\nv = 1\nvalue = 1\n",
        ),
        &states("4, Hit", 0, ""),
    );
    let mut state = fight.started();
    let power = state.players[1].cells[cell::POWER];
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert!(state.players[1].cells[cell::POWER] >= power + 500);
    // Along the target's facing: it faces left. Its standing friction slows it on its own tick.
    let stand_friction = 0.85;
    assert!((state.players[1].velocity.x - -3.0 * stand_friction).abs() < 1e-6);
}

#[test]
fn target_vel_add_adds_to_the_targets_velocity() {
    let fight = Fight::new(
        &after_its_hit(
            "TargetVelSet",
            "x = 3\n[State 200, add]\ntype = TargetVelAdd\ntrigger1 = MoveHit = 1\nx = 1",
        ),
        &states("4, Hit", 0, ""),
    );
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    // Along the target's facing, and slowed by its standing friction on its own tick.
    let stand_friction = 0.85;
    assert!((state.players[1].velocity.x - -4.0 * stand_friction).abs() < 1e-6);
}

#[test]
fn target_drop_lets_go_of_targets() {
    let fight = Fight::new(&after_its_hit("TargetDrop", ""), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert!(state.players[0].attack.targets.is_empty());
}

/// One hit on the last tick that holds its target and lets it go leaves the target in its state.
/// Follows Ikemen-GO. A fight restored between the two ticks does the same, as online play needs.
#[test]
fn a_target_let_go_by_one_just_hit_keeps_its_state_in_a_restored_fight_too() {
    const FALLS: i32 = 5050;
    const HOLDS_AND_LETS_GO: &str = "
[Statedef 5050]
type = A
movetype = H
physics = N
[Statedef -2]
[State -2, hold]
type = TargetBind
trigger1 = NumTarget
time = 10
ignorehitpause = 1
[State -2, let go]
type = TargetDrop
trigger1 = NumTarget
ignorehitpause = 1
";
    let plain = states("4, Hit", 0, "");
    let both = format!("{plain}{HOLDS_AND_LETS_GO}");
    let fight = Fight::new(&both, &both);
    let mut state = fight.started();
    // Both attack at once and both land, as they have the same priority.
    let mut restored = state.clone();
    let mut fell = false;
    attack(&fight, &mut state, X, X);
    for after in 0..4 {
        restored.clone_from(&state);
        let mut fresh = state.clone();
        for fight_state in [&mut state, &mut restored, &mut fresh] {
            tick(&fight, fight_state, NONE, NONE);
        }
        assert_eq!(restored.digest(), state.digest(), "saved over, {after} ticks after");
        assert_eq!(fresh.digest(), state.digest(), "copied, {after} ticks after");
        fell |= [0, 1].iter().any(|&side| state.players[side].state_number() == FALLS);
    }
    assert_eq!(
        [life(&state, 0), life(&state, 1)],
        [FULL_LIFE - ATTACK_DAMAGE; 2],
        "a trade"
    );
    assert!(!fell, "let go, it stays in the state it was in");
}

#[test]
fn whoever_is_knocked_out_lets_go_of_its_targets() {
    // The attacker drains its own life once its hit lands.
    let fight = Fight::new(
        &after_its_hit("LifeAdd", "value = -10000\nkill = 1"),
        &states("4, Hit", 0, ""),
    );
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[0].cells[cell::ALIVE], 0, "knocked out");
    assert!(state.players[0].attack.targets.is_empty(), "with no target left");
}

#[test]
fn bind_to_target_moves_the_player_and_holds_the_target_for_its_time() {
    let fight = Fight::new(
        &after_its_hit("BindToTarget", "pos = 20, 0\ntime = 10"),
        &states("4, Hit", 0, ""),
    );
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    let hold = state.players[1].hold.expect("the target is held");
    assert_eq!(hold.holder_id, state.players[0].cells[cell::ID]);
    // Held 20 in front of the player, which the player moved to; bodies push apart after.
    assert_eq!(hold.offset_x, Some(20.0));
    assert!(state.players[0].position.x > FIRST_X, "the player moved to its target");
}

/// The attacker's state 800, which a target is put in. It counts once in `var(0)`, as
/// `persistent = 0` says, which the target's cells hold where the attacker's own layout keeps that
/// controller's persistence. It writes in `var(1)` whether the target is named `Target`, a text only
/// the attacker's expressions hold.
const GIVEN_STATE: &str = "
[Statedef 800]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 800, count]
type = VarAdd
trigger1 = 1
v = 0
value = 1
persistent = 0
[State 800, name]
type = VarSet
trigger1 = 1
v = 1
value = Name = \"Target\"
";

#[test]
fn a_target_runs_a_given_state_with_its_givers_persistence_and_texts() {
    // The target's own states have no persistent controller, so its own layout has no room for
    // the one in state 800.
    let attacker = format!("{}{GIVEN_STATE}", after_its_hit("TargetState", "value = 800"));
    let mut fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
    fight.second.name = "Target".to_string();
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    for _ in 0..3 {
        tick(&fight, &mut state, NONE, NONE);
    }
    assert_eq!(state.players[1].state_number(), 800);
    assert_eq!(state.players[1].state_owner, 0, "in its attacker's states");
    assert_eq!(
        state.players[1].cells[cell::FIRST_VARIABLE],
        1,
        "once, as persistent = 0 says"
    );
    assert_eq!(
        state.players[1].cells[cell::FIRST_VARIABLE + 1],
        1,
        "with the attacker's text"
    );
}

/// A target in its attacker's state reads its buttons by its attacker's `.cmd`, which the state's
/// `Command` triggers were written for, not by its own.
#[test]
fn a_target_in_its_attackers_state_reads_commands_by_the_attackers_list() {
    let given = "
[Statedef 800]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 800, forward]
type = VarSet
trigger1 = 1
v = 2
value = Command = \"holdfwd\"
";
    // The same names in another order: the attacker's fourth is `holdfwd`, the target's `holddown`.
    let attacker_commands = format!("{COMMANDS}[Command]\nname = \"holdfwd\"\ncommand = /$F\n");
    let target_commands = format!(
        "{COMMANDS}[Command]\nname = \"holddown\"\ncommand = /$D\n[Command]\nname = \"holdfwd\"\ncommand = /$F\n"
    );
    let fight = Fight {
        stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(CALL_AT_ONCE)),
        first: character_with_commands(
            &format!("{}{given}", after_its_hit("TargetState", "value = 800")),
            &attacker_commands,
        ),
        second: character_with_commands(&states("4, Hit", 0, ""), &target_commands),
    };
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[1].state_number(), 800);
    // The target faces left, so its down is down and its forward is left.
    tick(&fight, &mut state, NONE, &[PlayerButton::Down]);
    assert_eq!(
        state.players[1].cells[cell::FIRST_VARIABLE + 2],
        0,
        "down isn't forward"
    );
    tick(&fight, &mut state, NONE, &[PlayerButton::Left]);
    assert_eq!(state.players[1].cells[cell::FIRST_VARIABLE + 2], 1, "forward is");
}

/// How far apart the taps of the next test come, in ticks: a dash's two taps are within the
/// default `time` of 15.
const TICKS_BETWEEN_TAPS: usize = 9;
/// Ticks the next test waits before attacking, more than its taps before the switch take.
const TICKS_BEFORE_THE_ATTACK: usize = 30;

/// A target in its attacker's state, running only what reads a dash, `F, F`, of the attacker's
/// list, which the target's own list doesn't have, into its variable 2: the fight, and the
/// target's state before each tick of a fight where the attacker attacks once, and the target
/// taps forward on each tick of `taps`.
fn dash_across_a_switch(taps: &[usize], ticks: usize) -> (Fight, Vec<FightState>) {
    let given = "
[Statedef 800]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 800, dash]
type = VarSet
trigger1 = 1
v = 2
value = Command = \"dash\"
";
    let attacker_commands = format!("{COMMANDS}[Command]\nname = \"dash\"\ncommand = F, F\n");
    // The target doesn't walk on its taps.
    let stays = "[State 0, stays]\ntype = AssertSpecial\ntrigger1 = 1\nflag = nowalk\n";
    let fight = Fight {
        stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(CALL_AT_ONCE)),
        first: character_with_commands(
            &format!("{}{given}", after_its_hit("TargetState", "value = 800")),
            &attacker_commands,
        ),
        second: character_with_commands(&states("4, Hit", 0, stays), COMMANDS),
    };
    let mut state = fight.started();
    let mut before_each = Vec::new();
    for index in 0..ticks {
        before_each.push(state.clone());
        let (first, second) = dash_buttons(index, taps);
        tick(&fight, &mut state, first, second);
    }
    before_each.push(state);
    (fight, before_each)
}

/// What each holds on the tick numbered `index` of [`dash_across_a_switch`].
fn dash_buttons(index: usize, taps: &[usize]) -> (&'static [PlayerButton], &'static [PlayerButton]) {
    let first = if index == TICKS_BEFORE_THE_ATTACK { X } else { NONE };
    // The target faces left: its forward is left.
    let second: &[PlayerButton] = if taps.contains(&index) {
        &[PlayerButton::Left]
    } else {
        NONE
    };
    (first, second)
}

/// A target that taps forward every 9 ticks, the last time on the first tick it reads its
/// commands by its attacker's list, in its attacker's state: the dash of its last two taps is
/// true on that tick, its first tap made before the switch. Follows Ikemen-GO, where a player
/// keeps its progress through every player's list all along.
#[test]
fn a_dash_tapped_across_a_switch_to_the_attackers_list_is_true_on_its_first_tick() {
    const DASH: usize = 2;
    const TICKS: usize = TICKS_BEFORE_THE_ATTACK + 20;
    let (_, untapped) = dash_across_a_switch(&[], TICKS);
    // The first tick that starts in the attacker's states reads its list.
    let switch = untapped
        .iter()
        .position(|state| state.players[1].state_owner == 0)
        .expect("the target was put in the attacker's state");
    let taps: Vec<usize> = (0..4).map(|tap| switch - tap * TICKS_BETWEEN_TAPS).collect();
    let (fight, tapped) = dash_across_a_switch(&taps, switch + 1);
    assert_eq!(tapped[switch].players[1].state_owner, 0);
    assert_eq!(
        tapped[switch - 1].players[1].state_owner,
        1,
        "its own states the tick before"
    );
    assert_eq!(
        tapped[switch + 1].players[1].cells[cell::FIRST_VARIABLE + DASH],
        1,
        "the dash, on the first tick of the attacker's list"
    );

    // A rollback to a tick between the last two taps, after other buttons, gives the same.
    let mut restored = tapped[switch - TICKS_BETWEEN_TAPS / 2].clone();
    for _ in 0..3 {
        tick(&fight, &mut restored, NONE, &[PlayerButton::Left, PlayerButton::Down]);
    }
    restored.clone_from(&tapped[switch - TICKS_BETWEEN_TAPS / 2]);
    for index in switch - TICKS_BETWEEN_TAPS / 2..=switch {
        let (first, second) = dash_buttons(index, &taps);
        tick(&fight, &mut restored, first, second);
    }
    assert_eq!(restored, tapped[switch + 1]);
}

/// A target in its attacker's state reads `recovery` by its own list: its own button recovers,
/// and its attacker's doesn't. Follows Ikemen-GO, which reads every other command by the list of
/// whoever owns the states it runs.
#[test]
fn a_target_in_its_attackers_state_recovers_with_its_own_recovery_buttons() {
    const RECOVERED: usize = 3;
    let given = "
[Statedef 800]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 800, recovery]
type = VarSet
trigger1 = 1
v = 3
value = Command = \"recovery\"
";
    let attacker_commands = format!("{COMMANDS}[Command]\nname = \"recovery\"\ncommand = b\n");
    // Its own `recovery` comes after a name the attacker hasn't, so the two lists number it apart.
    let target_commands = format!(
        "{COMMANDS}[Command]\nname = \"holddown\"\ncommand = /$D\n[Command]\nname = \"recovery\"\ncommand = a\n"
    );
    let fight = Fight {
        stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(CALL_AT_ONCE)),
        first: character_with_commands(
            &format!("{}{given}", after_its_hit("TargetState", "value = 800")),
            &attacker_commands,
        ),
        second: character_with_commands(&states("4, Hit", 0, ""), &target_commands),
    };
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[1].state_number(), 800);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[1].state_owner, 0, "in its attacker's states");
    let recovered = |state: &FightState| state.players[1].cells[cell::FIRST_VARIABLE + RECOVERED];
    tick(&fight, &mut state, NONE, &[PlayerButton::B]);
    assert_eq!(recovered(&state), 0, "the attacker's recovery button");
    tick(&fight, &mut state, NONE, NONE);
    tick(&fight, &mut state, NONE, &[PlayerButton::A]);
    assert_eq!(recovered(&state), 1, "its own");
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(recovered(&state), 0, "for its buffer time");
}

/// A target its attacker's state lets go of with `SelfState` reads its own list on that very
/// tick, in its own state 0: a command of its own list done on that tick is true there.
#[test]
fn a_target_let_go_into_its_own_state_reads_its_own_list_on_the_same_tick() {
    const SEEN: usize = 4;
    const LET_GO_AT: &str = "2";
    let given = format!(
        "
[Statedef 800]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 800, let go]
type = SelfState
trigger1 = Time = {LET_GO_AT}
value = 0
"
    );
    // The same place in both lists, a name that a and b together don't make true in the attacker's.
    let attacker_commands = format!("{COMMANDS}[Command]\nname = \"holdfwd\"\ncommand = /$F\n");
    let target_commands = format!("{COMMANDS}[Command]\nname = \"ab\"\ncommand = a+b\n");
    let seen = "[State 0, seen]\ntype = VarSet\ntrigger1 = Command = \"ab\"\nv = 4\nvalue = 1\n";
    let fight = Fight {
        stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(CALL_AT_ONCE)),
        first: character_with_commands(
            &format!("{}{given}", after_its_hit("TargetState", "value = 800")),
            &attacker_commands,
        ),
        second: character_with_commands(&states("4, Hit", 0, seen), &target_commands),
    };
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[1].state_number(), 800);
    // Until the tick it is let go on, which starts in the attacker's states.
    let mut ticks = 0;
    loop {
        let mut next = state.clone();
        tick(&fight, &mut next, NONE, NONE);
        if next.players[1].state_owner == 1 {
            break;
        }
        state = next;
        ticks += 1;
        assert!(ticks < 10, "never let go");
    }
    assert_eq!(state.players[1].state_owner, 0);
    tick(&fight, &mut state, NONE, &[PlayerButton::A, PlayerButton::B]);
    assert_eq!(state.players[1].state_owner, 1, "let go");
    assert_eq!(state.players[1].state_number(), 0);
    assert_eq!(
        state.players[1].cells[cell::FIRST_VARIABLE + SEEN],
        1,
        "its own a+b, on the tick it came back to its own states"
    );
}

/// An attacker asking `Target, Command` of a target in the target's own hit states: a command is
/// read by the attacker's list, where the attacker's state code names it, on what the target has
/// pressed, and `recovery` by the target's own list. In each list a hold of the target's sits at
/// the place the attacker's list gives the command asked for, which holding it doesn't make true.
/// Follows Ikemen-GO, which finds a command by its name in the asker's state owner's list and
/// `recovery` in the target's own.
#[test]
fn a_redirected_command_is_read_by_the_askers_list_and_recovery_by_the_targets_own() {
    const RECOVERS: usize = 5;
    const PRESSES_C: usize = 6;
    const RECOVERS_NESTED: usize = 8;
    // The last asks of the target a whole expression, in which `command` is read on the target.
    let asks = "[State 0, asks recovery]\ntype = VarSet\ntrigger1 = 1\nv = 5\nvalue = Target, Command = \"recovery\"\n\
                [State 0, asks c]\ntype = VarSet\ntrigger1 = 1\nv = 6\nvalue = Target, Command = \"c\"\n\
                [State 0, asks within]\ntype = VarSet\ntrigger1 = 1\nv = 8\n\
                value = Cond(NumTarget, Target, Cond(1, command = \"recovery\", 0), 0)\n";
    let asks_in_200 = asks.replace("[State 0,", "[State 200,");
    // The attacker's `recovery` is b, its fourth name, and `c` its fifth.
    let attacker_commands =
        format!("{COMMANDS}[Command]\nname = \"recovery\"\ncommand = b\n[Command]\nname = \"c\"\ncommand = c\n");
    // The target's fourth and fifth are holds, and its own `recovery` is a.
    let target_commands = format!(
        "{COMMANDS}[Command]\nname = \"holddown\"\ncommand = /$D\n[Command]\nname = \"holdup\"\ncommand = /$U\n\
         [Command]\nname = \"recovery\"\ncommand = a\n"
    );
    let fight = Fight {
        stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(CALL_AT_ONCE)),
        first: character_with_commands(&states_with("4, Hit", 0, asks, &asks_in_200), &attacker_commands),
        second: character_with_commands(&states("4, Hit", 0, ""), &target_commands),
    };
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
    let asked = |state: &FightState, variable: usize| state.players[0].cells[cell::FIRST_VARIABLE + variable];
    let mut press = |buttons: &[PlayerButton]| {
        tick(&fight, &mut state, NONE, buttons);
        let answers = (asked(&state, RECOVERS), asked(&state, PRESSES_C));
        assert_eq!(
            asked(&state, RECOVERS_NESTED),
            answers.0,
            "within a whole expression too"
        );
        tick(&fight, &mut state, NONE, NONE);
        assert_eq!(state.players[1].state_owner, 1, "in its own states");
        answers
    };
    // Down and up are held, which the target faces left with as they are.
    assert_eq!(
        press(&[PlayerButton::Down]),
        (0, 0),
        "the target's hold at recovery's place"
    );
    assert_eq!(press(&[PlayerButton::Up]), (0, 0), "the target's hold at c's place");
    assert_eq!(press(&[PlayerButton::B]), (0, 0), "the attacker's recovery button");
    assert_eq!(press(&[PlayerButton::A]), (1, 0), "the target's own recovery button");
    assert_eq!(press(&[PlayerButton::C]), (0, 1), "c, by the attacker's list");
}

/// A character's own -2, which it runs in another's states too, reads its helper's commands by
/// its own list, the one its -2 was written with: the helper keeps its progress on every root
/// player's list, and the list of the states its root is in names other commands at those
/// places. Follows Ikemen-GO, which reads a command by the list of whoever wrote the state code
/// that runs.
#[test]
fn an_own_negative_state_reads_a_helpers_commands_by_its_own_list_in_anothers_states() {
    const BUFFERED: usize = 7;
    let given = "
[Statedef 800]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 800, stays]
type = Null
trigger1 = 0
";
    // The fourth name: a hold of forward in the attacker's list, a and b together in the target's.
    let attacker_commands = format!("{COMMANDS}[Command]\nname = \"holdfwd\"\ncommand = /$F\n");
    let target_commands = format!("{COMMANDS}[Command]\nname = \"ab\"\ncommand = a+b\n");
    // A helper that reads its root's buttons, which the root's -2 asks of, the way a buffer of
    // inputs in a helper is read; it can't be hit.
    let buffer = "
[Statedef -2]
[State -2, buffer]
type = Helper
trigger1 = NumHelper(7777) = 0
id = 7777
stateno = 1100
keyctrl = 1
[State -2, reads]
type = VarSet
trigger1 = 1
v = 7
value = Helper(7777), Command = \"ab\"
[Statedef 1100]
type = S
physics = N
anim = 0
ctrl = 0
[State 1100, untouched]
type = NotHitBy
trigger1 = 1
value = SCA
time = 1
";
    let fight = Fight {
        stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(CALL_AT_ONCE)),
        first: character_with_commands(
            &format!("{}{given}", after_its_hit("TargetState", "value = 800")),
            &attacker_commands,
        ),
        second: character_with_commands(&format!("{}{buffer}", states("4, Hit", 0, "")), &target_commands),
    };
    let mut state = fight.started();
    tick(&fight, &mut state, NONE, NONE);
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[1].state_owner, 0, "in its attacker's states");
    let buffered = |state: &FightState| state.players[1].cells[cell::FIRST_VARIABLE + BUFFERED];
    tick(&fight, &mut state, NONE, &[PlayerButton::A, PlayerButton::B]);
    assert_eq!(buffered(&state), 1, "a and b, by its own list");
    tick(&fight, &mut state, NONE, NONE);
    // The target faces left: its forward is left.
    tick(&fight, &mut state, NONE, &[PlayerButton::Left]);
    assert_eq!(buffered(&state), 0, "forward held is the attacker's name at that place");
    assert_eq!(state.players[1].state_owner, 0, "still in its attacker's states");
}

/// A target in its attacker's state 800, which counts once with `persistent = 0` into its
/// variable 0, while its own -2, which it runs there too, writes `command = "ab"` into its
/// variable 9: its count and what its -2 read after each of `presses`, and its state owner then.
fn own_negative_state_in_a_given_state(
    attacker_commands: &str,
    target_commands: &str,
    presses: &[&[PlayerButton]],
) -> Vec<(i32, i32, usize)> {
    let given = "
[Statedef 800]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 800, count]
type = VarAdd
trigger1 = 1
v = 0
value = 1
persistent = 0
";
    let reads = "
[Statedef -2]
[State -2, reads]
type = VarSet
trigger1 = 1
v = 9
value = command = \"ab\"
";
    let fight = Fight {
        stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(CALL_AT_ONCE)),
        first: character_with_commands(
            &format!("{}{given}", after_its_hit("TargetState", "value = 800")),
            attacker_commands,
        ),
        second: character_with_commands(&format!("{}{reads}", states("4, Hit", 0, "")), target_commands),
    };
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    tick(&fight, &mut state, NONE, NONE);
    presses
        .iter()
        .map(|buttons| {
            tick(&fight, &mut state, NONE, buttons);
            let target = &state.players[1];
            let variable = |index: usize| target.cells[cell::FIRST_VARIABLE + index];
            (variable(0), variable(9), target.state_owner)
        })
        .collect()
}

/// A character's own -2, run while it is in its attacker's state, reads an unredirected
/// `command` by its own list, which it was written with: a and b together count, and forward
/// held, the attacker's command at that place, doesn't. Follows Ikemen-GO, which reads a
/// command by the list of the character whose state code runs.
#[test]
fn an_own_negative_state_reads_its_commands_by_its_own_list_in_anothers_state() {
    let attacker_commands = format!("{COMMANDS}[Command]\nname = \"holdfwd\"\ncommand = /$F\n");
    let target_commands = format!("{COMMANDS}[Command]\nname = \"ab\"\ncommand = a+b\n");
    // The target faces left: its forward is left.
    let read = own_negative_state_in_a_given_state(
        &attacker_commands,
        &target_commands,
        &[&[PlayerButton::A, PlayerButton::B], NONE, &[PlayerButton::Left]],
    );
    let ab = read.iter().map(|(_, ab, _)| *ab).collect::<Vec<_>>();
    assert_eq!(ab, [1, 0, 0], "a and b by its own list; forward held isn't");
    assert!(read.iter().all(|(_, _, owner)| *owner == 0), "in its attacker's state");
}

/// With more commands than its attacker's list, the target's own list, shown to its own -2,
/// covers the given state's persistence: what it covers is given back before the given state
/// runs, which counts once, as `persistent = 0` says.
#[test]
fn an_own_longer_list_shown_to_its_negative_state_leaves_the_given_states_persistence() {
    let target_commands =
        format!("{COMMANDS}[Command]\nname = \"ab\"\ncommand = a+b\n[Command]\nname = \"cd\"\ncommand = c\n");
    let read = own_negative_state_in_a_given_state(
        COMMANDS,
        &target_commands,
        &[NONE, &[PlayerButton::A, PlayerButton::B], NONE, NONE],
    );
    assert_eq!(read.iter().map(|(count, ..)| *count).collect::<Vec<_>>(), [1, 1, 1, 1]);
    assert_eq!(read.iter().map(|(_, ab, _)| *ab).collect::<Vec<_>>(), [0, 1, 0, 0]);
}

/// A state given by `TargetState` that counts once, with `persistent = 0`, and reads
/// `Command = "extra"` when the giver's list has it.
fn given_counting_state(reads_extra: bool) -> String {
    let extra = if reads_extra {
        "[State 800, extra]\ntype = VarSet\ntrigger1 = 1\nv = 2\nvalue = Command = \"extra\"\n"
    } else {
        ""
    };
    format!(
        "
[Statedef 800]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 800, count]
type = VarAdd
trigger1 = 1
v = 0
value = 1
persistent = 0
{extra}"
    )
}

/// [`COMMANDS`], with one more that no test presses.
fn commands_with_extra() -> String {
    format!("{COMMANDS}[Command]\nname = \"extra\"\ncommand = a\n")
}

/// What the target runs while it stands: a `persistent = 0` controller, whose deadline its own
/// layout keeps just past its commands.
const STANDS_COUNTING: &str = "[State 0, mine]\ntype = VarAdd\ntrigger1 = 1\nv = 3\nvalue = 1\npersistent = 0\n";

/// The target's `persistent = 0` count, on each of three ticks after its attacker's hit gave it a
/// state, with `attacker` and `target` as their command lists.
fn counts_in_a_given_state(attacker: &str, target: &str, reads_extra: bool) -> (Vec<i32>, FightState) {
    let fight = Fight {
        stage: StageDefinition::from_text("a.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(CALL_AT_ONCE)),
        first: character_with_commands(
            &format!(
                "{}{}",
                after_its_hit("TargetState", "value = 800"),
                given_counting_state(reads_extra)
            ),
            attacker,
        ),
        second: character_with_commands(&states("4, Hit", 0, STANDS_COUNTING), target),
    };
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    let mut counts = Vec::new();
    for _ in 0..3 {
        tick(&fight, &mut state, NONE, NONE);
        assert_eq!(state.players[1].state_number(), 800);
        counts.push(state.players[1].cells[cell::FIRST_VARIABLE]);
    }
    (counts, state)
}

/// Switching to the giver's command list keeps the given state's persistence: with fewer
/// commands than the target's, clearing the target's would wipe the state's first deadline.
#[test]
fn a_given_state_keeps_its_persistence_when_the_giver_has_fewer_commands() {
    let (counts, _) = counts_in_a_given_state(COMMANDS, &commands_with_extra(), false);
    assert_eq!(counts, [1, 1, 1], "once, as persistent = 0 says");
}

/// With more commands than the target's, the giver's last one starts clear, not with what the
/// target's layout left there.
#[test]
fn a_givers_command_past_the_targets_starts_clear() {
    let (counts, state) = counts_in_a_given_state(&commands_with_extra(), COMMANDS, true);
    assert_eq!(counts, [1, 1, 1]);
    assert_eq!(state.players[1].cells[cell::FIRST_VARIABLE + 2], 0, "never pressed");
}

/// A target in its attacker's states keeps its own character's air jumps.
#[test]
fn a_target_in_its_attackers_states_keeps_its_own_air_jumps() {
    let mut fight = Fight::new(
        &format!(
            "{}{}",
            after_its_hit("TargetState", "value = 800"),
            given_counting_state(false)
        ),
        &states("4, Hit", 0, ""),
    );
    fight.first.constants.air_jump_count = 0;
    fight.second.constants.air_jump_count = 2;
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    for _ in 0..2 {
        tick(&fight, &mut state, NONE, NONE);
    }
    assert_eq!(state.players[1].state_owner, 0);
    assert_eq!(state.players[1].air_jumps, 2);
}

/// `P2Life` and `P2StateNo` read the opponent as it is when they are asked, after what the asker's
/// controllers did to it on the same tick.
#[test]
fn p2_triggers_see_what_earlier_controllers_did_on_the_same_tick() {
    let reads = "x = 0
[State 200, life]
type = TargetLifeAdd
trigger1 = MoveHit = 1
value = -10
absolute = 1
[State 200, read life]
type = VarSet
trigger1 = MoveHit = 1
v = 1
value = P2Life
[State 200, give]
type = TargetState
trigger1 = MoveHit = 1
value = 0
[State 200, read state]
type = VarSet
trigger1 = MoveHit = 1
v = 2
value = P2StateNo + 1
";
    let fight = Fight::new(&after_its_hit("TargetVelSet", reads), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert!(life(&state, 1) < FULL_LIFE, "its life was taken away");
    assert_eq!(
        state.players[0].cells[cell::FIRST_VARIABLE + 1],
        life(&state, 1),
        "after the add"
    );
    assert_eq!(
        state.players[0].cells[cell::FIRST_VARIABLE + 2],
        1,
        "in the state given, 0"
    );
}

/// Where the second player stands out of the first's reach.
const FAR_X: f64 = 140.0;

/// `InGuardDist` answers what hits were last looked for with: a player that moves in close with
/// its own controllers reads 0 on that tick, and 1 on the next. Follows Ikemen-GO.
#[test]
fn in_guard_distance_answers_what_hits_were_last_looked_for_with() {
    /// A state of attacking that reaches nobody, 60 in front of its player.
    const REACHING: i32 = 210;
    let reaches = format!(
        "[State 0, reach]
type = ChangeState
trigger1 = command = \"y\"
value = {REACHING}
[Statedef {REACHING}]
type = S
movetype = A
physics = S
anim = 0
ctrl = 0
[State {REACHING}, reach]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 0
guard.dist = 60
"
    );
    let moves_in = "[State 0, move in]
type = PosSet
trigger1 = Var(4) = 1
x = 70
[State 0, read]
type = VarSet
trigger1 = 1
v = 1
value = InGuardDist
";
    let fight = Fight::new(&states("4, Hit", 0, &reaches), &states("4, Hit", 0, moves_in));
    let in_guard_distance = |state: &FightState| state.players[1].cells[cell::FIRST_VARIABLE + 1];
    let mut state = fight.started();
    state.players[1].position.x = FAR_X;
    tick(&fight, &mut state, &[PlayerButton::Y], NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[0].state_number(), REACHING);
    assert_eq!(in_guard_distance(&state), 0, "110 away");
    state.players[1].cells[cell::FIRST_VARIABLE + 4] = 1;
    // Follows Ikemen-GO: `PosSet` counts x from where the camera looks, here a little right of
    // the stage's middle, so the player ends up a little over 40 away, within the 60.
    let camera_x = state.camera.position().x;
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[1].position.x, camera_x + SECOND_X, "about 40 away");
    assert_eq!(in_guard_distance(&state), 0, "as it was when hits were last looked for");
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(in_guard_distance(&state), 1);
}

/// A player whose state code gives it control back while an attack is near starts guarding on the
/// next tick, for the back it holds, as it wasn't ready as this one began.
#[test]
fn control_given_back_by_a_state_starts_a_guard_on_the_next_tick() {
    const THREATENING: i32 = 210;
    let threatens = format!(
        "[State 0, threaten]\ntype = ChangeState\ntrigger1 = command = \"y\"\nvalue = {THREATENING}\n\
         [Statedef {THREATENING}]\ntype = S\nmovetype = A\nphysics = S\nanim = 0\nctrl = 0\n\
         [State {THREATENING}, 1]\ntype = Null\ntrigger1 = 0\n"
    );
    let takes_control_back = "[State 0, control]\ntype = CtrlSet\ntrigger1 = Var(4) = 1\nvalue = 1\n";
    let fight = Fight::new(
        &states("4, Hit", 0, &threatens),
        &states("4, Hit", 0, takes_control_back),
    );
    let mut state = fight.fighting();
    state.players[1].cells[cell::CONTROL] = 0;
    tick(&fight, &mut state, &[PlayerButton::Y], BACK);
    for _ in 0..3 {
        tick(&fight, &mut state, NONE, BACK);
    }
    assert_eq!(state.players[1].state_number(), STANDING, "without control it can't");
    state.players[1].cells[cell::FIRST_VARIABLE + 4] = 1;
    tick(&fight, &mut state, NONE, BACK);
    assert_eq!(
        state.players[1].state_number(),
        STANDING,
        "it wasn't ready as the tick began"
    );
    tick(&fight, &mut state, NONE, BACK);
    assert_eq!(state.players[1].state_number(), GUARD_STANDING);
}

/// `chainid` goes by the `id` of the last hit, whoever gave it. Follows Ikemen-GO.
#[test]
fn a_chained_attack_follows_another_players_hit() {
    const ANOTHER: i32 = 999;
    for (last_id, lands) in [(7, true), (8, false)] {
        let fight = Fight::new(&hit_with("chainid = 7"), &states("4, Hit", 0, ""));
        let mut state = fight.started();
        tick(&fight, &mut state, X, NONE);
        let target = &mut state.players[1];
        target.cells[cell::MOVE_TYPE] = cell::move_type_number(MoveType::BeingHit);
        target.get_hit.hit_id = last_id;
        target.get_hit.attacker_id = ANOTHER;
        tick(&fight, &mut state, NONE, NONE);
        assert_eq!(move_hit(&state, 0) != 0, lands, "after a hit of id {last_id}");
    }
}

/// How far behind an attack leaves its attacker, by the numbers an author worked out and then found
/// in play: with 21 ticks of its attack left after the contact, 5 ticks behind a hit of 16 ticks
/// and 11 behind a guard of 10.
/// <https://mugenguild.com/forum/topics/trying-apply-proper-hit-stun-and-guard-stun-get-proper-frame-advantages-178274.msg2324564.html#msg2324564>
#[test]
fn an_attack_leaves_its_attacker_behind_by_what_it_has_left_less_the_stun() {
    const CONTACT: i32 = 1;
    const LEFT_AFTER_CONTACT: i32 = 21;
    const LONGEST: u32 = 60;
    let free_at = CONTACT + LEFT_AFTER_CONTACT + 1;
    let attacker = states("4, Hit", 0, "")
        .replacen("pausetime = 0, 0", "pausetime = 7, 7", 1)
        .replacen(
            "ground.hittime = 60",
            "ground.hittime = 16\nguard.hittime = 10\nguard.slidetime = 10\nguard.ctrltime = 10",
            1,
        )
        .replacen("trigger1 = Time = 3", &format!("trigger1 = Time = {free_at}"), 1)
        .replacen("fall = 1", "fall = 0", 1);
    for (holds, stunned_in, behind) in [(NONE, HIT_SHAKE, 5), (BACK, GUARD_SHAKE, 11)] {
        let fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
        let mut state = fight.started();
        attack(&fight, &mut state, X, holds);
        assert_eq!(state.players[1].state_number(), stunned_in);
        let mut free = [None; 2];
        for after in 1..=LONGEST {
            tick(&fight, &mut state, NONE, NONE);
            for (slot, busy_in) in [(0, ATTACKING), (1, stunned_in)] {
                if free[slot].is_none() && state.players[slot].state_number() != busy_in {
                    free[slot] = Some(after);
                }
            }
        }
        let [attacker_free, target_free] = free.map(|tick| tick.expect("free again"));
        assert_eq!(attacker_free - target_free, behind, "in {stunned_in}");
    }
}

/// One whose stun ends can't guard on the tick it does, and can from the next, as it has to be ready
/// as a tick begins: <https://w.atwiki.jp/mugencns/pages/42.html>.
#[test]
fn a_player_guards_from_the_tick_after_its_stun_ends() {
    let attacker = states("4, Hit", 0, "").replacen("fall = 1", "fall = 0", 1);
    let fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    while state.players[1].state_number() == HIT_SHAKE {
        assert!(!state.players[1].guarding);
        tick(&fight, &mut state, NONE, BACK);
    }
    assert!(state.players[1].has_control());
    assert!(!state.players[1].guarding, "on the tick it ends");
    tick(&fight, &mut state, NONE, BACK);
    assert!(state.players[1].guarding, "on the next");
}

/// `NumTarget` without an argument counts every target, whatever its hit's `id`.
#[test]
fn num_target_without_an_argument_counts_every_target() {
    let counts = "[State 200, all]
type = VarSet
trigger1 = 1
v = 1
value = NumTarget + NumTarget(42) * 10 + NumTarget(0) * 100 + NumTarget(-1) * 1000
";
    let attacker = states_with("4, Hit", 0, "", counts).replacen("attr = S, NA", "attr = S, NA\nid = 42", 1);
    let fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[0].attack.targets.len(), 1);
    assert_eq!(state.players[0].cells[cell::FIRST_VARIABLE + 1], 1 + 10 + 1000);
}

/// The attacker's states with `parameters` added to its `HitDef`.
fn hit_with(parameters: &str) -> String {
    states("4, Hit", 0, "").replacen("attr = S, NA", &format!("attr = S, NA\n{parameters}"), 1)
}

/// `TargetPowerAdd` reads `id` before `value`, whatever order they are written in. Follows
/// Ikemen-GO.
#[test]
fn target_power_add_reads_its_id_before_its_value() {
    let target_power = |parameters: &str| {
        let fight = Fight::new(&after_its_hit("TargetPowerAdd", parameters), &states("4, Hit", 0, ""));
        let mut state = fight.started();
        attack(&fight, &mut state, X, NONE);
        tick(&fight, &mut state, NONE, NONE);
        state.players[1].power()
    };
    let plain = target_power("value = 1000\nid = -1\npersistent = 0");
    assert!(plain >= 1000);
    // `id` sets var(5), which `value` then reads.
    let read_after_the_id = target_power("value = var(5)\nid = (var(5) := 1000) * 0 - 1\npersistent = 0");
    assert_eq!(read_after_the_id, plain);
}

/// Power a `HitDef` doesn't write is read from its damage right after the damage, before what
/// later parameters change.
#[test]
fn a_hit_defs_power_is_read_before_its_velocities() {
    let ten = "[State 0, ten]\ntype = VarSet\ntrigger1 = 1\nv = 0\nvalue = 10\n";
    let attacker = states("4, Hit", 0, ten)
        .replacen(
            &format!("damage = {ATTACK_DAMAGE}, {GUARD_DAMAGE}"),
            "damage = var(0), 0",
            1,
        )
        .replacen("ground.velocity = 0", "ground.velocity = (var(0) := 100), 0", 1);
    let fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    let definition = state.players[0].attack.definition.expect("its HitDef");
    assert_eq!(definition.damage, 10);
    assert_eq!(definition.get_power, [7, 3], "70% of 10, and half for a guard");
    assert_eq!(definition.give_power, [6, 3], "60% of 10, and half for a guard");
}

#[test]
fn p1stateno_and_p2stateno_of_minus_one_change_no_state() {
    let fight = Fight::new(&hit_with("p1stateno = -1"), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
    assert_eq!(state.players[0].state_number(), ATTACKING, "the attack goes on");

    for getp1state in ["p2getp1state = 0", "p2getp1state = 1"] {
        let fight = Fight::new(
            &hit_with(&format!("p2stateno = -1\n{getp1state}")),
            &states("4, Hit", 0, ""),
        );
        let mut state = fight.started();
        attack(&fight, &mut state, X, NONE);
        assert_eq!(state.players[1].state_number(), HIT_SHAKE, "its own reaction");
        assert_eq!(
            state.players[1].state_owner, 1,
            "with {getp1state}: no state change takes it into the attacker's states"
        );
        tick(&fight, &mut state, NONE, NONE);
    }
}

/// How many helpers [`makes_helpers`] makes.
const HELPERS_HIT: usize = 8;

/// The second player's states, with `extra_state_0`. On `var(3) = 1` it makes [`HELPERS_HIT`]
/// helpers 74 in front of it, which stand in its state 1000; from [`FAR_X`] that is 66, in reach
/// of the first player's attack and clear of its body. Projectiles pass through them while they
/// are hit.
fn makes_helpers(extra_state_0: &str) -> String {
    let helper = "[State -1, helper]
type = Helper
trigger1 = !IsHelper && Var(3) = 1
stateno = 1000
pos = 74, 0
";
    let helpers = helper.repeat(HELPERS_HIT);
    let made = format!(
        "{}[Statedef -1]
{helpers}[State -1, made]
type = VarSet
trigger1 = !IsHelper && Var(3) = 1
v = 3
value = 2
[Statedef 1000]
type = S
movetype = I
physics = S
anim = 0
[State 1000, 1]
type = Null
trigger1 = 0
",
        states("4, Hit", 0, extra_state_0)
    );
    made.replacen(
        "[State 5000, 1]",
        "[State 5000, through]\ntype = NotHitBy\ntrigger1 = IsHelper\nvalue = SCA, AP\n[State 5000, 1]",
        1,
    )
}

/// The first player hits every helper of [`makes_helpers`] while the second player stands out of
/// reach, then the second player comes back in reach, the helpers still being hit.
fn holding_many_targets(fight: &Fight, state: &mut FightState) {
    state.players[1].position.x = FAR_X;
    state.players[1].cells[cell::FIRST_VARIABLE + 3] = 1;
    tick(fight, state, NONE, NONE);
    attack(fight, state, X, NONE);
    for _ in 0..4 {
        tick(fight, state, NONE, NONE);
    }
    assert_eq!(state.players[0].state_number(), STANDING, "ready to attack again");
    assert_eq!(state.players[0].attack.targets.len(), HELPERS_HIT);
    state.players[1].position.x = SECOND_X;
}

/// An attacker holds as many targets as it hits: there is no cap. A `HitOverride` takes its
/// attack whatever it already holds, and makes no target. Follows Ikemen-GO.
#[test]
fn an_attacker_holding_many_targets_hits_one_more_and_an_override_takes_its_hit() {
    let fight = Fight::new(&states("4, Hit", 0, ""), &makes_helpers(""));
    let mut state = fight.started();
    holding_many_targets(&fight, &mut state);
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
    assert_eq!(state.players[0].attack.targets.len(), HELPERS_HIT + 1);

    let override_hits =
        "[State 0, override]\ntype = HitOverride\ntrigger1 = !IsHelper\nattr = SCA, NA\nstateno = 900\n";
    let fight = Fight::new(&states("4, Hit", 0, ""), &makes_helpers(override_hits));
    let mut state = fight.started();
    holding_many_targets(&fight, &mut state);
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), OVERRIDDEN);
    assert_eq!(
        state.players[0].attack.targets.len(),
        HELPERS_HIT,
        "no target for the override"
    );
}

#[test]
fn down_bounce_0_keeps_a_lying_targets_fall_from_bouncing() {
    let lies = "[State 0, lie]\ntype = StateTypeSet\ntrigger1 = 1\nstatetype = L\n";
    let attacker = hit_with("down.velocity = 0, -2\ndown.bounce = 0\nfall.yvelocity = -7").replacen(
        "hitflag = MAF",
        "hitflag = MAFD",
        1,
    );
    let fight = Fight::new(&attacker, &states("4, Hit", 0, lies));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].get_hit.fall_velocity_y, 0.0, "no bounce");
}

/// A super pause's `p2defmul` reaches a target that is guarding, as guarding is a state of being
/// hit: its defence is doubled, so what it takes is halved. It holds after the pause, through the
/// ticks the target stays in its guard states, and goes once the target is no longer being hit.
/// Follows Ikemen-GO.
#[test]
fn a_super_pause_strengthens_the_defence_of_a_guarding_target() {
    let pauses = "[State 200, pause]
type = SuperPause
trigger1 = MoveGuarded = 1
persistent = 0
time = 5
anim = -1
sound = -1
p2defmul = 2
";
    // The guard lasts through the pause.
    let attacker = states_with("4, Hit", 0, "", pauses).replacen(
        "guard.velocity = 0",
        &format!("guard.velocity = 0\nguard.hittime = {GUARD_TIME}"),
        1,
    );
    let fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
    let mut state = fight.fighting();
    let own_defence = state.players[1].get_hit.defence_multiplier;
    attack(&fight, &mut state, X, BACK);
    assert_eq!(state.players[1].state_number(), GUARD_SHAKE);
    fight_until(&fight, &mut state, |state| {
        state.pauses.kind_in_force() == Some(PauseKind::SuperPause)
    });
    assert_eq!(state.players[1].state_number(), GUARD_SHAKE, "still guarding");
    let halved = |state: &FightState| (state.players[1].get_hit.defence_multiplier - own_defence / 2.0).abs() < 1e-6;
    assert!(
        halved(&state),
        "half the damage: {} from {own_defence}",
        state.players[1].get_hit.defence_multiplier
    );
    fight_until(&fight, &mut state, |state| {
        state.pauses.kind_in_force() != Some(PauseKind::SuperPause)
    });
    // Past the pause, the target goes on guarding, and its defence stays as the pause left it.
    for _ in 0..AFTER_THE_PAUSE {
        tick(&fight, &mut state, NONE, BACK);
        assert_eq!(state.players[1].state_number(), GUARD_SHAKE, "still guarding");
        assert!(halved(&state), "{}", state.players[1].get_hit.defence_multiplier);
    }
    for _ in 0..GUARD_TIME {
        if state.players[1].move_type() != mugen_expressions::MoveType::BeingHit {
            break;
        }
        assert!(halved(&state), "while being hit");
        tick(&fight, &mut state, NONE, NONE);
    }
    assert_eq!(
        state.players[1].state_number(),
        GUARD_STANDING,
        "out of the guard's shake"
    );
    assert_eq!(
        state.players[1].get_hit.defence_multiplier, own_defence,
        "its own once it isn't being hit"
    );
}

/// Ticks past the super pause its target is watched while it still guards.
const AFTER_THE_PAUSE: usize = 5;
/// The `guard.hittime` of the guarded attack: longer than the pause and what follows it.
const GUARD_TIME: usize = 30;
/// Guarding standing, out of a guard's shake.
const GUARD_STANDING: i32 = 130;

/// The push back after a guard's shake, where a player holding back goes on guarding.
const GUARD_PUSHED: i32 = 151;
/// Back, for the first player, who faces right.
const FIRST_BACK: &[PlayerButton] = &[PlayerButton::Left];

/// What both characters have, with a guard's shake that goes on to [`GUARD_PUSHED`] once
/// `HitShakeOver`.
fn guards_then_pushed() -> String {
    let pushed_after_the_shake = format!(
        "[State 150, 1]
type = ChangeState
trigger1 = HitShakeOver
value = {GUARD_PUSHED}
[Statedef {GUARD_PUSHED}]
type = S
movetype = H
physics = S
anim = 0
[State {GUARD_PUSHED}, control]
type = CtrlSet
trigger1 = Time = GetHitVar(ctrltime)
value = 1
[State {GUARD_PUSHED}, 1]
type = ChangeState
trigger1 = HitOver
value = 130
ctrl = 1"
    );
    states("4, Hit", 0, "").replacen(
        "[State 150, 1]\ntype = ChangeState\ntrigger1 = HitOver\nvalue = 130",
        &pushed_after_the_shake,
        1,
    )
}

/// `Target` controllers act on a target that is guarding as on any other. The second
/// player attacks and the first guards it, then holds back through the guard's push, where a hit
/// would be guarded, when the attack's last tick takes its life.
#[test]
fn target_controllers_act_on_a_guarding_target() {
    const TAKEN: i32 = 100;
    let takes_life = format!(
        "[State 200, life]
type = TargetLifeAdd
trigger1 = MoveGuarded > 0 && Time = 3
value = -{TAKEN}
absolute = 1
id = 5
"
    );
    let attacker = states_with("4, Hit", 0, "", &takes_life).replacen("attr = S, NA", "attr = S, NA\nid = 5", 1);
    let fight = Fight::new(&guards_then_pushed(), &attacker);
    let mut state = fight.started();
    tick(&fight, &mut state, FIRST_BACK, X);
    for _ in 0..3 {
        tick(&fight, &mut state, FIRST_BACK, NONE);
    }
    assert_eq!(state.players[0].state_number(), GUARD_PUSHED);
    assert_eq!(life(&state, 0), FULL_LIFE - GUARD_DAMAGE - TAKEN);
}

/// A guard's shake counts from the guard state's first tick: `HitShakeOver` there reads the
/// guard's shake, not what the player had before it, so it shakes before it is pushed.
#[test]
fn a_guard_state_reads_the_guards_shake_from_its_first_tick() {
    const SHAKE: i32 = 6;
    let attacker = hit_with(&format!("guard.pausetime = 0, {SHAKE}"));
    let fight = Fight::new(&guards_then_pushed(), &attacker);
    let mut state = fight.started();
    tick(&fight, &mut state, FIRST_BACK, X);
    for _ in 0..SHAKE {
        if state.players[0].state_number() == GUARD_SHAKE {
            break;
        }
        tick(&fight, &mut state, FIRST_BACK, NONE);
    }
    assert_eq!(state.players[0].state_number(), GUARD_SHAKE, "it guards");
    assert_eq!(
        state.players[0].cells[cell::HIT_SHAKE_OVER],
        0,
        "the guard's shake has begun"
    );
    tick(&fight, &mut state, FIRST_BACK, NONE);
    assert_eq!(
        state.players[0].state_number(),
        GUARD_SHAKE,
        "it shakes before it is pushed"
    );
}

/// How long a guard lasts, by the times written: the ticks in the guard's states, those of them
/// without control, and what `GetHitVar` reads of its hit time, slide time and time to control.
/// Those that aren't written: the hit time is `ground.hittime`, the slide time `ground.slidetime`
/// and the time to control the slide time, for a `HitDef` and a `Projectile`. The first is from
/// the docs, the other two from authors: https://w.atwiki.jp/mugencns/pages/237.html
#[test]
fn a_guards_times_default_to_the_grounds_own() {
    const LONG_HIT: &str = "ground.hittime = 60\nground.slidetime = 10";
    const LONG_SLIDE: &str = "ground.hittime = 10\nground.slidetime = 60";
    for (ground, guard, lasts, without_control, times) in [
        (LONG_HIT, "", 62, 11, [60, 10, 10]),
        (LONG_SLIDE, "", 12, 12, [10, 60, 60]),
        (LONG_HIT, "guard.hittime = 25", 27, 11, [25, 10, 10]),
        (LONG_HIT, "guard.slidetime = 35", 62, 36, [60, 35, 35]),
        (LONG_HIT, "guard.ctrltime = 20", 62, 21, [60, 10, 20]),
        ("", "", 2, 1, [0, 0, 0]),
    ] {
        let times_written = format!("{ground}\n{guard}");
        let hits = states("4, Hit", 0, "").replacen("ground.hittime = 60", &times_written, 1);
        let fires = format!(
            "[State 0, fire]\ntype = Projectile\ntrigger1 = command = \"y\"\nprojanim = 200\nattr = S, NP\n\
             guardflag = MA\npausetime = 0, 0\nsparkno = -1\nguard.sparkno = -1\n{times_written}\n"
        );
        for (attacker, button) in [(hits, PlayerButton::X), (states("4, Hit", 0, &fires), PlayerButton::Y)] {
            let fight = Fight::new(&guards_then_pushed(), &attacker);
            let mut state = fight.fighting();
            tick(&fight, &mut state, FIRST_BACK, &[button]);
            let guards = |state: &FightState| [GUARD_SHAKE, GUARD_PUSHED].contains(&state.players[0].state_number());
            for _ in 0..AFTER_THE_GUARD {
                if guards(&state) {
                    break;
                }
                tick(&fight, &mut state, FIRST_BACK, NONE);
            }
            let get_hit = &state.players[0].get_hit;
            let read = [get_hit.hit_time, get_hit.slide_time, get_hit.control_time];
            let (mut ticks, mut uncontrolled) = (0, 0);
            while guards(&state) {
                ticks += 1;
                uncontrolled += i32::from(!state.players[0].has_control());
                // Holding nothing: with control it would walk out of the guard.
                tick(&fight, &mut state, NONE, NONE);
            }
            let name = format!("{button:?}: {times_written}");
            assert_eq!((ticks, uncontrolled, read), (lasts, without_control, times), "{name}");
        }
    }
}

/// The state of the reversing player's that its `p2stateno` gives the player it reverses.
const REVERSED: i32 = 910;
const REVERSED_STATE: &str = "[Statedef 910]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 910, 1]
type = Null
trigger1 = 0
";

/// The second player's states, standing in its attack's action with a `ReversalDef` for
/// standing normal attacks that has `extra` among its parameters.
fn reverses_with(extra: &str) -> String {
    let reversing = format!(
        "[State 0, action]
type = ChangeAnim
trigger1 = anim != 200
value = 200
[State 0, reversal]
type = ReversalDef
trigger1 = 1
reversal.attr = SCA, NA
p1stateno = {OVERRIDDEN}
{extra}"
    );
    format!("{}{REVERSED_STATE}", states("4, Hit", 0, &reversing))
}

/// A `ReversalDef`'s attack has no attributes of its own, so no `HitOverride` of the reversed
/// player's takes it, whatever it names, and the reversal's `p2stateno` applies. Follows
/// Ikemen-GO.
#[test]
fn a_reversal_gives_its_state_to_an_attacker_whose_override_names_every_attack() {
    let overrides = "[State 200, override]\ntype = HitOverride\ntrigger1 = 1\nattr = SCA, AA\nstateno = 900\n";
    let fight = Fight::new(
        &states_with("4, Hit", 0, "", overrides),
        &reverses_with(&format!("p2stateno = {REVERSED}\n")),
    );
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[0].cells[cell::MOVE_REVERSED], 1);
    assert_eq!(state.players[1].state_number(), OVERRIDDEN, "the reverser's p1stateno");
    assert_eq!(state.players[0].state_number(), REVERSED, "the reversal's p2stateno");
    assert_eq!(state.players[0].state_owner, 1, "in the reverser's states");
}

#[test]
fn hitonce_is_spent_by_an_override_and_by_a_reversal() {
    let override_hits = "[State 0, override]\ntype = HitOverride\ntrigger1 = 1\nattr = SCA, NA\nstateno = 900\n";
    let fight = Fight::new(&hit_with("hitonce = 1"), &states("4, Hit", 0, override_hits));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), OVERRIDDEN);
    assert!(!state.players[0].attack.active, "the override took the one hit");

    // A reversal made once reverses once.
    let reverses_once = "\
[State 0, action]
type = ChangeAnim
trigger1 = anim != 200
value = 200
[State 0, reversal]
type = ReversalDef
trigger1 = Var(5) = 0
reversal.attr = SCA, NA
hitonce = 1
[State 0, made]
type = VarSet
trigger1 = 1
v = 5
value = 1
";
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, reverses_once));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[0].cells[cell::MOVE_REVERSED], 1);
    for _ in 0..30 {
        tick(&fight, &mut state, NONE, NONE);
    }
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE, "the second attack lands");
}

#[test]
fn a_projectile_gives_the_states_its_player_ran_when_it_was_fired() {
    // The second player hits the first into its state 810, where the first fires a projectile
    // whose p2getp1state gives the second player's states, then goes back to its own before the
    // projectile, fired from behind it, gets there.
    let gives = "
[Statedef 810]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 810, fire]
type = Projectile
trigger1 = Time = 0
projanim = 200
attr = S, NP
damage = 10
offset = -60, 0
velocity = 10, 0
p2stateno = 900
p2getp1state = 1
[State 810, back]
type = SelfState
trigger1 = Time = 1
value = 0
";
    let second = format!("{}{gives}", after_its_hit("TargetState", "value = 810"));
    let fight = Fight::new(&states("4, Hit", 0, ""), &second);
    let mut state = fight.started();
    attack(&fight, &mut state, NONE, X);
    for _ in 0..12 {
        tick(&fight, &mut state, NONE, NONE);
        if state.players[1].state_number() == OVERRIDDEN {
            break;
        }
    }
    assert_eq!(
        state.players[0].state_owner, 0,
        "the first player is back in its own states"
    );
    assert_eq!(state.players[1].state_number(), OVERRIDDEN);
    assert_eq!(state.players[1].state_owner, 1, "the second player's own 900");
}

#[test]
fn a_projectile_an_override_takes_makes_no_target() {
    let fires = "[State 0, fire]
type = Projectile
trigger1 = command = \"y\"
projanim = 200
attr = S, NP
damage = 10
";
    let override_hits = "[State 0, override]\ntype = HitOverride\ntrigger1 = 1\nattr = SCA, AP\nstateno = 900\n";
    let fight = Fight::new(&states("4, Hit", 0, fires), &states("4, Hit", 0, override_hits));
    let mut state = fight.started();
    tick(&fight, &mut state, &[PlayerButton::Y], NONE);
    for _ in 0..3 {
        if state.players[1].state_number() == OVERRIDDEN {
            break;
        }
        tick(&fight, &mut state, NONE, NONE);
    }
    assert_eq!(state.players[1].state_number(), OVERRIDDEN);
    assert!(state.players[0].attack.targets.is_empty());

    // The same with the attacker already holding many targets.
    let fight = Fight::new(&states("4, Hit", 0, fires), &makes_helpers(override_hits));
    let mut state = fight.started();
    holding_many_targets(&fight, &mut state);
    tick(&fight, &mut state, &[PlayerButton::Y], NONE);
    for _ in 0..3 {
        if state.players[1].state_number() == OVERRIDDEN {
            break;
        }
        tick(&fight, &mut state, NONE, NONE);
    }
    assert_eq!(state.players[1].state_number(), OVERRIDDEN);
    let second = state.players[1].cells[cell::ID];
    let targets = &state.players[0].attack.targets;
    assert_eq!(targets.len(), HELPERS_HIT);
    assert!(targets.iter().all(|target| target.id != second));
}

/// Target controllers read all their parameters, then look for targets: with none, the
/// parameters still run. Follows Ikemen-GO.
#[test]
fn target_controllers_with_no_target_still_read_their_parameters() {
    let reads = "[State 0, power]
type = TargetPowerAdd
trigger1 = 1
id = (var(1) := 1) - 2
value = (var(2) := 1)
[State 0, set]
type = TargetVelSet
trigger1 = 1
id = (var(3) := 1) - 2
x = (var(4) := 1)
y = (var(5) := 1)
[State 0, add]
type = TargetVelAdd
trigger1 = 1
id = (var(6) := 1) - 2
x = (var(7) := 1)
y = (var(8) := 1)
[State 0, facing]
type = TargetFacing
trigger1 = 1
id = (var(9) := 1) - 2
value = (var(10) := 1)
";
    let fight = Fight::new(&states("4, Hit", 0, reads), &states("4, Hit", 0, ""));
    let state = fight.started();
    assert!(state.players[0].attack.targets.is_empty());
    let read: [i32; 10] = std::array::from_fn(|index| state.players[0].cells[cell::FIRST_VARIABLE + 1 + index]);
    assert_eq!(read, [1; 10], "var(1) to var(10)");
}

/// `air.fall` not written takes the value `fall` gave, without reading `fall` again. Follows
/// Ikemen-GO.
#[test]
fn air_fall_not_written_takes_the_value_fall_gave() {
    // True the first time it is read, false the second.
    let attacker = states("4, Hit", 0, "").replacen("fall = 1", "fall = (var(1) := var(1) + 1) = 1", 1);
    let fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    let definition = state.players[0].attack.definition.expect("its HitDef");
    assert_eq!(state.players[0].cells[cell::FIRST_VARIABLE + 1], 1, "read once");
    assert!(definition.fall);
    assert!(definition.air_fall);
}

/// A `SelfState` in -2 brings a player back to its own states in time for its own -1 that tick.
#[test]
fn self_state_in_minus_two_lets_its_own_minus_one_run_on_the_same_tick() {
    let returns = "
[Statedef -2]
[State -2, back]
type = SelfState
trigger1 = StateNo = 800
value = 0
[Statedef -1]
[State -1, count]
type = VarSet
trigger1 = Time = 0 && PrevStateNo = 800
v = 3
value = 1
";
    let attacker = format!("{}{GIVEN_STATE}", after_its_hit("TargetState", "value = 800"));
    let fight = Fight::new(&attacker, &format!("{}{returns}", states("4, Hit", 0, "")));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    for _ in 0..3 {
        tick(&fight, &mut state, NONE, NONE);
    }
    assert_eq!(
        state.players[1].cells[cell::PREVIOUS_STATE_NUMBER],
        800,
        "it was given 800"
    );
    assert_eq!(
        state.players[1].cells[cell::FIRST_VARIABLE + 3],
        1,
        "and -1 saw it come back"
    );
}

#[test]
fn a_hit_override_in_a_slot_out_of_range_takes_the_first() {
    let override_hits =
        "[State 0, override]\ntype = HitOverride\ntrigger1 = 1\nattr = SCA, NA\nslot = 8\nstateno = 900\n";
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, override_hits));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), OVERRIDDEN);
}

/// `TargetBind` takes its `time` as written, so one below -1 holds its target with no end, as -1
/// does, and its `pos` with its fractions. Follows Ikemen-GO.
#[test]
fn target_bind_takes_its_time_and_pos_as_written() {
    let fight = Fight::new(
        &after_its_hit("TargetBind", "time = -3\npos = 10.5, -2.5\npersistent = 0"),
        &states("4, Hit", 0, ""),
    );
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    let hold = state.players[1].hold.expect("the target is held");
    assert_eq!(hold.time, HoldTime::WithoutEnd);
    assert_eq!((hold.offset_x, hold.offset_y), (Some(10.5), Some(-2.5)));
    for _ in 0..5 {
        tick(&fight, &mut state, NONE, NONE);
    }
    assert!(state.players[1].hold.is_some(), "it doesn't run out");
}

/// A `HitDef` takes its values as written, outside the ranges the documentation gives too, but an
/// `id` below 0, which is 0. `snap` and `sparkxy` keep their fractions. Follows Ikemen-GO.
#[test]
fn a_hit_def_takes_its_values_as_written_but_a_negative_id() {
    let attacker = states("-2, Hit", 0, "").replacen(
        "attr = S, NA",
        "attr = S, NA
id = -5
chainid = -7
nochainid = -3, -4
fall.recovertime = -10
down.hittime = -6
p1getp2facing = -3
snap = 10.5, 2.5
sparkxy = 3.5, -7.5",
        1,
    );
    let fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    let definition = state.players[0].attack.definition.expect("its HitDef");
    assert_eq!(definition.id, 0);
    assert_eq!(definition.chain_id, -7);
    assert_eq!(definition.no_chain_id, [-3, -4]);
    assert_eq!(definition.priority, -2);
    assert_eq!(definition.fall_recover_time, -10);
    assert_eq!(definition.down_hit_time, -6);
    assert_eq!(definition.attacker_gets_target_facing, -3);
    assert_eq!(definition.snap, [Some(10.5), Some(2.5)]);
    assert_eq!(definition.spark_position, GameVector::new(3.5, -7.5));
}

/// `projhits` is taken as written: a projectile with fewer than one hit hits nobody. Follows
/// Ikemen-GO.
#[test]
fn a_projectile_with_hits_below_one_hits_nobody() {
    let fires = "[State 0, fire]
type = Projectile
trigger1 = command = \"y\"
projanim = 200
attr = S, NP
damage = 10
projhits = -2
";
    let fight = Fight::new(&states("4, Hit", 0, fires), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, &[PlayerButton::Y], NONE);
    assert_eq!(state.players[0].projectiles[0].hits, -2);
    for _ in 0..10 {
        tick(&fight, &mut state, NONE, NONE);
    }
    assert_eq!(state.players[1].state_number(), STANDING);
    assert_eq!(life(&state, 1), FULL_LIFE);
}

/// A character twice as wide as the game, whose units are half the game's.
const WIDE: u32 = 2 * GAME_WIDTH;

/// A target 320 wide, sent to a state of an attacker 640 wide, shakes the screen by the
/// attacker's units, as its states are written in them.
#[test]
fn an_env_shake_in_a_given_state_is_in_its_givers_units() {
    let given = "
[Statedef 800]
type = S
movetype = H
physics = N
anim = 0
ctrl = 0
[State 800, shake]
type = EnvShake
trigger1 = Time = 0
time = 30
ampl = -8
";
    let attacker = format!("{}{given}", after_its_hit("TargetState", "value = 800"));
    let mut fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
    fight.first = character_in(&attacker, COMMANDS, WIDE);
    let mut state = fight.started();
    // The attacker's reach is halved with its units.
    state.players[1].position.x = FIRST_X + 20.0;
    attack(&fight, &mut state, X, NONE);
    fight_until(&fight, &mut state, |state| state.players[1].state_number() == 800);
    assert_eq!(state.players[1].state_owner, 0);
    assert_eq!(state.shake.amplitude, -4.0, "-8 of units half the game's");
}

/// A fall's shake keeps the units of the attack that left it.
#[test]
fn a_fall_shake_is_in_the_attackers_units() {
    let attacker = states_with("4, Hit", 0, "", "fall.envshake.time = 30\nfall.envshake.ampl = -8\n");
    let falls = format!(
        "{}[Statedef -1]\n[State -1, fall shake]\ntype = FallEnvShake\ntrigger1 = MoveType = H\n",
        states("4, Hit", 0, "")
    );
    let mut fight = Fight::new(&attacker, &falls);
    fight.first = character_in(&attacker, COMMANDS, WIDE);
    let mut state = fight.started();
    state.players[1].position.x = FIRST_X + 20.0;
    attack(&fight, &mut state, X, NONE);
    fight_until(&fight, &mut state, |state| state.shake.time != 0);
    assert_eq!(
        state.shake.amplitude, -4.0,
        "-8 of the attacker's units, half the game's"
    );
}

/// How long the attacker of the next test stops for when its hit lands, in ticks.
const LINK_PAUSE: i32 = 8;

#[test]
fn a_command_entered_during_a_hit_pause_is_still_true_on_the_first_tick_after_it() {
    // The attack can be cancelled with y, whose command lasts a tick. Nothing of a state runs
    // while its player is stopped by a hit, so the first tick that can read the button is the
    // one after the pause: the command is kept for it.
    let cancel = "[State 200, cancel]\ntype = ChangeState\ntrigger1 = command = \"y\"\nvalue = 900\n";
    let pausing = format!("pausetime = {LINK_PAUSE}, {LINK_PAUSE}");
    let attacker = states_with("4, Hit", 0, "", cancel).replace("pausetime = 0, 0", &pausing);
    let fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
    let paused = |state: &FightState| state.players[0].cells[cell::HIT_PAUSE_TIME] > 0;

    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
    tick(&fight, &mut state, NONE, NONE);
    assert!(paused(&state), "the attacker is stopped by its hit");
    // The button, pressed and let go while it is stopped.
    tick(&fight, &mut state, &[PlayerButton::Y], NONE);
    assert_eq!(state.players[0].state_number(), ATTACKING, "nothing reads it yet");
    let mut ticks = 0;
    while paused(&state) {
        tick(&fight, &mut state, NONE, NONE);
        assert_eq!(state.players[0].state_number(), ATTACKING);
        ticks += 1;
        assert!(ticks <= LINK_PAUSE, "the pause never ended");
    }
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(
        state.players[0].state_number(),
        OVERRIDDEN,
        "cancelled on the first tick it runs again"
    );

    // Without a pause the same command is gone a tick after the button.
    let fight = Fight::new(&states_with("4, Hit", 0, "", ""), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, &[PlayerButton::Y], NONE);
    tick(&fight, &mut state, NONE, NONE);
    tick(&fight, &mut state, NONE, NONE);
    let y = fight
        .first
        .commands
        .names()
        .iter()
        .position(|name| name == "y")
        .unwrap();
    assert_eq!(
        state.players[0].cells[cell::FIRST_COMMAND + y],
        0,
        "it lasts its tick and no longer"
    );
}

fn fight_until(fight: &Fight, state: &mut FightState, done: impl Fn(&FightState) -> bool) {
    for _ in 0..10 {
        if done(state) {
            return;
        }
        tick(fight, state, NONE, NONE);
    }
    panic!("never happened");
}

/// How many explods with `id` the player in `slot` shows.
fn explods_of(state: &FightState, slot: usize, id: i32) -> usize {
    state
        .explods
        .iter()
        .filter(|explod| explod.owner == Some(slot) && explod.id == id)
        .count()
}

/// The ID of the explods the tests of what removes them make.
const AURA: i32 = 1201;

/// A special move entered with y, whose first state makes an aura that stays until it is
/// removed, and through hits, and removes it only as it leaves, at `Time = 6`.
const AURA_MOVE: &str = "\
[State 0, special]
type = ChangeState
trigger1 = command = \"y\"
value = 1200
[Statedef 1200]
type = S
movetype = A
physics = S
anim = 0
ctrl = 0
[State 1200, aura]
type = Explod
trigger1 = Time = 0
anim = 0
id = 1201
postype = p1
bindtime = 1
removetime = -1
removeongethit = 0
[State 1200, aura off]
type = RemoveExplod
trigger1 = Time = 6
id = 1201
[State 1200, done]
type = ChangeState
trigger1 = Time = 6
value = 0
ctrl = 1
";

#[test]
fn an_aura_that_only_its_state_removes_stays_when_a_hit_takes_the_player_out_of_it() {
    // Nothing removes an explod because its player left the state that made it: hit before
    // `Time = 6`, the move never removes its aura, and `removeongethit = 0` keeps it through
    // the hit. Only the next round takes it away.
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, AURA_MOVE));
    let mut state = fight.started();
    tick(&fight, &mut state, X, &[PlayerButton::Y]);
    assert_eq!(state.players[1].state_number(), 1200);
    assert_eq!(explods_of(&state, 1, AURA), 1, "made on the move's first tick");
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE, "hit at the move's Time = 1");
    assert_eq!(explods_of(&state, 1, AURA), 1, "kept through the hit");
    for _ in 0..120 {
        tick(&fight, &mut state, NONE, NONE);
    }
    assert_eq!(state.players[1].state_number(), STANDING, "over the hit");
    assert_eq!(explods_of(&state, 1, AURA), 1, "still there");
}

/// The ID of an explod the tests of what removes them make, which a hit doesn't remove.
const KEPT: i32 = 1202;

/// Makes, once, an explod that goes when its player is hit and one that doesn't.
const GLOWS: &str = "\
[State 0, glow]
type = Explod
trigger1 = !Var(9)
anim = 0
id = 1201
removetime = -1
removeongethit = 1
[State 0, kept]
type = Explod
trigger1 = !Var(9)
anim = 0
id = 1202
removetime = -1
removeongethit = 0
[State 0, made]
type = VarSet
trigger1 = 1
v = 9
value = 1
";

#[test]
fn a_knockout_that_isnt_a_hit_keeps_the_explods_a_hit_would_remove() {
    // A drain of its own takes its last life with y: no hit, but a knockout, which only takes
    // its life and control, and leaves its explods as they are.
    let drains = "\
[State 0, drain]
type = LifeAdd
trigger1 = command = \"y\"
value = -10000
kill = 1
";
    let fight = Fight::new(
        &states("4, Hit", 0, ""),
        &states("4, Hit", 0, &format!("{GLOWS}{drains}")),
    );
    let mut state = fight.started();
    assert_eq!(explods_of(&state, 1, AURA), 1);
    tick(&fight, &mut state, NONE, &[PlayerButton::Y]);
    assert_eq!(state.players[1].cells[cell::ALIVE], 0, "knocked out on the tick");
    assert_eq!(state.players[1].cells[cell::CONTROL], 0, "and out of control");
    assert_eq!(
        explods_of(&state, 1, AURA),
        1,
        "`removeongethit = 1` stays: no hit took it"
    );
    assert_eq!(explods_of(&state, 1, KEPT), 1, "`removeongethit = 0` stays");
}

/// An explod with `removeongethit = 1` goes when its player is hit, and stays when it guards, the
/// attack a player's or a projectile's. Follows Ikemen-GO.
#[test]
fn a_guard_keeps_the_explods_a_hit_would_remove() {
    let fires = "[State 0, fire]
type = Projectile
trigger1 = command = \"y\"
projanim = 200
attr = S, NP
guardflag = MA
damage = 10
";
    for button in [PlayerButton::X, PlayerButton::Y] {
        for (holds, reached, left) in [(BACK, GUARD_SHAKE, 1), (NONE, HIT_SHAKE, 0)] {
            let fight = Fight::new(&states("4, Hit", 0, fires), &states("4, Hit", 0, GLOWS));
            let mut state = fight.fighting();
            assert_eq!(explods_of(&state, 1, AURA), 1);
            tick(&fight, &mut state, &[button], holds);
            for _ in 0..2 {
                if state.players[1].state_number() != reached {
                    tick(&fight, &mut state, NONE, holds);
                }
            }
            assert_eq!(state.players[1].state_number(), reached, "{button:?}");
            assert_eq!(explods_of(&state, 1, AURA), left, "{button:?}, in state {reached}");
            assert_eq!(explods_of(&state, 1, KEPT), 1, "{button:?}, in state {reached}");
        }
    }
}

/// A hit of no type is no hit for its target: the explods a hit would remove stay, whether it
/// gives the target a state or not. Follows Ikemen-GO.
#[test]
fn a_hit_of_no_type_keeps_the_explods_a_hit_would_remove() {
    for gives_a_state in [false, true] {
        let given = if gives_a_state { "\np2stateno = 800" } else { "" };
        let attacker = format!(
            "{}{GIVEN_STATE}",
            hit_with(&format!("ground.type = none\nair.type = none{given}"))
        );
        let fight = Fight::new(&attacker, &states("4, Hit", 0, GLOWS));
        let mut state = fight.started();
        assert_eq!(explods_of(&state, 1, AURA), 1);
        attack(&fight, &mut state, X, NONE);
        tick(&fight, &mut state, NONE, NONE);
        let expected = if gives_a_state { 800 } else { STANDING };
        assert_eq!(state.players[1].state_number(), expected);
        assert_eq!(
            explods_of(&state, 1, AURA),
            1,
            "`removeongethit = 1` stays, given a state: {gives_a_state}"
        );
        assert_eq!(explods_of(&state, 1, KEPT), 1);
    }
}

#[test]
fn a_hit_of_no_type_counts_for_nothing_but_shows_its_spark_and_its_states() {
    /// Ticks the hit's `envshake` lasts.
    const SHAKE_TIME: i32 = 10;
    // A hit of type `none` shows its spark, gives its attacker its `p1stateno` and shakes the
    // screen as written, but gives no power and no combo. Follows Ikemen-GO.
    let parameters = format!(
        "ground.type = none\nair.type = none\nenvshake.time = {SHAKE_TIME}\ngetpower = 100\np1stateno = {OVERRIDDEN}"
    );
    let attacker = hit_with(&parameters).replacen("\nsparkno = -1", "\nsparkno = S0", 1);
    let fight = Fight::new(&attacker, &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[0].state_number(), OVERRIDDEN, "its `p1stateno` applies");
    assert_eq!(state.players[1].state_number(), STANDING);
    assert_eq!(life(&state, 1), FULL_LIFE);
    assert!(
        state.explods.iter().any(|explod| explod.owner.is_none()),
        "its spark shows"
    );
    assert_eq!(state.shake.time, SHAKE_TIME, "its shake, as written");
    assert_eq!(state.combo_hits[0].added, 0, "no combo");
    assert_eq!(state.players[0].power(), 0, "no power");
    // For its attacker it still lands: a hit and a contact, not guarded, counted once in
    // `HitCount` and `UniqHitCount`.
    let attacker_cells = [
        cell::MOVE_HIT,
        cell::MOVE_CONTACT,
        cell::MOVE_GUARDED,
        cell::HIT_COUNT,
        cell::UNIQUE_HIT_COUNT,
    ]
    .map(|index| state.players[0].cells[index]);
    assert_eq!(attacker_cells, [1, 1, 0, 1, 1]);

    // With a type, the same hit counts for all of it.
    let typed = attacker.replace("ground.type = none\nair.type = none\n", "");
    let fight = Fight::new(&typed, &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
    assert_ne!(state.shake.time, 0);
    assert_eq!(state.combo_hits[0].added, 1);
    assert_eq!(state.players[0].power(), 100);
    assert_eq!(state.players[0].cells[cell::HIT_COUNT], 1);
    assert_eq!(state.players[0].cells[cell::UNIQUE_HIT_COUNT], 1);
}

/// An attacker that hits on every tick, the target standing again on each tick after a hit.
/// Follows Ikemen-GO, which sees a combo end before the tick's attacks land: the target is free
/// on the very tick it is hit again, so each hit starts a combo of its own.
#[test]
fn a_player_hit_again_on_the_tick_it_is_free_is_in_a_new_combo() {
    let attacker = hit_with("").replacen("trigger1 = Time = 1", "trigger1 = Time >= 1", 1);
    let attacker = attacker.replacen("trigger1 = Time = 3", "trigger1 = Time = 10", 1);
    let hits_shown = |target: &str| {
        let fight = Fight::new(&attacker, target);
        let mut state = fight.started();
        attack(&fight, &mut state, X, NONE);
        let mut landed = state.combo_hits[0].added;
        for _ in 0..3 {
            tick(&fight, &mut state, NONE, NONE);
            landed += state.combo_hits[0].added;
        }
        assert_eq!(landed, 4, "a hit on each tick");
        state.fight_screen.combos[0].hits
    };
    let stays_hit = states("4, Hit", 0, "");
    assert_eq!(hits_shown(&stays_hit), 4, "one combo while it is being hit");
    let free_at_once = stays_hit.replacen("trigger1 = HitOver", "trigger1 = 1", 1);
    assert_ne!(free_at_once, stays_hit);
    assert_eq!(hits_shown(&free_at_once), 1, "a combo a hit");
}

/// Follows Ikemen-GO: a combo's counter stays its whole time again when the combo's damage
/// changes without a hit, however the life is lost.
#[test]
fn life_lost_in_a_combo_keeps_its_counter_up_for_its_whole_time_again() {
    let by_itself = "[State 5000, 2]\ntype = LifeAdd\ntrigger1 = Time = 20\nvalue = -5\n";
    let by_its_attacker = "[State 0, 2]\ntype = TargetLifeAdd\ntrigger1 = NumTarget && Time = 18\nvalue = -5\n";
    let attacker = |extra: &str| states("4, Hit", 0, extra).replacen("attr = S, NA", "attr = S, NA\nnumhits = 2", 1);
    let target = |extra: &str| {
        let plain = states("4, Hit", 0, "");
        plain.replacen("[State 5000, 1]", &format!("{extra}[State 5000, 1]"), 1)
    };
    let restarts = |first: &str, second: &str| {
        let fight = Fight::new(first, second);
        let mut state = fight.started();
        attack(&fight, &mut state, X, NONE);
        // The hit's own damage lands on the tick after it.
        tick(&fight, &mut state, NONE, NONE);
        let mut restarts = 0;
        for _ in 0..40 {
            let (before, life_before) = (state.fight_screen.combos[0].timer, life(&state, 1));
            tick(&fight, &mut state, NONE, NONE);
            if state.fight_screen.combos[0].timer > before {
                assert!(life(&state, 1) < life_before, "only as life is lost");
                restarts += 1;
            }
        }
        assert_eq!(state.fight_screen.combos[0].shown_hits, 2);
        restarts
    };
    assert_eq!(restarts(&attacker(""), &target("")), 0);
    assert_eq!(restarts(&attacker(""), &target(by_itself)), 1);
    assert_eq!(restarts(&attacker(by_its_attacker), &target("")), 1);
}

/// A hit of no type that a `HitOverride` takes sends its target to the override's state, and
/// does none of what the hit would do on its own: here, no `envshake`. For its attacker it still
/// lands.
#[test]
fn a_hit_of_no_type_an_override_takes_goes_to_the_overrides_state_and_shakes_nothing() {
    let override_hits = "[State 0, override]\ntype = HitOverride\ntrigger1 = 1\nattr = SCA, NA\nstateno = 900\n";
    let attacker = hit_with("ground.type = none\nair.type = none\nenvshake.time = 10");
    let fight = Fight::new(&attacker, &states("4, Hit", 0, override_hits));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), OVERRIDDEN);
    assert_eq!(state.shake.time, 0, "no shake");
    assert_eq!(move_hit(&state, 0), 1, "the attacker hit");
}

/// A reversal is no hit for the player it reverses: the explods a hit would remove stay, whether
/// it gives that player a state or not. Follows Ikemen-GO.
#[test]
fn a_reversal_keeps_the_explods_a_hit_would_remove() {
    for gives_a_state in [false, true] {
        let given = if gives_a_state {
            format!("p2stateno = {REVERSED}\n")
        } else {
            String::new()
        };
        let fight = Fight::new(&states("4, Hit", 0, GLOWS), &reverses_with(&given));
        let mut state = fight.started();
        assert_eq!(explods_of(&state, 0, AURA), 1);
        attack(&fight, &mut state, X, NONE);
        assert_eq!(state.players[0].cells[cell::MOVE_REVERSED], 1);
        tick(&fight, &mut state, NONE, NONE);
        if gives_a_state {
            assert_eq!(state.players[0].state_number(), REVERSED);
        }
        assert_eq!(
            explods_of(&state, 0, AURA),
            1,
            "`removeongethit = 1` stays, given a state: {gives_a_state}"
        );
        assert_eq!(explods_of(&state, 0, KEPT), 1);
    }
}

/// A player already knocked out can still be hit: what a hit reaches doesn't ask whether it is
/// alive. Follows Ikemen-GO.
#[test]
fn a_knocked_out_player_can_still_be_hit() {
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, X, NONE);
    state.players[1].cells[cell::LIFE] = 0;
    state.players[1].cells[cell::ALIVE] = 0;
    tick(&fight, &mut state, NONE, NONE);
    assert_eq!(move_hit(&state, 0), 1, "the attack landed");
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
}

/// The attacks' states, with a hit that pauses its attacker and its target for `pause` ticks.
fn pausing_states(pause: i32, extra_state_200: &str) -> String {
    states_with("4, Hit", 0, "", extra_state_200).replace("pausetime = 0, 0", &format!("pausetime = {pause}, {pause}"))
}

/// An attacker hit on the tick its own attack lands gets no pause from its hit: being hit takes
/// its place. One that lands alone pauses its attacker. Follows Ikemen-GO.
#[test]
fn an_attacker_hit_as_its_attack_lands_gets_no_pause_from_it() {
    const PAUSE: i32 = 5;
    let pausing = pausing_states(PAUSE, "");
    let fight = Fight::new(&pausing, &pausing);
    let mut state = fight.started();
    tick(&fight, &mut state, X, X);
    tick(&fight, &mut state, NONE, NONE);
    for side in 0..2 {
        assert_eq!(state.players[side].state_number(), HIT_SHAKE, "they traded");
        assert_eq!(state.players[side].cells[cell::HIT_PAUSE_TIME], 0, "side {side}");
    }
    tick(&fight, &mut state, NONE, NONE);
    for side in 0..2 {
        assert_eq!(state.players[side].cells[cell::HIT_PAUSE_TIME], 0, "side {side}");
    }

    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[0].cells[cell::HIT_PAUSE_TIME], PAUSE);
    tick(&fight, &mut state, NONE, NONE);
    assert!(state.players[0].cells[cell::HIT_PAUSE_TIME] > 0, "alone, it pauses");
}

/// A `HitOverride`'s time counts down only on ticks out of its player's hit pause: one set as its
/// player's attack lands lasts through the pause the hit earns, then its whole time. Follows
/// Ikemen-GO.
#[test]
fn a_hit_overrides_time_waits_out_its_players_hit_pause() {
    const PAUSE: i32 = 5;
    const OVERRIDE_TIME: i32 = 3;
    let overrides = format!(
        "[State 200, override]\ntype = HitOverride\ntrigger1 = Time = 1\nattr = SCA, AA\n\
         time = {OVERRIDE_TIME}\nstateno = {OVERRIDDEN}\n"
    );
    let fight = Fight::new(&pausing_states(PAUSE, &overrides), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(move_hit(&state, 0), 1);
    let time_left = |state: &FightState| state.players[0].hit_overrides[0].time;
    assert_eq!(time_left(&state), OVERRIDE_TIME);
    for _ in 0..PAUSE {
        tick(&fight, &mut state, NONE, NONE);
        assert_eq!(time_left(&state), OVERRIDE_TIME, "held through the hit pause");
    }
    for left in (0..OVERRIDE_TIME).rev() {
        tick(&fight, &mut state, NONE, NONE);
        assert_eq!(time_left(&state), left);
    }
    assert!(!state.players[0].hit_overrides[0].is_on(), "gone once its time ran out");
}

/// A bound target is held forward of the way its attacker faces now: an attacker that turns takes
/// it round to its other side. Follows Ikemen-GO.
#[test]
fn an_attacker_that_turns_takes_its_bound_target_round_with_it() {
    const HELD_AHEAD: f64 = 50.0;
    let fight = Fight::new(
        &after_its_hit(
            "TargetBind",
            &format!(
                "time = 20\npos = {HELD_AHEAD}, 0\n\
                 [State 200, turn]\ntype = Turn\ntrigger1 = MoveHit = 1 && Var(1) = 0\n\
                 [State 200, once]\ntype = VarSet\ntrigger1 = MoveHit = 1\nv = 1\nvalue = 1"
            ),
        ),
        &states("4, Hit", 0, ""),
    );
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    tick(&fight, &mut state, NONE, NONE);
    let attacker = &state.players[0];
    assert!(attacker.facing.sign() < 0.0, "turned to face left");
    assert_eq!(state.players[1].position.x, attacker.position.x - HELD_AHEAD);
}

/// `states`, whose attack fires its `HitDef` again a tick after the first, in the same state.
fn with_a_second_hit_def(states: &str) -> String {
    let start = states.find("[State 200, hit]").expect("its HitDef");
    let end = states.find("[State 200, done]").expect("its end");
    let second = states[start..end]
        .replacen("[State 200, hit]", "[State 200, again]", 1)
        .replacen("trigger1 = Time = 1", "trigger1 = Time = 2", 1);
    states.replacen("[State 200, done]", &format!("{second}[State 200, done]"), 1)
}

/// Ticks until the first player stands again, its attack over, and then until any damage it
/// left has come off.
fn until_the_attack_is_over(fight: &Fight, state: &mut FightState) {
    fight_until(fight, state, |state| state.players[0].state_number() == STANDING);
    tick(fight, state, NONE, NONE);
}

/// An attack whose boxes are out for several ticks hits a target once; its `HitDef` firing again
/// makes a new attack, which hits it again. Follows Ikemen-GO and the documentation's
/// walk-through of `HitDef`.
#[test]
fn a_hit_def_reaches_a_target_once_and_firing_it_again_reaches_it_again() {
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), HIT_SHAKE);
    let target_id = state.players[1].id();
    assert!(state.players[0].attack.has_reached(target_id));
    until_the_attack_is_over(&fight, &mut state);
    assert_eq!(
        life(&state, 1),
        FULL_LIFE - ATTACK_DAMAGE,
        "its boxes stayed out, and it hit once"
    );
    assert_eq!(state.players[1].get_hit.times_reached, 1);

    let twice = with_a_second_hit_def(&states("4, Hit", 0, ""));
    let fight = Fight::new(&twice, &states("4, Hit", 0, ""));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    let first = state.players[0].attack.started;
    tick(&fight, &mut state, NONE, NONE);
    assert_ne!(
        state.players[0].attack.started, first,
        "the second HitDef is another attack"
    );
    until_the_attack_is_over(&fight, &mut state);
    assert_eq!(life(&state, 1), FULL_LIFE - 2 * ATTACK_DAMAGE, "each HitDef hit once");
    assert_eq!(state.players[1].get_hit.times_reached, 2);
}

/// An attack guarded, or taken by a `HitOverride`, has reached its target as a hit has: it
/// reaches it no more, though its boxes stay out and the target no longer guards or overrides.
#[test]
fn a_guarded_attack_or_one_an_override_took_reaches_that_target_no_more() {
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, ""));
    let mut state = fight.fighting();
    attack(&fight, &mut state, X, BACK);
    assert_eq!(state.players[1].state_number(), GUARD_SHAKE);
    until_the_attack_is_over(&fight, &mut state);
    assert_eq!(life(&state, 1), FULL_LIFE - GUARD_DAMAGE, "guarded once");
    assert_eq!(move_hit(&state, 0), 0, "and never hit");

    // The override lasts its one tick, in state 0: in its own state the target is open to a hit.
    let override_hits = "\
[State 0, override]
type = HitOverride
trigger1 = 1
attr = SCA, NA
stateno = 900
";
    let fight = Fight::new(&states("4, Hit", 0, ""), &states("4, Hit", 0, override_hits));
    let mut state = fight.started();
    attack(&fight, &mut state, X, NONE);
    assert_eq!(state.players[1].state_number(), OVERRIDDEN);
    until_the_attack_is_over(&fight, &mut state);
    assert_eq!(state.players[1].state_number(), OVERRIDDEN, "never hit after");
    assert_eq!(life(&state, 1), FULL_LIFE);
    assert_eq!(state.players[1].get_hit.times_reached, 1);
}

/// A helper's state: its attack, out for a few ticks, and then it goes.
const HELPER_ATTACK: &str = "\
[Statedef 1000]
type = S
movetype = A
physics = N
anim = 200
juggle = 0
[State 1000, hit]
type = HitDef
trigger1 = Time = 1
attr = S, NA
damage = 50, 10
priority = 4, Hit
hitflag = MAF
guardflag = MA
pausetime = 0, 0
ground.velocity = 0
ground.hittime = 60
guard.velocity = 0
sparkno = -1
guard.sparkno = -1
fall = 1
[State 1000, gone]
type = DestroySelf
trigger1 = Time = 3
";

/// `states` of a player that makes `count` helpers attacking at once when `y` is pressed.
fn making_helpers(count: usize) -> String {
    let makes: String = (0..count)
        .map(|index| {
            format!("[State 0, helper {index}]\ntype = Helper\ntrigger1 = command = \"y\"\nstateno = 1000\nid = 1\n")
        })
        .collect();
    format!("{}{HELPER_ATTACK}", states("4, Hit", 0, &makes))
}

const Y: &[PlayerButton] = &[PlayerButton::Y];

/// The slots helpers are in.
fn helper_slots(state: &FightState) -> Vec<usize> {
    (state.players.root_count()..state.players.reach())
        .filter(|&slot| state.players[slot].in_use)
        .collect()
}

/// Ticks until every helper is gone, and then until the damage they left has come off.
fn until_the_helpers_are_gone(fight: &Fight, state: &mut FightState) {
    fight_until(fight, state, |state| helper_slots(state).is_empty());
    tick(fight, state, NONE, NONE);
}

/// Each attacker keeps whom its own attack reached: two helpers hitting one target on the same
/// tick both land.
#[test]
fn two_helpers_hitting_one_target_on_the_same_tick_both_land() {
    let fight = Fight::new(&making_helpers(2), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, Y, NONE);
    assert_eq!(helper_slots(&state).len(), 2);
    tick(&fight, &mut state, NONE, NONE);
    let target_id = state.players[1].id();
    for slot in helper_slots(&state) {
        assert!(state.players[slot].attack.has_reached(target_id), "slot {slot}");
    }
    until_the_helpers_are_gone(&fight, &mut state);
    assert_eq!(life(&state, 1), FULL_LIFE - 2 * ATTACK_DAMAGE);
}

/// A helper that takes the slot another left has reached no one: it hits a target the one before
/// it hit.
#[test]
fn a_new_helper_in_the_slot_another_left_hits_whom_that_one_hit() {
    let fight = Fight::new(&making_helpers(1), &states("4, Hit", 0, ""));
    let mut state = fight.started();
    tick(&fight, &mut state, Y, NONE);
    let [first_slot] = helper_slots(&state)[..] else {
        panic!("one helper");
    };
    let first_id = state.players[first_slot].id();
    until_the_helpers_are_gone(&fight, &mut state);
    assert_eq!(life(&state, 1), FULL_LIFE - ATTACK_DAMAGE);

    tick(&fight, &mut state, Y, NONE);
    let [second_slot] = helper_slots(&state)[..] else {
        panic!("one helper");
    };
    assert_eq!(second_slot, first_slot, "the slot the first left");
    assert_ne!(state.players[second_slot].id(), first_id);
    until_the_helpers_are_gone(&fight, &mut state);
    assert_eq!(
        life(&state, 1),
        FULL_LIFE - 2 * ATTACK_DAMAGE,
        "hit again by the new helper"
    );
}
