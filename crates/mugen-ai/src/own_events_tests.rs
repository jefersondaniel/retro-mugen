//! What a whole computer player does about what happens to its own body, on sights written
//! here: it weighs nothing sooner than its level could know of the oldest hit no choice has
//! answered, goes on holding what it held meanwhile, and decides what it does once up on the
//! tick it is seen up.
//!
//! The characters have no catalog, so there are no moves to cancel, no falls to recover from
//! and nothing seen coming that a guard would stop: those are played on characters with
//! states, where a fight is (`mugen-fight`).

use mugen_characters::MoveCatalog;
use mugen_expressions::MoveType;
use mugen_input::ButtonSet;
use mugen_random::Random;

use crate::computer_player::WAKE_UP_KEPT_TICKS;
use crate::planner_tests::{being_hit, getting_up, jumped_at, play, shown, sight};
use crate::test_character::Prepared;
use crate::{
    Action, Area, ComputerPlayer, Difficulty, EnemyIdentity, Hazard, HazardIdentity, HazardSource, Motion, Policy,
    Sight, HAZARDS_SEEN, HIGHEST_LEVEL, LOWEST_LEVEL, NO_ACTION_SHOWN,
};

/// How many spells of being hit each test plays a level through, and for how many ticks it
/// is left free between two, which is longer than anything it sets about lasts.
const SPELLS: usize = 300;
const FREE_TICKS: usize = 120;
/// The longest a spell of these tests lasts, in ticks: three times what the slowest level
/// takes to know of a hit.
const LONGEST_SPELL: i32 = 90;
/// A spell shorter than any level takes to know of the hit that began it.
const SHORT_SPELL: usize = 4;

/// Its own player being hit, with a hit reaching it on this very tick when `struck`.
fn hit(struck: bool) -> Sight {
    Sight {
        struck,
        ..being_hit(struck as i32)
    }
}

/// The sight of the tests with the opponent attacking from near, so that guarding occurs to
/// whoever sees it.
fn threatened() -> Sight {
    let mut threatened = sight();
    for enemy in threatened.enemies.iter_mut().flatten() {
        enemy.shown.body.move_type = MoveType::Attack;
    }
    threatened
}

/// Whether `action` is one that goes on being held through an interruption.
fn stays_held(action: Action) -> bool {
    matches!(action, Action::GuardBack | Action::GuardLow | Action::WalkForward)
}

/// Nothing is weighed sooner than the level could know of the oldest hit no choice has
/// answered yet; whatever is weighed answers every hit up to then, and a hit after it begins
/// another wait.
#[test]
fn no_level_weighs_anything_sooner_after_an_interruption_than_it_could_know_of_it() {
    for level in LOWEST_LEVEL..=HIGHEST_LEVEL {
        let delay = Difficulty::of_level(level).own_event_delay as usize;
        let mut player = ComputerPlayer::new(level, Policy::Adaptive, 7);
        let mut drawn = Random::new(11);
        play(&mut player, FREE_TICKS, true);
        for _ in 0..SPELLS {
            // A spell of any length, and in every other one a second hit somewhere.
            let length = drawn.new_int(1, LONGEST_SPELL) as usize;
            let hit_again_at = (drawn.new_int(0, 1) == 1).then(|| drawn.new_int(1, LONGEST_SPELL) as usize);
            // How many ticks ago the oldest hit nothing weighed since came, on the tick about
            // to be shown.
            let mut unanswered = None;
            for tick in 0..length + FREE_TICKS {
                let struck = tick == 0 || (hit_again_at == Some(tick) && tick < length);
                if struck {
                    unanswered = unanswered.or(Some(0));
                }
                let weighed = player.counters.cells_weighed;
                if tick < length {
                    shown(&mut player, &hit(struck), 1);
                } else {
                    play(&mut player, 1, true);
                }
                if player.counters.cells_weighed != weighed {
                    assert!(
                        unanswered.is_none_or(|since| since >= delay),
                        "level {level} weighed something {unanswered:?} ticks after it was interrupted"
                    );
                    unanswered = None;
                }
                unanswered = unanswered.map(|since| since + 1);
            }
        }
        // And it does weigh as soon as it may: no level waits longer than it has to.
        let soonest = player.counters.soonest_choice_after_interruption.ticks();
        assert_eq!(soonest, Some(delay as u32), "level {level}");
    }
}

