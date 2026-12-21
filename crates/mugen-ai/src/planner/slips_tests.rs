//! How a decision counts its level's hands on a motion: once, as what the motion comes to when
//! they get it right and what its slip comes to when they don't. On the character of
//! [`test_character`], against an opponent standing in reach of its motion.
//!
//! [`test_character`]: crate::test_character

use mugen_characters::MoveCatalog;
use mugen_expressions::StateType;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

use super::slips::Weighed;
use super::{Candidate, Planner, Shortlist, MOST_CANDIDATES, MOST_MOVES_WEIGHED, PLAIN_ACTIONS};
use crate::planner_tests::{show, sight, standing_at};
use crate::recent_starts::{AttackStart, RestRule, Rested};
use crate::test_character::{
    catalog, catalog_with_a_release_of_down, catalog_with_a_release_of_down_when, catalog_with_a_sister,
    catalog_with_an_attack_on_down_held, catalog_with_an_attack_on_down_held_when, catalog_with_button_motions,
    catalog_with_button_motions_as_cancels, catalog_with_presses_together, move_to, CROUCHING_PUNCH_STATE, DASH_STATE,
    DOWN_HELD_STATE, DOWN_MOTION_STATE, FORWARD_CANCEL_STATE, FORWARD_PUNCH_STATE, MOTION_STATE, POWER_MOTION_STATE,
    PUNCH_STATE, RELEASED_DOWN_STATE, SISTER_PUNCH_STATE, STRONG_PUNCH_STATE, TOGETHER_CANCEL_STATE,
    TRIPLE_PRESS_STATE, TWO_BUTTON_STATE,
};
use crate::willingness::Willingness;
use crate::{
    Action, CharacterBrief, Commitment, ContactRecord, Difficulty, LifeScale, MoveExperiences, Plan, Preparation,
    RecentStarts, RestedMoves, Shares, Sight, Situation, TacticalContext, Watched, CERTAIN, HIGHEST_LEVEL,
};

/// The tick the rest is read on in the tests of a resting command: long after its starts.
const RESTED_AT: u32 = 10;
/// How late the hardest level sees, in ticks.
const DELAY: i32 = 15;

/// What `weigh` makes of the planner of the hardest level with hands that get a motion right
/// `percent` times in a hundred, deciding against an opponent of the same character expected
/// to do nothing, standing where [`sight`] has it.
fn with_planner<R>(mine: &MoveCatalog, percent: u8, weigh: impl FnOnce(&Planner) -> R) -> R {
    with_planner_seeing(
        mine,
        percent,
        &Rested::NOTHING,
        &MoveExperiences::default(),
        &sight(),
        weigh,
    )
}

/// The same, with the attacks `rested` says resting, and what `experiences` says of its moves,
/// in `sight`.
pub(super) fn with_planner_seeing<R>(
    mine: &MoveCatalog,
    percent: u8,
    rested: &Rested,
    experiences: &MoveExperiences,
    sight: &Sight,
    weigh: impl FnOnce(&Planner) -> R,
) -> R {
    with_planner_judging(
        mine,
        percent,
        rested,
        experiences,
        sight,
        &crate::WayVerdicts::NONE,
        weigh,
    )
}

/// The same, its ways judged by `verdicts`.
pub(super) fn with_planner_judging<R>(
    mine: &MoveCatalog,
    percent: u8,
    rested: &Rested,
    experiences: &MoveExperiences,
    sight: &Sight,
    verdicts: &crate::WayVerdicts,
    weigh: impl FnOnce(&Planner) -> R,
) -> R {
    let situation = Situation::read(
        sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        DELAY,
        mine,
        &Watched::default(),
    );
    let mut nothing = [0; Commitment::COUNT];
    nothing[Commitment::Nothing.index()] = CERTAIN as u16;
    let difficulty = Difficulty {
        recipe_success_percent: percent,
        ..*Difficulty::of_level(HIGHEST_LEVEL)
    };
    let brief = CharacterBrief::of(mine);
    let planner = Planner {
        situation: &situation,
        context: TacticalContext::new(true, false, false),
        mine,
        my_brief: &brief,
        their_brief: &brief,
        their_moves: None,
        difficulty: &difficulty,
        experiences,
        contact: &ContactRecord::default(),
        retrying: false,
        values: None,
        their_shares: Shares::of(nothing),
        my_life: LifeScale::of(situation.me.life_maximum),
        their_life: LifeScale::of(situation.their_life_maximum),
        cancels_made: 0,
        rotation: 0,
        uses_modes: true,
        rested,
        rested_moves: &RestedMoves::NONE,
        willing: Willingness::WHOLE,
        caution_spent: false,
        tick: 0,
        landing_rates: None,
        their_stand: None,
        verdicts,
    };
    weigh(&planner)
}

/// What the move at `index` scores weighed by itself, as if its buttons were sure to go in,
/// and as `complex` says its buttons are.
fn alone(planner: &Planner, index: u16, complex: bool) -> Candidate {
    let profile = &planner.mine.moves()[index as usize];
    let prospect = planner.prospect(index, profile).expect("a move weighed from here");
    let prospect = super::Prospect { complex, ..prospect };
    planner.move_candidate(&planner.opposition(), &prospect)
}

/// What the candidate setting about the move at `index` scores among all a decision weighs.
fn among_all(planner: &Planner, index: u16) -> Candidate {
    let mut candidates = [Candidate::default(); MOST_CANDIDATES];
    let (count, _) = planner.weigh_all(&mut candidates);
    *candidates[..count]
        .iter()
        .find(|candidate| candidate.plan.action == Action::Move(index))
        .expect("the move is weighed")
}

fn plan_of(index: u16) -> Plan {
    Plan {
        action: Action::Move(index),
        ..Plan::default()
    }
}

