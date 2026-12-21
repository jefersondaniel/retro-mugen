//! `DisplayToClipboard`, `AppendToClipboard` and `ClearClipboard` on state code written here: what
//! each player's clipboard holds, when it empties, and that keeping it changes nothing else in
//! the fight and allocates nothing as ticks run and are saved. How texts and values are written
//! is `mugen-states`' `clipboard_text`.

#[path = "support/counting_allocator.rs"]
mod counting_allocator;
#[path = "support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use counting_allocator::allocations;
use mugen_fight::{FightRules, FightState, SIDE_COUNT};
use mugen_random::Random;
use synthetic_fight::{Fight, NOTHING};

const PATIENCE: usize = 600;
const FIRST_HELPER: usize = SIDE_COUNT;

const STANDS: &str = "\
[Statedef -1]
[State -1, 1]
type = Null
trigger1 = 0
";

fn started(fight: &Fight, keeps_clipboards: bool) -> FightState {
    started_with_time(fight, keeps_clipboards, 99)
}

fn started_with_time(fight: &Fight, keeps_clipboards: bool, round_time: i32) -> FightState {
    let rules = FightRules {
        keeps_clipboards,
        ..FightRules::default()
    };
    FightState::new(fight.data(), Random::new(1), round_time).with_rules(fight.data(), rules)
}

fn lines(state: &FightState, slot: usize) -> Vec<String> {
    state
        .clipboards
        .of(slot)
        .lines()
        .map(|line| String::from_utf8_lossy(line).into_owned())
        .collect()
}

fn until_fighting(fight: &Fight, state: &mut FightState) {
    fight.until(state, PATIENCE, "fighting", |state| {
        state.round.phase() == mugen_fight::RoundPhase::Fight
    });
}

/// Writes on every tick of the fight, as characters write what they want to watch: the
/// display empties it, the appends follow on, and a clear on the fifth tick of the fight leaves
/// only what comes after it in that tick.
const WRITES: &str = r#"
[Statedef -2]
[State -2, Show]
type = DisplayToClipboard
trigger1 = RoundState = 2
text = "Tick %d, life %d, x %.1f"
params = Var(0), Life, Pos X
ignorehitpause = 1

[State -2, More]
type = AppendToClipboard
trigger1 = RoundState = 2
text = "\nvar(0)=%i"
params = Var(0)

[State -2, Clear]
type = ClearClipboard
trigger1 = RoundState = 2 && Var(0) = 4

[State -2, After clear]
type = AppendToClipboard
trigger1 = RoundState = 2 && Var(0) = 4
text = "cleared at %d"
params = Var(0)

[State -2, Count]
type = VarAdd
trigger1 = RoundState = 2
v = 0
value = 1
"#;

#[test]
fn display_empties_append_follows_and_clear_empties() {
    let fight = Fight::new(WRITES, STANDS);
    let mut state = started(&fight, true);
    until_fighting(&fight, &mut state);
    assert_eq!(lines(&state, 0), ["Tick 0, life 1000, x -70.0", "var(0)=0"]);
    state.tick(&fight.data(), NOTHING);
    assert_eq!(
        lines(&state, 0),
        ["Tick 1, life 1000, x -70.0", "var(0)=1"],
        "the display emptied it"
    );
    for _ in 0..3 {
        state.tick(&fight.data(), NOTHING);
    }
    assert_eq!(lines(&state, 0), ["cleared at 4"]);
    assert!(lines(&state, 1).is_empty(), "the other player wrote nothing");
}

#[test]
fn not_keeping_clipboards_changes_nothing_else_but_still_reads_their_values() {
    // A value that draws a random number changes the fight, kept or not.
    let random_values = WRITES.replace("params = Var(0), Life, Pos X", "params = Random, Life, Pos X");
    let fight = Fight::new(&random_values, STANDS);
    let mut kept = started(&fight, true);
    let mut not_kept = started(&fight, false);
    for _ in 0..200 {
        kept.tick(&fight.data(), NOTHING);
        not_kept.tick(&fight.data(), NOTHING);
    }
    assert!(!lines(&kept, 0).is_empty());
    assert!(lines(&not_kept, 0).is_empty());
    assert_eq!(kept.random, not_kept.random, "the same numbers were drawn");
    assert_ne!(kept.random, started(&Fight::new(WRITES, STANDS), true).random);
    not_kept.clipboards = kept.clipboards.clone();
    not_kept.rules = kept.rules;
    assert!(kept == not_kept, "the rest of the fight is the same");
}

