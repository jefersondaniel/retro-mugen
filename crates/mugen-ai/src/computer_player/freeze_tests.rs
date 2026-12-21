//! What a pause that freezes the fight does to a computer player's hands and to what it learns:
//! while its player is seen held, nothing new is begun and what was held stays held; once the
//! freeze is seen over, what was still to come out is decided again, from the start of its
//! motion; a freeze its player moves in changes nothing; and buttons that went in while a
//! freeze held its player teach nothing of whether they lead to the move. On the character of
//! [`test_character`].
//!
//! [`test_character`]: crate::test_character

use mugen_characters::MoveCatalog;
use mugen_input::{ButtonSet, PlayerButton};

use super::*;
use crate::planner_tests::sight;
use crate::test_character::{catalog, move_to, Prepared, MOTION_STATE, PUNCH_STATE};
use crate::{Freeze, MoveExperience, HIGHEST_LEVEL};

/// How many ticks the player is seen held in these tests: longer than any motion of the
/// character takes, and than the next decision is put off for.
const HELD_TICKS: u32 = 40;
/// How many ticks after its motion is set about the player is first seen held: its motion has
/// begun by then and isn't over.
const SEEN_HELD_AFTER: u32 = 3;
/// How many ticks after the punch is set about its button is being held, as its state is looked
/// for.
const PRESS_HELD_AFTER: u32 = 2;
/// More ticks than a press of the punch and the look for its state take.
const PUNCH_TICKS: u32 = 10;

/// The sight of these tests on a tick that shows `freeze`.
fn showing(freeze: Freeze) -> Sight {
    Sight { freeze, ..sight() }
}

/// One tick of `player`, acting, shown what `freeze_on` says of the tick it takes in.
fn tick(player: &mut ComputerPlayer, mine: &Prepared, freeze_on: impl Fn(u32) -> Freeze) -> ButtonSet {
    let freeze = freeze_on(player.tick + 1);
    player.step(&showing(freeze), mine.lent(), [mine.lent(); ENEMIES_SEEN], true)
}

/// A player of the character at the hardest level, shown [`sight`] for as long as it takes to
/// see its opponent, the screen showing what `freeze_on` says of each tick it takes in, and
/// what the last of them comes to with the enemy it faces.
fn a_player_and_its_read(mine: &Prepared, freeze_on: impl Fn(u32) -> Freeze) -> (ComputerPlayer, Read<'_>) {
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 1);
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    for _ in 0..=difficulty.observation_delay {
        let freeze = freeze_on(player.tick + 1);
        player.step(&showing(freeze), mine.lent(), [mine.lent(); ENEMIES_SEEN], false);
    }
    let freeze = freeze_on(player.tick + 1);
    let reads = player.take_in(
        &showing(freeze),
        mine.lent(),
        [mine.lent(); ENEMIES_SEEN],
        difficulty,
        true,
    );
    (player, *reads.faced())
}

/// A decision for the move at `index`, whose hands don't slip.
fn deciding_on(index: u16, mine: &MoveCatalog) -> Decision {
    let action = Action::Move(index);
    Decision {
        plan: Plan {
            action,
            ..Plan::default()
        },
        kind: action.kind(mine) as u8,
        start: AttackStart::of_catalog(action, mine),
        ..Decision::default()
    }
}

/// The tick a player made by [`a_player_and_its_read`] sets about what it decides on: one
/// more than the ticks it took in, all of which it took in to see its opponent.
fn set_about_on() -> u32 {
    Difficulty::of_level(HIGHEST_LEVEL).observation_delay as u32 + 2
}

/// What the screen shows of the ticks from `from` on: its player held by a freeze until `to`,
/// and nothing frozen after.
fn held_between(from: u32, to: u32) -> impl Fn(u32) -> Freeze {
    move |tick| {
        if (from..to).contains(&tick) {
            Freeze::Held
        } else {
            Freeze::None
        }
    }
}

