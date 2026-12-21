//! What can meet a take-off's landing, priced at the take-off, on sights written here.

use mugen_characters::MoveCatalog;

use super::landing_exposure::{LandingSpan, SpanSource, PROBABILITY_ONE};
use super::{PlainMotion, Planner, Response, SURE};
use crate::contact::{ContactCell, ContactRecord, TouchedBy};
use crate::exchange::WINDOW;
use crate::landing_rates::{self, LandingRates, TakeOff};
use crate::planner_tests::sight;
use crate::recent_starts::Rested;
use crate::willingness::Willingness;
use crate::{
    Action, BodySight, CharacterBrief, Commitment, Difficulty, Distribution, LifeScale, MoveExperiences, Shares, Sight,
    Situation, Spot, TacticalContext, ThreatMove, ThreatMoves, Watched, CERTAIN, HIGHEST_LEVEL, LOWEST_LEVEL,
};

/// The keep-out sweep: starts up in 9 ticks, active 4.
const SWEEP_STARTUP: i32 = 9;
const SWEEP_ACTIVE: i32 = 4;
/// A low slow enough that some of the window's starts land in a plain jump's landing.
const SLOW_STARTUP: i32 = 30;
/// What a low takes when it hits and when it is guarded, in thousandths of a life bar.
const LOW_DAMAGE: i32 = 100;
const LOW_CHIP: i32 = 40;
/// How far a low reaches: well past where these tests stand the opponent, or short of it.
const FAR_REACH: i32 = 400;
const SHORT_REACH: i32 = 10;
/// The plain jump of a character whose jump wasn't measured lands this many ticks after it is asked for.
const DEFAULT_TOUCHDOWN: i32 = 44;
/// A walk fast enough to cover the far gap before the landing, in sixteenths of a unit a tick.
const WALKS_IN: i32 = 160;
/// The stock landing: four ticks until a crouching guard.
const STOCK_CROUCH_GUARD: i32 = 4;

/// An opponent whose only attack is a low starting up in `startup` ticks and reaching `reach`.
fn low_in(startup: i32, reach: i32) -> CharacterBrief {
    let mut can = [false; Commitment::COUNT];
    can[Commitment::Low.index()] = true;
    CharacterBrief {
        can,
        low: ThreatMoves::one(ThreatMove {
            damage: LOW_DAMAGE,
            guard_damage: LOW_CHIP,
            reach,
            startup,
            active: SWEEP_ACTIVE,
            duration: startup + 20,
            stopped_crouching: true,
            measured: true,
            ..ThreatMove::default()
        }),
        ..CharacterBrief::default()
    }
}

/// An opponent expected to begin a low every time.
fn sweeping() -> Distribution {
    let mut shares = [0; Commitment::COUNT];
    shares[Commitment::Low.index()] = CERTAIN as u16;
    shares
}

/// `sight` with the opponent standing at `x`.
fn opponent_at(x: i32) -> Sight {
    let mut sight = sight();
    for enemy in sight.enemies.iter_mut().flatten() {
        enemy.shown.body = BodySight {
            spot: Spot { x, y: 0 },
            facing_left: true,
            in_own_states: true,
            ..BodySight::default()
        };
    }
    sight
}

/// Runs `then` on the planner of the hardest level, the opponent at `x` with `their_brief`, with `contact`.
fn with_planner<R>(
    x: i32,
    their_brief: &CharacterBrief,
    contact: &ContactRecord,
    then: impl FnOnce(&Planner) -> R,
) -> R {
    with_planner_at(HIGHEST_LEVEL, x, their_brief, contact, then)
}

