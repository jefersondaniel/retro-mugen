//! What a press is read to come out as, on command files written here: the first entry of -1
//! whose conditions hold, as far as they are read.

use mugen_commands::CommandList;
use mugen_expressions::StateType;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

use crate::{
    BodyEdges, DistanceSpan, MoveCatalog, MoveCatalogInput, PressOutcome, PressSlice, PressedFrom, StanceAtTheButton,
};

const COMMANDS: &str = r#"
[Command]
name = "QCF_x"
command = ~D, DF, F, x
[Command]
name = "x"
command = x
[Command]
name = "holddown"
command = /$D
[Command]
name = "down_x"
command = /D, x
[Command]
name = "down_down_x"
command = D, D, x
[Command]
name = "up_forward_x"
command = U, F, x
[Command]
name = "forward_x"
command = $F, x
time = 3
[Command]
name = "forward_down_x"
command = ~F, D, DF, x
"#;

/// The states the entries of these tests lead to: each one standing that does nothing.
const STATES: &str = r#"
[Statedef 200]
type = S
[Statedef 210]
type = S
[Statedef 250]
type = S
[Statedef 300]
type = S
[Statedef 400]
type = C
[Statedef 410]
type = C
[Statedef 800]
type = S
[Statedef 1000]
type = S
"#;

/// How far a body reaches from its axis in these tests, in game units.
const FRONT: i32 = 16;
const BACK: i32 = 15;

/// The catalog of a character whose -1 is `entries`.
fn catalog_of(entries: &str) -> MoveCatalog {
    MoveCatalog::build(&input_of(entries))
}

/// What the catalog of a character whose -1 is `entries` is built from.
fn input_of(entries: &str) -> MoveCatalogInput {
    let commands = CommandList::from_text(&TextFile::parse(COMMANDS), mugen_text::NO_LANGUAGE);
    let mut builder = StatesBuilder::new(&commands);
    let text = format!("[Statedef -1]\n{entries}{STATES}");
    let mut cursor = StateFileCursor::new(TextFile::parse(&text), true);
    while !builder.advance(&mut cursor, usize::MAX).expect("the states compile") {}
    let mut states = builder.finish();
    MoveCatalogInput {
        commands,
        analysis: states.take_move_analysis(),
        actions: Vec::new(),
        scale: 1.0,
        game_width: 320,
        body_height: 60,
        body_edges: Some(BodyEdges {
            front: FRONT,
            back: BACK,
        }),
    }
}

/// An entry that leads to `state` on `command`, asking `conditions` besides, one per line.
fn entry(state: i32, command: &str, conditions: &[&str]) -> String {
    let mut text =
        format!("[State -1, to {state}]\ntype = ChangeState\nvalue = {state}\ntriggerall = command = \"{command}\"\n");
    for condition in conditions {
        text += &format!("trigger1 = {condition}\n");
    }
    if conditions.is_empty() {
        text += "trigger1 = 1\n";
    }
    text
}

/// The move of `catalog` that leads to `state`, by its place.
fn move_to(catalog: &MoveCatalog, state: i32) -> u16 {
    catalog
        .moves()
        .iter()
        .position(|profile| profile.state == state)
        .unwrap_or_else(|| panic!("a move to {state}")) as u16
}

/// Standing still with control and no power, the opponent's body `bodies` away from the
/// player's.
fn standing(bodies: i32) -> PressedFrom {
    PressedFrom {
        state_type: StateType::Standing,
        power: 0,
        state: Some(0),
        between_bodies: Some(DistanceSpan::at(bodies)),
        between_axes: Some(DistanceSpan::at(bodies + 2 * FRONT)),
    }
}

/// What the press of the move to `state` comes out as from `from`.
fn made(catalog: &MoveCatalog, state: i32, from: &PressedFrom) -> PressOutcome {
    catalog.press_makes(move_to(catalog, state), from)
}

#[test]
fn a_press_comes_out_as_the_first_entry_whose_conditions_hold() {
    let catalog = catalog_of(&format!(
        "{}{}",
        entry(200, "x", &["statetype = S", "ctrl"]),
        entry(210, "x", &["ctrl"])
    ));
    assert_eq!(made(&catalog, 200, &standing(50)), PressOutcome::ThisMove);
    assert_eq!(
        made(&catalog, 210, &standing(50)),
        PressOutcome::AnotherMove { comes_out: Some(200) }
    );
}

#[test]
fn an_entry_known_false_is_passed_over_and_the_next_comes_out() {
    let catalog = catalog_of(&format!(
        "{}{}",
        entry(250, "x", &["statetype = C", "ctrl"]),
        entry(200, "x", &["statetype = S", "ctrl"])
    ));
    assert_eq!(made(&catalog, 200, &standing(50)), PressOutcome::ThisMove);
    assert_eq!(
        made(&catalog, 250, &standing(50)),
        PressOutcome::AnotherMove { comes_out: Some(200) },
        "its own entry is known false standing"
    );
}

