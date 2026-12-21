//! Saving a real fight, going on and coming back gives the same states as never having gone back,
//! however it went in between. Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/scripted_fight.rs"]
#[allow(dead_code)]
mod scripted_fight;

use std::path::PathBuf;

use mugen_fight::FightScreenDefinition;
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_text::TextFile;

use fight_files::{read_character, read_stage, stock_definition, FightFiles};
use scripted_fight::{new_fight, FightScript, TICKS};

/// How often it goes back, and how far: as a rollback does when a late input arrives.
const TICKS_BETWEEN_ROLLBACKS: usize = 7;
const ROLLBACK_LENGTH: usize = 12;

/// What a wrong guess at the other player's buttons would have been, so what is thrown away
/// differs from what comes after.
const WRONG_GUESS: [ButtonSet; 2] = [
    ButtonSet::EMPTY.with(PlayerButton::Up).with(PlayerButton::Left),
    ButtonSet::EMPTY.with(PlayerButton::Down),
];

#[test]
fn going_back_and_replaying_gives_what_going_straight_on_gave() {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let kfm = || read_character(&content, &stock_definition(&content, "kfm"), 640).unwrap();
    let files = FightFiles {
        stage: read_stage(&content, "kfm.def").unwrap(),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
        first: kfm(),
        second: kfm(),
        game_size: Size::new(640, 480),
    };
    let data = files.data();
    let mut script = FightScript::new();
    let buttons: Vec<_> = (0..TICKS).map(|_| script.next()).collect();
    let mut straight = new_fight(data);
    let mut expected = Vec::with_capacity(TICKS);
    for held in &buttons {
        straight.tick(&data, *held);
        expected.push(straight.clone());
    }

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
            // What two machines compare to know they agree agrees too.
            assert_eq!(state.digest(), expected[at].digest(), "tick {at}");
        }
        tick = end;
    }
    assert!(rollbacks > 100);
    assert_eq!(state.digest(), straight.digest());
    assert_ne!(
        straight.digest(),
        new_fight(data).digest(),
        "a fight that went on is not the one that started"
    );
}