/// Writes text with percent signs that start no conversion it knows.
const WRITES_PERCENT_SIGNS: &str = r#"
[Statedef -2]
[State -2, Show]
type = DisplayToClipboard
trigger1 = RoundState = 2
text = "50% off, 100%! %s"
"#;

/// A percent sign before a letter that is no conversion is written as it stands, and the
/// character loads. Our own rule for what is written; Ikemen-GO refuses no letter either.
#[test]
fn percent_signs_that_start_no_conversion_are_written_whole() {
    let fight = Fight::new(WRITES_PERCENT_SIGNS, STANDS);
    let mut state = started(&fight, true);
    until_fighting(&fight, &mut state);
    assert_eq!(lines(&state, 0), ["50% off, 100%! %s"]);
}

/// Makes a helper that writes on its first tick and goes on its second, then another in the
/// same slot that writes nothing.
const HELPERS: &str = r#"
[Statedef -1]
[State -1, count]
type = VarAdd
trigger1 = RoundState = 2 && NumHelper = 0 && Var(0) < 2
v = 0
value = 1
[State -1, make]
type = Helper
trigger1 = RoundState = 2 && NumHelper = 0 && Var(1) != Var(0)
stateno = 1000
[State -1, made]
type = VarSet
trigger1 = 1
v = 1
value = Var(0)

[Statedef 1000]
type = S
[State 1000, write]
type = DisplayToClipboard
trigger1 = Time = 0 && (Parent, Var(0)) = 1
text = "helper"
[State 1000, go]
type = DestroySelf
trigger1 = Time = 1
"#;

#[test]
fn a_new_helper_starts_with_an_empty_clipboard_whatever_its_slot_held() {
    let fight = Fight::new(WRITES, HELPERS);
    let mut state = started(&fight, true);
    fight.until(&mut state, PATIENCE, "the first helper writing", |state| {
        lines(state, FIRST_HELPER) == ["helper"]
    });
    let first = state.players[FIRST_HELPER].id();
    fight.until(&mut state, PATIENCE, "a second helper in the same slot", |state| {
        state.players[FIRST_HELPER].in_use && state.players[FIRST_HELPER].id() != first
    });
    assert!(
        state.clipboards.of(FIRST_HELPER).is_empty(),
        "nothing of the first helper's: {:?}",
        lines(&state, FIRST_HELPER)
    );
}

/// Writes in the first round only, once it is fought.
const WRITES_IN_THE_FIRST_ROUND: &str = r#"
[Statedef -2]
[State -2, Show]
type = DisplayToClipboard
trigger1 = RoundState = 2 && RoundNo = 1
text = "round %d"
params = RoundNo
"#;

/// Longer than a round of one count takes to end and the next to start.
const ROUNDS_PATIENCE: usize = 3000;

#[test]
fn a_new_round_keeps_the_players_clipboards() {
    let fight = Fight::new(WRITES_IN_THE_FIRST_ROUND, STANDS);
    let mut state = started_with_time(&fight, true, 1);
    until_fighting(&fight, &mut state);
    assert_eq!(lines(&state, 0), ["round 1"]);
    fight.until(&mut state, ROUNDS_PATIENCE, "the next round", |state| {
        state.score.round_number == 2
    });
    assert_eq!(lines(&state, 0), ["round 1"], "only state code empties a clipboard");
}

#[test]
fn clipboards_are_saved_and_restored_without_allocating() {
    let fight = Fight::new(WRITES, HELPERS);
    let mut state = started(&fight, true);
    let mut saved = state.clone();
    let mut older = state.clone();
    for _ in 0..100 {
        state.tick(&fight.data(), NOTHING);
    }
    saved.clone_from(&state);
    older.clone_from(&state);
    let before = allocations();
    for tick in 0..300 {
        state.tick(&fight.data(), NOTHING);
        saved.clone_from(&state);
        if tick % 7 == 0 {
            state.clone_from(&older);
            older.clone_from(&saved);
        }
    }
    assert_eq!(allocations(), before);
    assert_eq!(saved.clipboards, state.clipboards);
    assert!(!lines(&state, 0).is_empty());
}