/// As [`with_planner`], at `level`.
fn with_planner_at<R>(
    level: i32,
    x: i32,
    their_brief: &CharacterBrief,
    contact: &ContactRecord,
    then: impl FnOnce(&Planner) -> R,
) -> R {
    let sight = opponent_at(x);
    let difficulty = Difficulty::of_level(level);
    let nothing_known = MoveCatalog::empty();
    let situation = Situation::read(
        &sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        difficulty.observation_delay as i32,
        &nothing_known,
        &Watched::default(),
    );
    let my_brief = CharacterBrief::of(&nothing_known);
    let planner = Planner {
        situation: &situation,
        context: TacticalContext::new(true, false, false),
        mine: &nothing_known,
        my_brief: &my_brief,
        their_brief,
        their_moves: None,
        difficulty,
        experiences: &MoveExperiences::default(),
        contact,
        retrying: false,
        values: None,
        their_shares: Shares::of(sweeping()),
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
    then(&planner)
}

/// Where these tests stand the opponent: near.
const NEAR: i32 = 100;
/// And far, beyond any reach but the far low's.
const FAR: i32 = 300;

fn stock_landing(touchdown: i32) -> LandingSpan {
    LandingSpan {
        touchdown,
        crouch_guard: STOCK_CROUCH_GUARD,
        act: 0,
        source: SpanSource::Stock,
    }
}

#[test]
fn the_starts_of_a_sweep_that_meet_a_jumps_landing_lie_past_the_window_and_are_counted() {
    let span = stock_landing(DEFAULT_TOUCHDOWN);
    // Begun from 32 its active ticks reach touchdown; begun by 38 it is active before a crouching guard.
    let starts = span.meeting_starts(Commitment::Low, SWEEP_STARTUP, SWEEP_ACTIVE);
    assert_eq!(starts, 32..39);
    assert_eq!(starts.len(), 7);
    assert!(starts.start >= WINDOW, "all past the exchange's window");
    // After a plain jump with control a throw can be met by nothing.
    assert!(span
        .meeting_starts(Commitment::Throw, SWEEP_STARTUP, SWEEP_ACTIVE)
        .is_empty());
    // A sure sweeper, one start a place: seven of the places its start may lie on.
    let brief = low_in(SWEEP_STARTUP, FAR_REACH);
    with_planner(NEAR, &brief, &ContactRecord::default(), |planner| {
        let opposition = planner.opposition();
        let exposure = planner.exposure(&opposition, span, |_, _, _, _| true, 0);
        assert_eq!(exposure.starts, [7, 0]);
        assert!(exposure.eligible);
        // Its one start lies on any of the window's ticks or the unseen ones before now.
        let places = opposition.kinds[Commitment::Low.index()].known()[0].theirs.positions() as i64;
        assert!(places > WINDOW as i64, "seen a delay ago, some of its places are past");
        assert_eq!(exposure.probability, PROBABILITY_ONE * 7 / places);
        assert_eq!(
            exposure.loss,
            opposition.kinds[Commitment::Low.index()].known()[0].damage
        );
        assert!(exposure.cost() > 0);
    });
}

#[test]
fn a_kind_that_cannot_reach_where_the_jump_lands_is_charged_nothing() {
    let short = low_in(SWEEP_STARTUP, SHORT_REACH);
    with_planner(FAR, &short, &ContactRecord::default(), |planner| {
        let opposition = planner.opposition();
        let span = planner
            .plain_jump_span(Action::JumpUp)
            .expect("a plain jump from the ground lands");
        assert_eq!(span.source, SpanSource::Stock, "nothing rehearsed: the stock numbers");
        let motion = planner.plain_motion(Action::JumpUp, 0);
        let exposure = planner.plain_landing(&opposition, span, motion);
        assert!(!exposure.eligible);
        assert_eq!(exposure.probability, 0);
        assert_eq!(exposure.points(), 0);
    });
    // The same low, from an opponent who can walk in before the landing, is charged: only for those starts.
    let walking = CharacterBrief {
        walk_forward: WALKS_IN,
        ..low_in(SWEEP_STARTUP, SHORT_REACH)
    };
    with_planner(FAR, &walking, &ContactRecord::default(), |planner| {
        let opposition = planner.opposition();
        let span = planner.plain_jump_span(Action::JumpUp).expect("lands");
        let exposure = planner.plain_landing(&opposition, span, planner.plain_motion(Action::JumpUp, 0));
        assert!(exposure.eligible && exposure.points() > 0);
        assert_eq!(
            exposure.walked_in, exposure.starts[0],
            "every start reaches by walking in"
        );
    });
    // The same low reaching there is charged.
    let far = low_in(SWEEP_STARTUP, FAR_REACH);
    with_planner(FAR, &far, &ContactRecord::default(), |planner| {
        let opposition = planner.opposition();
        let span = planner.plain_jump_span(Action::JumpUp).expect("lands");
        let exposure = planner.plain_landing(&opposition, span, planner.plain_motion(Action::JumpUp, 0));
        assert!(exposure.eligible && exposure.points() > 0);
    });
}

/// The jump-in's air move these tests record attempts of.
const AIR_MOVE: u16 = 5;

#[test]
fn a_jump_in_whose_move_was_seen_touching_is_charged_less_than_one_seen_never_touching() {
    let brief = low_in(SWEEP_STARTUP, FAR_REACH);
    let cell = ContactCell::of(false, SURE);
    let recorded = |touched: bool| {
        let mut record = ContactRecord::default();
        for _ in 0..6 {
            record.touched_or_missed(AIR_MOVE, cell, TouchedBy::Body, SURE, touched);
        }
        record
    };
    let cost_with = |record: &ContactRecord| {
        with_planner(NEAR, &brief, record, |planner| {
            let (touch, from_record) = planner.touch_chance(AIR_MOVE, cell, SURE, SURE);
            let opposition = planner.opposition();
            let span = LandingSpan {
                act: STOCK_CROUCH_GUARD,
                ..stock_landing(DEFAULT_TOUCHDOWN)
            };
            (
                planner.exposure(&opposition, span, |_, _, _, _| true, touch).cost(),
                touch,
                from_record,
            )
        })
    };
    let (touching, touch_high, from_record) = cost_with(&recorded(true));
    let (missing, touch_low, _) = cost_with(&recorded(false));
    assert!(from_record, "the move's own attempts are what is used");
    assert!(touch_high > touch_low);
    assert!(touching < missing, "{touching} against {missing}");
    // With no attempt of its own, a move whose reach is sure is never read as sure to touch.
    let (unproven, touch, from_record) = cost_with(&ContactRecord::default());
    assert!(!from_record);
    assert!(touch < SURE && unproven > 0);
}

/// `then` with `planner` as it would weigh at a level that doesn't price landings.
fn unpriced<R>(planner: &Planner, then: impl FnOnce(&Planner) -> R) -> R {
    let difficulty = Difficulty {
        weighs_landings: false,
        ..*planner.difficulty
    };
    then(&Planner {
        difficulty: &difficulty,
        ..*planner
    })
}

/// `planner`, weighing with what was learned of the opponent's landings as `rates` says.
fn learned<'a>(planner: &Planner<'a>, rates: Option<LandingRates>) -> Planner<'a> {
    Planner {
        landing_rates: rates,
        ..*planner
    }
}

