//! Stock KFM with scripted buttons: its state, animation, position and velocity on each tick,
//! against what the numbers in its files and the rules of a tick come to. Nothing here comes from
//! running the engine and writing down what it did.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content. KFM's files in numbers, at the
//! `GameWidth` of 640 used here, where each of its units is worth two game units:
//!
//! - walking 2.4 forward and 2.2 back, jumping 8.4 up and 2.5 or 2.55 sideways;
//! - `yaccel` .44, `stand.friction` .85, standing still under `stand.friction.threshold` 2;
//! - the stage's starts at ±70, `tension` 60, `boundleft` and `boundright` ±150, its screen's
//!   margins 15.

use std::path::PathBuf;

use mugen_expressions::StateType;
use mugen_fight::{Facing, FightScreenDefinition, FightState, Player, RoundPhase};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_text::TextFile;

#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;

use fight_files::{read_character, read_stage, stock_definition, FightFiles};

/// Game units per KFM unit, with a `GameWidth` of 640.
const SCALE: f64 = 2.0;
const START: f64 = -140.0;
/// KFM's values in game units.
const WALK_FORWARD: f64 = 2.4_f32 as f64 * SCALE;
const WALK_BACK: f64 = -2.2_f32 as f64 * SCALE;
const JUMP_UP: f64 = -8.4_f32 as f64 * SCALE;
const JUMP_FORWARD: f64 = 2.5_f32 as f64 * SCALE;
/// KFM's `airjump.height`, in its own units.
const AIR_JUMP_HEIGHT: f64 = 35.0;
const GRAVITY: f64 = 0.44_f32 as f64 * SCALE;
const FRICTION: f64 = 0.85_f32 as f64;
/// How close two numbers must be.
const TOLERANCE: f64 = 0.000_1;
/// How close a camera's position must be to what is expected.
const CAMERA_TOLERANCE: f64 = 0.002;

const HELD_NOTHING: ButtonSet = ButtonSet::EMPTY;
const RIGHT: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Right);
const LEFT: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Left);
const UP: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Up);
const DOWN: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Down);

struct Scene {
    files: FightFiles,
    state: FightState,
}

/// A `[Round]` that gives control on the fight's first tick.
const CONTROL_AT_ONCE: &str = "[Round]\nctrl.time = 0\n";
/// More ticks than a round takes to give control, whatever its other keys.
const TICKS_TO_CONTROL: usize = 600;
const STANDING: i32 = 0;

fn scene() -> Option<Scene> {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    let kfm = || read_character(&content, &stock_definition(&content, "kfm"), 640).unwrap();
    let files = FightFiles {
        stage: read_stage(&content, "kfm.def").unwrap(),
        // Control comes as the fight starts: written, so the scene doesn't hang on the default.
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::parse(CONTROL_AT_ONCE)),
        first: kfm(),
        second: kfm(),
        game_size: Size::new(640, 480),
    };
    let mut state = FightState::new(files.data(), Random::new(1), 99);
    state.skip_intro();
    tick_to_control(&files, &mut state);
    Some(Scene { files, state })
}

/// Ticks `state` on to the first tick the first player stands in state 0 with control in the
/// fight: the round's flow says when, from its `[Round]` keys and the skipped intro.
fn tick_to_control(files: &FightFiles, state: &mut FightState) {
    let data = files.data();
    for _ in 0..TICKS_TO_CONTROL {
        let player = &state.players[0];
        if state.round.phase() == RoundPhase::Fight && player.state_number() == STANDING && player.has_control() {
            return;
        }
        state.tick(&data, [HELD_NOTHING; 2]);
    }
    panic!("never standing in control: {:?}", state.round);
}

impl Scene {
    fn tick(&mut self, first: ButtonSet, second: ButtonSet) -> &Player {
        self.state.tick(&self.files.data(), [first, second]);
        &self.state.players[0]
    }

    fn first(&self) -> &Player {
        &self.state.players[0]
    }

    fn second(&self) -> &Player {
        &self.state.players[1]
    }
}

fn close(value: f64, expected: f64, what: &str) {
    assert!((value - expected).abs() < TOLERANCE, "{what}: {value}, not {expected}");
}

#[test]
fn it_starts_standing_with_control() {
    let Some(scene) = scene() else { return };
    let player = scene.first();
    assert_eq!(player.state_number(), 0);
    assert_eq!(player.animation_number(), 0);
    assert!(player.has_control());
    assert_eq!(player.state_type(), StateType::Standing);
    assert_eq!(player.position.x, START);
    assert_eq!(player.facing, Facing::Right);
    assert_eq!(scene.second().facing, Facing::Left);
    assert_eq!(scene.second().position.x, -START);
}

