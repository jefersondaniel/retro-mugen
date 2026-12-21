//! A character written out for the tests of this crate, with the catalog a game would make of
//! its files: a punch on one button, a motion that ends in the same button and strikes far and
//! hard, another such motion backward that asks for power in a way that can't be read, a dash
//! on forward twice, a weak jab on that button and another together, a crouching punch on the
//! button held with down, and a motion that ends holding down-forward with it; and, in its
//! variants, a sister punch, a cancel from the punch, a move that fires something and a back
//! dash, one whose rehearsal saw it never end among them. Its commands, states and actions are
//! the least that makes them moves.

use std::ops::Deref;

use mugen_animations::AnimationFile;
use mugen_characters::{
    CharacterData, CharacterSize, Mobility, MoveCatalog, MoveMeasurements, MoveMovement, PlayerConstants, RehearsedMove,
};
use mugen_commands::CommandList;
use mugen_geometry::Size;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

use crate::{BriefedCatalog, CharacterBrief};

/// A catalog with its brief, prepared once, as whoever holds a fight's characters prepares them,
/// to lend a player on each tick a test steps it. It reads as its catalog.
pub(crate) struct Prepared {
    moves: MoveCatalog,
    brief: CharacterBrief,
}

impl Prepared {
    /// `moves`, final, and their brief.
    pub fn of(moves: MoveCatalog) -> Self {
        Self {
            brief: CharacterBrief::of(&moves),
            moves,
        }
    }

    /// The catalog lent with its brief.
    pub fn lent(&self) -> BriefedCatalog<'_> {
        BriefedCatalog::new(&self.moves, &self.brief)
    }

    pub fn brief(&self) -> &CharacterBrief {
        &self.brief
    }
}

impl Deref for Prepared {
    type Target = MoveCatalog;

    fn deref(&self) -> &MoveCatalog {
        &self.moves
    }
}

/// How wide the game the character is made for is, and how tall, in its own units.
pub const GAME_WIDTH: u32 = 320;
const GAME_HEIGHT: u32 = 240;

/// The states its three moves lead to.
pub const PUNCH_STATE: i32 = 200;
pub const MOTION_STATE: i32 = 1000;
/// The motion backward, whose power need can't be read.
pub const POWER_MOTION_STATE: i32 = 1100;
pub const DASH_STATE: i32 = 100;
/// A weak jab on two buttons at once, one of which is the punch's.
pub const TWO_BUTTON_STATE: i32 = 300;
/// The crouching punch, on the punch's button with down held.
pub const CROUCHING_PUNCH_STATE: i32 = 400;
/// The motion that ends holding down-forward with the punch's button, made standing.
pub const DOWN_MOTION_STATE: i32 = 1200;
/// In [`catalog_with_a_sister`] only: another punch on the punch's button, standing, that a
/// variable of the character's tells from the punch.
pub const SISTER_PUNCH_STATE: i32 = 210;

/// In [`catalog_with_a_cancel`] only: a motion forward ending in `y` that follows the punch once
/// it touched, and a strong punch on `y` made standing or from the punch without a contact.
pub const CANCEL_STATE: i32 = 1300;
pub const STRONG_PUNCH_STATE: i32 = 250;

/// In [`catalog_with_a_shot`] only: a move on `z` that fires something, standing.
pub const SHOT_STATE: i32 = 1400;

/// The command of the shot, read before the character's own, and its entry, read before the
/// punch's.
const SHOT_COMMANDS: &str = "\
[Command]
name = \"z\"
command = z
time = 1
";
const SHOT_ENTRY: &str = "\
[State -1, shot]
type = ChangeState
value = 1400
triggerall = command = \"z\"
trigger1 = statetype = S
trigger1 = ctrl
";
/// The shot's state: it fires on its fifth tick and is over after thirty.
const SHOT: &str = "\
[Statedef 1400]
type = S
movetype = A
physics = S
ctrl = 0
anim = 0
[State 1400, shot]
type = Projectile
trigger1 = Time = 5
velocity = 6, 0
offset = 20, -40
attr = S, SP
damage = 50
[State 1400, end]
type = ChangeState
trigger1 = Time = 30
value = 0
ctrl = 1
";

/// The commands of the cancel and of the strong punch, read before the character's own.
const CANCEL_COMMANDS: &str = "\
[Command]
name = \"motion_y\"
command = ~D, DF, F, y
time = 15
[Command]
name = \"y\"
command = y
time = 1
";

/// Their entries, read before the punch's.
const CANCEL_ENTRIES: &str = "\
[State -1, cancel]
type = ChangeState
value = 1300
triggerall = command = \"motion_y\"
trigger1 = stateno = 200
trigger1 = movecontact
[State -1, strong punch]
type = ChangeState
value = 250
triggerall = command = \"y\"
trigger1 = statetype = S
trigger1 = ctrl
trigger2 = stateno = 200
trigger2 = time > 2
";

/// The entry of the sister punch, read before the punch's.
const SISTER_PUNCH: &str = "\
[State -1, sister punch]
type = ChangeState
value = 210
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
trigger1 = var(1) = 1
";

const CONSTANTS: &str = "\
[Data]
life = 1000
power = 3000
attack = 100
defence = 100
airjuggle = 15
fall.defence_up = 50
liedown.time = 60
[Size]
ground.back = 15
ground.front = 16
height = 60
air.back = 12
air.front = 12
[Velocity]
walk.fwd = 2.4
walk.back = -2.2
[Movement]
yaccel = .44
stand.friction = .85
crouch.friction = .82
";

