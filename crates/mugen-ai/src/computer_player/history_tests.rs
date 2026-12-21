//! Every history a computer player keeps, of each enemy's body and of what else can hit, takes
//! in every tick its player takes in, none skipped, whoever leaves, comes in or takes another's
//! place: a history keeps a tick's sight in the place its tick says, and a tick skipped would
//! forget all it kept ([`DelayedSights::push`](crate::DelayedSights::push)). On the character
//! of [`test_character`].
//!
//! [`test_character`]: crate::test_character

use super::*;
use crate::planner_tests::sight;
use crate::test_character::{catalog, Prepared};
use crate::{HIGHEST_LEVEL, SIGHTS_KEPT};

/// The tests' enemy's partner.
const PARTNER: EnemyIdentity = EnemyIdentity::new(3, 0);
/// Someone who walks in later, as the next member of a team does.
const NEWCOMER: EnemyIdentity = EnemyIdentity::new(4, 0);
/// How many ticks each line-up of enemies lasts: more than a history keeps.
const TICKS_A_LINE_UP: u32 = 40;

/// Who is shown in each place, in turn: both, the partner gone, a newcomer in its place, the
/// first gone, nobody, and the two who were first, back in each other's places.
fn line_up(turn: u32) -> [Option<EnemyIdentity>; ENEMIES_SEEN] {
    let first = sight().faced;
    match turn % 6 {
        0 => [Some(first), Some(PARTNER)],
        1 => [Some(first), None],
        2 => [Some(first), Some(NEWCOMER)],
        3 => [None, Some(NEWCOMER)],
        4 => [None, None],
        _ => [Some(PARTNER), Some(first)],
    }
}

#[test]
fn every_history_takes_in_every_tick_whoever_leaves_or_comes_in() {
    let mine = Prepared::of(catalog());
    let shown = sight().enemies[0].expect("the tests' sight shows an enemy");
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 1);
    // For each enemy, how many ticks in a row it was shown.
    let mut shown_for = [(EnemyIdentity::NOBODY, 0_u32); 3];
    let mut checked = 0;
    for step in 0..TICKS_A_LINE_UP * 12 {
        let named =
            line_up(step / TICKS_A_LINE_UP).map(|identity| identity.map(|identity| EnemySight { identity, ..shown }));
        let faced = named
            .iter()
            .flatten()
            .next()
            .map_or(EnemyIdentity::NOBODY, |enemy| enemy.identity);
        let now = Sight {
            enemies: named,
            faced,
            ..sight()
        };
        for (identity, ticks) in shown_for.iter_mut() {
            let is_shown = identity.is_someone() && now.enemy(*identity).is_some();
            *ticks = if is_shown { *ticks + 1 } else { 0 };
        }
        for enemy in now.enemies.iter().flatten() {
            if let Some(free) = (!shown_for.iter().any(|(identity, _)| *identity == enemy.identity))
                .then(|| shown_for.iter().position(|(_, ticks)| *ticks == 0))
                .flatten()
            {
                shown_for[free] = (enemy.identity, 1);
            }
        }
        // Acting and not, as rounds begin and end.
        player.step(&now, mine.lent(), [mine.lent(); ENEMIES_SEEN], step % 5 != 0);
        assert_eq!(player.hazards.tick_of(0), Some(player.tick), "step {step}");
        let full = SIGHTS_KEPT.min(player.tick as usize);
        assert!(
            player.hazards.tick_of(full - 1).is_some(),
            "every tick kept, step {step}"
        );
        for record in player.enemies.iter().filter(|record| record.is_kept() && record.met) {
            let (_, ticks) = shown_for
                .iter()
                .find(|(identity, _)| *identity == record.identity)
                .expect("a record is of someone shown");
            let kept = (0..SIGHTS_KEPT)
                .take_while(|ago| record.bodies.observed(*ago).is_some())
                .count();
            assert_eq!(
                kept,
                SIGHTS_KEPT.min(*ticks as usize),
                "{:?} at step {step}",
                record.identity
            );
            let newest = record.bodies.observed(0).expect("taken in on this tick");
            assert_eq!(newest.tick, player.tick, "{:?} at step {step}", record.identity);
            checked += 1;
        }
    }
    assert!(checked > 500, "{checked} records checked");
}
