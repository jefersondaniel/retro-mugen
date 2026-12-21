//! Whose speed the camera keeps pace with as a player presses its edge: the player's own while it
//! moves by itself, that of whoever carries it, or none.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_expressions::cell;
use mugen_fight::{Facing, FightState, HeldFacing, Hold, HoldTime, RoundPhase, Target};
use mugen_stages::{CameraSubject, StageDefinition};
use mugen_text::TextFile;

use synthetic_fight::{Fight, NOTHING};

const PATIENCE: usize = 600;
/// The player at the screen's right edge, and the one behind it that can hold it.
const AHEAD: usize = 0;
const BEHIND: usize = 1;
/// How fast each moves to the right, both faster than the camera goes by itself.
const OWN: f64 = 45.0;
const HOLDERS: f64 = 70.0;
/// How far from the right edge each starts.
const AHEAD_FROM_EDGE: f64 = 5.0;
const BEHIND_FROM_EDGE: f64 = 20.0;
/// The variables the tests write: 1 makes a `Pause`, and 1 makes a `PosFreeze`.
const PAUSES: usize = 3;
const FREEZES: usize = 4;

/// A camera that keeps players far from its edges, with room to go.
const STAGE: &str = "\
[Camera]
boundleft = -1000
boundright = 1000
tension = 100
[PlayerInfo]
p1startx = -70
p1facing = 1
p2startx = 70
p2facing = -1
leftbound = -2000
rightbound = 2000
[BGdef]
";

/// A player that has a speed of `speed`, forward, on every tick it runs, and pushes no one.
fn moves(speed: f64, more: &str) -> String {
    format!(
        "\
[Statedef -2]
[State -2, speed]
type = VelSet
trigger1 = 1
x = {speed}
ignorehitpause = 1
[State -2, no push]
type = PlayerPush
trigger1 = 1
value = 0
ignorehitpause = 1
[State -2, freeze]
type = PosFreeze
trigger1 = Var({FREEZES}) = 1
[State -2, pause]
type = Pause
trigger1 = Var({PAUSES}) = 1
time = 10
[State -2, once]
type = VarSet
trigger1 = 1
v = {PAUSES}
value = 0
{more}
[State -2, its state]
type = ChangeState
trigger1 = StateNo = 0 && RoundState = 2
value = 900
[Statedef 900]
type = S
physics = N
ctrl = 0
[State 900, 1]
type = Null
trigger1 = 0
"
    )
}

struct Scene {
    fight: Fight,
    start: FightState,
}

