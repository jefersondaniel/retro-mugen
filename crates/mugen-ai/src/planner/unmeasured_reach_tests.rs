//! What a move of its own player's whose reach nobody measured is taken to reach: as far as
//! what its character fires was measured to, now and then beyond, and as far as trying it bore
//! out against this opponent, on sights written here.

use mugen_characters::MoveCatalog;

use super::{Mine, Planner, Preparation, Prospect, PARTLY_UNKNOWN, SURE, UNMEASURED_REACH_LANDS};
use crate::contact::TouchedBy;
use crate::exchange::NEVER;
use crate::planner_tests::sight;
use crate::recent_starts::Rested;
use crate::willingness::Willingness;
use crate::{
    Action, BodySight, CharacterBrief, Commitment, ContactCell, ContactRecord, Difficulty, Distribution, LifeScale,
    MoveExperiences, Shares, Situation, Spot, TacticalContext, ThreatMove, ThreatMoves, Watched, CERTAIN,
    HIGHEST_LEVEL,
};

/// How far the farthest of what the player's character fires was measured to reach.
const MEASURED_SHOT_REACH: i32 = 300;
/// Four screens of the usual width away, in game units.
const FOUR_SCREENS: i32 = 4 * 640;
/// The move of these tests: the first of its catalog, placed where it lands, taking this much
/// of a life bar in thousandths, after its buttons and startup, holding its player as long as
/// a placed shot does.
const SHOT: u16 = 0;
const SHOT_DAMAGE: i32 = 80;
const ENTER_TICKS: i32 = 5;
const STARTUP: i32 = 10;
const LASTS: i32 = 66;
/// How many times the move is tried in the tests that try it.
const TRIES: usize = 4;

/// A character that fires one thing measured to reach [`MEASURED_SHOT_REACH`].
fn firing_brief() -> CharacterBrief {
    CharacterBrief {
        ranged: ThreatMoves::one(ThreatMove {
            reach: MEASURED_SHOT_REACH,
            startup: STARTUP,
            damage: SHOT_DAMAGE,
            measured: true,
            ..ThreatMove::default()
        }),
        ..CharacterBrief::default()
    }
}

/// An opponent expected to do nothing.
fn idle() -> Distribution {
    let mut shares = [0; Commitment::COUNT];
    shares[Commitment::Nothing.index()] = CERTAIN as u16;
    shares
}

/// Runs `then` on the planner of the hardest level with the opponent standing `away` from
/// the player, the player's character firing as [`firing_brief`] says, having tried its
/// moves against the opponent as `contact` says.
fn with_planner<R>(away: i32, contact: &ContactRecord, then: impl FnOnce(&Planner) -> R) -> R {
    with_planner_of(firing_brief(), away, contact, then)
}

