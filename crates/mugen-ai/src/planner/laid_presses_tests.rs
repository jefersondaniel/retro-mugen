//! A decision leaves out a move whose buttons, after those its hands held lately, finish the
//! command of a move whose attack rests; and what it may do instead, letting go of the
//! buttons among it, finishes nothing. So is a slip whose last press would, and a change of
//! mode whose buttons would. On the character of [`test_character`] with attacks made by its
//! punch's button alone.
//!
//! [`test_character`]: crate::test_character

use mugen_characters::{ModeEnding, ModeSign, MoveCatalog, MoveMeasurements, MoveMode, Steering, MODE_SCALE_WHOLE};
use mugen_input::{ButtonSet, PlayerButton};

use super::slips_tests::{with_planner_seeing, HUNDRED};
use super::{Candidate, Shortlist, MOST_CANDIDATES};
use crate::planner_tests::sight;
use crate::test_character::{
    catalog_with_button_motions, move_to, CROUCHING_PUNCH_STATE, MOTION_STATE, PUNCH_STATE, TRIPLE_PRESS_STATE,
    TWO_BUTTON_STATE,
};
use crate::{Action, AttackStart, HeldChanges, HeldDirections, MoveExperiences, Plan, RecentStarts, RestRule, Rested};

/// The tick of the decisions of these tests: long after anything in them began.
const NOW: u32 = 1000;
/// How many ticks after the decision what is done instead is followed: longer than the triple
/// press's command reads back.
const AFTER_TICKS: usize = 40;

const PUNCH: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::X);

/// The punch's button pressed and let go twice, five ticks apart, the last six ticks before
/// the decision: one press more within the triple press's fifteen ticks finishes it.
const TWO_PRESSES: [(u32, ButtonSet); 4] = [
    (NOW - 11, PUNCH),
    (NOW - 10, ButtonSet::EMPTY),
    (NOW - 6, PUNCH),
    (NOW - 5, ButtonSet::EMPTY),
];

/// What rests at the decision with the triple press started twice lately, after `held`.
fn triple_resting(mine: &MoveCatalog, held: &[(u32, ButtonSet)]) -> Rested {
    let start = AttackStart::of_catalog(Action::Move(move_to(mine, TRIPLE_PRESS_STATE)), mine).unwrap();
    let mut starts = RecentStarts::default();
    starts.note(start, NOW - 100);
    starts.note(start, NOW - 90);
    let mut changes = HeldChanges::NONE;
    for (tick, buttons) in held {
        changes.held(*buttons, *tick);
    }
    starts
        .rested(NOW, &RestRule::FAIR)
        .knowing(mine)
        .after(&HeldDirections::NONE, NOW)
        .after_changes(&changes)
}

/// The moves the decision weighs, with `rested`.
fn weighed(mine: &MoveCatalog, rested: &Rested) -> Vec<u16> {
    with_planner_seeing(
        mine,
        HUNDRED,
        rested,
        &MoveExperiences::default(),
        &sight(),
        |planner| {
            let mut kept = Shortlist::empty();
            planner.shortlist(&mut kept);
            kept.most_promising_first().map(|prospect| prospect.index).collect()
        },
    )
}

#[test]
fn a_press_that_would_finish_a_resting_command_of_presses_is_left_out() {
    let mine = catalog_with_button_motions();
    let [punch, crouching, jab] =
        [PUNCH_STATE, CROUCHING_PUNCH_STATE, TWO_BUTTON_STATE].map(|state| move_to(&mine, state));
    let free = weighed(&mine, &triple_resting(&mine, &[]));
    for index in [punch, crouching, jab] {
        assert!(
            free.contains(&index),
            "move {index} is weighed with nothing pressed before: {free:?}"
        );
    }
    let after_two = weighed(&mine, &triple_resting(&mine, &TWO_PRESSES));
    for index in [punch, crouching, jab] {
        assert!(
            !after_two.contains(&index),
            "move {index} presses the button a third time: {after_two:?}"
        );
    }
    assert!(!after_two.is_empty(), "other moves are weighed still");
}

