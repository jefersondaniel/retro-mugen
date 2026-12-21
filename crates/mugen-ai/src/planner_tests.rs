//! What a decision comes to, and what a whole computer player holds, on sights written here.
//!
//! The characters have no catalog, so the candidates are the plain actions, and the opponent's
//! brief is written out: what matters here is what is expected of the opponent, not what a
//! character's files say.

use mugen_characters::MoveCatalog;
use mugen_expressions::{MoveType, StateType};
use mugen_input::ButtonSet;
use mugen_random::Random;

use crate::planner::{Decision, Planner};
use crate::recent_starts::Rested;
use crate::test_character::Prepared;
use crate::willingness::Willingness;
use crate::CERTAIN;
use crate::{
    Action, Area, AttackStart, BodySight, BodySize, CharacterBrief, Commitment, ComputerPlayer, Difficulty,
    Distribution, EnemyBody, EnemyIdentity, EnemySight, LifeScale, Motion, MoveExperiences, OpponentHabits,
    OpponentSight, OwnSight, OwnSpeeds, Policy, RecentStarts, Shares, Sight, Situation, Spot, TacticalContext,
    ThreatMove, ThreatMoves, Watched, HIGHEST_LEVEL, LOWEST_LEVEL, STATE_BUDGET_BYTES,
};

/// How late the hardest level sees, in ticks.
const DELAY: i32 = 15;

/// The player at the middle of a wide screen, free to act, and an opponent standing in reach.
pub(crate) fn sight() -> Sight {
    Sight {
        me: OwnSight {
            body: BodySight::default(),
            size: BodySize { front: 16, height: 60 },
            speeds: OwnSpeeds {
                walk_forward: 38,
                walk_back: 35,
                jump_forward: 40,
            },
            control: true,
            life_maximum: 1000,
            ..OwnSight::default()
        },
        enemies: [Some(enemy_seen_as(THEM, &standing_at(50))), None],
        faced: THEM,
        left_edge: -300,
        right_edge: 300,
        ..Sight::default()
    }
}

/// The enemy the sights of these tests show and have their player face.
const THEM: EnemyIdentity = EnemyIdentity::new(1, 0);

/// The enemy named `identity`, shown as `seen` is.
fn enemy_seen_as(identity: EnemyIdentity, seen: &OpponentSight) -> EnemySight {
    EnemySight {
        identity,
        shown: EnemyBody {
            body: seen.body,
            area: seen.area,
            attack_area: seen.attack_area,
            power: seen.power,
            action: seen.action,
            stands_in: false,
            enemys_own_state: seen.body.state,
        },
        size: BodySize { front: 16, height: 60 },
        life_maximum: 1000,
        // A bar of three levels, as most characters have.
        power_maximum: 3000,
        damage_dealt: 0,
        computer_level: 0,
    }
}

/// Makes `sight` show the enemy it faces as `seen` is, with what else `seen` has that hits.
pub(crate) fn show(sight: &mut Sight, seen: OpponentSight) {
    let faced = sight.faced;
    for enemy in sight
        .enemies
        .iter_mut()
        .flatten()
        .filter(|enemy| enemy.identity == faced)
    {
        *enemy = enemy_seen_as(faced, &seen);
    }
    sight.hazards = seen.hazards;
}

pub(crate) fn standing_at(x: i32) -> OpponentSight {
    OpponentSight {
        body: BodySight {
            spot: Spot { x, y: 0 },
            facing_left: true,
            in_own_states: true,
            ..BodySight::default()
        },
        ..OpponentSight::default()
    }
}

/// An opponent that hits as hard from the ground, low and from the air: its strike any guard
/// stops, its low only one crouching, and what it does from the air only one standing.
fn their_brief() -> CharacterBrief {
    let threat = |stopped_standing: bool, stopped_crouching: bool| {
        ThreatMoves::one(ThreatMove {
            damage: 80,
            reach: 60,
            startup: 5,
            active: 3,
            duration: 20,
            stopped_standing,
            stopped_crouching,
            measured: true,
            ..ThreatMove::default()
        })
    };
    CharacterBrief {
        can: [true; Commitment::COUNT],
        strike: threat(true, true),
        low: threat(false, true),
        air: threat(true, false),
        ..CharacterBrief::default()
    }
}

fn near() -> TacticalContext {
    TacticalContext::new(true, false, false)
}

/// What is expected of an opponent taken to begin `habit` three times in four, and nothing
/// otherwise.
fn expecting(habit: Commitment) -> Distribution {
    let mut shares = [0; Commitment::COUNT];
    shares[Commitment::Nothing.index()] = (CERTAIN / 4) as u16;
    shares[habit.index()] = (CERTAIN * 3 / 4) as u16;
    shares
}

/// What the hardest level decides in [`sight`], expecting `expected`.
fn decision_expecting(expected: Distribution) -> Decision {
    decision_seeing(&sight(), expected)
}

