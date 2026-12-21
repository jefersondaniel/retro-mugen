//! What a press laid after the buttons the hands held lately makes of the commands of a move
//! whose attack rests, by the commands' own reading: on the character of [`test_character`]
//! with attacks made by its punch's button alone.
//!
//! [`test_character`]: crate::test_character

use mugen_characters::MoveCatalog;
use mugen_input::{ButtonSet, PlayerButton};

use super::{Finished, LaidButtons, RecentStarts, RestRule, Rested};
use crate::test_character::{
    catalog, catalog_with_an_air_punch, catalog_with_button_motions, move_to, AIR_PUNCH_STATE, HELD_THEN_PRESSED_STATE,
    LASTING_PAIR_STATE, MOTION_STATE, POWER_MOTION_STATE, PUNCH_STATE, THEN_TOGETHER_STATE, TRIPLE_PRESS_STATE,
    TWO_BUTTON_STATE,
};
use crate::{Action, AttackStart, HeldChanges, HeldDirections, CHANGES_KEPT};

/// The tick of the decisions of these tests: long after anything in them began.
const NOW: u32 = 1000;

const PUNCH: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::X);
const DOWN: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Down);
const BACK: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Left);
const OTHER: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Y);

/// What rests at `now` with the attack of `state` started twice lately, after `changes`.
fn resting(mine: &MoveCatalog, state: i32, changes: &HeldChanges, now: u32) -> Rested {
    let start = AttackStart::of_catalog(Action::Move(move_to(mine, state)), mine).unwrap();
    let mut starts = RecentStarts::default();
    starts.note(start, now - 100);
    starts.note(start, now - 90);
    starts
        .rested(now, &RestRule::FAIR)
        .knowing(mine)
        .after(&HeldDirections::NONE, now)
        .after_changes(changes)
}

/// The hands held each set of `held` from its tick on.
fn changes(held: &[(u32, ButtonSet)]) -> HeldChanges {
    let mut changes = HeldChanges::NONE;
    for (tick, buttons) in held {
        changes.held(*buttons, *tick);
    }
    changes
}

/// The buttons of the move to `state` from nothing held, let go once in.
fn pressing(mine: &MoveCatalog, state: i32) -> (u16, LaidButtons) {
    let index = move_to(mine, state);
    let mut laid = LaidButtons::NONE;
    laid.press(mine.frames_of(&mine.moves()[index as usize]));
    laid.hold(ButtonSet::EMPTY, 1);
    (index, laid)
}

/// What the move to `pressed`, pressed now, makes of what rests with `state` resting after
/// `held`: the same whether the resting commands were read over `held` once for the decision
/// or are read again for this one move.
fn finished(mine: &MoveCatalog, state: i32, held: &[(u32, ButtonSet)], pressed: i32) -> Finished {
    let (index, laid) = pressing(mine, pressed);
    let rested = resting(mine, state, &changes(held), NOW);
    let read_again = rested.finished_by(mine, index, false, &laid, 0);
    let read_ahead = rested.read_ahead(mine).finished_by(mine, index, false, &laid, 0);
    assert_eq!(
        read_ahead, read_again,
        "read once for the decision or again for the move"
    );
    read_ahead
}

#[test]
fn three_presses_of_one_button_for_three_moves_finish_a_resting_command_of_three_presses() {
    let mine = catalog_with_button_motions();
    // Pressed with down, then with back, each let go, five and nine ticks apart: as traced.
    let traced = [
        (NOW - 14, DOWN.union(PUNCH)),
        (NOW - 13, ButtonSet::EMPTY),
        (NOW - 9, BACK.union(PUNCH)),
        (NOW - 8, ButtonSet::EMPTY),
    ];
    assert_eq!(
        finished(&mine, TRIPLE_PRESS_STATE, &traced, PUNCH_STATE),
        Finished::Resting
    );
    assert_eq!(
        finished(&mine, TRIPLE_PRESS_STATE, &[], PUNCH_STATE),
        Finished::Nothing,
        "with nothing pressed before, a press is a press"
    );
    // The first press is too long ago for the command's fifteen ticks.
    let too_long = [
        (NOW - 18, PUNCH),
        (NOW - 17, ButtonSet::EMPTY),
        (NOW - 9, PUNCH),
        (NOW - 8, ButtonSet::EMPTY),
    ];
    assert_eq!(
        finished(&mine, TRIPLE_PRESS_STATE, &too_long, PUNCH_STATE),
        Finished::Nothing
    );
    // `x, ~x, x` was made true by the two presses before: a third, read with the second,
    // doesn't make it true again, as one press doesn't fire a command twice.
    assert_eq!(
        finished(&mine, LASTING_PAIR_STATE, &too_long, PUNCH_STATE),
        Finished::Nothing
    );
}

