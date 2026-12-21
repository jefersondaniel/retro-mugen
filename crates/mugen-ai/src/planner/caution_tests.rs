//! What a decision weighs once its player's allowance for caution is spent: idle options
//! aren't among it while something engaging is left to do, and nothing changes while a
//! response is needed now or its player doesn't think of attacking. On the character of
//! [`test_character`] against opponents written here.
//!
//! [`test_character`]: crate::test_character

use mugen_characters::MoveCatalog;
use mugen_random::Random;

use super::{Candidate, Decision, NothingEngaging, PickedInstead, Planner, MOST_CANDIDATES};
use crate::caution::is_idle_option;
use crate::planner_tests::{jumped_at, show, sight, standing_at};
use crate::recent_starts::{AttackStart, RecentStarts, RestRule, Rested, STARTS_REMEMBERED};
use crate::test_character::{catalog, move_to, MOTION_STATE, POWER_MOTION_STATE, PUNCH_STATE};
use crate::willingness::Willingness;
use crate::{
    Action, CharacterBrief, Commitment, ContactRecord, Difficulty, LifeScale, MoveExperiences, Plan, Preparation,
    RestedMoves, Shares, Sight, Situation, TacticalContext, ThreatMove, ThreatMoves, Watched, CERTAIN, HIGHEST_LEVEL,
};

/// How late the hardest level sees, in ticks.
const DELAY: i32 = 15;
/// Where an opponent stands in reach of the character's attacks, and where out of it, in game
/// units from the player.
const IN_REACH: i32 = 50;
const OUT_OF_REACH: i32 = 250;
/// How far the opponent's strike of [`far_hitter`] reaches: across where it stands out of reach.
const FAR_STRIKE_REACH: i32 = 300;

/// What a decision is made in: the sight, the opponent's brief (the character's own when
/// `None`), what it is expected to do for certain, what rests, whether the allowance is spent,
/// and what its player thinks of.
struct Setting<'a> {
    sight: Sight,
    theirs: Option<CharacterBrief>,
    expected: Commitment,
    rested: &'a Rested,
    spent: bool,
    willing: Willingness,
}

/// What `weigh` makes of the hardest level's planner on the test character in `setting`.
fn weighed<R>(mine: &MoveCatalog, setting: &Setting, weigh: impl FnOnce(&Planner) -> R) -> R {
    let sight = &setting.sight;
    let situation = Situation::read(
        sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        DELAY,
        mine,
        &Watched::default(),
    );
    let mut shares = [0; Commitment::COUNT];
    shares[setting.expected.index()] = CERTAIN as u16;
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let brief = CharacterBrief::of(mine);
    let their_brief = setting.theirs.clone().unwrap_or_else(|| brief.clone());
    let experiences = MoveExperiences::default();
    let planner = Planner {
        situation: &situation,
        context: TacticalContext::new(true, false, false),
        mine,
        my_brief: &brief,
        their_brief: &their_brief,
        their_moves: None,
        difficulty,
        experiences: &experiences,
        contact: &ContactRecord::default(),
        retrying: false,
        values: None,
        their_shares: Shares::of(shares),
        my_life: LifeScale::of(situation.me.life_maximum),
        their_life: LifeScale::of(situation.their_life_maximum),
        cancels_made: 0,
        rotation: 0,
        uses_modes: true,
        rested: setting.rested,
        rested_moves: &RestedMoves::NONE,
        willing: setting.willing,
        caution_spent: setting.spent,
        tick: 0,
        landing_rates: None,
        their_stand: None,
        verdicts: &crate::WayVerdicts::NONE,
    };
    weigh(&planner)
}

/// An opponent whose strike, low and attack from the air each take eight points of a hundred,
/// begun quickly: its strike, with the reach `strike_reach`, any guard stops.
fn hard_hitter(strike_reach: i32) -> CharacterBrief {
    let threat = |reach: i32, stopped_standing: bool, stopped_crouching: bool| {
        ThreatMoves::one(ThreatMove {
            damage: 80,
            reach,
            startup: 5,
            active: 3,
            duration: 20,
            stopped_standing,
            stopped_crouching,
            measured: true,
            ..ThreatMove::default()
        })
    };
    let near = IN_REACH + 10;
    CharacterBrief {
        can: [true; Commitment::COUNT],
        strike: threat(strike_reach, true, true),
        low: threat(near, false, true),
        air: threat(near, true, false),
        ..CharacterBrief::default()
    }
}