#[test]
fn the_slip_of_a_motion_is_the_move_its_last_buttons_make_alone_or_its_directions_held() {
    let mine = catalog();
    let (motion, punch, dash) = (
        move_to(&mine, MOTION_STATE),
        move_to(&mine, PUNCH_STATE),
        move_to(&mine, DASH_STATE),
    );
    with_planner(&mine, HUNDRED, |planner| {
        let opposition = planner.opposition();
        let slip = planner.slip_of(&opposition, &plan_of(motion)).unwrap();
        assert_eq!(slip.plan.action, Action::Move(punch));
        assert_eq!(
            slip.score,
            alone(planner, punch, false).score,
            "weighed as the punch is"
        );
        let slip = planner.slip_of(&opposition, &plan_of(dash)).unwrap();
        let walk = planner.plain_candidate(&opposition, Action::WalkForward).unwrap();
        assert_eq!(slip.plan.action, Action::WalkForward, "a bare direction held is a step");
        assert_eq!((slip.score, slip.known_score), (walk.score, walk.known_score));
    });
}

#[test]
fn a_slip_whose_button_would_start_an_attack_that_rests_is_weighed_as_its_directions_held() {
    let mine = catalog();
    let (motion, punch) = (move_to(&mine, MOTION_STATE), move_to(&mine, PUNCH_STATE));
    let punch_start = AttackStart::of_catalog(Action::Move(punch), &mine).unwrap();
    let mut starts = RecentStarts::default();
    for _ in 0..RestRule::FAIR.most_starts {
        starts.note(punch_start, 0);
    }
    let rested = starts.rested(0, &RestRule::FAIR).knowing(&mine);
    with_planner_seeing(
        &mine,
        HUNDRED,
        &rested,
        &MoveExperiences::default(),
        &sight(),
        |planner| {
            assert!(planner.last_press_rests(motion));
            let opposition = planner.opposition();
            let slip = planner.slip_of(&opposition, &plan_of(motion)).unwrap();
            let walk = planner.plain_candidate(&opposition, Action::WalkForward).unwrap();
            assert_eq!(
                slip.plan.action,
                Action::WalkForward,
                "forward, held without its button"
            );
            assert_eq!((slip.score, slip.known_score), (walk.score, walk.known_score));
        },
    );
}

#[test]
fn a_move_on_the_very_buttons_of_an_attack_that_rests_is_no_candidate_from_the_same_stance() {
    let mine = catalog_with_a_sister();
    let (punch, sister) = (move_to(&mine, PUNCH_STATE), move_to(&mine, SISTER_PUNCH_STATE));
    let sister_start = AttackStart::of_catalog(Action::Move(sister), &mine).unwrap();
    let mut starts = RecentStarts::default();
    for _ in 0..RestRule::FAIR.most_starts {
        starts.note(sister_start, 0);
    }
    let rested = starts.rested(0, &RestRule::FAIR).knowing(&mine);
    let weighed = |rested: &Rested| {
        with_planner_seeing(
            &mine,
            HUNDRED,
            rested,
            &MoveExperiences::default(),
            &sight(),
            |planner| planner.prospect(punch, &mine.moves()[punch as usize]).is_some(),
        )
    };
    assert!(weighed(&Rested::NOTHING), "the punch is weighed while nothing rests");
    assert!(
        !weighed(&rested),
        "its buttons may make the sister, which rests: the punch isn't weighed"
    );
}

#[test]
fn a_slip_whose_move_cant_be_weighed_from_here_leaves_its_button_out_and_is_weighed_as_its_directions_held() {
    let mine = catalog();
    let motion = move_to(&mine, MOTION_STATE);
    let mut far = sight();
    show(&mut far, standing_at(FAR));
    with_planner_seeing(
        &mine,
        HUNDRED,
        &Rested::NOTHING,
        &MoveExperiences::default(),
        &far,
        |planner| {
            assert!(!planner.last_press_rests(motion), "nothing rests");
            let opposition = planner.opposition();
            let slip = planner.slip_of(&opposition, &plan_of(motion)).unwrap();
            let walk = planner.plain_candidate(&opposition, Action::WalkForward).unwrap();
            assert_eq!(
                slip.plan.action,
                Action::WalkForward,
                "the punch reaches nobody from here: forward, held without its button"
            );
            assert_eq!((slip.score, slip.known_score), (walk.score, walk.known_score));
            assert_eq!(slip.start, None);
        },
    );
}

/// Where an opponent stands that no punch reaches, in game units from the player.
const FAR: i32 = 250;

/// Hands that get every motion right.
pub(super) const HUNDRED: u8 = 100;

#[test]
fn a_motion_is_worth_as_much_of_itself_as_the_hands_get_right_and_the_rest_of_its_slip() {
    let mine = catalog();
    let (motion, punch) = (move_to(&mine, MOTION_STATE), move_to(&mine, PUNCH_STATE));
    for percent in [20, 99] {
        with_planner(&mine, percent, |planner| {
            let right = alone(planner, motion, true);
            let slip = alone(planner, punch, false);
            assert_ne!(right.score, slip.score, "the two are told apart");
            let weighed = among_all(planner, motion);
            let expected = |right: i32, slip: i32| {
                let percent = percent as i64;
                ((right as i64 * percent + slip as i64 * (100 - percent)) / 100) as i32
            };
            assert_eq!(weighed.score, expected(right.score, slip.score));
            assert_eq!(weighed.known_score, expected(right.known_score, slip.known_score));
            // At a fifth, a fifth of itself and four fifths of its slip; at 99, nearly itself.
            let near = match percent {
                20 => (right.score + 4 * slip.score) / 5,
                _ => right.score,
            };
            let off = (weighed.score - near).abs();
            assert!(
                off <= (right.score - slip.score).abs() / 100 + 1,
                "at {percent}: {} from {} and {}",
                weighed.score,
                right.score,
                slip.score
            );
            // What it is expected to come to when set about stays its own.
            assert_eq!(weighed.plan.expected, right.plan.expected);
        });
    }
}