/// What the hardest level decides in `sight`, expecting `expected`.
fn decision_seeing(sight: &Sight, expected: Distribution) -> Decision {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let situation = Situation::read(
        sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        DELAY,
        &nothing_known,
        &Watched::default(),
    );
    let their_brief = their_brief();
    let planner = Planner {
        situation: &situation,
        context: near(),
        mine: &nothing_known,
        my_brief: &CharacterBrief::of(&nothing_known),
        their_brief: &their_brief,
        their_moves: None,
        difficulty: Difficulty::of_level(HIGHEST_LEVEL),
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
    planner.decide(&mut Random::new(1))
}

/// Two seconds left on the clock of a round of 99, in ticks, and the ticks fought by then.
const LATE_TICKS_LEFT: i32 = 2 * 60;
const LATE_TICKS_FOUGHT: i32 = 99 * 60 - LATE_TICKS_LEFT;

/// [`sight`] late in a round nobody is about to be knocked out in: the player with `mine`
/// thousandths of its life left, the opponent with `theirs`, and two seconds on the clock.
fn late_in_a_round(mine: u16, theirs: u16) -> Sight {
    let mut sight = sight();
    sight.round_ticks_left = LATE_TICKS_LEFT;
    sight.round_ticks_fought = LATE_TICKS_FOUGHT;
    sight.me.body.life = mine;
    for enemy in sight.enemies.iter_mut().flatten() {
        enemy.shown.body.life = theirs;
    }
    sight
}

#[test]
fn a_player_the_clock_is_beating_does_not_stand_still() {
    let holds_still = |decision: Decision| {
        matches!(
            decision.plan.action,
            Action::Wait | Action::GuardBack | Action::GuardLow
        )
    };
    // Jumps are expected, and guarded: by a player with time on the clock, and by one the
    // clock is about to give the round to.
    let expected = expecting(Commitment::Jump);
    assert!(holds_still(decision_seeing(&sight(), expected)));
    assert!(holds_still(decision_seeing(&late_in_a_round(800, 700), expected)));
    // Behind with two seconds left, guarding is losing the round.
    assert!(!holds_still(decision_seeing(&late_in_a_round(700, 800), expected)));
    // A round with no time limit is lost to nothing but hits.
    let mut unlimited = late_in_a_round(700, 800);
    unlimited.round_ticks_left = -1;
    assert!(holds_still(decision_seeing(&unlimited, expected)));
    // Beside a partner, the clock gives the round to the side whose bars come to more:
    // ahead of the enemy it looks at, with a partner far behind, its side is behind, and
    // guarding is losing the round. (With its partner nearly out, what its side has left to
    // lose is so little that a jump begun unseen weighs more than the clock.)
    let mut its_side_behind = late_in_a_round(800, 700);
    its_side_behind.partner_life = Some(200);
    assert!(!holds_still(decision_seeing(&its_side_behind, expected)));
    // And behind that enemy with a partner that has lost nothing, its side is ahead.
    let mut its_side_ahead = late_in_a_round(700, 800);
    its_side_ahead.partner_life = Some(1000);
    assert!(holds_still(decision_seeing(&its_side_ahead, expected)));
}

#[test]
fn two_opponents_expected_differently_are_answered_differently_in_the_same_sight() {
    let after_jumps = decision_expecting(expecting(Commitment::Jump));
    let after_lows = decision_expecting(expecting(Commitment::Low));
    // The same sight, the same level, the same random numbers: only what is expected differs.
    assert_eq!(
        after_jumps.plan.action,
        Action::GuardBack,
        "what comes from the air is guarded standing"
    );
    assert_ne!(after_lows.plan.action, Action::GuardBack, "which a low gets under");
    assert_ne!(after_jumps.plan.action, after_lows.plan.action);

    // With nothing learned of how its actions fare, nothing corrects what it expects.
    let known = near().known_beforehand(&their_brief().can);
    let unlearned = decision_expecting(known);
    assert!(!unlearned.differs_from_unlearned);
    assert_eq!(decision_expecting(known), unlearned);
}

/// The sight of the tests with the opponent seen jumping in at its player, which is guarded.
pub(crate) fn jumped_at() -> Sight {
    let mut sight = sight();
    show(
        &mut sight,
        OpponentSight {
            body: BodySight {
                spot: Spot { x: 90, y: -40 },
                motion: Motion { x: -40, y: 0 },
                state: 50,
                state_type: StateType::Air,
                move_type: MoveType::Idle,
                in_own_states: true,
                ..BodySight::default()
            },
            ..OpponentSight::default()
        },
    );
    sight
}

#[test]
fn something_seen_coming_is_answered_whatever_is_expected() {
    // A jump seen on its way in is guarded standing even by a player that expects lows.
    let sight = jumped_at();
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let situation = Situation::read(
        &sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        DELAY,
        &nothing_known,
        &Watched::default(),
    );
    let their_brief = their_brief();
    let planner = Planner {
        situation: &situation,
        context: near(),
        mine: &nothing_known,
        my_brief: &CharacterBrief::of(&nothing_known),
        their_brief: &their_brief,
        their_moves: None,
        difficulty: Difficulty::of_level(HIGHEST_LEVEL),
        experiences: &MoveExperiences::default(),
        contact: &crate::ContactRecord::default(),
        retrying: false,
        values: None,
        their_shares: Shares::of(expecting(Commitment::Low)),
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
    assert_eq!(planner.decide(&mut Random::new(1)).plan.action, Action::GuardBack);
}

/// What the hardest level decides against an opponent standing `away` from it, expecting
/// `expected`.
fn decision_at(away: i32, expected: Distribution) -> Decision {
    decision_against(&their_brief(), away, expected)
}

/// What the hardest level decides against an opponent of `their_brief` standing `away` from
/// it, expecting `expected`.
fn decision_against(their_brief: &CharacterBrief, away: i32, expected: Distribution) -> Decision {
    decision_while(Willingness::WHOLE, their_brief, away, expected)
}

/// The same while its player thinks of what `willing` says.
fn decision_while(willing: Willingness, their_brief: &CharacterBrief, away: i32, expected: Distribution) -> Decision {
    let mut sight = sight();
    show(&mut sight, standing_at(away));
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let situation = Situation::read(
        &sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        DELAY,
        &nothing_known,
        &Watched::default(),
    );
    let planner = Planner {
        situation: &situation,
        context: near(),
        mine: &nothing_known,
        my_brief: &CharacterBrief::of(&nothing_known),
        their_brief,
        their_moves: None,
        difficulty: Difficulty::of_level(HIGHEST_LEVEL),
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
    planner.decide(&mut Random::new(1))
}

#[test]
fn a_move_that_does_not_reach_is_not_guarded_against() {
    let guards = |decision: Decision| matches!(decision.plan.action, Action::GuardBack | Action::GuardLow);
    // The opponent's strike reaches 60 from its axis, and the player's body 16 from its
    // own. At 50 apart a player that expects strikes guards; at 200 the same strike lands
    // on nobody, and guarding it would be standing still for nothing.
    assert!(guards(decision_at(50, expecting(Commitment::Strike))));
    assert!(!guards(decision_at(200, expecting(Commitment::Strike))));
}

#[test]
fn a_player_defending_doesnt_occur_to_neither_guards_nor_jumps_out_of_the_way() {
    let defends = |decision: Decision| {
        matches!(
            decision.plan.action,
            Action::GuardBack | Action::GuardLow | Action::JumpBack | Action::JumpUp
        )
    };
    let off_guard = Willingness::thinking_of(true, false);
    for habit in [
        Commitment::Strike,
        Commitment::Low,
        Commitment::Jump,
        Commitment::Ranged,
    ] {
        for away in [30, 50, 80, 120, 200] {
            let decision = decision_while(off_guard, &their_brief(), away, expecting(habit));
            assert!(!defends(decision), "{habit:?} from {away}: {:?}", decision.plan.action);
        }
    }
    // The same player thinking of it guards the strike that reaches.
    assert!(defends(decision_at(50, expecting(Commitment::Strike))));
}

#[test]
fn a_player_that_isnt_setting_about_an_attack_doesnt_jump_at_its_opponent() {
    let hesitating = Willingness::thinking_of(false, false);
    for habit in [
        Commitment::Strike,
        Commitment::Low,
        Commitment::Jump,
        Commitment::Ranged,
        Commitment::Nothing,
    ] {
        for away in [30, 50, 80, 120, 200, 320] {
            let decision = decision_while(hesitating, &their_brief(), away, expecting(habit));
            // Thinking of neither, all that is left is to wait or to walk in.
            assert!(
                matches!(decision.plan.action, Action::Wait | Action::WalkForward),
                "{habit:?} from {away}: {:?}",
                decision.plan.action
            );
        }
    }
}

#[test]
fn a_decision_counts_the_cells_that_stood_on_stand_ins() {
    // Seven plain actions against seven commitments. The opponent's brief was written out
    // as measured, but the player's own jump wasn't measured: its three jumps stand on
    // stand-ins.
    let decision = decision_at(50, near().known_beforehand(&their_brief().can));
    let commitments = Commitment::COUNT as u16;
    assert_eq!(decision.cells.weighed, 7 * commitments);
    assert!(decision.cells.unmeasured >= 3 * commitments);
    assert!(decision.cells.unmeasured < decision.cells.weighed);
}

/// Shows `player` the same opponent for `ticks`, and gives what it held on each.
pub(crate) fn play(player: &mut ComputerPlayer, ticks: usize, acting: bool) -> Vec<ButtonSet> {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let sight = sight();
    (0..ticks)
        .map(|_| player.step(&sight, nothing_known.lent(), [nothing_known.lent(); 2], acting))
        .collect()
}

#[test]
fn a_computer_player_fits_its_share_of_a_snapshot() {
    use std::mem::size_of;
    let size = size_of::<ComputerPlayer>();
    eprintln!("a computer player: {size} bytes of {STATE_BUDGET_BYTES}");
    // What it comes to, thing by thing, for whoever weighs what else could be kept.
    let record = size_of::<crate::EnemyRecord>();
    let kept = [
        ("of each enemy, all told", record),
        ("  its bodies on the last ticks", size_of::<crate::DelayedBodies>()),
        ("  how actions fared against it", size_of::<crate::ActionValues>()),
        ("  which catalog its character's brief is lent from", size_of::<u64>()),
        ("  its shares", size_of::<[Shares; TacticalContext::COUNT]>()),
        ("  its habits", size_of::<OpponentHabits>()),
        ("  the past situations with it", size_of::<crate::PastSituations>()),
        ("  what its moves were seen to do", size_of::<crate::WatchedMoves>()),
        ("    one variant of a move", size_of::<crate::WatchedMove>()),
        ("  the move it is seen in now", size_of::<crate::BodySighting>()),
        ("  what it committed to lately", size_of::<crate::CommitmentsSeen>()),
        ("    one commitment", size_of::<crate::CommittedMove>()),
        ("of every enemy", record * crate::ENEMIES_SEEN),
        ("the hazards of the last ticks", size_of::<crate::DelayedHazards>()),
        ("what its own moves turned out to do", size_of::<MoveExperiences>()),
        ("which catalog its own character's brief is lent from", size_of::<u64>()),
        ("the attacks it started lately", size_of::<RecentStarts>()),
        ("what its falls cost", size_of::<crate::FallCosts>()),
        ("following its enemies' moves", size_of::<crate::MoveWatching>()),
        (
            "the moves the enemy faced is expected to begin",
            size_of::<crate::ExpectedMoves>(),
        ),
        ("  those standing for one kind", size_of::<crate::KindStandIns>()),
        ("    one of them", size_of::<crate::StandIn>()),
        ("  its own last ticks", size_of::<crate::OwnTicks>()),
    ];
    for (what, bytes) in kept {
        eprintln!("{bytes:>6} bytes: {what}");
    }
    let named = record * crate::ENEMIES_SEEN
        + size_of::<crate::DelayedHazards>()
        + size_of::<MoveExperiences>()
        + size_of::<RecentStarts>()
        + size_of::<crate::FallCosts>()
        + size_of::<crate::MoveWatching>()
        + size_of::<crate::ExpectedMoves>();
    eprintln!("{:>6} bytes: everything else", size - named);
    eprintln!("{:>6} bytes: left of the budget", STATE_BUDGET_BYTES - size);
    assert!(size <= STATE_BUDGET_BYTES, "{size} bytes of {STATE_BUDGET_BYTES}");
}

#[test]
fn the_same_seed_plays_the_same_and_a_copy_goes_on_as_the_one_it_was_made_from() {
    let mut first = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    let mut second = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    assert_eq!(play(&mut first, 200, true), play(&mut second, 200, true));
    assert_eq!(first, second);
    // A copy taken part of the way, as a rollback's save is, holds everything that matters.
    let mut copy = first;
    assert_eq!(play(&mut first, 200, true), play(&mut copy, 200, true));
    assert_eq!(first, copy);
    let held = play(&mut first, 200, true);
    assert!(held.iter().any(|held| *held != ButtonSet::EMPTY), "it does something");
}

/// The sight of the tests with its own player being hit, without control, and losing
/// `taken` life points on the tick.
pub(crate) fn being_hit(taken: i32) -> Sight {
    let mut hit = sight();
    hit.me.control = false;
    hit.me.body.move_type = MoveType::BeingHit;
    hit.damage_taken = taken;
    hit
}

/// The sight of the tests with its own player getting up off the floor: no longer being
/// hit, and not free yet.
pub(crate) fn getting_up() -> Sight {
    let mut rising = sight();
    rising.me.control = false;
    rising.me.body.state_type = StateType::LyingDown;
    rising
}

/// Shows `player` `sight` for `ticks`, and gives what it held on each.
pub(crate) fn shown(player: &mut ComputerPlayer, sight: &Sight, ticks: usize) -> Vec<ButtonSet> {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    (0..ticks)
        .map(|_| player.step(sight, nothing_known.lent(), [nothing_known.lent(); 2], true))
        .collect()
}

#[test]
fn while_its_player_is_being_hit_it_decides_nothing_and_the_action_that_led_there_goes_on_being_charged() {
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, 300, true);
    let free = player.counters;
    assert!(free.decisions > 0);
    assert_eq!(free.decisions_free, free.decisions, "it stood free all along");
    assert_eq!(free.decisions_helpless, 0);
    assert!(!player.notes().decision.helpless);
    // Then it is hit for a long while, losing something on every tick.
    const HIT_TICKS: usize = 300;
    const TAKEN_A_TICK: i32 = 1;
    shown(&mut player, &being_hit(TAKEN_A_TICK), HIT_TICKS);
    let hit = player.counters;
    assert!(
        hit.decisions <= free.decisions + 1,
        "at most the one that was due as the hit came: {} then {}",
        free.decisions,
        hit.decisions
    );
    assert_eq!(hit.decisions_helpless, 0);
    assert_eq!(
        hit.wake_up_choices, 0,
        "what it chose for getting up isn't set about yet"
    );
    assert!(hit.outcomes <= free.outcomes + 1, "nothing new was summed up meanwhile");
    assert!(hit.cells_weighed > free.cells_weighed, "what to do once up was weighed");
    // Control comes back: the action that led to the hit is summed up with all it took, and
    // what was chosen for getting up is what it sets about.
    play(&mut player, 1, true);
    let up = player.counters;
    assert_eq!(up.outcomes, hit.outcomes + 1);
    assert!(
        player.notes().outcome.taken >= (HIT_TICKS as i32 - 30) * TAKEN_A_TICK,
        "it took {}",
        player.notes().outcome.taken
    );
    assert_eq!(up.decisions, hit.decisions + 1);
    assert_eq!(up.wake_up_choices, 1);
    assert_eq!(up.decisions_free, hit.decisions_free + 1, "set about once free");
    let note = player.notes().decision;
    assert!(note.for_getting_up && !note.helpless);
    assert_eq!(
        up.decisions_free + up.decisions_helpless,
        up.decisions,
        "every decision is made free or helpless"
    );
}

#[test]
fn what_it_holds_on_the_tick_control_comes_back_is_a_guard_or_jump_or_walk_it_chose_or_what_it_held_before() {
    // Over many seeds, so that what is chosen is now a guard, now something else, and what
    // it held when it was hit is now a guard, now something else. Hit while it guards a jump
    // seen coming, it comes back to an opponent that stands.
    let up = mugen_input::PlayerButton::Up;
    let (mut kept_a_guard, mut kept_a_plain_action, mut went_on) = (0, 0, 0);
    for seed in 1..=40 {
        let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, seed);
        let free = shown(&mut player, &jumped_at(), 60);
        let held_before = *free.last().unwrap();
        let doing = player.plan().action;
        let hit = shown(&mut player, &being_hit(0), 60);
        let last_helpless = *hit.last().unwrap();
        let kept = player.kept_for_getting_up();
        let decisions = player.counters.decisions;
        play(&mut player, 1, true);
        assert_eq!(player.counters.decisions, decisions + 1);
        assert!(player.notes().decision.for_getting_up);
        // The tick control came back on was fought with the buttons of the last tick before
        // it: a guard chosen for it; a jump or a walk chosen for it, when it wasn't guarding
        // as it was hit; and otherwise what it was holding when it was hit.
        let guarding = doing.is_guard();
        match kept {
            Some(kept) if kept.is_guard() => {
                assert!(!last_helpless.is_empty(), "seed {seed}: {kept:?}");
                kept_a_guard += 1;
            }
            Some(kept @ (Action::JumpUp | Action::JumpForward | Action::JumpBack)) if !guarding => {
                assert!(last_helpless.contains(up), "seed {seed}: {kept:?} after {doing:?}");
                kept_a_plain_action += 1;
            }
            Some(Action::WalkForward) if !guarding => {
                assert!(!last_helpless.is_empty() && !last_helpless.contains(up), "seed {seed}");
                kept_a_plain_action += 1;
            }
            _ if matches!(doing, Action::GuardBack | Action::GuardLow | Action::WalkForward) => {
                assert_eq!(last_helpless, held_before, "seed {seed}: {kept:?} after {doing:?}");
                went_on += 1;
            }
            _ => assert!(last_helpless.is_empty(), "seed {seed}: {kept:?} after {doing:?}"),
        }
    }
    assert!(
        kept_a_plain_action > 0,
        "{went_on} went on with what they held, {kept_a_plain_action} held what was chosen, \
         {kept_a_guard} guards kept"
    );
}

#[test]
fn getting_up_it_keeps_a_choice_and_sets_about_it_once_it_is_up() {
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, 60, true);
    shown(&mut player, &being_hit(2), 80);
    let down = player.counters;
    // No longer being hit, and not up yet: what led to the floor is over and summed up.
    shown(&mut player, &getting_up(), 1);
    let rising = player.counters;
    assert_eq!(rising.outcomes, down.outcomes + 1);
    assert!(player.notes().outcome.taken > 0);
    assert_eq!(
        rising.decisions, down.decisions,
        "what is chosen for getting up is no decision until it is set about"
    );
    // However long getting up takes, nothing is decided and nothing summed up, while what
    // would be done once up goes on being weighed.
    shown(&mut player, &getting_up(), 200);
    let still = player.counters;
    assert_eq!(still.decisions, rising.decisions);
    assert_eq!(still.outcomes, rising.outcomes);
    assert!(still.cells_weighed > rising.cells_weighed);
    // Up and free: the choice is set about, and counted once, as made free.
    play(&mut player, 1, true);
    let up = player.counters;
    assert_eq!(up.decisions, still.decisions + 1);
    assert_eq!(up.wake_up_choices, 1);
    assert_eq!(up.decisions_free, still.decisions_free + 1);
    assert_eq!(
        up.outcomes, still.outcomes,
        "its window was opened as it began to get up"
    );
    let note = player.notes().decision;
    assert!(note.for_getting_up && !note.helpless);
    // It goes on until it is over, is summed up as any action is, and then it decides as
    // ever.
    play(&mut player, 100, true);
    let after = player.counters;
    assert!(after.decisions > up.decisions);
    assert!(after.outcomes > up.outcomes);
    assert_eq!(after.wake_up_choices, 1, "nothing else was for getting up");
    assert!(!player.notes().decision.for_getting_up);
    assert_eq!(after.decisions_free + after.decisions_helpless, after.decisions);
}