/// The hard hitter whose strike reaches from out of the character's reach.
fn far_hitter() -> CharacterBrief {
    hard_hitter(FAR_STRIKE_REACH)
}

/// An opponent standing `at`, doing nothing anyone sees.
fn idle_at(at: i32) -> Sight {
    let mut sight = sight();
    show(&mut sight, standing_at(at));
    sight
}

/// What rests once each of the attacks of `states` was started as often as the rule allows.
fn resting(mine: &MoveCatalog, states: &[i32]) -> Rested {
    let mut starts = RecentStarts::default();
    for state in states {
        let index = move_to(mine, *state);
        let start = AttackStart::of_catalog(Action::Move(index), mine).unwrap();
        for _ in 0..RestRule::FAIR.most_starts {
            starts.note(start, 0);
        }
    }
    starts.rested(0, &RestRule::FAIR).knowing(mine)
}

/// What rests once as many starts counted as are remembered: every attack.
fn all_resting(mine: &MoveCatalog) -> Rested {
    let punch = AttackStart::of_catalog(Action::Move(move_to(mine, PUNCH_STATE)), mine).unwrap();
    let mut starts = RecentStarts::default();
    for state in 0..STARTS_REMEMBERED as i32 {
        starts.note(AttackStart { state, ..punch }, 0);
    }
    starts.rested(0, &RestRule::FAIR).knowing(mine)
}

fn decided(mine: &MoveCatalog, setting: &Setting) -> Decision {
    weighed(mine, setting, |planner| planner.decide(&mut Random::new(1)))
}

/// An opponent standing idle in reach, expected to strike hard, with the character's strongest
/// attacks resting: what is left to attack with is worth less than a guard in doubt.
fn in_doubt(mine: &MoveCatalog, rested: &Rested, spent: bool) -> Decision {
    let setting = Setting {
        sight: idle_at(IN_REACH),
        theirs: None,
        expected: Commitment::Strike,
        rested,
        spent,
        willing: Willingness::WHOLE,
    };
    decided(mine, &setting)
}

#[test]
fn spent_in_reach_of_an_idle_opponent_it_sets_about_an_attack_and_with_some_left_may_still_guard() {
    let mine = catalog();
    let rested = resting(&mine, &[MOTION_STATE, POWER_MOTION_STATE, PUNCH_STATE]);
    let left = in_doubt(&mine, &rested, false);
    assert_eq!(left.plan.action, Action::GuardBack, "a guard in doubt is play");
    assert!(!left.caution.spent);
    let spent = in_doubt(&mine, &rested, true);
    assert!(spent.start.is_some(), "an attack: {:?}", spent.plan.action);
    assert!(spent.caution.spent && spent.caution.left_out);
    assert_eq!(spent.caution.picked_instead, Some(PickedInstead::Attack));
}

#[test]
fn spent_out_of_reach_it_comes_in() {
    let mine = catalog();
    let setting = |spent: bool| Setting {
        sight: idle_at(OUT_OF_REACH),
        theirs: Some(far_hitter()),
        expected: Commitment::Strike,
        rested: &Rested::NOTHING,
        spent,
        willing: Willingness::WHOLE,
    };
    let left = decided(&mine, &setting(false));
    assert!(is_idle_option(left.plan.action, &mine), "{:?}", left.plan.action);
    let spent = decided(&mine, &setting(true));
    assert!(
        matches!(spent.plan.action, Action::WalkForward | Action::JumpForward),
        "{:?}",
        spent.plan.action
    );
    assert_eq!(spent.caution.nothing_engaging, None);
}

#[test]
fn something_seen_coming_is_guarded_with_the_allowance_spent() {
    let mine = catalog();
    let setting = |spent: bool| Setting {
        sight: jumped_at(),
        theirs: Some(hard_hitter(IN_REACH + 10)),
        expected: Commitment::Low,
        rested: &Rested::NOTHING,
        spent,
        willing: Willingness::WHOLE,
    };
    let spent = decided(&mine, &setting(true));
    assert_eq!(spent.plan.action, Action::GuardBack);
    assert!(spent.caution.needed_now && !spent.caution.spent && !spent.caution.left_out);
    assert_eq!(
        spent,
        Decision {
            caution: spent.caution,
            ..decided(&mine, &setting(false))
        }
    );
}

