//! A rehearsal presses buttons for the moves of a character that reads its motions through a
//! helper of its own and keeps each step as an explod: the quarter circle the files spell that
//! way is found, from both sides, and rehearsed as a move; what the button alone makes isn't;
//! what one side only makes is kept out; steps kept for less than a person's pace make nothing;
//! a probe out of allowance says what it didn't press; a character that reads its motions as
//! commands isn't probed. What is found is the same however the rehearsal is cut into runs, and
//! the computer makes the special the probe found. A reader whose state is numbered past what
//! a float keeps whole stays in its state, so the second player still makes the special after
//! a jump. The characters are written here.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{rehearse_moves, CharacterBriefs, ComputerSeats, Policy, Rehearsal, PROBE_PLAYER_TICKS};
use mugen_characters::{CharacterData, MoveMeasurements, MoveRole, ProbedEntry, RehearsedMove};
use mugen_commands::RecipeFrame;
use mugen_fight::{FightState, HIGHEST_AI_LEVEL, PERSON_AI_LEVEL};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

use synthetic_fight::{character_with, Fight, GAME_WIDTH};

/// A body standing; a punch; a special that reaches across the distance two players start
/// at, for these characters walk nowhere; a blank for the explods and helpers.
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
 Clsn1[0] = 10, -40, 40, -30
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 3
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 1000]
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 5
Clsn1: 1
 Clsn1[0] = 10, -50, 170, -20
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, 6
Clsn2: 1
 Clsn2[0] = -10, -60, 10, 0
0,0, 0,0, -1
[Begin Action 9999]
0,0, 0,0, -1
";

/// The buttons and directions, each by itself, as the reader helper hears them.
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
name = \"down\"
command = D
time = 1
[Command]
name = \"fwd\"
command = F
time = 1
[Command]
name = \"back\"
command = B
time = 1
[Command]
name = \"dfwd\"
command = DF
time = 1
[Command]
name = \"dback\"
command = DB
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

/// Each step of a quarter circle as the reader hears it, kept as an explod made while the one
/// before is out, forward and back as the reader faces; and each button, kept a moment.
const BUFFERS: &str = "\
[State -1, down]
type = Explod
triggerall = !IsHelper && NumHelper(9005)
trigger1 = Helper(9005), command = \"down\"
anim = 9999
id = 9002
removetime = 10
[State -1, then down and forward as the reader faces]
type = Explod
triggerall = !IsHelper && NumHelper(9005)
trigger1 = NumExplod(9002)
trigger1 = Helper(9005), command = \"dfwd\"
anim = 9999
id = 9003
removetime = 10
[State -1, then forward as the reader faces]
type = Explod
triggerall = !IsHelper && NumHelper(9005)
trigger1 = NumExplod(9003)
trigger1 = Helper(9005), command = \"fwd\"
anim = 9999
id = 9006
removetime = 10
[State -1, then down and back as the reader faces]
type = Explod
triggerall = !IsHelper && NumHelper(9005)
trigger1 = NumExplod(9002)
trigger1 = Helper(9005), command = \"dback\"
anim = 9999
id = 9013
removetime = 10
[State -1, then back as the reader faces]
type = Explod
triggerall = !IsHelper && NumHelper(9005)
trigger1 = NumExplod(9013)
trigger1 = Helper(9005), command = \"back\"
anim = 9999
id = 9016
removetime = 10
[State -1, x]
type = Explod
triggerall = !IsHelper && NumHelper(9005)
trigger1 = Helper(9005), command = \"x\"
anim = 9999
id = 9200
removetime = 3
[State -1, y]
type = Explod
triggerall = !IsHelper && NumHelper(9005)
trigger1 = Helper(9005), command = \"y\"
anim = 9999
id = 9201
removetime = 3
";

/// The special: a quarter circle forward and x, its last step read from the buffer of the
/// side the player faces.
const SPECIAL_ENTRY: &str = "\
[State -1, the special]
type = ChangeState
value = 1000
triggerall = !IsHelper
triggerall = NumExplod(9200)
triggerall = NumExplod(9003) || NumExplod(9013)
trigger1 = ifelse(facing = 1, NumExplod(9006), NumExplod(9016))
trigger1 = statetype = S
trigger1 = ctrl
";