#[test]
fn walking_forward_and_stopping() {
    let Some(mut scene) = scene() else { return };
    for tick in 1..=20 {
        let player = scene.tick(RIGHT, HELD_NOTHING);
        let what = format!("tick {tick}");
        assert_eq!(player.state_number(), 20, "{what}");
        assert_eq!(player.animation_number(), 20, "{what}");
        assert_eq!(player.time(), tick, "{what}");
        // It moves by what state 20 set, then friction takes its share before the next VelSet.
        close(player.position.x, START + tick as f64 * WALK_FORWARD, &what);
        close(player.velocity.x, WALK_FORWARD * FRICTION, &what);
    }
    let walked = START + 20.0 * WALK_FORWARD;
    // Letting go: state 0 reads 2.04 in KFM's units, not under 2, so it moves on what is left.
    let player = scene.tick(HELD_NOTHING, HELD_NOTHING);
    assert_eq!(player.state_number(), 0);
    assert_eq!(player.animation_number(), 0);
    let slid = walked + WALK_FORWARD * FRICTION;
    close(player.position.x, slid, "sliding");
    close(player.velocity.x, WALK_FORWARD * FRICTION * FRICTION, "slowing");
    // 1.734 is under it: state 0 stops it.
    let player = scene.tick(HELD_NOTHING, HELD_NOTHING);
    assert_eq!(player.velocity.x, 0.0);
    close(player.position.x, slid, "stopped");
}

#[test]
fn walking_back_shows_its_own_action() {
    let Some(mut scene) = scene() else { return };
    for tick in 1..=10 {
        let player = scene.tick(LEFT, HELD_NOTHING);
        assert_eq!(player.state_number(), 20);
        assert_eq!(player.animation_number(), 21);
        close(player.position.x, START + tick as f64 * WALK_BACK, "walking back");
        close(player.velocity.x, WALK_BACK * FRICTION, "walking back");
    }
    assert_eq!(scene.first().facing, Facing::Right, "it doesn't turn its back");
}

#[test]
fn facing_left_forward_and_back_swap() {
    let Some(mut scene) = scene() else { return };
    scene.tick(HELD_NOTHING, LEFT);
    let second = scene.second();
    assert_eq!(second.state_number(), 20);
    assert_eq!(second.animation_number(), 20, "forward, for one facing left");
    close(second.position.x, -START - WALK_FORWARD, "walking forward to the left");
    assert!(second.velocity.x < 0.0, "velocity says which way on the screen");
}

#[test]
fn crouching_and_standing_up() {
    let Some(mut scene) = scene() else { return };
    // Action 10 lasts 4 ticks, then state 11 holds action 11 as long as it is held.
    let expected_down = [(10, 10), (10, 10), (10, 10), (10, 10), (11, 11), (11, 11), (11, 11)];
    for (tick, (state, action)) in expected_down.into_iter().enumerate() {
        let player = scene.tick(DOWN, HELD_NOTHING);
        assert_eq!(player.state_number(), state, "tick {tick}");
        assert_eq!(player.animation_number(), action, "tick {tick}");
        assert_eq!(player.state_type(), StateType::Crouching, "tick {tick}");
        assert_eq!(player.velocity.x, 0.0);
    }
    // Action 12 lasts 4 ticks too, standing all the while, then it is back in state 0.
    for tick in 0..4 {
        let player = scene.tick(HELD_NOTHING, HELD_NOTHING);
        assert_eq!(player.state_number(), 12, "tick {tick}");
        assert_eq!(player.animation_number(), 12, "tick {tick}");
        assert_eq!(player.state_type(), StateType::Standing, "tick {tick}");
    }
    assert_eq!(scene.tick(HELD_NOTHING, HELD_NOTHING).state_number(), 0);
}

/// Three ticks of action 40 on the ground, then state 50 with what state 40 set.
fn jump_start(scene: &mut Scene, held: ButtonSet) {
    for tick in 0..3 {
        let player = scene.tick(held, HELD_NOTHING);
        assert_eq!(player.state_number(), 40, "tick {tick}");
        assert_eq!(player.animation_number(), 40, "tick {tick}");
        assert_eq!(player.state_type(), StateType::Standing, "tick {tick}");
        assert!(!player.has_control(), "tick {tick}");
        assert_eq!(player.position.y, 0.0, "tick {tick}");
        assert_eq!(player.velocity.y, 0.0, "tick {tick}");
    }
}