#[test]
fn hit_again_before_it_is_seen_up_what_it_had_chosen_answers_for_the_hit() {
    const TAKEN_A_TICK: i32 = 5;
    const HIT_AGAIN_TICKS: usize = 20;
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, 60, true);
    shown(&mut player, &being_hit(2), 80);
    shown(&mut player, &getting_up(), 30);
    let rising = player.counters;
    // Control may have come and gone between two ticks: what it held then was its choice.
    shown(&mut player, &being_hit(TAKEN_A_TICK), 1);
    let hit = player.counters;
    assert_eq!(hit.decisions, rising.decisions + 1, "the choice is counted as it stood");
    assert_eq!(hit.wake_up_choices, 1);
    assert_eq!(hit.decisions_helpless, rising.decisions_helpless + 1);
    let note = player.notes().decision;
    assert!(note.for_getting_up && note.helpless);
    assert_eq!(
        hit.outcomes, rising.outcomes,
        "and what the hit takes is still being added up"
    );
    shown(&mut player, &being_hit(TAKEN_A_TICK), HIT_AGAIN_TICKS - 1);
    assert_eq!(
        player.counters.decisions, hit.decisions,
        "nothing more is decided while it is hit"
    );
    // Getting up again, the choice that was hit is summed up with all the hit took, the
    // first tick of it too.
    shown(&mut player, &getting_up(), 1);
    assert_eq!(player.counters.outcomes, hit.outcomes + 1);
    assert_eq!(player.notes().outcome.taken, HIT_AGAIN_TICKS as i32 * TAKEN_A_TICK);
    assert_eq!(player.notes().outcome.kind, note.kind, "the outcome is of that choice");
    // And once up, what it chose meanwhile is the next decision.
    play(&mut player, 1, true);
    assert_eq!(player.counters.wake_up_choices, 2);
    assert_eq!(
        player.counters.decisions_free + player.counters.decisions_helpless,
        player.counters.decisions
    );
}