#[test]
fn an_entry_that_cant_be_read_stays_possible_and_the_reading_goes_on() {
    let catalog = catalog_of(&format!(
        "{}{}{}",
        entry(300, "x", &["ctrl", "var(3) = 1"]),
        entry(200, "x", &["ctrl"]),
        entry(250, "x", &["ctrl"])
    ));
    let from = standing(50);
    assert_eq!(made(&catalog, 300, &from), PressOutcome::CantTell);
    assert_eq!(
        made(&catalog, 200, &from),
        PressOutcome::CantTell,
        "the one above may pass"
    );
    assert_eq!(
        made(&catalog, 250, &from),
        PressOutcome::AnotherMove { comes_out: None },
        "below one known to pass, whichever of the two above comes out"
    );
}

#[test]
fn nothing_below_an_entry_known_to_pass_comes_out() {
    let catalog = catalog_of(&format!(
        "{}{}",
        entry(200, "x", &["ctrl"]),
        entry(800, "x", &["ctrl", "p2bodydist X < 30"])
    ));
    assert_eq!(
        made(&catalog, 800, &standing(10)),
        PressOutcome::AnotherMove { comes_out: Some(200) },
        "near enough for it, but never reached"
    );
}

#[test]
fn swapping_two_entries_swaps_what_comes_out() {
    let first = entry(200, "x", &["ctrl"]);
    let second = entry(210, "x", &["ctrl"]);
    let catalog = catalog_of(&format!("{first}{second}"));
    let swapped = catalog_of(&format!("{second}{first}"));
    let from = standing(50);
    assert_eq!(made(&catalog, 200, &from), PressOutcome::ThisMove);
    assert_eq!(made(&swapped, 210, &from), PressOutcome::ThisMove);
    assert_eq!(
        made(&swapped, 200, &from),
        PressOutcome::AnotherMove { comes_out: Some(210) }
    );
}

#[test]
fn a_motion_ending_in_a_button_lists_the_buttons_own_entries_below_its_own() {
    let motion = entry(1000, "QCF_x", &["ctrl"]);
    let punch = entry(200, "x", &["ctrl"]);
    let catalog = catalog_of(&format!("{motion}{punch}"));
    let motion_move = move_to(&catalog, 1000);
    let destinations: Vec<Option<i32>> = catalog
        .press_entries_of(motion_move)
        .iter()
        .map(|entry| entry.destination)
        .collect();
    assert_eq!(destinations, [Some(1000), Some(200)]);
    assert_eq!(made(&catalog, 1000, &standing(50)), PressOutcome::ThisMove);
    // The button's own entry written first makes the motion's buttons come out as the button.
    let button_first = catalog_of(&format!("{punch}{motion}"));
    assert_eq!(
        made(&button_first, 1000, &standing(50)),
        PressOutcome::AnotherMove { comes_out: Some(200) }
    );
    // The button alone makes no motion.
    let punch_move = move_to(&catalog, 200);
    assert_eq!(catalog.press_entries_of(punch_move).len(), 1);
}

#[test]
fn a_distance_within_a_unit_of_its_bound_settles_nothing() {
    let catalog = catalog_of(&format!(
        "{}{}",
        entry(800, "x", &["ctrl", "p2bodydist X < 30"]),
        entry(210, "x", &["ctrl"])
    ));
    assert_eq!(made(&catalog, 800, &standing(28)), PressOutcome::ThisMove);
    for unsettled in [29, 30, 31] {
        assert_eq!(
            made(&catalog, 800, &standing(unsettled)),
            PressOutcome::CantTell,
            "{unsettled}"
        );
        assert_eq!(
            made(&catalog, 210, &standing(unsettled)),
            PressOutcome::CantTell,
            "{unsettled}"
        );
    }
    assert_eq!(made(&catalog, 210, &standing(32)), PressOutcome::ThisMove);
    // A span that crosses the bound settles nothing either.
    let crossing = PressedFrom {
        between_bodies: Some(DistanceSpan { least: 20, most: 40 }),
        ..standing(0)
    };
    assert_eq!(made(&catalog, 800, &crossing), PressOutcome::CantTell);
    // Nor does a distance nobody knows.
    let unknown = PressedFrom {
        between_bodies: None,
        ..standing(0)
    };
    assert_eq!(made(&catalog, 210, &unknown), PressOutcome::CantTell);
}