/// The punch on `x`, the motion that ends in `x`, the dash, and the held directions.
const COMMANDS: &str = "\
[Command]
name = \"motion_x\"
command = ~D, DF, F, x
time = 15
[Command]
name = \"motion_back_x\"
command = ~D, DB, B, x
time = 15
[Command]
name = \"motion_down_x\"
command = ~F, D, DF, x
time = 15
[Command]
name = \"dash\"
command = F, F
time = 10
[Command]
name = \"xy\"
command = x+y
time = 1
[Command]
name = \"x\"
command = x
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
[State -1, motion]
type = ChangeState
value = 1000
triggerall = command = \"motion_x\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, motion backward]
type = ChangeState
value = 1100
triggerall = command = \"motion_back_x\"
trigger1 = statetype = S
trigger1 = ctrl
trigger1 = power >= var(3)
[State -1, motion ending down]
type = ChangeState
value = 1200
triggerall = command = \"motion_down_x\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, dash]
type = ChangeState
value = 100
triggerall = command = \"dash\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, two buttons]
type = ChangeState
value = 300
triggerall = command = \"xy\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, crouching punch]
type = ChangeState
value = 400
triggerall = command = \"x\"
triggerall = command = \"holddown\"
trigger1 = statetype = C
trigger1 = ctrl
[State -1, punch]
type = ChangeState
value = 200
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// An attack in `state`, showing the action of the same number, that hits for `damage` and
/// is over in sixteen ticks, standing.
fn attack(state: i32, damage: i32) -> String {
    attack_in(state, damage, "S")
}

/// The same, made with the state type `state_type`.
fn attack_in(state: i32, damage: i32, state_type: &str) -> String {
    guarded_attack_in(state, damage, state_type, "MA")
}

/// The same, guarded only as `guard_flags` says.
fn guarded_attack_in(state: i32, damage: i32, state_type: &str, guard_flags: &str) -> String {
    format!(
        "\
[Statedef {state}]
type = {state_type}
movetype = A
physics = S
ctrl = 0
anim = {state}
[State {state}, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = {damage}
guardflag = {guard_flags}
pausetime = 0,0
ground.hittime = 5
[State {state}, end]
type = ChangeState
trigger1 = Time = 16
value = 0
ctrl = 1
"
    )
}

/// A dash forward that is over in eight ticks, and standing.
const DASH_AND_STANDING: &str = "\
[Statedef 100]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
velset = 6, 0
[State 100, end]
type = ChangeState
trigger1 = Time = 8
value = 0
ctrl = 1
[Statedef 0]
type = S
ctrl = 1
[State 0, 1]
type = Null
trigger1 = 0
";

/// A body, the punch reaching a little forward on its fifth tick for three, and the motion's
/// attack reaching far on the same ticks.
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
 Clsn1[0] = 10, -40, 50, -30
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
 Clsn1[0] = 10, -40, 30, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 400]
Clsn2: 1
 Clsn2[0] = -10, -40, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -20, 50, -10
Clsn2: 1
 Clsn2[0] = -10, -40, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -40, 10, 0
0,0, 0,0, -1
[Begin Action 1200]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 50, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 1000]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 150, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 1100]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 4
Clsn1: 1
 Clsn1[0] = 10, -40, 150, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
";

/// The character's catalog, as a game makes it from its files.
pub fn catalog() -> MoveCatalog {
    catalog_of(COMMANDS, "", "")
}

/// The same character with a sister punch ([`SISTER_PUNCH_STATE`]).
pub fn catalog_with_a_sister() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let commands = COMMANDS.replace(punch, &format!("{SISTER_PUNCH}{punch}"));
    let action = ACTIONS.split("[Begin Action 300]").next().unwrap_or_default();
    let action = action.split("[Begin Action 200]").nth(1).unwrap_or_default();
    let sister_action = format!("[Begin Action {SISTER_PUNCH_STATE}]{action}");
    catalog_of(&commands, &attack(SISTER_PUNCH_STATE, 40), &sister_action)
}

/// The same character with a cancel from the punch that needs it to have touched
/// ([`CANCEL_STATE`]), and a strong punch on the cancel's button ([`STRONG_PUNCH_STATE`]).
pub fn catalog_with_a_cancel() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let commands = format!("{CANCEL_COMMANDS}{COMMANDS}").replace(punch, &format!("{CANCEL_ENTRIES}{punch}"));
    let action = ACTIONS.split("[Begin Action 300]").next().unwrap_or_default();
    let action = action.split("[Begin Action 200]").nth(1).unwrap_or_default();
    let actions = format!("[Begin Action {CANCEL_STATE}]{action}[Begin Action {STRONG_PUNCH_STATE}]{action}");
    let states = format!("{}{}", attack(CANCEL_STATE, 120), attack(STRONG_PUNCH_STATE, 60));
    catalog_of(&commands, &states, &actions)
}

/// In [`catalog_with_a_cancel_on_the_punchs_button`] only: a motion forward twice over ending in
/// the punch's button that follows the punch once it touched. Without a contact that button
/// makes the punch again, late in the punch.
pub const PUNCH_CANCEL_STATE: i32 = 1320;

