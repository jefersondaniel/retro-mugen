//! What the opponent may already have begun in the ticks since the newest sight
//! of him, on exchanges and sights written here.

use mugen_characters::MoveCatalog;

use super::{Moving, Planner, Prospect, Response};
use crate::exchange::{exchange, Exchange, Mine, Theirs, NEVER, WINDOW};
use crate::planner_tests::sight;
use crate::recent_starts::Rested;
use crate::situation::Threat;
use crate::unseen::{contact_tick, past_contact, unseen_of, PastContacts};
use crate::willingness::Willingness;
use crate::{
    Action, CharacterBrief, Commitment, Difficulty, Distribution, LifeScale, MoveExperiences, Preparation, Shares,
    Situation, TacticalContext, ThreatMove, ThreatMoves, Watched, CERTAIN, HIGHEST_LEVEL,
};

/// A move of the player's that lands in `lands_in` from where its player stands, and holds it
/// 20 more.
fn from_here(lands_in: i32) -> Mine {
    Mine {
        lands_in,
        free_in: lands_in + 20,
        grounded_for: NEVER,
        ..Mine::default()
    }
}

/// A move of his in reach that lands `lands_after` ticks after it begins, active for `active`,
/// that holds him until `free_after`.
fn in_reach(lands_after: i32, active: i32, free_after: i32) -> Theirs {
    Theirs {
        lands_after,
        active,
        free_after,
        ..Theirs::default()
    }
}

/// The same with its one start placed on the `unseen` ticks before now as well.
fn unseen_for(theirs: Theirs, unseen: i32) -> Theirs {
    Theirs { unseen, ..theirs }
}

/// What the one past place `begun` ticks from now adds to an exchange: the places reaching back
/// to it, less those reaching back to the tick after it.
fn added_by(mine: &Mine, theirs: Theirs, begun: i32) -> Exchange {
    let with = exchange(mine, &unseen_for(theirs, -begun));
    let without = exchange(mine, &unseen_for(theirs, -begun - 1));
    Exchange {
        they_land_first: with.they_land_first - without.they_land_first,
        caught_committed: with.caught_committed - without.caught_committed,
        caught_idle: with.caught_idle - without.caught_idle,
        punished: with.punished - without.punished,
    }
}

/// The ticks of the window from `from` up to `until`, as the exchange counted them before.
fn window_ticks(from: i32, until: i32) -> i32 {
    (until.clamp(0, WINDOW) - from.clamp(0, WINDOW)).max(0)
}

/// The exchange as it was before unseen places were counted, for a move made on the ground:
/// written out again here, line by line, from the code it was.
fn exchange_before(mine: &Mine, theirs: &Theirs) -> (i32, i32, i32, i32) {
    let (reaches_from_tick, comes_to_it) = if theirs.short_by <= 0 {
        (0, false)
    } else if theirs.short_by <= mine.advance {
        (mine.prepared_in, true)
    } else {
        (theirs.reaches_from, false)
    };
    let exposed_for = if theirs.needs_ground {
        mine.lands_in.min(mine.grounded_for)
    } else {
        mine.lands_in
    };
    let latest = exposed_for - theirs.lands_after;
    let earliest = if comes_to_it {
        reaches_from_tick - theirs.lands_after - theirs.active + 1
    } else {
        reaches_from_tick
    };
    let they_land_first = window_ticks(earliest, latest);
    let still_held_from = mine.lands_in - theirs.free_after + 1;
    let held_by_then = window_ticks(still_held_from, mine.lands_in);
    let reaches_at_the_end = theirs.short_by <= mine.ends_nearer || theirs.reaches_from <= mine.lands_in;
    let needs_ground_past = theirs.needs_ground && mine.grounded_for < mine.lands_in;
    let punished = if reaches_at_the_end && !needs_ground_past {
        window_ticks(mine.lands_in - theirs.lands_after, mine.free_in - theirs.lands_after)
    } else {
        0
    };
    let punished = punished.min((WINDOW - they_land_first).max(0));
    let landed_while_held = window_ticks(earliest.max(still_held_from), latest.min(mine.lands_in));
    let caught_committed = (held_by_then - landed_while_held).max(0);
    let caught_idle = (WINDOW - they_land_first - caught_committed).max(0);
    (they_land_first, caught_committed, caught_idle, punished)
}