#[test]
fn free_before_a_hit_is_known_it_goes_on_with_what_it_held_and_decides_once_it_is() {
    for level in LOWEST_LEVEL..=HIGHEST_LEVEL {
        let difficulty = Difficulty::of_level(level);
        let delay = difficulty.own_event_delay as usize;
        let mut player = ComputerPlayer::new(level, Policy::Adaptive, 7);
        let (mut went_on_guarding, mut went_on_walking, mut held_nothing) = (0, 0, 0);
        for spell in 0..SPELLS {
            // Now an opponent that attacks, now one that stands: it guards, walks, waits.
            let before = if spell % 2 == 0 { threatened() } else { sight() };
            let free = shown(&mut player, &before, FREE_TICKS);
            let held_before = *free.last().unwrap();
            let doing = player.plan().action;
            let weighed = player.counters.cells_weighed;
            // Hit, and free again before its level can know it was.
            let mut held = shown(&mut player, &hit(true), 1);
            held.extend(shown(&mut player, &hit(false), SHORT_SPELL - 1));
            held.extend(shown(&mut player, &before, delay - SHORT_SPELL));
            assert_eq!(
                player.counters.cells_weighed, weighed,
                "level {level} weighed something before it could know it was hit"
            );
            if stays_held(doing) {
                // No tick with empty hands: all through, the buttons it was holding.
                assert!(
                    held.iter().all(|held| *held == held_before),
                    "level {level} let go of {doing:?}: {held:?}"
                );
                went_on_guarding += (doing != Action::WalkForward) as u32;
                went_on_walking += (doing == Action::WalkForward) as u32;
            } else {
                // Waiting holds nothing, and a jump isn't begun again.
                assert_eq!(*held.last().unwrap(), ButtonSet::EMPTY, "level {level} after {doing:?}");
                held_nothing += 1;
            }
            // From the tick the hit is known it decides as ever: at once when nothing is
            // under way, and no later than the plain action it was holding lasts.
            let decisions = player.counters.decisions;
            let waited = (0..=difficulty.decision_interval as usize)
                .find(|_| {
                    shown(&mut player, &before, 1);
                    player.counters.decisions > decisions
                })
                .unwrap_or_else(|| panic!("level {level} never decided once the hit was known"));
            assert!(!player.notes().decision.for_getting_up, "nothing was chosen in time");
            assert!(player.counters.cells_weighed > weighed);
            assert!(waited <= difficulty.decision_interval as usize);
        }
        assert!(
            went_on_guarding + went_on_walking > 0 && held_nothing > 0,
            "level {level}: {went_on_guarding} guards, {went_on_walking} walks, {held_nothing} nothing"
        );
    }
}

#[test]
fn the_first_choice_of_a_spell_waits_for_the_hit_that_began_it_to_be_known() {
    for level in LOWEST_LEVEL..=HIGHEST_LEVEL {
        let delay = Difficulty::of_level(level).own_event_delay as usize;
        let mut player = ComputerPlayer::new(level, Policy::Adaptive, 7);
        let mut soonest = usize::MAX;
        for _ in 0..SPELLS {
            play(&mut player, FREE_TICKS, true);
            let weighed = player.counters.cells_weighed;
            // The tick of the spell on which something is first weighed for getting up, in
            // the spells its level chooses anything for.
            let first = (0..LONGEST_SPELL as usize).find(|tick| {
                shown(&mut player, &hit(*tick == 0), 1);
                player.counters.cells_weighed > weighed
            });
            if let Some(first) = first {
                assert!(first >= delay, "level {level} chose on tick {first} of a spell");
                soonest = soonest.min(first);
            }
        }
        assert_eq!(soonest, delay, "level {level} chooses as soon as it may");
    }
}

