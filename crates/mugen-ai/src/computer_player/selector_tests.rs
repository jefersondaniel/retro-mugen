//! What a way asks of the opponent's state is asked of the body the fight asks it of: `enemy`
//! and `enemynear` of the enemy's own body, `p2stateno` of the body the fight has the player face
//! as its opponent, which may be a helper of the enemy's that stands in for it.

use super::*;
use crate::planner_tests::sight;
use crate::test_character::{catalog, catalog_whose_motion_asks, move_to, Prepared, MOTION_STATE};
use crate::HIGHEST_LEVEL;

/// A state of the helper's own, and the one its enemy stands in meanwhile.
const HELPER_STATE: i32 = 7010;
const STANDING: i32 = 0;

/// A player at the highest level that has seen, for as long as it sees late, the enemy's body
/// standing while a helper of its, in [`HELPER_STATE`], stands in for it, its moves `mine`.
fn facing_a_stand_in(mine: &Prepared) -> (ComputerPlayer, Sight, usize) {
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 1);
    let mut shown = sight();
    let enemy = shown.enemies[0].as_mut().expect("an enemy");
    enemy.shown.stands_in = true;
    enemy.shown.body.state = HELPER_STATE;
    enemy.shown.enemys_own_state = STANDING;
    for _ in 0..=difficulty.observation_delay {
        player.step(&shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], false);
    }
    (player, shown, difficulty.observation_delay as usize)
}

#[test]
fn the_state_an_enemy_is_seen_in_is_its_own_while_a_helper_stands_in_for_it() {
    let mine = Prepared::of(catalog());
    let (player, shown, delay) = facing_a_stand_in(&mine);
    let facts = player.fight_facts(&shown, delay, true);
    let seen = facts.enemies[0].expect("seen").seen_state;
    assert_eq!(seen, Some(STANDING), "the enemy's own body, not the helper faced");
}

/// Whether the motion of a character whose motion's entry asks `asked` may be pressed, facing
/// the helper.
fn motion_pressed_facing_a_stand_in(asked: &str) -> bool {
    let mine = Prepared::of(catalog_whose_motion_asks(asked));
    let (player, _, _) = facing_a_stand_in(&mine);
    let motion = &mine.moves()[move_to(&mine, MOTION_STATE) as usize];
    mine.ways_of(motion)
        .iter()
        .any(|way| player.verdicts.may_press(&mine, way))
}

#[test]
fn each_selector_asks_the_state_of_the_body_the_fight_asks_it_of() {
    let helpers = format!("p2stateno = {HELPER_STATE}");
    assert!(motion_pressed_facing_a_stand_in(&helpers), "P2 is the helper faced");
    let enemys = format!("enemy, stateno = {HELPER_STATE}");
    assert!(!motion_pressed_facing_a_stand_in(&enemys), "the enemy is its own body");
    let enemys = format!("enemy, stateno = {STANDING}");
    assert!(motion_pressed_facing_a_stand_in(&enemys));
}
