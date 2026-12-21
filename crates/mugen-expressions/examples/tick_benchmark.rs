//! What evaluating a character's expressions costs per tick, on the machine it runs on.
//!
//! ```text
//! cargo run --release -p mugen-expressions --example tick_benchmark -- <game folder> <character .def>
//! cargo run --release -p mugen-expressions --example tick_benchmark -- <code as text>
//! ```
//!
//! With `--write <file>` as the last argument, it writes the code as text instead, for taking to
//! a device with no game on it.

#[path = "support/replay.rs"]
mod replay;
#[path = "support/simulated_fight.rs"]
#[allow(dead_code)]
mod simulated_fight;
#[path = "support/state_code.rs"]
mod state_code;

use std::path::Path;
use std::time::Instant;

use state_code::StateCode;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let code = match arguments.as_slice() {
        [game, definition] | [game, definition, ..] if definition != "--write" => {
            StateCode::from_definition(Path::new(game), Path::new(definition)).expect("a character's .def")
        }
        [text, ..] => {
            let bytes = std::fs::read(text).expect("a file of code as text");
            StateCode::from_text(&bytes.iter().map(|byte| *byte as char).collect::<String>())
        }
        [] => panic!("a game folder and a character's .def, or a file of code as text"),
    };
    if let [.., flag, file] = arguments.as_slice() {
        if flag == "--write" {
            std::fs::write(file, code.to_text()).expect("somewhere to write");
            return;
        }
    }
    let start = Instant::now();
    let compiled = code.compile();
    println!("compiled in {:.1} ms", start.elapsed().as_secs_f64() * 1e3);
    let clock = Instant::now();
    replay::benchmark(&compiled, &|| clock.elapsed().as_nanos() as f64, &mut |line| {
        println!("{line}")
    });
}