#[test]
fn a_choice_weighed_for_the_ground_is_dropped_by_a_player_that_comes_back_in_the_air() {
    let knocked_up = || {
        let mut up = sight();
        up.me.body.state_type = StateType::Air;
        up.me.body.spot.y = -40;
        up
    };
    // Hit on the ground and free on the ground: what was chosen is what it does.
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, 60, true);
    shown(&mut player, &being_hit(1), 40);
    play(&mut player, 1, true);
    assert!(player.notes().decision.for_getting_up);
    // Hit on the ground and free in the air: buttons chosen for the ground would be other
    // moves up there, so it decides as ever, and nothing it sets about is for getting up.
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, 60, true);
    shown(&mut player, &being_hit(1), 40);
    let decisions = player.counters.decisions;
    shown(&mut player, &knocked_up(), 1);
    assert_eq!(player.counters.decisions, decisions + 1);
    assert_eq!(player.counters.wake_up_choices, 0);
    assert!(!player.notes().decision.for_getting_up);
    // Hit in the air and free in the air: that is where the choice was weighed for.
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, 60, true);
    let mut hit_up_there = being_hit(1);
    hit_up_there.me.body.state_type = StateType::Air;
    hit_up_there.me.body.spot.y = -40;
    shown(&mut player, &hit_up_there, 40);
    shown(&mut player, &knocked_up(), 1);
    assert!(player.notes().decision.for_getting_up);
    // And landed out of it: dropped again.
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, 60, true);
    shown(&mut player, &hit_up_there, 40);
    play(&mut player, 1, true);
    assert_eq!(player.counters.wake_up_choices, 0);
}

#[test]
fn out_of_a_hit_and_not_in_control_yet_it_goes_on_waiting_with_what_it_chose() {
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, 60, true);
    shown(&mut player, &being_hit(1), 40);
    let hit = player.counters;
    // Landing out of the hit: no longer being hit, and nothing it could do yet.
    let mut landing = sight();
    landing.me.control = false;
    shown(&mut player, &landing, 6);
    assert_eq!(
        player.counters.decisions, hit.decisions,
        "nothing is decided before control is back"
    );
    play(&mut player, 1, true);
    assert_eq!(player.counters.decisions, hit.decisions + 1);
    assert!(player.notes().decision.for_getting_up);
    // Without control and never hit, as in a landing of its own, it decides as ever.
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    shown(&mut player, &landing, 60);
    assert!(player.counters.decisions > 0);
    assert_eq!(player.counters.wake_up_choices, 0);
}

/// How many spells of being hit the test of the levels' get-ups plays, how long each
/// lasts, and how long is played after each for what was set about to be over. A spell
/// lasts longer than any level takes to know of the hit that began it, so that every level
/// has the time to choose something for getting up.
const SPELLS: u32 = 400;
const SPELL_TICKS: usize = 60;
const AFTER_A_SPELL_TICKS: usize = 240;
/// How far from its level's share, in a hundred, the spells a player comes back prepared
/// from may be over [`SPELLS`] of them.
const SHARE_TOLERANCE: u32 = 8;

#[test]
fn a_level_comes_back_with_something_in_mind_as_often_as_it_says_and_decides_at_once_either_way() {
    for level in LOWEST_LEVEL..=HIGHEST_LEVEL {
        let difficulty = Difficulty::of_level(level);
        let mut player = ComputerPlayer::new(level, Policy::Adaptive, 7);
        play(&mut player, AFTER_A_SPELL_TICKS, true);
        let mut prepared = 0;
        for _ in 0..SPELLS {
            shown(&mut player, &being_hit(1), SPELL_TICKS);
            let before = player.counters.decisions;
            play(&mut player, 1, true);
            // Free again after a spell that long, it decides on that tick whatever it came
            // back with: what it had chosen, or what it makes of things now.
            assert_eq!(player.counters.decisions, before + 1, "level {level}");
            prepared += player.notes().decision.for_getting_up as u32;
            play(&mut player, AFTER_A_SPELL_TICKS, true);
        }
        let share = prepared * 100 / SPELLS;
        assert!(
            share.abs_diff(difficulty.wake_up_percent as u32) <= SHARE_TOLERANCE,
            "level {level} came back prepared from {share} spells in a hundred"
        );
    }
}

