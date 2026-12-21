//! A move is weighed only where its own press can make it, by the order of its character's
//! command file: where an entry above its own is known to pass, or its own is known false,
//! whatever the opponent can do meanwhile, it isn't weighed, and what does come out is weighed
//! as itself. On the character of [`test_character`] and its variants.
//!
//! [`test_character`]: crate::test_character

use mugen_characters::MoveCatalog;

use super::slips_tests::{with_planner_seeing, HUNDRED};
use super::strings::StringSoFar;
use crate::planner_tests::{show, sight, standing_at};
use crate::recent_starts::{LaidButtons, Rested};
use crate::test_character::{
    catalog_with_a_cancel, catalog_with_a_sister, catalog_with_a_throw, catalog_with_twins, move_to, walking_at,
    CANCEL_STATE, FAR_KICK_STATE, NEAR_KICK_STATE, PLAIN_STRIKE_STATE, PUNCH_STATE, THROW_STATE, THROW_WITHIN,
    TWINS_TOLD_APART_AT,
};
use crate::{MoveExperiences, OwnSpeeds, Sight};

/// How far the two bodies' fronts are from their axes, by the character's constants.
const FRONTS: i32 = 16 + 16;

/// [`sight`] of a player that stands still and doesn't walk, against an opponent standing with
/// its body `bodies` from the player's, facing it.
fn bodies_apart(bodies: i32) -> Sight {
    let mut sight = sight();
    sight.me.speeds = OwnSpeeds::default();
    show(&mut sight, standing_at(bodies + FRONTS));
    sight
}

/// Whether the move of `mine` to `state` is weighed from `sight`.
fn weighed(mine: &MoveCatalog, sight: &Sight, state: i32) -> bool {
    let index = move_to(mine, state);
    let experiences = MoveExperiences::default();
    with_planner_seeing(mine, HUNDRED, &Rested::NOTHING, &experiences, sight, |planner| {
        planner.prospect(index, &mine.moves()[index as usize]).is_some()
    })
}

#[test]
fn the_far_attack_isnt_weighed_where_its_buttons_make_the_near_one() {
    // An opponent that can't walk: where it is seen is where it is.
    let mine = walking_at(catalog_with_twins(), 0, 0);
    let near = bodies_apart(TWINS_TOLD_APART_AT / 4);
    assert!(
        !weighed(&mine, &near, FAR_KICK_STATE),
        "its buttons make the near kick here"
    );
    assert!(weighed(&mine, &near, NEAR_KICK_STATE));
}

#[test]
fn the_near_attack_isnt_weighed_where_its_buttons_make_the_far_one() {
    let mine = walking_at(catalog_with_twins(), 0, 0);
    let far = bodies_apart(TWINS_TOLD_APART_AT * 2);
    assert!(
        !weighed(&mine, &far, NEAR_KICK_STATE),
        "its buttons make the far kick here"
    );
    assert!(weighed(&mine, &far, FAR_KICK_STATE));
}

#[test]
fn a_throw_isnt_weighed_from_where_its_buttons_make_the_plain_attack() {
    let mine = walking_at(catalog_with_a_throw(), 0, 0);
    // A step outside its reach, which is near enough to be priced as landing now and then.
    let outside = bodies_apart(THROW_WITHIN + THROW_WITHIN / 2);
    assert!(!weighed(&mine, &outside, THROW_STATE));
    assert!(weighed(&mine, &outside, PLAIN_STRIKE_STATE));
    // Within it, whether it takes the opponent is the opponent's to say: both are weighed.
    let within = bodies_apart(THROW_WITHIN / 2);
    assert!(weighed(&mine, &within, THROW_STATE));
}

#[test]
fn both_twins_are_weighed_while_the_opponent_could_cross_the_distance_that_tells_them_apart() {
    // An opponent that walks a game unit a tick either way could be on either side of the
    // distance by the time the buttons are in.
    let one_unit_a_tick = 16;
    let mine = walking_at(catalog_with_twins(), one_unit_a_tick, one_unit_a_tick);
    let near_the_bound = bodies_apart(TWINS_TOLD_APART_AT - 2);
    assert!(weighed(&mine, &near_the_bound, FAR_KICK_STATE));
    assert!(weighed(&mine, &near_the_bound, NEAR_KICK_STATE));
}

#[test]
fn a_move_below_an_entry_that_cant_be_read_is_weighed_as_before() {
    // The sister punch above the punch asks for a variable: either may come out.
    let mine = walking_at(catalog_with_a_sister(), 0, 0);
    assert!(weighed(&mine, &bodies_apart(10), PUNCH_STATE));
}

#[test]
fn a_cancel_is_weighed_as_before() {
    let mine = walking_at(catalog_with_a_cancel(), 0, 0);
    let (punch, cancel) = (move_to(&mine, PUNCH_STATE), move_to(&mine, CANCEL_STATE));
    let mut came_out = MoveExperiences::default();
    came_out.tried(cancel, true);
    let follows = with_planner_seeing(
        &mine,
        HUNDRED,
        &Rested::NOTHING,
        &came_out,
        &bodies_apart(10),
        |planner| {
            let profile = &mine.moves()[punch as usize];
            let first = planner
                .prospect(punch, profile)
                .expect("the punch is weighed from here");
            let string = StringSoFar {
                power_spent: 0,
                made: 0,
                states: &[PUNCH_STATE],
                started: &[first.start.expect("the punch is an attack")],
                fired: false,
                laid: &LaidButtons::NONE,
            };
            planner
                .best_follow_up(&planner.opposition(), profile, &first, &string)
                .map(|follow_up| follow_up.prospect.index)
        },
    );
    assert_eq!(follows, Some(cancel));
}