/// Its command, read before the character's own.
const PUNCH_CANCEL_COMMAND: &str = "\
[Command]
name = \"motion_twice_x\"
command = ~D, DF, F, D, DF, F, x
time = 20
";

/// Its entry, and the punch's made again from its own state, read before the punch's.
const PUNCH_CANCEL_ENTRIES: &str = "\
[State -1, cancel on the punch's button]
type = ChangeState
value = 1320
triggerall = command = \"motion_twice_x\"
trigger1 = stateno = 200
trigger1 = movecontact
[State -1, punch again]
type = ChangeState
value = 200
triggerall = command = \"x\"
trigger1 = stateno = 200
trigger1 = time > 6
";

/// The character of [`catalog`] with a cancel from the punch on the punch's own button
/// ([`PUNCH_CANCEL_STATE`]), and the punch made again from its own state.
pub fn catalog_with_a_cancel_on_the_punchs_button() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let commands =
        format!("{PUNCH_CANCEL_COMMAND}{COMMANDS}").replace(punch, &format!("{PUNCH_CANCEL_ENTRIES}{punch}"));
    let action = ACTIONS.split("[Begin Action 300]").next().unwrap_or_default();
    let action = action.split("[Begin Action 200]").nth(1).unwrap_or_default();
    let actions = format!("[Begin Action {PUNCH_CANCEL_STATE}]{action}");
    catalog_of(&commands, &attack(PUNCH_CANCEL_STATE, 120), &actions)
}

/// In [`catalog_with_a_cancel_and_a_pair`] only: the punch's button and then the cancel's, within
/// thirty ticks, made standing: what pressing the punch and then a cancel from it lays.
pub const PAIR_STATE: i32 = 1310;

/// Its command, read before the character's own.
const PAIR_COMMAND: &str = "\
[Command]
name = \"x_then_y\"
command = x, y
time = 30
";

/// Its entry, read before the cancel's.
const PAIR_ENTRY: &str = "\
[State -1, pair]
type = ChangeState
value = 1310
triggerall = command = \"x_then_y\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// The character of [`catalog_with_a_cancel`] with an attack made by the punch's button and
/// then the cancel's ([`PAIR_STATE`]).
pub fn catalog_with_a_cancel_and_a_pair() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let entries = format!("{PAIR_ENTRY}{CANCEL_ENTRIES}");
    let commands = format!("{PAIR_COMMAND}{CANCEL_COMMANDS}{COMMANDS}").replace(punch, &format!("{entries}{punch}"));
    let action = ACTIONS.split("[Begin Action 300]").next().unwrap_or_default();
    let action = action.split("[Begin Action 200]").nth(1).unwrap_or_default();
    let actions: String = [CANCEL_STATE, STRONG_PUNCH_STATE, PAIR_STATE]
        .iter()
        .map(|state| format!("[Begin Action {state}]{action}"))
        .collect();
    let states = format!(
        "{}{}{}",
        attack(CANCEL_STATE, 120),
        attack(STRONG_PUNCH_STATE, 60),
        attack(PAIR_STATE, 60)
    );
    catalog_of(&commands, &states, &actions)
}

/// In [`catalog_with_presses_together`] only: cancels from the punch of one press each, `y` and
/// `z` together and forward with `y`, and a punch on forward with the punch's button made
/// standing while a variable of the character's says so.
pub const TOGETHER_CANCEL_STATE: i32 = 1330;
pub const FORWARD_CANCEL_STATE: i32 = 1340;
pub const FORWARD_PUNCH_STATE: i32 = 1350;

/// The command of the together cancel, read before the character's own.
const PRESSES_TOGETHER_COMMANDS: &str = "\
[Command]
name = \"yz\"
command = y+z
time = 1
";

/// Their entries, read before the cancel's and the punch's.
const PRESSES_TOGETHER_ENTRIES: &str = "\
[State -1, together cancel]
type = ChangeState
value = 1330
triggerall = command = \"yz\"
trigger1 = stateno = 200
[State -1, forward cancel]
type = ChangeState
value = 1340
triggerall = command = \"y\"
triggerall = command = \"holdfwd\"
trigger1 = stateno = 200
[State -1, forward punch]
type = ChangeState
value = 1350
triggerall = command = \"x\"
triggerall = command = \"holdfwd\"
trigger1 = statetype = S
trigger1 = ctrl
trigger1 = var(2) = 0
";

/// The character of [`catalog_with_a_cancel`] with moves of one press of more than one button,
/// or of a button with a direction ([`TOGETHER_CANCEL_STATE`], [`FORWARD_CANCEL_STATE`],
/// [`FORWARD_PUNCH_STATE`]).
pub fn catalog_with_presses_together() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let entries = format!("{PRESSES_TOGETHER_ENTRIES}{CANCEL_ENTRIES}");
    let commands =
        format!("{PRESSES_TOGETHER_COMMANDS}{CANCEL_COMMANDS}{COMMANDS}").replace(punch, &format!("{entries}{punch}"));
    let made = [
        CANCEL_STATE,
        STRONG_PUNCH_STATE,
        TOGETHER_CANCEL_STATE,
        FORWARD_CANCEL_STATE,
        FORWARD_PUNCH_STATE,
    ];
    let states: String = made.iter().map(|state| attack(*state, 60)).collect();
    let action = ACTIONS.split("[Begin Action 300]").next().unwrap_or_default();
    let action = action.split("[Begin Action 200]").nth(1).unwrap_or_default();
    let actions: String = made
        .iter()
        .map(|state| format!("[Begin Action {state}]{action}"))
        .collect();
    catalog_of(&commands, &states, &actions)
}

