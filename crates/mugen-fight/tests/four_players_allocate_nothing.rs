//! A fight of two against two allocates nothing on its ticks, and neither does saving one for a
//! rollback. Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "support/counting_allocator.rs"]
mod counting_allocator;
#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/scripted_fight.rs"]
#[allow(dead_code)]
mod scripted_fight;

use std::path::{Path, PathBuf};

use mugen_animations::AnimationFile;
use mugen_fight::FightScreenDefinition;
use mugen_geometry::Size;

use counting_allocator::allocations;
use fight_files::{read_character, read_stage, read_text, stock_definition, FightFiles};
use scripted_fight::{new_fight, simul_data, FightScript, ScriptedPartners, TICKS};

/// The stock `fight.def` with the actions of its sparks, so that sparks stay for as long as they
/// play.
fn fight_screen_with_sparks(content: &Path) -> FightScreenDefinition {
    let data = content.join("data");
    let mut fight_screen = FightScreenDefinition::from_text("fight.def", &read_text(&data.join("fight.def")).unwrap());
    fight_screen.effects = AnimationFile::from_text(&read_text(&data.join("fightfx.air")).unwrap());
    fight_screen
}

#[test]
fn four_players_ticks_and_saving_them_allocate_nothing() {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT").map(PathBuf::from) else {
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
    let data = simul_data(files.data());
    let mut state = new_fight(data);
    let mut saved = state.clone();
    let mut script = FightScript::new();
    // The partners are pressed for by scripts of their own: nothing of the computer is here.
    let mut partners = ScriptedPartners::new();
    let before = allocations();
    for _ in 0..TICKS {
        state.tick_with(&data, script.next(), &mut partners);
        saved.clone_from(&state);
    }
    assert_eq!(allocations(), before);
}