#[test]
fn a_button_let_go_too_soon_or_pressed_again_too_late_finishes_nothing() {
    let mine = catalog_with_button_motions();
    // Held for two ticks of the four its command asks for.
    let too_short = [(NOW - 6, PUNCH), (NOW - 4, ButtonSet::EMPTY)];
    assert_eq!(
        finished(&mine, HELD_THEN_PRESSED_STATE, &too_short, PUNCH_STATE),
        Finished::Nothing
    );
    let long_enough = [(NOW - 8, PUNCH), (NOW - 3, ButtonSet::EMPTY)];
    assert_eq!(
        finished(&mine, HELD_THEN_PRESSED_STATE, &long_enough, PUNCH_STATE),
        Finished::Resting
    );
    // Held long enough, and let go twelve ticks before the press: more than its ten.
    let too_late = [(NOW - 20, PUNCH), (NOW - 12, ButtonSet::EMPTY)];
    assert_eq!(
        finished(&mine, HELD_THEN_PRESSED_STATE, &too_late, PUNCH_STATE),
        Finished::Nothing
    );
}

#[test]
fn buttons_wanted_together_are_read_on_one_tick() {
    let mine = catalog_with_button_motions();
    let pressed_before = [(NOW - 5, PUNCH), (NOW - 4, ButtonSet::EMPTY)];
    // The jab presses the punch's button and `y` together, which finishes `x, x+y`.
    assert_eq!(
        finished(&mine, THEN_TOGETHER_STATE, &pressed_before, TWO_BUTTON_STATE),
        Finished::Resting
    );
    assert_eq!(
        finished(&mine, THEN_TOGETHER_STATE, &[], TWO_BUTTON_STATE),
        Finished::Nothing,
        "by itself the jab is no `x` before `x+y`"
    );
    // The punch's button alone is no press of both.
    assert_eq!(
        finished(&mine, THEN_TOGETHER_STATE, &pressed_before, PUNCH_STATE),
        Finished::Nothing
    );
    // Nor is `y` held from before with the punch's button pressed after letting it go.
    let held_before = [(NOW - 5, PUNCH), (NOW - 4, OTHER)];
    let (punch, mut laid) = (move_to(&mine, PUNCH_STATE), LaidButtons::NONE);
    laid.hold(ButtonSet::EMPTY, 1);
    laid.press(mine.frames_of(&mine.moves()[punch as usize]));
    let rested = resting(&mine, THEN_TOGETHER_STATE, &changes(&held_before), NOW);
    assert_eq!(rested.finished_by(&mine, punch, false, &laid, 0), Finished::Nothing);
}

#[test]
fn a_resting_command_still_true_from_what_was_pressed_before_holds_any_press_back() {
    let mine = catalog_with_button_motions();
    // `x, ~x, x` was done on the tick before, and stays true for four ticks.
    let done = [(NOW - 3, PUNCH), (NOW - 2, ButtonSet::EMPTY), (NOW - 1, PUNCH)];
    assert_eq!(
        finished(&mine, LASTING_PAIR_STATE, &done, TWO_BUTTON_STATE),
        Finished::Resting,
        "nothing pressed now finishes it, and it may come out all the same"
    );
    // Once it is over, the same press is a press.
    let (jab, laid) = pressing(&mine, TWO_BUTTON_STATE);
    let later = NOW + 4;
    let rested = resting(&mine, LASTING_PAIR_STATE, &changes(&done), later);
    assert_eq!(rested.finished_by(&mine, jab, false, &laid, 0), Finished::Nothing);
}

