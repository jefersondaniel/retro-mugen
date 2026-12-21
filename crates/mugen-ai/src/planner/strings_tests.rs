//! What a string plans to follow a move with, as the rest rule asks: a follow-up that needs
//! the move before to have touched isn't planned while what its buttons make after a miss
//! rests; and a cancel weighed once the move touched isn't set about while its last press would
//! go in after that move is over and what the press makes alone rests. On the character of
//! [`test_character`] with its cancel from the punch.
//!
//! [`test_character`]: crate::test_character

use super::slips_tests::{with_planner_seeing, HUNDRED};
use super::strings::{MissedFollowUp, StringSoFar};
use super::{Candidate, MOST_CANDIDATES};
use crate::planner_tests::sight;
use crate::recent_starts::{AttackStart, LaidButtons, RestRule, Rested};
use crate::test_character::{
    catalog_with_a_cancel, catalog_with_a_cancel_and_a_pair, catalog_with_a_cancel_on_the_punchs_button, move_to,
    CANCEL_STATE, PAIR_STATE, PUNCH_CANCEL_STATE, PUNCH_STATE, STRONG_PUNCH_STATE,
};
use crate::{Action, BodySight, HeldChanges, HeldDirections, MoveExperiences, Preparation, RecentStarts};
use mugen_characters::{MoveCatalog, MoveProfile};
use mugen_expressions::{MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};

/// What rests once the attack in `state` was started as often as the rule allows.
fn resting(mine: &MoveCatalog, state: i32) -> Rested {
    let start = AttackStart::of_catalog(Action::Move(move_to(mine, state)), mine).unwrap();
    let mut starts = RecentStarts::default();
    for _ in 0..RestRule::FAIR.most_starts {
        starts.note(start, 0);
    }
    starts.rested(0, &RestRule::FAIR).knowing(mine)
}

/// The move a string would follow the punch with, with `rested` resting and the cancel seen
/// to come out in this fight.
fn following_the_punch(mine: &MoveCatalog, rested: &Rested) -> Option<u16> {
    follow_up_of_the_punch(mine, rested, false)
}

/// The same, with the punch's own buttons laid before what follows, as a decision lays them,
/// when `lays_the_punch` says so.
fn follow_up_of_the_punch(mine: &MoveCatalog, rested: &Rested, lays_the_punch: bool) -> Option<u16> {
    let (punch, cancel) = (move_to(mine, PUNCH_STATE), move_to(mine, CANCEL_STATE));
    let mut came_out = MoveExperiences::default();
    came_out.tried(cancel, true);
    with_planner_seeing(mine, HUNDRED, rested, &came_out, &sight(), |planner| {
        let profile = &mine.moves()[punch as usize];
        let first = planner
            .prospect(punch, profile)
            .expect("the punch is weighed from here");
        let laid = if lays_the_punch {
            planner.laid_to_the_press(profile, first.preparation)
        } else {
            LaidButtons::NONE
        };
        let string = StringSoFar {
            power_spent: 0,
            made: 0,
            states: &[PUNCH_STATE],
            started: &[first.start.expect("the punch is an attack")],
            fired: false,
            laid: &laid,
        };
        planner
            .best_follow_up(&planner.opposition(), profile, &first, &string)
            .map(|cancel| cancel.prospect.index)
    })
}

#[test]
fn a_follow_up_that_needs_a_touch_isnt_planned_while_its_buttons_after_a_miss_make_what_rests() {
    let mine = catalog_with_a_cancel();
    let cancel = move_to(&mine, CANCEL_STATE);
    assert_eq!(
        following_the_punch(&mine, &Rested::NOTHING),
        Some(cancel),
        "with nothing resting the cancel follows the punch"
    );
    // After a miss its button makes the strong punch, which the punch's state lets through
    // without a contact: while that rests, the cancel isn't planned.
    let strong_resting = resting(&mine, STRONG_PUNCH_STATE);
    assert_eq!(following_the_punch(&mine, &strong_resting), None);
    // Another attack resting leaves it as it was.
    let other = resting(&mine, crate::test_character::MOTION_STATE);
    assert_eq!(following_the_punch(&mine, &other), Some(cancel));
}

/// A follow-up pressed on the tick `at` of `before`'s state after a miss, with no power left
/// and nothing of the string started before it, by a planner whose rest is `rested`.
fn missed_at<'a>(before: &'a MoveProfile, at: i32, rested: &Rested) -> MissedFollowUp<'a> {
    MissedFollowUp {
        before,
        at,
        power: 0,
        started: &[],
        anything_rests: rested.is_anything_once_started(&[]),
    }
}

