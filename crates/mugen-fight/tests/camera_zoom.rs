//! The camera's zoom in a fight: a stage's `zoomout`, the `Zoom` controller, what the triggers
//! that ask about the screen answer with them, the floor `zoffsetlink` moves, and going back
//! while zoomed.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_fight::{AfterImageRecord, FightData, FightState};
use mugen_geometry::Size;
use mugen_random::Random;
use mugen_stages::StageDefinition;
use mugen_text::TextFile;

use synthetic_fight::{character_sized, Fight, ACTIONS, GAME_WIDTH, NOTHING};

const PATIENCE: usize = 600;

/// A stage of the synthetic fight's size whose camera zooms out to half, and goes far.
const ZOOMING_STAGE: &str = "\
[Info]
name = \"Zooming\"
[Camera]
boundleft = -400
boundright = 400
tension = 20
zoomout = .5
[PlayerInfo]
p1startx = -70
p1facing = 1
p2startx = 70
p2facing = -1
leftbound = -1000
rightbound = 1000
[BGdef]
";

/// Walks backwards from the round's start, and writes down what the camera says each tick:
/// `fvar(0)` its zoom, `fvar(1)` how far apart the screen's edges are, `fvar(2)` `GameWidth`.
fn walks_and_asks(step: i32) -> String {
    format!(
        "\
[Statedef -2]
[State -2, Walk]
type = PosAdd
trigger1 = RoundState = 2
x = {step}
[State -2, Zoom]
type = VarSet
trigger1 = 1
fv = 0
value = CameraZoom
[State -2, Edges]
type = VarSet
trigger1 = 1
fv = 1
value = RightEdge - LeftEdge
[State -2, Width]
type = VarSet
trigger1 = 1
fv = 2
value = GameWidth
"
    )
}

fn zooming_fight(first: &str, second: &str) -> Fight {
    let mut fight = Fight::new(first, second);
    fight.stage = StageDefinition::from_text("zooming.def", &TextFile::parse(ZOOMING_STAGE), mugen_text::NO_LANGUAGE);
    fight
}

#[test]
fn a_stage_that_zooms_out_keeps_players_in_view_and_triggers_see_it() {
    let fight = zooming_fight(&walks_and_asks(-2), &walks_and_asks(-2));
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "zoomed out", |state| state.camera.zoom < 0.7);
    // The camera's own numbers, read by state code on the next tick.
    let zoom = state.camera.zoom;
    state.tick(&fight.data(), NOTHING);
    let variables = &state.players[0].float_variables;
    assert_eq!(variables[0], zoom);
    let shown = GAME_WIDTH as f32 / zoom;
    assert!((variables[1] - shown).abs() < 0.01, "{} against {shown}", variables[1]);
    assert!(
        (variables[2] - shown).abs() < 0.01,
        "GameWidth is what the camera shows"
    );
    // Drawn smaller, about the middle of the screen.
    let view = state.camera_view(&fight.data());
    assert_eq!(view.scale, state.camera.zoom);
    fight.until(&mut state, PATIENCE, "as far out as it goes", |state| {
        state.camera.zoom == 0.5
    });
    for _ in 0..30 {
        state.tick(&fight.data(), NOTHING);
        assert_eq!(state.camera.zoom, 0.5, "never further than zoomout");
    }
}

/// Asks for a close-up of twice the size while `fvar(5)` is 0, which a later tick sets.
const ZOOMS_IN: &str = "\
[Statedef -2]
[State -2, Zoom]
type = Zoom
trigger1 = RoundState = 2 && fvar(5) = 0
pos = 0, 0
scale = 2
[State -2, Asks]
type = VarSet
trigger1 = 1
fv = 0
value = CameraZoom
[State -2, Stop]
type = VarSet
trigger1 = RoundState = 2 && Time > 30
fv = 5
value = 1
";

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

