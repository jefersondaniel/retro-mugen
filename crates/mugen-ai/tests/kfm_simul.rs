//! Kung Fu Man four times, two against two: the computer plays every one of them through a whole
//! match, and saving the fight, going on and coming back gives the same states as never having
//! gone back. Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "support/test_content.rs"]
mod test_content;

#[path = "../examples/support/computer_fights.rs"]
#[allow(dead_code)]
mod computer_fights;
#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;
#[path = "../../mugen-fight/examples/support/scripted_fight.rs"]
#[allow(dead_code)]
mod scripted_fight;

use std::path::Path;

use mugen_ai::CharacterBriefs;
use mugen_expressions::cell;
use mugen_fight::{Controller, FightData, FightScreenDefinition};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_text::TextFile;

use computer_fights::SeatedFight;
use fight_files::{read_stage, stock_definition, FightFiles};
use rehearsed_files::read_character;
use scripted_fight::{simul_data, FightScript, TICKS};

/// The slots of the four, in the order they are made.
const P1: usize = 0;
const P3: usize = 1;
const P2: usize = 2;
const P4: usize = 3;
/// The level the computer plays the leaders at, besides the partners' own.
const LEADER_LEVEL: i32 = 5;
/// Long enough for the computer to finish a match of short rounds.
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

/// Two against two, the computer on all four.
fn all_computer(data: FightData) -> FightData {
    let mut data = simul_data(data);
    let leaders: Vec<usize> = (0..2).map(|side| data.teams.leader_of(side)).collect();
    for slot in leaders {
        data.teams.roots_mut()[slot].controller = Controller::Computer { level: LEADER_LEVEL };
    }
    data
}

#[test]
fn the_computer_plays_four_kung_fu_men_through_a_match() {
    let Some(content) = test_content::given() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let files = files(&content);
    let data = all_computer(files.data());
    let mut seated = SeatedFight::new(data);
    let briefs = CharacterBriefs::of_fight(&data);
    let state = &seated.fight;
    // The stage says nothing of P3 and P4: 25 of its units behind their leaders, two game units
    // each in a game 640 wide.
    let starts: Vec<f64> = [P1, P3, P2, P4].map(|slot| state.players[slot].position.x).to_vec();
    assert_eq!(starts, [-140.0, -190.0, 140.0, 190.0]);
    let mut hurt = [false; 4];
    for _ in 0..MATCH_TICKS {
        seated.tick(&data, &briefs, [ButtonSet::EMPTY; 2]);
        let state = &seated.fight;
        for (slot, was_hurt) in hurt.iter_mut().enumerate() {
            let player = &state.players[slot];
            *was_hurt |= player.life() < player.life_maximum();
        }
        if state.score.is_over() {
            break;
        }
    }
    let state = &seated.fight;
    assert_eq!(hurt, [true; 4], "everyone took part");
    assert!(state.score.is_over(), "the match ended");
    let power = |slot: usize| state.players[slot].cells[cell::POWER];
    assert_eq!(power(P1), power(P3), "partners share power");
    assert_eq!(power(P2), power(P4));
}

#[test]
fn going_back_and_replaying_four_gives_what_going_straight_on_gave() {
    let Some(content) = test_content::given() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let files = files(&content);
    let data = simul_data(files.data());
    let mut script = FightScript::new();
    let buttons: Vec<_> = (0..TICKS).map(|_| script.next()).collect();
    let briefs = CharacterBriefs::of_fight(&data);
    let mut straight = SeatedFight::new(data);
    let mut expected = Vec::with_capacity(TICKS);
    for held in &buttons {
        straight.tick(&data, &briefs, *held);
        expected.push(straight.clone());
    }

    let mut state = SeatedFight::new(data);
    let mut saved = state.clone();
    let mut tick = 0;
    let mut rollbacks = 0;
    while tick < TICKS {
        let end = (tick + TICKS_BETWEEN_ROLLBACKS).min(TICKS);
        saved.clone_from(&state);
        for _ in tick..(tick + ROLLBACK_LENGTH).min(TICKS) {
            state.tick(&data, &briefs, WRONG_GUESS);
        }
        state.clone_from(&saved);
        rollbacks += 1;
        for at in tick..end {
            state.tick(&data, &briefs, buttons[at]);
            assert_eq!(state, expected[at], "tick {at}, after {rollbacks} rollbacks");
        }
        tick = end;
    }
    assert!(rollbacks > 100);
}