#[test]
fn an_entry_that_leads_to_no_catalog_move_is_only_ever_possible() {
    let worked_out = "[State -1, worked out]\ntype = ChangeState\nvalue = var(1) + 200\ntriggerall = command = \"x\"\ntrigger1 = ctrl\n";
    let catalog = catalog_of(&format!("{worked_out}{}", entry(210, "x", &["ctrl"])));
    assert_eq!(made(&catalog, 210, &standing(50)), PressOutcome::CantTell);
}

#[test]
fn what_may_change_its_player_before_an_entry_leaves_it_possible() {
    // Control given back in -2 every tick may let the entry pass that asks for none.
    let minus_two = "[Statedef -2]\n[State -2, control]\ntype = CtrlSet\ntrigger1 = var(2)\nvalue = 0\n";
    let entries = format!("{}{}", entry(250, "x", &["ctrl = 0"]), entry(200, "x", &["ctrl"]));
    let catalog = catalog_of(&format!("{entries}{minus_two}"));
    assert_eq!(made(&catalog, 200, &standing(50)), PressOutcome::CantTell);
    // A change of state in -2 that may happen and may take control away leaves an entry that
    // asks for control unread.
    let changing = "[Statedef -2]\n[State -2, away]\ntype = ChangeState\ntrigger1 = var(2)\nvalue = 300\nctrl = 0\n";
    let catalog = catalog_of(&format!("{}{changing}", entry(200, "x", &["ctrl"])));
    assert_eq!(made(&catalog, 200, &standing(50)), PressOutcome::CantTell);
    // One known not to happen standing changes nothing.
    let not_standing = "[Statedef -2]\n[State -2, away]\ntype = ChangeState\ntrigger1 = statetype = A\nvalue = 300\n";
    let catalog = catalog_of(&format!("{}{not_standing}", entry(200, "x", &["ctrl"])));
    assert_eq!(made(&catalog, 200, &standing(50)), PressOutcome::ThisMove);
}

#[test]
fn a_press_a_rehearsal_contradicted_is_never_told() {
    let mut catalog = catalog_of(&entry(200, "x", &["ctrl"]));
    let punch = move_to(&catalog, 200);
    let mut measured = crate::MoveMeasurements::default();
    measured.contradict_press(punch);
    catalog.take_measurements(measured);
    assert_eq!(catalog.press_makes(punch, &standing(50)), PressOutcome::CantTell);
}

/// A change of state in -2 to 300 whose condition isn't read, with what more it is written with.
fn minus_two_away(more: &str) -> String {
    format!("[Statedef -2]\n[State -2, away]\ntype = ChangeState\ntrigger1 = var(2)\nvalue = 300\n{more}")
}

#[test]
fn a_change_of_state_before_minus_one_that_keeps_what_the_entries_read_leaves_their_order_read() {
    let entries = format!(
        "{}{}",
        entry(210, "x", &["statetype = S", "ctrl"]),
        entry(200, "x", &["ctrl"])
    );
    let catalog = catalog_of(&format!("{entries}{}", minus_two_away("")));
    assert_eq!(made(&catalog, 210, &standing(50)), PressOutcome::ThisMove);
    // Never its own; which other move comes out isn't said, the change of state having
    // happened or not.
    assert_eq!(
        made(&catalog, 200, &standing(50)),
        PressOutcome::AnotherMove { comes_out: None }
    );
    // In -3 as in -2, and one written to give control as well.
    let minus_three = "[Statedef -3]\n[State -3, away]\ntype = ChangeState\ntrigger1 = var(3)\nvalue = 300\nctrl = 1\n";
    let catalog = catalog_of(&format!("{entries}{minus_three}"));
    assert_eq!(
        made(&catalog, 200, &standing(50)),
        PressOutcome::AnotherMove { comes_out: None }
    );
}

#[test]
fn an_entry_asking_the_state_above_one_asking_control_excludes_nothing_past_a_change_of_state() {
    // Unchanged, the first entry passes standing still. Changed to 300 with control kept, the
    // first fails and the second passes.
    let entries = format!("{}{}", entry(250, "x", &["stateno = 0"]), entry(200, "x", &["ctrl"]));
    assert_eq!(
        made(&catalog_of(&entries), 200, &standing(50)),
        PressOutcome::AnotherMove { comes_out: Some(250) }
    );
    let catalog = catalog_of(&format!("{entries}{}", minus_two_away("")));
    assert_eq!(made(&catalog, 200, &standing(50)), PressOutcome::CantTell);
    assert_eq!(made(&catalog, 250, &standing(50)), PressOutcome::CantTell);
}

