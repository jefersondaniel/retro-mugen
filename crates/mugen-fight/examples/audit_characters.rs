//! Loads every character under a game folder the way a fight does, and has each run a scripted
//! fight against itself, so what a game's characters write that this engine can't take shows up
//! before someone picks one.
//!
//! ```text
//! cargo run --release -p mugen-fight --example audit_characters -- <game folder> <stage>
//! ```

#[path = "support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mugen_fight::{FightScreenDefinition, FightState};
use mugen_geometry::Size;
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;
use mugen_text::TextFile;

use fight_files::{read_character, read_stage, read_text, FightFiles};

const TICKS: usize = 900;
const GAME_WIDTH: u32 = 640;
const TICKS_PER_ATTACK: usize = 11;

fn held_on(tick: usize) -> [ButtonSet; 2] {
    let script = [
        PlayerButton::Right,
        PlayerButton::Up,
        PlayerButton::Left,
        PlayerButton::Down,
    ];
    let attacks = [
        PlayerButton::X,
        PlayerButton::A,
        PlayerButton::Y,
        PlayerButton::B,
        PlayerButton::C,
        PlayerButton::Z,
    ];
    let mut held = ButtonSet::EMPTY.with(script[tick / 60 % script.len()]);
    // Directions go by slowly enough to walk, and attacks are pressed and let go.
    if tick % TICKS_PER_ATTACK < TICKS_PER_ATTACK / 2 {
        held.insert(attacks[tick / TICKS_PER_ATTACK % attacks.len()]);
    }
    [held, held]
}

/// `chars/*/*.def` naming states.
fn definitions(game: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for folder in std::fs::read_dir(game.join("chars")).expect("a chars folder").flatten() {
        let Ok(files) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            let is_definition = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("def"));
            let names_states = is_definition
                && read_text(&path).is_ok_and(|text| {
                    text.section("Files")
                        .is_some_and(|files| mugen_text::ValueSource::text(files, "st").is_some())
                });
            if names_states {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// What a fight's players and helpers came to at their busiest tick.
#[derive(Default)]
struct Crowding {
    helpers: usize,
    /// Players and helpers whose attack can still hit, with boxes that can.
    attacking: usize,
    /// Players and helpers showing boxes that can be hit.
    hittable: usize,
    /// How far apart, in game units, the leftmost and rightmost of those are.
    spread: f64,
}

impl Crowding {
    fn of(state: &FightState, data: mugen_fight::FightData) -> Self {
        let mut crowding = Self::default();
        let (mut left, mut right) = (f64::MAX, f64::MIN);
        for player in state.players.players_in_use() {
            if player.helper.is_some() {
                crowding.helpers += 1;
            }
            let boxes = &data.characters[player.animation_owner].collision;
            let element = boxes.element(player.boxes_from + player.animation.element() as u32);
            let attacking = player.attack.active && element.has_attack();
            let hittable = element.has_hurt();
            crowding.attacking += attacking as usize;
            crowding.hittable += hittable as usize;
            if attacking || hittable {
                left = left.min(player.position.x);
                right = right.max(player.position.x);
            }
        }
        crowding.spread = if right >= left { right - left } else { 0.0 };
        crowding
    }

    fn keep_most(&mut self, other: &Self) {
        self.helpers = self.helpers.max(other.helpers);
        self.attacking = self.attacking.max(other.attacking);
        self.hittable = self.hittable.max(other.hittable);
        self.spread = self.spread.max(other.spread);
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [game, stage] = arguments.as_slice() else {
        panic!("a game folder and a stage");
    };
    let game = Path::new(game);
    let mut refused = BTreeMap::<String, Vec<String>>::new();
    let mut loaded = 0;
    let mut most_bytes = 0;
    let mut most_cells = 0;
    let mut stuck = 0;
    let all = definitions(game);
    for definition in &all {
        let short = definition
            .strip_prefix(game)
            .unwrap_or(definition)
            .display()
            .to_string();
        let first = read_character(game, definition, GAME_WIDTH);
        let second = read_character(game, definition, GAME_WIDTH);
        let (first, second) = match (first, second) {
            (Ok(first), Ok(second)) => (first, second),
            (Err(error), _) | (_, Err(error)) => {
                refused.entry(error).or_default().push(short);
                continue;
            }
        };
        loaded += 1;
        if std::env::var_os("LIST_SIZES").is_some() {
            println!("size {} {short}", first.states.size_in_bytes());
        }
        most_bytes = most_bytes.max(first.states.size_in_bytes());
        most_cells = most_cells.max(first.states.cell_count());
        let files = FightFiles {
            stage: read_stage(game, stage).expect("a stage"),
            fight_screen: FightScreenDefinition::from_text("fight.def", &TextFile::default()),
            first,
            second,
            game_size: Size::new(GAME_WIDTH, GAME_WIDTH * 3 / 4),
        };
        let mut state = FightState::new(files.data(), Random::new(1), 99);
        let mut state_numbers = std::collections::HashSet::new();
        let mut busiest = Crowding::default();
        for tick in 0..TICKS {
            state.tick(&files.data(), held_on(tick));
            busiest.keep_most(&Crowding::of(&state, files.data()));
            state_numbers.insert(state.players[0].state_number());
            let position = state.players[0].position;
            assert!(
                position.x.is_finite() && position.y.is_finite(),
                "{short} went somewhere"
            );
        }
        println!(
            "crowding {} helpers {} attacking {} hittable {} spread {:.0}",
            short, busiest.helpers, busiest.attacking, busiest.hittable, busiest.spread
        );
        if state_numbers.len() < 3 {
            stuck += 1;
            println!("only reached {state_numbers:?}: {short}");
        }
    }
    println!("{} characters, {loaded} loaded and ran {TICKS} ticks", all.len());
    println!("most compiled {most_bytes} bytes, most cells {most_cells}, stuck in few states {stuck}");
    let total: usize = refused.values().map(Vec::len).sum();
    println!("refused: {total}");
    for (reason, characters) in &refused {
        println!("{:4}  {reason}", characters.len());
        for character in characters.iter().take(3) {
            println!("        {character}");
        }
    }
}
