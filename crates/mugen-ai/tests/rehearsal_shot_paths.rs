//! A rehearsal follows each thing a fired move sends out by itself, and says how far it was
//! followed and whether the path is the move's whatever the fight: on a character written here.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::rehearse_moves;
use mugen_characters::{CharacterData, PathUse, ShotPath, ThingEnd};

use synthetic_fight::{character_with, ACTIONS, GAME_WIDTH};

/// The two shots, and a shot aimed from where the opponent is.
const TWO_SHOTS_STATE: i32 = 1000;
const AIMED_STATE: i32 = 1100;
/// How far above the floor the shots come out, in game units, and how fast the rising one
/// climbs: fast enough to pass well over the one it is tried on, and to go past how high a
/// projectile may go long before the edge of the screen.
const LEVEL_HEIGHT: i32 = 30;
const RISING_CLIMB: i32 = 4;

const COMMANDS: &str = "\
[Command]
name = \"x\"
command = x
time = 1
[Command]
name = \"y\"
command = y
time = 1
[Statedef -1]
[State -1, two shots]
type = ChangeState
value = 1000
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, aimed]
type = ChangeState
value = 1100
triggerall = command = \"y\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// The character: one move fires a level shot and then one that rises, the other a shot that
/// starts where its opponent is.
fn shooter() -> CharacterData {
    let states = format!(
        "[Statedef {TWO_SHOTS_STATE}]\ntype = S\nmovetype = A\nphysics = S\nctrl = 0\nanim = 0\n\
         [State {TWO_SHOTS_STATE}, level]\ntype = Projectile\ntrigger1 = Time = 0\nprojanim = 500\n\
         velocity = 4, 0\noffset = 20, -{LEVEL_HEIGHT}\nattr = S, SP\ndamage = 10\n\
         [State {TWO_SHOTS_STATE}, rising]\ntype = Projectile\ntrigger1 = Time = 2\nprojanim = 500\n\
         velocity = 4, -{RISING_CLIMB}\noffset = 20, -{LEVEL_HEIGHT}\nattr = S, SP\ndamage = 10\n\
         [State {TWO_SHOTS_STATE}, end]\ntype = ChangeState\ntrigger1 = Time = 20\nvalue = 0\nctrl = 1\n\
         [Statedef {AIMED_STATE}]\ntype = S\nmovetype = A\nphysics = S\nctrl = 0\nanim = 0\n\
         [State {AIMED_STATE}, aimed]\ntype = Projectile\ntrigger1 = Time = 0\nprojanim = 500\n\
         postype = p2\nvelocity = 0, 0\noffset = 0, -{LEVEL_HEIGHT}\nprojremovetime = 10\nattr = S, SP\ndamage = 10\n\
         [State {AIMED_STATE}, end]\ntype = ChangeState\ntrigger1 = Time = 20\nvalue = 0\nctrl = 1\n"
    );
    let mut character = character_with(COMMANDS, &states, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    rehearse_moves(&mut character, GAME_WIDTH);
    character
}

fn path_of(character: &CharacterData, state: i32) -> ShotPath {
    *character.moves.shot_path(state).expect("a path was measured").1
}

#[test]
fn the_rehearsal_follows_two_fired_things_apart() {
    let character = shooter();
    let path = path_of(&character, TWO_SHOTS_STATE);
    assert_eq!(path.applies, PathUse::TheMovesOwn, "{path:?}");
    assert_eq!(path.launch_height, 0);
    let [level, rising] = path.things() else {
        panic!("two things followed: {path:?}");
    };
    assert_eq!(
        level.end,
        ThingEnd::Touched,
        "the level shot meets the one it is tried on"
    );
    assert_eq!(
        rising.end,
        ThingEnd::Ended,
        "the rising one goes past how high it may go"
    );
    assert!(!path.is_complete(), "what touched wasn't followed to its end");
    for thing in [level, rising] {
        assert!(thing.goes_forward, "{thing:?}");
        assert!(thing.stage_bound.is_some_and(|bound| bound > 0), "{thing:?}");
    }
    let of = |thing: u8| path.segments().iter().filter(move |segment| segment.thing == thing);
    assert!(
        of(0).all(|segment| segment.bounds.top >= -LEVEL_HEIGHT - 10),
        "{path:?}"
    );
    let highest = of(1)
        .map(|segment| segment.bounds.top)
        .min()
        .expect("the rising shot's stretches");
    assert!(highest < -150, "the rising shot climbs: {path:?}");
    let first = of(1).next().expect("a first stretch");
    assert!(
        first.first_tick >= 2,
        "it comes out on the move's third tick: {first:?}"
    );
}

#[test]
fn a_shot_that_starts_where_the_opponent_is_is_not_the_moves_own_path() {
    let character = shooter();
    let path = path_of(&character, AIMED_STATE);
    assert_eq!(path.applies, PathUse::WorkedOutInTheFight, "{path:?}");
}