#[test]
fn the_zoom_controller_draws_closer_for_the_ticks_it_asks_and_camera_zoom_doesnt_see_it() {
    let fight = Fight::new(ZOOMS_IN, STANDS);
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "zoomed in", |state| {
        state.camera_view(&fight.data()).scale == 2.0
    });
    let zoomed = state.camera_view(&fight.data());
    assert_eq!(zoomed.zoom, 1.0);
    let player = state.players[0].position;
    let space = fight.data().player_space;
    let unzoomed = state.camera.view();
    let drawn = space.to_output(player, &zoomed);
    let plain = space.to_output(
        player,
        &mugen_stages::CameraView {
            scale: 1.0,
            pan: Default::default(),
            ..unzoomed
        },
    );
    assert_eq!(drawn.x - 160.0, (plain.x - 160.0) * 2.0, "twice as far from the middle");
    state.tick(&fight.data(), NOTHING);
    assert_eq!(state.players[0].float_variables[0], 1.0);
    fight.until(&mut state, PATIENCE, "back to the whole screen", |state| {
        state.camera_view(&fight.data()).is_unit()
    });
}

/// Leaves an after-image from the fight's first tick on, for as long as it lasts, every record
/// of which is drawn.
const LEAVES_AN_AFTER_IMAGE: &str = "\
[Statedef -2]
[State -2, Image]
type = AfterImage
trigger1 = RoundState = 2 && fvar(6) = 0
time = -1
length = 4
framegap = 1
[State -2, Started]
type = VarSet
trigger1 = RoundState = 2
fv = 6
value = 1
";

/// Asks for a close-up of twice the size on every tick of the fight.
const HOLDS_A_CLOSE_UP: &str = "\
[Statedef -3]
[State -3, Zoom]
type = Zoom
trigger1 = RoundState = 2
pos = 0, 0
scale = 2
";

/// Ticks the after-image has to record in the close-up before its records are compared.
const RECORDED_TICKS: usize = 5;

/// What the first player's after-image recorded last, if it runs and has recorded.
fn newest_record(state: &FightState) -> Option<AfterImageRecord> {
    let player = &state.players[0];
    let after_image = state.after_images.get(player.after_image)?;
    after_image
        .images(player.sprite_priority)
        .next()
        .map(|image| image.record)
}

/// A `Zoom` close-up only changes how the fight is drawn: an after-image records its player on
/// the stage as it would without one, and the close-up draws its images as it draws the rest.
/// Follows Ikemen-GO.
#[test]
fn an_after_image_recorded_during_a_close_up_is_what_it_is_without_one() {
    let close_up = Fight::new(&format!("{LEAVES_AN_AFTER_IMAGE}{HOLDS_A_CLOSE_UP}"), STANDS);
    let plain = Fight::new(LEAVES_AN_AFTER_IMAGE, STANDS);
    let (mut zoomed, mut unzoomed) = (close_up.start(), plain.start());
    let mut recorded = 0;
    for _ in 0..PATIENCE {
        zoomed.tick(&close_up.data(), NOTHING);
        unzoomed.tick(&plain.data(), NOTHING);
        let in_close_up = zoomed.camera_view(&close_up.data()).scale == 2.0;
        if in_close_up && newest_record(&zoomed).is_some() {
            recorded += 1;
            if recorded == RECORDED_TICKS {
                break;
            }
        }
    }
    assert_eq!(recorded, RECORDED_TICKS, "records taken in the close-up");
    assert!(
        unzoomed.camera_view(&plain.data()).is_unit(),
        "the other fight isn't zoomed"
    );
    let taken_in_close_up = newest_record(&zoomed).unwrap();
    assert_eq!(Some(taken_in_close_up), newest_record(&unzoomed));
    assert_eq!(
        taken_in_close_up.position, zoomed.players[0].position,
        "where it stands"
    );
}