#[test]
fn jumping_straight_up_and_landing() {
    let Some(mut scene) = scene() else { return };
    jump_start(&mut scene, UP);
    let mut height = 0.0;
    let mut velocity = JUMP_UP;
    let mut tick = 0;
    loop {
        // It moves by what it had, then gravity adds to it.
        height += velocity;
        velocity += GRAVITY;
        if velocity > 0.0 && height >= 0.0 {
            break;
        }
        let player = scene.tick(HELD_NOTHING, HELD_NOTHING);
        tick += 1;
        let what = format!("air tick {tick}");
        assert_eq!(player.state_number(), 50, "{what}");
        assert_eq!(player.state_type(), StateType::Air, "{what}");
        assert!(player.has_control(), "{what}");
        assert_eq!(player.animation_number(), 41, "{what}: going up shows 41 till it ends");
        close(player.position.y, height, &what);
        close(player.velocity.y, velocity, &what);
    }
    assert_eq!(tick, 39, "it stays in the air this long");
    // State 52 on the tick it passes the floor: on it, with no speed, and no control yet.
    let player = scene.tick(HELD_NOTHING, HELD_NOTHING);
    assert_eq!(player.state_number(), 52);
    assert_eq!(player.animation_number(), 47);
    assert_eq!(player.state_type(), StateType::Standing);
    assert_eq!(player.position.y, 0.0);
    assert_eq!(player.velocity.y, 0.0);
    assert!(!player.has_control());
    // Action 47 lasts 3 ticks. State 0 follows, with control.
    scene.tick(HELD_NOTHING, HELD_NOTHING);
    scene.tick(HELD_NOTHING, HELD_NOTHING);
    let player = scene.tick(HELD_NOTHING, HELD_NOTHING);
    assert_eq!(player.state_number(), 0);
    assert!(player.has_control());
}

#[test]
fn jumping_forward_goes_on_and_lands_sliding() {
    let Some(mut scene) = scene() else { return };
    jump_start(&mut scene, UP.with(PlayerButton::Right));
    let mut x = START;
    for tick in 1..=30 {
        x += JUMP_FORWARD;
        let player = scene.tick(HELD_NOTHING, HELD_NOTHING);
        assert_eq!(player.state_number(), 50, "tick {tick}");
        assert_eq!(player.animation_number(), 42, "going forward shows 42");
        close(player.position.x, x, "in the air");
        close(player.velocity.x, JUMP_FORWARD, "nothing slows it");
    }
}

#[test]
fn it_jumps_again_in_the_air_only_on_a_new_press_and_high_enough() {
    let Some(mut scene) = scene() else { return };
    jump_start(&mut scene, UP);
    // Held from the ground, nothing happens however high it gets.
    for _ in 0..10 {
        assert_eq!(scene.tick(UP, HELD_NOTHING).state_number(), 50);
    }
    scene.tick(HELD_NOTHING, HELD_NOTHING);
    // A new press, past `airjump.height`, which is measured in KFM's own units. Follows
    // Ikemen-GO.
    let height = -scene.first().position.y / SCALE;
    assert!(height >= AIR_JUMP_HEIGHT, "{height} up");
    assert_eq!(scene.tick(UP, HELD_NOTHING).state_number(), 45);
    assert_eq!(scene.first().air_jumps, 0);
    // State 45 waits two ticks, then goes back to state 50 at `airjump.neu`.
    scene.tick(HELD_NOTHING, HELD_NOTHING);
    let player = scene.tick(HELD_NOTHING, HELD_NOTHING);
    assert_eq!(player.state_number(), 50);
    for _ in 0..5 {
        scene.tick(HELD_NOTHING, HELD_NOTHING);
    }
    scene.tick(UP, HELD_NOTHING);
    assert_eq!(scene.first().state_number(), 50, "none left");
}

#[test]
fn it_turns_when_it_passes_its_opponent_and_shows_turning() {
    let Some(mut scene) = scene() else { return };
    scene.state.players[0].position.x = 200.0;
    let player = scene.tick(HELD_NOTHING, HELD_NOTHING);
    assert_eq!(player.facing, Facing::Left);
    assert_eq!(player.state_number(), 0);
    assert_eq!(player.animation_number(), 5);
    assert_eq!(scene.second().facing, Facing::Right, "so does the other");
    // Action 5 lasts 8 ticks, then state 0 changes back.
    for tick in 1..8 {
        assert_eq!(
            scene.tick(HELD_NOTHING, HELD_NOTHING).animation_number(),
            5,
            "tick {tick}"
        );
    }
    assert_eq!(scene.tick(HELD_NOTHING, HELD_NOTHING).animation_number(), 0);
}