impl Scene {
    /// The two at the right edge, the one behind going nowhere though it has a speed.
    fn new() -> Self {
        let stays = "[State -2, stays]\ntype = PosFreeze\ntrigger1 = 1\nignorehitpause = 1";
        let mut fight = Fight::new(&moves(OWN, ""), &moves(-HOLDERS, stays));
        fight.stage = StageDefinition::from_text("wide.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE);
        let mut start = fight.start();
        fight.until(&mut start, PATIENCE, "fighting", |state| {
            state.round.phase() == RoundPhase::Fight
                && [AHEAD, BEHIND]
                    .iter()
                    .all(|slot| state.players[*slot].state_number() == 900)
        });
        assert_eq!(start.players[AHEAD].facing, Facing::Right);
        assert_eq!(start.players[BEHIND].facing, Facing::Left);
        Self { fight, start }
    }

    /// Whose speed, of `OWN`, `HOLDERS` and none, the camera goes by on the tick after `change`:
    /// the one with which a camera that follows the players where that tick leaves them goes as
    /// far. The tick runs again from a save taken just before it.
    fn speed_taken(&self, change: impl Fn(&mut FightState)) -> f64 {
        let place = |state: &mut FightState| {
            let edge = f64::from(state.camera.right);
            state.players[AHEAD].position.x = edge - AHEAD_FROM_EDGE;
            state.players[BEHIND].position.x = edge - BEHIND_FROM_EDGE;
        };
        let mut state = self.start.clone();
        place(&mut state);
        change(&mut state);
        place(&mut state);
        let before = state.clone();
        state.tick(&self.fight.data(), NOTHING);
        for mut replayed in [before.clone(), self.start.clone()] {
            replayed.clone_from(&before);
            replayed.tick(&self.fight.data(), NOTHING);
            assert_eq!(replayed, state);
            assert_eq!(replayed.digest(), state.digest());
        }
        let goes_to = |speed: f64| {
            let mut camera = before.camera;
            let subjects = [AHEAD, BEHIND].map(|slot| CameraSubject {
                position: state.players[slot].position,
                velocity_x: if slot == AHEAD { speed } else { 0.0 },
                edge_left: 0.0,
                edge_right: 0.0,
                moves_camera_x: true,
                moves_camera_y: true,
            });
            camera.follow(&before.camera_rules, &subjects);
            camera.right
        };
        let speeds = [0.0, OWN, HOLDERS];
        let [at_rest, own, holders] = speeds.map(goes_to);
        assert!(
            at_rest < own && own < holders,
            "told apart: {at_rest}, {own}, {holders}"
        );
        let found = speeds.into_iter().find(|speed| goes_to(*speed) == state.camera.right);
        found.unwrap_or_else(|| panic!("{} is none of {at_rest}, {own}, {holders}", state.camera.right))
    }
}

/// The one behind holds the one ahead where it is, on the axes `across` and `up` say, for `time`.
fn held(state: &mut FightState, across: bool, up: bool, time: HoldTime) {
    let id = |slot: usize| state.players[slot].cells[cell::ID];
    let (holder_id, held_id) = (id(BEHIND), id(AHEAD));
    state.players[BEHIND].attack.targets.push(Target {
        id: held_id,
        juggle_points: 0,
    });
    state.players[AHEAD].hold = Some(Hold {
        holder_id,
        // The one behind faces the other way.
        offset_x: across.then_some(AHEAD_FROM_EDGE - BEHIND_FROM_EDGE),
        offset_y: up.then_some(0.0),
        facing: HeldFacing::Own,
        time,
    });
}

fn in_hit_pause(state: &mut FightState, ticks: i32) {
    state.players[AHEAD].cells[cell::HIT_PAUSE_TIME] = ticks;
}

/// A `Pause` in force from the next tick on, through which the one ahead moves for `move_time`.
fn paused(scene: &Scene, state: &mut FightState, move_time: i32) {
    state.players[BEHIND].cells[cell::FIRST_VARIABLE + PAUSES] = 1;
    state.tick(&scene.fight.data(), NOTHING);
    state.players[AHEAD].move_times.in_pause = move_time;
}

/// The camera keeps pace with a player that moves by itself, on the last tick of its time to move
/// in a pause too, and with none that stands still: in its hit pause, its last tick included, in a
/// pause of the fight, or with `PosFreeze`. Follows Ikemen-GO.
#[test]
fn the_camera_keeps_pace_with_a_player_that_moves_by_itself() {
    let scene = Scene::new();
    assert_eq!(scene.speed_taken(|_| {}), OWN, "free");
    assert_eq!(
        scene.speed_taken(|state| in_hit_pause(state, 3)),
        0.0,
        "in its hit pause"
    );
    assert_eq!(
        scene.speed_taken(|state| in_hit_pause(state, 1)),
        0.0,
        "on its last tick"
    );
    let frozen = |state: &mut FightState| state.players[AHEAD].cells[cell::FIRST_VARIABLE + FREEZES] = 1;
    assert_eq!(scene.speed_taken(frozen), 0.0, "PosFreeze");
    assert_eq!(scene.speed_taken(|state| paused(&scene, state, 0)), 0.0, "in a pause");
    assert_eq!(scene.speed_taken(|state| paused(&scene, state, 2)), OWN, "moving in it");
    assert_eq!(
        scene.speed_taken(|state| paused(&scene, state, 1)),
        OWN,
        "on the last tick of that"
    );
}

/// The camera keeps pace with whoever carries a player: what holds it across, on the last tick of
/// that too, and, while it stands still, the one that holds it as a target, on any axis. Follows
/// Ikemen-GO.
#[test]
fn the_camera_keeps_pace_with_whoever_carries_a_player() {
    let scene = Scene::new();
    for (time, which) in [
        (HoldTime::WithoutEnd, "without end"),
        (HoldTime::Ticks(2), "with a tick more"),
        (HoldTime::Ticks(1), "for the last time"),
    ] {
        let across = scene.speed_taken(|state| held(state, true, true, time));
        assert_eq!(across, HOLDERS, "held across, {which}");
        let stands = scene.speed_taken(|state| {
            held(state, true, true, time);
            in_hit_pause(state, 3);
        });
        assert_eq!(stands, HOLDERS, "held across in its hit pause, {which}");
        let no_target = scene.speed_taken(|state| {
            held(state, true, true, time);
            state.players[BEHIND].attack.targets.clear();
        });
        assert_eq!(no_target, HOLDERS, "held across by one it isn't a target of, {which}");
        let up = scene.speed_taken(|state| held(state, false, true, time));
        assert_eq!(up, OWN, "held only up and down, {which}");
        let stands = scene.speed_taken(|state| {
            held(state, false, true, time);
            in_hit_pause(state, 3);
        });
        assert_eq!(stands, HOLDERS, "held only up and down in its hit pause, {which}");
    }
}

/// A hold whose time is over holds nothing, and goes on the next tick its holder runs. While a
/// pause stops the holder, the one it held moves by itself if it can, and else the camera goes by
/// the holder. Follows Ikemen-GO.
#[test]
fn the_camera_keeps_pace_with_one_let_go() {
    let scene = Scene::new();
    let over = |state: &mut FightState| held(state, true, true, HoldTime::RanOut);
    assert_eq!(scene.speed_taken(over), OWN, "let go of on this tick");
    let holder_stopped = |move_time: i32| {
        scene.speed_taken(|state| {
            paused(&scene, state, move_time);
            over(state);
        })
    };
    assert_eq!(holder_stopped(3), OWN, "the one let go moves in the pause");
    assert_eq!(holder_stopped(0), HOLDERS, "it is stopped too");
}