/// A stage whose floor follows an element 10 units down from its place.
const LINKED_FLOOR_STAGE: &str = "\
[Info]
name = \"Linked\"
[Camera]
boundleft = -100
boundright = 100
[StageInfo]
zoffset = 200
zoffsetlink = 7
[PlayerInfo]
p1startx = -70
p1facing = 1
p2startx = 70
p2facing = -1
leftbound = -1000
rightbound = 1000
[BGdef]
[BG Floor]
type = normal
spriteno = 0,0
id = 7
start = 0, 10
delta = 1, 1
";

/// Writes down where it is on the screen, and the screen's top and bottom on the stage.
const ASKS_WHERE: &str = "\
[Statedef -2]
[State -2, Screen]
type = VarSet
trigger1 = 1
fv = 0
value = ScreenPos Y
[State -2, Top]
type = VarSet
trigger1 = 1
fv = 1
value = TopEdge
";

#[test]
fn a_linked_floor_moves_where_players_are_drawn_and_what_screenpos_answers() {
    let mut fight = Fight::new(ASKS_WHERE, STANDS);
    fight.stage = StageDefinition::from_text(
        "linked.def",
        &TextFile::parse(LINKED_FLOOR_STAGE),
        mugen_text::NO_LANGUAGE,
    );
    let data = fight.data();
    let mut state: FightState = fight.start();
    for _ in 0..20 {
        state.tick(&data, NOTHING);
    }
    let view = state.camera_view(&data);
    assert_eq!(view.floor_shift, 10.0, "the element's place, the camera's taken out");
    let drawn = data.player_space.to_output(state.players[0].position, &view);
    let variables = &state.players[0].float_variables;
    assert_eq!(variables[0], drawn.y, "ScreenPos is where it is drawn");
    let floor = data.player_space.floor_on_screen() + 10.0;
    assert_eq!(variables[1] as f64, state.camera.position().y - floor);
}

#[test]
fn going_back_while_zoomed_replays_what_going_straight_on_gave() {
    let fight = zooming_fight(
        &format!(
            "{}\n{}",
            walks_and_asks(-2),
            ZOOMS_IN.replace("Statedef -2", "Statedef -3")
        ),
        &walks_and_asks(-2),
    );
    let data = fight.data();
    let ticks = 200;
    let mut straight = fight.start();
    let mut expected = Vec::with_capacity(ticks);
    for _ in 0..ticks {
        straight.tick(&data, NOTHING);
        expected.push(straight.clone());
    }
    assert!(expected.iter().any(|state| state.camera.zoom < 1.0), "the stage zooms");
    assert!(
        expected
            .iter()
            .any(|state| state.camera_view(&data).scale > state.camera.zoom),
        "the close-up comes closer"
    );
    let mut state = fight.start();
    for (at, expected) in expected.iter().enumerate() {
        if at % 7 == 0 {
            let saved = state.clone();
            for _ in 0..5 {
                state.tick(&data, NOTHING);
            }
            state.clone_from(&saved);
        }
        state.tick(&data, NOTHING);
        assert_eq!(&state, expected, "tick {at}");
        assert_eq!(state.camera_view(&data), expected.camera_view(&data));
    }
}

/// A stage written for 1280x720, whose floor is low enough that nothing of it is cut off.
const STAGE_720: &str = "\
[Info]
name = \"Wide\"
[Camera]
boundleft = -400
boundright = 400
overdrawlow = 0
[PlayerInfo]
p1startx = -280
p1facing = 1
p2startx = 280
p2facing = -1
leftbound = -2000
rightbound = 2000
[StageInfo]
localcoord = 1280, 720
zoffset = 680
[BGdef]
";

