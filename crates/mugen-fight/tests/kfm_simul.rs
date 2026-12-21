//! Kung Fu Man four times, two against two, the scripts pressing for the people and for their
//! partners: all four take part through a whole match, partners share their power, and saving
//! the fight, going on and coming back gives the same states as never having gone back. The
//! computer's turn at the same fight is `mugen-ai`'s test of the same name. Runs only when
//! `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/scripted_fight.rs"]
#[allow(dead_code)]
mod scripted_fight;

use std::path::{Path, PathBuf};

use mugen_expressions::cell;
use mugen_fight::{FightScreenDefinition, FightState};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_text::TextFile;

use fight_files::{read_character, read_stage, stock_definition, FightFiles};
use scripted_fight::{new_fight, simul_data, FightScript, ScriptedPartners, TICKS};

/// The slots of the four, in the order they are made.
const P1: usize = 0;
const P3: usize = 1;
const P2: usize = 2;
const P4: usize = 3;
/// Long enough for the scripts to finish a match of short rounds.
const MATCH_TICKS: usize = 3 * TICKS;
/// How often it goes back, and how far: as a rollback does when a late input arrives.
const TICKS_BETWEEN_ROLLBACKS: usize = 7;
const ROLLBACK_LENGTH: usize = 12;
/// What a wrong guess at the other player's buttons would have been.
const WRONG_GUESS: [ButtonSet; 2] = [
    ButtonSet::EMPTY.with(PlayerButton::Up).with(PlayerButton::Left),
    ButtonSet::EMPTY.with(PlayerButton::Down),
];

fn files(content: &Path) -> FightFiles {
    let kfm = || read_character(content, &stock_definition(content, "kfm"), 640).unwrap();
    FightFiles {
        stage: read_stage(content, "kfm.def").unwrap(),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
        first: kfm(),
        second: kfm(),
        game_size: Size::new(640, 480),
    }
}

#[test]
fn four_kung_fu_men_play_through_a_match() {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let files = files(&content);
    let data = simul_data(files.data());
    let mut state = new_fight(data);
    // The stage says nothing of P3 and P4: 25 of its units behind their leaders, two game units
    // each in a game 640 wide.
    let starts: Vec<f64> = [P1, P3, P2, P4].map(|slot| state.players[slot].position.x).to_vec();
    assert_eq!(starts, [-140.0, -190.0, 140.0, 190.0]);
    let mut script = FightScript::new();
    let mut partners = ScriptedPartners::new();
    let mut hurt = [false; 4];
    for _ in 0..MATCH_TICKS {
        state.tick_with(&data, script.next(), &mut partners);
        for (slot, was_hurt) in hurt.iter_mut().enumerate() {
            let player = &state.players[slot];
            *was_hurt |= player.life() < player.life_maximum();
        }
        if state.score.is_over() {
            break;
        }
    }
    assert_eq!(hurt, [true; 4], "everyone took part");
    let power = |slot: usize| state.players[slot].cells[cell::POWER];
    assert_eq!(power(P1), power(P3), "partners share power");
    assert_eq!(power(P2), power(P4));
}

/// A fight of two against two with the scripts of the partners, which a rollback saves and
/// restores with it.
#[derive(Clone)]
struct ScriptedFight {
    fight: FightState,
    partners: ScriptedPartners,
}

#[test]
fn going_back_and_replaying_four_gives_what_going_straight_on_gave() {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let files = files(&content);
    let data = simul_data(files.data());
    let mut script = FightScript::new();
    let buttons: Vec<_> = (0..TICKS).map(|_| script.next()).collect();
    let start = ScriptedFight {
        fight: new_fight(data),
        partners: ScriptedPartners::new(),
    };
    let mut straight = start.clone();
    let mut expected = Vec::with_capacity(TICKS);
    for held in &buttons {
        straight.fight.tick_with(&data, *held, &mut straight.partners);
        expected.push(straight.fight.clone());
    }

    let mut state = start;
    let mut saved = state.clone();
    let mut tick = 0;
    let mut rollbacks = 0;
    while tick < TICKS {
        let end = (tick + TICKS_BETWEEN_ROLLBACKS).min(TICKS);
        saved.clone_from(&state);
        for _ in tick..(tick + ROLLBACK_LENGTH).min(TICKS) {
            state.fight.tick_with(&data, WRONG_GUESS, &mut state.partners);
        }
        state.clone_from(&saved);
        rollbacks += 1;
        for at in tick..end {
            state.fight.tick_with(&data, buttons[at], &mut state.partners);
            assert_eq!(state.fight, expected[at], "tick {at}, after {rollbacks} rollbacks");
        }
        tick = end;
    }
    assert!(rollbacks > 100);
}
