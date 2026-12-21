//! Saving a fight on a stage whose controllers move it, and whose characters colour it, move the
//! camera and turn, scale and blend themselves, then going on and coming back, gives the same
//! states as never having gone back.

#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_input::{ButtonSet, PlayerButton};
use mugen_stages::StageDefinition;
use mugen_text::TextFile;

use synthetic_fight::{Fight, NOTHING};

const TICKS: usize = 400;
/// How often it goes back, and how far: as a rollback does when a late input arrives.
const TICKS_BETWEEN_ROLLBACKS: usize = 5;
const ROLLBACK_LENGTH: usize = 9;
/// What a wrong guess at the buttons would have been, so what is thrown away differs.
const WRONG_GUESS: [ButtonSet; 2] = [ButtonSet::EMPTY.with(PlayerButton::Up), ButtonSet::EMPTY];

/// A stage with elements its controllers move, show, hide, swing and animate, on loops of
/// different lengths.
const STAGE: &str = "\
[Info]
name = \"Moving\"
author = \"Dirt\"
[Camera]
boundleft = -200
boundright = 200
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
id = 1
start = 10, 20
velocity = 1, 0
[BG Lamp]
type = normal
spriteno = 0,1
id = 2
[BG Flag]
type = anim
actionno = 7
id = 3
[BGCtrlDef Walk]
looptime = 37
ctrlid = 1
[BGCtrl Push]
type = VelAdd
time = 0, 10
x = 0.5
[BGCtrl Back]
type = PosSet
time = 30
x = -20
[BGCtrlDef Blink]
looptime = 23
ctrlid = 2
[BGCtrl Hide]
type = Visible
time = 0, 7
value = 0
[BGCtrl Swing]
type = SinY
time = 8
value = 6, 19, 0.25
[BGCtrlDef Wave]
looptime = 51
ctrlid = 3
[BGCtrl Play]
type = Anim
time = 20
value = 8
[BGCtrl Stop]
type = Enable
time = 40, 45
value = 0
[Begin Action 7]
1,0, 0,0, 2
1,1, 0,0, 3
[Begin Action 8]
2,0, 0,0, 5
2,1, 0,0, 4
";

/// A player that walks back and forth, so the camera follows, colours the stage and the fight,
/// and turns, scales and blends itself, on ticks of its own.
const COLOURS_AND_WALKS: &str = "\
[Statedef -2]
[State -2, Walk]
type = PosAdd
trigger1 = RoundState = 2
x = ifelse(GameTime % 120 < 60, 3, -3)
[State -2, Stage]
type = BGPalFX
trigger1 = GameTime % 41 = 0
time = 12
add = 40, 0, 0
invertall = GameTime % 82 = 0
[State -2, All]
type = AllPalFX
trigger1 = GameTime % 67 = 0
time = 9
color = 0
[State -2, Env]
type = EnvColor
trigger1 = GameTime % 89 = 0
time = 4
value = 255, 255, 255
under = 1
[State -2, Turn]
type = AngleAdd
trigger1 = GameTime % 3 = 0
value = 7
[State -2, Draw]
type = AngleDraw
trigger1 = GameTime % 50 < 25
scale = 1, 0.5
[State -2, Blend]
type = Trans
trigger1 = GameTime % 70 < 10
trans = addalpha
alpha = 128, 128
";

/// A player that does nothing of its own.
const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

#[test]
fn going_back_on_a_moving_stage_replays_what_going_straight_on_gave() {
    let mut fight = Fight::new(COLOURS_AND_WALKS, STANDS);
    fight.stage = StageDefinition::from_text("moving.def", &TextFile::parse(STAGE), mugen_text::NO_LANGUAGE);
    let data = fight.data();
    let buttons: Vec<_> = (0..TICKS).map(|_| NOTHING).collect();

    let mut straight = fight.start();
    let start = straight.clone();
    let mut expected = Vec::with_capacity(TICKS);
    for held in &buttons {
        straight.tick(&data, *held);
        expected.push(straight.clone());
    }
    assert!(
        expected.iter().any(|state| state.background != start.background),
        "the stage's controllers change it"
    );
    assert!(
        expected.iter().any(|state| state.camera != start.camera),
        "the camera moves"
    );
    assert!(
        expected.iter().any(|state| state.colors != start.colors),
        "the stage and the fight are coloured"
    );
    assert!(
        expected
            .iter()
            .any(|state| state.players[0].drawing != start.players[0].drawing),
        "the player is turned, scaled and blended"
    );

    let mut state = fight.start();
    let mut saved = state.clone();
    let mut tick = 0;
    let mut rollbacks = 0;
    while tick < TICKS {
        let end = (tick + TICKS_BETWEEN_ROLLBACKS).min(TICKS);
        saved.clone_from(&state);
        for _ in tick..(tick + ROLLBACK_LENGTH).min(TICKS) {
            state.tick(&data, WRONG_GUESS);
        }
        state.clone_from(&saved);
        rollbacks += 1;
        for at in tick..end {
            state.tick(&data, buttons[at]);
            assert_eq!(state, expected[at], "tick {at}, after {rollbacks} rollbacks");
        }
        tick = end;
    }
    assert!(rollbacks > 50);
}