#[test]
fn nothing_else_charges_a_motion_for_the_hands() {
    let mine = catalog();
    let motion = move_to(&mine, MOTION_STATE);
    with_planner(&mine, HUNDRED, |planner| {
        let as_a_motion = alone(planner, motion, true);
        let as_a_press = alone(planner, motion, false);
        assert_eq!(as_a_motion.score, as_a_press.score);
        assert_eq!(as_a_motion.known_score, as_a_press.known_score);
        let weighed = among_all(planner, motion);
        assert_eq!(weighed.score, as_a_motion.score, "hands that never slip cost nothing");
        assert_eq!(weighed.known_score, as_a_motion.known_score);
    });
}

#[test]
fn a_decision_on_a_motion_says_what_its_slip_is() {
    let mine = catalog();
    let (motion, punch) = (move_to(&mine, MOTION_STATE), move_to(&mine, PUNCH_STATE));
    let decision = with_planner(&mine, HUNDRED, |planner| planner.decide(&mut Random::new(1)));
    assert_eq!(decision.plan.action, Action::Move(motion), "the motion strikes hardest");
    assert!(decision.complex);
    assert_eq!(decision.slip.plan.action, Action::Move(punch));
    assert_eq!(decision.slip.start, AttackStart::of_catalog(Action::Move(punch), &mine));
}

/// What rests once the punch was started as often as the rule allows.
fn the_punch_resting(mine: &MoveCatalog) -> Rested {
    let punch = move_to(mine, PUNCH_STATE);
    let punch_start = AttackStart::of_catalog(Action::Move(punch), mine).unwrap();
    let mut starts = RecentStarts::default();
    for _ in 0..RestRule::FAIR.most_starts {
        starts.note(punch_start, 0);
    }
    starts.rested(0, &RestRule::FAIR).knowing(mine)
}

/// Whether the move at `index` is a candidate with `rested` and `experiences`.
fn offered(mine: &MoveCatalog, index: u16, rested: &Rested, experiences: &MoveExperiences) -> bool {
    offered_with_power(mine, index, rested, experiences, 0)
}

/// The same, with `power` in its player's bar.
fn offered_with_power(
    mine: &MoveCatalog,
    index: u16,
    rested: &Rested,
    experiences: &MoveExperiences,
    power: i32,
) -> bool {
    let mut sight = sight();
    sight.me.power = power;
    sight.me.power_maximum = BAR;
    with_planner_seeing(mine, HUNDRED, rested, experiences, &sight, |planner| {
        planner.prospect(index, &mine.moves()[index as usize]).is_some()
    })
}

/// A bar of three levels, and one level of it.
const BAR: i32 = 3000;
const ONE_LEVEL: i32 = 1000;

#[test]
fn a_motion_not_yet_seen_to_come_out_isnt_set_about_while_its_last_press_starts_what_rests() {
    let mine = catalog();
    let (motion, two_buttons) = (move_to(&mine, MOTION_STATE), move_to(&mine, TWO_BUTTON_STATE));
    let resting = the_punch_resting(&mine);
    let nothing_tried = MoveExperiences::default();
    assert!(
        offered(&mine, motion, &Rested::NOTHING, &nothing_tried),
        "offered with nothing resting"
    );
    assert!(
        !offered(&mine, motion, &resting, &nothing_tried),
        "its last press may make the punch, which rests"
    );
    // Once its buttons were seen to make it in this fight, it is offered as ever.
    let mut came_out = MoveExperiences::default();
    came_out.tried(motion, true);
    assert!(offered(&mine, motion, &resting, &came_out));
    // A move of one press read to make itself and nothing else is offered by its own rest
    // alone, though its buttons hold the punch's.
    with_planner_seeing(&mine, HUNDRED, &resting, &nothing_tried, &sight(), |planner| {
        assert!(planner.last_press_rests(two_buttons), "its press holds the punch's");
    });
    assert!(offered(&mine, two_buttons, &resting, &nothing_tried));
}

#[test]
fn a_motion_whose_power_need_is_unread_is_seen_to_come_out_only_at_a_level_it_came_out_at() {
    let mine = catalog();
    let motion = move_to(&mine, POWER_MOTION_STATE);
    assert!(mine.power_need_is_unread(&mine.moves()[motion as usize]));
    let resting = the_punch_resting(&mine);
    assert!(offered_with_power(
        &mine,
        motion,
        &Rested::NOTHING,
        &MoveExperiences::default(),
        0
    ));
    // Seen to come out with one level of the bar shown.
    let mut at_one = MoveExperiences::default();
    at_one.tried_with_power(motion, true, 1);
    assert!(
        offered_with_power(&mine, motion, &resting, &at_one, ONE_LEVEL),
        "it came out with as much shown"
    );
    assert!(
        offered_with_power(&mine, motion, &resting, &at_one, BAR),
        "and with more"
    );
    assert!(
        !offered_with_power(&mine, motion, &resting, &at_one, 0),
        "with less, its last press may make the punch, which rests"
    );
    assert!(
        offered_with_power(&mine, motion, &Rested::NOTHING, &at_one, 0),
        "with nothing resting, it is offered as ever"
    );
    // Come out with no level told, nothing says what it came out with.
    let mut untold = MoveExperiences::default();
    untold.tried(motion, true);
    assert!(!offered_with_power(&mine, motion, &resting, &untold, BAR));
}

