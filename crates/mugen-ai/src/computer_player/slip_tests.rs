//! What hands that slip on a motion press, and what the player makes of it: only the motion's
//! last frame goes in, on the tick the motion would have ended, and it is taken, tried, rested
//! and summed up as the move those buttons make, or as nothing where they make none. Nothing
//! is learned of the move that was meant. On the character of [`test_character`].
//!
//! [`test_character`]: crate::test_character

use mugen_characters::MoveCatalog;
use mugen_expressions::{MoveType, StateType};
use mugen_input::ButtonSet;

use super::*;
use crate::planner_tests::sight;
use crate::test_character::{
    catalog, move_to, Prepared, CROUCHING_PUNCH_STATE, DASH_STATE, DOWN_MOTION_STATE, MOTION_STATE, PUNCH_STATE,
};
use crate::{MoveExperience, HIGHEST_LEVEL};

/// More ticks than any motion of the character, and its letting go before it, take.
const MOST_TICKS: usize = 40;

/// The player standing free, facing its opponent.
fn standing_free() -> Situation {
    let mut situation = Situation::default();
    situation.me.control = true;
    situation.me.body.state_type = StateType::Standing;
    situation.me.body.in_own_states = true;
    situation.facing_opponent = true;
    situation
}

/// What `execution` holds on each tick standing free, until it is no longer busy or `ticks` are
/// over, with how it ended.
fn held_by(mut execution: Execution, mine: &MoveCatalog, ticks: usize) -> (Vec<ButtonSet>, Progress) {
    let situation = standing_free();
    let mut held = Vec::new();
    for _ in 0..ticks {
        let (now, progress) = execution.step(&situation, mine, None);
        if progress != Progress::Busy {
            return (held, progress);
        }
        execution.held(now);
        held.push(now);
    }
    (held, Progress::Busy)
}

fn move_plan(index: u16) -> Plan {
    Plan {
        action: Action::Move(index),
        ..Plan::default()
    }
}

#[test]
fn a_slipped_motion_presses_its_last_frame_when_the_motion_would_have_ended_and_none_of_its_directions() {
    let mine = Prepared::of(catalog());
    let (motion, punch) = (move_to(&mine, MOTION_STATE), move_to(&mine, PUNCH_STATE));
    let last = mine.frames_of(&mine.moves()[motion as usize]).last().unwrap().held;
    let mut right = Execution::default();
    right.start(move_plan(motion), 1);
    let mut slipped = Execution::default();
    slipped.start_fumbling(motion, Preparation::None, move_plan(punch), NO_HOLD);
    let (right_held, _) = held_by(right, &mine, MOST_TICKS);
    let (slipped_held, _) = held_by(slipped, &mine, MOST_TICKS);
    let pressed_at = right_held
        .iter()
        .position(|held| *held == last)
        .expect("the motion ends");
    assert!(
        right_held[..pressed_at].iter().any(|held| !held.is_empty()),
        "a motion right has directions before its last frame: {right_held:?}"
    );
    assert_eq!(slipped_held.iter().position(|held| *held == last), Some(pressed_at));
    assert!(
        slipped_held[..pressed_at].iter().all(|held| held.is_empty()),
        "nothing of its directions: {slipped_held:?}"
    );

    // Its buttons are taken for the punch: the punch's state is what is looked for.
    let mut execution = Execution::default();
    execution.start_fumbling(motion, Preparation::None, move_plan(punch), NO_HOLD);
    let mut situation = standing_free();
    for _ in 0..=pressed_at {
        let (held, _) = execution.step(&situation, &mine, None);
        execution.held(held);
    }
    situation.me.body.state = PUNCH_STATE;
    situation.me.body.move_type = MoveType::Attack;
    situation.me.control = false;
    assert_eq!(execution.step(&situation, &mine, None).1, Progress::Entered);
    assert_eq!(execution.plan().action, Action::Move(punch));
}

/// What `execution` holds on each tick, the player standing free until it has held down for
/// `crouches_after` ticks and crouching free from then, until a state is looked for or `ticks`
/// are over.
fn held_crouching_after(
    mut execution: Execution,
    mine: &MoveCatalog,
    crouches_after: usize,
    ticks: usize,
) -> Vec<ButtonSet> {
    let mut situation = standing_free();
    let mut held = Vec::new();
    let mut down_ticks = 0;
    for _ in 0..ticks {
        let (now, progress) = execution.step(&situation, mine, None);
        if progress != Progress::Busy {
            break;
        }
        execution.held(now);
        held.push(now);
        down_ticks = if now.contains(mugen_input::PlayerButton::Down) {
            down_ticks + 1
        } else {
            0
        };
        if down_ticks >= crouches_after {
            situation.me.body.state_type = StateType::Crouching;
        }
        if execution.plan().action.is_move() && !execution.is_entering() {
            break;
        }
    }
    held
}