/// In [`catalog_with_button_motions`] only: attacks made by commands of the punch's button
/// alone, standing. Three presses with letting go between, within fifteen ticks.
pub const TRIPLE_PRESS_STATE: i32 = 1500;
/// The button held four ticks at the least and let go, then pressed again within ten.
pub const HELD_THEN_PRESSED_STATE: i32 = 1510;
/// The button, then it and `y` pressed on one tick, within ten.
pub const THEN_TOGETHER_STATE: i32 = 1520;
/// Two presses with letting go between, within fifteen ticks, true for four ticks once done.
pub const LASTING_PAIR_STATE: i32 = 1530;

/// Their commands, read before the character's own.
const BUTTON_MOTION_COMMANDS: &str = "\
[Command]
name = \"triple_x\"
command = x, ~x, x, ~x, x
time = 15
[Command]
name = \"held_x\"
command = ~4x, x
time = 10
[Command]
name = \"x_then_xy\"
command = x, x+y
time = 10
[Command]
name = \"lasting_x\"
command = x, ~x, x
time = 15
buffer.time = 4
";

/// Their entries, read before the punch's and the motions'.
const BUTTON_MOTION_ENTRIES: &str = "\
[State -1, triple press]
type = ChangeState
value = 1500
triggerall = command = \"triple_x\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, held then pressed]
type = ChangeState
value = 1510
triggerall = command = \"held_x\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, then together]
type = ChangeState
value = 1520
triggerall = command = \"x_then_xy\"
trigger1 = statetype = S
trigger1 = ctrl
[State -1, lasting pair]
type = ChangeState
value = 1530
triggerall = command = \"lasting_x\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// The same character with attacks made by commands of the punch's button alone
/// ([`TRIPLE_PRESS_STATE`], [`HELD_THEN_PRESSED_STATE`], [`THEN_TOGETHER_STATE`],
/// [`LASTING_PAIR_STATE`]).
pub fn catalog_with_button_motions() -> MoveCatalog {
    button_motions_with(BUTTON_MOTION_ENTRIES, COMMANDS)
}

/// The triple press's entry, and the motion's, with the ways they follow moves by in
/// [`catalog_with_button_motions_as_cancels`].
const TRIPLE_PRESS_ENTRY: &str = "value = 1500
triggerall = command = \"triple_x\"
trigger1 = statetype = S
trigger1 = ctrl
";
const TRIPLE_PRESS_AS_A_CANCEL: &str = "trigger2 = stateno = 1500
trigger3 = stateno = 200
";
const MOTION_ENTRY: &str = "value = 1000
triggerall = command = \"motion_x\"
trigger1 = statetype = S
trigger1 = ctrl
";
const MOTION_AS_A_CANCEL: &str = "trigger2 = stateno = 1000
";

/// The character of [`catalog_with_button_motions`] whose triple press also follows its own
/// state and the punch's, and whose motion also follows its own state.
pub fn catalog_with_button_motions_as_cancels() -> MoveCatalog {
    let entries = BUTTON_MOTION_ENTRIES.replace(
        TRIPLE_PRESS_ENTRY,
        &format!("{TRIPLE_PRESS_ENTRY}{TRIPLE_PRESS_AS_A_CANCEL}"),
    );
    let commands = COMMANDS.replace(MOTION_ENTRY, &format!("{MOTION_ENTRY}{MOTION_AS_A_CANCEL}"));
    assert!(entries.contains(TRIPLE_PRESS_AS_A_CANCEL) && commands.contains(MOTION_AS_A_CANCEL));
    button_motions_with(&entries, &commands)
}

/// The character with the button motions' `entries` read before the motion's in `commands`.
fn button_motions_with(entries: &str, commands: &str) -> MoveCatalog {
    let first = "[State -1, motion]";
    let commands = format!("{BUTTON_MOTION_COMMANDS}{commands}").replace(first, &format!("{entries}{first}"));
    let made = [
        TRIPLE_PRESS_STATE,
        HELD_THEN_PRESSED_STATE,
        THEN_TOGETHER_STATE,
        LASTING_PAIR_STATE,
    ];
    let states: String = made.iter().map(|state| attack(*state, 60)).collect();
    let actions: String = made.iter().map(|state| reaching_far(*state)).collect();
    catalog_of(&commands, &states, &actions)
}

/// In [`catalog_with_a_release_of_down`] only: a move entered from the crouching punch by its
/// button, then down let go of after being held three ticks at the least.
pub const RELEASED_DOWN_STATE: i32 = 1600;

/// Its command, read before the character's own, and its entry, read before the motions'.
const RELEASED_DOWN_COMMAND: &str = "\
[Command]
name = \"x_released_down\"
command = x, ~3$D
time = 15
";
const RELEASED_DOWN_ENTRY: &str = "\
[State -1, released down]
type = ChangeState
value = 1600
triggerall = command = \"x_released_down\"
";
/// Where its entry is made from: the crouching punch.
const FROM_THE_CROUCHING_PUNCH: &str = "trigger1 = stateno = 400\n";