#[test]
fn a_hit_within_a_spell_changes_nothing_kept_until_it_is_known_and_nothing_is_set_about_before_it_is() {
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let delay = difficulty.own_event_delay as usize;
    /// Long enough for the hit that began the spell to be known and something to be kept.
    const BEFORE_THE_SECOND_HIT: usize = 40;
    let hit_twice = |seed: i32| {
        let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, seed);
        play(&mut player, FREE_TICKS, true);
        shown(&mut player, &hit(true), 1);
        let held = shown(&mut player, &hit(false), BEFORE_THE_SECOND_HIT - 1);
        (player, *held.last().unwrap())
    };
    for seed in 1..=20 {
        // Hit again, and still unable to do anything when that hit is known.
        let (mut player, kept) = hit_twice(seed);
        let weighed = player.counters.cells_weighed;
        let mut held = shown(&mut player, &hit(true), 1);
        held.extend(shown(&mut player, &hit(false), delay - 1));
        assert_eq!(
            player.counters.cells_weighed, weighed,
            "seed {seed}: what it kept was weighed again before the hit was known"
        );
        assert!(
            held.iter().all(|held| *held == kept),
            "seed {seed}: it went on holding what it had chosen"
        );
        // On the tick the hit is known, what is kept is weighed again, whatever its age.
        shown(&mut player, &hit(false), 1);
        assert!(player.counters.cells_weighed > weighed, "seed {seed}");

        // Hit again, and free before that hit is known: nothing is weighed or set about
        // before it is. Meanwhile it goes on holding what it held, never letting go of it,
        // and on the tick the hit is known it decides, and that is the choice for getting up.
        let (mut player, kept) = hit_twice(seed);
        let (weighed, decisions) = (player.counters.cells_weighed, player.counters.decisions);
        let mut held = shown(&mut player, &hit(true), 1);
        held.extend(shown(&mut player, &hit(false), SHORT_SPELL - 1));
        held.extend(play(&mut player, delay - SHORT_SPELL, true));
        assert_eq!(
            player.counters.decisions, decisions,
            "seed {seed}: decided before the hit was known"
        );
        assert_eq!(
            player.counters.cells_weighed, weighed,
            "seed {seed}: weighed before the hit was known"
        );
        assert!(
            held.iter().all(|held| *held == kept),
            "seed {seed}: it went on holding what it held, {kept:?}: {held:?}"
        );
        play(&mut player, 1, true);
        assert_eq!(player.counters.decisions, decisions + 1, "seed {seed}");
        assert!(player.notes().decision.for_getting_up, "seed {seed}");
        assert!(
            player.counters.cells_weighed > weighed,
            "seed {seed}: weighed on that tick"
        );
    }
}

/// Its own player held in a guard by an attack that hits again and again, with the opponent
/// seen jumping in, which is guarded, when `jumping`, and standing off otherwise: what occurs
/// to it for getting up is now a guard, now something else.
fn guarding_a_long_attack(struck: bool, jumping: bool) -> Sight {
    let mut guarding = if jumping { jumped_at() } else { sight() };
    guarding.me.control = false;
    guarding.me.body.move_type = MoveType::BeingHit;
    guarding.struck = struck;
    guarding
}

#[test]
fn a_guard_held_through_a_hit_stays_held_whatever_else_is_kept_for_getting_up() {
    const SPELL_TICKS: usize = 120;
    /// The ticks between two hits of the attack it guards: longer than the hardest level
    /// takes to know of one, so that something is weighed between two.
    const HITS_EVERY: usize = 24;
    /// The ticks of the spell the opponent is seen jumping in on.
    const JUMPING_TICKS: usize = 40;
    let (mut kept_something_else, mut kept_a_guard) = (0, 0);
    for seed in 1..=SEEDS {
        let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, seed);
        // Shown a jump coming until it guards it.
        let guarding = (0..FREE_TICKS).find_map(|_| {
            let held = shown(&mut player, &jumped_at(), 1)[0];
            player.plan().action.is_guard().then_some(held)
        });
        let Some(guard) = guarding else {
            continue;
        };
        for tick in 0..SPELL_TICKS {
            let held = shown(
                &mut player,
                &guarding_a_long_attack(tick % HITS_EVERY == 0, tick < JUMPING_TICKS),
                1,
            )[0];
            match player.kept_for_getting_up() {
                // A guard chosen for getting up is held: up on the tick control returns.
                Some(kept) if kept.is_guard() => {
                    assert!(!held.is_empty(), "seed {seed}, tick {tick}: {kept:?} let go");
                    kept_a_guard += 1;
                }
                // Anything else is weighed again once up: the guard stays held meanwhile.
                kept => {
                    assert_eq!(held, guard, "seed {seed}, tick {tick}: let go for {kept:?}");
                    kept_something_else += kept.is_some() as u32;
                }
            }
        }
    }
    assert!(
        kept_something_else > 0 && kept_a_guard > 0,
        "{kept_something_else} ticks with something else kept, {kept_a_guard} with a guard"
    );
}

