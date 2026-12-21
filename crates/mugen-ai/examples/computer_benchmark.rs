//! What the computer costs a fight on the machine it runs on, with real state code and real
//! reads, what a character's rehearsal and crossing to a background worker cost before its first
//! fight, and the checksums of fights the computer plays in, which have to be the same
//! everywhere. `mugen-fight`'s `fight_benchmark` times the fight itself.
//!
//! ```text
//! cargo run --release -p mugen-ai --example computer_benchmark -- <game folder> <character .def> <stage> <width>
//! ```

#[path = "support/computer_benchmark.rs"]
mod computer_benchmark;
#[path = "support/computer_fights.rs"]
mod computer_fights;
#[path = "../../mugen-fight/examples/support/fight_benchmark.rs"]
#[allow(dead_code)]
mod fight_benchmark;
#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;
#[path = "../../mugen-fight/examples/support/scripted_fight.rs"]
#[allow(dead_code)]
mod scripted_fight;

use std::path::Path;
use std::time::Instant;

use mugen_fight::FightScreenDefinition;
use mugen_geometry::Size;
use mugen_text::TextFile;

use fight_files::{read_stage, CharacterText, DiskFiles, FightFiles};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [game, definition, stage, width] = arguments.as_slice() else {
        panic!("a game folder, a character's .def, a stage and a game width");
    };
    let game = Path::new(game);
    let definition = Path::new(definition);
    let width: u32 = width.parse().expect("a width");
    let clock = Instant::now();
    let now = || clock.elapsed().as_nanos() as f64;
    let read = |what: &str| {
        let text = CharacterText::read(&DiskFiles, game, definition).expect("a character");
        let mut character = rehearsed_files::cataloged(text, width).expect("a character that loads");
        // What a game does once for a character before its first fight, timed by itself: the
        // character crosses to a background worker, which rehearses it.
        computer_benchmark::timed_crossing(&character, &now, &mut |line| println!("{what}: {line}"));
        computer_benchmark::timed_rehearsal(&mut character, width, &now, &mut |line| println!("{what}: {line}"));
        character
    };
    let files = FightFiles {
        stage: read_stage(game, stage).expect("a stage"),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
        first: read("first"),
        second: read("second"),
        game_size: Size::new(width, width * 3 / 4),
    };
    computer_benchmark::benchmark(files.data(), &now, &mut |line| println!("{line}"));
    println!(
        "computer checksum {:08x}",
        computer_fights::computer_fight_checksum(files.data())
    );
    println!(
        "two against two checksum {:08x}",
        computer_fights::simul_fight_checksum(files.data())
    );
}