/// The character with a move entered from its crouching punch by letting go of down held
/// long after the punch's button ([`RELEASED_DOWN_STATE`]).
pub fn catalog_with_a_release_of_down() -> MoveCatalog {
    catalog_with_a_release_of_down_when(FROM_THE_CROUCHING_PUNCH)
}

/// The same, its entry made where `triggers` say.
pub fn catalog_with_a_release_of_down_when(triggers: &str) -> MoveCatalog {
    let first = "[State -1, motion]";
    let entry = format!("{RELEASED_DOWN_ENTRY}{triggers}");
    let commands = format!("{RELEASED_DOWN_COMMAND}{COMMANDS}").replace(first, &format!("{entry}{first}"));
    catalog_of(
        &commands,
        &attack(RELEASED_DOWN_STATE, 60),
        &reaching_far(RELEASED_DOWN_STATE),
    )
}

/// In [`catalog_with_an_attack_on_down_held`] only: an attack entered by down held alone,
/// crouching with control, read after the punches.
pub const DOWN_HELD_STATE: i32 = 1610;

const DOWN_HELD_ENTRY: &str = "\
[State -1, down held]
type = ChangeState
value = 1610
triggerall = command = \"holddown\"
";
/// Where it is made from: crouching, with control.
const CROUCHING_WITH_CONTROL: &str = "trigger1 = statetype = C\ntrigger1 = ctrl\n";

/// The character with an attack its player is put in by holding down, crouched with control,
/// and nothing pressed ([`DOWN_HELD_STATE`]), once it has been in its state for `least_time`
/// ticks where that is given.
pub fn catalog_with_an_attack_on_down_held(least_time: Option<i32>) -> MoveCatalog {
    let timed = least_time.map_or(String::new(), |time| format!("trigger1 = time >= {time}\n"));
    catalog_with_an_attack_on_down_held_when(&format!("{CROUCHING_WITH_CONTROL}{timed}"))
}

/// The same, made where `triggers` say.
pub fn catalog_with_an_attack_on_down_held_when(triggers: &str) -> MoveCatalog {
    let commands = format!("{COMMANDS}{DOWN_HELD_ENTRY}{triggers}");
    catalog_of(
        &commands,
        &attack_in(DOWN_HELD_STATE, 60, "C"),
        &reaching_far(DOWN_HELD_STATE),
    )
}

/// In [`catalog_with_an_air_kick`] only: a kick on `z` made in the air.
pub const AIR_KICK_STATE: i32 = 600;

/// The air kick's entry, read before the punch's.
const AIR_KICK_ENTRY: &str = "\
[State -1, air kick]
type = ChangeState
value = 600
triggerall = command = \"z\"
trigger1 = statetype = A
trigger1 = ctrl
";

/// In [`catalog_with_an_air_kick_and_motion`] only: a motion forward ending in the kick's
/// button, made in the air.
pub const AIR_MOTION_STATE: i32 = 620;

/// Its command, read before the character's own, and its entry, read before the air kick's.
const AIR_MOTION_COMMAND: &str = "\
[Command]
name = \"motion_z\"
command = ~D, DF, F, z
time = 15
";
const AIR_MOTION_ENTRY: &str = "\
[State -1, air motion]
type = ChangeState
value = 620
triggerall = command = \"motion_z\"
trigger1 = statetype = A
trigger1 = ctrl
";

/// The character of [`catalog_with_an_air_kick`] with a motion made in the air
/// ([`AIR_MOTION_STATE`]).
pub fn catalog_with_an_air_kick_and_motion() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let entries = format!("{AIR_MOTION_ENTRY}{AIR_KICK_ENTRY}");
    let commands =
        format!("{AIR_MOTION_COMMAND}{SHOT_COMMANDS}{COMMANDS}").replace(punch, &format!("{entries}{punch}"));
    let states = format!(
        "{}{}",
        attack_in(AIR_KICK_STATE, 30, "A"),
        attack_in(AIR_MOTION_STATE, 60, "A")
    );
    catalog_of(&commands, &states, "")
}

/// In [`catalog_with_an_air_punch`] only: a punch made in the air on the punch's button.
pub const AIR_PUNCH_STATE: i32 = 610;

/// The air punch's entry, read before the punch's.
const AIR_PUNCH_ENTRY: &str = "\
[State -1, air punch]
type = ChangeState
value = 610
triggerall = command = \"x\"
trigger1 = statetype = A
trigger1 = ctrl
";

/// The motion's entry, and the same made in the air as well as standing.
const MOTION_STANDING: &str = "triggerall = command = \"motion_x\"
trigger1 = statetype = S
";
const MOTION_STANDING_OR_IN_THE_AIR: &str = "triggerall = command = \"motion_x\"
trigger1 = statetype = S || statetype = A
";

/// The same character with a punch made in the air ([`AIR_PUNCH_STATE`]); its motion is made
/// in the air as well as standing when `motion_in_the_air` says so.
pub fn catalog_with_an_air_punch(motion_in_the_air: bool) -> MoveCatalog {
    let punch = "[State -1, punch]";
    let mut commands = COMMANDS.replace(punch, &format!("{AIR_PUNCH_ENTRY}{punch}"));
    if motion_in_the_air {
        assert!(commands.contains(MOTION_STANDING));
        commands = commands.replace(MOTION_STANDING, MOTION_STANDING_OR_IN_THE_AIR);
    }
    catalog_of(&commands, &attack_in(AIR_PUNCH_STATE, 30, "A"), "")
}