#[test]
fn nothing_is_begun_while_its_player_is_seen_held_and_what_was_held_stays_held() {
    let mine = Prepared::of(catalog());
    let motion = move_to(&mine, MOTION_STATE);
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let delay = difficulty.observation_delay as u32;
    // The freeze is seen `delay` ticks after the screen shows it: it is shown so that it is
    // seen a few ticks into the motion.
    let seen_from = set_about_on() + SEEN_HELD_AFTER;
    let freeze_on = held_between(seen_from - delay, seen_from - delay + HELD_TICKS);
    let (mut player, read) = a_player_and_its_read(&mine, &freeze_on);
    player.start(deciding_on(motion, &mine), &read, &mine, difficulty, false);
    let (decisions, tried) = (player.counters.decisions, player.counters.moves_tried);
    let mut before = Vec::new();
    while player.tick + 1 < seen_from {
        before.push(tick(&mut player, &mine, &freeze_on));
    }
    let last = *before.last().expect("ticks before it is seen held");
    assert!(
        before.iter().any(|held| !held.is_empty()),
        "the motion began before its player was seen held: {before:?}"
    );
    for _ in 0..HELD_TICKS - delay {
        let held = tick(&mut player, &mine, &freeze_on);
        assert_eq!(held, last, "what was held stays held, on tick {}", player.tick);
    }
    assert_eq!(player.counters.decisions, decisions, "nothing new was decided");
    assert_eq!(player.counters.moves_tried, tried, "nor begun");
}

#[test]
fn once_a_freeze_is_seen_over_what_was_still_to_come_out_is_decided_again_from_the_start_of_its_motion() {
    let mine = Prepared::of(catalog());
    let punch = move_to(&mine, PUNCH_STATE);
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let delay = difficulty.observation_delay as u32;
    // Seen held while its button is held, as its state is looked for.
    let seen_from = set_about_on() + PRESS_HELD_AFTER;
    let thaw_shown = seen_from - delay + HELD_TICKS;
    let freeze_on = held_between(seen_from - delay, thaw_shown);
    let (mut player, read) = a_player_and_its_read(&mine, &freeze_on);
    player.start(deciding_on(punch, &mine), &read, &mine, difficulty, false);
    let decisions = player.counters.decisions;
    let mut frozen_with = ButtonSet::EMPTY;
    while player.tick + 1 < thaw_shown + delay {
        frozen_with = tick(&mut player, &mine, &freeze_on);
    }
    assert_eq!(player.counters.decisions, decisions, "seen held up to here");
    assert!(
        frozen_with.contains(PlayerButton::X),
        "its button was held in the freeze: {frozen_with:?}"
    );
    // The freeze is seen over on this tick: what was still to come out is given up and
    // decided again on this very tick.
    let mut after = vec![tick(&mut player, &mine, &freeze_on)];
    assert_eq!(player.counters.decisions, decisions + 1, "decided again");
    assert_eq!(
        player.experiences.of(punch),
        MoveExperience::default(),
        "its button went into the freeze: it teaches nothing"
    );
    for _ in 0..PUNCH_TICKS {
        after.push(tick(&mut player, &mine, &freeze_on));
    }
    // Its button is never pressed again by itself: it is let go of first, and whatever was
    // chosen begins from the first frame of its motion.
    assert!(!after[0].contains(PlayerButton::X), "let go of first: {after:?}");
    if let Action::Move(chosen) = player.notes().decision.plan.action {
        let first = mine.frames_of(&mine.moves()[chosen as usize])[0].held;
        let pressed = after.iter().find(|held| !held.is_empty());
        assert_eq!(pressed, Some(&first), "move {chosen} from its first frame: {after:?}");
    }
}

#[test]
fn a_freeze_its_player_moves_in_changes_nothing() {
    let mine = Prepared::of(catalog());
    let motion = move_to(&mine, MOTION_STATE);
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let moving = |tick: u32| {
        if tick > SEEN_HELD_AFTER {
            Freeze::LetMove
        } else {
            Freeze::None
        }
    };
    let nothing = |_: u32| Freeze::None;
    let (mut frozen, read) = a_player_and_its_read(&mine, moving);
    let (mut free, _) = a_player_and_its_read(&mine, nothing);
    frozen.start(deciding_on(motion, &mine), &read, &mine, difficulty, false);
    free.start(deciding_on(motion, &mine), &read, &mine, difficulty, false);
    for _ in 0..HELD_TICKS {
        assert_eq!(
            tick(&mut frozen, &mine, moving),
            tick(&mut free, &mine, nothing),
            "tick {}",
            free.tick
        );
    }
    assert_eq!(frozen.counters.decisions, free.counters.decisions);
    assert!(frozen.counters.decisions > 0, "it went on deciding");
}

/// A player that set about the punch, shown its player held on the ticks `held_on` says, whose
/// punch's state is never entered.
fn a_punch_pressed(held_on: impl Fn(u32) -> Freeze) -> ComputerPlayer {
    let mine = Prepared::of(catalog());
    let punch = move_to(&mine, PUNCH_STATE);
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let (mut player, read) = a_player_and_its_read(&mine, &held_on);
    player.start(deciding_on(punch, &mine), &read, &mine, difficulty, false);
    for _ in 0..PUNCH_TICKS {
        tick(&mut player, &mine, &held_on);
    }
    player
}

