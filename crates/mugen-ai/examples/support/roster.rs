//! A character of a game by its place on the game's roster: the lines of `[Characters]` in the
//! select file its motif names, counted from one, `randomselect` and empty lines left out. A
//! game's own characters are named in these tools by their place, so that nothing of what a
//! game holds has to be written to say which was measured.

use std::path::{Path, PathBuf};

use mugen_text::ValueSource;

use crate::fight_files::read_text;

/// The game's settings, which name its motif, and the motif when they name none.
const SETTINGS_PATH: &str = "data/mugen.cfg";
const DEFAULT_MOTIF: &str = "data/system.def";
/// The select file when the motif names none.
const DEFAULT_SELECT: &str = "select.def";
const CHARACTERS_FOLDER: &str = "chars";
const DEFINITION_EXTENSION: &str = ".def";
const RANDOM_SELECT: &str = "randomselect";
/// How a character is asked for by its place: `@3` is the third on the roster.
pub const PLACE_SIGN: char = '@';

/// The place `asked` names, when it is written as one: `@3` is 3.
pub fn place_asked(asked: &str) -> Option<usize> {
    asked.strip_prefix(PLACE_SIGN)?.parse().ok()
}

/// The `.def` of the character at `place` on the roster of `game`, counted from one.
pub fn definition_at(game: &Path, place: usize) -> Result<PathBuf, String> {
    let settings = read_text(&game.join(SETTINGS_PATH))?;
    let motif = settings
        .section("Options")
        .and_then(|options| options.text("motif"))
        .map_or(DEFAULT_MOTIF.to_string(), |motif| motif.replace('\\', "/"));
    let motif_path = found_ignoring_case(&game.join(&motif)).ok_or("the motif isn't there")?;
    let motif_folder = motif_path.parent().unwrap_or(game).to_path_buf();
    let system = read_text(&motif_path)?;
    let select = system
        .section("Files")
        .and_then(|files| files.text("select"))
        .map_or(DEFAULT_SELECT.to_string(), |select| select.replace('\\', "/"));
    let select_path = [
        motif_folder.join(&select),
        game.join("data").join(&select),
        game.join(&select),
    ]
    .iter()
    .find_map(|path| found_ignoring_case(path))
    .ok_or("the select file isn't there")?;
    let text = read_text(&select_path)?;
    let names: Vec<String> = text
        .section("Characters")
        .map(|section| {
            section
                .lines()
                .iter()
                .filter_map(|line| line.text.split(',').next().map(|name| name.trim().to_string()))
                .filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case(RANDOM_SELECT))
                .collect()
        })
        .unwrap_or_default();
    let name = place
        .checked_sub(1)
        .and_then(|index| names.get(index))
        .ok_or_else(|| format!("the roster has {} characters, and no place {place}", names.len()))?;
    let written = definition_written(&name.replace('\\', "/"));
    found_ignoring_case(&game.join(&written)).ok_or_else(|| format!("the character at place {place} isn't there"))
}

/// Where a character's `.def` is from its name on a roster line: a name alone
/// is `chars/<name>/<name>.def`, and a name with a folder is that path in `chars`, with `.def`
/// added when it hasn't got it.
fn definition_written(name: &str) -> String {
    match name.rsplit_once('/') {
        None => format!("{CHARACTERS_FOLDER}/{name}/{name}{DEFINITION_EXTENSION}"),
        Some(_) if name.to_ascii_lowercase().ends_with(DEFINITION_EXTENSION) => format!("{CHARACTERS_FOLDER}/{name}"),
        Some(_) => format!("{CHARACTERS_FOLDER}/{name}{DEFINITION_EXTENSION}"),
    }
}

/// `path` as it is on disk, each part of it matched without regard to case as a game made for a
/// system that ignores case is: `None` when no file matches.
fn found_ignoring_case(path: &Path) -> Option<PathBuf> {
    if path.exists() {
        return Some(path.to_path_buf());
    }
    let mut found = PathBuf::new();
    for part in path.components() {
        let next = found.join(part);
        if next.exists() {
            found = next;
            continue;
        }
        let wanted = part.as_os_str().to_string_lossy().to_lowercase();
        let entry = std::fs::read_dir(&found)
            .ok()?
            .flatten()
            .find(|entry| entry.file_name().to_string_lossy().to_lowercase() == wanted)?;
        found = entry.path();
    }
    Some(found)
}
