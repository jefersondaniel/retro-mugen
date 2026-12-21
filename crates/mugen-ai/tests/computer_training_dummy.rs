//! Training's dummy, played by the computer when its menu says: at the AI page's level, which
//! `AILevel` doesn't answer, and the same again after a rollback that restores its seat
//! with the fight.

#[path = "../../mugen-fight/tests/support/synthetic_fight.rs"]
#[allow(dead_code)]
mod synthetic_fight;

use mugen_ai::{CharacterBriefs, ComputerSeats, Policy};
use mugen_expressions::cell;
use mugen_fight::{DummyControl, DummySettings, DummyStance, FightRules, FightState, TrainingRules};
use mugen_random::Random;

use synthetic_fight::{Fight, NOTHING};

/// The dummy's slot: the second side's leader.
const DUMMY: usize = 1;
/// The level the dummy starts at, before its menu sets one.
const DIFFICULTY: i32 = 4;
/// The level the AI page sets.
const AI_PAGE_LEVEL: i32 = 6;
const PATIENCE: usize = 900;
const STANDS: &str = "[Statedef 0]\ntype = S\n";

/// A fight of training, past its intro, and its computer players as a game seats them.
fn training(fight: &Fight) -> (FightState, ComputerSeats) {
    let rules = FightRules {
        training: Some(TrainingRules {
            dummy_side: DUMMY,
            dummy_level: DIFFICULTY,
        }),
        ..FightRules::default()
    };
    let data = fight.data();
    let mut state = FightState::new(data, Random::new(1), 99).with_rules(data, rules);
    let mut computers = ComputerSeats::for_state(&state, &data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(&data);
    for _ in 0..PATIENCE {
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
        if state.round.fight_ticks().is_some_and(|ticks| ticks > 1) {
            return (state, computers);
        }
    }
    panic!("never fighting");
}

#[test]
fn the_computer_plays_the_dummy_at_the_ai_pages_level() {
    let fight = Fight::new(STANDS, STANDS);
    let (mut state, mut computers) = training(&fight);
    let briefs = CharacterBriefs::of_fight(&fight.data());
    let settings = state.training_dummy().unwrap();
    state.set_training_dummy(DummySettings {
        control: DummyControl::Computer,
        ai_level: AI_PAGE_LEVEL,
        ..settings
    });
    state.tick_with(&fight.data(), NOTHING, &mut computers.lent(&briefs));
    assert_eq!(
        computers.player(DUMMY).map(|player| player.level()),
        Some(AI_PAGE_LEVEL),
        "the AI page's level"
    );
    let ai_level = state.players[DUMMY].cells[cell::AI_LEVEL];
    assert_eq!(ai_level, 0, "which `AILevel` doesn't answer");
}

/// What rollback does, with the dummy played by the computer, then its script: the fight and its
/// computer players are saved and restored together.
#[test]
fn a_restored_training_tick_replays_to_the_same_states() {
    let fight = Fight::new(STANDS, STANDS);
    let data = fight.data();
    let briefs = CharacterBriefs::of_fight(&data);
    let (mut state, mut computers) = training(&fight);
    let settings = state.training_dummy().unwrap();
    state.set_training_dummy(DummySettings {
        control: DummyControl::Computer,
        ..settings
    });
    for _ in 0..40 {
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
    }
    let saved = (state.clone(), computers.clone());
    let script = DummySettings {
        control: DummyControl::Cooperative,
        stance: DummyStance::AirJump,
        ..settings
    };
    let mut first_run = Vec::new();
    for tick in 0..120 {
        if tick == 60 {
            state.set_training_dummy(script);
        }
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
        first_run.push((state.clone(), computers.clone()));
    }
    state.clone_from(&saved.0);
    computers.clone_from(&saved.1);
    for (tick, (expected, expected_computers)) in first_run.iter().enumerate() {
        if tick == 60 {
            state.set_training_dummy(script);
        }
        state.tick_with(&data, NOTHING, &mut computers.lent(&briefs));
        assert_eq!(&state, expected, "tick {tick}");
        assert_eq!(&computers, expected_computers, "tick {tick}");
    }
}
