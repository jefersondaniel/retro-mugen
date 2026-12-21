//! A computer player whose hands get a motion wrong presses its last frame by itself, and the
//! slip is weighed as what that press makes: here the fight shows that it makes it. A motion
//! made standing that ends holding down-forward with the button crouches its player on the way,
//! and the button then makes the crouching punch; a motion that ends holding forward with the
//! button makes whatever the command file reads first of forward and that button, which here
//! isn't the punch of the button alone. The characters are written here.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{rehearse_moves, Action, CharacterBriefs, ComputerSeats, Policy};
use mugen_characters::CharacterData;
use mugen_fight::{FightData, FightState, PERSON_AI_LEVEL};
use mugen_input::ButtonSet;
use mugen_random::Random;

use synthetic_fight::{character_with, Fight, GAME_WIDTH};

/// The level the stock game ships with, whose hands get every other motion right.
const LEVEL: i32 = 4;
const ROUND_TIME: i32 = 99;
const SEED: i32 = 3;
const FIGHT_TICKS: usize = 3000;
const COMPUTER: usize = 0;
/// Where the two stand: near enough for every attack here, which nobody walks out of.
const STANDING_AT: [f64; 2] = [-25.0, 25.0];

const PUNCH: i32 = 200;
const SHOVE: i32 = 300;
const CROUCHING_PUNCH: i32 = 400;
const MOTION: i32 = 1000;
const DOWN_MOTION: i32 = 1200;
/// The motions hit three times as hard as the rest: worth setting about even by hands that
/// mostly get them wrong.
const MOTION_DAMAGE: i32 = 90;
const PUNCH_DAMAGE: i32 = 30;

/// The held directions, the button, the two motions, and the command of forward with the
/// button, which forward held with it makes as well.
const COMMANDS: &str = "\
[Command]
name = \"motion_x\"
command = ~D, DF, F, x
time = 15
[Command]
name = \"motion_down_x\"
command = ~F, D, DF, x
time = 15
[Command]
name = \"forward_x\"
command = $F, x
time = 3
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
";

/// The entry of the motion of a character that has it, read first: made on the ground, as a
/// motion through down is, which crouches its player on the way.
fn motion_entry(state: i32, command: &str) -> String {
    format!(
        "\
[State -1, motion]
type = ChangeState
value = {state}
triggerall = command = \"{command}\"
trigger1 = statetype != A
trigger1 = ctrl
"
    )
}

/// The shove on forward and the button, from standing or crouching, read before the punches.
const SHOVE_ENTRY: &str = "\
[State -1, shove]
type = ChangeState
value = 300
triggerall = command = \"forward_x\"
trigger1 = statetype != A
trigger1 = ctrl
";