#[test]
fn what_is_done_instead_finishes_no_resting_command() {
    let mine = catalog_with_button_motions();
    let triple = move_to(&mine, TRIPLE_PRESS_STATE);
    let names = mine.command_names_of(triple);
    let read_back = mine.commands().ticks_read_back(names);
    // What the hands held from as far back as the command reads, and then `then` held.
    let after = |then: ButtonSet| {
        let since = NOW - read_back;
        let before = (since..NOW).map(move |tick| {
            TWO_PRESSES
                .iter()
                .take_while(|(changed, _)| *changed <= tick)
                .last()
                .map_or(ButtonSet::EMPTY, |(_, held)| *held)
        });
        before.chain(std::iter::repeat_n(then, AFTER_TICKS))
    };
    let rested = triple_resting(&mine, &TWO_PRESSES);
    let left = with_planner_seeing(
        &mine,
        HUNDRED,
        &rested,
        &MoveExperiences::default(),
        &sight(),
        |planner| {
            let mut kept = Shortlist::empty();
            planner.shortlist(&mut kept);
            let moves: Vec<_> = kept
                .most_promising_first()
                .map(|prospect| (prospect.index, prospect.preparation))
                .collect();
            moves
                .into_iter()
                .map(|(index, preparation)| {
                    let laid = planner.laid_for(&mine.moves()[index as usize], preparation);
                    (index, rested.finished_by(&mine, index, false, &laid, 0))
                })
                .collect::<Vec<_>>()
        },
    );
    for (index, finished) in left {
        assert_eq!(
            finished,
            crate::Finished::Nothing,
            "move {index}, weighed, finishes nothing"
        );
    }
    // Letting go of everything, waiting, walking, guarding, jumping: no press, nothing finished.
    for held in [
        ButtonSet::EMPTY,
        ButtonSet::EMPTY.with(PlayerButton::Right),
        ButtonSet::EMPTY.with(PlayerButton::Left),
        ButtonSet::EMPTY.with(PlayerButton::Left).with(PlayerButton::Down),
        ButtonSet::EMPTY.with(PlayerButton::Up),
    ] {
        assert_eq!(mine.commands().first_true(names, after(held), 0), None, "{held:?}");
    }
    assert_eq!(
        mine.commands().first_true(names, after(PUNCH), 0),
        Some(read_back),
        "where a third press finishes it"
    );
}

/// The punch's button pressed and let go twice the last six ticks before the decision: a third
/// press within as many ticks as the motion forward takes to its button finishes the triple
/// press.
const TWO_QUICK_PRESSES: [(u32, ButtonSet); 4] = [
    (NOW - 6, PUNCH),
    (NOW - 5, ButtonSet::EMPTY),
    (NOW - 3, PUNCH),
    (NOW - 2, ButtonSet::EMPTY),
];

#[test]
fn a_slip_whose_last_press_would_finish_a_resting_command_leaves_its_button_out() {
    let mine = catalog_with_button_motions();
    let (motion, punch) = (move_to(&mine, MOTION_STATE), move_to(&mine, PUNCH_STATE));
    let meant = Plan {
        action: Action::Move(motion),
        ..Plan::default()
    };
    let slip_after = |held: &[(u32, ButtonSet)]| {
        let rested = triple_resting(&mine, held);
        with_planner_seeing(
            &mine,
            HUNDRED,
            &rested,
            &MoveExperiences::default(),
            &sight(),
            |planner| {
                assert!(!planner.last_press_rests(motion), "the punch's press alone rests not");
                let slip = planner.slip_of(&planner.opposition(), &meant).expect("a slip");
                slip.plan.action
            },
        )
    };
    assert_eq!(
        slip_after(&[]),
        Action::Move(punch),
        "with nothing pressed before, the motion's button slips into the punch"
    );
    assert_eq!(
        slip_after(&TWO_QUICK_PRESSES),
        Action::WalkForward,
        "a third press would finish the triple press: forward, held without the button"
    );
}

/// The test character with a mode the punch enters, in which every hit takes half as much
/// again and every move is made as it is outside it.
fn catalog_with_a_mode_the_punch_enters() -> MoveCatalog {
    let mut mine = catalog_with_button_motions();
    let mode = MoveMode {
        entered_by: move_to(&mine, PUNCH_STATE),
        sign: ModeSign::Variable { index: 0, plain: 0 },
        enter_ticks: 10,
        power_spent: 0,
        control: true,
        airborne: false,
        height: 0,
        rise: 0,
        steering: Steering::default(),
        walk_forward: None,
        moves: Vec::new(),
        left_by: None,
        leave_ticks: 0,
        damage_scale: Some(MODE_SCALE_WHOLE * 3 / 2),
        attack_scale: MODE_SCALE_WHOLE,
        defence_scale: MODE_SCALE_WHOLE,
        ending: ModeEnding::Outlasts { ticks: 300 },
        power_drain: 0,
    };
    mine.take_measurements(MoveMeasurements {
        modes: vec![mode],
        ..MoveMeasurements::default()
    });
    mine
}

#[test]
fn a_change_of_mode_whose_buttons_would_finish_a_resting_command_isnt_weighed() {
    let mine = catalog_with_a_mode_the_punch_enters();
    let modes_weighed = |held: &[(u32, ButtonSet)]| {
        let rested = triple_resting(&mine, held);
        with_planner_seeing(
            &mine,
            HUNDRED,
            &rested,
            &MoveExperiences::default(),
            &sight(),
            |planner| {
                let mut candidates = [Candidate::default(); MOST_CANDIDATES];
                planner.add_mode_plans(&planner.opposition(), &mut candidates, 0)
            },
        )
    };
    assert_eq!(
        modes_weighed(&[]),
        1,
        "with nothing pressed before, entering it is weighed"
    );
    assert_eq!(
        modes_weighed(&TWO_PRESSES),
        0,
        "the punch's press entering it would be the third of the triple press"
    );
}
