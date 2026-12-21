//! Fixtures of a punch whose command is gated, through a variable, on two people
//! playing, written three ways, and the plain punch beside them. The computer plays each at the
//! hardest level against someone who does nothing, and what it pressed for the punch and how
//! often the punch came out are counted. The characters are written here.
//!
//! Such a punch is shut to the computer, whichever way the gate is written: `AILevel` of
//! a player the computer plays is not zero. Its rehearsal, a fight two people play, saw it come
//! out; the verdict of each way in the fight it is played in keeps the computer from
//! pressing for it. The controls beside them: two ways into the punch of which one is shut, a
//! flag set once by who plays while the enemy's controller changes after it, either way, and two
//! computers playing the gated punch against each other.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{rehearse_moves, CharacterBriefs, ComputerSeats, Policy};
use mugen_characters::CharacterData;
use mugen_expressions::cell;
use mugen_fight::{FightState, HIGHEST_AI_LEVEL, PERSON_AI_LEVEL};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

use synthetic_fight::{character_with, Fight, GAME_WIDTH};

const ROUND_TIME: i32 = 99;
const SEED: i32 = 186;
/// As long as each fixture was first played when it was reported.
const FIGHT_TICKS: usize = 3000;
const COMPUTER: usize = 0;
/// Where the two stand: near enough for the punch, which nobody walks out of.
const STANDING_AT: [f64; 2] = [-25.0, 25.0];
const PUNCH: i32 = 200;

/// Someone who does nothing of their own.
const STANDS: &str = "\
[Statedef -1]
[State -1, nothing]
type = Null
trigger1 = 0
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
";

/// The punch's entry, read with whatever gate `also` adds to it.
fn punch_entry(also: &str) -> String {
    format!(
        "\
[Statedef -1]
[State -1, punch]
type = ChangeState
value = {PUNCH}
triggerall = command = \"x\"
{also}trigger1 = statetype = S
trigger1 = ctrl
"
    )
}

/// The punch: it hits on its first tick, for little enough that nobody is knocked out within
/// the fight played, and is over in sixteen.
const PUNCH_STATE: &str = "\
[Statedef 200]
type = S
movetype = A
physics = S
ctrl = 0
anim = 200
[State 200, hit]
type = HitDef
trigger1 = Time = 0
attr = S, NA
damage = 10
guardflag = MA
pausetime = 0,0
ground.hittime = 5
[State 200, end]
type = ChangeState
trigger1 = Time = 16
value = 0
ctrl = 1
";

/// A body, and the punch's arm reaching forward on its fifth tick for three.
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
";

/// The question the gate asks: whether two people play.
const BETWEEN_PEOPLE: &str = "!AILevel && !(enemy, AILevel)";

/// The variable cleared on every tick, then set when two people play.
fn cleared_then_set() -> String {
    format!(
        "\
[Statedef -2]
[State -2, cleared]
type = VarSet
trigger1 = 1
v = 10
value = 0
[State -2, between people]
type = VarSet
trigger1 = {BETWEEN_PEOPLE}
v = 10
value = 1
"
    )
}

/// The variable set when two people play, and never cleared.
fn set_once() -> String {
    format!(
        "\
[Statedef -2]
[State -2, between people]
type = VarSet
trigger1 = {BETWEEN_PEOPLE}
v = 10
value = 1
"
    )
}

/// The variable given the question's answer on every tick, in its `value`.
fn value_holds_the_question() -> String {
    format!(
        "\
[Statedef -2]
[State -2, between people]
type = VarSet
trigger1 = 1
v = 10
value = {BETWEEN_PEOPLE}
"
    )
}

/// What a character's punch came to in a fight of the computer against someone idle.
#[derive(Clone, Copy, Debug, Default)]
struct PunchesSeen {
    /// The times the computer's hands began to hold the punch's button, `x`.
    presses: u32,
    /// The times they began to hold `y`, the other way's button, in the fixture with two.
    other_presses: u32,
    /// The times its player entered the punch's state.
    punches: u32,
}