#[test]
fn a_change_of_state_that_takes_control_away_has_minus_one_read_with_control_and_without() {
    let entries = format!("{}{}", entry(210, "x", &["ctrl"]), entry(200, "x", &["ctrl"]));
    let catalog = catalog_of(&format!("{entries}{}", minus_two_away("ctrl = 0\n")));
    // With control the entry above passes; without, its own fails: never its own either way.
    assert_eq!(
        made(&catalog, 200, &standing(50)),
        PressOutcome::AnotherMove { comes_out: None }
    );
    // Its own with control, nothing without.
    assert_eq!(made(&catalog, 210, &standing(50)), PressOutcome::CantTell);
    // An entry above that asks for no control passes only without.
    let no_control_above = format!("{}{}", entry(250, "x", &["ctrl = 0"]), entry(200, "x", &["ctrl"]));
    let catalog = catalog_of(&format!("{no_control_above}{}", minus_two_away("ctrl = 0\n")));
    assert_eq!(made(&catalog, 200, &standing(50)), PressOutcome::CantTell);
    // Control worked out as the fight runs leaves what asks for it unread.
    let catalog = catalog_of(&format!("{entries}{}", minus_two_away("ctrl = var(3)\n")));
    assert_eq!(made(&catalog, 200, &standing(50)), PressOutcome::CantTell);
    // What leaves control as it is, or gives it, changes nothing a press is read from.
    for more in ["ctrl = -1\n", "ctrl = 1\n"] {
        let catalog = catalog_of(&format!("{entries}{}", minus_two_away(more)));
        assert_eq!(
            made(&catalog, 200, &standing(50)),
            PressOutcome::AnotherMove { comes_out: None },
            "{more}"
        );
    }
}

#[test]
fn a_change_of_state_may_turn_its_player_where_the_opponent_may_be_behind() {
    let entries = format!(
        "{}{}",
        entry(800, "x", &["ctrl", "p2bodydist X < 30"]),
        entry(210, "x", &["ctrl"])
    );
    let catalog = catalog_of(&format!("{entries}{}", minus_two_away("")));
    // In front, a turn towards it changes nothing.
    assert_eq!(
        made(&catalog, 210, &standing(10)),
        PressOutcome::AnotherMove { comes_out: None }
    );
    let maybe_behind = PressedFrom {
        between_axes: Some(DistanceSpan { least: -5, most: 42 }),
        ..standing(10)
    };
    assert_eq!(made(&catalog, 210, &maybe_behind), PressOutcome::CantTell);
}

#[test]
fn a_change_of_state_to_a_state_worked_out_as_the_fight_runs_leaves_the_press_unread() {
    let worked_out = "[Statedef -2]\n[State -2, away]\ntype = ChangeState\ntrigger1 = var(2)\nvalue = var(1) + 300\n";
    let entries = format!("{}{}", entry(210, "x", &["ctrl"]), entry(200, "x", &["ctrl"]));
    let catalog = catalog_of(&format!("{entries}{worked_out}"));
    assert_eq!(made(&catalog, 200, &standing(50)), PressOutcome::CantTell);
    assert_eq!(made(&catalog, 210, &standing(50)), PressOutcome::CantTell);
}

/// Where the player of the move to `state` is when its last buttons go in.
fn stance(
    catalog: &MoveCatalog,
    state: i32,
    crouched_before: bool,
    crouch_ticks: i32,
    control: bool,
) -> StanceAtTheButton {
    let profile = &catalog.moves()[move_to(catalog, state) as usize];
    catalog.stance_at_the_button(profile, crouched_before, Some(crouch_ticks), control)
}

/// Entries for every recipe of these tests, each asking control and nothing else.
fn every_recipe() -> MoveCatalog {
    let crouching_punch = "[State -1, crouching punch]\ntype = ChangeState\nvalue = 400\ntriggerall = command = \"x\"\ntriggerall = command = \"holddown\"\ntrigger1 = ctrl\n";
    catalog_of(&format!(
        "{crouching_punch}{}{}{}{}{}",
        entry(1000, "QCF_x", &["ctrl"]),
        entry(200, "x", &["ctrl"]),
        entry(210, "down_x", &["ctrl"]),
        entry(250, "down_down_x", &["ctrl"]),
        entry(300, "up_forward_x", &["ctrl"])
    ))
}

#[test]
fn a_press_after_down_held_long_enough_with_control_is_read_crouching() {
    let catalog = every_recipe();
    // Crouched into first, down held with the buttons.
    assert_eq!(stance(&catalog, 400, true, 1, true), StanceAtTheButton::Crouching);
    // Down, let go, down for one tick and down with the buttons: long enough for a player
    // that crouches in one tick, not for one that takes two.
    assert_eq!(stance(&catalog, 250, false, 1, true), StanceAtTheButton::Crouching);
    assert_eq!(stance(&catalog, 250, false, 2, true), StanceAtTheButton::Either);
    // Nothing held down at all: as the press is read from.
    assert_eq!(stance(&catalog, 200, false, 1, true), StanceAtTheButton::AsReadFrom);
}