#[test]
fn with_nothing_unseen_an_exchange_is_what_it_was() {
    let mut compared = 0;
    for lands_in in [1, 3, 5, 9, 14, 20, 30] {
        for grounded_for in [NEVER, 0, 4, 12] {
            for (short_by, advance, reaches_from) in
                [(0, 0, 0), (-20, 0, 0), (30, 0, NEVER), (30, 40, NEVER), (30, 0, 10)]
            {
                for lands_after in [0, 3, 9, 15] {
                    for active in [0, 1, 4] {
                        for free_after in [lands_after + active, 20, 48] {
                            for needs_ground in [false, true] {
                                let mine = Mine {
                                    grounded_for,
                                    advance,
                                    ends_nearer: advance,
                                    prepared_in: lands_in / 2,
                                    ..from_here(lands_in)
                                };
                                let theirs = Theirs {
                                    short_by,
                                    reaches_from,
                                    needs_ground,
                                    ..in_reach(lands_after, active, free_after)
                                };
                                let now = exchange(&mine, &theirs);
                                let found = (now.they_land_first, now.caught_committed, now.caught_idle, now.punished);
                                assert_eq!(found, exchange_before(&mine, &theirs), "{mine:?} {theirs:?}");
                                compared += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(compared > 1000);
}

#[test]
fn one_start_spread_over_the_unseen_ticks_keeps_the_whole_weight() {
    let mine = from_here(5);
    for unseen in [0, 7, 15, 24] {
        let theirs = Theirs {
            unseen,
            ..in_reach(9, 4, 30)
        };
        assert_eq!(theirs.positions(), WINDOW + unseen);
        let found = exchange(&mine, &theirs);
        // Every place is one of: it lands first, it is caught in its move, or caught idle.
        assert_eq!(
            found.they_land_first + found.caught_committed + found.caught_idle,
            theirs.positions(),
            "{unseen}: {found:?}"
        );
        // What moved into the past is the share of the unseen places among all of them.
        let past = theirs.starts_between(-unseen, 0);
        assert_eq!(past, unseen);
        assert_eq!(past + theirs.starts_between(0, WINDOW), theirs.positions());
    }
}

#[test]
fn a_past_start_still_starting_meets_the_player_when_a_future_one_with_the_same_contact_would_but_was_begun_before() {
    // Begun 3 ticks ago, a 9-tick start-up lands 6 ticks from now, as a 6-tick one begun now.
    assert_eq!(contact_tick(-3, 9, 3), Some(6));
    assert_eq!(contact_tick(0, 6, 3), Some(6));
    // Against a move of the player's that lands in 4, the past start is a man already in his
    // move: caught committed, not first and not idle.
    let mine = from_here(4);
    let past = added_by(&mine, in_reach(9, 3, 30), -2);
    assert_eq!(
        (past.they_land_first, past.caught_committed, past.caught_idle),
        (0, 1, 0),
        "{past:?}"
    );
    // A start that lands as soon, 7 from now, begun 5 from now with a 2-tick start-up, hasn't
    // been begun when the player's lands: on the window, the 5th place is idle.
    let future = in_reach(2, 3, 30);
    let held_from = mine.lands_in - future.free_after + 1;
    assert!(!(held_from..mine.lands_in).contains(&5));
    // Landing before the player's does, a past start is first, as a future one would be.
    let first = added_by(&from_here(8), in_reach(9, 3, 30), -3);
    assert_eq!(first.they_land_first, 1, "{first:?}");
}

#[test]
fn a_past_start_whose_active_ticks_are_over_touches_nothing_and_leaves_him_recovering_or_free() {
    assert_eq!(contact_tick(-20, 9, 4), None);
    // Active from 11 ticks ago until 7 ago: over. Still recovering when the player's lands, it
    // is caught in his move.
    let mine = from_here(5);
    let recovering = added_by(&mine, in_reach(9, 4, 30), -20);
    assert_eq!(
        (
            recovering.they_land_first,
            recovering.caught_committed,
            recovering.caught_idle,
            recovering.punished
        ),
        (0, 1, 0, 0),
        "{recovering:?}"
    );
    // Free again 5 ticks ago: he is finished, and caught as someone idle is.
    let finished = added_by(&mine, in_reach(9, 4, 15), -20);
    assert_eq!(
        (
            finished.they_land_first,
            finished.caught_committed,
            finished.caught_idle,
            finished.punished
        ),
        (0, 0, 1, 0),
        "{finished:?}"
    );
    // Active now, begun 10 ago with a 9-tick start-up and 4 active ticks: it meets the player now.
    assert_eq!(contact_tick(-10, 9, 4), Some(0));
    let active = added_by(&mine, in_reach(9, 4, 30), -10);
    assert_eq!(active.they_land_first, 1, "{active:?}");
}

#[test]
fn a_sight_showing_him_free_or_released_within_the_delay_places_his_start_since_then() {
    let seen = |their_free_in: i32, carried: i32| {
        let situation = Situation {
            opponent_seen: true,
            seen_ago: 15,
            their_free_in,
            their_carried_ticks: carried,
            threat: Threat::None,
            ..Situation::default()
        };
        unseen_of(&situation)
    };
    // Seen free: since the sight.
    assert_eq!(seen(-15, 0).ticks, 15);
    // Seen held, released 9 ticks after the sight: 6 ticks before now.
    assert_eq!(seen(-6, 0).ticks, 6);
    // Released only from now on: nothing before now.
    assert_eq!(seen(4, 0).ticks, 0);
    // Seen walking, the walk carried through the whole delay: nothing placed, counted apart.
    let walking = seen(-15, 15);
    assert_eq!((walking.ticks, walking.moving), (0, true));
    // Seen on a jump that lands 9 ticks after the sight, carried until it lands: from then on.
    assert_eq!(seen(-6, 9).ticks, 6);
    // A whole sight read: a body standing free, at the hardest level's delay.
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let sight = sight();
    let situation = Situation::read(
        &sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        difficulty.observation_delay as i32,
        &MoveCatalog::empty(),
        &Watched::default(),
    );
    assert_eq!(unseen_of(&situation).ticks, difficulty.observation_delay as i32);
    // Nobody seen: nothing placed.
    let nobody = Situation {
        opponent_seen: false,
        ..situation
    };
    assert_eq!(unseen_of(&nobody).ticks, 0);
}

/// His only attack: a sweep of a 9-tick start-up and 4 active ticks that only a crouching
/// guard stops, as the residual's rise sweep was.
const SWEEP_STARTUP: i32 = 9;
const SWEEP_ACTIVE: i32 = 4;
const SWEEP_DAMAGE: i32 = 75;

fn sweeping() -> CharacterBrief {
    let mut can = [false; Commitment::COUNT];
    can[Commitment::Low.index()] = true;
    CharacterBrief {
        can,
        low: ThreatMoves::one(ThreatMove {
            damage: SWEEP_DAMAGE,
            guard_damage: 0,
            reach: 60,
            startup: SWEEP_STARTUP,
            active: SWEEP_ACTIVE,
            duration: SWEEP_STARTUP + SWEEP_ACTIVE + 16,
            stopped_standing: false,
            stopped_crouching: true,
            measured: true,
            ..ThreatMove::default()
        }),
        ..CharacterBrief::default()
    }
}

/// He sweeps three times in four, as the keep-out sweeper does at the player's rise.
fn sweeps() -> Distribution {
    let mut shares = [0; Commitment::COUNT];
    shares[Commitment::Nothing.index()] = (CERTAIN / 4) as u16;
    shares[Commitment::Low.index()] = (CERTAIN * 3 / 4) as u16;
    shares
}

/// A quick attack of the player's: landing in 5, as the residual's picks of 3 to 11 ticks did,
/// reaching him and taking 20: against a sweep begun on the window it is worth about what the
/// residual's picks were (+96).
fn quick_attack() -> Prospect {
    let startup = 5;
    Prospect {
        index: 0,
        preparation: Preparation::None,
        mine: Mine {
            lands_in: startup,
            free_in: startup + 16,
            prepared_in: 0,
            advance: 0,
            ends_nearer: 0,
            grounded_for: NEVER,
            touchdown: None,
        },
        reaches: super::SURE,
        guess: Default::default(),
        damage: 20,
        guard_damage: 5,
        startup,
        after_startup: 16,
        recovery: 12,
        low: false,
        from_the_air: false,
        throw: false,
        fired: false,
        reaches_up: false,
        power_cost: 0,
        uncertainty: 0,
        complex: false,
        untried: false,
        measured: true,
        travel: 0,
        moving: None::<Moving>,
        start: None,
        landing_priced_apart: None,
        touch_given: None,
        finishing: false,
    }
}

/// The scores of the low guard and of the quick attack, on the hardest level's first free tick
/// of a rise, him in reach and seen free a whole delay ago; and what each is worth against a
/// sweep alone.
fn rise_scores() -> (i32, i32, i32, i32) {
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let nothing_known = MoveCatalog::empty();
    let sight = sight();
    let situation = Situation::read(
        &sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        difficulty.observation_delay as i32,
        &nothing_known,
        &Watched::default(),
    );
    let my_brief = CharacterBrief::of(&nothing_known);
    let their_brief = sweeping();
    let planner = Planner {
        situation: &situation,
        context: TacticalContext::new(true, false, false),
        mine: &nothing_known,
        my_brief: &my_brief,
        their_brief: &their_brief,
        their_moves: None,
        difficulty,
        experiences: &MoveExperiences::default(),
        contact: &crate::ContactRecord::default(),
        retrying: false,
        values: None,
        their_shares: Shares::of(sweeps()),
        my_life: LifeScale::of(situation.me.life_maximum),
        their_life: LifeScale::of(situation.their_life_maximum),
        cancels_made: 0,
        rotation: 0,
        uses_modes: true,
        rested: &Rested::NOTHING,
        rested_moves: &crate::RestedMoves::NONE,
        willing: Willingness::WHOLE,
        caution_spent: false,
        tick: 0,
        landing_rates: None,
        their_stand: None,
        verdicts: &crate::WayVerdicts::NONE,
    };
    let opposition = planner.opposition();
    let guard = planner
        .plain_candidate(&opposition, Action::GuardLow)
        .expect("a low guard")
        .known_score;
    let attack = planner.move_candidate(&opposition, &quick_attack()).known_score;
    let sweep = Response::Begins(Commitment::Low);
    let motion = planner.plain_motion(Action::GuardLow, 0);
    let guard_against = planner
        .plain_against(&opposition, Action::GuardLow, motion, sweep)
        .worth();
    let punished = planner.punished_when_guarded(&opposition, &quick_attack());
    let attack_against = planner
        .move_against(&opposition, &quick_attack(), punished, sweep)
        .worth();
    (guard, attack, guard_against, attack_against)
}

#[test]
fn on_the_first_free_tick_of_a_rise_a_sweep_begun_before_it_makes_the_low_guard_the_better() {
    // His sweep, a 9-tick start-up, begun 7 ticks before the free tick, lies among the unseen
    // places of a sight a whole delay old; the window alone would let it begin only from now
    // on, when the quick attack lands first.
    assert_eq!(contact_tick(-7, SWEEP_STARTUP, SWEEP_ACTIVE), Some(2));
    let (guard, attack, guard_low, attack_low) = rise_scores();
    assert!(guard_low > attack_low, "{guard_low} {attack_low}");
    assert!(guard > attack, "the low guard scores above: {guard} {attack}");
}

/// Hittable anywhere, as someone on the ground is.
fn on_the_ground(_: i32) -> Option<bool> {
    Some(true)
}

#[test]
fn walking_into_an_attack_already_active_and_one_unit_short_now_meets_it() {
    // Begun 10 ago, a 9-tick start-up with 4 active ticks: active from 1 ago until 3 from now.
    // One unit short now, the walk covers a unit a tick: in reach from 1 on, which its first
    // active tick from now alone would miss.
    let walking = |tick: i32| 1 <= tick;
    assert_eq!(contact_tick(-10, 9, 4), Some(0));
    assert_eq!(past_contact(-10, 9, 4, walking, on_the_ground), Some(1));
    // Still in start-up, begun 3 ago: active from 6 to 10 from now, the walk in reach from 8.
    let later = |tick: i32| 8 <= tick;
    assert_eq!(past_contact(-3, 9, 4, later, on_the_ground), Some(8));
}

#[test]
fn a_low_active_from_before_touchdown_to_after_meets_a_landing() {
    // Up from 3, down at 10: a low hits along the ground before and from touchdown on.
    let jumping = |tick: i32| Some(!(3..10).contains(&tick));
    let reaches = |_: i32| true;
    // Begun 2 ago, a 9-tick start-up with 6 active ticks: active from 7 to 13 from now. Its
    // first active tick is in the air, where a low misses: it meets him at touchdown.
    assert_eq!(jumping(7), Some(false));
    assert_eq!(past_contact(-2, 9, 6, reaches, jumping), Some(10));
    // Active now and on: met now, before the jump is up; out of reach until it is up, at touchdown.
    assert_eq!(past_contact(-12, 9, 14, reaches, jumping), Some(0));
    let from_three = |tick: i32| 3 <= tick;
    assert_eq!(past_contact(-12, 9, 14, from_three, jumping), Some(10));
    // Over before touchdown: nothing.
    assert_eq!(past_contact(-2, 9, 2, reaches, jumping), None);
}

#[test]
fn standing_in_reach_or_out_of_it_throughout_a_past_start_meets_on_its_first_active_tick_or_never() {
    for begun in -24..0 {
        for (lands_after, active) in [(9, 4), (3, 1), (15, 8), (0, 0)] {
            let standing = |_: i32| true;
            let away = |_: i32| false;
            assert_eq!(
                past_contact(begun, lands_after, active, standing, on_the_ground),
                contact_tick(begun, lands_after, active),
                "{begun} {lands_after} {active}"
            );
            assert_eq!(past_contact(begun, lands_after, active, away, on_the_ground), None);
        }
    }
}

#[test]
fn where_nothing_says_where_he_is_a_past_start_meets_him_on_its_first_active_tick_from_now() {
    let unknown = |_: i32| None;
    let walking = |tick: i32| 1 <= tick;
    assert_eq!(past_contact(-10, 9, 4, walking, unknown), None);
    let standing = |_: i32| true;
    assert_eq!(past_contact(-10, 9, 4, standing, unknown), Some(0));
}

#[test]
fn the_starts_before_now_asked_together_come_to_what_each_comes_to_by_itself() {
    // Where he is in reach: from a tick on, until one, on every other tick, nowhere, everywhere.
    let reaches: [&dyn Fn(i32) -> bool; 5] = [
        &|tick| tick >= 3,
        &|tick| tick < 5,
        &|tick| tick % 2 == 1,
        &|_| false,
        &|_| true,
    ];
    // Where he can be hit: on the ground throughout, up from 3 and down at 10 with a landing
    // measured or not, up already, and up from 2 to 4 only.
    let hittable: [&dyn Fn(i32) -> Option<bool>; 5] = [
        &|_| Some(true),
        &|tick| Some(!(3..10).contains(&tick)),
        &|tick| {
            if tick < 3 {
                Some(true)
            } else if tick < 10 {
                Some(false)
            } else {
                None
            }
        },
        &|_| None,
        &|tick| Some(!(2..4).contains(&tick)),
    ];
    for reaches_at in reaches {
        for hittable_at in hittable {
            for lands_after in 0..16 {
                for active in 0..10 {
                    let mut together = PastContacts::new(lands_after, active, reaches_at, hittable_at);
                    for begun in -24..0 {
                        assert_eq!(
                            together.of(begun),
                            past_contact(begun, lands_after, active, reaches_at, hittable_at),
                            "{begun} {lands_after} {active}"
                        );
                    }
                }
            }
        }
    }
}