/// As [`with_planner`], the player's character being as `my_brief` says.
fn with_planner_of<R>(
    my_brief: CharacterBrief,
    away: i32,
    contact: &ContactRecord,
    then: impl FnOnce(&Planner) -> R,
) -> R {
    let mut sight = sight();
    sight.left_edge = -2 * FOUR_SCREENS;
    sight.right_edge = 2 * FOUR_SCREENS;
    for enemy in sight.enemies.iter_mut().flatten() {
        enemy.shown.body = BodySight {
            spot: Spot { x: away, y: 0 },
            facing_left: true,
            in_own_states: true,
            ..BodySight::default()
        };
    }
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let nothing_known = MoveCatalog::empty();
    let situation = Situation::read(
        &sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        difficulty.observation_delay as i32,
        &nothing_known,
        &Watched::default(),
    );
    let their_brief = CharacterBrief::default();
    let planner = Planner {
        situation: &situation,
        context: TacticalContext::new(false, false, false),
        mine: &nothing_known,
        my_brief: &my_brief,
        their_brief: &their_brief,
        their_moves: None,
        difficulty,
        experiences: &MoveExperiences::default(),
        contact,
        retrying: false,
        values: None,
        their_shares: Shares::of(idle()),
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

/// The placed shot of these tests, whose reach nobody measured, as the planner weighs it
/// against someone `body_gap` away.
fn unmeasured_shot(planner: &Planner, body_gap: i32) -> Prospect {
    let lands_in = ENTER_TICKS + STARTUP;
    Prospect {
        index: SHOT,
        preparation: Preparation::None,
        mine: Mine {
            lands_in,
            free_in: ENTER_TICKS + LASTS,
            prepared_in: 0,
            advance: 0,
            ends_nearer: 0,
            grounded_for: NEVER,
            touchdown: None,
        },
        reaches: planner
            .reaching(SHOT, TouchedBy::Fired, planner.unmeasured_reach_lands(body_gap))
            .chance,
        guess: Default::default(),
        damage: SHOT_DAMAGE,
        guard_damage: 0,
        startup: STARTUP,
        after_startup: LASTS - STARTUP,
        recovery: LASTS - STARTUP,
        low: false,
        from_the_air: false,
        throw: false,
        fired: true,
        reaches_up: false,
        power_cost: 0,
        uncertainty: PARTLY_UNKNOWN,
        complex: true,
        untried: false,
        measured: false,
        travel: 0,
        moving: None,
        start: None,
        landing_priced_apart: None,
        touch_given: None,
        finishing: false,
    }
}

/// What the shot and a walk in score from `away`, having tried the shot as `contact` says.
fn shot_and_walk(away: i32, contact: &ContactRecord) -> (i32, i32) {
    with_planner(away, contact, |planner| {
        let opposition = planner.opposition();
        let shot = unmeasured_shot(planner, planner.situation.body_gap());
        let shot_score = planner.move_candidate(&opposition, &shot).score;
        let walk = planner
            .plain_candidate(&opposition, Action::WalkForward)
            .expect("the player is free to walk");
        (shot_score, walk.score)
    })
}

/// What was seen of the shot tried [`TRIES`] times from `away`, touching `touched` of them.
fn tried(away: i32, touched: usize) -> ContactRecord {
    let promised = with_planner(away, &ContactRecord::default(), |planner| {
        planner.unmeasured_reach_lands(planner.situation.body_gap())
    });
    let mut contact = ContactRecord::default();
    for attempt in 0..TRIES {
        let cell = ContactCell::of(false, promised);
        contact.touched_or_missed(SHOT, cell, TouchedBy::Fired, promised, attempt < touched);
    }
    contact
}

#[test]
fn what_was_never_measured_lands_now_and_then_beyond_what_its_kind_was_measured_to_reach() {
    with_planner(FOUR_SCREENS, &ContactRecord::default(), |planner| {
        assert_eq!(planner.unmeasured_reach_lands(FOUR_SCREENS), UNMEASURED_REACH_LANDS);
        assert_eq!(planner.unmeasured_reach_lands(MEASURED_SHOT_REACH / 2), SURE);
    });
}

/// A character with nothing fired that was measured, whose strikes, lows and throws were
/// measured to reach `limbs`.
fn limbs_only_brief(limbs: i32) -> CharacterBrief {
    let limb = || {
        ThreatMoves::one(ThreatMove {
            reach: limbs,
            startup: STARTUP,
            damage: SHOT_DAMAGE,
            measured: true,
            ..ThreatMove::default()
        })
    };
    CharacterBrief {
        strike: limb(),
        low: limb(),
        throw: limb(),
        ..CharacterBrief::default()
    }
}

#[test]
fn how_far_its_limbs_reach_says_nothing_of_what_it_fires() {
    let lands_with = |brief: CharacterBrief, body_gap: i32| {
        with_planner_of(brief, body_gap, &ContactRecord::default(), |planner| {
            planner.unmeasured_reach_lands(body_gap)
        })
    };
    let near = MEASURED_SHOT_REACH / 2;
    for limbs in [near / 2, FOUR_SCREENS] {
        assert_eq!(
            lands_with(limbs_only_brief(limbs), near),
            UNMEASURED_REACH_LANDS,
            "limbs reaching {limbs}"
        );
        let mut firing = firing_brief();
        firing.strike = limbs_only_brief(limbs).strike;
        assert_eq!(lands_with(firing, near), SURE, "limbs reaching {limbs}");
        let mut firing = firing_brief();
        firing.low = limbs_only_brief(limbs).low;
        firing.throw = limbs_only_brief(limbs).throw;
        assert_eq!(
            lands_with(firing, FOUR_SCREENS),
            UNMEASURED_REACH_LANDS,
            "limbs reaching {limbs}"
        );
    }
}

#[test]
fn an_unmeasured_shot_from_four_screens_away_is_not_chosen_over_walking_in() {
    let (shot, walk) = shot_and_walk(FOUR_SCREENS, &ContactRecord::default());
    assert!(walk > shot, "walking in scores {walk}, the shot {shot}");
}

#[test]
fn an_unmeasured_shot_that_came_out_and_touched_nothing_is_chosen_less() {
    let near = MEASURED_SHOT_REACH / 2;
    let (untried, _) = shot_and_walk(near, &ContactRecord::default());
    let (missed, _) = shot_and_walk(near, &tried(near, 0));
    assert!(missed < untried, "after missing it scores {missed}, untried {untried}");
    let reaches = with_planner(near, &tried(near, 0), |planner| {
        planner
            .reaching(SHOT, TouchedBy::Fired, planner.unmeasured_reach_lands(near))
            .chance
    });
    assert!(reaches <= SURE * 37 / 100, "{reaches} of {SURE} after {TRIES} misses");
}

#[test]
fn an_unmeasured_shot_seen_to_touch_wherever_it_was_tried_is_priced_higher_up_to_twice_its_guess() {
    let reach = |contact: &ContactRecord| {
        with_planner(FOUR_SCREENS, contact, |planner| {
            planner
                .reaching(SHOT, TouchedBy::Fired, planner.unmeasured_reach_lands(FOUR_SCREENS))
                .chance
        })
    };
    let (untried, touched) = (reach(&ContactRecord::default()), reach(&tried(FOUR_SCREENS, TRIES)));
    assert_eq!(untried, UNMEASURED_REACH_LANDS);
    assert!(touched > untried * 3 / 2, "{touched} of {SURE}, untried {untried}");
    assert!(touched <= 2 * untried, "{touched} of {SURE}, untried {untried}");
}
