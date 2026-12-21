//! A game whose characters have a finishing window, for the tests that play it: the folder
//! `RETRO_MUGEN_WINDOW_GAME` names. Its characters are those of its roster, its motif's select
//! file, in the roster's order, rehearsed as a game rehearses them, and named by their places
//! in that order alone. Without the folder its tests are skipped.

use std::path::{Path, PathBuf};

use mugen_ai::{rehearse_moves, CharacterBriefs, ComputerSeats, Policy};
use mugen_characters::CharacterData;
use mugen_fight::{FightData, FightScreenDefinition, FightState};
use mugen_geometry::Size;
use mugen_input::ButtonSet;
use mugen_random::Random;
use mugen_stages::StageDefinition;
use mugen_text::{TextFile, ValueSource};

use crate::fight_files::{read_stage, read_text, CharacterText, DiskFiles};

/// The game's settings, which say how wide it is and name its motif.
const SETTINGS_PATH: &str = "data/mugen.cfg";
/// The counts of a round's timer, as the stock fight screen has it.
const ROUND_TIME: i32 = 99;
/// Ticks a match is given at most: three rounds of a whole timer at 60 ticks a second, with
/// their intros and endings.
pub const MOST_MATCH_TICKS: u32 = 3 * (ROUND_TIME as u32 * 60 + 1200);
const NOTHING_HELD: [ButtonSet; 2] = [ButtonSet::EMPTY; 2];

/// The folder `RETRO_MUGEN_WINDOW_GAME` names, or `None` for a test to skip.
pub fn given() -> Option<PathBuf> {
    std::env::var_os("RETRO_MUGEN_WINDOW_GAME").map(PathBuf::from)
}

/// The folder traces are kept in, when `RETRO_MUGEN_TRACE_FOLDER` names one.
pub fn trace_folder() -> Option<PathBuf> {
    std::env::var_os("RETRO_MUGEN_TRACE_FOLDER").map(PathBuf::from)
}

/// A game read for its fights.
pub struct WindowGame {
    pub size: Size,
    pub stage: StageDefinition,
    pub fight_screen: FightScreenDefinition,
    /// Its characters, rehearsed, in the order of their paths.
    pub characters: Vec<CharacterData>,
}

/// What a roster's line says when it holds no character.
const NO_CHARACTER: [&str; 2] = ["empty", "randomselect"];

/// The `.def` of every character `select` lists, in its order: a line's first word names a
/// `.def` under `chars`, or a folder there holding a `.def` of the same name.
fn roster(game: &Path, select: &TextFile) -> Vec<PathBuf> {
    let Some(section) = select.section("Characters") else {
        return Vec::new();
    };
    let lines = section.lines().iter().filter_map(|line| line.text.split(',').next());
    let names = lines
        .map(|name| name.trim().replace('\\', "/"))
        .filter(|name| !name.is_empty() && !NO_CHARACTER.iter().any(|none| name.eq_ignore_ascii_case(none)));
    let chars = game.join("chars");
    names
        .map(|name| {
            if name.to_ascii_lowercase().ends_with(".def") {
                chars.join(&name)
            } else {
                let last = name.rsplit('/').next().unwrap_or(&name).to_string();
                chars.join(&name).join(format!("{last}.def"))
            }
        })
        .collect()
}

impl WindowGame {
    /// The game in `folder`, every character of it rehearsed.
    pub fn read(folder: &Path) -> Self {
        let settings = read_text(&folder.join(SETTINGS_PATH)).expect("the game's settings");
        let number = |section: &str, key: &str| {
            let text = settings.section(section).and_then(|section| section.text(key));
            text.and_then(|text| text.trim().parse::<u32>().ok())
        };
        let width = number("Config", "GameWidth").expect("the game's width");
        let height = number("Config", "GameHeight").expect("the game's height");
        let motif = settings
            .section("Options")
            .and_then(|section| section.text("motif"))
            .expect("the game's motif")
            .replace('\\', "/");
        let motif_path = folder.join(&motif);
        let motif_text = read_text(&motif_path).expect("the motif");
        let named = |key: &str| {
            let name = (motif_text.section("Files"))
                .and_then(|section| section.text(key))
                .unwrap_or_else(|| panic!("the motif names its {key} file"));
            (
                name.to_string(),
                motif_path.parent().expect("a motif has a folder").join(name),
            )
        };
        let (fight_name, fight_path) = named("fight");
        let fight_screen =
            FightScreenDefinition::from_text(&fight_name, &read_text(&fight_path).expect("the fight screen"));
        let (_, select_path) = named("select");
        let select = read_text(&select_path).expect("the roster");
        let mut stages: Vec<PathBuf> = std::fs::read_dir(folder.join("stages"))
            .expect("the game's stages")
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("def"))
            })
            .collect();
        stages.sort();
        let stage_file = stages[0].file_name().expect("a file").to_string_lossy().to_string();
        let stage = read_stage(folder, &stage_file).expect("a stage");
        let characters = roster(folder, &select)
            .iter()
            .map(|definition| {
                let text = CharacterText::read(&DiskFiles, folder, definition).expect("a character of the roster");
                let mut character = text.compile(width).expect("a character that compiles");
                character.catalog_moves(width);
                rehearse_moves(&mut character, width);
                character
            })
            .collect();
        Self {
            size: Size::new(width, height),
            stage,
            fight_screen,
            characters,
        }
    }

    /// The fight of the characters at `first` and `second`, played by the computer at `levels`.
    pub fn data(&self, first: usize, second: usize, levels: [i32; 2]) -> FightData<'_> {
        FightData::versus(
            &self.stage,
            &self.fight_screen,
            [&self.characters[first], &self.characters[second]],
            self.size,
        )
        .with_ai_levels(levels)
    }
}

/// What a tick of a match showed, for whoever follows it.
pub struct MatchTick<'a> {
    pub tick: u32,
    pub state: &'a FightState,
    pub computers: &'a ComputerSeats,
    pub data: &'a FightData<'a>,
}

/// Plays a match of `data` from `seed`, both sides by the computer, calling `watch` after each
/// tick, until it is over or [`MOST_MATCH_TICKS`] have gone. The fight as it ended.
pub fn play_match(data: &FightData, seed: i32, mut watch: impl FnMut(&MatchTick)) -> FightState {
    let mut state = FightState::new(*data, Random::new(seed), ROUND_TIME);
    let mut computers = ComputerSeats::for_state(&state, data, Policy::Adaptive);
    let briefs = CharacterBriefs::of_fight(data);
    for tick in 0..MOST_MATCH_TICKS {
        state.tick_with(data, NOTHING_HELD, &mut computers.lent(&briefs));
        watch(&MatchTick {
            tick,
            state: &state,
            computers: &computers,
            data,
        });
        if state.score.is_over() {
            break;
        }
    }
    state
}
