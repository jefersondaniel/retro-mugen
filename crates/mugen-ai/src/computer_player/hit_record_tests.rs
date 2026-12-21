//! What a computer player keeps of its own last hit on an enemy, which says how long that hit
//! holds it: only its body's own hit, as it lands, and only where its files say how long every
//! hit of the state holds. Whatever else takes life off the enemy leaves it to what is watched.

use crate::planner_tests::sight;
use crate::test_character::{catalog, Prepared, PUNCH_STATE};
use crate::{ComputerPlayer, Policy, Sight, HIGHEST_LEVEL};

/// What the punch of the test character takes, and holds for: no pause, and a hit time of 5.
const TAKEN: i32 = 40;
const PUNCH_HOLDS_FOR: i32 = 5;

/// The sight of its player in the punch, which has touched, with the enemy losing `taken` on
/// this tick, and its body's own hit counted to `move_hit`.
fn in_the_punch(taken: i32, move_hit: i32) -> Sight {
    let mut seen = sight();
    seen.me.control = false;
    seen.me.body.state = PUNCH_STATE;
    seen.me.move_contact = true;
    seen.me.move_hit = move_hit;
    for enemy in seen.enemies.iter_mut().flatten() {
        enemy.damage_dealt = taken;
    }
    seen
}

/// Its last hit on the one enemy of the tests, as kept: for how long it holds.
fn last_hit_after(player: &mut ComputerPlayer, sights: &[Sight]) -> Option<i32> {
    let mine = Prepared::of(catalog());
    let theirs = Prepared::of(catalog());
    for seen in sights {
        player.step(seen, mine.lent(), [theirs.lent(); 2], true);
    }
    player.enemies[0].my_last_hit.map(|hit| hit.holds_for)
}

/// The punch landing is kept with how long it holds; a shot of its that lands later in the
/// punch, which counts on from the punch's hit, keeps nothing and drops it; so does a hit
/// through a guard, which counts nothing.
#[test]
fn only_its_bodys_hit_as_it_lands_is_kept_and_anything_else_drops_it() {
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    let landed = in_the_punch(TAKEN, 1);
    assert_eq!(last_hit_after(&mut player, &[landed]), Some(PUNCH_HOLDS_FOR));
    let shot_later = in_the_punch(TAKEN / 2, 20);
    assert_eq!(last_hit_after(&mut player, &[landed, shot_later]), None, "a shot's");
    let guarded = in_the_punch(TAKEN / 10, 0);
    assert_eq!(last_hit_after(&mut player, &[landed, guarded]), None, "through a guard");
    // Nothing taken: what was kept stays.
    let nothing = in_the_punch(0, 21);
    assert_eq!(last_hit_after(&mut player, &[landed, nothing]), Some(PUNCH_HOLDS_FOR));
}