#[test]
fn a_slipped_motion_ending_down_forward_holds_down_through_it_and_presses_its_last_frame_once_crouched() {
    let mine = Prepared::of(catalog());
    let (down_motion, crouching_punch) = (move_to(&mine, DOWN_MOTION_STATE), move_to(&mine, CROUCHING_PUNCH_STATE));
    let last = mine.frames_of(&mine.moves()[down_motion as usize]).last().unwrap().held;
    let down = ButtonSet::EMPTY.with(mugen_input::PlayerButton::Down);
    let mut right = Execution::default();
    right.start(move_plan(down_motion), 1);
    let (right_held, _) = held_by(right, &mine, MOST_TICKS);
    let pressed_at = right_held
        .iter()
        .position(|held| *held == last)
        .expect("the motion ends");
    let slipped = || {
        let mut execution = Execution::default();
        execution.start_fumbling(down_motion, Preparation::None, move_plan(crouching_punch), NO_HOLD);
        execution
    };
    // Crouched on the first tick down is held, it presses on the tick the motion would have
    // ended, holding down all through it: down and nothing else before, as a crouch is held.
    let held = held_crouching_after(slipped(), &mine, 1, MOST_TICKS);
    assert_eq!(held.iter().position(|held| *held == last), Some(pressed_at), "{held:?}");
    let begins_at = held.iter().position(|held| !held.is_empty()).unwrap();
    assert!(held[begins_at..pressed_at].iter().all(|held| *held == down), "{held:?}");
    // A player that is slower to crouch than the motion is long is waited for, down held.
    let slow = pressed_at - begins_at + 2;
    let held = held_crouching_after(slipped(), &mine, slow, MOST_TICKS);
    let pressed_late = held
        .iter()
        .position(|held| *held == last)
        .expect("it presses once crouched");
    assert_eq!(pressed_late, begins_at + slow, "{held:?}");
    assert!(
        held[begins_at..pressed_late].iter().all(|held| *held == down),
        "{held:?}"
    );
    // One that never crouches isn't waited for longer than crouching takes, and its button
    // never goes in: the slip was weighed crouching. Its directions are held instead, and
    // nothing is looked for.
    let mut never = slipped();
    let mut situation = standing_free();
    let directions = last.only(&[
        mugen_input::PlayerButton::Up,
        mugen_input::PlayerButton::Down,
        mugen_input::PlayerButton::Left,
        mugen_input::PlayerButton::Right,
    ]);
    let mut held = Vec::new();
    let mut over = None;
    for tick in 0..MOST_TICKS {
        let (now, progress) = never.step(&situation, &mine, None);
        never.held(now);
        held.push(now);
        situation.me.body.state_type = StateType::Standing;
        if progress != Progress::Busy {
            over = Some((tick, progress));
            break;
        }
    }
    assert!(
        held.iter().all(|held| held.difference(directions).is_empty()),
        "no button goes in: {held:?}"
    );
    let gave_up_at = pressed_at + crate::planner::CROUCH_TICKS as usize - 1;
    assert_eq!(held[gave_up_at], directions, "its directions held from then: {held:?}");
    assert!(!never.plan().action.is_move(), "what is under way is waiting");
    assert!(
        matches!(over, Some((_, Progress::Done))),
        "it is over as a plain action held: {over:?}"
    );
}

/// The ticks the hands are busy with the motion of the move at `index`.
fn motion_ticks(mine: &MoveCatalog, index: u16) -> usize {
    let frames = mine.frames_of(&mine.moves()[index as usize]);
    frames.iter().map(|frame| frame.ticks.max(1) as usize).sum()
}

fn walking_in() -> Plan {
    Plan {
        action: Action::WalkForward,
        ..Plan::default()
    }
}

