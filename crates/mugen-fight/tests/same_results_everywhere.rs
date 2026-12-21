//! A scripted fight decides the same on every platform, bit for bit. This runs on the desktop, and
//! the example `fight_benchmark` prints the same number on a device or in a browser.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

#[path = "../examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "../examples/support/scripted_fight.rs"]
#[allow(dead_code)]
mod scripted_fight;

use std::path::PathBuf;

use mugen_fight::FightScreenDefinition;
use mugen_geometry::Size;
use mugen_text::TextFile;

use fight_files::{read_character, read_stage, stock_definition, FightFiles};

/// What it comes to, with hits landing, on every platform it was run on. The checksum
/// folds in what every root player holds. Fights the computer plays in are compared by
/// `mugen-ai`'s test of the same name.
const EXPECTED: u32 = 0x4fa5_0665;
/// What the scripted fight comes to with the first side fighting in turns, three against one.
const EXPECTED_TURNS: u32 = 0xa7fe_9aff;

#[test]
fn a_fight_decides_what_it_did_on_every_platform() {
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
    let found = [
        scripted_fight::fight_checksum(files.data()),
        scripted_fight::turns_fight_checksum(files.data()),
    ];
    let expected = [EXPECTED, EXPECTED_TURNS];
    assert_eq!(
        found.map(|checksum| format!("{checksum:#010x}")),
        expected.map(|checksum| format!("{checksum:#010x}"))
    );
}