/// A 4:3 game 1280 wide: the 16:9 stage is shorter, and shows lower on it by what it lacks.
const TALL_GAME: Size = Size::new(1280, 960);
/// How far the stage's top is below the screen's on [`TALL_GAME`], with no `overdrawlow`: all
/// that the stage lacks of its height, 960 less 720 game units.
const STAGE_TOP_ON_THE_SCREEN: f64 = 240.0;
/// Where the camera is put, above the floor, in game units.
const CAMERA_HEIGHT: f32 = -80.0;
/// Game units per unit of a character written for 320 and of one written for 1280, in a game
/// 1280 wide.
const UNITS_OF_320: f64 = 4.0;
const UNITS_OF_1280: f64 = 1.0;

/// Writes down `CameraPos Y` in `fvar(0)` every tick.
const ASKS_CAMERA_HEIGHT: &str = "\
[Statedef -2]
[State -2, Camera]
type = VarSet
trigger1 = 1
fv = 0
value = CameraPos Y
";

/// Follows Ikemen-GO: `CameraPos Y` is the camera's height less where the stage's top is on the
/// screen, the stage's aspect correction, in the coordinates of the character that asks.
#[test]
fn camera_pos_y_is_read_in_each_characters_own_coordinates() {
    let fight = Fight::new(STANDS, STANDS);
    let stage = StageDefinition::from_text("wide.def", &TextFile::parse(STAGE_720), mugen_text::NO_LANGUAGE);
    let asks = |local_size| character_sized(local_size, TALL_GAME.width, "", ASKS_CAMERA_HEIGHT, ACTIONS);
    let small = asks(Size::new(320, 240));
    let large = asks(Size::new(1280, 720));
    let data = FightData::versus(&stage, &fight.fight_screen, [&small, &large], TALL_GAME);
    assert_eq!(data.player_space.top, STAGE_TOP_ON_THE_SCREEN);
    let mut state = FightState::new(data, Random::new(1), 99);
    for _ in 0..10 {
        state.tick(&data, NOTHING);
    }
    state.camera.height = CAMERA_HEIGHT;
    state.tick(&data, NOTHING);
    let seen = f64::from(CAMERA_HEIGHT) - STAGE_TOP_ON_THE_SCREEN;
    for (slot, units) in [(0, UNITS_OF_320), (1, UNITS_OF_1280)] {
        let read = f64::from(state.players[slot].float_variables[0]);
        let expected = seen / units;
        assert!(
            (read - expected).abs() < 0.001,
            "player {slot}: {read} against {expected}"
        );
    }
}

/// Writes down `ScreenPos X` in `fvar(0)` and `ScreenPos Y` in `fvar(1)` every tick.
const ASKS_SCREEN_POSITION: &str = "\
[Statedef -2]
[State -2, Across]
type = VarSet
trigger1 = 1
fv = 0
value = ScreenPos X
[State -2, Down]
type = VarSet
trigger1 = 1
fv = 1
value = ScreenPos Y
";

/// Ticks a close-up is held for once it is in place, so that nothing of it is still on its way.
const SETTLING_TICKS: usize = 5;
/// Game units per unit of a character written for 320 and of one written for 640, in a game 320
/// wide.
const UNITS_OF_SMALL: f64 = 1.0;
const UNITS_OF_LARGE: f64 = 0.5;