#[test]
fn a_motion_that_ends_holding_down_presses_its_button_crouching() {
    let mine = catalog();
    let (down_motion, motion, crouching_punch) = (
        move_to(&mine, DOWN_MOTION_STATE),
        move_to(&mine, MOTION_STATE),
        move_to(&mine, CROUCHING_PUNCH_STATE),
    );
    let last = mine.frames_of(&mine.moves()[down_motion as usize]).last().unwrap().held;
    assert!(
        last.contains(PlayerButton::Down) && last.contains(PlayerButton::Right),
        "it ends holding down-forward"
    );
    // Slipped on, its button is taken for the crouching punch, crouching on the way.
    with_planner(&mine, HUNDRED, |planner| {
        let opposition = planner.opposition();
        let slip = planner.slip_of(&opposition, &plan_of(down_motion)).unwrap();
        assert_eq!(slip.plan.action, Action::Move(crouching_punch));
        assert_eq!(
            slip.start,
            AttackStart::of_catalog(Action::Move(crouching_punch), &mine)
        );
    });
    // With the crouching punch resting, its press would start what rests: the motion isn't
    // set about until it was seen to come out, and its slip holds its directions alone. The
    // motion that ends holding forward presses its button standing, and the standing punch
    // doesn't rest.
    let crouching_start = AttackStart::of_catalog(Action::Move(crouching_punch), &mine).unwrap();
    let mut starts = RecentStarts::default();
    for _ in 0..RestRule::FAIR.most_starts {
        starts.note(crouching_start, 0);
    }
    let resting = starts.rested(0, &RestRule::FAIR).knowing(&mine);
    with_planner_seeing(
        &mine,
        HUNDRED,
        &resting,
        &MoveExperiences::default(),
        &sight(),
        |planner| {
            assert!(planner.last_press_rests(down_motion));
            assert!(!planner.last_press_rests(motion), "its press is the standing punch's");
            let opposition = planner.opposition();
            let slip = planner.slip_of(&opposition, &plan_of(down_motion)).unwrap();
            assert!(!slip.plan.action.is_move(), "no button of it goes in");
            assert_eq!(slip.start, None);
        },
    );
    assert!(!offered(&mine, down_motion, &resting, &MoveExperiences::default()));
    assert!(offered(&mine, motion, &resting, &MoveExperiences::default()));
}

#[test]
fn a_slip_whose_hold_of_down_and_its_letting_go_would_finish_a_resting_command_leaves_its_button_out() {
    let mine = catalog_with_a_release_of_down();
    let (down_motion, crouching_punch) = (move_to(&mine, DOWN_MOTION_STATE), move_to(&mine, CROUCHING_PUNCH_STATE));
    let released = move_to(&mine, RELEASED_DOWN_STATE);
    let start = AttackStart::of_catalog(Action::Move(released), &mine).unwrap();
    let mut starts = RecentStarts::default();
    for _ in 0..RestRule::FAIR.most_starts {
        starts.note(start, 0);
    }
    // Something was pressed and let go of long before: what the hands held lately is known.
    let mut changes = crate::HeldChanges::NONE;
    changes.held(ButtonSet::EMPTY.with(PlayerButton::X), 2);
    changes.held(ButtonSet::EMPTY, 3);
    let resting = starts
        .rested(RESTED_AT, &RestRule::FAIR)
        .knowing(&mine)
        .after(&crate::HeldDirections::NONE, RESTED_AT)
        .after_changes(&changes);
    // Nothing rests: its slip presses its button, crouching on the way, for the crouching punch.
    with_planner(&mine, HUNDRED, |planner| {
        let slip = planner.slip_of(&planner.opposition(), &plan_of(down_motion)).unwrap();
        assert_eq!(slip.plan.action, Action::Move(crouching_punch));
    });
    // With the move on letting go of down resting, the down its hands hold through the motion
    // and let go of after the button would make that move from the crouching punch: the
    // button is left out.
    with_planner_seeing(
        &mine,
        HUNDRED,
        &resting,
        &MoveExperiences::default(),
        &sight(),
        |planner| {
            assert!(
                !planner.last_press_rests(down_motion),
                "the press by itself starts nothing that rests"
            );
            let slip = planner.slip_of(&planner.opposition(), &plan_of(down_motion)).unwrap();
            assert!(!slip.plan.action.is_move(), "no button of it goes in: {:?}", slip.plan);
            assert_eq!(slip.start, None);
        },
    );
}

/// What rests once the attack in `state` was started as often as the rule allows, with what the
/// hands held lately known: something pressed and let go of long before.
pub(super) fn resting_after_a_press(mine: &MoveCatalog, state: i32) -> Rested {
    let start = AttackStart::of_catalog(Action::Move(move_to(mine, state)), mine).unwrap();
    let mut starts = RecentStarts::default();
    for _ in 0..RestRule::FAIR.most_starts {
        starts.note(start, 0);
    }
    let mut changes = crate::HeldChanges::NONE;
    changes.held(ButtonSet::EMPTY.with(PlayerButton::X), 2);
    changes.held(ButtonSet::EMPTY, 3);
    starts
        .rested(RESTED_AT, &RestRule::FAIR)
        .knowing(mine)
        .after(&crate::HeldDirections::NONE, RESTED_AT)
        .after_changes(&changes)
}

#[test]
fn a_slip_whose_hold_of_down_could_start_a_resting_attack_holds_nothing_and_presses_nothing() {
    let mine = catalog_with_an_attack_on_down_held(None);
    let (down_motion, crouching_punch) = (move_to(&mine, DOWN_MOTION_STATE), move_to(&mine, CROUCHING_PUNCH_STATE));
    // Nothing rests: its slip holds down through the motion and presses for the crouching punch.
    with_planner(&mine, HUNDRED, |planner| {
        let slip = planner.slip_decided(&plan_of(down_motion));
        assert_eq!(slip.plan.action, Action::Move(crouching_punch));
        assert!(!slip.holds_nothing);
    });
    // With the attack on down held resting, down held crouches the player with control and
    // would put it there before anything is pressed: the hands hold nothing and wait.
    let resting = resting_after_a_press(&mine, DOWN_HELD_STATE);
    with_planner_seeing(
        &mine,
        HUNDRED,
        &resting,
        &MoveExperiences::default(),
        &sight(),
        |planner| {
            assert!(
                !planner.last_press_rests(down_motion),
                "the press by itself starts nothing that rests"
            );
            let slip = planner.slip_decided(&plan_of(down_motion));
            assert!(slip.holds_nothing, "{slip:?}");
            assert_eq!(slip.plan.action, Action::Wait);
            assert_eq!(slip.start, None);
        },
    );
}

