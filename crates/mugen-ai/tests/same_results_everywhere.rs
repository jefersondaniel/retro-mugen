//! A scripted fight the computer plays in decides the same on every platform, bit for bit, its
//! computer players too. This runs on the desktop, and the example `computer_benchmark` prints the
//! same numbers on a device or in a browser.
//!
//! Runs only when `RETRO_MUGEN_CONTENT` names the stock content.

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

use mugen_fight::FightScreenDefinition;
use mugen_geometry::Size;
use mugen_text::TextFile;

use fight_files::{read_stage, stock_definition, FightFiles};
use rehearsed_files::read_character;

/// What the scripted fight comes to with the computer playing both sides, on every platform.
/// The checksums fold in what every root player holds and everything each computer
/// player keeps. That includes how long its moves' directions wait for their button, measured
/// with the commands' own reader, so a change to how long a command may take changes these.
const EXPECTED_WITH_THE_COMPUTER: u32 = 0x92eb_5de5;
/// What the scripted fight comes to two against two, the computer playing the partners.
const EXPECTED_TWO_AGAINST_TWO: u32 = 0xaf15_796c;

#[test]
fn a_fight_the_computer_plays_in_decides_what_it_did_on_every_platform() {
    let Some(content) = test_content::given() else {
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
        computer_fights::computer_fight_checksum(files.data()),
        computer_fights::simul_fight_checksum(files.data()),
    ];
    let expected = [EXPECTED_WITH_THE_COMPUTER, EXPECTED_TWO_AGAINST_TWO];
    assert_eq!(
        found.map(|checksum| format!("{checksum:#010x}")),
        expected.map(|checksum| format!("{checksum:#010x}"))
    );
}
