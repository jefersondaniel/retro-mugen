//! What a player free on the ground thinks of across the screen from an opponent that fires:
//! guarding and walking in are both there, and guarding is left out only in a spell in which
//! defending doesn't occur to it. On sights written here.

use mugen_characters::MoveCatalog;

use super::{Candidate, Planner, MOST_CANDIDATES};
use crate::planner_tests::sight;
use crate::recent_starts::Rested;
use crate::willingness::Willingness;
use crate::{
    Action, BodySight, CharacterBrief, Commitment, Difficulty, Distribution, LifeScale, MoveExperiences, Shares,
    Situation, Spot, TacticalContext, ThreatMove, ThreatMoves, Watched, CERTAIN, HIGHEST_LEVEL,
};

/// Where the opponent stands, in game units from the player: across most of a screen, out of
/// reach of anything but what it fires.
const OPPONENT_AT: i32 = 500;
/// What it fires: as far as the screen, slowly, taking this much in life points.
const SHOT_REACH: i32 = 640;
const SHOT_STARTUP: i32 = 20;
const SHOT_SPEED: i16 = 64;
const SHOT_DAMAGE: i32 = 100;

/// An opponent that fires and does nothing else, expected to fire every time.
fn shooter() -> (CharacterBrief, Distribution) {
    let mut can = [false; Commitment::COUNT];
    can[Commitment::Ranged.index()] = true;
    let brief = CharacterBrief {
        can,
        ranged: ThreatMoves::one(ThreatMove {
            reach: SHOT_REACH,
            startup: SHOT_STARTUP,
            active: SHOT_STARTUP,
            duration: 2 * SHOT_STARTUP,
            speed: SHOT_SPEED,
            damage: SHOT_DAMAGE,
            stopped_standing: true,
            stopped_crouching: true,
            measured: true,
            ..ThreatMove::default()
        }),
        ..CharacterBrief::default()
    };
    let mut shares = [0; Commitment::COUNT];
    shares[Commitment::Ranged.index()] = CERTAIN as u16;
    (brief, shares)
}

/// The plain actions a player free on the ground, thinking of what `willing` says, keeps in
/// mind against the shooter.
fn thought_of(willing: Willingness) -> Vec<Action> {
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
    let my_brief = CharacterBrief::of(&nothing_known);
    let (their_brief, expected) = shooter();
    let planner = Planner {
        situation: &situation,
        context: TacticalContext::new(false, false, false),
        mine: &nothing_known,
        my_brief: &my_brief,
        their_brief: &their_brief,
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
        willing,
        caution_spent: false,
        tick: 0,
        landing_rates: None,
        their_stand: None,
        verdicts: &crate::WayVerdicts::NONE,
    };
    let mut candidates = [Candidate::default(); MOST_CANDIDATES];
    let (count, _) = planner.weigh_all(&mut candidates);
    let kept = planner.keep_what_is_thought_of(&mut candidates, count);
    candidates[..kept]
        .iter()
        .map(|candidate| candidate.plan.action)
        .collect()
}

#[test]
fn a_player_free_far_from_a_shooter_thinks_of_guarding_and_of_walking_in() {
    let actions = thought_of(Willingness::WHOLE);
    for action in [Action::GuardBack, Action::GuardLow, Action::WalkForward, Action::Wait] {
        assert!(actions.contains(&action), "{action:?} in {actions:?}");
    }
}

#[test]
fn guarding_is_left_out_only_in_a_spell_in_which_defending_does_not_occur_to_it() {
    let actions = thought_of(Willingness::thinking_of(true, false));
    assert!(!actions.contains(&Action::GuardBack), "{actions:?}");
    assert!(!actions.contains(&Action::GuardLow), "{actions:?}");
    assert!(actions.contains(&Action::WalkForward), "{actions:?}");
    assert!(actions.contains(&Action::Wait), "{actions:?}");
}