/// A crouched player's state time the hold of a slip of the down motion reaches, and one it
/// can't: its motion and its wait for the crouch are a few ticks.
const REACHED_TIME: i32 = 1;
const UNREACHED_TIME: i32 = 200;

#[test]
fn a_slip_holds_nothing_where_down_held_reaches_the_state_time_a_resting_attack_on_it_asks() {
    for (least_time, suppressed) in [(REACHED_TIME, true), (UNREACHED_TIME, false)] {
        let mine = catalog_with_an_attack_on_down_held(Some(least_time));
        let (down_motion, crouching_punch) = (move_to(&mine, DOWN_MOTION_STATE), move_to(&mine, CROUCHING_PUNCH_STATE));
        let resting = resting_after_a_press(&mine, DOWN_HELD_STATE);
        with_planner_seeing(
            &mine,
            HUNDRED,
            &resting,
            &MoveExperiences::default(),
            &sight(),
            |planner| {
                let slip = planner.slip_decided(&plan_of(down_motion));
                assert_eq!(slip.holds_nothing, suppressed, "time >= {least_time}: {slip:?}");
                let action = if suppressed {
                    Action::Wait
                } else {
                    Action::Move(crouching_punch)
                };
                assert_eq!(slip.plan.action, action, "time >= {least_time}");
            },
        );
    }
}

/// Whether the slip of the down motion of `mine` holds nothing, the attack in `resting_state`
/// resting, its player seen as `seen` shows it.
fn slip_holds_nothing(mine: &MoveCatalog, resting_state: i32, seen: &Sight) -> bool {
    let down_motion = move_to(mine, DOWN_MOTION_STATE);
    let resting = resting_after_a_press(mine, resting_state);
    with_planner_seeing(mine, HUNDRED, &resting, &MoveExperiences::default(), seen, |planner| {
        let slip = planner.slip_decided(&plan_of(down_motion));
        assert!(!slip.holds_nothing || slip.plan.action == Action::Wait, "{slip:?}");
        slip.holds_nothing
    })
}

/// The common states standing free and crouching put a player in.
const STANDING_STATE_NUMBER: i32 = 0;
const CROUCHING_STATE_NUMBER: i32 = 11;
/// A state of a jump, which holding down doesn't leave.
const JUMPING_STATE_NUMBER: i32 = 50;

/// The sight of these tests with its player in `state`, of `state_type`, for `state_time`.
fn seen_in(state: i32, state_type: StateType, state_time: u16) -> Sight {
    let mut seen = sight();
    seen.me.body.state = state;
    seen.me.body.state_type = state_type;
    seen.me.body.state_time = state_time;
    seen
}