#[test]
fn with_nothing_chosen_what_it_was_holding_stays_held_and_nothing_is_begun_again() {
    // A level that often comes back with nothing in mind.
    const LEVEL: i32 = 4;
    let mut player = ComputerPlayer::new(LEVEL, Policy::Adaptive, 7);
    let mut threatened = sight();
    for enemy in threatened.enemies.iter_mut().flatten() {
        enemy.shown.body.move_type = MoveType::Attack;
    }
    let (mut went_on, mut held_nothing) = (0, 0);
    for _ in 0..SPELLS {
        // Shown an opponent that attacks from near, so that it does now one thing, now another.
        let free = shown(&mut player, &threatened, AFTER_A_SPELL_TICKS);
        let held_before = *free.last().unwrap();
        let doing = player.plan().action;
        let decisions = player.counters.decisions;
        let held = shown(&mut player, &being_hit(1), SPELL_TICKS);
        assert_eq!(player.counters.decisions, decisions);
        let last = *held.last().unwrap();
        play(&mut player, 1, true);
        if player.notes().decision.for_getting_up {
            continue;
        }
        // Nothing was chosen: all it held to the end was what it was holding, a guard it
        // had up or a walk. A jump isn't begun again, and waiting holds nothing.
        if matches!(doing, Action::GuardBack | Action::GuardLow | Action::WalkForward) {
            assert!(!held_before.is_empty());
            assert_eq!(last, held_before, "after {doing:?}");
            went_on += 1;
        } else {
            assert!(last.is_empty(), "after {doing:?}");
            held_nothing += 1;
        }
    }
    assert!(went_on > 0 && held_nothing > 0, "{went_on}, {held_nothing}");
}

#[test]
fn a_round_that_ends_while_it_gets_up_leaves_no_outcome_of_a_choice_never_set_about() {
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, 60, true);
    shown(&mut player, &being_hit(2), 80);
    shown(&mut player, &getting_up(), 10);
    let rising = player.counters;
    let nothing_known = Prepared::of(MoveCatalog::empty());
    player.step(&getting_up(), nothing_known.lent(), [nothing_known.lent(); 2], false);
    assert_eq!(player.counters.outcomes, rising.outcomes);
    assert_eq!(player.counters.decisions, rising.decisions);
    // The next round starts afresh.
    play(&mut player, 1, true);
    assert_eq!(player.counters.wake_up_choices, 0);
    assert!(!player.notes().decision.for_getting_up);
}

#[test]
fn counting_free_and_helpless_decisions_changes_nothing_a_player_holds() {
    // The same sights from the same seed hold the same buttons whether or not the player
    // was hit before: the counts are read by nothing.
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut hit = sight();
    hit.me.control = false;
    hit.me.body.move_type = MoveType::BeingHit;
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    for _ in 0..120 {
        player.step(&hit, nothing_known.lent(), [nothing_known.lent(); 2], true);
    }
    let mut same = player;
    same.counters = crate::PlayerCounters {
        decisions: player.counters.decisions,
        ..crate::PlayerCounters::default()
    };
    assert_eq!(play(&mut player, 200, true), play(&mut same, 200, true));
}

#[test]
fn the_ticks_it_acts_on_before_its_first_late_sight_are_counted_as_seeing_nobody() {
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut player, 120, true);
    // The hardest level reads a sight `DELAY` ticks late, so its first ticks show nobody.
    assert_eq!(player.counters.ticks_seeing_nobody, DELAY as u32);
    // Watching outside the fighting counts nothing, and neither does having no one to see.
    let mut watches = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut watches, 120, false);
    assert_eq!(watches.counters.ticks_seeing_nobody, 0);
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut alone = sight();
    alone.enemies = [None; 2];
    alone.faced = EnemyIdentity::NOBODY;
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    for _ in 0..120 {
        player.step(&alone, nothing_known.lent(), [nothing_known.lent(); 2], true);
    }
    assert_eq!(player.counters.ticks_seeing_nobody, 0);
}

/// The names of two enemies of one fight, and of the member that comes into the first one's
/// place.
const AN_ENEMY: EnemyIdentity = EnemyIdentity::new(1, 0);
const ITS_PARTNER: EnemyIdentity = EnemyIdentity::new(3, 0);
const THE_NEXT_MEMBER: EnemyIdentity = EnemyIdentity::new(1, 1);
/// What a tick takes off the opponent shown in the tests of whose an outcome is, in life
/// points of a bar of 1000.
const TAKEN_OFF: i32 = 100;

/// The sight of the tests, with its player facing `enemy`: [`AN_ENEMY`] and
/// [`ITS_PARTNER`] stand side by side and both are shown whichever is faced,
/// [`THE_NEXT_MEMBER`] has come into the first one's place and stands there alone, and with
/// nobody to face nobody is shown.
fn facing(enemy: EnemyIdentity) -> Sight {
    let mut sight = sight();
    let standing = standing_at(50);
    sight.enemies = if enemy == THE_NEXT_MEMBER {
        [Some(enemy_seen_as(THE_NEXT_MEMBER, &standing)), None]
    } else if enemy.is_someone() {
        [
            Some(enemy_seen_as(AN_ENEMY, &standing)),
            Some(enemy_seen_as(ITS_PARTNER, &standing)),
        ]
    } else {
        [None, None]
    };
    sight.faced = enemy;
    sight
}

/// `sight`, on a tick that took [`TAKEN_OFF`] off `enemy`, when it is shown.
fn landing_on(enemy: EnemyIdentity, mut sight: Sight) -> Sight {
    for shown in sight
        .enemies
        .iter_mut()
        .flatten()
        .filter(|shown| shown.identity == enemy)
    {
        shown.damage_dealt = TAKEN_OFF;
    }
    sight
}

/// Shows `player` `sight` until it has made another decision, and says on how many ticks.
fn until_it_decides(player: &mut ComputerPlayer, sight: &Sight) -> usize {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let decisions = player.counters.decisions;
    for ticks in 1..=200 {
        player.step(sight, nothing_known.lent(), [nothing_known.lent(); 2], true);
        if player.counters.decisions > decisions {
            return ticks;
        }
    }
    panic!("it decided nothing in 200 ticks");
}

/// A player in the middle of an action it chose against [`AN_ENEMY`], which then faces
/// `faced` on the tick that takes [`TAKEN_OFF`] off `hit`, and goes on facing `faced` until
/// it has decided twice more: what the action chosen against the first enemy came to is
/// summed up by the first of those decisions, unless it was given up. Gives the player, and
/// what that first action was summed up as.
fn hit_lands(hit: EnemyIdentity, faced: EnemyIdentity) -> (ComputerPlayer, crate::OutcomeNote) {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    until_it_decides(&mut player, &facing(AN_ENEMY));
    assert_eq!(player.notes().decision.against, AN_ENEMY);
    let landing = landing_on(hit, facing(faced));
    player.step(&landing, nothing_known.lent(), [nothing_known.lent(); 2], true);
    assert_eq!(player.counters.decisions, 1, "the action is still under way");
    until_it_decides(&mut player, &facing(faced));
    let first = player.notes().outcome;
    until_it_decides(&mut player, &facing(faced));
    assert_eq!(
        first.against, AN_ENEMY,
        "the first outcome is of the action chosen against it"
    );
    (player, first)
}

#[test]
fn what_an_action_takes_off_the_enemy_it_was_chosen_against_is_its_outcome() {
    let (player, first) = hit_lands(AN_ENEMY, AN_ENEMY);
    assert_eq!(first.dealt, TAKEN_OFF, "a bar of 1000 counts in thousandths");
    assert_eq!(player.counters.outcomes_given_up, 0);
    assert_eq!(player.counters.outcomes, 2, "one for each action that is over");
}