/// A character with the punch, gated by `gate` read in its -1 state and `negative_two` among its
/// states, rehearsed as a game rehearses it.
fn character(negative_two: &str, gate: &str) -> CharacterData {
    character_entered_by(negative_two, &punch_entry(gate))
}

/// A character with the punch, entered by `entries`, its -1 state, and `negative_two` among its
/// states, rehearsed as a game rehearses it.
fn character_entered_by(negative_two: &str, entries: &str) -> CharacterData {
    let mut character = character_with(
        &format!("{COMMANDS}{entries}"),
        &format!("{negative_two}{PUNCH_STATE}"),
        ACTIONS,
    );
    character.catalog_moves(GAME_WIDTH);
    rehearse_moves(&mut character, GAME_WIDTH);
    character
}

/// Who plays each side, and from which tick the enemy of the first is played otherwise: its
/// controller changed, as training's menu changes the dummy's.
#[derive(Clone, Copy)]
struct Players {
    levels: [i32; 2],
    enemy_becomes: Option<(usize, i32)>,
}

const COMPUTER_AGAINST_A_PERSON: Players = Players {
    levels: [HIGHEST_AI_LEVEL, PERSON_AI_LEVEL],
    enemy_becomes: None,
};

/// The computer at the hardest level playing `character` against someone idle.
fn punches_seen(name: &str, character: CharacterData) -> PunchesSeen {
    fought(name, character, None, COMPUTER_AGAINST_A_PERSON)[COMPUTER]
}

/// What each side's punch came to, `first` played against `second` (someone idle where none),
/// by `players`.
fn fought(name: &str, first: CharacterData, second: Option<CharacterData>, players: Players) -> [PunchesSeen; 2] {
    let mut fight = Fight {
        first,
        ..Fight::new(STANDS, STANDS)
    };
    if let Some(second) = second {
        fight.second = second;
    }
    let data = fight.data().with_ai_levels(players.levels);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut seen = [PunchesSeen::default(), PunchesSeen::default()];
    let mut held_before = [ButtonSet::EMPTY; 2];
    let mut state_before = [0, 1].map(|side| state.players.roots()[side].state_number());
    for tick in 0..FIGHT_TICKS {
        for (root, x) in state.players.roots_mut().iter_mut().zip(STANDING_AT) {
            root.position.x = x;
            if let Some((from, level)) = players.enemy_becomes {
                if tick >= from && root.side != COMPUTER {
                    root.cells[cell::COMPUTER_LEVEL] = level;
                }
            }
        }
        state.tick_with(&data, [ButtonSet::EMPTY; 2], &mut computers.lent(&briefs));
        for side in [0, 1] {
            let held = state.input.players[side].held;
            let began = |button| held.contains(button) && !held_before[side].contains(button);
            seen[side].presses += began(PlayerButton::X) as u32;
            seen[side].other_presses += began(PlayerButton::Y) as u32;
            held_before[side] = held;
            let now = state.players.roots()[side].state_number();
            seen[side].punches += (now == PUNCH && state_before[side] != PUNCH) as u32;
            state_before[side] = now;
        }
    }
    eprintln!("{name}: {seen:?}");
    seen
}

#[test]
fn the_plain_punch_is_pressed_for_and_comes_out() {
    let seen = punches_seen("plain", character("", ""));
    assert!(seen.presses > 0, "{seen:?}");
    assert_eq!(seen.punches, seen.presses, "every press comes out");
}

/// Each way of gating the punch on a variable: the computer never presses for it, and it never
/// comes out. Before each way had its verdict in the fight, it pressed for it 3, 5 and 5 times
/// here (the fixtures as first reported counted 7, 9 and 9).
#[test]
fn a_punch_gated_through_a_variable_on_two_people_playing_never_comes_out() {
    let gate = "triggerall = var(10)\n";
    let fixtures = [
        ("cleared then set", cleared_then_set()),
        ("set once", set_once()),
        ("the value holds the question", value_holds_the_question()),
    ];
    for (name, negative_two) in fixtures {
        let seen = punches_seen(name, character(&negative_two, gate));
        assert_eq!(seen.presses, 0, "{name}: {seen:?}");
        assert_eq!(seen.punches, 0, "{name}: {seen:?}");
    }
}