/// The crouching punch on the button with down held, and the punch on the button without.
const PUNCH_ENTRIES: &str = "\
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
triggerall = command != \"holddown\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// An attack in `state`, of `state_type`, showing action `state`, that hits for `damage` and is
/// over in sixteen ticks.
fn attack(state: i32, state_type: &str, damage: i32) -> String {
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
guardflag = MA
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

/// Getting down and back up, as the engine sends a player there by what is held, and a jump
/// that is over at once: nobody here leaves the floor.
const STANCES: &str = "\
[Statedef 10]
type = C
physics = C
anim = 0
[State 10, down]
type = ChangeState
trigger1 = Time = 2
value = 11
[Statedef 11]
type = C
physics = C
anim = 0
[State 11, 1]
type = Null
trigger1 = 0
[Statedef 12]
type = C
physics = C
anim = 0
[State 12, up]
type = ChangeState
trigger1 = Time = 2
value = 0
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

/// A body, and an attack reaching a little forward on its fifth tick for three, for each of
/// the attacks.
fn actions(states: &[i32]) -> String {
    let mut text = "\
[Begin Action 0]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
"
    .to_string();
    for state in states {
        text += &format!(
            "\
[Begin Action {state}]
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
"
        );
    }
    text
}

/// A character whose -1 is `entries`, with `attacks` (state, state type, damage), rehearsed.
fn character(entries: &str, attacks: &[(i32, &str, i32)]) -> CharacterData {
    let states: String = attacks
        .iter()
        .map(|(state, state_type, damage)| attack(*state, state_type, *damage))
        .collect();
    let numbers: Vec<i32> = attacks.iter().map(|(state, ..)| *state).collect();
    let mut character = character_with(
        &format!("{COMMANDS}{entries}"),
        &format!("{states}{STANCES}"),
        &actions(&numbers),
    );
    character.catalog_moves(GAME_WIDTH);
    rehearse_moves(&mut character, GAME_WIDTH);
    character
}

/// The motion ending down-forward with the button, made standing, which hits hard, and the
/// two punches.
fn down_motion_character() -> CharacterData {
    character(
        &format!("{}{PUNCH_ENTRIES}", motion_entry(DOWN_MOTION, "motion_down_x")),
        &[
            (DOWN_MOTION, "S", MOTION_DAMAGE),
            (CROUCHING_PUNCH, "C", PUNCH_DAMAGE),
            (PUNCH, "S", PUNCH_DAMAGE),
        ],
    )
}

/// The motion ending forward with the button, made standing, which hits hard, the shove on
/// forward and the button, and the two punches.
fn forward_motion_character() -> CharacterData {
    character(
        &format!("{}{SHOVE_ENTRY}{PUNCH_ENTRIES}", motion_entry(MOTION, "motion_x")),
        &[
            (MOTION, "S", MOTION_DAMAGE),
            (SHOVE, "S", PUNCH_DAMAGE),
            (CROUCHING_PUNCH, "C", PUNCH_DAMAGE),
            (PUNCH, "S", PUNCH_DAMAGE),
        ],
    )
}

/// The place in the catalog of the move that leads to `state`.
fn move_to(character: &CharacterData, state: i32) -> u16 {
    character
        .moves
        .moves()
        .iter()
        .position(|profile| profile.state == state)
        .expect("a move to the state") as u16
}

/// One tick of the fight with nobody's buttons, the two kept where they stand.
fn tick_near(state: &mut FightState, data: &FightData, computers: &mut ComputerSeats, briefs: &CharacterBriefs) {
    for (root, x) in state.players.roots_mut().iter_mut().zip(STANDING_AT) {
        root.position.x = x;
    }
    state.tick_with(data, [ButtonSet::EMPTY; 2], &mut computers.lent(briefs));
}

/// What the computer's slips came to over a fight against someone who does nothing: for each
/// move a slip was taken for, by its place, how many slips it was taken for and how many of
/// them came out as it before the next decision.
#[derive(Default, Debug)]
struct Slips {
    taken_for: Vec<(u16, u32, u32)>,
}

impl Slips {
    fn of(&self, index: u16) -> (u32, u32) {
        self.taken_for
            .iter()
            .find(|(taken, ..)| *taken == index)
            .map_or((0, 0), |(_, taken, came_out)| (*taken, *came_out))
    }
}

fn slips_in_a_fight(character: CharacterData) -> Slips {
    let fight = Fight {
        first: character,
        ..Fight::new(&attack(PUNCH, "S", PUNCH_DAMAGE), &attack(PUNCH, "S", PUNCH_DAMAGE))
    };
    let data = fight.data().with_ai_levels([LEVEL, PERSON_AI_LEVEL]);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut slips = Slips::default();
    let mut decisions = 0;
    let mut awaited: Option<(u16, i32)> = None;
    for _ in 0..FIGHT_TICKS {
        tick_near(&mut state, &data, &mut computers, &briefs);
        let computer = computers.player(COMPUTER).expect("a computer plays the first side");
        let in_state = state.players.roots()[COMPUTER].state_number();
        if computer.counters.decisions != decisions {
            decisions = computer.counters.decisions;
            awaited = None;
            let note = computer.notes().decision;
            if let (true, Action::Move(index)) = (note.slipped, note.plan.action) {
                let looked_for = fight.first.moves.moves()[index as usize].state;
                match slips.taken_for.iter_mut().find(|(taken, ..)| *taken == index) {
                    Some(entry) => entry.1 += 1,
                    None => slips.taken_for.push((index, 1, 0)),
                }
                awaited = Some((index, looked_for));
            }
        }
        if let Some((index, _)) = awaited.filter(|(_, looked_for)| *looked_for == in_state) {
            if let Some(entry) = slips.taken_for.iter_mut().find(|(taken, ..)| *taken == index) {
                entry.2 += 1;
            }
            awaited = None;
        }
    }
    slips
}

#[test]
fn a_slip_of_a_standing_motion_ending_down_forward_comes_out_as_the_crouching_punch_it_was_weighed_as() {
    let character = down_motion_character();
    let crouching_punch = move_to(&character, CROUCHING_PUNCH);
    let punch = move_to(&character, PUNCH);
    let slips = slips_in_a_fight(character);
    let (taken, came_out) = slips.of(crouching_punch);
    assert!(taken > 0, "its slips are taken for the crouching punch: {slips:?}");
    assert_eq!(came_out, taken, "and each comes out as it: {slips:?}");
    assert_eq!(slips.of(punch).0, 0, "down is held with the button: never the punch");
}

#[test]
fn a_slip_whose_press_makes_another_move_is_taken_for_that_move() {
    let character = forward_motion_character();
    let (shove, punch) = (move_to(&character, SHOVE), move_to(&character, PUNCH));
    let slips = slips_in_a_fight(character);
    assert_eq!(
        slips.of(punch).0,
        0,
        "forward and the button make the shove, read before the punch: {slips:?}"
    );
    let (taken, came_out) = slips.of(shove);
    assert!(taken > 0, "its slips are taken for the shove: {slips:?}");
    assert_eq!(came_out, taken, "and each comes out as it: {slips:?}");
}
