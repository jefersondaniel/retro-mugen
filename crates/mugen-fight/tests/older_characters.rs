//! The rules for a character whose `mugenversion` is older than 1.0, each on the same state code
//! run once by a character of 1.0 and once by an older one.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_expressions::cell;
use mugen_fight::FightState;

use synthetic_fight::{Fight, NOTHING};

const PATIENCE: usize = 600;
/// A `mugenversion` written as a date, as WinMUGEN's characters say, reads as 0.
const OLDER_VERSION: f32 = 0.0;
const PAUSE_TIME: i32 = 5;
const OFFSET_X: f64 = 7.0;
/// `RoundState` while the round is fought.
const FIGHTING_ROUND_STATE: i32 = 2;

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

/// Swings once `var(5)` says so, with a `HitDef` whose pause is [`PAUSE_TIME`]. It pushes no
/// one, so that the other stays in reach, and it moves where it is drawn and hides on each tick it
/// runs its states, though not through a hit pause.
fn swings() -> String {
    format!(
        "\
[Statedef -1]
[State -1, push]
type = PlayerPush
trigger1 = 1
value = 0
[State -1, swing]
type = ChangeState
trigger1 = Var(5) = 1 && StateNo = 0 && Var(1) = 0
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
pausetime = {PAUSE_TIME}, {PAUSE_TIME}
[State 200, offset]
type = Offset
trigger1 = 1
x = {OFFSET_X}
[State 200, hide]
type = AssertSpecial
trigger1 = 1
flag = invisible
"
    )
}

/// A fight where the first side's player, of `version`, runs `states`, and the second stands.
fn fight(states: &str, version: f32) -> Fight {
    let mut fight = Fight::new(states, STANDS);
    fight.first.version = version;
    fight
}

/// What the attacker is through its own hit pause, tick by tick.
#[derive(Debug, PartialEq)]
struct HeldTick {
    draw_offset_x: f64,
    pushes_players: bool,
    visible: bool,
}

/// Runs the swing into the second side's player, standing just in front, and gives what each tick
/// of the attacker's hit pause leaves it as.
fn through_its_hit_pause(version: f32) -> Vec<HeldTick> {
    let fight = fight(&swings(), version);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fighting", |state| {
        state.players[0].cells[cell::ROUND_STATE] == FIGHTING_ROUND_STATE
    });
    state.players[1].position.x = state.players[0].position.x + 10.0;
    state.players[0].cells[cell::FIRST_VARIABLE + 5] = 1;
    fight.until(&mut state, PATIENCE, "hitting", |state| state.players[1].life() < 1000);
    let mut held = Vec::new();
    for _ in 0..PAUSE_TIME * 2 {
        state.tick(&fight.data(), NOTHING);
        if hit_pause(&state) > 0 {
            let player = &state.players[0];
            held.push(HeldTick {
                draw_offset_x: player.draw_offset.x,
                pushes_players: player.pushes_players,
                visible: player.is_visible(),
            });
        }
    }
    held
}

fn hit_pause(state: &FightState) -> i32 {
    state.players[0].cells[cell::HIT_PAUSE_TIME]
}

/// An older character's `pausetime` holds it a tick less.
#[test]
fn an_older_characters_attack_pauses_it_a_tick_less() {
    let current = through_its_hit_pause(mugen_characters::FIRST_CURRENT_RULES_VERSION).len();
    let older = through_its_hit_pause(OLDER_VERSION).len();
    assert!(current > 0);
    assert_eq!(older + 1, current);
}

/// Through its own hit pause, a character of 1.0 goes back to what it is drawn as by default:
/// where it is, and shown. An older one keeps what its last tick said. Pushing goes back to its
/// default only out of a hit pause, whatever the character's version, so both keep the
/// `PlayerPush` of their last tick. Follows Ikemen-GO.
#[test]
fn an_older_character_keeps_what_lasts_a_tick_through_its_hit_pause() {
    let current = through_its_hit_pause(mugen_characters::FIRST_CURRENT_RULES_VERSION);
    assert!(!current.is_empty());
    assert!(current.iter().all(|tick| *tick
        == HeldTick {
            draw_offset_x: 0.0,
            pushes_players: false,
            visible: true,
        }));
    let older = through_its_hit_pause(OLDER_VERSION);
    assert!(!older.is_empty());
    assert!(older.iter().all(|tick| *tick
        == HeldTick {
            draw_offset_x: OFFSET_X,
            pushes_players: false,
            visible: false,
        }));
}