#[test]
fn a_slipped_dash_holds_its_last_direction_through_the_motion_and_is_over() {
    let mine = Prepared::of(catalog());
    let dash = move_to(&mine, DASH_STATE);
    let frames = mine.frames_of(&mine.moves()[dash as usize]);
    let last = frames.last().unwrap();
    let mut right = Execution::default();
    right.start(move_plan(dash), 1);
    let (right_held, _) = held_by(right, &mine, MOST_TICKS);
    // The motion begins on the first tick something is held, and its last frame goes in once
    // the frames before it are over.
    let begins_at = right_held.iter().position(|held| !held.is_empty()).unwrap();
    let before_last: usize = frames[..frames.len() - 1]
        .iter()
        .map(|frame| frame.ticks.max(1) as usize)
        .sum();
    let pressed_at = begins_at + before_last;
    assert_eq!(right_held[pressed_at], last.held);

    let mut slipped = Execution::default();
    slipped.start_fumbling(dash, Preparation::None, walking_in(), NO_HOLD);
    let (held, ended) = held_by(slipped, &mine, MOST_TICKS);
    assert_eq!(ended, Progress::Done, "no state is looked for");
    assert!(held[..begins_at].iter().all(|held| held.is_empty()), "{held:?}");
    assert_eq!(
        held[begins_at..],
        vec![last.held; motion_ticks(&mine, dash)][..],
        "a step forward"
    );
}

#[test]
fn a_slip_taken_for_a_plain_action_holds_the_last_directions_through_the_motion_without_its_button() {
    let mine = Prepared::of(catalog());
    let motion = move_to(&mine, MOTION_STATE);
    let mut right = Execution::default();
    right.start(move_plan(motion), 1);
    let (right_held, _) = held_by(right, &mine, MOTION_TICKS_AT_MOST);
    let begins_at = right_held.iter().position(|held| !held.is_empty()).unwrap();
    let last = mine.frames_of(&mine.moves()[motion as usize]).last().unwrap().held;
    let forward = last.only(&[mugen_input::PlayerButton::Right]);
    assert!(
        !forward.is_empty() && forward != last,
        "the motion ends in forward and a button"
    );

    let mut slipped = Execution::default();
    slipped.start_fumbling(motion, Preparation::None, walking_in(), NO_HOLD);
    let (held, ended) = held_by(slipped, &mine, MOST_TICKS);
    assert_eq!(ended, Progress::Done);
    assert!(held[..begins_at].iter().all(|held| held.is_empty()), "{held:?}");
    assert_eq!(
        held[begins_at..],
        vec![forward; motion_ticks(&mine, motion)][..],
        "no button goes in"
    );
}

#[test]
fn a_slip_taken_for_a_plain_action_is_held_as_long_as_the_plain_action_when_the_motion_is_shorter() {
    let mine = Prepared::of(catalog());
    let dash = move_to(&mine, DASH_STATE);
    let hold = motion_ticks(&mine, dash) as u8 + LONGER_BY;
    let mut walk = Execution::default();
    walk.start(walking_in(), hold);
    let (walked, walk_ended) = held_by(walk, &mine, MOST_TICKS);
    let mut slipped = Execution::default();
    slipped.start_fumbling(dash, Preparation::None, walking_in(), hold);
    let (held, ended) = held_by(slipped, &mine, MOST_TICKS);
    assert_eq!(ended, walk_ended);
    assert_eq!(held.len(), walked.len(), "{held:?} against {walked:?}");
    let forward = ButtonSet::EMPTY.with(mugen_input::PlayerButton::Right);
    let begins_at = held.iter().position(|held| !held.is_empty()).unwrap();
    assert!(held[begins_at..].iter().all(|held| *held == forward), "{held:?}");
}

/// On how many ticks a fumbled motion of the move at `index` taken as `plan`, which presses
/// no button, holds something, set about by the player of [`all_slip`].
fn directions_held_for(mine: &MoveCatalog, index: u16, plan: Plan) -> usize {
    let mut execution = Execution::default();
    execution.start_fumbling(index, Preparation::None, plan, all_slip().decision_interval);
    let (held, _) = held_by(execution, mine, MOST_TICKS);
    held.iter().filter(|held| !held.is_empty()).count()
}

/// Ticks held for no plain action: what a fumbled motion's directions are then held for is
/// the motion's.
const NO_HOLD: u8 = 0;
/// How many ticks longer than a motion a plain action is held, in a test.
const LONGER_BY: u8 = 6;

/// Enough ticks for a motion right to have begun.
const MOTION_TICKS_AT_MOST: usize = 8;