#[test]
fn down_arriving_with_the_button_leaves_the_stance_unsettled() {
    let catalog = every_recipe();
    assert_eq!(stance(&catalog, 210, false, 1, true), StanceAtTheButton::Either);
    assert_eq!(stance(&catalog, 400, false, 1, true), StanceAtTheButton::Either);
}

#[test]
fn down_let_go_before_the_button_leaves_the_stance_unsettled() {
    let catalog = every_recipe();
    assert_eq!(stance(&catalog, 1000, false, 1, true), StanceAtTheButton::Either);
    // Crouched into first, and let go of with the button alone.
    assert_eq!(stance(&catalog, 200, true, 1, true), StanceAtTheButton::Either);
}

#[test]
fn down_held_without_control_leaves_the_stance_unsettled() {
    let catalog = every_recipe();
    assert_eq!(stance(&catalog, 400, true, 1, false), StanceAtTheButton::Either);
    assert_eq!(stance(&catalog, 250, false, 1, false), StanceAtTheButton::Either);
}

#[test]
fn up_held_before_the_button_leaves_the_press_unread() {
    let catalog = every_recipe();
    let stance = stance(&catalog, 300, false, 1, true);
    assert_eq!(stance, StanceAtTheButton::Unknown);
    assert_eq!(
        catalog.press_makes_from(move_to(&catalog, 300), &standing(50), stance),
        PressOutcome::CantTell
    );
}

#[test]
fn a_press_whose_stance_is_unsettled_is_told_only_where_standing_and_crouching_agree() {
    let catalog = catalog_of(&format!(
        "{}{}{}",
        entry(410, "down_x", &["statetype = C", "ctrl"]),
        entry(210, "down_x", &["statetype = S", "ctrl"]),
        entry(200, "x", &["ctrl"])
    ));
    let read = |state: i32, stance: StanceAtTheButton| {
        catalog.press_makes_from(move_to(&catalog, state), &standing(50), stance)
    };
    assert_eq!(read(210, StanceAtTheButton::AsReadFrom), PressOutcome::ThisMove);
    assert_eq!(
        read(210, StanceAtTheButton::Crouching),
        PressOutcome::AnotherMove { comes_out: Some(410) }
    );
    assert_eq!(read(210, StanceAtTheButton::Either), PressOutcome::CantTell);
    // The plain button's own entry is all its press meets: either way it comes out.
    assert_eq!(read(200, StanceAtTheButton::Either), PressOutcome::ThisMove);
}

#[test]
fn a_motions_last_press_by_itself_comes_out_as_the_first_entry_it_makes_true() {
    // Forward held with the button makes the command of forward and the button as well, read
    // before the punch's.
    let catalog = catalog_of(&format!(
        "{}{}{}",
        entry(1000, "QCF_x", &["statetype = S", "ctrl"]),
        entry(300, "forward_x", &["statetype != A", "ctrl"]),
        entry(200, "x", &["statetype = S", "ctrl"])
    ));
    let (motion, punch) = (move_to(&catalog, 1000), move_to(&catalog, 200));
    assert_eq!(catalog.press_makes(punch, &standing(50)), PressOutcome::ThisMove);
    assert_eq!(
        catalog.last_press_alone_makes(motion, punch, &standing(50), StanceAtTheButton::AsReadFrom),
        PressOutcome::AnotherMove { comes_out: Some(300) }
    );
    // A move of one press has no last press apart from its own.
    assert_eq!(
        catalog.last_press_alone_makes(punch, punch, &standing(50), StanceAtTheButton::AsReadFrom),
        PressOutcome::CantTell
    );
    assert_eq!(catalog.last_press_alone_lead_in(punch, None), None);
    assert!(catalog.last_press_alone_lead_in(motion, None).is_some());
}

#[test]
fn a_motions_last_press_holding_down_by_itself_makes_the_crouching_move_crouching_and_nothing_standing() {
    let catalog = catalog_of(&format!(
        "{}{}{}",
        entry(1000, "forward_down_x", &["statetype = S", "ctrl"]),
        entry(400, "x", &["command = \"holddown\"", "statetype = C", "ctrl"]),
        entry(200, "x", &["command != \"holddown\"", "statetype = S", "ctrl"])
    ));
    let (motion, crouching_punch) = (move_to(&catalog, 1000), move_to(&catalog, 400));
    let read =
        |stance: StanceAtTheButton| catalog.last_press_alone_makes(motion, crouching_punch, &standing(50), stance);
    assert_eq!(read(StanceAtTheButton::Crouching), PressOutcome::ThisMove);
    // Still standing as it goes in, down held stops the standing punch and the crouching one
    // isn't made standing: nothing comes out of it.
    assert_eq!(
        read(StanceAtTheButton::AsReadFrom),
        PressOutcome::AnotherMove { comes_out: None }
    );
}