const OFFSET_Y: f64 = 3.0;
/// The state the engine puts a player in when it lands.
const LANDING: i32 = 52;

/// Jumps once `var(5)` says so, and stands still where it lands. It is drawn [`OFFSET_X`] along
/// and [`OFFSET_Y`] down on every tick.
fn jumps_drawn_aside() -> String {
    format!(
        "\
[Statedef -1]
[State -1, offset]
type = Offset
trigger1 = 1
x = {OFFSET_X}
y = {OFFSET_Y}
[State -1, jump]
type = ChangeState
trigger1 = Var(5) = 1 && StateNo = 0 && Var(1) = 0
value = 600
[Statedef 600]
type = A
physics = A
velset = 0, -3
ctrl = 0
[State 600, once]
type = VarSet
trigger1 = Time = 0
v = 1
value = 1
[Statedef {LANDING}]
type = S
physics = S
ctrl = 0
[State {LANDING}, ground]
type = PosSet
trigger1 = 1
y = 0
[State {LANDING}, still]
type = VelSet
trigger1 = 1
y = 0
"
    )
}

/// Where a player is drawn from its axis on a tick.
#[derive(Debug, PartialEq)]
struct DrawnAside {
    x: f64,
    y: f64,
}

/// Where the first side's player, of `version`, is drawn from its axis on the tick it lands, and
/// on the next.
fn drawn_on_landing(version: f32) -> [DrawnAside; 2] {
    let fight = fight(&jumps_drawn_aside(), version);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fighting", |state| {
        state.players[0].cells[cell::ROUND_STATE] == FIGHTING_ROUND_STATE
    });
    state.players[0].cells[cell::FIRST_VARIABLE + 5] = 1;
    fight.until(&mut state, PATIENCE, "jumping", |state| {
        state.players[0].state_number() == 600
    });
    fight.until(&mut state, PATIENCE, "landing", |state| {
        state.players[0].state_number() == LANDING
    });
    let drawn = |state: &FightState| DrawnAside {
        x: state.players[0].draw_offset.x,
        y: state.players[0].draw_offset.y,
    };
    let landing = drawn(&state);
    state.tick(&fight.data(), NOTHING);
    [landing, drawn(&state)]
}

/// Follows Ikemen-GO: what `Offset` says lasts its tick, the one a player lands on too, whatever
/// its character's version.
#[test]
fn an_offset_lasts_through_the_tick_a_player_lands_on_whatever_the_version() {
    let written = || DrawnAside {
        x: OFFSET_X,
        y: OFFSET_Y,
    };
    for version in [OLDER_VERSION, mugen_characters::FIRST_CURRENT_RULES_VERSION] {
        assert_eq!(drawn_on_landing(version), [written(), written()], "version {version}");
    }
}

/// The synthetic fight's stage, with depths for its players to start at.
const STAGE_WITH_DEPTHS: &str = "\
[Info]
name = \"Deep\"
[Camera]
boundleft = -100
boundright = 100
[PlayerInfo]
p1startx = -70
p1startz = 3
p1facing = 1
p2startx = 70
p2startz = -4
p2facing = -1
leftbound = -1000
rightbound = 1000
[BGdef]
";
/// What [`STAGE_WITH_DEPTHS`] says of where each side's player starts in depth, in its units,
/// which are the characters' too.
const FIRST_START_Z: f32 = 3.0;
const SECOND_START_Z: f32 = -4.0;

/// The synthetic fight's stage, parsed.
fn stage_with_depths() -> mugen_stages::StageDefinition {
    mugen_stages::StageDefinition::from_text(
        "deep.def",
        &mugen_text::TextFile::parse(STAGE_WITH_DEPTHS),
        mugen_text::NO_LANGUAGE,
    )
}

/// Writes down its own `Pos Z` in `fvar(0)` and its enemy's in `fvar(1)` every tick.
const ASKS_DEPTH: &str = "\
[Statedef -2]
[State -2, own]
type = VarSet
trigger1 = 1
fv = 0
value = Pos Z
[State -2, enemy]
type = VarSet
trigger1 = 1
fv = 1
value = enemy, Pos Z
";

/// The `Pos Z` of the first side's player, of `version`, and of its enemy, as it reads them.
fn depths_read(version: f32) -> [f32; 2] {
    let mut fight = fight(ASKS_DEPTH, version);
    fight.stage = stage_with_depths();
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "fighting", |state| {
        state.players[0].cells[cell::ROUND_STATE] == FIGHTING_ROUND_STATE
    });
    state.tick(&fight.data(), NOTHING);
    let variables = &state.players[0].float_variables;
    [variables[0], variables[1]]
}