#[test]
fn what_an_action_takes_off_its_enemy_is_its_own_while_another_is_faced() {
    // Turned to the partner in the middle of the action, on the very tick the action takes
    // something off the enemy it was chosen against: that is credited to it all the same,
    // and nothing is given up for the turn.
    let (player, first) = hit_lands(AN_ENEMY, ITS_PARTNER);
    assert_eq!(first.dealt, TAKEN_OFF);
    assert_eq!(player.counters.outcomes_given_up, 0);
    assert_eq!(player.counters.outcomes, 2);
    assert_eq!(
        player.notes().decision.against,
        ITS_PARTNER,
        "what was decided after the turn is against the one now faced"
    );
}

#[test]
fn an_action_is_never_credited_with_what_happens_to_another_enemy() {
    // What the partner loses meanwhile is not the action's doing, whichever is faced.
    for faced in [AN_ENEMY, ITS_PARTNER] {
        let (player, first) = hit_lands(ITS_PARTNER, faced);
        assert_eq!(first.dealt, 0, "facing {faced:?}");
        assert_eq!(player.counters.outcomes_given_up, 0);
        assert_eq!(player.counters.outcomes, 2);
    }
}

#[test]
fn an_action_chosen_against_a_member_that_left_is_given_up_and_never_turned_on_the_next() {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    until_it_decides(&mut player, &facing(AN_ENEMY));
    let landing = landing_on(THE_NEXT_MEMBER, facing(THE_NEXT_MEMBER));
    player.step(&landing, nothing_known.lent(), [nothing_known.lent(); 2], true);
    assert_eq!(
        player.counters.outcomes_given_up, 1,
        "the action chosen against the one that left"
    );
    assert_eq!(player.counters.outcomes, 0, "nothing of it was summed up");
    assert_eq!(
        player.counters.decisions, 2,
        "the plan was dropped with it, and what comes next was decided at once"
    );
    assert_eq!(player.notes().decision.against, THE_NEXT_MEMBER);
    until_it_decides(&mut player, &facing(THE_NEXT_MEMBER));
    assert_eq!(player.counters.outcomes, 1);
    assert_eq!(player.notes().outcome.against, THE_NEXT_MEMBER);
    assert_eq!(player.notes().outcome.dealt, 0, "nothing of that tick is anyone's");
}

#[test]
fn an_action_goes_on_against_its_enemy_while_the_fight_has_its_player_face_nobody() {
    // Both enemies lie on the floor for a tick, and the fight has its player face neither:
    // they are shown all the same, and the action is still its enemy's.
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    until_it_decides(&mut player, &facing(AN_ENEMY));
    let mut facing_nobody = facing(AN_ENEMY);
    facing_nobody.faced = EnemyIdentity::NOBODY;
    player.step(&facing_nobody, nothing_known.lent(), [nothing_known.lent(); 2], true);
    let landing = landing_on(AN_ENEMY, facing(AN_ENEMY));
    player.step(&landing, nothing_known.lent(), [nothing_known.lent(); 2], true);
    until_it_decides(&mut player, &facing(AN_ENEMY));
    assert_eq!(player.counters.outcomes_given_up, 0);
    assert_eq!(player.counters.outcomes, 1);
    assert_eq!(player.notes().outcome.dealt, TAKEN_OFF);
}

/// A plan chosen against one enemy is carried out against that enemy's body when the fight
/// turns its player to another: the buttons it holds until the plan is over are the ones it
/// would hold had nothing changed, though the one now faced stands on the other side.
#[test]
fn a_plan_under_way_is_never_turned_on_the_enemy_its_player_is_turned_to() {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    // The first enemy in front, its partner behind.
    let both = |faced: EnemyIdentity| {
        let mut sight = facing(faced);
        for enemy in sight.enemies.iter_mut().flatten() {
            if enemy.identity == ITS_PARTNER {
                enemy.shown.body.spot.x = -50;
                enemy.shown.body.facing_left = false;
            }
        }
        sight
    };
    let mut compared = 0;
    let mut with_a_direction = 0;
    for seed in 1..=24 {
        let mut stays = ComputerPlayer::new(LOWEST_LEVEL, Policy::Adaptive, seed);
        // Its sights fill first, so that what it decides is decided on what it sees.
        for _ in 0..40 {
            stays.step(&both(AN_ENEMY), nothing_known.lent(), [nothing_known.lent(); 2], true);
        }
        until_it_decides(&mut stays, &both(AN_ENEMY));
        let mut turned = stays;
        let decisions = stays.counters.decisions;
        for _ in 0..60 {
            let held = stays.step(&both(AN_ENEMY), nothing_known.lent(), [nothing_known.lent(); 2], true);
            let held_turned = turned.step(
                &both(ITS_PARTNER),
                nothing_known.lent(),
                [nothing_known.lent(); 2],
                true,
            );
            if stays.counters.decisions != decisions || turned.counters.decisions != decisions {
                break;
            }
            assert_eq!(held_turned, held, "seed {seed}: the plan went on as it was made");
            compared += 1;
            with_a_direction += (!held.is_empty()) as u32;
        }
        // What it decides once the plan is over is against the one it faces by then.
        until_it_decides(&mut turned, &both(ITS_PARTNER));
        assert_eq!(turned.notes().decision.against, ITS_PARTNER, "seed {seed}");
    }
    assert!(compared > 50, "plans were under way for {compared} ticks in all");
    assert!(with_a_direction > 0, "and some of them held something");
}

/// What is kept for getting up is a choice against one enemy. Hit again and turned to the
/// other enemy, on the other side, before its level can know of that hit, it can't weigh the
/// choice again yet: it goes on holding it as it was chosen, toward and away from the enemy
/// it was chosen against, and what the choice comes to meanwhile is that enemy's account.
#[test]
fn a_choice_kept_for_getting_up_stays_with_its_enemy_when_its_player_is_turned_before_the_hit_is_known() {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    /// Long enough for the hit that began the spell to be known and something to be kept.
    const BEFORE_THE_TURN: usize = 40;
    // The first enemy in front, attacking, so that guarding occurs to whoever sees it, and
    // its partner behind.
    let both = |faced: EnemyIdentity| {
        let mut sight = facing(faced);
        for enemy in sight.enemies.iter_mut().flatten() {
            if enemy.identity == ITS_PARTNER {
                enemy.shown.body.spot.x = -50;
                enemy.shown.body.facing_left = false;
            } else {
                enemy.shown.body.spot.x = 200;
            }
        }
        sight
    };
    let hit = |faced: EnemyIdentity, struck: bool| {
        let mut sight = both(faced);
        sight.me.control = false;
        sight.me.body.move_type = MoveType::BeingHit;
        sight.struck = struck;
        sight
    };
    let rising = |faced: EnemyIdentity| {
        let mut sight = both(faced);
        sight.me.control = false;
        sight.me.body.state_type = StateType::LyingDown;
        sight
    };
    let mut kept_some = 0;
    for seed in 1..=40 {
        let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, seed);
        let step = |player: &mut ComputerPlayer, sight: &Sight| {
            player.step(sight, nothing_known.lent(), [nothing_known.lent(); 2], true)
        };
        for _ in 0..BEFORE_THE_TURN {
            step(&mut player, &both(AN_ENEMY));
        }
        step(&mut player, &hit(AN_ENEMY, true));
        let mut kept = ButtonSet::EMPTY;
        for _ in 1..BEFORE_THE_TURN {
            kept = step(&mut player, &hit(AN_ENEMY, false));
        }
        kept_some += player.kept_for_getting_up().is_some() as u32;
        // Hit again and turned to the partner, behind it: the hit isn't known for many ticks
        // yet, and what it holds is what it held, to the same side.
        assert_eq!(
            step(&mut player, &hit(ITS_PARTNER, true)),
            kept,
            "seed {seed}: on the tick it is turned"
        );
        assert_eq!(step(&mut player, &hit(ITS_PARTNER, false)), kept, "seed {seed}");
        // Getting up, still turned: the window open from here is the kept choice's, against
        // the enemy it was chosen against. What the partner loses meanwhile isn't its doing.
        assert_eq!(step(&mut player, &rising(ITS_PARTNER)), kept, "seed {seed}: getting up");
        step(&mut player, &landing_on(ITS_PARTNER, rising(ITS_PARTNER)));
        // Hit before it is seen up: the choice answers for the hit as it stood.
        step(&mut player, &hit(ITS_PARTNER, true));
        // And getting up again, it is summed up.
        step(&mut player, &rising(ITS_PARTNER));
        let outcome = player.notes().outcome;
        assert_eq!(player.notes().decision.against, AN_ENEMY, "seed {seed}");
        assert!(player.notes().decision.for_getting_up, "seed {seed}");
        assert_eq!(outcome.against, AN_ENEMY, "seed {seed}: its outcome is its own enemy's");
        assert_eq!(
            outcome.dealt, 0,
            "seed {seed}: the partner's loss is credited to nothing"
        );
    }
    assert!(kept_some >= 5, "something was kept in {kept_some} fights");
}

