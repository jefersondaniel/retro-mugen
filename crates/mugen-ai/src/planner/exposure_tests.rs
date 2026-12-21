//! What a plain action is exposed to while it can't answer, and what a guard does against a
//! low move that was watched, on sights written here.

use mugen_characters::MoveCatalog;
use mugen_expressions::{MoveType, StateType};
use mugen_random::Random;

use super::{Moving, Outcome, Planner, Prospect, Response};
use crate::exchange::{Mine, NEVER};
use crate::planner_tests::sight;
use crate::recent_starts::Rested;
use crate::watched_moves::{Met, ReachSeen, Sighting, WatchedMoves};
use crate::willingness::Willingness;
use crate::{
    Action, BodySight, CharacterBrief, Commitment, Difficulty, Distribution, LifeScale, MoveExperiences, MoveKey,
    Preparation, Shares, Sight, Situation, Spot, TacticalContext, ThreatMove, ThreatMoves, Watched, WatchedOf, CERTAIN,
    HIGHEST_LEVEL, MOTION_FRACTION, NO_ACTION_SHOWN,
};

/// What the opponent's strike reaches from its axis, and takes, in thousandths of a life bar.
const STRIKE_REACH: i32 = 60;
const STRIKE_DAMAGE: i32 = 80;
/// A strike quicker than the hardest level sees anything, and one slower than it answers.
const QUICK_STARTUP: i32 = 5;
const SLOW_STARTUP: i32 = 20;
/// How far short of the player's body the strike falls where these tests put the opponent:
/// less than a few ticks of walking.
const SHORT_BY: i32 = 5;

/// An opponent whose only attack is a strike that starts up in `startup` ticks.
fn striking_in(startup: i32) -> CharacterBrief {
    let mut can = [false; Commitment::COUNT];
    can[Commitment::Strike.index()] = true;
    CharacterBrief {
        can,
        strike: ThreatMoves::one(ThreatMove {
            damage: STRIKE_DAMAGE,
            reach: STRIKE_REACH,
            startup,
            active: 3,
            duration: startup + 15,
            stopped_standing: true,
            stopped_crouching: true,
            measured: true,
            ..ThreatMove::default()
        }),
        ..CharacterBrief::default()
    }
}

/// An opponent expected to strike every time.
fn striking() -> Distribution {
    let mut shares = [0; Commitment::COUNT];
    shares[Commitment::Strike.index()] = CERTAIN as u16;
    shares
}

/// `sight` with the opponent standing at `x`.
fn opponent_at(x: i32, body: BodySight) -> Sight {
    let mut sight = sight();
    for enemy in sight.enemies.iter_mut().flatten() {
        enemy.shown.body = BodySight {
            spot: Spot { x, y: 0 },
            facing_left: true,
            in_own_states: true,
            ..body
        };
    }
    sight
}

