//! A press is judged by everything it can become: what its own player sees of a way's
//! conditions, and what the press falls through to where its own entry doesn't take it.

use mugen_characters::{CountTestsHeld, FightFacts, MoveCatalog, Stance};

use super::slips_tests::{resting_after_a_press, with_planner_judging};
use crate::planner_tests::sight;
use crate::recent_starts::Rested;
use crate::test_character::{
    catalog_whose_motion_asks, catalog_with_commands_changed, move_to, CROUCHING_PUNCH_STATE, DOWN_MOTION_STATE,
    MOTION_STATE, PUNCH_STATE, TWO_BUTTON_STATE,
};
use crate::{MoveExperiences, WayVerdicts};

const HUNDRED: u8 = 100;

/// The motion seen to come out in this fight: what the waivers of its last press rest on, and
/// which says nothing of a condition the fight may have turned since.
fn came_out(mine: &MoveCatalog) -> MoveExperiences {
    let mut experiences = MoveExperiences::default();
    experiences.tried(move_to(mine, MOTION_STATE), true);
    experiences
}

/// The verdicts of `mine`'s conditions with the count tests `counts_held` holding.
fn verdicts_with(mine: &MoveCatalog, counts_held: CountTestsHeld) -> WayVerdicts {
    let mut verdicts = WayVerdicts::NONE;
    verdicts.update(
        mine,
        FightFacts {
            counts_held,
            ..FightFacts::default()
        },
    );
    verdicts
}

/// Whether the motion of `mine` is weighed, with `rested` resting, its buttons having come out
/// before as `experiences` says, and its ways judged by `verdicts`.
fn motion_weighed(mine: &MoveCatalog, rested: &Rested, experiences: &MoveExperiences, verdicts: &WayVerdicts) -> bool {
    let motion = move_to(mine, MOTION_STATE);
    with_planner_judging(mine, HUNDRED, rested, experiences, &sight(), verdicts, |planner| {
        planner.prospect(motion, &mine.moves()[motion as usize]).is_some()
    })
}

#[test]
fn a_special_whose_entry_asks_that_its_helper_be_gone_is_pressed_only_once_it_is() {
    let mine = catalog_whose_motion_asks("numhelper(1050) = 0");
    assert_eq!(mine.count_tests().len(), 1);
    let nothing = MoveExperiences::default();
    let out = verdicts_with(&mine, CountTestsHeld::NONE);
    assert!(
        !motion_weighed(&mine, &Rested::NOTHING, &nothing, &out),
        "its helper is seen out"
    );
    let gone = verdicts_with(&mine, CountTestsHeld::NONE.with(0));
    assert!(motion_weighed(&mine, &Rested::NOTHING, &nothing, &gone), "and gone");
}

#[test]
fn a_press_its_entry_may_not_take_is_withheld_where_it_falls_through_to_a_resting_attack() {
    // Its own player's height is read by its trigger, not the computer: a live try.
    let mine = catalog_whose_motion_asks("pos y > -1000");
    let motion = move_to(&mine, MOTION_STATE);
    let punch = move_to(&mine, PUNCH_STATE);
    let caught: Vec<u16> = mine
        .fall_throughs_of(motion)
        .iter()
        .map(|caught| caught.move_index)
        .collect();
    assert_eq!(caught, [punch], "the punch's entry, below, on its button");
    let came_out = came_out(&mine);
    let verdicts = verdicts_with(&mine, CountTestsHeld::NONE);
    assert!(motion_weighed(&mine, &Rested::NOTHING, &came_out, &verdicts));
    let punch_rests = resting_after_a_press(&mine, PUNCH_STATE);
    assert!(
        !motion_weighed(&mine, &punch_rests, &came_out, &verdicts),
        "the punch started twice catches the press its entry doesn't take"
    );
}

#[test]
fn a_press_that_falls_through_to_nothing_resting_is_still_pressed() {
    let mine = catalog_whose_motion_asks("pos y > -1000");
    let came_out = came_out(&mine);
    let verdicts = verdicts_with(&mine, CountTestsHeld::NONE);
    let two_buttons_rest = resting_after_a_press(&mine, TWO_BUTTON_STATE);
    assert!(
        motion_weighed(&mine, &two_buttons_rest, &came_out, &verdicts),
        "what catches it rests nothing"
    );
    // Its entry read in full is sure to take it: nothing below is reached.
    let plain = catalog_whose_motion_asks("statetype = S");
    let punch_rests = resting_after_a_press(&plain, PUNCH_STATE);
    assert!(motion_weighed(
        &plain,
        &punch_rests,
        &came_out,
        &verdicts_with(&plain, CountTestsHeld::NONE)
    ));
}

