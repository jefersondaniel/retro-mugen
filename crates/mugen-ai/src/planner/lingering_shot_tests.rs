//! A jump over something the opponent placed, against how long it stays: one that is gone
//! before the jump comes down is cleared, one watched to stay lands the jump in it, and one
//! that flies on is behind the player by then. On sights written here.

use mugen_characters::MoveCatalog;

use super::{Planner, Response};
use crate::planner_tests::sight;
use crate::recent_starts::Rested;
use crate::willingness::Willingness;
use crate::{
    Action, BodySight, CharacterBrief, Commitment, Difficulty, Distribution, LifeScale, MoveExperiences, Shares,
    Situation, Spot, TacticalContext, ThreatMove, Watched, CERTAIN, HIGHEST_LEVEL,
};

/// Where the opponent stands, in game units from the player: across half a screen.
const OPPONENT_AT: i32 = 300;
/// How far either way of the player's body what was placed reaches.
const PLACED_HALF_WIDTH: i32 = 30;
/// What it takes, in life points.
const SHOT_DAMAGE: i32 = 120;
/// Ticks it can hit for: a burst as a file gives it, and as long as one was watched to stay,
/// longer than any jump takes.
const BURST_TICKS: i32 = 3;
const WATCHED_TO_STAY_TICKS: i32 = 90;
/// Ticks until it lands, seen coming: a jump begun now is up by then.
const LANDS_IN: i32 = 10;
/// How fast a shot that flies on goes, in sixteenths of a game unit a tick.
const FLYING_SPEED: i32 = 64;

/// An opponent expected to do nothing more.
fn idle() -> Distribution {
    let mut shares = [0; Commitment::COUNT];
    shares[Commitment::Nothing.index()] = CERTAIN as u16;
    shares
}

/// What a jump straight up takes off the player, in thousandths of its life, against what the
/// opponent fired that lands on it in [`LANDS_IN`] ticks and hits for `active` ticks, going
/// `speed` sixteenths of a game unit a tick, or staying put.
fn jump_up_takes(active: i32, speed: i32) -> i32 {
    let mut sight = sight();
    for enemy in sight.enemies.iter_mut().flatten() {
        enemy.shown.body = BodySight {
            spot: Spot { x: OPPONENT_AT, y: 0 },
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
    let brief = CharacterBrief::of(&nothing_known);
    let planner = Planner {
        situation: &situation,
        context: TacticalContext::new(false, false, false),
        mine: &nothing_known,
        my_brief: &brief,
        their_brief: &brief,
        their_moves: None,
        difficulty,
        experiences: &MoveExperiences::default(),
        contact: &crate::ContactRecord::default(),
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
    let gap = situation.my_body_gap();
    let shot = ThreatMove {
        active,
        duration: active,
        reach: gap + PLACED_HALF_WIDTH,
        nearest: gap - PLACED_HALF_WIDTH,
        damage: SHOT_DAMAGE,
        speed: speed as i16,
        measured: true,
        ..ThreatMove::default()
    };
    let mut opposition = planner.opposition();
    opposition.seen = planner.against(&shot, Commitment::Ranged, 0);
    let seen = Response::Seen {
        commitment: Commitment::Ranged,
        ticks: LANDS_IN,
    };
    let motion = planner.plain_motion(Action::JumpUp, 0);
    planner.plain_against(&opposition, Action::JumpUp, motion, seen).taken
}

#[test]
fn a_jump_lands_in_what_was_placed_when_it_stays_and_clears_it_otherwise() {
    assert_eq!(
        jump_up_takes(BURST_TICKS, 0),
        0,
        "a burst is over before the jump is down"
    );
    assert!(
        jump_up_takes(WATCHED_TO_STAY_TICKS, 0) > 0,
        "what stays where it was put is still there when the jump comes down"
    );
    assert_eq!(
        jump_up_takes(WATCHED_TO_STAY_TICKS, FLYING_SPEED),
        0,
        "what flies on has gone past by then"
    );
}