/// Runs `then` on the planner of the hardest level in `sight`, against `their_brief`,
/// expecting `expected`, having watched what `watched` says.
fn with_planner<R>(
    sight: &Sight,
    their_brief: &CharacterBrief,
    expected: Distribution,
    watched: &Watched,
    then: impl FnOnce(&Planner) -> R,
) -> R {
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let nothing_known = MoveCatalog::empty();
    let situation = Situation::read(
        sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        difficulty.observation_delay as i32,
        &nothing_known,
        watched,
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
        contact: &crate::ContactRecord::default(),
        retrying: false,
        values: None,
        their_shares: Shares::of(expected),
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

/// Where the opponent stands for its strike to fall [`SHORT_BY`] short of the player's body.
fn just_out_of_reach(their_brief: &CharacterBrief) -> i32 {
    let first = 100;
    let short_by = with_planner(
        &opponent_at(first, BodySight::default()),
        their_brief,
        striking(),
        &Watched::default(),
        |planner| {
            planner.opposition().kinds[Commitment::Strike.index()].known()[0]
                .theirs
                .short_by
        },
    );
    first - short_by + SHORT_BY
}

/// What `action`, taking its player toward the opponent at its own pace, is expected to take
/// off the player against a strike begun on any tick of the window.
fn taken_by(action: Action, their_brief: &CharacterBrief) -> i32 {
    let x = just_out_of_reach(their_brief);
    with_planner(
        &opponent_at(x, BodySight::default()),
        their_brief,
        striking(),
        &Watched::default(),
        |planner| {
            let speeds = planner.situation.me.speeds;
            let pace = match action {
                Action::WalkForward => speeds.walk_forward as i32,
                Action::JumpForward => speeds.jump_forward as i32,
                _ => 0,
            };
            let opposition = planner.opposition();
            let motion = planner.plain_motion(action, pace);
            planner
                .plain_against(&opposition, action, motion, Response::Begins(Commitment::Strike))
                .taken
        },
    )
}

#[test]
fn a_jump_is_exposed_for_its_whole_flight_and_a_walk_only_until_it_could_stop_and_answer() {
    // A strike slower than the level answers what it sees: a walk in stops and guards every
    // one begun from now on; only one begun unseen before the decision can still find it.
    let slow = striking_in(SLOW_STARTUP);
    let walk = taken_by(Action::WalkForward, &slow);
    // A jump in can't take itself back once it is up: the same strike finds it on the way.
    let jump = taken_by(Action::JumpForward, &slow);
    assert!(jump > walk, "{jump} {walk}");
}

#[test]
fn a_walk_that_ends_within_reach_of_a_quick_attack_not_yet_begun_is_charged_for_standing_there() {
    let quick = striking_in(QUICK_STARTUP);
    // Waiting where it is, the strike falls short of it.
    assert_eq!(taken_by(Action::Wait, &quick), 0);
    // Walked in, it stands within reach of a strike quicker than it answers anything.
    assert!(taken_by(Action::WalkForward, &quick) > 0);
}

/// How much nearer than its farthest a strike that carries its player reaches on its first
/// active tick, and for how many ticks it is active: as long as the level's delay and more.
const SWEEP: i16 = 100;
const SWEEP_ACTIVE: i32 = 20;

#[test]
fn a_walk_that_ends_where_a_strike_reaches_only_late_in_its_sweep_is_not_charged_for_its_first_tick() {
    let quick = striking_in(QUICK_STARTUP);
    let mut sweeping = quick.clone();
    sweeping.strike.moves[0].sweep = SWEEP;
    sweeping.strike.moves[0].active = SWEEP_ACTIVE;
    // Reaching there at once, it finds the walk standing where it ended.
    assert!(taken_by(Action::WalkForward, &quick) > 0);
    // Reaching there only at the end of its sweep, it is seen coming and guarded.
    assert_eq!(taken_by(Action::WalkForward, &sweeping), 0);
}

/// The state and action of a low move these tests watch.
const LOW_STATE: i32 = 400;
const LOW_ACTION: i32 = 400;

/// A low move hitting through a standing guard, as one sighting showed it: slow enough that
/// the hardest level sees it before it lands.
fn low_hit() -> Sighting {
    Sighting {
        key: MoveKey::of_body(LOW_STATE, LOW_ACTION),
        then_action: NO_ACTION_SHOWN,
        seen_at: 1,
        startup: Some(20),
        reach: Some(ReachSeen {
            forward: 70,
            top: -20,
            bottom: 0,
        }),
        active: Some(3),
        length: Some(40),
        damage_on_hit: Some(90),
        met: Met::THROUGH_A_STANDING_GUARD.with(Met::HIT_STANDING),
        ..Sighting::default()
    }
}

#[test]
fn a_crouching_guard_is_chosen_as_itself_against_a_low_move_that_was_watched() {
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let mut table = WatchedMoves::default();
    for _ in 0..needed {
        table.record(&low_hit());
    }
    let watched = Watched {
        moves: WatchedOf {
            moves: Some(&table),
            under_way: Some(MoveKey::of_body(LOW_STATE, LOW_ACTION)),
            sightings_needed: needed,
            my_life_maximum: 1000,
        },
        ..Watched::default()
    };
    // Seen as it began, near: it is coming, low.
    let sight = opponent_at(
        50,
        BodySight {
            state: LOW_STATE,
            state_type: StateType::Crouching,
            move_type: MoveType::Attack,
            ..BodySight::default()
        },
    );
    let decision = with_planner(&sight, &striking_in(SLOW_STARTUP), striking(), &watched, |planner| {
        assert!(
            matches!(
                planner.situation.threat,
                crate::Threat::Incoming {
                    commitment: Commitment::Low,
                    ..
                }
            ),
            "{:?}",
            planner.situation.threat
        );
        planner.decide(&mut Random::new(1))
    });
    assert_eq!(decision.plan.action, Action::GuardLow);
}

/// A dash as a move of the player's catalog would be weighed: its buttons take `enter` ticks
/// to put in, it carries its player [`DASH_TRAVEL`] forward in its first tick, and its state
/// holds its player until `free_in`.
fn dash(enter: i32, free_in: i32) -> Prospect {
    Prospect {
        index: 0,
        preparation: Preparation::None,
        mine: Mine {
            lands_in: NEVER,
            free_in,
            prepared_in: 0,
            advance: 0,
            ends_nearer: 0,
            grounded_for: NEVER,
            touchdown: None,
        },
        reaches: 0,
        guess: Default::default(),
        damage: 0,
        guard_damage: 0,
        startup: 0,
        after_startup: 0,
        recovery: 0,
        low: false,
        from_the_air: false,
        throw: false,
        fired: false,
        reaches_up: false,
        power_cost: 0,
        uncertainty: 0,
        complex: true,
        untried: false,
        measured: true,
        travel: DASH_TRAVEL,
        moving: Some(Moving {
            travel: DASH_TRAVEL,
            ticks: free_in - enter,
            pace: DASH_TRAVEL * MOTION_FRACTION,
            leaves_the_ground: false,
        }),
        start: None,
        landing_priced_apart: None,
        touch_given: None,
        finishing: false,
    }
}

/// How far the dash of these tests carries its player, in game units, in its one tick.
const DASH_TRAVEL: i32 = 27;
/// The ticks its buttons take, and those until its player is free: a dash that travels in
/// one tick and holds its player three more.
const DASH_ENTER: i32 = 3;
const DASH_FREE_IN: i32 = 5;
/// What the shot of these tests takes, in thousandths of the player's life.
const SHOT_DAMAGE: i32 = 75;

/// What a shot seen coming, landing in `lands_in`, comes to against the dash and against a
/// guard held from now, on the planner of the hardest level.
fn against_a_seen_shot(lands_in: i32) -> (Outcome, Outcome) {
    let shot = ThreatMove {
        damage: SHOT_DAMAGE,
        reach: 40,
        nearest: 40,
        sweep: 0,
        speed: 96,
        active: 1,
        duration: 90,
        stopped_standing: true,
        stopped_crouching: true,
        measured: true,
        ..ThreatMove::default()
    };
    with_planner(
        &opponent_at(300, BodySight::default()),
        &striking_in(SLOW_STARTUP),
        striking(),
        &Watched::default(),
        |planner| {
            let mut opposition = planner.opposition();
            opposition.seen = planner.against(&shot, Commitment::Ranged, 0);
            opposition.seen.theirs.short_by = opposition.seen.theirs.short_by.min(0);
            let seen = Response::Seen {
                commitment: Commitment::Ranged,
                ticks: lands_in,
            };
            let dashed = planner.move_against(&opposition, &dash(DASH_ENTER, DASH_FREE_IN), 0, seen);
            let motion = planner.plain_motion(Action::GuardBack, 0);
            let guarded = planner.plain_against(&opposition, Action::GuardBack, motion, seen);
            (dashed, guarded)
        },
    )
}

#[test]
fn a_dash_into_a_seen_shot_landing_while_it_holds_its_player_takes_the_shot_whole() {
    // It travels in one tick, and is still dashing when the shot lands in four.
    let (dashed, _) = against_a_seen_shot(DASH_FREE_IN - 1);
    assert_eq!(dashed.taken, SHOT_DAMAGE);
}

#[test]
fn a_dash_against_a_shot_landing_after_it_is_free_and_decided_again_is_answerable() {
    let next_decision = Difficulty::of_level(HIGHEST_LEVEL).decision_interval as i32;
    let later = DASH_FREE_IN.max(next_decision) + 2;
    let (dashed, _) = against_a_seen_shot(later);
    assert!(dashed.taken < SHOT_DAMAGE, "{}", dashed.taken);
}

#[test]
fn a_guard_held_now_against_a_shot_landing_before_the_next_decision_beats_the_dash() {
    let next_decision = Difficulty::of_level(HIGHEST_LEVEL).decision_interval as i32;
    let (dashed, guarded) = against_a_seen_shot(next_decision - 1);
    assert!(
        guarded.worth() > dashed.worth(),
        "{} against {}",
        guarded.worth(),
        dashed.worth()
    );
}