/// The same character with a kick made in the air ([`AIR_KICK_STATE`]).
pub fn catalog_with_an_air_kick() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let commands = format!("{SHOT_COMMANDS}{COMMANDS}").replace(punch, &format!("{AIR_KICK_ENTRY}{punch}"));
    catalog_of(&commands, &attack_in(AIR_KICK_STATE, 30, "A"), "")
}

/// In [`catalog_with_a_low_kick`] only: a kick made crouching that its file says only a
/// crouching guard stops.
pub const LOW_KICK_STATE: i32 = 440;

/// The same character with a low kick ([`LOW_KICK_STATE`]), in its files and nowhere it can be
/// made from: what a player is seen in is read by its state.
pub fn catalog_with_a_low_kick() -> MoveCatalog {
    catalog_of(COMMANDS, &guarded_attack_in(LOW_KICK_STATE, 70, "C", "L"), "")
}

/// The same character with the low kick ([`LOW_KICK_STATE`]) on the shot's button, made
/// standing, striking on its fifth tick as the punch does: what can meet a landing.
pub fn catalog_with_a_sweep() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let entry = SHOT_ENTRY
        .replace("shot]", "sweep]")
        .replace("1400", &LOW_KICK_STATE.to_string());
    let commands = format!("{SHOT_COMMANDS}{COMMANDS}").replace(punch, &format!("{entry}{punch}"));
    let (_, action) = plain_attack_and_action(LOW_KICK_STATE, 0);
    catalog_of(&commands, &guarded_attack_in(LOW_KICK_STATE, 70, "C", "L"), &action)
}

/// The same as [`catalog_with_a_sweep`], with the sweep left sooner when it hits: how long it
/// lasts is as the fight goes.
pub fn catalog_with_a_sweep_left_sooner_on_a_hit() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let entry = SHOT_ENTRY
        .replace("shot]", "sweep]")
        .replace("1400", &LOW_KICK_STATE.to_string());
    let commands = format!("{SHOT_COMMANDS}{COMMANDS}").replace(punch, &format!("{entry}{punch}"));
    let (_, action) = plain_attack_and_action(LOW_KICK_STATE, 0);
    let sooner = format!(
        "[State {LOW_KICK_STATE}, sooner on a hit]\ntype = ChangeState\ntrigger1 = Time = 10 && MoveHit\nvalue = 0\n"
    );
    let states = format!("{}{sooner}", guarded_attack_in(LOW_KICK_STATE, 70, "C", "L"));
    catalog_of(&commands, &states, &action)
}

/// The same character with a move that fires something ([`SHOT_STATE`]).
pub fn catalog_with_a_shot() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let commands = format!("{SHOT_COMMANDS}{COMMANDS}").replace(punch, &format!("{SHOT_ENTRY}{punch}"));
    catalog_of(&commands, SHOT, "")
}

/// In [`catalog_with_twins`] only: a far kick on `a`, made with the opponent more than
/// [`TWINS_TOLD_APART_AT`] away, written above a near kick on the same button made from
/// anywhere; both reach as far as the motion.
pub const FAR_KICK_STATE: i32 = 220;
pub const NEAR_KICK_STATE: i32 = 230;
/// How far apart the two bodies are where the far kick's entry starts to pass, in game units.
pub const TWINS_TOLD_APART_AT: i32 = 40;

/// In [`catalog_with_a_throw`] only: a throw on `b`, made with the opponent's body nearer than
/// [`THROW_WITHIN`] and the opponent not in the air, written above a strike on the same button
/// that reaches as far as the motion.
pub const THROW_STATE: i32 = 800;
pub const PLAIN_STRIKE_STATE: i32 = 240;
pub const THROW_WITHIN: i32 = 10;

const TWIN_COMMANDS: &str = "\
[Command]
name = \"a\"
command = a
time = 1
[Command]
name = \"b\"
command = b
time = 1
";

const TWIN_ENTRIES: &str = "\
[State -1, far kick]
type = ChangeState
value = 220
triggerall = command = \"a\"
trigger1 = statetype = S
trigger1 = ctrl
trigger1 = p2bodydist X > 40
[State -1, near kick]
type = ChangeState
value = 230
triggerall = command = \"a\"
trigger1 = statetype = S
trigger1 = ctrl
";

const THROW_ENTRIES: &str = "\
[State -1, throw]
type = ChangeState
value = 800
triggerall = command = \"b\"
trigger1 = statetype = S
trigger1 = ctrl
trigger1 = p2bodydist X < 10
trigger1 = p2statetype != A
[State -1, plain strike]
type = ChangeState
value = 240
triggerall = command = \"b\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// The throw's state: it takes whoever is near on its first tick.
const THROW: &str = "\
[Statedef 800]
type = S
movetype = A
physics = S
ctrl = 0
anim = 800
[State 800, take]
type = HitDef
trigger1 = Time = 0
attr = S, NT
damage = 100
pausetime = 0,0
ground.hittime = 5
[State 800, end]
type = ChangeState
trigger1 = Time = 16
value = 0
ctrl = 1
";

