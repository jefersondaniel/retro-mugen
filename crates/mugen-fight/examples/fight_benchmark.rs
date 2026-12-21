//! What a fight costs per tick on the machine it runs on, with real state code and real reads,
//! and the checksum of what it decided, which has to be the same everywhere. It also counts what
//! the hit check places on each tick, players and projectiles, and how far apart they are, in
//! the benchmark's fight and in one of nothing but special moves.
//!
//! ```text
//! cargo run --release -p mugen-fight --example fight_benchmark -- <game folder> <character .def> <stage> <width>
//! ```

#[path = "support/fight_benchmark.rs"]
mod fight_benchmark;
#[path = "support/fight_crowding.rs"]
mod fight_crowding;
#[path = "support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "support/scripted_fight.rs"]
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
        let start = Instant::now();
        let text = CharacterText::read(&DiskFiles, game, definition).expect("a character");
        let parsed = start.elapsed();
        let start = Instant::now();
        let character = text.compile(width).expect("a character that loads");
        println!(
            "{what}: read {:.1} ms, compiled {:.1} ms, {} states, {} KB of code",
            parsed.as_secs_f64() * 1e3,
            start.elapsed().as_secs_f64() * 1e3,
            character.states.state_count(),
            character.states.size_in_bytes() / 1024,
        );
        character
    };
    let files = FightFiles {
        stage: read_stage(game, stage).expect("a stage"),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
        first: read("first"),
        second: read("second"),
        game_size: Size::new(width, width * 3 / 4),
    };
    fight_benchmark::benchmark(files.data(), &now, &mut |line| println!("{line}"));
    let contacts = scripted_fight::fight_contacts(files.data());
    println!("contacts: {} hits, {} guarded", contacts.hits, contacts.guards);
    let outcome = scripted_fight::fight_outcome(files.data());
    println!(
        "match: round {}, wins {:?}, winner {:?}, ended on tick {:?}",
        outcome.rounds, outcome.wins, outcome.winner, outcome.ended_on
    );
    for (name, which) in [
        ("crowding", fight_crowding::CrowdingScript::Benchmark),
        ("crowding with specials", fight_crowding::CrowdingScript::Specials),
    ] {
        let crowding = fight_crowding::fight_crowding(files.data(), which, &|| clock.elapsed().as_nanos() as f64);
        print_crowding(name, &crowding);
    }
    println!("checksum {:08x}", scripted_fight::fight_checksum(files.data()));
    println!(
        "turns checksum {:08x}",
        scripted_fight::turns_fight_checksum(files.data())
    );
}

fn print_crowding(name: &str, crowding: &fight_crowding::Crowding) {
    let describe =
        |what: &str, spread: &fight_crowding::Spread| format!("{what} {} (p99 {})", spread.most, spread.worst_percent);
    println!(
        "{name}: {}, {}, {}, {}, {}, {}",
        describe("entities", &crowding.entities),
        describe("helpers", &crowding.helpers),
        describe("attacking", &crowding.attacking),
        describe("hittable", &crowding.hittable),
        describe("projectiles", &crowding.projectiles),
        describe("explods", &crowding.explods),
    );
    println!(
        "{name} spread along x: median {:.0} units, most {:.0} (p99 {:.0}); with a projectile placed, on {} ticks, median {:.0}, most {:.0} (p99 {:.0})",
        crowding.width.median,
        crowding.width.most,
        crowding.width.worst_percent,
        crowding.ticks_with_projectiles,
        crowding.width_with_projectiles.median,
        crowding.width_with_projectiles.most,
        crowding.width_with_projectiles.worst_percent,
    );
    let groups = ["2 or fewer", "3", "4 or more"];
    let costs: Vec<String> = groups
        .iter()
        .zip(&crowding.cold_by_placed)
        .filter_map(|(group, cost)| {
            cost.as_ref().map(|(spread, ticks)| {
                format!(
                    "{group}: median {:.1} p99 {:.1} worst {:.1} us on {ticks} ticks",
                    spread.median, spread.worst_percent, spread.most
                )
            })
        })
        .collect();
    println!("{name} cold ticks by entities placed: {}", costs.join("; "));
}