/// A player of the character, shown [`sight`] for as long as it takes to see its opponent, and
/// what the last tick came to with the enemy it faces.
fn a_player_and_its_read(mine: &Prepared) -> (ComputerPlayer, Read<'_>) {
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 1);
    let sight = sight();
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    for _ in 0..=difficulty.observation_delay {
        player.step(&sight, mine.lent(), [mine.lent(); ENEMIES_SEEN], false);
    }
    let reads = player.take_in(&sight, mine.lent(), [mine.lent(); ENEMIES_SEEN], difficulty, true);
    (player, *reads.faced())
}

/// What the planner of `player` decides the motion `meant` is, as a decision whose hands slip.
fn deciding_on(player: &ComputerPlayer, read: &Read, mine: &MoveCatalog, meant: u16) -> Decision {
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let rested = player.rested(mine);
    let rested_moves = player.other_outcomes.resting_with(&rested);
    let planner = player.planner(read, mine, difficulty, &rested, &rested_moves);
    let plan = move_plan(meant);
    Decision {
        plan,
        kind: Action::Move(meant).kind(mine) as u8,
        complex: true,
        slip: planner.slip_decided(&plan),
        start: AttackStart::of_catalog(plan.action, mine),
        ..Decision::default()
    }
}

/// Hands that slip on every motion.
fn all_slip() -> Difficulty {
    Difficulty {
        recipe_success_percent: 0,
        ..*Difficulty::of_level(HIGHEST_LEVEL)
    }
}

#[test]
fn a_slip_is_tried_rested_and_judged_as_the_move_its_buttons_make_and_the_meant_move_learns_nothing() {
    let mine = Prepared::of(catalog());
    let (motion, punch) = (move_to(&mine, MOTION_STATE), move_to(&mine, PUNCH_STATE));
    let (mut player, read) = a_player_and_its_read(&mine);
    let decision = deciding_on(&player, &read, &mine, motion);
    assert_eq!(decision.slip.plan.action, Action::Move(punch), "{:?}", decision.slip);
    let punch_start = AttackStart::of_catalog(Action::Move(punch), &mine).unwrap();
    assert_eq!(decision.slip.start, Some(punch_start));
    assert!(
        decision.slip.plan.contact.is_made(),
        "its reach is guessed as the punch's"
    );

    let given_contact = player.given_contact_of(&decision.slip.plan, &read, &mine, &all_slip());
    assert_ne!(
        given_contact,
        GivenContact::default(),
        "what touching would change is the punch's"
    );
    player.start(decision, &read, &mine, &all_slip(), false);
    assert!(player.notes().decision.slipped);
    assert_eq!(player.notes().decision.plan.action, Action::Move(punch));
    assert_eq!(player.counters.slips, 1);
    assert_eq!(player.awaited, Some(punch));
    assert_eq!(player.starting, Some(punch_start));
    assert_eq!(player.window.judged_move, Some(punch));
    assert_eq!(player.window.kind, Action::Move(punch).kind(&mine) as u8);
    assert_eq!(player.window.given_contact, given_contact);

    // Its buttons go in, and the punch comes out.
    let mut shown = sight();
    let mut pressed = false;
    for _ in 0..MOST_TICKS {
        let held = player.step(&shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], true);
        let directions = held.difference(ButtonSet::EMPTY.with(mugen_input::PlayerButton::X));
        if held.contains(mugen_input::PlayerButton::X) {
            pressed = true;
            break;
        }
        assert!(directions.is_empty(), "nothing of the motion's directions: {held:?}");
    }
    assert!(pressed, "the last frame's button went in");
    shown.me.body.state = PUNCH_STATE;
    shown.me.body.move_type = MoveType::Attack;
    shown.me.control = false;
    player.step(&shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], true);

    let tried = player.experiences.of(punch);
    assert_eq!((tried.attempted, tried.accepted), (1, 1), "tried as the punch");
    assert_eq!(player.window.entered_move, Some(punch));
    let mut started = RecentStarts::default();
    started.note(punch_start, player.tick);
    assert_eq!(player.recent_starts, started, "rested as the punch, once");
    assert_eq!(
        player.experiences.of(motion),
        MoveExperience::default(),
        "the motion learns nothing"
    );
    assert_eq!(
        player.other_outcomes,
        OtherOutcomes::default(),
        "nor came out as anything"
    );
    assert_eq!(
        player.window.contact,
        ContactSeen::Awaited,
        "its touching is followed as the punch's"
    );
}

