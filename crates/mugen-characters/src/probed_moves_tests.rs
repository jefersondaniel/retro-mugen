//! Moves found by pressing buttons, laid out after a catalog's own, on files written here: a
//! character that reads its buttons through a helper and keeps a motion as steps in explods,
//! the step forward made while the step down is out.

use mugen_commands::{CommandList, InputRecipe, RecipeFrame};
use mugen_expressions::StateType;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

use crate::{
    BodyEdges, DistanceSpan, MoveCatalog, MoveCatalogInput, MoveMeasurements, PressOutcome, PressedFrom, ProbeReport,
    ProbedEntry, ProbedFrom, ProbedMove, RehearsedMove, PROBED_QUIET_TICKS,
};

const COMMANDS: &str = r#"
[Command]
name = "x"
command = x
[Command]
name = "down"
command = D
[Command]
name = "fwd"
command = F
"#;

const STATES: &str = r#"
[Statedef -1]
[State -1, the helper that reads the buttons]
type = Helper
trigger1 = !NumHelper(9005)
id = 9005
stateno = 9005
keyctrl = 1

[State -1, down was pressed]
type = Explod
trigger1 = Helper(9005), command = "down"
anim = 1
id = 9002
removetime = 10

[State -1, forward after down]
type = Explod
trigger1 = NumExplod(9002)
trigger1 = Helper(9005), command = "fwd"
anim = 1
id = 9006
removetime = 10

[State -1, x was pressed]
type = Explod
trigger1 = Helper(9005), command = "x"
anim = 1
id = 9200
removetime = 3

[State -1, a special by the motion and x]
type = ChangeState
value = 1000
triggerall = NumExplod(9006) && NumExplod(9200)
trigger1 = statetype = S
trigger1 = ctrl
trigger2 = movecontact
trigger2 = stateno = [200, 299]

[State -1, x by itself]
type = ChangeState
value = 200
triggerall = command = "x"
trigger1 = statetype = S
trigger1 = ctrl

[Statedef 200]
type = S
[Statedef 1000]
type = S
[Statedef 9005]
type = S
"#;

/// The state the motion leads to, and the place of its entry among the unreached ones.
const SPECIAL: i32 = 1000;
const PLAIN: i32 = 200;
const SPECIAL_ENTRY: u16 = 0;
/// Its way from control, the first, and the way after a hit.
const FROM_CONTROL: u32 = 1;

fn commands() -> CommandList {
    CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE)
}

fn catalog() -> MoveCatalog {
    MoveCatalog::build(&input_with(""))
}

/// What the catalog of these states is built from, with `more` states after them.
fn input_with(more: &str) -> MoveCatalogInput {
    let commands = commands();
    let mut builder = StatesBuilder::new(&commands);
    let mut cursor = StateFileCursor::new(TextFile::parse(&format!("{STATES}{more}")), true);
    while !builder.advance(&mut cursor, usize::MAX).expect("the states compile") {}
    let mut states = builder.finish();
    MoveCatalogInput {
        commands,
        analysis: states.take_move_analysis(),
        actions: Vec::new(),
        scale: 1.0,
        game_width: 320,
        body_height: 60,
        body_edges: Some(BodyEdges { front: 16, back: 15 }),
    }
}

/// Down, then forward with x, at a person's pace, as a rehearsal would have found it.
fn quarter_circle() -> Vec<RecipeFrame> {
    let down = ButtonSet::EMPTY.with(PlayerButton::Down);
    let forward_x = ButtonSet::EMPTY.with(PlayerButton::Right).with(PlayerButton::X);
    vec![
        RecipeFrame { held: down, ticks: 4 },
        RecipeFrame {
            held: forward_x,
            ticks: 3,
        },
    ]
}

fn found() -> ProbedMove {
    let frames = quarter_circle();
    let made = commands().names_true_after(&InputRecipe { frames: frames.clone() });
    ProbedMove {
        state: SPECIAL,
        frames,
        entries: vec![ProbedFrom {
            entry: SPECIAL_ENTRY,
            held_at_the_start: FROM_CONTROL,
            held_when_entered: FROM_CONTROL,
        }],
        commands_made: (made.iter().enumerate())
            .filter(|(_, made)| **made)
            .map(|(name, _)| name as u16)
            .collect(),
    }
}

fn standing() -> PressedFrom {
    PressedFrom {
        state_type: StateType::Standing,
        power: 0,
        state: Some(0),
        between_bodies: Some(DistanceSpan::at(40)),
        between_axes: Some(DistanceSpan::at(72)),
    }
}

