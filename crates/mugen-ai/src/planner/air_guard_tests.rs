//! What holding back is taken to stop: as its player stands on the ground, and as it is in the
//! air when it is up there. An attack can be guarded one way and not the other, and the
//! fight guards it only the way the player is. On sights written here.

use mugen_characters::MoveCatalog;
use mugen_expressions::StateType;

use super::Planner;
use crate::planner_tests::sight;
use crate::recent_starts::Rested;
use crate::willingness::Willingness;
use crate::{
    Action, CharacterBrief, Commitment, Difficulty, LifeScale, MoveExperiences, Shares, Situation, TacticalContext,
    ThreatMove, ThreatMoves, Watched, CERTAIN, HIGHEST_LEVEL,
};

/// How high above the floor the player is when it is in the air, in game units: off the
/// ground, within reach of what the opponent strikes with.
const UP_BY: i32 = 40;

/// Which guards stop the opponent's strike.
#[derive(Clone, Copy)]
struct Guarded {
    standing: bool,
    in_the_air: bool,
}

const BOTH_WAYS: Guarded = Guarded {
    standing: true,
    in_the_air: true,
};
const ONLY_STANDING: Guarded = Guarded {
    standing: true,
    in_the_air: false,
};
const ONLY_IN_THE_AIR: Guarded = Guarded {
    standing: false,
    in_the_air: true,
};
const NEITHER: Guarded = Guarded {
    standing: false,
    in_the_air: false,
};

/// An opponent that strikes, guarded as `guarded` says, and is expected to every time.
fn striker(guarded: Guarded) -> CharacterBrief {
    let mut can = [false; Commitment::COUNT];
    can[Commitment::Strike.index()] = true;
    CharacterBrief {
        can,
        strike: ThreatMoves::one(ThreatMove {
            damage: 80,
            reach: 80,
            startup: 5,
            active: 3,
            duration: 20,
            stopped_standing: guarded.standing,
            stopped_crouching: guarded.standing,
            stopped_in_the_air: guarded.in_the_air,
            measured: true,
            ..ThreatMove::default()
        }),
        ..CharacterBrief::default()
    }
}

/// What holding back scores for a player `in_the_air` or on the ground, near an opponent that
/// strikes as [`striker`] says.
fn holding_back_scores(in_the_air: bool, guarded: Guarded) -> i32 {
    let mut sight = sight();
    if in_the_air {
        sight.me.body.state_type = StateType::Air;
        sight.me.body.spot.y = -UP_BY;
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
    let their_brief = striker(guarded);
    let mut expected = [0; Commitment::COUNT];
    expected[Commitment::Strike.index()] = CERTAIN as u16;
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
        willing: Willingness::WHOLE,
        caution_spent: false,
        tick: 0,
        landing_rates: None,
        their_stand: None,
        verdicts: &crate::WayVerdicts::NONE,
    };
    let opposition = planner.opposition();
    planner
        .plain_candidate(&opposition, Action::GuardBack)
        .expect("holding back can be done on the ground and in the air")
        .score
}

#[test]
fn holding_back_in_the_air_stops_what_a_guard_in_the_air_stops() {
    let scores = |guarded| holding_back_scores(true, guarded);
    let (guarded, hit) = (scores(BOTH_WAYS), scores(NEITHER));
    assert!(guarded > hit, "guarded {guarded}, hit {hit}");
    assert_eq!(scores(ONLY_IN_THE_AIR), guarded, "guarded only in the air");
    assert_eq!(scores(ONLY_STANDING), hit, "guarded only standing");
}

#[test]
fn holding_back_on_the_ground_stops_what_a_guard_standing_stops() {
    let scores = |guarded| holding_back_scores(false, guarded);
    let (guarded, hit) = (scores(BOTH_WAYS), scores(NEITHER));
    assert!(guarded > hit, "guarded {guarded}, hit {hit}");
    assert_eq!(scores(ONLY_STANDING), guarded, "guarded only standing");
    assert_eq!(scores(ONLY_IN_THE_AIR), hit, "guarded only in the air");
}
