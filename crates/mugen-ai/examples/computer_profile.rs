//! A loop for a profiler: the scripted fight with the computer playing both sides at the hardest
//! level, and every tick's work of its computer players done again on copies of them, so that
//! what a profiler collects inside `profiled_hold` is the computer players and not the fight.
//!
//! ```text
//! cargo run --release -p mugen-ai --example computer_profile -- <game folder> <character .def> <stage> <width> <repeats> <cold> <hold>
//! ```
//!
//! `repeats` is how many times a tick's holds are done again. With `cold` at 1, memory is walked
//! before each of them, so that they start with nothing in the caches, as a tick of a game does;
//! and once more after them, so that the fight's own tick starts as cold with the holds as without
//! them. With `hold` at 0 the copies are made and nothing is held: a run to subtract from another.
//!
//! Under callgrind with a simulated cache the size of a low-end phone's, collecting only inside
//! the holds, it counts the instructions a
//! tick of a computer player runs and the cache lines it misses, by function and by line.

#[path = "support/computer_fights.rs"]
#[allow(dead_code)]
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

use mugen_ai::{CharacterBriefs, ComputerSeat, Rehearsal};
use mugen_fight::{FightData, FightScreenDefinition};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_text::TextFile;

use computer_fights::SeatedFight;
use fight_benchmark::{pollute, CACHE_POLLUTION_BYTES};
use fight_files::{read_stage, CharacterText, DiskFiles, FightFiles};
use scripted_fight::TICKS;

const NOTHING_HELD: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];
/// The level both sides are played at: the hardest, which decides most often and weighs the most.
const PROFILED_LEVELS: [i32; 2] = [8, 8];
const NANOSECONDS_PER_MICROSECOND: f64 = 1e3;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [game, definition, stage, width, repeats, cold, hold] = arguments.as_slice() else {
        panic!("a game folder, a character's .def, a stage, a game width, the repeats of a tick, 0 or 1 for cold and 0 or 1 to hold");
    };
    let game = Path::new(game);
    let definition = Path::new(definition);
    let width: u32 = width.parse().expect("a width");
    let repeats: usize = repeats.parse().expect("the repeats of a tick");
    let cold = cold == "1";
    let hold = hold == "1";
    let read = || {
        let text = CharacterText::read(&DiskFiles, game, definition).expect("a character");
        let mut character = rehearsed_files::cataloged(text, width).expect("a character that loads");
        let mut rehearsal = Rehearsal::new(&character, width);
        while !rehearsal.advance(&character, u32::MAX) {}
        character.moves.take_measurements(rehearsal.into_measurements());
        character
    };
    let files = FightFiles {
        stage: read_stage(game, stage).expect("a stage"),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
        first: read(),
        second: read(),
        game_size: Size::new(width, width * 3 / 4),
    };
    let data = files.data().with_ai_levels(PROFILED_LEVELS);
    let briefs = CharacterBriefs::of_fight(&data);
    let mut pollution = vec![0u32; CACHE_POLLUTION_BYTES / std::mem::size_of::<u32>()];
    let mut seated = SeatedFight::new(data);
    let mut copies: Vec<ComputerSeat> = Vec::new();
    let mut spent = 0u128;
    let mut holds = 0u64;
    for _ in 0..TICKS {
        let fought = seated.fight.is_fought();
        for _ in 0..repeats {
            copies.clear();
            copies.extend_from_slice(seated.computers.seats());
            if cold {
                pollute(Some(&mut pollution));
            }
            let start = Instant::now();
            for seat in copies.iter_mut().filter(|_| hold) {
                std::hint::black_box(profiled_hold(seat, &seated, &data, &briefs, fought));
                holds += 1;
            }
            spent += start.elapsed().as_nanos();
            // The fight's own tick starts as cold with the holds as without them, so that two
            // runs differ by the holds alone.
            if cold {
                pollute(Some(&mut pollution));
            }
        }
        seated.tick(&data, &briefs, NOTHING_HELD);
    }
    println!(
        "{holds} holds, {:.3} us each",
        spent as f64 / NANOSECONDS_PER_MICROSECOND / holds as f64
    );
}

/// One tick of one computer player, under a name a profile can be cut at.
#[inline(never)]
fn profiled_hold(
    seat: &mut ComputerSeat,
    seated: &SeatedFight,
    data: &FightData,
    briefs: &CharacterBriefs,
    fought: bool,
) -> ButtonSet {
    seat.hold(&seated.fight, data, briefs, fought)
}