#[test]
fn the_landing_term_of_the_valuation_is_left_out_where_the_price_is_charged_once() {
    // A slow low, some of whose starts in the window land while the jump lands: the valuation counts them
    // as guarded once the jump is down (what a guard lets through).
    let slow = low_in(SLOW_STARTUP, FAR_REACH);
    with_planner(NEAR, &slow, &ContactRecord::default(), |planner| {
        let opposition = planner.opposition();
        let span = planner.plain_jump_span(Action::JumpUp).expect("lands");
        let motion = planner.plain_motion(Action::JumpUp, 0);
        let taken = |left_out| {
            let motion = PlainMotion {
                landing_priced_apart: left_out,
                ..motion
            };
            planner
                .plain_against(&opposition, Action::JumpUp, motion, Response::Begins(Commitment::Low))
                .taken
        };
        let with_old = taken(None);
        let without = taken(Some(span));
        // Begun from 15 it lands once the jump is down and can be answered: guarded, the valuation says.
        // Begun 15 to 17 it lands before a crouching guard is possible (touchdown 44 + 4): those are the
        // landing's, priced at the take-off and left out here; begun from 18 it lands after, and stays.
        let known = opposition.kinds[Commitment::Low.index()].known()[0];
        let (chip, places) = (known.chip, known.theirs.positions());
        assert_eq!(with_old, chip * 9 / places, "the valuation's own landing term");
        assert_eq!(
            without,
            chip * 6 / places,
            "what lands after a crouching guard is possible stays"
        );
        // Scored: the unpriced score, less the old term, less the price; never both.
        let unpriced_jump =
            unpriced(planner, |planner| planner.plain_candidate(&opposition, Action::JumpUp)).expect("weighed");
        let priced = planner.plain_candidate(&opposition, Action::JumpUp).expect("weighed");
        let exposure = priced.exposure.expect("priced at its landing");
        let without_old_term = priced.score + exposure.points();
        assert!(
            without_old_term > unpriced_jump.score,
            "the old term was a charge: {without_old_term} {}",
            unpriced_jump.score
        );
        assert!(exposure.points() > 0);
        assert!(unpriced_jump.exposure.is_none(), "unpriced, nothing is priced");
    });
}