#[test]
fn what_was_pushed_out_of_what_the_hands_keep_is_never_told_safe() {
    let mine = catalog_with_button_motions();
    // Down held and let go every tick, more times than are kept, just before the press.
    let first = NOW - CHANGES_KEPT as u32 - 2;
    let busy: Vec<(u32, ButtonSet)> = (0..=CHANGES_KEPT as u32)
        .map(|change| (first + change, if change % 2 == 0 { DOWN } else { ButtonSet::EMPTY }))
        .collect();
    assert_eq!(
        finished(&mine, TRIPLE_PRESS_STATE, &busy, PUNCH_STATE),
        Finished::CantTell,
        "the command reads back past the oldest change kept"
    );
    // Long enough after, everything its command reads back to is kept.
    let (punch, laid) = pressing(&mine, PUNCH_STATE);
    let later = NOW + mine.commands().ticks_read_back(&[0, 1, 2, 3]);
    let rested = resting(&mine, TRIPLE_PRESS_STATE, &changes(&busy), later);
    assert_eq!(rested.finished_by(&mine, punch, false, &laid, 0), Finished::Nothing);
}

#[test]
fn a_press_in_the_air_is_read_against_a_resting_motion_made_in_the_air_as_well_as_standing() {
    const FORWARD: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Right);
    // The motion's directions held lately, then the air punch's button pressed in the air.
    let held = [
        (NOW - 6, DOWN),
        (NOW - 5, DOWN.union(FORWARD)),
        (NOW - 4, FORWARD),
        (NOW - 3, ButtonSet::EMPTY),
    ];
    let pressed_in_the_air = |mine: &MoveCatalog| {
        let (index, laid) = pressing(mine, AIR_PUNCH_STATE);
        resting(mine, MOTION_STATE, &changes(&held), NOW).finished_by(mine, index, true, &laid, 0)
    };
    assert_eq!(
        pressed_in_the_air(&catalog_with_an_air_punch(true)),
        Finished::Resting,
        "made in the air as well, the motion comes out of the press there"
    );
    assert_eq!(
        pressed_in_the_air(&catalog_with_an_air_punch(false)),
        Finished::Nothing,
        "made standing only, it doesn't"
    );
}

#[test]
fn a_press_after_its_player_turned_around_is_read_with_the_turn_as_the_fight_read_it() {
    let mine = catalog();
    let down_forward = DOWN.union(ButtonSet::EMPTY.with(PlayerButton::Right));
    // Down, then down and forward as its player faced before a turn, on the tick it was turned
    // around; back for three ticks as it faces now; nothing for four. The fight read the
    // second as down and back, being a turn, which after the down and before the back is the
    // resting backward motion: its command comes true with the punch's button alone.
    let mut held = HeldChanges::NONE;
    held.held_facing(ButtonSet::EMPTY, false, NOW - 20);
    held.held_facing(DOWN, false, NOW - 10);
    held.held_facing(down_forward, false, NOW - 8);
    for tick in NOW - 7..NOW - 4 {
        held.held_facing(BACK, true, tick);
    }
    for tick in NOW - 4..NOW {
        held.held_facing(ButtonSet::EMPTY, true, tick);
    }
    held.faces_now(true);
    let (punch, laid) = pressing(&mine, PUNCH_STATE);
    let rested = resting(&mine, POWER_MOTION_STATE, &held, NOW);
    assert_eq!(rested.finished_by(&mine, punch, false, &laid, 0), Finished::Resting);
    assert_eq!(
        rested.read_ahead(&mine).finished_by(&mine, punch, false, &laid, 0),
        Finished::Resting
    );
    // Read as if it had faced the same way throughout, the same presses make nothing of it.
    let unturned = changes(&[
        (NOW - 20, ButtonSet::EMPTY),
        (NOW - 10, DOWN),
        (NOW - 8, down_forward),
        (NOW - 7, BACK),
        (NOW - 4, ButtonSet::EMPTY),
    ]);
    let rested = resting(&mine, POWER_MOTION_STATE, &unturned, NOW);
    assert_eq!(rested.finished_by(&mine, punch, false, &laid, 0), Finished::Nothing);
}