#[test]
fn what_a_follow_up_makes_after_a_miss_is_what_the_state_before_lets_through_then() {
    let mine = catalog_with_a_cancel();
    let (punch, cancel) = (move_to(&mine, PUNCH_STATE), move_to(&mine, CANCEL_STATE));
    let strong_resting = resting(&mine, STRONG_PUNCH_STATE);
    let experiences = MoveExperiences::default();
    with_planner_seeing(&mine, HUNDRED, &strong_resting, &experiences, &sight(), |planner| {
        let before = &mine.moves()[punch as usize];
        let next = &mine.moves()[cancel as usize];
        let rests_at = |at: i32| planner.missed_follow_up_rests(&missed_at(before, at, &strong_resting), cancel, next);
        assert!(rests_at(3), "the strong punch follows the punch's third tick on");
        assert!(
            !rests_at(1),
            "too early in the punch for the strong punch: nothing else comes of the button"
        );
    });
    with_planner_seeing(&mine, HUNDRED, &Rested::NOTHING, &experiences, &sight(), |planner| {
        let before = &mine.moves()[punch as usize];
        let next = &mine.moves()[cancel as usize];
        assert!(!planner.missed_follow_up_rests(&missed_at(before, 3, &Rested::NOTHING), cancel, next));
    });
}

/// What rests at a decision long after the punch's button was last pressed and let go, once
/// the attack in `state` was started as often as the rule allows.
fn resting_long_after_a_press(mine: &MoveCatalog, state: i32) -> Rested {
    const NOW: u32 = 1000;
    const PRESSED: u32 = NOW - 200;
    let start = AttackStart::of_catalog(Action::Move(move_to(mine, state)), mine).unwrap();
    let mut starts = RecentStarts::default();
    for _ in 0..RestRule::FAIR.most_starts {
        starts.note(start, NOW - 100);
    }
    let mut changes = HeldChanges::NONE;
    changes.held(ButtonSet::EMPTY.with(PlayerButton::X), PRESSED);
    changes.held(ButtonSet::EMPTY, PRESSED + 1);
    starts
        .rested(NOW, &RestRule::FAIR)
        .knowing(mine)
        .after(&HeldDirections::NONE, NOW)
        .after_changes(&changes)
        .read_ahead(mine)
}

#[test]
fn a_follow_up_isnt_planned_while_its_buttons_laid_after_the_move_before_finish_a_resting_command() {
    let mine = catalog_with_a_cancel_and_a_pair();
    let cancel = move_to(&mine, CANCEL_STATE);
    assert_eq!(
        follow_up_of_the_punch(&mine, &Rested::NOTHING, true),
        Some(cancel),
        "with nothing resting the cancel follows the punch"
    );
    // The punch's button, and the cancel's after it where the string plans it, make the pair,
    // which rests: by itself the cancel presses no punch button, and makes nothing of it.
    let pair_resting = resting_long_after_a_press(&mine, PAIR_STATE);
    assert_eq!(follow_up_of_the_punch(&mine, &pair_resting, true), None);
    // Another attack resting leaves it as it was.
    let other = resting_long_after_a_press(&mine, crate::test_character::MOTION_STATE);
    assert_eq!(follow_up_of_the_punch(&mine, &other, true), Some(cancel));
}

/// Whether a decision made `at` ticks into the punch, once it touched, weighs the cancel as what
/// follows it, with `rested` resting and the cancel seen to come out in this fight.
fn cancels_at(mine: &MoveCatalog, rested: &Rested, at: i32) -> bool {
    let cancel = move_to(mine, CANCEL_STATE);
    let mut came_out = MoveExperiences::default();
    came_out.tried(cancel, true);
    let mut in_the_punch = sight();
    in_the_punch.me.body = BodySight {
        state: PUNCH_STATE,
        state_time: at as u16,
        state_type: StateType::Standing,
        move_type: MoveType::Attack,
        in_own_states: true,
        ..in_the_punch.me.body
    };
    in_the_punch.me.control = false;
    in_the_punch.me.move_contact = true;
    with_planner_seeing(mine, HUNDRED, rested, &came_out, &in_the_punch, |planner| {
        let mut candidates = [Candidate::default(); MOST_CANDIDATES];
        let (count, _) = planner.weigh_all(&mut candidates);
        candidates[..count].iter().any(|candidate| {
            candidate.plan.action == Action::Move(cancel) && candidate.plan.preparation == Preparation::Cancel
        })
    })
}