/// An action for `state` that reaches as far as the motion's.
fn reaching_far(state: i32) -> String {
    let action = ACTIONS.split("[Begin Action 1000]").nth(1).unwrap_or_default();
    let action = action.split("[Begin Action").next().unwrap_or_default();
    format!("[Begin Action {state}]{action}")
}

/// The same character with a far kick written above a near one ([`FAR_KICK_STATE`],
/// [`NEAR_KICK_STATE`]).
pub fn catalog_with_twins() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let commands = format!("{TWIN_COMMANDS}{COMMANDS}").replace(punch, &format!("{TWIN_ENTRIES}{punch}"));
    let states = format!("{}{}", attack(FAR_KICK_STATE, 60), attack(NEAR_KICK_STATE, 60));
    let actions = format!("{}{}", reaching_far(FAR_KICK_STATE), reaching_far(NEAR_KICK_STATE));
    catalog_of(&commands, &states, &actions)
}

/// The same character with a throw written above a strike on its button ([`THROW_STATE`],
/// [`PLAIN_STRIKE_STATE`]).
pub fn catalog_with_a_throw() -> MoveCatalog {
    let punch = "[State -1, punch]";
    let commands = format!("{TWIN_COMMANDS}{COMMANDS}").replace(punch, &format!("{THROW_ENTRIES}{punch}"));
    let states = format!("{THROW}{}", attack(PLAIN_STRIKE_STATE, 60));
    let actions = format!("{}{}", reaching_far(THROW_STATE), reaching_far(PLAIN_STRIKE_STATE));
    catalog_of(&commands, &states, &actions)
}

/// In [`catalog_with_a_back_dash`] only: a hop back on back twice, standing.
pub const BACK_DASH_STATE: i32 = 105;
/// How long the back dash takes when it is over, as its rehearsal is told, in ticks; and how
/// far back it carries its player, in game units.
const BACK_DASH_TICKS: i32 = 12;
const BACK_DASH_TRAVEL: i32 = -60;

/// Its command, read before the character's own, and its entry, read before the dash's.
const BACK_DASH_COMMAND: &str = "\
[Command]
name = \"backdash\"
command = B, B
time = 10
";
const BACK_DASH_ENTRY: &str = "\
[State -1, back dash]
type = ChangeState
value = 105
triggerall = command = \"backdash\"
trigger1 = statetype = S
trigger1 = ctrl
";
/// The back dash as its files have it: over in twelve ticks.
const BACK_DASH: &str = "\
[Statedef 105]
type = S
movetype = I
physics = S
ctrl = 0
anim = 0
velset = -5, 0
[State 105, end]
type = ChangeState
trigger1 = Time = 12
value = 0
ctrl = 1
";

/// The same character with a back dash on back twice ([`BACK_DASH_STATE`]), as its rehearsal
/// measured it: over in a few ticks, or, where it `never_ends`, not over within the ticks it
/// was given and its player falling through the floor with no control, as broken files leave
/// it ([`MoveMeasurements::lost_moves`]). Every move came out.
pub fn catalog_with_a_back_dash(never_ends: bool) -> MoveCatalog {
    let dash = "[State -1, dash]";
    let commands = format!("{BACK_DASH_COMMAND}{COMMANDS}").replace(dash, &format!("{BACK_DASH_ENTRY}{dash}"));
    let mut catalog = catalog_of(&commands, BACK_DASH, "");
    let back_dash = move_to(&catalog, BACK_DASH_STATE);
    let movement = MoveMovement {
        move_index: back_dash,
        ticks: (!never_ends).then_some(BACK_DASH_TICKS),
        travel: BACK_DASH_TRAVEL,
        air_ticks: 0,
        shows_attack: false,
        falls_through_the_floor: never_ends,
    };
    let moves = vec![RehearsedMove::CameOut; catalog.moves().len()];
    catalog.take_measurements(MoveMeasurements {
        movements: vec![movement],
        moves,
        ..MoveMeasurements::default()
    });
    catalog
}

/// `catalog` with its character measured to walk `toward` and `away`, in sixteenths of a
/// game unit a tick, and nothing else: how fast a player of it can change a distance.
pub fn walking_at(mut catalog: MoveCatalog, toward: i32, away: i32) -> MoveCatalog {
    catalog.take_measurements(MoveMeasurements {
        mobility: Mobility {
            walk_forward: Some(toward),
            walk_back: Some(-away),
            ..Mobility::default()
        },
        ..MoveMeasurements::default()
    });
    catalog
}

/// The character, whose motion's entry ([`MOTION_STATE`]) asks `asked` as well: a press of its
/// buttons that the entry doesn't take goes on to the punch's, below it, on its last button.
pub(crate) fn catalog_whose_motion_asks(asked: &str) -> MoveCatalog {
    catalog_whose_motion_asks_with(asked, "")
}

/// The same, with `more_states` among its states.
pub(crate) fn catalog_whose_motion_asks_with(asked: &str, more_states: &str) -> MoveCatalog {
    let entry = format!("value = {MOTION_STATE}\ntriggerall = command = \"motion_x\"\n");
    assert!(COMMANDS.contains(&entry), "the motion's entry");
    let commands = COMMANDS.replace(&entry, &format!("{entry}triggerall = {asked}\n"));
    catalog_of(&commands, more_states, "")
}