/// A choice kept for getting up against an enemy that has left the fight is a choice against
/// no one, and is dropped: hit on the tick the next member comes in, so that nothing can be
/// weighed yet, its player goes on with what it held before it was first interrupted, and
/// with nothing of what it had chosen against the one that left.
#[test]
fn a_choice_kept_for_getting_up_is_dropped_when_its_enemy_leaves_the_fight() {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    // The first enemy, or the member that takes its place, far in front, and its partner
    // behind.
    let both = |first: EnemyIdentity, faced: EnemyIdentity| {
        let mut far = standing_at(200);
        far.body.facing_left = true;
        let mut behind = standing_at(-50);
        behind.body.facing_left = false;
        let mut sight = sight();
        sight.enemies = [
            Some(enemy_seen_as(first, &far)),
            Some(enemy_seen_as(ITS_PARTNER, &behind)),
        ];
        sight.faced = faced;
        sight
    };
    let hit = |first: EnemyIdentity, faced: EnemyIdentity, struck: bool| {
        let mut sight = both(first, faced);
        sight.me.control = false;
        sight.me.body.move_type = MoveType::BeingHit;
        sight.struck = struck;
        sight
    };
    let up = mugen_input::PlayerButton::Up;
    let mut jumps_kept = 0;
    for seed in 1..=40 {
        let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, seed);
        let step = |player: &mut ComputerPlayer, sight: &Sight| {
            player.step(sight, nothing_known.lent(), [nothing_known.lent(); 2], true)
        };
        // What is under way when it is hit was chosen against the partner, which stays.
        for _ in 0..40 {
            step(&mut player, &both(AN_ENEMY, ITS_PARTNER));
        }
        // What it chooses for getting up is chosen against the enemy it faces by then.
        for tick in 0..40 {
            step(&mut player, &hit(AN_ENEMY, AN_ENEMY, tick == 0));
        }
        let kept = player.kept_for_getting_up();
        if !matches!(kept, Some(Action::JumpUp | Action::JumpForward | Action::JumpBack)) {
            continue;
        }
        jumps_kept += 1;
        // The next member comes into that enemy's place on the tick another hit reaches it.
        let weighed = player.counters.cells_weighed;
        for struck in [true, false] {
            let held = step(&mut player, &hit(THE_NEXT_MEMBER, THE_NEXT_MEMBER, struck));
            assert_eq!(player.kept_for_getting_up(), None, "seed {seed}");
            assert!(
                !held.contains(up),
                "seed {seed}: it held {held:?}, the jump kept against the one that left"
            );
        }
        assert_eq!(
            player.counters.cells_weighed, weighed,
            "nothing is weighed before the hit is known"
        );
    }
    assert!(jumps_kept >= 5, "a jump was kept in {jumps_kept} fights");
}

#[test]
fn a_computer_player_that_only_watches_holds_nothing() {
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    let held = play(&mut player, 120, false);
    assert!(held.iter().all(|held| *held == ButtonSet::EMPTY));
}

/// The shares `player` takes its opponent to have, in every situation.
fn shares_of(player: &ComputerPlayer) -> Vec<Distribution> {
    (0..TacticalContext::COUNT)
        .map(|index| player.their_shares(TacticalContext::from_index(index)))
        .collect()
}

/// What is known beforehand of a character nothing is known of, in every situation.
fn known_beforehand() -> Vec<Distribution> {
    let can = CharacterBrief::of(&MoveCatalog::empty()).can;
    (0..TacticalContext::COUNT)
        .map(|index| TacticalContext::from_index(index).known_beforehand(&can))
        .collect()
}

#[test]
fn a_player_that_learns_stops_expecting_what_its_opponent_never_does_and_one_that_does_not_is_untouched() {
    // Ten seconds of an opponent that stands there.
    let mut learns = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    let mut knows = ComputerPlayer::new(HIGHEST_LEVEL, Policy::StateAware, 7);
    play(&mut learns, 600, true);
    play(&mut knows, 600, true);
    assert_eq!(shares_of(&knows), known_beforehand());
    assert_eq!(
        knows.opponent_habits(),
        OpponentHabits::of_character(MoveCatalog::empty().digest())
    );
    let nothing = Commitment::Nothing.index();
    let strike = Commitment::Strike.index();
    let moved = shares_of(&learns)
        .iter()
        .zip(known_beforehand())
        .filter(|(learned, known)| learned[nothing] > known[nothing] && learned[strike] < known[strike])
        .count();
    assert!(moved > 0, "no situation's shares moved");
    // Watching outside the fighting of a round teaches nothing: an intro isn't a habit.
    let mut watches = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut watches, 600, false);
    assert_eq!(shares_of(&watches), known_beforehand());
}

#[test]
fn habits_read_out_of_one_player_are_handed_to_the_next_that_meets_the_same_character() {
    let mut first = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    play(&mut first, 600, true);
    let habits = first.opponent_habits();
    assert_eq!(habits.digest(), MoveCatalog::empty().digest());
    // The next player, of another seed, starts from them.
    let mut next = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 99).knowing_habits_of(THEM, habits);
    play(&mut next, 1, true);
    assert_eq!(next.opponent_habits(), habits);
    assert_eq!(shares_of(&next), shares_of(&first));
    assert_ne!(shares_of(&next), known_beforehand());
    // One that doesn't learn takes nothing over, and neither does one that meets another
    // character than the one they were learned about.
    let mut knows = ComputerPlayer::new(HIGHEST_LEVEL, Policy::StateAware, 99).knowing_habits_of(THEM, habits);
    play(&mut knows, 1, true);
    assert_eq!(shares_of(&knows), known_beforehand());
    let mut of_another = OpponentHabits::of_character(habits.digest() ^ 1);
    assert!(of_another.watch(near(), &BodySight::default(), Some(Commitment::Low), false));
    let mut meets_another =
        ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 99).knowing_habits_of(THEM, of_another);
    play(&mut meets_another, 1, true);
    assert_eq!(shares_of(&meets_another), known_beforehand());
    assert_eq!(
        meets_another.opponent_habits(),
        OpponentHabits::of_character(habits.digest())
    );
}

/// The delay of the hardest level, in ticks.
fn its_delay() -> usize {
    Difficulty::of_level(HIGHEST_LEVEL).observation_delay as usize
}