#[test]
fn a_found_move_is_laid_out_after_the_files_moves_with_its_entrys_ways() {
    let mut catalog = catalog();
    let files_moves = catalog.moves().len();
    assert!(catalog.moves().iter().all(|profile| profile.state != SPECIAL));
    let unreached = catalog.unreached()[SPECIAL_ENTRY as usize];
    assert_eq!((unreached.profile.state, unreached.profile.frame_count), (SPECIAL, 0));
    catalog.add_probed(&[found()]);
    assert_eq!(catalog.moves().len(), files_moves + 1);
    let index = files_moves as u16;
    let profile = catalog.moves()[files_moves];
    assert_eq!(profile.state, SPECIAL);
    assert_eq!(catalog.frames_of(&profile), &quarter_circle()[..]);
    assert!(catalog.is_found_by_pressing(index) && !catalog.is_found_by_pressing(0));
    // Only the way that held when its state was entered, made standing free: no way after a
    // hit, so it follows nothing; and it is unproven until it comes out.
    let [way] = catalog.ways_of(&profile) else {
        panic!("{:?}", catalog.ways_of(&profile))
    };
    assert!(way.unproven && way.control == Some(true) && !way.after_contact);
    // What the command reader says of declared commands isn't claimed for it.
    assert_eq!(profile.reads_back, 0);
    assert!(profile
        .lead_ins
        .iter()
        .all(|lead_in| !lead_in.straight_on && lead_in.quiet_ticks == PROBED_QUIET_TICKS));
    // The game puts it in the same place as it takes the measurements in.
    let mut taken = self::catalog();
    taken.take_measurements(MoveMeasurements {
        probed: vec![found()],
        probe: Some(ProbeReport::default()),
        ..MoveMeasurements::default()
    });
    assert_eq!(taken.moves()[files_moves], profile);
}

#[test]
fn a_catalog_with_nothing_probed_hashes_as_before() {
    let mut measured = MoveMeasurements::default();
    let nothing_pressed = measured.digest();
    measured.probed = vec![found()];
    assert_eq!(measured.digest(), nothing_pressed, "nothing hashed where no probe ran");
    measured.probed.clear();
    measured.probe = Some(ProbeReport {
        entries: vec![ProbedEntry::PressedNotEntered],
        ..ProbeReport::default()
    });
    assert_ne!(measured.digest(), nothing_pressed, "what a probe found is hashed");
    // A character whose motions are commands lays nothing out for buttons to find.
    let files = MoveCatalog::build(&MoveCatalogInput {
        commands: commands(),
        analysis: Default::default(),
        actions: Vec::new(),
        scale: 1.0,
        game_width: 320,
        body_height: 60,
        body_edges: None,
    });
    assert!(files.unreached().is_empty());
    let mut taken = files.clone();
    taken.take_measurements(MoveMeasurements::default());
    assert_eq!(taken.moves(), files.moves());
}

#[test]
fn a_found_move_has_its_own_entry_above_its_buttons_plain_one() {
    let mut catalog = catalog();
    catalog.add_probed(&[found()]);
    let index = (catalog.moves().len() - 1) as u16;
    let entries = catalog.press_entries_of(index);
    let place_of = |state: i32| {
        (entries.iter())
            .position(|entry| entry.changes_state && entry.destination == Some(state))
            .unwrap_or_else(|| panic!("an entry to {state} in {entries:?}"))
    };
    assert!(place_of(SPECIAL) < place_of(PLAIN), "in the order of the file");
    // The button's own entry, known to pass below a possible one: either may come out.
    assert_eq!(catalog.press_makes(index, &standing()), PressOutcome::CantTell);
    // The plain press, read as before.
    let plain = catalog
        .moves()
        .iter()
        .position(|profile| profile.state == PLAIN)
        .unwrap() as u16;
    assert_ne!(catalog.press_makes(plain, &standing()), PressOutcome::ThisMove);
}

#[test]
fn a_found_entry_is_only_ever_possible() {
    let mut catalog = catalog();
    let files_moves = catalog.moves().len();
    let mut measured = MoveMeasurements {
        probed: vec![found()],
        probe: Some(ProbeReport::default()),
        ..MoveMeasurements::default()
    };
    // It came out where it was rehearsed: that proves its move's ways, not its entry.
    measured.moves = vec![RehearsedMove::CameOut; files_moves + 1];
    catalog.take_measurements(measured);
    let index = files_moves as u16;
    let own = (catalog.press_entries_of(index).iter())
        .find(|entry| entry.destination == Some(SPECIAL))
        .copied()
        .expect("its own entry");
    assert_eq!(own.ways_of_move, None);
    assert!(catalog.ways_of_entry(&own).iter().all(|way| way.unproven));
    assert!(catalog
        .ways_of(&catalog.moves()[files_moves])
        .iter()
        .all(|way| !way.unproven));
    assert_ne!(catalog.press_makes(index, &standing()), PressOutcome::ThisMove);
    assert!(!matches!(
        catalog.press_makes(index, &standing()),
        PressOutcome::AnotherMove { .. }
    ));
}

#[test]
fn a_move_found_after_presses_that_share_their_entries_of_minus_two_reads_as_with_its_own() {
    // What -2 sets on the button and as time goes, which every press meets, and which a press of
    // the button meets more of.
    let minus_two = "[Statedef -2]\n\
        [State -2, power]\ntype = PowerAdd\nvalue = 500\ntrigger1 = time > 3\n\
        [State -2, no control on the button]\ntype = CtrlSet\nvalue = 0\ntrigger1 = command = \"x\"\n";
    let input = input_with(minus_two);
    let mut shared = MoveCatalog::build(&input);
    let mut apart = MoveCatalog::build_with_runs_of_their_own(&input);
    let files_moves = shared.moves().len();
    for catalog in [&mut shared, &mut apart] {
        catalog.add_probed(&[found()]);
        assert_eq!(catalog.moves().len(), files_moves + 1, "the motion is found");
    }
    let found_press = shared.presses[files_moves];
    assert!(found_press.before_minus_one > 0, "the found move's press meets -2");
    assert!(crate::press_entries_tests::readings_agree(&shared, &apart) > 100);
}