/// The character, whose motion ([`MOTION_STATE`]) is also made as a cancel from the punch
/// ([`PUNCH_STATE`]) where `cancel_asks` holds, and from standing free where `motion_asks` does
/// as well, with `more_states` among its states.
pub(crate) fn catalog_with_the_motion_as_a_cancel(
    cancel_asks: &str,
    motion_asks: &str,
    more_states: &str,
) -> MoveCatalog {
    catalog_with_the_motion_made_from(PUNCH_STATE, cancel_asks, motion_asks, more_states, 1)
}

/// The character, whose motion ([`MOTION_STATE`]) is also made from `from_state`, without
/// control, where `from_asks` holds, and from standing free where `motion_asks` does as well,
/// with `more_states` among its states; its command stays true for `buffer_ticks` once made.
pub(crate) fn catalog_with_the_motion_made_from(
    from_state: i32,
    from_asks: &str,
    motion_asks: &str,
    more_states: &str,
    buffer_ticks: u32,
) -> MoveCatalog {
    let entry = format!("value = {MOTION_STATE}\ntriggerall = command = \"motion_x\"\n");
    let motion = format!("[State -1, motion]\ntype = ChangeState\n{entry}");
    assert!(COMMANDS.contains(&motion), "the motion's entry");
    let from_there = format!(
        "[State -1, motion from another state]\ntype = ChangeState\n{entry}\
         trigger1 = stateno = {from_state}\ntrigger1 = {from_asks}\n"
    );
    let command = "name = \"motion_x\"\ncommand = ~D, DF, F, x\ntime = 15\n";
    assert!(COMMANDS.contains(command), "the motion's command");
    let commands = COMMANDS
        .replace(&motion, &format!("{from_there}{motion}triggerall = {motion_asks}\n"))
        .replace(command, &format!("{command}buffer.time = {buffer_ticks}\n"));
    catalog_of(&commands, more_states, "")
}

/// The character, whose entries into each of `states` ask `asked` as well, with `more_states`
/// among its states.
pub(crate) fn catalog_whose_entries_ask(states: &[i32], asked: &str, more_states: &str) -> MoveCatalog {
    let mut commands = COMMANDS.to_string();
    for state in states {
        let entry = format!("value = {state}\ntriggerall = command = ");
        assert_eq!(commands.matches(&entry).count(), 1, "one entry into {state}");
        let (before, after) = commands.split_once(&entry).expect("the entry");
        let (command, rest) = after.split_once('\n').expect("the entry's command");
        commands = format!("{before}{entry}{command}\ntriggerall = {asked}\n{rest}");
    }
    catalog_of(&commands, more_states, "")
}

/// The character, its commands as `change` makes them of its own.
pub(crate) fn catalog_with_commands_changed(change: impl FnOnce(&str) -> String) -> MoveCatalog {
    catalog_of(&change(COMMANDS), "", "")
}

/// The character with the commands of `commands` (its whole command file), and
/// `more_states` and `more_actions`.
pub(crate) fn catalog_of_text(commands: &str, more_states: &str, more_actions: &str) -> MoveCatalog {
    catalog_of(commands, more_states, more_actions)
}

/// An attack in `state` over in sixteen ticks, standing, and an action for it
/// that strikes on its fifth tick for three, a little forward.
pub(crate) fn plain_attack_and_action(state: i32, damage: i32) -> (String, String) {
    let action = ACTIONS.split("[Begin Action 300]").next().unwrap_or_default();
    let action = action.split("[Begin Action 200]").nth(1).unwrap_or_default();
    (attack(state, damage), format!("[Begin Action {state}]{action}"))
}

/// The character with the commands of `commands`, and `more_states` and `more_actions`.
fn catalog_of(commands: &str, more_states: &str, more_actions: &str) -> MoveCatalog {
    let command_file = TextFile::parse(commands);
    let commands = CommandList::from_text(&command_file, mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    let states = format!(
        "{}{}{DASH_AND_STANDING}",
        attack(PUNCH_STATE, 40),
        attack(MOTION_STATE, 120)
    );
    let states = format!("{states}{}", attack(POWER_MOTION_STATE, 120));
    let states = format!("{states}{}", attack(TWO_BUTTON_STATE, 10));
    let states = format!("{states}{}", attack_in(CROUCHING_PUNCH_STATE, 30, "C"));
    let states = format!("{states}{}{more_states}", attack(DOWN_MOTION_STATE, 50));
    for file in [TextFile::parse(&states), command_file] {
        let mut cursor = StateFileCursor::new(file, true);
        builder.advance(&mut cursor, usize::MAX).unwrap();
    }
    let constants = TextFile::parse(CONSTANTS);
    let mut character = CharacterData::new(
        Size::new(GAME_WIDTH, GAME_HEIGHT),
        CharacterSize::from_text(&constants, mugen_text::NO_LANGUAGE),
        PlayerConstants::from_text(&constants, GAME_WIDTH, mugen_text::NO_LANGUAGE).unwrap(),
        AnimationFile::from_text(&TextFile::parse(&format!("{ACTIONS}{more_actions}"))),
        commands,
        builder.finish(),
        GAME_WIDTH,
    )
    .unwrap();
    character.catalog_moves(GAME_WIDTH);
    character.moves
}

/// The place in `catalog` of the move that leads to `state`.
pub fn move_to(catalog: &MoveCatalog, state: i32) -> u16 {
    catalog
        .moves()
        .iter()
        .position(|profile| profile.state == state)
        .expect("a move to the state") as u16
}