/// How many seeds the tests of what is kept for getting up play.
const SEEDS: i32 = 40;

#[test]
fn up_again_it_sets_about_what_it_weighs_on_that_tick_and_not_what_it_had_kept() {
    // The opponent stands off while its player is hit, and attacks from near by the time it
    // is up: what was kept was weighed for the one, and the tick it is up on is the other.
    const SPELL_TICKS: usize = 60;
    let (mut set_about, mut not_what_was_kept) = (0, 0);
    for level in LOWEST_LEVEL..=HIGHEST_LEVEL {
        let delay = Difficulty::of_level(level).own_event_delay as usize;
        for seed in 1..=SEEDS {
            let mut player = ComputerPlayer::new(level, Policy::Adaptive, seed);
            play(&mut player, FREE_TICKS, true);
            shown(&mut player, &hit(true), 1);
            shown(&mut player, &hit(false), SPELL_TICKS - 1);
            let mut attacking = threatened();
            attacking.me.control = false;
            attacking.me.body.move_type = MoveType::BeingHit;
            shown(&mut player, &attacking, delay);
            let Some(kept) = player.kept_for_getting_up() else {
                continue;
            };
            let nothing_known = Prepared::of(MoveCatalog::empty());
            let weighed = player
                .decision_ahead(&threatened(), nothing_known.lent(), [nothing_known.lent(); 2], true)
                .unwrap_or_else(|| panic!("level {level}, seed {seed}: nothing would be decided"));
            shown(&mut player, &threatened(), 1);
            let note = player.notes().decision;
            assert!(note.for_getting_up, "level {level}, seed {seed}");
            assert_eq!(
                note.plan.action, weighed.picked.plan.action,
                "level {level}, seed {seed}: kept {kept:?}"
            );
            set_about += 1;
            not_what_was_kept += (note.plan.action != kept) as u32;
        }
    }
    assert!(
        set_about > 0 && not_what_was_kept > 0,
        "{set_about} choices for getting up, {not_what_was_kept} other than what was kept"
    );
}

#[test]
fn a_jump_kept_for_getting_up_is_held_while_down_unless_a_guard_was_held() {
    // Long enough for what is kept to be weighed several times: nothing in the spell changes
    // it, so it is weighed again only once kept for as long as a choice for getting up is.
    const SPELL_TICKS: usize = 240;
    let up = mugen_input::PlayerButton::Up;
    let (mut held_the_jump, mut kept_the_guard) = (0, 0);
    for seed in 1..=SEEDS {
        for guarding_before in [false, true] {
            let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, seed);
            // Free with an opponent that stands, or guarding a jump seen coming.
            let before = if guarding_before {
                let guarding = (0..FREE_TICKS).find_map(|_| {
                    let held = shown(&mut player, &jumped_at(), 1)[0];
                    player.plan().action.is_guard().then_some(held)
                });
                let Some(guard) = guarding else {
                    continue;
                };
                Some(guard)
            } else {
                play(&mut player, FREE_TICKS, true);
                if player.plan().action.is_guard() {
                    continue;
                }
                None
            };
            // Hit, and lying with the opponent standing off: a jump occurs to it for later.
            shown(&mut player, &hit(true), 1);
            for tick in 1..SPELL_TICKS {
                let held = shown(&mut player, &hit(false), 1)[0];
                let Some(kept) = player.kept_for_getting_up() else {
                    continue;
                };
                if !matches!(kept, Action::JumpUp | Action::JumpForward | Action::JumpBack) {
                    continue;
                }
                match before {
                    // No guard up: the jump is held, so that it is under way as control returns.
                    None => {
                        assert!(held.contains(up), "seed {seed}, tick {tick}: {held:?}");
                        held_the_jump += 1;
                    }
                    // A guard up: it stays, whatever is kept for later.
                    Some(guard) => {
                        assert_eq!(held, guard, "seed {seed}, tick {tick}: let go for {kept:?}");
                        kept_the_guard += 1;
                    }
                }
            }
        }
    }
    assert!(
        held_the_jump > 0 && kept_the_guard > 0,
        "{held_the_jump} ticks the jump was held, {kept_the_guard} the guard stayed"
    );
}