#[test]
fn a_cancel_whose_last_press_lands_after_the_move_before_isnt_set_about_while_that_press_rests() {
    let mine = catalog_with_a_cancel();
    let lasts = mine.attack_in_state(PUNCH_STATE).expect("the punch attacks").duration;
    let cancel = &mine.moves()[move_to(&mine, CANCEL_STATE) as usize];
    let press_ticks = cancel.ticks_to_enter as i32 - 1;
    // Begun now, its last button, the strong punch's, would go in once the punch is over.
    let late = lasts - press_ticks;
    let strong_resting = resting(&mine, STRONG_PUNCH_STATE);
    assert!(
        cancels_at(&mine, &Rested::NOTHING, late),
        "with nothing resting the cancel is weighed"
    );
    assert!(
        !cancels_at(&mine, &strong_resting, late),
        "its last press would be the strong punch, which rests"
    );
    // Begun soon enough, all of it goes in while the punch lasts.
    assert!(cancels_at(&mine, &strong_resting, late - 1));
    // Another attack resting leaves it as it was.
    let other = resting(&mine, crate::test_character::MOTION_STATE);
    assert!(cancels_at(&mine, &other, late));
}

/// What counts once the punch was started `times` times, long enough ago to count still.
fn punch_started(mine: &MoveCatalog, times: u8) -> Rested {
    let start = AttackStart::of_catalog(Action::Move(move_to(mine, PUNCH_STATE)), mine).unwrap();
    let mut starts = RecentStarts::default();
    for _ in 0..times {
        starts.note(start, 0);
    }
    starts.rested(0, &RestRule::FAIR).knowing(mine)
}

/// The move a string begun with the punch would follow it with, with `rested` counting and
/// the move in `cancel_state` seen to come out in this fight.
fn following_the_punch_with(mine: &MoveCatalog, rested: &Rested, cancel_state: i32) -> Option<u16> {
    let (punch, cancel) = (move_to(mine, PUNCH_STATE), move_to(mine, cancel_state));
    let mut came_out = MoveExperiences::default();
    came_out.tried(cancel, true);
    with_planner_seeing(mine, HUNDRED, rested, &came_out, &sight(), |planner| {
        let profile = &mine.moves()[punch as usize];
        let first = planner
            .prospect(punch, profile)
            .expect("the punch is weighed from here");
        let laid = planner.laid_to_the_press(profile, first.preparation);
        let string = StringSoFar {
            power_spent: 0,
            made: 0,
            states: &[PUNCH_STATE],
            started: &[first.start.expect("the punch is an attack")],
            fired: false,
            laid: &laid,
        };
        planner
            .best_follow_up(&planner.opposition(), profile, &first, &string)
            .map(|cancel| cancel.prospect.index)
    })
}

#[test]
fn a_follow_up_whose_miss_makes_the_strings_first_move_again_isnt_planned_once_the_string_rests_that_move() {
    let mine = catalog_with_a_cancel_on_the_punchs_button();
    let cancel = move_to(&mine, PUNCH_CANCEL_STATE);
    assert_eq!(
        following_the_punch_with(&mine, &punch_started(&mine, 0), PUNCH_CANCEL_STATE),
        Some(cancel),
        "with no start of the punch counting, a miss makes its second start: the cancel follows"
    );
    // With one start counting, the string's own punch is the second, and the punch rests from
    // then: the cancel's button after a miss would make it a third time.
    let once = punch_started(&mine, 1);
    assert!(!once.holds(AttackStart::of_catalog(Action::Move(move_to(&mine, PUNCH_STATE)), &mine).unwrap()));
    assert_eq!(following_the_punch_with(&mine, &once, PUNCH_CANCEL_STATE), None);
}

#[test]
fn a_follow_up_whose_miss_makes_another_move_is_left_as_it_was_by_the_strings_own_start() {
    let mine = catalog_with_a_cancel();
    let cancel = move_to(&mine, CANCEL_STATE);
    // Its button after a miss makes the strong punch, which the string doesn't start.
    assert_eq!(
        following_the_punch_with(&mine, &punch_started(&mine, 1), CANCEL_STATE),
        Some(cancel)
    );
}
