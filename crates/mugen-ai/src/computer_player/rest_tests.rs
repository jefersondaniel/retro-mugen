//! What a player knows beforehand of the attacks a move of its leads to, for the rest rule:
//! a move whose state goes on into an attack by itself rests with that attack from then on.
//! On the character of [`test_character`].
//!
//! [`test_character`]: crate::test_character

use mugen_expressions::MoveType;
use mugen_input::ButtonSet;

use super::*;
use crate::planner_tests::sight;
use crate::test_character::{catalog, move_to, Prepared, DASH_STATE, PUNCH_STATE};
use crate::HIGHEST_LEVEL;

/// More ticks than the dash's buttons take to go in.
const MOST_TICKS: usize = 40;

/// The highest level with hands that never slip.
fn sure_hands() -> Difficulty {
    Difficulty {
        recipe_success_percent: 100,
        ..*Difficulty::of_level(HIGHEST_LEVEL)
    }
}

#[test]
fn a_move_whose_state_goes_on_into_an_attack_by_itself_rests_with_that_attack() {
    let mine = Prepared::of(catalog());
    let (dash, punch) = (move_to(&mine, DASH_STATE), move_to(&mine, PUNCH_STATE));
    let difficulty = sure_hands();
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 1);
    let mut shown = sight();
    for _ in 0..=difficulty.observation_delay {
        player.step(&shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], false);
    }
    let read = *player
        .take_in(&shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], &difficulty, true)
        .faced();
    let plan = Plan {
        action: Action::Move(dash),
        ..Plan::default()
    };
    let decision = Decision {
        plan,
        kind: plan.action.kind(&mine) as u8,
        complex: true,
        ..Decision::default()
    };
    player.start(decision, &read, &mine, &difficulty, false);
    // Its last frame is held as often as its frames come to it, each time after something else.
    let frames = mine.frames_of(&mine.moves()[dash as usize]);
    let last = frames.last().unwrap().held;
    let comes_to = |held: &[ButtonSet]| {
        let mut before = ButtonSet::EMPTY;
        held.iter()
            .filter(|now| {
                let begins = **now == last && before != last;
                before = **now;
                begins
            })
            .count()
    };
    let times = comes_to(&frames.iter().map(|frame| frame.held).collect::<Vec<_>>());
    let mut held = Vec::new();
    while comes_to(&held) < times && held.len() < MOST_TICKS {
        held.push(player.step(&shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], true));
    }
    assert_eq!(comes_to(&held), times, "the dash's buttons went in: {held:?}");

    // The dash comes out, and goes on into the punch's state with no button pressed for it.
    shown.me.body.state = DASH_STATE;
    shown.me.control = false;
    player.step(&shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], true);
    assert_eq!(player.awaited, None, "the dash was seen to come out");
    shown.me.body.state = PUNCH_STATE;
    shown.me.body.move_type = MoveType::Attack;
    player.step(&shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], true);
    let punch_start = AttackStart::of_catalog(Action::Move(punch), &mine).unwrap();
    let mut started = RecentStarts::default();
    started.note(punch_start, player.tick);
    assert_eq!(player.starts_counted(), started, "the punch was started once");

    let resting_moves = |player: &ComputerPlayer| {
        let rested = player.rested(&mine);
        player.other_outcomes.resting_with(&rested)
    };
    assert!(!resting_moves(&player).holds(dash), "the punch doesn't rest yet");
    player.count_a_start(punch_start);
    assert!(player.rested(&mine).holds(punch_start));
    assert!(
        resting_moves(&player).holds(dash),
        "the dash is a way to the punch once more"
    );
}

#[test]
fn a_move_that_comes_back_into_its_own_state_leads_to_nothing_else() {
    let mine = Prepared::of(catalog());
    let punch = move_to(&mine, PUNCH_STATE);
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 1);
    player.execution.start(
        Plan {
            action: Action::Move(punch),
            ..Plan::default()
        },
        1,
    );
    player.own_state = PUNCH_STATE;
    assert_eq!(player.move_left(PUNCH_STATE, &mine), None);
    player.own_state = 0;
    assert_eq!(player.move_left(PUNCH_STATE, &mine), Some(punch));
    assert_eq!(player.move_left(DASH_STATE, &mine), None, "a state of another move");
}