#[test]
fn with_nothing_observed_the_price_is_the_prior_and_swept_landings_raise_it() {
    let brief = low_in(SWEEP_STARTUP, FAR_REACH);
    with_planner(NEAR, &brief, &ContactRecord::default(), |planner| {
        let opposition = planner.opposition();
        let weigh = |rates: Option<LandingRates>| {
            learned(planner, rates)
                .plain_candidate(&opposition, Action::JumpForward)
                .expect("weighed")
        };
        let prior = weigh(None);
        let nothing_seen = weigh(Some(LandingRates::default()));
        assert_eq!(nothing_seen.score, prior.score);
        let exposure = nothing_seen.exposure.expect("priced");
        assert_eq!(exposure.priced, exposure.probability / 2, "half of its probability");
        assert_eq!(exposure.cost(), prior.exposure.expect("priced").cost());
        let mut swept = LandingRates::default();
        let cell = landing_rates::cell_of(TakeOff::Plain, false);
        assert_eq!(exposure.cell as usize, cell);
        for _ in 0..3 {
            swept.opportunity(cell, true);
        }
        let learned = weigh(Some(swept));
        let learned_exposure = learned.exposure.expect("priced");
        assert!(learned_exposure.priced > learned_exposure.probability);
        assert!(learned.score < prior.score);
    });
}

#[test]
fn at_the_easiest_level_a_landing_is_neither_priced_nor_learned_and_from_the_next_it_is() {
    let brief = low_in(SWEEP_STARTUP, FAR_REACH);
    let weigh = |level: i32| {
        with_planner_at(level, NEAR, &brief, &ContactRecord::default(), |planner| {
            let opposition = planner.opposition();
            let jump = |planner: &Planner| {
                planner
                    .plain_candidate(&opposition, Action::JumpForward)
                    .expect("weighed")
            };
            (
                planner.difficulty.weighs_landings,
                jump(planner),
                unpriced(planner, jump),
            )
        })
    };
    let (learns, jump, unpriced_jump) = weigh(LOWEST_LEVEL);
    assert!(!learns, "the easiest level learns no landing");
    assert!(jump.exposure.is_none(), "nor prices one");
    assert_eq!(jump.score, unpriced_jump.score);
    let (learns, jump, unpriced_jump) = weigh(LOWEST_LEVEL + 1);
    assert!(learns);
    assert!(jump.exposure.is_some(), "the next level prices it");
    assert_ne!(jump.score, unpriced_jump.score);
}

#[test]
fn with_k_hits_of_n_the_price_is_half_the_prior_plus_what_was_seen() {
    let brief = low_in(SWEEP_STARTUP, FAR_REACH);
    with_planner(NEAR, &brief, &ContactRecord::default(), |planner| {
        let opposition = planner.opposition();
        let cell = landing_rates::cell_of(TakeOff::Plain, false);
        // Two landings swept, then three let go.
        let mut rates = LandingRates::default();
        for hit in [true, true, false, false, false] {
            rates.opportunity(cell, hit);
        }
        let exposure = learned(planner, Some(rates))
            .plain_candidate(&opposition, Action::JumpForward)
            .expect("weighed")
            .exposure
            .expect("priced");
        let p0 = exposure.probability;
        assert!(p0 > 0);
        assert_eq!(exposure.priced, rates.estimate(cell, p0 / 2));
        // The same in plain numbers: (s·½·p0 + k) / (s + n), the counts in sixteenths of one.
        let (n, k) = rates.counts(cell);
        let one = landing_rates::ONE_COUNTED as f64;
        let (n, k) = (n as f64 / one, k as f64 / one);
        let s = landing_rates::PRIOR_STRENGTH as f64;
        let p0 = p0 as f64 / PROBABILITY_ONE as f64;
        let expected = (s * 0.5 * p0 + k) / (s + n);
        let priced = exposure.priced as f64 / PROBABILITY_ONE as f64;
        assert!((priced - expected).abs() < 0.001, "{priced} against {expected}");
        assert!(
            exposure.priced > exposure.probability / 2,
            "two swept landings raise it above its prior"
        );
    });
}
