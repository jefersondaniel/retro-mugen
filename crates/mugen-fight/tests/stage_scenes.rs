//! Stock KFM on the stage once a match is over: the continue screen's scene keeps only the
//! player, in state 5500, which the stock common states play as KFM's dizzy animation, and the
//! win screen's poses it from state 180. Both go on ticking with nobody to fight. The match is
//! played by a script against someone who holds nothing; the computer's turn at it is
//! `mugen-ai`'s test of the same name.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/scripted_fight.rs"]
#[allow(dead_code)]
mod scripted_fight;

use std::path::PathBuf;

use mugen_expressions::cell;
use mugen_fight::{FightData, FightScreenDefinition, FightState, StageScene, StageSceneKind};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;

use fight_files::{read_character, read_stage, read_text, stock_definition, FightFiles};
use scripted_fight::FightScript;

const GAME_WIDTH: u32 = 640;
const SECONDS: usize = 60;
/// KFM's dizzy action, which the stock continue state shows.
const DIZZY_ACTION: i32 = 5300;
/// Short rounds, in seconds, so that a match is over soon.
const ROUND_TIME: i32 = 30;
/// More ticks than a match of short rounds takes.
const LONGEST_MATCH: usize = 60 * 60 * 10;

fn files() -> Option<FightFiles> {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    let kfm = || read_character(&content, &stock_definition(&content, "kfm"), GAME_WIDTH).unwrap();
    Some(FightFiles {
        stage: read_stage(&content, "kfm.def").unwrap(),
        fight_screen: FightScreenDefinition::from_text(
            "fight.def",
            &read_text(&content.join("data").join("fight.def")).unwrap(),
        ),
        first: kfm(),
        second: kfm(),
        game_size: Size::new(GAME_WIDTH, 480),
    })
}

/// A match the script plays on the first side against nobody, to its end.
fn finished_match(data: FightData) -> FightState {
    let mut state = FightState::new(data, Random::new(5), ROUND_TIME);
    let mut script = FightScript::new();
    for _ in 0..LONGEST_MATCH {
        if state.score.is_over() {
            return state;
        }
        let [first, _] = script.next();
        state.tick(&data, [first, ButtonSet::EMPTY]);
    }
    panic!("the match never ended");
}

/// The scene of `kind` played for a while after a match, with the life its player had as the
/// match ended.
fn play_scene(kind: StageSceneKind) -> Option<(FightState, i32)> {
    let files = files()?;
    let data = files.data();
    let mut state = finished_match(data);
    let life_at_the_end = state.players.roots()[1].life();
    state.begin_stage_scene(data, StageScene { side: 1, kind });
    let started = state.tick;
    for _ in 0..SECONDS {
        state.tick(&data, [ButtonSet::EMPTY; 2]);
    }
    assert_eq!(state.tick, started + SECONDS as u32, "the scene goes on ticking");
    assert!(!state.players.roots()[0].in_use, "the other side has gone");
    assert!(state.players.roots()[1].in_use);
    assert!(state.players[mugen_fight::SIDE_COUNT..]
        .iter()
        .all(|player| !player.in_use));
    Some((state, life_at_the_end))
}

#[test]
fn the_continue_screen_shows_the_player_dizzy() {
    let Some((state, life_at_the_end)) = play_scene(StageSceneKind::Continue) else {
        return;
    };
    let player = &state.players.roots()[1];
    assert_eq!(player.cells[cell::STATE_NUMBER], 5500);
    assert_eq!(player.cells[cell::ANIMATION], DIZZY_ACTION);
    assert_eq!(player.cells[cell::CONTROL], 0);
    // The scene only changes its state. Follows Ikemen-GO.
    assert_eq!(player.life(), life_at_the_end, "the life it ended the match with");
}

#[test]
fn the_win_screen_shows_a_win_pose() {
    let Some((state, _)) = play_scene(StageSceneKind::WinPose) else {
        return;
    };
    let player = &state.players.roots()[1];
    // State 180 goes on to one of the character's win poses: KFM's are 181 and up.
    let number = player.cells[cell::STATE_NUMBER];
    assert!((180..190).contains(&number), "in state {number}");
    assert_eq!(player.cells[cell::PREVIOUS_STATE_NUMBER], 180);
}