#[test]
fn a_hold_of_down_is_judged_from_where_its_player_is_for_everything_a_resting_entry_asks() {
    let standing = seen_in(STANDING_STATE_NUMBER, StateType::Standing, 0);
    let crouching_since = |time| seen_in(CROUCHING_STATE_NUMBER, StateType::Crouching, time);
    // What the hold reaches, and what it can't: each entry also asks down held.
    let cases: [(&str, &str, Sight, bool); 9] = [
        // The state time: from the time now in a crouch the hold keeps, from zero in one it enters.
        (
            "crouched long",
            "trigger1 = statetype = C\ntrigger1 = ctrl\ntrigger1 = time >= 200\n",
            crouching_since(199),
            true,
        ),
        (
            "crouched anew",
            "trigger1 = statetype = C\ntrigger1 = ctrl\ntrigger1 = time >= 200\n",
            crouching_since(0),
            false,
        ),
        // Control: either, as the character's own states may give it or take it away.
        (
            "without control",
            "trigger1 = statetype = C\ntrigger1 = ctrl = 0\n",
            standing,
            true,
        ),
        // The state: one of getting down, which the hold passes through.
        ("getting down", "trigger1 = stateno = 10\n", standing, true),
        // Its type: either, on the ground, as the character's files give it.
        (
            "crouching standing",
            "trigger1 = stateno = 11\ntrigger1 = statetype = S\n",
            standing,
            true,
        ),
        // The contact of the move under way: either.
        (
            "after contact",
            "trigger1 = statetype = C\ntrigger1 = movecontact\n",
            standing,
            true,
        ),
        // Power: exactly what the player has, unless it isn't read.
        (
            "power unread",
            "trigger1 = statetype = C\ntrigger1 = ctrl\ntrigger1 = power >= var(3)\n",
            standing,
            true,
        ),
        (
            "power short",
            "trigger1 = statetype = C\ntrigger1 = ctrl\ntrigger1 = power >= 5000\n",
            standing,
            false,
        ),
        // The state it is in now, which the hold keeps: in the air, holding down changes nothing.
        (
            "in the air",
            "trigger1 = statetype = A\n",
            seen_in(JUMPING_STATE_NUMBER, StateType::Air, 3),
            true,
        ),
    ];
    let found: Vec<_> = cases
        .iter()
        .map(|(name, triggers, seen, _)| {
            let mine = catalog_with_an_attack_on_down_held_when(triggers);
            (*name, slip_holds_nothing(&mine, DOWN_HELD_STATE, seen))
        })
        .collect();
    let expected: Vec<_> = cases
        .iter()
        .map(|(name, _, _, suppressed)| (*name, *suppressed))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn what_a_slip_makes_after_its_press_is_judged_with_control_or_without_and_its_move_not_come_out() {
    // From the crouching punch with control given back, and from a crouch it never left.
    for (name, triggers) in [
        (
            "from the punch with control",
            "trigger1 = stateno = 400\ntrigger1 = ctrl\n",
        ),
        ("crouching free", "trigger1 = statetype = C\ntrigger1 = ctrl\n"),
    ] {
        let mine = catalog_with_a_release_of_down_when(triggers);
        let down_motion = move_to(&mine, DOWN_MOTION_STATE);
        let resting = resting_after_a_press(&mine, RELEASED_DOWN_STATE);
        with_planner_seeing(
            &mine,
            HUNDRED,
            &resting,
            &MoveExperiences::default(),
            &sight(),
            |planner| {
                let slip = planner.slip_of(&planner.opposition(), &plan_of(down_motion)).unwrap();
                assert!(
                    !slip.plan.action.is_move(),
                    "{name}: no button of it goes in: {:?}",
                    slip.plan
                );
            },
        );
    }
}

/// An opponent seen up in a jump at `x`, moving along the ground by `moving` a tick.
fn in_the_air_at(x: i32, moving: i16) -> crate::OpponentSight {
    let mut seen = standing_at(x);
    seen.body.spot.y = -40;
    seen.body.motion.x = moving;
    seen.body.state = 50;
    seen.body.state_type = mugen_expressions::StateType::Air;
    seen
}

/// Whether the motion at `index`, seen to come out in this fight, is offered with the punch
/// resting and the opponent seen as `seen` is.
fn offered_seeing(mine: &MoveCatalog, index: u16, seen: crate::OpponentSight) -> bool {
    let mut came_out = MoveExperiences::default();
    came_out.tried(index, true);
    let mut shown = sight();
    show(&mut shown, seen);
    with_planner_seeing(mine, HUNDRED, &the_punch_resting(mine), &came_out, &shown, |planner| {
        planner.prospect(index, &mine.moves()[index as usize]).is_some()
    })
}

#[test]
fn a_motion_held_forward_isnt_set_about_while_an_opponent_in_the_air_may_turn_its_player_and_its_press_rests() {
    let mine = catalog();
    let motion = move_to(&mine, MOTION_STATE);
    assert!(
        offered_seeing(&mine, motion, standing_at(50)),
        "an opponent standing in front turns nobody"
    );
    assert!(
        offered_seeing(&mine, motion, in_the_air_at(50, 0)),
        "nor one up in the air in front and coming no nearer"
    );
    assert!(
        !offered_seeing(&mine, motion, in_the_air_at(-50, 0)),
        "one up in the air on its other side turns its player before the press"
    );
    // One coming in fast enough to be over it by the time its press goes in.
    assert!(!offered_seeing(&mine, motion, in_the_air_at(40, -A_UNIT_A_TICK * 8)));
    // With nothing resting, the motion is offered whatever may turn it.
    let mut shown = sight();
    show(&mut shown, in_the_air_at(-50, 0));
    let came_out = MoveExperiences::default();
    let offered = with_planner_seeing(&mine, HUNDRED, &Rested::NOTHING, &came_out, &shown, |planner| {
        planner.prospect(motion, &mine.moves()[motion as usize]).is_some()
    });
    assert!(offered);
}

#[test]
fn an_opponent_in_the_air_is_taken_to_come_over_from_where_it_was_seen_for_as_long_ago_as_that_was() {
    let mine = catalog();
    let motion = move_to(&mine, MOTION_STATE);
    // As traced: up in the air in a move, on no jump that was measured, three units a tick
    // toward its player and some forty away when it was seen, a quarter of a second ago. By
    // the press it is past its player's axis, which turns its player.
    let coming = -(3 * A_UNIT_A_TICK);
    assert!(!offered_seeing(&mine, motion, in_the_air_at(44, coming)));
    // Seen far enough away, at that speed, it isn't over its player by then.
    assert!(offered_seeing(&mine, motion, in_the_air_at(150, coming)));
}

#[test]
fn a_motion_held_forward_isnt_set_about_while_its_player_faces_away_from_an_opponent_on_the_ground_and_its_press_rests()
{
    let mine = catalog();
    let motion = move_to(&mine, MOTION_STATE);
    assert!(
        offered_seeing(&mine, motion, standing_at(50)),
        "free on its feet facing an opponent on the ground, nothing turns it"
    );
    assert!(
        !offered_seeing(&mine, motion, standing_at(-50)),
        "facing away from one on the ground, it is turned on its next tick, before the first direction is read"
    );
}

/// What rests once the attack in `state` was started as often as the rule allows.
fn resting_in(mine: &MoveCatalog, state: i32) -> Rested {
    let start = AttackStart::of_catalog(Action::Move(move_to(mine, state)), mine).unwrap();
    let mut starts = RecentStarts::default();
    for _ in 0..RestRule::FAIR.most_starts {
        starts.note(start, 0);
    }
    starts.rested(0, &RestRule::FAIR).knowing(mine)
}

#[test]
fn a_motion_that_presses_its_button_before_its_last_press_isnt_set_about_while_that_press_alone_rests() {
    let mine = catalog_with_button_motions();
    let (triple, motion) = (move_to(&mine, TRIPLE_PRESS_STATE), move_to(&mine, MOTION_STATE));
    // Both seen to come out in this fight: the waiver for the last press holds for both.
    let mut came_out = MoveExperiences::default();
    came_out.tried(triple, true);
    came_out.tried(motion, true);
    let punch_resting = the_punch_resting(&mine);
    assert!(
        offered(&mine, triple, &Rested::NOTHING, &came_out),
        "offered with nothing resting"
    );
    assert!(
        offered(&mine, triple, &resting_in(&mine, TWO_BUTTON_STATE), &came_out),
        "and with an attack its first press doesn't make resting"
    );
    assert!(
        !offered(&mine, triple, &punch_resting, &came_out),
        "its first press alone makes the punch, which rests, however often the motion came out"
    );
    // A motion whose frames before its last hold directions only presses nothing early: the
    // same last press, with the punch resting, is left to the waiver.
    with_planner_seeing(&mine, HUNDRED, &punch_resting, &came_out, &sight(), |planner| {
        assert!(!planner.earlier_press_rests(&mine.moves()[motion as usize]));
        assert!(planner.earlier_press_rests(&mine.moves()[triple as usize]));
    });
    assert!(offered(&mine, motion, &punch_resting, &came_out));
}

/// What counts once the attack in `state` was started `times` times.
fn started_in(mine: &MoveCatalog, state: i32, times: usize) -> Rested {
    let start = AttackStart::of_catalog(Action::Move(move_to(mine, state)), mine).unwrap();
    let mut starts = RecentStarts::default();
    for _ in 0..times {
        starts.note(start, 0);
    }
    starts.rested(0, &RestRule::FAIR).knowing(mine)
}

/// Whether the move in `state` is weighed as a cancel from the attack in `from`, a few ticks
/// into it, with `rested` counting and the move seen to come out in this fight.
fn weighed_as_a_cancel_from(mine: &MoveCatalog, state: i32, from: i32, rested: &Rested) -> bool {
    let index = move_to(mine, state);
    let mut came_out = MoveExperiences::default();
    came_out.tried(index, true);
    let mut in_the_move = sight();
    in_the_move.me.body = crate::BodySight {
        state: from,
        state_time: 3,
        state_type: mugen_expressions::StateType::Standing,
        move_type: mugen_expressions::MoveType::Attack,
        in_own_states: true,
        ..in_the_move.me.body
    };
    in_the_move.me.control = false;
    with_planner_seeing(mine, HUNDRED, rested, &came_out, &in_the_move, |planner| {
        planner
            .prospect(index, &mine.moves()[index as usize])
            .is_some_and(|prospect| prospect.preparation == crate::Preparation::Cancel)
    })
}

#[test]
fn a_motion_that_presses_its_button_early_isnt_pressed_as_a_cancel_from_its_own_state_without_room_for_two_starts() {
    let mine = catalog_with_button_motions_as_cancels();
    assert!(
        weighed_as_a_cancel_from(
            &mine,
            TRIPLE_PRESS_STATE,
            TRIPLE_PRESS_STATE,
            &started_in(&mine, TRIPLE_PRESS_STATE, 0)
        ),
        "with no start of it counting, it is weighed as a cancel from its own state"
    );
    assert!(
        !weighed_as_a_cancel_from(
            &mine,
            TRIPLE_PRESS_STATE,
            TRIPLE_PRESS_STATE,
            &started_in(&mine, TRIPLE_PRESS_STATE, 1)
        ),
        "with one counting, finishing its command twice would start it a third time"
    );
    // From another state, what its presses make is for the other checks to tell.
    assert!(weighed_as_a_cancel_from(
        &mine,
        TRIPLE_PRESS_STATE,
        PUNCH_STATE,
        &started_in(&mine, TRIPLE_PRESS_STATE, 1)
    ));
    // A motion whose frames before its last hold directions only presses nothing early.
    assert!(weighed_as_a_cancel_from(
        &mine,
        MOTION_STATE,
        MOTION_STATE,
        &started_in(&mine, MOTION_STATE, 1)
    ));
}

/// Whether the move in `state` is weighed as a cancel from the punch, a few ticks into it,
/// with `rested` counting and `experiences` saying what came out.
fn weighed_as_a_cancel_from_the_punch(
    mine: &MoveCatalog,
    state: i32,
    rested: &Rested,
    experiences: &MoveExperiences,
) -> bool {
    let index = move_to(mine, state);
    let mut in_the_punch = sight();
    in_the_punch.me.body = crate::BodySight {
        state: PUNCH_STATE,
        state_time: 3,
        state_type: mugen_expressions::StateType::Standing,
        move_type: mugen_expressions::MoveType::Attack,
        in_own_states: true,
        ..in_the_punch.me.body
    };
    in_the_punch.me.control = false;
    with_planner_seeing(mine, HUNDRED, rested, experiences, &in_the_punch, |planner| {
        planner
            .prospect(index, &mine.moves()[index as usize])
            .is_some_and(|prospect| prospect.preparation == crate::Preparation::Cancel)
    })
}

#[test]
fn a_press_of_more_than_one_button_isnt_pressed_as_a_cancel_while_the_plain_attack_of_one_of_them_rests_there() {
    let mine = catalog_with_presses_together();
    let nothing_tried = MoveExperiences::default();
    let strong_resting = resting_in(&mine, STRONG_PUNCH_STATE);
    for state in [TOGETHER_CANCEL_STATE, FORWARD_CANCEL_STATE] {
        assert_eq!(mine.moves()[move_to(&mine, state) as usize].frame_count, 1, "one press");
        assert!(
            weighed_as_a_cancel_from_the_punch(&mine, state, &Rested::NOTHING, &nothing_tried),
            "{state} is weighed as a cancel with nothing resting"
        );
        assert!(
            !weighed_as_a_cancel_from_the_punch(&mine, state, &strong_resting, &nothing_tried),
            "{state}: its `y` alone makes the strong punch from the punch's state, which rests"
        );
        // Once its press was seen to make it in this fight, it is weighed as a cancel as ever.
        let mut came_out = MoveExperiences::default();
        came_out.tried(move_to(&mine, state), true);
        assert!(weighed_as_a_cancel_from_the_punch(
            &mine,
            state,
            &strong_resting,
            &came_out
        ));
        // What rests is read where the press goes in: the punch, which `x` makes standing
        // free, isn't made by any of its buttons from the punch's state.
        assert!(weighed_as_a_cancel_from_the_punch(
            &mine,
            state,
            &the_punch_resting(&mine),
            &nothing_tried
        ));
    }
}

#[test]
fn a_press_of_a_button_with_a_direction_isnt_set_about_while_the_plain_attack_of_its_button_rests() {
    let mine = catalog_with_presses_together();
    let forward_punch = move_to(&mine, FORWARD_PUNCH_STATE);
    assert_eq!(mine.moves()[forward_punch as usize].frame_count, 1, "one press");
    let resting = the_punch_resting(&mine);
    let nothing_tried = MoveExperiences::default();
    assert!(offered(&mine, forward_punch, &Rested::NOTHING, &nothing_tried));
    assert!(
        !offered(&mine, forward_punch, &resting, &nothing_tried),
        "a variable tells whether forward with the punch's button makes it or the punch"
    );
    // Seen to come out, it is still withheld: the variable may have turned since, and the
    // punch's entry below catches its press then.
    let mut came_out = MoveExperiences::default();
    came_out.tried(forward_punch, true);
    assert!(!offered(&mine, forward_punch, &resting, &came_out));
    // Two buttons whose own entry is read to pass first make that move and nothing else.
    let two_buttons = move_to(&mine, TWO_BUTTON_STATE);
    assert!(offered(&mine, two_buttons, &resting, &nothing_tried));
}

/// A game unit a tick, in the fractions a body's motion is told in.
const A_UNIT_A_TICK: i16 = crate::MOTION_FRACTION as i16;

/// What a slip comes to, as far as a decision reads it.
fn slip_read(slip: Option<Candidate>) -> Option<(Plan, u8, i32, i32, bool, Option<AttackStart>)> {
    slip.map(|slip| {
        (
            slip.plan,
            slip.kind,
            slip.score,
            slip.known_score,
            slip.complex,
            slip.start,
        )
    })
}

#[test]
fn a_slip_taken_from_what_the_decision_weighed_is_the_slip_weighed_anew() {
    let catalogs = [
        catalog(),
        catalog_with_a_sister(),
        catalog_with_presses_together(),
        catalog_with_button_motions(),
        catalog_with_button_motions_as_cancels(),
        catalog_with_a_release_of_down(),
        catalog_with_an_attack_on_down_held(None),
        crate::test_character::catalog_with_an_air_kick_and_motion(),
    ];
    let mut far = sight();
    show(&mut far, standing_at(FAR));
    let mut compared = 0;
    for mine in &catalogs {
        for seen in [sight(), far] {
            let rested = Rested::NOTHING;
            with_planner_seeing(mine, 50, &rested, &MoveExperiences::default(), &seen, |planner| {
                let opposition = planner.opposition();
                let plain = PLAIN_ACTIONS.map(|action| planner.plain_candidate(&opposition, action));
                let mut shortlist = Shortlist::empty();
                planner.shortlist(&mut shortlist);
                let mut moves = [Candidate::default(); MOST_MOVES_WEIGHED];
                for (made, prospect) in moves.iter_mut().zip(shortlist.most_promising_first()) {
                    *made = planner.move_candidate(&opposition, prospect);
                }
                // As the decision keeps them: a motion's counting its slips by then.
                for made in moves[..shortlist.count].iter_mut().filter(|made| made.complex) {
                    if let Some(slip) = planner.slip_of(&opposition, &made.plan) {
                        *made = planner.counting_slips(*made, &slip);
                    }
                }
                let weighed = Weighed {
                    plain: Some(&plain),
                    moves: Some((&shortlist, &moves[..shortlist.count])),
                };
                for (index, profile) in mine.moves().iter().enumerate() {
                    let index = index as u16;
                    let prospect = planner.prospect(index, profile);
                    let preparations = [Some(Preparation::None), prospect.map(|prospect| prospect.preparation)];
                    for preparation in preparations.into_iter().flatten() {
                        let meant = Plan {
                            preparation,
                            ..plan_of(index)
                        };
                        assert_eq!(
                            slip_read(planner.slip_among(&opposition, &meant, &weighed)),
                            slip_read(planner.slip_of(&opposition, &meant)),
                            "move {index} prepared as {preparation:?}"
                        );
                        compared += 1;
                    }
                }
            });
        }
    }
    assert!(compared > 100, "{compared} slips compared");
}

/// The candidates of the shortlist are taken by their place in it: a debug build holds each one
/// taken to the move weighed anew, so that candidates out of their places, as a pass that sorted
/// or rewrote them before the slips would leave them, are caught there.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "a slip's move as weighed")]
fn a_slip_taken_from_candidates_out_of_their_places_is_caught_in_a_debug_build() {
    let catalogs = [
        catalog(),
        catalog_with_a_sister(),
        catalog_with_presses_together(),
        catalog_with_button_motions(),
        catalog_with_button_motions_as_cancels(),
        catalog_with_a_release_of_down(),
        catalog_with_an_attack_on_down_held(None),
        crate::test_character::catalog_with_an_air_kick_and_motion(),
    ];
    for mine in &catalogs {
        with_planner_seeing(
            mine,
            50,
            &Rested::NOTHING,
            &MoveExperiences::default(),
            &sight(),
            |planner| {
                let opposition = planner.opposition();
                let mut shortlist = Shortlist::empty();
                planner.shortlist(&mut shortlist);
                let mut moves = [Candidate::default(); MOST_MOVES_WEIGHED];
                for (made, prospect) in moves.iter_mut().zip(shortlist.most_promising_first()) {
                    *made = planner.move_candidate(&opposition, prospect);
                }
                // Each candidate one place on from its move.
                moves[..shortlist.count].rotate_left(1);
                let weighed = Weighed {
                    plain: None,
                    moves: Some((&shortlist, &moves[..shortlist.count])),
                };
                for index in 0..mine.moves().len() as u16 {
                    planner.slip_among(&opposition, &plan_of(index), &weighed);
                }
            },
        );
    }
}
