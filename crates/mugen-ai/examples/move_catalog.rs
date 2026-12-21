//! Prints the move catalog of a character: every move the computer can enter with buttons, what
//! each is taken to do, and what of the character's commands was left out and why. It is how to
//! see how much of a character the computer can play before fighting it.
//!
//! ```text
//! cargo run --release -p mugen-ai --example move_catalog -- <game folder> <character .def>
//! ```

#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;

use std::path::PathBuf;

use mugen_input::PlayerButton;

use rehearsed_files::read_character;

const GAME_WIDTH: u32 = 640;

/// A frame's buttons as a `.cmd` file would write them.
fn written(held: mugen_input::ButtonSet) -> String {
    const LETTERS: [(PlayerButton, char); 11] = [
        (PlayerButton::Up, 'U'),
        (PlayerButton::Down, 'D'),
        (PlayerButton::Left, 'B'),
        (PlayerButton::Right, 'F'),
        (PlayerButton::A, 'a'),
        (PlayerButton::B, 'b'),
        (PlayerButton::C, 'c'),
        (PlayerButton::X, 'x'),
        (PlayerButton::Y, 'y'),
        (PlayerButton::Z, 'z'),
        (PlayerButton::Start, 's'),
    ];
    let letters: String = LETTERS
        .iter()
        .filter(|(button, _)| held.contains(*button))
        .map(|(_, letter)| *letter)
        .collect();
    if letters.is_empty() {
        "-".to_string()
    } else {
        letters
    }
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (Some(game), Some(definition)) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: move_catalog <game folder> <character .def>");
        std::process::exit(2);
    };
    let game = PathBuf::from(game);
    let character = read_character(&game, &PathBuf::from(definition), GAME_WIDTH).expect("the character loads");
    let catalog = &character.moves;
    println!("{} moves, digest {:016x}", catalog.moves().len(), catalog.digest());
    println!("{:?}", catalog.coverage());
    // How it gets out of a fall, when its files spell that out: none, for most mechanics of
    // a character's own.
    let route = catalog.recovery();
    for (name, way) in [("at the ground", &route.ground), ("in the air", &route.air)] {
        match way {
            Some(way) => {
                let frames: Vec<String> = way
                    .frames
                    .iter()
                    .map(|frame| format!("{}x{}", written(frame.held), frame.ticks))
                    .collect();
                println!(
                    "recovery {name}: from state {} to state {} buttons [{}]",
                    way.from_state,
                    way.to_state,
                    frames.join(" ")
                );
            }
            None => println!("recovery {name}: none"),
        }
    }
    for (number, profile) in catalog.moves().iter().enumerate() {
        let frames: Vec<String> = catalog
            .frames_of(profile)
            .iter()
            .map(|frame| format!("{}x{}", written(frame.held), frame.ticks))
            .collect();
        println!(
            "#{number} state {} {:?} {:?} power {}{} buttons [{}]",
            profile.state,
            profile.role,
            profile.stance,
            profile.power_cost,
            if catalog.power_is_unread(profile) {
                " (unread)"
            } else {
                ""
            },
            frames.join(" ")
        );
        let caught = catalog.fall_throughs_of(number as u16);
        if !caught.is_empty() {
            let caught: Vec<String> = caught.iter().map(|caught| format!("#{}", caught.move_index)).collect();
            println!(
                "    where its own entries don't pass, its press is caught by {}",
                caught.join(", then ")
            );
        }
        if let Some(attack) = catalog.attack_of(profile) {
            println!(
                "    {:?} {:?} startup {} active {} lasts {} reach x {}..{} y {}..{} damage {}/{} guard {:?} known {:?}",
                attack.kind,
                attack.level,
                attack.startup,
                attack.active,
                attack.duration,
                attack.reach.back,
                attack.reach.front,
                attack.reach.top,
                attack.reach.bottom,
                attack.damage,
                attack.guard_damage,
                attack.guarded_by,
                attack.known
            );
        }
        for way in catalog.ways_of(profile) {
            println!(
                "    way: types {:04b} control {:?} power {} contact {} time {} near {:?} far {:?} {:?} unproven {} \
                 unread without control {} asks of the opponent's state {}",
                way.state_types.bits(),
                way.control,
                way.least_power,
                way.after_contact,
                way.least_time,
                way.opponent_within,
                way.opponent_beyond,
                way.distance_measure,
                way.unproven,
                way.unread_without_control,
                way.asks_of_the_opponents_state
            );
        }
    }
    // Where each move that only moves was measured to carry its player.
    for movement in &catalog.measurements().movements {
        println!(
            "movement #{} ticks {:?} travel {} air {} shows attack {}",
            movement.move_index, movement.ticks, movement.travel, movement.air_ticks, movement.shows_attack
        );
    }
}
