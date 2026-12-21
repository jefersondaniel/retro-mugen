//! Where a computer player comes in to on an enemy that keeps firing: as far as the attack of
//! its own reaches that a decision of its would find it can make standing free with the power
//! it has. A punch made only out of another, one that takes more power than it has, and how far
//! a rush carries its player don't count, and a punch made only with the opponent near counts
//! only from as near. The character is written here.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{approach_destination, rehearse_moves, Difficulty, MoveExperiences, WayVerdicts, HIGHEST_LEVEL};
use mugen_characters::CharacterData;

use synthetic_fight::{character_with, GAME_WIDTH};

/// The punches: one near, one that takes power, one made only out of the near one, and a rush
/// that hits near as it starts and carries its player far on.
const NEAR_PUNCH: i32 = 200;
const POWER_PUNCH: i32 = 300;
const FOLLOW_UP: i32 = 400;
const RUSH: i32 = 500;
/// A punch that reaches farther than any, made only with the opponent's body this near its
/// player's: its buttons make nothing from farther.
const CLOSE_PUNCH: i32 = 600;
const CLOSE_REACH: i32 = 250;
const CLOSE_WITHIN: i32 = 30;
/// How far its player's body reaches forward of its axis.
const BODY_FRONT: i32 = 10;
/// Where each punch first hits, forward of its player's axis: the front of its `Clsn1` below.
/// The rush's box reaches less, and its player is carried on as it starts.
const NEAR_REACH: i32 = 120;
const POWER_REACH: i32 = 200;
/// The power the power punch takes.
const PUNCH_POWER: i32 = 1000;

const ACTIONS: &str = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 120, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 300]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 200, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 400]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 300, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 600]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 250, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 500]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 20, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
";

/// A button for each, made standing free; the follow-up only out of the near punch, and the
/// power punch only with the power it takes.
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
name = \"z\"
command = z
time = 1
[Command]
name = \"a\"
command = a
time = 1
[Command]
name = \"b\"
command = b
time = 1
[Command]
name = \"holdfwd\"
command = /$F
time = 1
[Command]
name = \"holdback\"
command = /$B
time = 1
[Command]
name = \"holdup\"
command = /$U
time = 1
[Command]
name = \"holddown\"
command = /$D
time = 1
[Statedef -1]
[State -1, near punch]
type = ChangeState
value = 200
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, power punch]
type = ChangeState
value = 300
triggerall = command = \"y\"
triggerall = power >= 1000
trigger1 = statetype = S
trigger1 = ctrl
[State -1, follow-up]
type = ChangeState
value = 400
triggerall = command = \"z\"
trigger1 = stateno = 200
trigger1 = movecontact
[State -1, rush]
type = ChangeState
value = 500
triggerall = command = \"a\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, close punch]
type = ChangeState
value = 600
triggerall = command = \"b\"
triggerall = p2bodydist X < 30
trigger1 = statetype = S
trigger1 = ctrl
";

/// A punch in `state` showing action `state`, over in twelve ticks; `forward` sixteenths of a
/// game unit a tick carry its player on.
fn punch(state: i32, damage: i32, power: i32, forward: i32) -> String {
    format!(
        "\
[Statedef {state}]
type = S
movetype = A
physics = N
ctrl = 0
poweradd = {cost}
anim = {state}
velset = {speed},0
[State {state}, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = {damage}
guardflag = MA
pausetime = 0,0
ground.hittime = 5
[State {state}, end]
type = ChangeState
trigger1 = AnimTime = 0
value = 0
ctrl = 1
",
        cost = -power,
        speed = forward as f64 / 16.0,
    )
}

/// How fast the rush carries its player: far past the power punch's reach over its ticks.
const RUSH_SPEED: i32 = 8 * 16;

/// Where a jump would begin, which ends at once: nobody here leaves the floor.
const NO_JUMP: &str = "\
[Statedef 40]
type = S
physics = S
ctrl = 1
[State 40, back down]
type = ChangeState
trigger1 = Time = 0
value = 0
ctrl = 1
";

fn puncher() -> CharacterData {
    let states = format!(
        "{}{}{}{}{}{NO_JUMP}",
        punch(NEAR_PUNCH, 40, 0, 0),
        punch(POWER_PUNCH, 80, PUNCH_POWER, 0),
        punch(FOLLOW_UP, 60, 0, 0),
        punch(RUSH, 50, 0, RUSH_SPEED),
        punch(CLOSE_PUNCH, 70, 0, 0),
    );
    let mut character = character_with(COMMANDS, &states, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    rehearse_moves(&mut character, GAME_WIDTH);
    character
}

#[test]
fn it_comes_in_as_far_as_what_it_can_make_standing_free_reaches_from_a_standstill() {
    let character = puncher();
    let catalog = &character.moves;
    let rush = catalog
        .moves()
        .iter()
        .find(|profile| profile.state == RUSH)
        .and_then(|profile| catalog.attack_of(profile))
        .expect("the rush hits");
    assert!(
        rush.farthest_front > POWER_REACH,
        "the rush carries its player past every reach here: {}",
        rush.farthest_front
    );
    assert!(
        rush.reach.front < NEAR_REACH,
        "where the rush first hits: {}",
        rush.reach.front
    );

    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let fared = MoveExperiences::default();
    let destination = |power| approach_destination(catalog, &WayVerdicts::NONE, &fared, power, BODY_FRONT, difficulty);
    // The follow-up isn't made standing free, the power punch isn't paid for, the rush is sure
    // only where it starts, and the close punch is made only from near: the near punch is the
    // farthest.
    let close = catalog.moves().iter().find(|profile| profile.state == CLOSE_PUNCH);
    let close_reach = close
        .and_then(|profile| catalog.attack_of(profile))
        .map(|attack| attack.reach.front);
    assert_eq!(close_reach, Some(CLOSE_REACH), "the close punch reaches farthest");
    const { assert!(BODY_FRONT + CLOSE_WITHIN < NEAR_REACH) };
    assert_eq!(destination(0), Some(NEAR_REACH));
    assert_eq!(destination(PUNCH_POWER - 1), Some(NEAR_REACH));
    // With the power, the power punch.
    assert_eq!(destination(PUNCH_POWER), Some(POWER_REACH));
}
