//! What a fight does with scripted buttons, a line per tick: for reading what a change did,
//! and for writing what a test expects.
//!
//! ```text
//! cargo run -p mugen-fight --example fight_trace -- <game folder> <character> <stage> <width> <script>
//! ```
//!
//! A script is a list of `ticks:buttons` for the first player, such as `30:,60:R,10:RU`, where
//! the buttons are any of `L`, `R`, `U`, `D` and the attacks `a`, `b`, `c`, `x`, `y`, `z`, or
//! `:buttons/buttons` for both players.

#[path = "support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;

use std::path::Path;

use mugen_expressions::cell;
use mugen_fight::{FightScreenDefinition, FightState};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_text::TextFile;

use fight_files::{read_character, read_stage, stock_definition, FightFiles};

fn buttons(written: &str) -> ButtonSet {
    written.chars().fold(ButtonSet::EMPTY, |set, letter| {
        set.with(match letter {
            'L' => PlayerButton::Left,
            'R' => PlayerButton::Right,
            'U' => PlayerButton::Up,
            'D' => PlayerButton::Down,
            'a' => PlayerButton::A,
            'b' => PlayerButton::B,
            'c' => PlayerButton::C,
            'x' => PlayerButton::X,
            'y' => PlayerButton::Y,
            'z' => PlayerButton::Z,
            _ => panic!("no button is called {letter}"),
        })
    })
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [game, name, stage, width, script] = arguments.as_slice() else {
        panic!("a game folder, a character, a stage, a width and a script");
    };
    let game = Path::new(game);
    let width: u32 = width.parse().expect("a width");
    let character = || read_character(game, &stock_definition(game, name), width).expect("a character");
    let files = FightFiles {
        stage: read_stage(game, stage).expect("a stage"),
        fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
        first: character(),
        second: character(),
        game_size: Size::new(width, width * 3 / 4),
    };
    let mut state = FightState::new(files.data(), Random::new(1), 99);
    state.skip_intro();
    println!(
        "tick side state time anim animtime ctrl type facing x y vx vy camera \
         life power pause shake hittime movehit guarding owner explods"
    );
    let mut tick = 0;
    for part in script.split(',') {
        let (ticks, held) = part.split_once(':').expect("ticks:buttons");
        let (first, second) = held.split_once('/').unwrap_or((held, ""));
        let held = [buttons(first), buttons(second)];
        for _ in 0..ticks.parse::<u32>().expect("a number of ticks") {
            state.tick(&files.data(), held);
            for (side, player) in state.players.roots().iter().enumerate() {
                println!(
                    "{tick} {side} {} {} {} {} {} {} {} {:.3} {:.3} {:.3} {:.3} {:.3} {} {} {} {} {} {} {} {} {}",
                    player.state_number(),
                    player.time(),
                    player.animation_number(),
                    player.cells[cell::ANIMATION_TIME],
                    player.has_control() as i32,
                    player.cells[cell::STATE_TYPE],
                    player.facing.as_cell(),
                    player.position.x,
                    player.position.y,
                    player.velocity.x,
                    player.velocity.y,
                    state.camera.position().x,
                    player.life(),
                    player.power(),
                    player.cells[cell::HIT_PAUSE_TIME],
                    player.get_hit.shake_time,
                    player.get_hit.hit_time,
                    player.cells[cell::MOVE_HIT],
                    player.guarding as i32,
                    player.state_owner,
                    state.explods.len(),
                );
            }
            tick += 1;
        }
    }
}