/// Two ways into the punch, `x` shut to the computer and `y` open to it: `y` is pressed and
/// comes out, `x` never is.
#[test]
fn of_two_ways_into_one_move_only_the_one_open_to_the_computer_is_pressed() {
    let entries = format!(
        "\
[Statedef -1]
[State -1, between people]
type = ChangeState
value = {PUNCH}
triggerall = command = \"x\"
triggerall = {BETWEEN_PEOPLE}
trigger1 = statetype = S
trigger1 = ctrl
[State -1, anyone]
type = ChangeState
value = {PUNCH}
triggerall = command = \"y\"
trigger1 = statetype = S
trigger1 = ctrl
"
    );
    let seen = punches_seen("two ways", character_entered_by("", &entries));
    assert_eq!(seen.presses, 0, "{seen:?}");
    assert!(seen.other_presses > 0, "{seen:?}");
    assert_eq!(seen.punches, seen.other_presses, "{seen:?}");
}

/// The flag a person facing it sets, and keeps: what the fight wrote is what is read, whoever
/// plays the enemy after.
fn set_while_a_person_is_faced() -> String {
    "\
[Statedef -2]
[State -2, a person is faced]
type = VarSet
trigger1 = !(enemy, AILevel)
v = 10
value = 1
"
    .to_string()
}

/// The tick from which the enemy's controller is changed: after the flag was set, or could
/// have been, and early enough for the punch to be pressed for many times after.
const CONTROLLER_CHANGED_AT: usize = FIGHT_TICKS / 4;

#[test]
fn a_flag_set_before_the_controller_changed_is_read_as_it_holds() {
    let gate = "triggerall = var(10)\n";
    // Set while a person was faced, and kept after the computer plays the enemy.
    let kept = Players {
        levels: [HIGHEST_AI_LEVEL, PERSON_AI_LEVEL],
        enemy_becomes: Some((CONTROLLER_CHANGED_AT, HIGHEST_AI_LEVEL)),
    };
    let [seen, _] = fought("kept", character(&set_while_a_person_is_faced(), gate), None, kept);
    assert!(seen.presses > 0, "{seen:?}");
    assert_eq!(seen.punches, seen.presses, "{seen:?}");
    // Never set while the computer played the enemy, and set once a person does: pressed for
    // from then, and not before.
    let before = Players {
        levels: [HIGHEST_AI_LEVEL, HIGHEST_AI_LEVEL],
        enemy_becomes: None,
    };
    let character = || character(&set_while_a_person_is_faced(), gate);
    let [unset, _] = fought("unset", character(), None, Players { ..before });
    assert_eq!((unset.presses, unset.punches), (0, 0), "{unset:?}");
    let set_later = Players {
        enemy_becomes: Some((CONTROLLER_CHANGED_AT, PERSON_AI_LEVEL)),
        ..before
    };
    let [later, _] = fought("set later", character(), None, set_later);
    assert!(later.presses > 0, "{later:?}");
    assert_eq!(later.punches, later.presses, "{later:?}");
}

/// Both seats computers, each with the punch shut to the computer: neither presses for it.
#[test]
fn two_computers_never_press_for_what_is_shut_to_both() {
    let both = Players {
        levels: [HIGHEST_AI_LEVEL, HIGHEST_AI_LEVEL],
        enemy_becomes: None,
    };
    let gate = "triggerall = var(10)\n";
    let first = character(&cleared_then_set(), gate);
    let second = character(&cleared_then_set(), gate);
    let seen = fought("both computers", first, Some(second), both);
    for side in seen {
        assert_eq!((side.presses, side.punches), (0, 0), "{side:?}");
    }
}