/// What is chosen for getting up is weighed once, and again only when something that could
/// change it happens. Lying with nothing happening, that is once it has been kept for
/// [`WAKE_UP_KEPT_TICKS`]; and once its player gets up, on the tick after it began to: the
/// tick it begins to is the one what led to the fall is summed up on.
#[test]
fn what_is_kept_for_getting_up_is_weighed_once_and_again_only_when_something_changes() {
    const LYING_TICKS: usize = 100;
    const RISING_TICKS: usize = 10;
    let delay = Difficulty::of_level(HIGHEST_LEVEL).own_event_delay as usize;
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, FREE_TICKS, true);
    let mut weighed_on = Vec::new();
    for tick in 0..LYING_TICKS + RISING_TICKS {
        let weighed = player.counters.cells_weighed;
        let seen = if tick < LYING_TICKS {
            hit(tick == 0)
        } else {
            getting_up()
        };
        shown(&mut player, &seen, 1);
        if player.counters.cells_weighed > weighed {
            weighed_on.push(tick);
        }
    }
    let kept = WAKE_UP_KEPT_TICKS as usize;
    let mut expected: Vec<usize> = (delay..LYING_TICKS).step_by(kept).collect();
    expected.push(LYING_TICKS + 1);
    assert_eq!(weighed_on, expected);
}

/// Something that flies, standing over its own player, which shows it under `name`.
fn shot_named(name: u32) -> [Option<Hazard>; HAZARDS_SEEN] {
    const HALF_A_SHOT: i16 = 6;
    let mut hazards = [None; HAZARDS_SEEN];
    hazards[0] = Some(Hazard {
        area: Area {
            left: -HALF_A_SHOT,
            top: -HALF_A_SHOT,
            right: HALF_A_SHOT,
            bottom: HALF_A_SHOT,
        },
        motion: Motion::default(),
        source: HazardSource::Projectile,
        hits: true,
        action: NO_ACTION_SHOWN,
        maker: EnemyIdentity::NOBODY,
        identity: HazardIdentity::new(name),
    });
    hazards
}

/// A shot read coming outdates what is kept for getting up, and so does a second one read
/// coming after the first is gone, which it never saw: only the same one, still coming, doesn't.
#[test]
fn a_second_shot_coming_after_the_first_is_gone_outdates_what_is_kept_for_getting_up() {
    const LYING_TICKS: usize = 70;
    const FIRST_FROM: usize = 2;
    const FIRST_UNTIL: usize = 8;
    const SECOND_FROM: usize = 12;
    let delay = Difficulty::of_level(HIGHEST_LEVEL).observation_delay as usize;
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, FREE_TICKS, true);
    let mut weighed_on = Vec::new();
    for tick in 0..LYING_TICKS {
        let weighed = player.counters.cells_weighed;
        let mut seen = hit(tick == 0);
        if (FIRST_FROM..FIRST_UNTIL).contains(&tick) {
            seen.hazards = shot_named(1);
        } else if tick >= SECOND_FROM {
            seen.hazards = shot_named(2);
        }
        shown(&mut player, &seen, 1);
        if player.counters.cells_weighed > weighed {
            weighed_on.push(tick);
        }
    }
    // Once the hit is known, again as the first is read coming, again as the second is, and
    // once that has been kept long.
    let kept = WAKE_UP_KEPT_TICKS as usize;
    assert_eq!(
        weighed_on,
        [
            delay,
            FIRST_FROM + delay,
            SECOND_FROM + delay,
            SECOND_FROM + delay + kept
        ]
    );
}