/// Follows Ikemen-GO: `ScreenPos` is how far a player is from the left and top of what the camera
/// shows, measured as on the stage, so a close-up that draws everything twice as large doesn't
/// change it; and it is in the coordinates of the character that asks.
#[test]
fn screen_pos_is_measured_as_on_the_stage_in_each_characters_own_coordinates() {
    let small = character_sized(
        Size::new(320, 240),
        GAME_WIDTH,
        "",
        &format!("{ASKS_SCREEN_POSITION}{HOLDS_A_CLOSE_UP}"),
        ACTIONS,
    );
    let large = character_sized(Size::new(640, 480), GAME_WIDTH, "", ASKS_SCREEN_POSITION, ACTIONS);
    let fight = Fight {
        first: small,
        second: large,
        ..Fight::new(STANDS, STANDS)
    };
    let data = fight.data();
    let mut state = fight.start();
    fight.until(&mut state, PATIENCE, "in a close-up", |state| {
        state.camera_view(&fight.data()).scale == 2.0
    });
    for _ in 0..SETTLING_TICKS {
        state.tick(&data, NOTHING);
    }
    let view = state.camera_view(&data);
    assert_eq!(view.scale, 2.0, "still in the close-up");
    for (slot, units) in [(0, UNITS_OF_SMALL), (1, UNITS_OF_LARGE)] {
        let player = &state.players[slot];
        let drawn = data.player_space.to_output(player.position, &view);
        let expected = [drawn.x, drawn.y].map(|drawn| f64::from(drawn) / f64::from(view.scale) / units);
        let read = [0, 1].map(|index| f64::from(player.float_variables[index]));
        for (read, expected) in read.into_iter().zip(expected) {
            assert!(
                (read - expected).abs() < 0.001,
                "player {slot}: {read} against {expected}"
            );
        }
    }
}

/// Runs a little back and then far ahead, jumping as it goes: `var(1)` is where it is in that.
const RUNS_AND_JUMPS: &str = "\
[Statedef -1]
[State -1, count]
type = VarAdd
trigger1 = RoundState = 2
v = 1
value = 1
[State -1, back]
type = PosAdd
trigger1 = RoundState = 2 && Var(1) < 60
x = -3
[State -1, ahead]
type = PosAdd
trigger1 = RoundState = 2 && Var(1) = [60, 200]
x = 4
[State -1, up]
type = PosAdd
trigger1 = RoundState = 2 && Var(1) % 80 < 30
y = -5
[State -1, down]
type = PosAdd
trigger1 = RoundState = 2 && Var(1) % 80 = [30, 59]
y = 5
[State -1, nobody]
type = ScreenBound
trigger1 = RoundState < 2
value = 1
movecamera = 0, 0
";

/// Where the camera is on every tick of a fight whose stage has `camera` in its `[Camera]`, folded
/// into a checksum of its edges, its height and its zoom, bit by bit. Nobody moves the camera
/// until the fight starts, so the round's first tick follows no one.
fn path_of_the_camera(camera: &str) -> u64 {
    let mut fight = Fight::new(RUNS_AND_JUMPS, &RUNS_AND_JUMPS.replace("x = 4", "x = 2"));
    let stage = ZOOMING_STAGE.replace("[PlayerInfo]", &format!("{camera}\n[PlayerInfo]"));
    fight.stage = StageDefinition::from_text("path.def", &TextFile::parse(&stage), mugen_text::NO_LANGUAGE);
    let mut state = fight.start();
    let mut checksum = 0u64;
    let (mut furthest, mut highest, mut widest) = (0.0_f32, 0.0_f32, 1.0_f32);
    for _ in 0..500 {
        state.tick(&fight.data(), NOTHING);
        let camera = &state.camera;
        for value in [camera.left, camera.right, camera.height, camera.zoom] {
            checksum = checksum.rotate_left(7) ^ u64::from(value.to_bits());
        }
        furthest = furthest.max(camera.left.abs());
        highest = highest.min(camera.height);
        widest = widest.min(camera.zoom);
    }
    assert!(furthest > 150.0, "it goes along: {furthest}");
    assert!(highest < -5.0, "and up: {highest}");
    assert!(widest < 1.0, "and zooms: {widest}");
    checksum
}

/// The camera goes the same way to the bit on every machine, zooming, following height by
/// `verticalfollow` and by tensions.
#[test]
fn the_camera_keeps_to_its_path() {
    let paths = [
        path_of_the_camera("boundhigh = -200\nverticalfollow = .5\nfloortension = 20"),
        path_of_the_camera("boundhigh = -200\ntensionhigh = 40\ntensionlow = 20"),
    ];
    assert_eq!(paths, [0x4443_c17b_6725_d05e, 0x2eeb_83c6_c6b5_f676], "{paths:#x?}");
}
