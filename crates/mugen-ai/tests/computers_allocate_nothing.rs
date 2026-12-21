//! A fight the computer plays on both sides allocates nothing in its ticks, and neither does
//! saving one for a rollback: seeing, deciding, learning and pressing all happen in
//! what a computer player already holds. Runs only when `RETRO_MUGEN_CONTENT` names the stock
//! content.

#[path = "support/test_content.rs"]
mod test_content;

#[path = "../examples/support/computer_fights.rs"]
#[allow(dead_code)]
mod computer_fights;
#[path = "../../mugen-fight/tests/support/counting_allocator.rs"]
mod counting_allocator;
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
use mugen_animations::AnimationFile;
use mugen_fight::FightScreenDefinition;
use mugen_geometry::Size;
use mugen_input::ButtonSet;

use computer_fights::{computer_data, SeatedFight};
use counting_allocator::allocations;
use fight_files::{read_stage, read_text, stock_definition, FightFiles};
use rehearsed_files::read_character;
use scripted_fight::TICKS;

/// The stock `fight.def` with the actions of its sparks, so that sparks stay for as long as they
/// play.
fn fight_screen_with_sparks(content: &Path) -> FightScreenDefinition {
    let data = content.join("data");
    let mut fight_screen = FightScreenDefinition::from_text("fight.def", &read_text(&data.join("fight.def")).unwrap());
    fight_screen.effects = AnimationFile::from_text(&read_text(&data.join("fightfx.air")).unwrap());
    fight_screen
}

#[test]
fn computer_players_ticks_and_saving_them_allocate_nothing() {
    let Some(content) = test_content::given() else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return;
    };
    let kfm = || read_character(&content, &stock_definition(&content, "kfm"), 640).unwrap();
    let files = FightFiles {
        stage: read_stage(&content, "kfm.def").unwrap(),
        fight_screen: fight_screen_with_sparks(&content),
        first: kfm(),
        second: kfm(),
        game_size: Size::new(640, 480),
    };
    let data = computer_data(files.data());
    let mut state = SeatedFight::new(data);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut saved = state.clone();
    let mut moves_tried = 0;
    let before = allocations();
    for _ in 0..TICKS {
        state.tick(&data, &briefs, [ButtonSet::EMPTY; 2]);
        saved.clone_from(&state);
    }
    assert_eq!(allocations(), before);
    for seat in state.computers.seats() {
        moves_tried += seat.player.counters.moves_tried;
    }
    assert!(moves_tried > 0, "the computer players fought");
}