/// What x by itself makes, read from its buffer in a way nothing reads.
const BUTTON_ALONE_ENTRY: &str = "\
[State -1, by x alone]
type = ChangeState
value = 1100
triggerall = !IsHelper
trigger1 = ifelse(facing = 1, NumExplod(9200), NumExplod(9200))
trigger1 = statetype = S
trigger1 = ctrl
";

/// A quarter circle and y read from one buffer only: forward as the reader faces, which is
/// forward for its player only on the side the reader was made on.
const ONE_SIDE_ENTRY: &str = "\
[State -1, one side]
type = ChangeState
value = 1200
triggerall = !IsHelper
triggerall = NumExplod(9201)
trigger1 = NumExplod(9006)
trigger1 = statetype = S
trigger1 = ctrl
";

const PUNCH_ENTRY: &str = "\
[State -1, punch]
type = ChangeState
value = 200
triggerall = !IsHelper
triggerall = command = \"x\"
trigger1 = statetype = S
trigger1 = ctrl
";

/// The reader, made once, never turning; a crowd of helpers that do nothing, for a character
/// that keeps many; the states.
const READER: &str = "\
[Statedef -2]
[State -2, the reader]
type = Helper
trigger1 = !IsHelper && !NumHelper(9005)
id = 9005
stateno = 9005
keyctrl = 1
facing = 1
";

const CROWD: &str = "\
[State -2, a crowd]
type = Helper
trigger1 = !IsHelper && NumHelper(9100) < 40
id = 9100
stateno = 9100
";

const STATES: &str = "\
[Statedef 9005]
type = S
physics = N
anim = 9999
ctrl = 0
[State 9005, stay]
type = Null
trigger1 = 0
[Statedef 9100]
type = S
physics = N
anim = 9999
ctrl = 0
[State 9100, stay]
type = Null
trigger1 = 0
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
damage = 30
guardflag = MA
pausetime = 0,0
ground.hittime = 5
[State 200, end]
type = ChangeState
trigger1 = Time = 14
value = 0
ctrl = 1
[Statedef 1000]
type = S
movetype = A
physics = S
ctrl = 0
anim = 1000
[State 1000, hit]
type = HitDef
trigger1 = Time = 0
attr = S, SA
damage = 120
guardflag = MA
pausetime = 0,0
ground.hittime = 10
[State 1000, end]
type = ChangeState
trigger1 = Time = 22
value = 0
ctrl = 1
[Statedef 1100]
type = S
movetype = A
physics = S
ctrl = 0
anim = 200
[State 1100, hit]
type = HitDef
trigger1 = Time = 0
attr = S, SA
damage = 40
guardflag = MA
pausetime = 0,0
ground.hittime = 5
[State 1100, end]
type = ChangeState
trigger1 = Time = 14
value = 0
ctrl = 1
[Statedef 1200]
type = S
movetype = A
physics = S
ctrl = 0
anim = 1000
[State 1200, hit]
type = HitDef
trigger1 = Time = 0
attr = S, SA
damage = 60
guardflag = MA
pausetime = 0,0
ground.hittime = 5
[State 1200, end]
type = ChangeState
trigger1 = Time = 22
value = 0
ctrl = 1
";

const SPECIAL: i32 = 1000;
const BY_X_ALONE: i32 = 1100;
const ONE_SIDE: i32 = 1200;