/// Follows Ikemen-GO and the documentation: the fight has no depth, so `Pos Z` is where the stage
/// starts a player in depth, its `p<n>startz`, for an older character, which the documentation
/// speaks of, and for a current one alike, as Ikemen-GO answers.
#[test]
fn pos_z_is_where_the_stage_starts_the_player_in_depth_whatever_the_version() {
    for version in [OLDER_VERSION, mugen_characters::FIRST_CURRENT_RULES_VERSION] {
        assert_eq!(
            depths_read(version),
            [FIRST_START_Z, SECOND_START_Z],
            "version {version}"
        );
    }
}

/// Reads its own depth into `fvar(1)`, `HitVel Z` into `fvar(2)`, `Vel Z` into `fvar(3)`, and
/// the enemy's `Pos Z` into `fvar(4)`, once the round is fought.
const READS_DEPTHS: &str = "\
[Statedef -1]
[State -1, depth]
type = VarSet
trigger1 = RoundState = 2
fv = 1
value = Pos Z
[State -1, hit velocity]
type = VarSet
trigger1 = RoundState = 2
fv = 2
value = HitVel Z
[State -1, velocity]
type = VarSet
trigger1 = RoundState = 2
fv = 3
value = Vel Z
[State -1, enemy]
type = VarSet
trigger1 = RoundState = 2
fv = 4
value = enemy, Pos Z
[State -1, read]
type = VarSet
trigger1 = RoundState = 2
v = 0
value = 1
";

/// The depths each player read, as [`READS_DEPTHS`] keeps them: its `Pos Z`, `HitVel Z` and
/// `Vel Z`, and its enemy's `Pos Z`.
fn depths_kept(state: &FightState, slot: usize) -> [f32; 4] {
    let variables = &state.players[slot].float_variables;
    [variables[1], variables[2], variables[3], variables[4]]
}

/// A fight on [`STAGE_WITH_DEPTHS`] where both sides read depths, both of `version`.
fn depths(version: f32) -> FightState {
    let mut fight = Fight::new(READS_DEPTHS, READS_DEPTHS);
    fight.stage = stage_with_depths();
    fight.first.version = version;
    fight.second.version = version;
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "read", |state| {
        (0..2).all(|slot| state.players[slot].cells[cell::FIRST_VARIABLE] == 1)
    });
    state
}

/// `Vel Z` and `HitVel Z` are 0: there is no depth to move along.
#[test]
fn vel_z_and_hit_vel_z_are_0() {
    for version in [OLDER_VERSION, mugen_characters::FIRST_CURRENT_RULES_VERSION] {
        let state = depths(version);
        assert_eq!(
            depths_kept(&state, 0),
            [FIRST_START_Z, 0.0, 0.0, SECOND_START_Z],
            "version {version}"
        );
        assert_eq!(
            depths_kept(&state, 1),
            [SECOND_START_Z, 0.0, 0.0, FIRST_START_Z],
            "version {version}"
        );
    }
}

/// Keeps in `var(1)` whether `P2Dist X` has a fraction, and in `var(2)` whether `P2Dist Y` has.
const READS_DISTANCES: &str = "\
[Statedef -1]
[State -1, across]
type = VarSet
trigger1 = 1
v = 1
value = P2Dist X != Floor(P2Dist X)
[State -1, up and down]
type = VarSet
trigger1 = 1
v = 2
value = P2Dist Y != Floor(P2Dist Y)
";

/// An older character reads a whole number of units across and a fraction up and down, as authors
/// found: <https://w.atwiki.jp/mugencns/pages/171.html>,
/// <https://w.atwiki.jp/mugencns/pages/175.html>.
#[test]
fn an_older_character_reads_whole_distances_across() {
    for (version, across) in [(OLDER_VERSION, 0), (mugen_characters::FIRST_CURRENT_RULES_VERSION, 1)] {
        let fight = fight(READS_DISTANCES, version);
        let mut state = fight.start();
        state.tick(&fight.data(), NOTHING);
        state.players[1].position.x = state.players[0].position.x + 50.5;
        state.players[1].position.y = -10.5;
        state.tick(&fight.data(), NOTHING);
        let read = [1, 2].map(|variable| state.players[0].cells[cell::FIRST_VARIABLE + variable]);
        assert_eq!(read, [across, 1], "version {version}");
    }
}