/// A -1 of many kinds of entry, with a -3 and a -2 that set what they read, for the test that
/// holds the readings to the reading as it was.
pub(crate) fn catalog_of_many_kinds() -> MoveCatalog {
    catalog_of_many_kinds_and("")
}

/// The same, with `minus_two` among the controllers of -2.
fn catalog_of_many_kinds_and(minus_two: &str) -> MoveCatalog {
    catalog_of(&many_kinds_and(minus_two))
}

/// The negative states of [`catalog_of_many_kinds_and`].
fn many_kinds_and(minus_two: &str) -> String {
    let mut text = String::new();
    for (state, command) in [
        (200, "x"),
        (210, "x"),
        (250, "QCF_x"),
        (300, "down_x"),
        (400, "down_x"),
        (410, "forward_x"),
    ] {
        for conditions in [
            &["statetype = S", "ctrl"][..],
            &["statetype = C"],
            &["power >= 1000"],
            &["stateno = 0"],
            &["p2bodydist x < 30"],
            &["p2bodydist x > 80", "ctrl"],
            &["var(5) = 1"],
            &["time > 2"],
            &[],
        ] {
            text += &entry(state, command, conditions);
        }
    }
    text += "[State -1, no command]\ntype = ChangeState\nvalue = 1000\ntrigger1 = var(9) = 1\n";
    text += "[State -1, no command either]\ntype = CtrlSet\nvalue = 0\ntrigger1 = statetype = A\n";
    text += "[Statedef -2]\n";
    text += "[State -2, control]\ntype = CtrlSet\nvalue = 0\ntrigger1 = var(1) = 1\n";
    text += "[State -2, power]\ntype = PowerAdd\nvalue = 500\ntrigger1 = time > 3\n";
    text += "[State -2, place]\ntype = PosAdd\nx = 5\ntrigger1 = var(2) = 1\n";
    text += minus_two;
    text += "[Statedef -3]\n";
    text += "[State -3, away]\ntype = ChangeState\nvalue = 800\ntrigger1 = stateno = 0\ntrigger1 = var(3) = 1\n";
    text += "[State -3, away without control]\ntype = ChangeState\nvalue = 1000\nctrl = 0\ntrigger1 = var(4) = 1\n";
    text
}

/// Where a press of the tests is read from: every stance, power, state and distance their
/// entries tell apart, and none known.
pub(crate) fn places_read_from() -> Vec<PressedFrom> {
    let mut places = Vec::new();
    for state_type in [StateType::Standing, StateType::Crouching, StateType::Air] {
        for power in [0, 500, 1000, 3000] {
            for state in [Some(0), Some(200), None] {
                for bodies in [
                    Some(0),
                    Some(20),
                    Some(29),
                    Some(31),
                    Some(50),
                    Some(81),
                    Some(200),
                    None,
                ] {
                    places.push(PressedFrom {
                        state_type,
                        power,
                        state,
                        between_bodies: bodies.map(DistanceSpan::at),
                        between_axes: bodies.map(|bodies| DistanceSpan::at(bodies + 2 * FRONT)),
                    });
                }
            }
        }
    }
    places
}

#[test]
fn every_press_reads_as_it_was_read_entry_by_entry_and_way_by_way() {
    let catalog = catalog_of_many_kinds();
    let before_minus_one = catalog
        .press_entries
        .iter()
        .filter(|entry| entry.negative_state != -1)
        .count();
    assert!(before_minus_one > 0, "the presses meet -3 and -2");
    let mut read = 0;
    for index in 0..catalog.moves().len() as u16 {
        for from in places_read_from() {
            assert_eq!(
                catalog.press_makes(index, &from),
                catalog.press_makes_as_it_was(index, &from),
                "move {index} from {from:?}"
            );
            read += 1;
        }
    }
    assert!(read > 1_000, "{read} presses read");
}