/// A player at the highest level with sure hands that has watched its own player in the punch's
/// state, `state_time` ticks into it, for as long as it takes to see its opponent, and has set
/// about the punch as a cancel from there: the punch pressed in the very state it leads to.
fn a_punch_pressed_as_a_cancel_in_its_own_state(mine: &Prepared, shown: &Sight) -> ComputerPlayer {
    let punch = move_to(mine, PUNCH_STATE);
    let difficulty = sure_hands();
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 1);
    for _ in 0..=difficulty.observation_delay {
        player.step(shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], false);
    }
    let read = *player
        .take_in(shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], &difficulty, true)
        .faced();
    let action = Action::Move(punch);
    let decision = Decision {
        plan: Plan {
            action,
            preparation: Preparation::Cancel,
            ..Plan::default()
        },
        kind: action.kind(mine) as u8,
        start: AttackStart::of_catalog(action, mine),
        ..Decision::default()
    };
    player.start(decision, &read, mine, &difficulty, false);
    player
}

/// What these tests show of the player's own: in the punch's state, `state_time` ticks in.
fn in_the_punch(state_time: u16) -> Sight {
    let mut shown = sight();
    shown.me.body.state = PUNCH_STATE;
    shown.me.body.state_time = state_time;
    shown.me.body.move_type = MoveType::Attack;
    shown.me.control = false;
    shown
}

#[test]
fn a_cancel_pressed_in_the_state_it_leads_to_is_counted_once_when_that_state_is_entered_again() {
    let mine = Prepared::of(catalog());
    let punch = move_to(&mine, PUNCH_STATE);
    let mut state_time = 5;
    let mut player = a_punch_pressed_as_a_cancel_in_its_own_state(&mine, &in_the_punch(state_time));
    // Its button goes in and its state is looked for, while its player goes on in the punch it
    // was in before.
    while player.awaited == Some(punch) && state_time < MOST_TICKS as u16 {
        state_time += 1;
        player.step(
            &in_the_punch(state_time),
            mine.lent(),
            [mine.lent(); ENEMIES_SEEN],
            true,
        );
    }
    assert_eq!(player.awaited, None, "its buttons were judged");
    assert_eq!(
        player.starts_counted(),
        RecentStarts::default(),
        "being in the state already is no start"
    );
    // A few ticks later the punch's state is entered again.
    for _ in 0..3 {
        state_time += 1;
        player.step(
            &in_the_punch(state_time),
            mine.lent(),
            [mine.lent(); ENEMIES_SEEN],
            true,
        );
    }
    player.step(&in_the_punch(1), mine.lent(), [mine.lent(); ENEMIES_SEEN], true);
    let entered_on = player.tick;
    for state_time in 2..10 {
        player.step(
            &in_the_punch(state_time),
            mine.lent(),
            [mine.lent(); ENEMIES_SEEN],
            true,
        );
    }
    let mut started = RecentStarts::default();
    started.note(AttackStart::of_catalog(Action::Move(punch), &mine).unwrap(), entered_on);
    assert_eq!(player.starts_counted(), started, "the entry is counted, once");
}

#[test]
fn a_cancel_whose_state_is_entered_again_as_it_is_looked_for_is_counted_once() {
    let mine = Prepared::of(catalog());
    let punch = move_to(&mine, PUNCH_STATE);
    let mut state_time = 5;
    let mut player = a_punch_pressed_as_a_cancel_in_its_own_state(&mine, &in_the_punch(state_time));
    // Its button goes in on the tick it is set about; the tick after, the punch is entered
    // again, and seen so as its state is looked for.
    state_time += 1;
    player.step(
        &in_the_punch(state_time),
        mine.lent(),
        [mine.lent(); ENEMIES_SEEN],
        true,
    );
    assert_eq!(player.awaited, Some(punch), "its state is looked for");
    player.step(&in_the_punch(1), mine.lent(), [mine.lent(); ENEMIES_SEEN], true);
    let entered_on = player.tick;
    for state_time in 2..10 {
        player.step(
            &in_the_punch(state_time),
            mine.lent(),
            [mine.lent(); ENEMIES_SEEN],
            true,
        );
    }
    assert_eq!(player.awaited, None, "its buttons were judged");
    let mut started = RecentStarts::default();
    started.note(AttackStart::of_catalog(Action::Move(punch), &mine).unwrap(), entered_on);
    assert_eq!(player.starts_counted(), started, "the entry is counted, once");
}