#[test]
fn walking_into_each_other_stops_where_their_bodies_meet() {
    let Some(mut scene) = scene() else { return };
    for _ in 0..40 {
        scene.tick(RIGHT, LEFT);
    }
    // Each one's `ground.front` of 16 is 32 game units.
    close(scene.first().position.x, -32.0, "the first");
    close(scene.second().position.x, 32.0, "the second");
    assert_eq!(scene.state.camera.position().x, 0.0);
}

#[test]
fn a_player_stops_where_the_other_keeps_the_camera() {
    let Some(mut scene) = scene() else { return };
    // The second walks back, to the right, with the first standing at -140. The camera can't
    // leave the first behind: its screen ends 30 from it, so the second ends 580 from the first.
    for _ in 0..120 {
        scene.tick(HELD_NOTHING, RIGHT);
    }
    close(scene.second().position.x, 440.0, "the second");
    close(scene.first().position.x, -140.0, "the first");
    assert!((scene.state.camera.position().x - 150.0).abs() < CAMERA_TOLERANCE);
}

#[test]
fn walking_to_the_end_of_the_stage_stops_at_its_limit() {
    let Some(mut scene) = scene() else { return };
    // The camera stops at `boundright` 150 in stage units, plus half the screen, and the
    // screen's margin of 15 stage units keeps the player that far in: 300 + 320 - 30.
    for _ in 0..200 {
        scene.tick(RIGHT, RIGHT);
    }
    close(scene.second().position.x, 590.0, "the second");
    assert!((scene.state.camera.position().x - 300.0).abs() < CAMERA_TOLERANCE);
    // It goes on holding the button, with its velocity saying so.
    assert!(scene.second().velocity.x > 0.0);
    assert_eq!(scene.second().state_number(), 20);
}

/// Where the first is on a tick as it walks back toward the screen's edge, and where the camera
/// is: still while the player is inside the tension, then following it.
#[test]
fn the_camera_follows_a_player_past_the_tension() {
    let Some(mut scene) = scene() else { return };
    let expected = [
        (1, -144.4),
        (10, -184.0),
        (13, -197.2),
        (14, -201.6),
        (15, -206.0),
        (20, -228.0),
    ];
    // The screen's left edge is half the 640 wide screen left of the camera, and the player
    // stays the tension, 60 stage units, in from it.
    let inside_from = |camera_x: f64| camera_x - 320.0 + TENSION;
    let mut tick = 0;
    let mut last_camera_x = scene.state.camera.position().x;
    let mut first_moved = None;
    for (at, x) in expected {
        while tick < at {
            scene.tick(LEFT, HELD_NOTHING);
            tick += 1;
            let (player_x, camera_x) = (scene.first().position.x, scene.state.camera.position().x);
            if player_x >= inside_from(last_camera_x) {
                assert_eq!(camera_x, last_camera_x, "inside the tension on tick {tick}");
            } else {
                // Past it, the camera moves toward where it keeps the player the tension in,
                // at least as fast as the player walks, never past it.
                let target = player_x + 320.0 - TENSION;
                if first_moved.is_none() {
                    first_moved = Some((tick, (camera_x - target).abs() < CAMERA_TOLERANCE));
                }
                assert!(camera_x >= target - CAMERA_TOLERANCE, "not past it on tick {tick}");
                let moved = camera_x - last_camera_x;
                let walked = scene.first().velocity.x;
                assert!(
                    moved <= walked + CAMERA_TOLERANCE || (camera_x - target).abs() < CAMERA_TOLERANCE,
                    "keeps pace on tick {tick}: {moved}"
                );
            }
            last_camera_x = camera_x;
        }
        close(scene.first().position.x, x, &format!("x on tick {at}"));
    }
    assert_eq!(
        first_moved,
        Some((14, true)),
        "still up to tick 13; then 1.6 past, it lands at once"
    );
}

/// The stage's `tension` in game units.
const TENSION: f64 = 60.0 * SCALE;

/// Half the 640 wide screen, in game units.
const HALF_SCREEN: f64 = 320.0;
/// Where the first player is put: 50 past where the tension starts, still inside the screen's
/// margin.
const PUSHED_TO: f64 = -250.0;
/// More ticks than the camera takes to catch up with it.
const TICKS_TO_CATCH_UP: usize = 60;
/// How the camera's edges close on where they are going. Follows Ikemen-GO: three steps a tick,
/// each a twentieth of the way, then a tenth of a unit of a 320 wide screen more, 0.2 of this
/// game's, landing there when that near.
const CAMERA_STEPS_A_TICK: usize = 3;
const CAMERA_EASING: f32 = 0.05;
const CAMERA_STEP: f32 = 0.2;