#[test]
fn presses_share_the_entries_of_minus_three_and_minus_two_they_meet_alike() {
    let catalog = catalog_of_many_kinds();
    let first = catalog.presses[0];
    assert!(first.before_minus_one > 0, "the presses meet -3 and -2");
    for press in &catalog.presses {
        let (before, minus_one) = catalog.entries_of_press(press);
        assert!(before.iter().all(|entry| entry.negative_state != -1), "{press:?}");
        assert!(minus_one.iter().all(|entry| entry.negative_state == -1), "{press:?}");
        assert!(before
            .windows(2)
            .all(|pair| pair[0].negative_state <= pair[1].negative_state));
        // None of -3 and -2 asks for a command: every press meets them alike.
        assert_eq!(
            (press.first_before_minus_one, press.before_minus_one),
            (first.first_before_minus_one, first.before_minus_one)
        );
    }
    // Laid out once, for all of them.
    let before_minus_one = catalog
        .press_entries
        .iter()
        .filter(|entry| entry.negative_state != -1)
        .count();
    assert_eq!(before_minus_one, first.before_minus_one as usize);
}

#[test]
fn a_press_meets_its_own_entries_of_minus_two_where_they_ask_for_its_commands() {
    let minus_two = "[State -2, on the motion]\ntype = PowerAdd\nvalue = 100\ntrigger1 = command = \"QCF_x\"\n";
    let catalog = catalog_of_many_kinds_and(minus_two);
    let motion = catalog.presses[move_to(&catalog, 250) as usize];
    let punch = catalog.presses[move_to(&catalog, 200) as usize];
    assert_eq!(
        motion.before_minus_one,
        punch.before_minus_one + 1,
        "the motion meets one more"
    );
    assert_ne!(motion.first_before_minus_one, punch.first_before_minus_one);
    for index in 0..catalog.moves().len() as u16 {
        for from in places_read_from() {
            assert_eq!(
                catalog.press_makes(index, &from),
                catalog.press_makes_as_it_was(index, &from),
                "move {index} from {from:?}"
            );
        }
    }
}

/// Every stance a press's buttons may go in from.
const STANCES: [StanceAtTheButton; 4] = [
    StanceAtTheButton::AsReadFrom,
    StanceAtTheButton::Crouching,
    StanceAtTheButton::Either,
    StanceAtTheButton::Unknown,
];

/// Holds what every press of `shared`, whose presses share the entries of -3 and -2 they meet
/// alike, comes out as, alone, as the last press of a motion, and as what catches it, to what
/// the same of `apart`, whose presses each have their own, comes out as, from every place,
/// stance and control and with every move or none resting: the readings of `shared` are each
/// held to the reading as it was too, as every reading is in a test build. Says how many
/// readings were compared.
pub(crate) fn readings_agree(shared: &MoveCatalog, apart: &MoveCatalog) -> usize {
    assert_eq!(shared.moves(), apart.moves());
    let moves = shared.moves().len() as u16;
    let rests: [&dyn Fn(u16) -> bool; 3] = [&|_| false, &|_| true, &|index| index % 2 == 0];
    let mut compared = 0;
    for index in 0..moves {
        for from in places_read_from() {
            let said = |catalog: &MoveCatalog| catalog.press_makes(index, &from);
            assert_eq!(said(shared), said(apart), "move {index} from {from:?}");
            assert_eq!(
                shared.press_makes(index, &from),
                shared.press_makes_as_it_was(index, &from)
            );
            for stance in STANCES {
                let said = |catalog: &MoveCatalog| catalog.press_makes_from(index, &from, stance);
                assert_eq!(said(shared), said(apart), "move {index} from {from:?} {stance:?}");
                for taken_as in 0..moves {
                    let said = |catalog: &MoveCatalog| catalog.last_press_alone_makes(index, taken_as, &from, stance);
                    assert_eq!(
                        said(shared),
                        said(apart),
                        "move {index} as {taken_as} from {from:?} {stance:?}"
                    );
                }
                for control in [true, false] {
                    for rest in rests {
                        let said =
                            |catalog: &MoveCatalog| catalog.falls_through_to(index, &from, stance, control, rest);
                        assert_eq!(
                            said(shared),
                            said(apart),
                            "move {index} from {from:?} {stance:?} {control}"
                        );
                    }
                }
                compared += 1;
            }
        }
    }
    compared
}

/// A controller of -2 asking, in each of more ways than are kept, for the motion's command: the
/// presses of every other move meet it with none of its ways, which it is never known false for.
fn on_the_motion_in_more_ways_than_kept() -> String {
    let mut text = String::from("[State -2, on the motion in many ways]\ntype = PowerAdd\nvalue = 100\n");
    for way in 1..=MORE_WAYS_THAN_KEPT {
        text += &format!("trigger{way} = command = \"QCF_x\" && var({way}) = 1\n");
    }
    text
}

/// More ways than the ways of a controller kept: sixteen are.
const MORE_WAYS_THAN_KEPT: usize = 17;