#[test]
fn turning_to_another_enemy_forgets_nothing_and_blinds_nobody() {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    // Long enough for what is kept of both to be full, and for habits to be counted.
    for _ in 0..600 {
        player.step(&facing(AN_ENEMY), nothing_known.lent(), [nothing_known.lent(); 2], true);
    }
    let watched: Vec<EnemyIdentity> = player.enemies_watched().collect();
    assert_eq!(watched, [AN_ENEMY, ITS_PARTNER], "both are kept, whichever is faced");
    let blind = player.counters.ticks_seeing_nobody;
    assert_eq!(blind as usize, its_delay(), "only before its first late sight");
    let of_the_first = player.habits_of(AN_ENEMY).expect("kept");
    let its_shares = player.shares_of(AN_ENEMY, near()).expect("kept");
    assert_ne!(of_the_first, OpponentHabits::of_character(nothing_known.digest()));
    // Back and forth between the two, as the nearest of two changes.
    for turn in 0..40 {
        let faced = if turn % 2 == 0 { ITS_PARTNER } else { AN_ENEMY };
        for _ in 0..3 {
            player.step(&facing(faced), nothing_known.lent(), [nothing_known.lent(); 2], true);
            assert_eq!(player.enemy_faced(), faced);
            assert!(
                player.read_late(faced, its_delay()).is_some(),
                "the one it turns to was watched all along"
            );
        }
    }
    assert_eq!(player.counters.ticks_seeing_nobody, blind, "no change blinded it");
    assert_eq!(player.enemies_watched().count(), 2);
    // What it knew of the first went on being counted, and was never started over.
    let later = player.habits_of(AN_ENEMY).expect("still kept");
    assert_eq!(later.digest(), of_the_first.digest());
    assert_ne!(later, OpponentHabits::of_character(nothing_known.digest()));
    assert_eq!(
        player
            .shares_of(AN_ENEMY, near())
            .map(|shares| shares[Commitment::Nothing.index()] > 0),
        Some(its_shares[Commitment::Nothing.index()] > 0)
    );
}

#[test]
fn what_is_read_of_the_enemy_turned_to_is_as_late_as_of_any_other() {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    // The partner walks: on each tick it stands where the tick's number says.
    let on_tick = |tick: i32, faced: EnemyIdentity| {
        let mut sight = facing(faced);
        for enemy in sight.enemies.iter_mut().flatten() {
            if enemy.identity == ITS_PARTNER {
                enemy.shown.body.spot.x = tick;
            }
        }
        sight
    };
    for tick in 1..=100 {
        player.step(
            &on_tick(tick, AN_ENEMY),
            nothing_known.lent(),
            [nothing_known.lent(); 2],
            true,
        );
    }
    for tick in 101..=110 {
        player.step(
            &on_tick(tick, ITS_PARTNER),
            nothing_known.lent(),
            [nothing_known.lent(); 2],
            true,
        );
        let read = player.read_late(ITS_PARTNER, its_delay()).expect("kept all along");
        assert_eq!(
            read.body.spot.x,
            tick - its_delay() as i32,
            "where it stood that many ticks ago, and nothing newer"
        );
    }
}

#[test]
fn the_attacks_it_started_go_on_resting_whoever_it_faces() {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    player.step(&facing(AN_ENEMY), nothing_known.lent(), [nothing_known.lent(); 2], true);
    let start = AttackStart {
        state: 200,
        ranged: false,
    };
    player.count_a_start(start);
    player.count_a_start(start);
    let counted = player.starts_counted();
    assert_ne!(counted, RecentStarts::default());
    // Its partner, then the first again, then the member that comes into the first's place.
    for faced in [ITS_PARTNER, AN_ENEMY, THE_NEXT_MEMBER] {
        player.step(&facing(faced), nothing_known.lent(), [nothing_known.lent(); 2], true);
        assert_eq!(player.starts_counted(), counted, "its own starts are its own");
    }
}

#[test]
fn the_next_member_of_a_team_is_a_new_enemy_and_what_was_kept_of_the_last_is_dropped() {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    let alone = |enemy: EnemyIdentity| {
        let mut sight = facing(THE_NEXT_MEMBER);
        sight.enemies = [Some(enemy_seen_as(enemy, &standing_at(50))), None];
        sight.faced = enemy;
        sight
    };
    for _ in 0..600 {
        player.step(&alone(AN_ENEMY), nothing_known.lent(), [nothing_known.lent(); 2], true);
    }
    assert_ne!(shares_of(&player), known_beforehand(), "it learned of the first");
    let blind = player.counters.ticks_seeing_nobody;
    player.step(
        &alone(THE_NEXT_MEMBER),
        nothing_known.lent(),
        [nothing_known.lent(); 2],
        true,
    );
    let watched: Vec<EnemyIdentity> = player.enemies_watched().collect();
    assert_eq!(watched, [THE_NEXT_MEMBER], "the last one's record is dropped");
    assert_eq!(player.habits_of(AN_ENEMY), None);
    assert_eq!(
        player.habits_of(THE_NEXT_MEMBER),
        Some(OpponentHabits::of_character(nothing_known.digest())),
        "nothing is known of someone new, the same character or not"
    );
    assert_eq!(shares_of(&player), known_beforehand());
    // Someone new is seen as late as anyone: not before its level's delay.
    assert_eq!(player.counters.ticks_seeing_nobody, blind + 1);
    assert!(player.read_late(THE_NEXT_MEMBER, its_delay()).is_none());
    assert!(player.read_late(THE_NEXT_MEMBER, 0).is_some());
}

#[test]
fn two_enemies_who_play_one_character_are_counted_apart() {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    // The first stands there; its partner, on the same character, strikes again and again.
    for tick in 0..900 {
        let mut sight = facing(if tick % 7 < 4 { AN_ENEMY } else { ITS_PARTNER });
        for enemy in sight.enemies.iter_mut().flatten() {
            if enemy.identity == ITS_PARTNER && tick % 30 < 10 {
                enemy.shown.body.move_type = MoveType::Attack;
                enemy.shown.body.state = 200;
            }
        }
        player.step(&sight, nothing_known.lent(), [nothing_known.lent(); 2], true);
    }
    let first = player.habits_of(AN_ENEMY).expect("kept");
    let partner = player.habits_of(ITS_PARTNER).expect("kept");
    assert_eq!(first.digest(), partner.digest(), "one character");
    let strikes = |habits: &OpponentHabits| -> u32 {
        habits
            .seen_to_begin()
            .iter()
            .map(|begun| begun[Commitment::Strike.index()] as u32)
            .sum()
    };
    assert_eq!(strikes(&first), 0, "the one that stood there began nothing");
    assert!(strikes(&partner) > 0, "the one that struck is the one counted");
}

#[test]
fn an_enemy_that_attacks_beside_the_one_faced_is_seen_once_as_something_that_hits() {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 7);
    let mut sight = facing(AN_ENEMY);
    for enemy in sight.enemies.iter_mut().flatten() {
        if enemy.identity == ITS_PARTNER {
            enemy.shown.body.move_type = MoveType::Attack;
            enemy.shown.attack_area = Area {
                left: 60,
                top: -50,
                right: 90,
                bottom: -30,
            };
        }
    }
    for _ in 0..40 {
        player.step(&sight, nothing_known.lent(), [nothing_known.lent(); 2], true);
    }
    let read = player.read_late(AN_ENEMY, its_delay()).expect("kept");
    let other = read.other_enemy.expect("the partner, attacking");
    assert!(other.hits);
    assert_eq!(other.maker, ITS_PARTNER);
    assert_eq!((other.area.left, other.area.right), (60, 90), "where its limb reaches");
    assert!(read.hazards.iter().all(Option::is_none), "and nowhere else");
    assert_eq!(read.all_hazards().count(), 1);
    // Faced itself, it is the body read, and no hazard to itself.
    let faced = player.read_late(ITS_PARTNER, its_delay()).expect("kept");
    assert_eq!(faced.other_enemy, None, "the first only stands there");
    assert!(faced.attack_area.is_shown());
}