/// What the trigger of a live try asks: its own player's height, which the computer doesn't read.
const LIVE_TRY: &str = "pos y > -1000";
/// The entries of the punch and of the crouching punch, below every other.
const CROUCHING_PUNCH_ENTRY: &str = "[State -1, crouching punch]";
const PUNCH_ENTRY: &str = "[State -1, punch]";

/// Whether the move at `index` is weighed, seen to come out before, with `rested` resting.
fn weighed(mine: &MoveCatalog, index: u16, rested: &Rested) -> bool {
    let mut experiences = MoveExperiences::default();
    experiences.tried(index, true);
    let verdicts = verdicts_with(mine, CountTestsHeld::NONE);
    with_planner_judging(mine, HUNDRED, rested, &experiences, &sight(), &verdicts, |planner| {
        planner.prospect(index, &mine.moves()[index as usize]).is_some()
    })
}

/// The character, with a move made crouching on the punch's button, as a live try, above the
/// punch's entry and the crouching punch's, the punch's read first, as most characters write
/// them; and that move's place.
fn crouching_move_above_both_punches() -> (MoveCatalog, u16) {
    let mine = catalog_with_commands_changed(|commands| {
        let (before, after) = commands.split_once(CROUCHING_PUNCH_ENTRY).expect("the crouching punch");
        let (crouching_punch, punch) = after.split_once(PUNCH_ENTRY).expect("the punch");
        let punch = punch.trim_end_matches('\n');
        let crouching_move = format!(
            "[State -1, a crouching move]\ntype = ChangeState\nvalue = {DOWN_MOTION_STATE}\n\
             triggerall = command = \"x\"\ntriggerall = command = \"holddown\"\n\
             trigger1 = statetype = C\ntrigger1 = ctrl\ntrigger1 = {LIVE_TRY}\n"
        );
        format!("{before}{crouching_move}{PUNCH_ENTRY}{punch}\n{CROUCHING_PUNCH_ENTRY}{crouching_punch}")
    });
    let crouching = (mine.moves().iter())
        .position(|profile| profile.state == DOWN_MOTION_STATE && profile.stance == Stance::Crouching)
        .expect("the crouching move") as u16;
    (mine, crouching)
}

/// The press of a live try falls first to an entry that is a live try as well: that one may
/// fail too, and the punch's after it then catches the press.
#[test]
fn a_fall_through_that_may_fail_too_doesnt_hide_a_resting_attack_below_it() {
    let mine = catalog_with_commands_changed(|commands| {
        let motion = "triggerall = command = \"motion_x\"\n";
        let commands = commands.replace(motion, &format!("{motion}triggerall = {LIVE_TRY}\n"));
        let maybe = format!(
            "[State -1, maybe two buttons]\ntype = ChangeState\nvalue = {TWO_BUTTON_STATE}\n\
             triggerall = command = \"x\"\ntrigger1 = statetype = S\ntrigger1 = ctrl\ntrigger1 = {LIVE_TRY}\n"
        );
        commands.replace(PUNCH_ENTRY, &format!("{maybe}{PUNCH_ENTRY}"))
    });
    assert_eq!(
        mine.fall_throughs_of(move_to(&mine, MOTION_STATE)).len(),
        2,
        "the two entries"
    );
    let motion = move_to(&mine, MOTION_STATE);
    assert!(weighed(&mine, motion, &Rested::NOTHING));
    let punch_rests = resting_after_a_press(&mine, PUNCH_STATE);
    assert!(
        !weighed(&mine, motion, &punch_rests),
        "the punch's entry may be reached"
    );
}

/// A move made crouching is pressed crouching: the standing punch's entry above can't catch
/// its press, and the crouching punch's can.
#[test]
fn a_press_falls_through_to_what_its_stance_at_the_buttons_can_make() {
    let (mine, crouching) = crouching_move_above_both_punches();
    assert!(weighed(&mine, crouching, &Rested::NOTHING));
    let punch_rests = resting_after_a_press(&mine, PUNCH_STATE);
    assert!(
        weighed(&mine, crouching, &punch_rests),
        "the standing punch can't catch it"
    );
    let crouching_punch_rests = resting_after_a_press(&mine, CROUCHING_PUNCH_STATE);
    assert!(
        !weighed(&mine, crouching, &crouching_punch_rests),
        "the crouching punch catches it"
    );
}