#[test]
fn a_press_into_a_freeze_is_not_taken_for_a_move_that_did_not_come_out() {
    let mine = Prepared::of(catalog());
    let punch = move_to(&mine, PUNCH_STATE);
    let delay = Difficulty::of_level(HIGHEST_LEVEL).observation_delay as u32;
    // Its button goes in on the tick after the punch is set about, and that tick is shown on
    // the one after: held, for two ticks, which is over before it could be seen.
    let shown_held_from = set_about_on() + 2;
    let briefly = held_between(shown_held_from, shown_held_from + 2);
    assert!(2 < delay, "never seen");
    let pressed_into_it = a_punch_pressed(&briefly);
    assert_eq!(
        pressed_into_it.experiences.of(punch),
        MoveExperience::default(),
        "its buttons went nowhere in the freeze, which teaches nothing"
    );
    // The same press with nothing frozen is learned as one that didn't come out.
    let free = a_punch_pressed(|_| Freeze::None);
    let tried = free.experiences.of(punch);
    assert_eq!((tried.attempted, tried.accepted), (1, 0));
}

/// What `player` folds into.
fn folded(player: &ComputerPlayer) -> Vec<u32> {
    let mut numbers = Vec::new();
    player.fold(|number| numbers.push(number));
    numbers
}

#[test]
fn what_a_freeze_leaves_is_folded() {
    let mine = Prepared::of(catalog());
    let punch = move_to(&mine, PUNCH_STATE);
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let (mut player, read) = a_player_and_its_read(&mine, |_| Freeze::None);
    player.start(deciding_on(punch, &mine), &read, &mine, difficulty, false);
    // Its button goes in, and is looked for.
    tick(&mut player, &mine, |_| Freeze::None);
    let mut marked = player;
    marked.execution.held_by_a_freeze();
    assert!(marked.execution.pressed_into_a_freeze());
    assert_ne!(folded(&marked), folded(&player), "a press marked as gone into a freeze");
    // A tick shown held, against the same tick shown free, and shown as one its player moves in.
    let shown = |freeze: Freeze| {
        let mut shown = player;
        shown.step(&showing(freeze), mine.lent(), [mine.lent(); ENEMIES_SEEN], true);
        folded(&shown)
    };
    assert_ne!(shown(Freeze::Held), shown(Freeze::None));
    assert_ne!(shown(Freeze::LetMove), shown(Freeze::None));
    assert_ne!(shown(Freeze::LetMove), shown(Freeze::Held));
}

#[test]
fn an_attack_whose_state_was_entered_counts_as_started_when_a_freeze_gives_its_buttons_up() {
    let mine = Prepared::of(catalog());
    let punch = move_to(&mine, PUNCH_STATE);
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    let delay = difficulty.observation_delay as u32;
    // Seen held while its button is held, briefly: the freeze is seen over before the
    // punch's state is looked for, and what was still to come out is given up.
    let seen_from = set_about_on() + PRESS_HELD_AFTER;
    let freeze_on = held_between(seen_from - delay, seen_from - delay + 2);
    let (mut player, read) = a_player_and_its_read(&mine, &freeze_on);
    player.start(deciding_on(punch, &mine), &read, &mine, difficulty, false);
    // Its button goes in on the tick it is set about, and the punch's state is shown entered
    // on the next.
    let entered_on = set_about_on() + 1;
    let mut given_up = false;
    while player.tick < seen_from + PUNCH_TICKS {
        let mut shown = showing(freeze_on(player.tick + 1));
        if player.tick + 1 >= entered_on {
            shown.me.body.state = PUNCH_STATE;
            shown.me.body.move_type = mugen_expressions::MoveType::Attack;
            shown.me.control = false;
        }
        player.step(&shown, mine.lent(), [mine.lent(); ENEMIES_SEEN], true);
        given_up |= player.execution.plan().action != Action::Move(punch);
    }
    assert!(given_up, "the freeze gave up what was still to come out");
    let punch_start = AttackStart::of_catalog(Action::Move(punch), &mine).unwrap();
    let mut started = RecentStarts::default();
    started.note(punch_start, entered_on);
    assert_eq!(
        player.starts_counted(),
        started,
        "the punch was started, on the tick its state was entered, and counted once"
    );
}