#[test]
fn presses_read_their_shared_entries_as_they_read_entries_of_their_own() {
    let on_the_motion = "[State -2, on the motion]\ntype = PowerAdd\nvalue = 100\ntrigger1 = command = \"QCF_x\"\n";
    let away_on_the_motion =
        "[State -2, away on the motion]\ntype = ChangeState\nvalue = 800\ntrigger1 = command = \"QCF_x\"\n";
    let no_control_on_the_button = "[State -2, no control on the button]\ntype = CtrlSet\nvalue = 0\ntrigger1 = command = \"x\"\ntrigger1 = time > 1\n";
    let many_ways = on_the_motion_in_more_ways_than_kept();
    let mut compared = 0;
    for minus_two in [
        "",
        on_the_motion,
        away_on_the_motion,
        no_control_on_the_button,
        &many_ways,
    ] {
        let input = input_of(&many_kinds_and(minus_two));
        let shared = MoveCatalog::build(&input);
        let apart = MoveCatalog::build_with_runs_of_their_own(&input);
        assert!(
            shared.press_entries.len() < apart.press_entries.len(),
            "some entries are shared"
        );
        compared += readings_agree(&shared, &apart);
    }
    // Presses whose own controllers of -2 are as many and not the same, each read clearly: the
    // motion's takes control away, which its entry asks for, and the press down's adds power,
    // which its entry doesn't read.
    let mut text = String::new();
    text += &entry(250, "QCF_x", &["ctrl"]);
    text += &entry(300, "down_x", &["ctrl"]);
    text += &entry(200, "x", &["ctrl"]);
    text += "[Statedef -2]\n";
    text += "[State -2, no control on the motion]\ntype = CtrlSet\nvalue = 0\ntrigger1 = command = \"QCF_x\"\n";
    text += "[State -2, power on the press down]\ntype = PowerAdd\nvalue = 500\ntrigger1 = command = \"down_x\"\n";
    text += "[State -2, power]\ntype = PowerAdd\nvalue = 500\ntrigger1 = time > 3\n";
    let input = input_of(&text);
    let shared = MoveCatalog::build(&input);
    compared += readings_agree(&shared, &MoveCatalog::build_with_runs_of_their_own(&input));
    assert_eq!(
        made(&shared, 250, &standing(50)),
        PressOutcome::CantTell,
        "control may be gone"
    );
    assert_eq!(made(&shared, 300, &standing(50)), PressOutcome::ThisMove);
    let [motion, down] = [250, 300].map(|state| shared.presses[move_to(&shared, state) as usize]);
    // The motion's press meets all three controllers of -2, its down completing `/D, x` too;
    // the press down's meets the two that add power, not the motion's.
    assert_ne!(motion.first_before_minus_one, down.first_before_minus_one);
    let takes_control = |press: &PressSlice| {
        let (before, _) = shared.entries_of_press(press);
        before.iter().map(|entry| entry.changes.control).collect::<Vec<_>>()
    };
    assert_eq!(takes_control(&motion), [true, false, false]);
    assert_eq!(takes_control(&down), [false, false]);
    // Some press meets the controller of many ways with none of them.
    let catalog = catalog_of_many_kinds_and(&many_ways);
    let with_none = catalog.presses.iter().any(|press| {
        let (before, _) = catalog.entries_of_press(press);
        before
            .iter()
            .any(|entry| entry.way_count == 0 && entry.more_ways_than_kept)
    });
    assert!(with_none, "a press meets a controller of -2 with none of its ways");
    assert!(compared > 1_000, "{compared} readings compared");
}

#[test]
fn a_press_that_meets_no_entry_of_minus_one_reads_as_one_with_its_own_entries() {
    // Every entry of -1 asks for a command; the move held down into is entered from the state's
    // own code, on a command none of them asks for.
    let mut text = String::new();
    for (state, command) in [(200, "x"), (250, "QCF_x"), (300, "down_x")] {
        text += &entry(state, command, &["ctrl"]);
        text += &entry(state, command, &["power >= 1000"]);
    }
    text += "[Statedef -2]\n";
    text += "[State -2, power]\ntype = PowerAdd\nvalue = 500\ntrigger1 = time > 3\n";
    text += "[State -2, control]\ntype = CtrlSet\nvalue = 0\ntrigger1 = var(1) = 1\n";
    text += "[Statedef 0]\ntype = S\n";
    text += "[State 0, held down]\ntype = ChangeState\nvalue = 410\ntrigger1 = command = \"holddown\"\n";
    let input = input_of(&text);
    let shared = MoveCatalog::build(&input);
    let apart = MoveCatalog::build_with_runs_of_their_own(&input);
    let empty = shared
        .presses
        .iter()
        .any(|press| press.entry_count == 0 && press.before_minus_one > 0);
    assert!(empty, "a press meets -2 and no entry of -1: {:?}", shared.presses);
    assert!(readings_agree(&shared, &apart) > 100);
}