#[test]
fn a_slipped_dash_tries_no_move_and_is_summed_up_as_walking_in() {
    let mine = Prepared::of(catalog());
    let dash = move_to(&mine, DASH_STATE);
    let (mut player, read) = a_player_and_its_read(&mine);
    let decision = deciding_on(&player, &read, &mine, dash);
    assert_eq!(
        decision.slip.plan.action,
        Action::WalkForward,
        "a dash fumbled is a step"
    );
    assert_eq!(decision.slip.start, None);
    player.start(decision, &read, &mine, &all_slip(), false);
    assert_eq!(player.counters.moves_tried, 0);
    assert_eq!(player.awaited, None);
    assert_eq!(player.starting, None);
    assert_eq!(player.window.judged_move, None);
    assert_eq!(player.window.kind, Action::WalkForward.kind(&mine) as u8);
    assert_eq!(player.notes().decision.plan.action, Action::WalkForward);

    let shown = sight();
    let mut held = Vec::new();
    while player.counters.decisions == 1 && held.len() < MOST_TICKS {
        held.push(player.step(&shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], true));
    }
    held.pop();
    let last = mine.frames_of(&mine.moves()[dash as usize]).last().unwrap();
    let pressed: Vec<_> = held.iter().filter(|held| !held.is_empty()).collect();
    let ticks = directions_held_for(&mine, dash, walking_in());
    assert!(ticks >= motion_ticks(&mine, dash));
    assert_eq!(pressed, vec![&last.held; ticks], "held as long as a step is: {held:?}");
    assert_eq!(player.experiences.of(dash), MoveExperience::default());
}

#[test]
fn a_slip_whose_button_would_start_an_attack_that_rests_leaves_it_out_and_walks_in() {
    let mine = Prepared::of(catalog());
    let (motion, punch) = (move_to(&mine, MOTION_STATE), move_to(&mine, PUNCH_STATE));
    let (mut player, _) = a_player_and_its_read(&mine);
    // The punch was started as often as the rule allows: it rests.
    let punch_start = AttackStart::of_catalog(Action::Move(punch), &mine).unwrap();
    for _ in 0..RestRule::FAIR.most_starts {
        player.count_a_start(punch_start);
    }
    let sight = sight();
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let read = *player
        .take_in(&sight, mine.lent(), [mine.lent(); ENEMIES_SEEN], difficulty, true)
        .faced();
    assert!(player.rested(&mine).holds(punch_start));
    let decision = deciding_on(&player, &read, &mine, motion);
    assert_eq!(decision.slip.plan.action, Action::WalkForward, "{:?}", decision.slip);
    assert_eq!(decision.slip.start, None);
    player.start(decision, &read, &mine, &all_slip(), false);
    assert_eq!((player.awaited, player.starting), (None, None));
    assert_eq!(player.counters.moves_tried, 0);

    let mut held = Vec::new();
    while player.counters.decisions == 1 && held.len() < MOST_TICKS {
        held.push(player.step(&sight, mine.lent(), [mine.lent(); ENEMIES_SEEN], true));
    }
    held.pop();
    assert!(
        held.iter().all(|held| !held.contains(mugen_input::PlayerButton::X)),
        "the button that would start the punch never goes in: {held:?}"
    );
    let forward = ButtonSet::EMPTY.with(mugen_input::PlayerButton::Right);
    let pressed: Vec<_> = held.iter().filter(|held| !held.is_empty()).copied().collect();
    let ticks = directions_held_for(&mine, motion, walking_in());
    assert_eq!(pressed, vec![forward; ticks], "held as long as a step is: {held:?}");
    assert_eq!(player.experiences.of(motion), MoveExperience::default());
    assert_eq!(player.experiences.of(punch), MoveExperience::default());
}

/// What `execution` folds into.
fn folded(execution: &Execution) -> Vec<u32> {
    let mut numbers = Vec::new();
    execution.fold(|number| numbers.push(number));
    numbers
}

#[test]
fn a_motion_fumbled_folds_apart_from_the_same_buttons_pressed_right() {
    let mine = Prepared::of(catalog());
    let (motion, punch) = (move_to(&mine, MOTION_STATE), move_to(&mine, PUNCH_STATE));
    let mut right = Execution::default();
    right.start(move_plan(punch), 1);
    let mut fumbled = Execution::default();
    fumbled.start_fumbling(motion, Preparation::None, move_plan(punch), NO_HOLD);
    assert_eq!(fumbled.plan(), right.plan(), "the same plan");
    assert_ne!(folded(&fumbled), folded(&right), "pressed from another move's frames");
}