/// A character whose -1 is `entries` after the buffers, its catalog made from its files.
fn character_of(entries: &[&str], buffers: &str, negative_states: &[&str]) -> CharacterData {
    let commands = format!("{COMMANDS}{buffers}{}", entries.concat());
    let states = format!("{}{STATES}", negative_states.concat());
    let mut character = character_with(&commands, &states, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    character
}

fn reader_of(entries: &[&str]) -> CharacterData {
    character_of(entries, BUFFERS, &[READER])
}

fn rehearsed(mut character: CharacterData) -> CharacterData {
    rehearse_moves(&mut character, GAME_WIDTH);
    character
}

/// What became of the unreached entry to `state`.
fn outcome_of(character: &CharacterData, state: i32) -> ProbedEntry {
    let catalog = &character.moves;
    let place = (catalog.unreached().iter())
        .position(|entry| entry.profile.state == state)
        .unwrap_or_else(|| panic!("an unreached entry to {state}"));
    let report = catalog.measurements().probe.as_ref().expect("a probe ran");
    report.entries[place]
}

/// The moves found by pressing buttons that lead to `state`, by their places.
fn found_to(character: &CharacterData, state: i32) -> Vec<u16> {
    let catalog = &character.moves;
    (0..catalog.moves().len() as u16)
        .filter(|index| catalog.is_found_by_pressing(*index) && catalog.moves()[*index as usize].state == state)
        .collect()
}

/// Down, down and forward, then forward with `button`, four ticks a direction and three on the
/// buttons: what a person presses.
fn quarter_circle_with(button: PlayerButton) -> Vec<RecipeFrame> {
    let down = ButtonSet::EMPTY.with(PlayerButton::Down);
    let forward = ButtonSet::EMPTY.with(PlayerButton::Right);
    vec![
        RecipeFrame { held: down, ticks: 4 },
        RecipeFrame {
            held: down.union(forward),
            ticks: 4,
        },
        RecipeFrame {
            held: forward.with(button),
            ticks: 3,
        },
    ]
}

#[test]
fn a_quarter_circle_kept_in_explods_is_found_and_rehearsed_as_a_move() {
    let files = reader_of(&[SPECIAL_ENTRY, PUNCH_ENTRY]);
    assert!(
        files.moves.moves().iter().all(|profile| profile.state != SPECIAL),
        "no buttons read for it"
    );
    let character = rehearsed(files);
    assert_eq!(outcome_of(&character, SPECIAL), ProbedEntry::Found);
    let [index] = found_to(&character, SPECIAL)[..] else {
        panic!("{:?}", character.moves.measurements().probed)
    };
    let catalog = &character.moves;
    let profile = catalog.moves()[index as usize];
    assert_eq!(catalog.frames_of(&profile), &quarter_circle_with(PlayerButton::X)[..]);
    assert_eq!(profile.role, MoveRole::Special);
    // Rehearsed by itself, as a move: it came out, its way is proven and its attack measured.
    assert_eq!(catalog.measurements().outcome_of(index), RehearsedMove::CameOut);
    assert!(catalog.ways_of(&profile).iter().all(|way| !way.unproven));
    let attack = catalog.attack_of(&profile).expect("it hits");
    assert!(attack.known.startup && attack.known.reach);
    let report = catalog.measurements().probe.as_ref().unwrap();
    assert!(report.player_ticks <= PROBE_PLAYER_TICKS && report.runs_pressed == report.runs);
}

#[test]
fn what_the_button_alone_enters_is_no_found_move() {
    let character = rehearsed(reader_of(&[SPECIAL_ENTRY, BUTTON_ALONE_ENTRY, PUNCH_ENTRY]));
    assert_eq!(outcome_of(&character, BY_X_ALONE), ProbedEntry::EnteredByAControl);
    assert!(found_to(&character, BY_X_ALONE).is_empty());
    // The motion with the button still finds its own.
    assert_eq!(found_to(&character, SPECIAL).len(), 1);
}

#[test]
fn a_motion_that_enters_from_one_side_only_is_kept_out() {
    let character = rehearsed(reader_of(&[SPECIAL_ENTRY, ONE_SIDE_ENTRY, PUNCH_ENTRY]));
    assert_eq!(outcome_of(&character, ONE_SIDE), ProbedEntry::OneSideOnly);
    assert!(found_to(&character, ONE_SIDE).is_empty());
    assert_eq!(found_to(&character, SPECIAL).len(), 1);
}

#[test]
fn steps_kept_for_fewer_ticks_than_the_pace_find_nothing() {
    // A step that lasts three ticks is gone before the next direction, held for four.
    let quick = BUFFERS.replace("removetime = 10", "removetime = 3");
    let character = rehearsed(character_of(&[SPECIAL_ENTRY, PUNCH_ENTRY], &quick, &[READER]));
    assert_eq!(outcome_of(&character, SPECIAL), ProbedEntry::PressedNotEntered);
    assert!(character.moves.measurements().probed.is_empty());
}

/// More buttons read by themselves, each pressed alone and with forward and back before any
/// motion is: they put the special's presses past what a crowded character's allowance reaches.
const MORE_BUTTONS: &str = "\
[Command]
name = \"a\"
command = a
time = 1
[Command]
name = \"b\"
command = b
time = 1
[Command]
name = \"c\"
command = c
time = 1
[Command]
name = \"z\"
command = z
time = 1
";

#[test]
fn a_probe_out_of_allowance_says_what_it_didnt_press() {
    let commands = format!("{MORE_BUTTONS}{COMMANDS}{BUFFERS}{SPECIAL_ENTRY}{PUNCH_ENTRY}");
    let mut crowded = character_with(&commands, &format!("{READER}{CROWD}{STATES}"), ACTIONS);
    crowded.catalog_moves(GAME_WIDTH);
    let character = rehearsed(crowded);
    let report = character.moves.measurements().probe.clone().expect("a probe ran");
    assert!(report.runs_pressed < report.runs, "{report:?}");
    assert!(report.player_ticks >= PROBE_PLAYER_TICKS);
    // What wasn't got to is said, never found.
    let outcome = outcome_of(&character, SPECIAL);
    assert!(
        matches!(outcome, ProbedEntry::NotGotTo | ProbedEntry::Unverified),
        "{outcome:?}"
    );
    assert!(found_to(&character, SPECIAL).is_empty());
}

#[test]
fn a_character_that_reads_its_motions_as_commands_isnt_probed() {
    let motion = "\
[Command]
name = \"QCF_x\"
command = ~D, DF, F, x
time = 15
";
    let entry = "\
[State -1, the special]
type = ChangeState
value = 1000
triggerall = command = \"QCF_x\"
trigger1 = statetype = S
trigger1 = ctrl
";
    let commands = format!("{motion}{COMMANDS}{entry}{PUNCH_ENTRY}");
    let mut character = character_with(&commands, STATES, ACTIONS);
    character.catalog_moves(GAME_WIDTH);
    assert!(character.moves.unreached().is_empty());
    let digest = character.moves.digest();
    let character = rehearsed(character);
    assert!(character.moves.measurements().probe.is_none());
    assert!((0..character.moves.moves().len() as u16).all(|index| !character.moves.is_found_by_pressing(index)));
    assert_ne!(character.moves.digest(), digest, "measured all the same");
}

#[test]
fn a_probe_finds_the_same_however_the_rehearsal_is_cut_into_runs() {
    let character = reader_of(&[SPECIAL_ENTRY, ONE_SIDE_ENTRY, PUNCH_ENTRY]);
    let digest_in_runs_of = |slice: u32| {
        let mut rehearsal = Rehearsal::new(&character, GAME_WIDTH);
        while !rehearsal.advance(&character, slice) {}
        rehearsal.into_measurements()
    };
    let whole = digest_in_runs_of(u32::MAX);
    assert!(!whole.probed.is_empty());
    for slice in [1, 7, 64] {
        assert_eq!(digest_in_runs_of(slice), whole, "in runs of {slice}");
    }
}

/// How long the computer is given to make its special.
const FIGHT_TICKS: usize = 1_500;
const SEED: i32 = 7;
const ROUND_TIME: i32 = 99;

/// How many times the computer at the hardest level, playing `character`, makes the special
/// against a person who holds nothing.
fn specials_made_by(character: CharacterData) -> usize {
    let fight = Fight {
        first: character,
        ..Fight::new(STATES, STATES)
    };
    let data = fight.data().with_ai_levels([HIGHEST_AI_LEVEL, PERSON_AI_LEVEL]);
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut specials = 0;
    let mut last = 0;
    for _ in 0..FIGHT_TICKS {
        state.tick_with(&data, [ButtonSet::EMPTY; 2], &mut computers.lent(&briefs));
        let now = state.players.roots()[0].state_number();
        specials += (now == SPECIAL && last != SPECIAL) as usize;
        last = now;
    }
    specials
}

#[test]
fn the_computer_makes_a_special_its_probe_found() {
    let files = reader_of(&[SPECIAL_ENTRY, PUNCH_ENTRY]);
    let mut rehearsal = Rehearsal::new(&files, GAME_WIDTH);
    while !rehearsal.advance(&files, u32::MAX) {}
    let measured = rehearsal.into_measurements();
    let mut character = reader_of(&[SPECIAL_ENTRY, PUNCH_ENTRY]);
    character.moves.take_measurements(measured.clone());
    assert_eq!(found_to(&character, SPECIAL).len(), 1);
    assert!(specials_made_by(character) > 0, "the computer never made the special");
    // Measured the same, without what the probe found: the special is no move of its own.
    let mut without = files;
    without.moves.take_measurements(MoveMeasurements {
        probed: Vec::new(),
        probe: None,
        ..measured
    });
    assert_eq!(specials_made_by(without), 0);
}

/// What a reader that turns with nothing is numbered in shared input systems: past what a
/// float keeps whole (2^24), where a float would read it as 90000008.
const FAR_READER_STATE: &str = "90000005";
const READER_STATE: &str = "9005";

/// A jump that stays on the ground, turning to the opponent as it starts, as the common states'
/// jump does.
const HOP: &str = "\
[Statedef 40]
type = S
physics = S
ctrl = 0
facep2 = 1
[State 40, back]
type = ChangeState
trigger1 = Time = 3
value = 0
ctrl = 1
";

/// A reader made facing right whichever way its player faces, still in its own state, which
/// gives it no control: right is its forward from either side.
const READER_FACING_RIGHT: &str = "\
[Statedef -2]
[State -2, the reader]
type = Helper
trigger1 = !IsHelper && !NumHelper(9005)
id = 9005
stateno = 9005
keyctrl = 1
facing = ifelse(facing = 1, 1, -1)
";

/// The special read as the shared systems read it: the quarter circle to the right when its
/// player faces right, to the left when it faces left.
const SPECIAL_BY_SIDE_ENTRY: &str = "\
[State -1, the special]
type = ChangeState
value = 1000
triggerall = !IsHelper
triggerall = NumExplod(9200)
trigger1 = ifelse(facing = 1, NumExplod(9006), NumExplod(9016))
trigger1 = statetype = S
trigger1 = ctrl
";

/// How long nothing is held before and between presses, for the round to start and a hop to end.
const QUIET_TICKS: usize = 20;
const HOP_TICKS: usize = 4;

/// Whether the second player, played by a person, makes the special after a hop, with its
/// reader numbered `reader_state`.
fn second_player_makes_the_special_after_a_hop(reader_state: &str) -> bool {
    let numbered = |text: &str| text.replace(READER_STATE, reader_state);
    let commands = numbered(&format!("{COMMANDS}{BUFFERS}{SPECIAL_BY_SIDE_ENTRY}{PUNCH_ENTRY}"));
    let states = numbered(&format!("{READER_FACING_RIGHT}{HOP}{STATES}"));
    let character = || character_with(&commands, &states, ACTIONS);
    let fight = Fight {
        first: character(),
        second: character(),
        ..Fight::new(STATES, STATES)
    };
    let data = fight.data();
    let mut state = FightState::new(data, Random::new(SEED), ROUND_TIME);
    let (down, left, up) = (PlayerButton::Down, PlayerButton::Left, PlayerButton::Up);
    let held = |buttons: &[PlayerButton]| buttons.iter().fold(ButtonSet::EMPTY, |set, button| set.with(*button));
    // Facing left, its forward is left: down, down and forward, forward with x.
    let mut script: Vec<ButtonSet> = Vec::new();
    script.extend(std::iter::repeat_n(ButtonSet::EMPTY, QUIET_TICKS));
    script.extend(std::iter::repeat_n(held(&[up]), HOP_TICKS));
    script.extend(std::iter::repeat_n(ButtonSet::EMPTY, QUIET_TICKS));
    script.extend(std::iter::repeat_n(held(&[down]), 4));
    script.extend(std::iter::repeat_n(held(&[down, left]), 4));
    script.extend(std::iter::repeat_n(held(&[left, PlayerButton::X]), 3));
    script.extend(std::iter::repeat_n(ButtonSet::EMPTY, QUIET_TICKS));
    script.iter().any(|second| {
        state.tick(&data, [ButtonSet::EMPTY, *second]);
        state.players.roots()[1].state_number() == SPECIAL
    })
}

#[test]
fn a_reader_numbered_past_what_a_float_keeps_whole_reads_the_second_player_after_a_jump() {
    assert!(second_player_makes_the_special_after_a_hop(READER_STATE));
    assert!(second_player_makes_the_special_after_a_hop(FAR_READER_STATE));
}