/// An edge of the screen at `at`, one step on toward `target`.
fn camera_step(at: f32, target: f32) -> f32 {
    let eased = at + (target - at) * CAMERA_EASING;
    let left_to_go = target - eased;
    if left_to_go.abs() <= CAMERA_STEP {
        target
    } else {
        eased + CAMERA_STEP * left_to_go.signum()
    }
}

/// A player put past the tension has no velocity of its own to pace the camera, which eases
/// toward where it keeps the player the tension in from the screen's edge, behind it at first,
/// and lands there.
#[test]
fn the_camera_lags_behind_a_player_with_no_velocity_of_its_own() {
    let Some(mut scene) = scene() else { return };
    let start = scene.state.camera.position().x;
    scene.state.players[0].position.x = PUSHED_TO;
    // Both edges move the same way, to keep the player the tension in from the left one.
    let shift = (PUSHED_TO - TENSION - (start - HALF_SCREEN)) as f32;
    let mut left = (start - HALF_SCREEN) as f32;
    let mut right = (start + HALF_SCREEN) as f32;
    let (left_target, right_target) = (left + shift, right + shift);
    let target = PUSHED_TO + HALF_SCREEN - TENSION;
    for tick in 1..=TICKS_TO_CATCH_UP {
        for _ in 0..CAMERA_STEPS_A_TICK {
            left = camera_step(left, left_target);
            right = camera_step(right, right_target);
        }
        let expected = (f64::from(left) + f64::from(right)) / 2.0;
        scene.tick(HELD_NOTHING, HELD_NOTHING);
        close(scene.first().position.x, PUSHED_TO, "the player stays where it was put");
        let camera_x = scene.state.camera.position().x;
        assert!(
            (camera_x - expected).abs() < CAMERA_TOLERANCE,
            "tick {tick}: {camera_x}, not {expected}"
        );
        if tick == 1 {
            assert!(camera_x > target + CAMERA_TOLERANCE, "it lags behind at first");
        }
        if left == left_target && right == right_target {
            assert!((camera_x - target).abs() < CAMERA_TOLERANCE, "caught up on tick {tick}");
            return;
        }
    }
    panic!("the camera never caught up");
}

#[test]
fn the_camera_follows_a_jump_a_part_of_the_way() {
    let Some(mut scene) = scene() else { return };
    jump_start(&mut scene, UP);
    let expected = [(1, -16.8), (5, -75.2), (10, -128.4), (20, -168.8), (30, -121.2)];
    // The stage's `verticalfollow` .2 and `floortension` 0: the camera wants to be up a fifth of
    // the player's height. Each tick it moves toward that, lagging behind, never past it, and
    // lands on it when near; it never moves sideways.
    let mut tick = 0;
    let mut last_height = scene.state.camera.position().y;
    for (at, y) in expected {
        while tick < at {
            scene.tick(HELD_NOTHING, HELD_NOTHING);
            tick += 1;
            let camera = scene.state.camera.position();
            let wanted = VERTICAL_FOLLOW * scene.first().position.y;
            let (low, high) = if last_height <= wanted {
                (last_height, wanted)
            } else {
                (wanted, last_height)
            };
            assert!(
                camera.y >= low - CAMERA_TOLERANCE && camera.y <= high + CAMERA_TOLERANCE,
                "between {last_height} and {wanted} on tick {tick}: {}",
                camera.y
            );
            assert_eq!(camera.x, 0.0);
            last_height = camera.y;
        }
        close(scene.first().position.y, y, &format!("height on tick {at}"));
        if at == TOP_TICK {
            let wanted = VERTICAL_FOLLOW * scene.first().position.y;
            assert!((last_height - wanted).abs() < CAMERA_TOLERANCE, "caught up at the top");
        }
    }
    // At the top of the jump it has caught up; on the way down it lags above.
    let camera = scene.state.camera.position();
    assert!(camera.y < VERTICAL_FOLLOW * scene.first().position.y, "{camera:?}");
}

/// The stage's `verticalfollow`.
const VERTICAL_FOLLOW: f64 = 0.2;
/// The tick a jump straight up is highest on, its velocity turning.
const TOP_TICK: i32 = 20;