#[test]
fn the_approach_plans_guard_is_a_response_needed_now() {
    let mine = catalog();
    let setting = Setting {
        sight: jumped_at(),
        theirs: Some(hard_hitter(IN_REACH + 10)),
        expected: Commitment::Low,
        rested: &Rested::NOTHING,
        spent: true,
        willing: Willingness::WHOLE,
    };
    let guard = weighed(&mine, &setting, |planner| planner.approach(crate::ApproachStep::Guard)).unwrap();
    assert!(matches!(guard.plan.action, Action::GuardBack | Action::GuardLow));
    assert!(guard.caution.needed_now);
}

#[test]
fn a_spell_it_does_not_think_of_attacking_in_decides_as_ever() {
    let mine = catalog();
    let rested = resting(&mine, &[MOTION_STATE, POWER_MOTION_STATE, PUNCH_STATE]);
    let setting = |spent: bool| Setting {
        sight: idle_at(IN_REACH),
        theirs: None,
        expected: Commitment::Strike,
        rested: &rested,
        spent,
        willing: Willingness::thinking_of(false, true),
    };
    let spent = decided(&mine, &setting(true));
    assert_eq!(spent, decided(&mine, &setting(false)));
    assert!(!spent.caution.spent && !spent.caution.left_out);
}

#[test]
fn with_every_attack_resting_within_reach_waiting_comes_back_and_goes_once_an_attack_can_be_made() {
    let mine = catalog();
    let everything = all_resting(&mine);
    let setting = |rested| Setting {
        sight: idle_at(IN_REACH),
        theirs: None,
        expected: Commitment::Nothing,
        rested,
        spent: true,
        willing: Willingness::WHOLE,
    };
    weighed(&mine, &setting(&everything), |planner| {
        let mut candidates = [Candidate::default(); MOST_CANDIDATES];
        let (count, _) = planner.weigh_all(&mut candidates);
        assert!(candidates[..count].iter().all(|candidate| candidate.start.is_none()));
        let (kept, note) = planner.keep_from_idling(&mut candidates, count);
        assert_eq!(kept, count, "nothing left out");
        assert_eq!(note.nothing_engaging, Some(NothingEngaging::WithinReach));
        assert!(candidates[..kept]
            .iter()
            .any(|candidate| candidate.plan.action == Action::Wait));
    });
    weighed(&mine, &setting(&Rested::NOTHING), |planner| {
        let mut candidates = [Candidate::default(); MOST_CANDIDATES];
        let (count, _) = planner.weigh_all(&mut candidates);
        let (kept, note) = planner.keep_from_idling(&mut candidates, count);
        assert_eq!(note.nothing_engaging, None);
        assert!(kept < count);
        let idle = |candidate: &Candidate| is_idle_option(candidate.plan.action, &mine);
        assert!(!candidates[..kept].iter().any(idle));
    });
}

#[test]
fn a_jump_in_or_a_change_of_mode_into_an_attack_is_never_left_out() {
    let mine = catalog();
    let punch = move_to(&mine, PUNCH_STATE);
    let candidate = |action: Action, preparation: Preparation| Candidate {
        plan: Plan {
            action,
            preparation,
            ..Plan::default()
        },
        ..Candidate::default()
    };
    let jump_in = Candidate {
        start: AttackStart::of_catalog(Action::Move(punch), &mine),
        ..candidate(Action::Move(punch), Preparation::JumpIn)
    };
    let entering = Candidate {
        leads_to_an_attack: true,
        ..candidate(Action::Move(punch), Preparation::TakeOff)
    };
    let setting = Setting {
        sight: idle_at(IN_REACH),
        theirs: None,
        expected: Commitment::Nothing,
        rested: &Rested::NOTHING,
        spent: true,
        willing: Willingness::WHOLE,
    };
    weighed(&mine, &setting, |planner| {
        let mut candidates = [Candidate::default(); MOST_CANDIDATES];
        let weighed = [
            candidate(Action::GuardBack, Preparation::None),
            jump_in,
            candidate(Action::Wait, Preparation::None),
            entering,
        ];
        candidates[..weighed.len()].copy_from_slice(&weighed);
        let (kept, note) = planner.keep_from_idling(&mut candidates, weighed.len());
        assert!(note.left_out);
        let left: Vec<_> = candidates[..kept]
            .iter()
            .map(|candidate| candidate.plan.preparation)
            .collect();
        assert_eq!(left, [Preparation::JumpIn, Preparation::TakeOff]);
    });
}
