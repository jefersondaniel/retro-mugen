//! Kung Fu Man, Kung Fu Man 720 and Kung Fu Man again, in turns, against Kung Fu Man 720 alone:
//! saving the fight, going on and coming back gives the same states as never having gone back,
//! across members coming in. Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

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
use scripted_fight::{new_fight, turns_data, FightScript, TICKS};

/// The slot of the first root player, whose side fights in turns.
const P1: usize = 0;
/// How often it goes back, and how far: as a rollback does when a late input arrives.
const TICKS_BETWEEN_ROLLBACKS: usize = 7;
const ROLLBACK_LENGTH: usize = 12;
/// What a wrong guess at the other player's buttons would have been.
const WRONG_GUESS: [ButtonSet; 2] = [
    ButtonSet::EMPTY.with(PlayerButton::Up).with(PlayerButton::Left),
    ButtonSet::EMPTY.with(PlayerButton::Down),
];

fn files(content: &Path) -> FightFiles {
    let read = |name: &str| read_character(content, &stock_definition(content, name), 640).unwrap();
    FightFiles {
        stage: read_stage(content, "kfm.def").unwrap(),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
        first: read("kfm"),
        second: read("kfm720"),
        game_size: Size::new(640, 480),
    }
}

/// Whoever is P1 now: its character and `ID`.
fn p1(state: &FightState) -> (usize, i32) {
    (state.players[P1].character, state.players[P1].cells[cell::ID])
}

#[test]
fn going_back_and_replaying_in_turns_gives_what_going_straight_on_gave() {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let files = files(&content);
    let data = turns_data(files.data());
    let mut script = FightScript::for_turns();
    let buttons: Vec<_> = (0..TICKS).map(|_| script.next()).collect();
    let mut straight = new_fight(data);
    let mut expected = Vec::with_capacity(TICKS);
    let mut members_in = 0;
    for held in &buttons {
        let before = p1(&straight);
        straight.tick(&data, *held);
        members_in += usize::from(p1(&straight).1 != before.1);
        expected.push(straight.clone());
    }
    assert!(members_in > 0, "a member came in");

    let mut state = new_fight(data);
    let mut saved = state.clone();
    let mut tick = 0;
    let mut rollbacks = 0;
    while tick < TICKS {
        let end = (tick + TICKS_BETWEEN_ROLLBACKS).min(TICKS);
        saved.clone_from(&state);
        for _ in tick..(tick + ROLLBACK_LENGTH).min(TICKS) {
            state.tick(&data, WRONG_GUESS);
        }
        state.clone_from(&saved);
        rollbacks += 1;
        for at in tick..end {
            state.tick(&data, buttons[at]);
            assert_eq!(state, expected[at], "tick {at}, after {rollbacks} rollbacks");
        }
        tick = end;
    }
    assert!(rollbacks > 100);
}
