//! Counts what the ways into the moves of a game's characters come to in a fight of the computer
//! at the hardest level against a person, by the one verdict every press asks
//! ([`MoveCatalog::verdict_of`]): impossible, available under conditions the fight decides,
//! withheld, open to a live try for what it leaves unread of its own player's or of the
//! opponent's unseen, or plain. It also counts the moves left with no way the computer
//! may press for, and what shut their last one.
//!
//! ```text
//! cargo run --release -p mugen-ai --example way_verdict_census -- <game folder> [--moves] [<character .def>...]
//! ```
//!
//! With no characters named, each folder of the game's `chars` is read, by the `.def` named as
//! the folder or else the first there is. Each character's line on the error output says how many
//! of its ways are withheld and how many are tried for the opponent's unseen; with `--moves`, each
//! move with a way of either kind or none usable is printed too, by its place in the catalog.

#[path = "../../mugen-fight/examples/support/fight_files.rs"]
#[allow(dead_code)]
mod fight_files;
#[path = "support/rehearsed_files.rs"]
#[allow(dead_code)]
mod rehearsed_files;

use std::path::{Path, PathBuf};

use mugen_characters::{
    CountTestsHeld, EnemyFacts, FightFacts, MoveCatalog, MoveWay, RoleTestsHeld, Unread, WayVerdict,
};

use rehearsed_files::read_character;

const GAME_WIDTH: u32 = 640;
/// The fight counted: the computer at the hardest level against a person.
const COMPUTER_LEVEL: u8 = 8;
const PERSON_LEVEL: u8 = 0;

/// What one way comes to, as counted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Impossible,
    /// Available under a flag its player wrote by who plays, or the opponent's state.
    Conditional,
    Withheld,
    /// Open to a live try for what it leaves unread of its own player's.
    OwnLiveTry,
    /// Open to a live try for what it leaves unread of the opponent's that the screen doesn't
    /// show.
    OpponentsLiveTry,
    Plain,
}

#[derive(Default, Debug)]
struct Census {
    characters: u32,
    unread: u32,
    moves: u32,
    ways: u32,
    impossible: u32,
    conditional: u32,
    withheld: u32,
    own_live_try: u32,
    opponents_live_try: u32,
    plain: u32,
    /// Moves that had ways and have none the computer may ever press for in this fight, by what
    /// shut the last: who plays, or something withheld.
    moves_shut_by_who_plays: u32,
    moves_withheld: u32,
}

/// What `way` comes to in the fight counted, told apart as far as the census goes: by its
/// verdict with every role test and count test held, so that what is left to decide of its
/// condition is who plays and the state the opponent is seen in.
fn kind_of(catalog: &MoveCatalog, way: &MoveWay) -> Kind {
    let facts = FightFacts {
        own_level: COMPUTER_LEVEL,
        enemies: [
            Some(EnemyFacts {
                level: PERSON_LEVEL,
                seen_state: None,
                seen_in_its_place: None,
            }),
            None,
        ],
        tests_held: (0..catalog.role_tests().len()).fold(RoleTestsHeld::NONE, RoleTestsHeld::with),
        counts_held: (0..catalog.count_tests().len()).fold(CountTestsHeld::NONE, CountTestsHeld::with),
    };
    match catalog.verdict_of(way, &facts) {
        WayVerdict::Impossible => Kind::Impossible,
        WayVerdict::Unresolved {
            unread: Unread::WhoPlays,
        } => Kind::Withheld,
        _ if way.condition.is_some() => Kind::Conditional,
        WayVerdict::Unresolved {
            unread: Unread::OpponentsUnseen,
        } => Kind::OpponentsLiveTry,
        WayVerdict::Unresolved {
            unread: Unread::OwnPlayers,
        } => Kind::OwnLiveTry,
        WayVerdict::Available { .. } => Kind::Plain,
    }
}

fn count(census: &mut Census, catalog: &MoveCatalog, print_moves: bool) {
    census.characters += 1;
    for (index, profile) in catalog.moves().iter().enumerate() {
        let ways = catalog.ways_of(profile);
        if ways.is_empty() {
            continue;
        }
        census.moves += 1;
        let mut usable = false;
        let mut shut_by_who_plays = false;
        for way in ways {
            census.ways += 1;
            match kind_of(catalog, way) {
                Kind::Impossible => {
                    census.impossible += 1;
                    shut_by_who_plays = true;
                }
                Kind::Withheld => census.withheld += 1,
                kind => {
                    usable = true;
                    match kind {
                        Kind::Conditional => census.conditional += 1,
                        Kind::OwnLiveTry => census.own_live_try += 1,
                        Kind::OpponentsLiveTry => census.opponents_live_try += 1,
                        _ => census.plain += 1,
                    }
                }
            }
        }
        let kinds: Vec<Kind> = ways.iter().map(|way| kind_of(catalog, way)).collect();
        let notable = |kind: &Kind| matches!(kind, Kind::Withheld | Kind::OpponentsLiveTry);
        if print_moves && (!usable || kinds.iter().any(notable)) {
            println!("move {index} state {} {:?}: {kinds:?}", profile.state, profile.role);
        }
        if !usable {
            if shut_by_who_plays {
                census.moves_shut_by_who_plays += 1;
            } else {
                census.moves_withheld += 1;
            }
        }
    }
}

/// The `.def` of each character folder of `game`.
fn characters_of(game: &Path) -> Vec<PathBuf> {
    let Ok(folders) = std::fs::read_dir(game.join("chars")) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = folders
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    let definition_of = |folder: &PathBuf| {
        let mut definitions: Vec<PathBuf> = std::fs::read_dir(folder)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("def"))
            })
            .collect();
        definitions.sort();
        let name = folder.file_name()?.to_string_lossy().to_lowercase();
        let chosen = (definitions.iter())
            .position(|path| {
                path.file_stem()
                    .is_some_and(|stem| stem.to_string_lossy().to_lowercase() == name)
            })
            .unwrap_or(0);
        (chosen < definitions.len()).then(|| definitions.swap_remove(chosen))
    };
    folders.iter().filter_map(definition_of).collect()
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let Some(game) = arguments.next().map(PathBuf::from) else {
        eprintln!("usage: way_verdict_census <game folder> [<character .def>...]");
        std::process::exit(2);
    };
    let mut arguments = arguments.peekable();
    let print_moves = arguments.next_if(|argument| argument == "--moves").is_some();
    let mut definitions: Vec<PathBuf> = arguments.map(PathBuf::from).collect();
    if definitions.is_empty() {
        definitions = characters_of(&game);
    }
    let mut census = Census::default();
    for definition in &definitions {
        match read_character(&game, definition, GAME_WIDTH) {
            Ok(character) => {
                let (withheld, opponents) = (census.withheld, census.opponents_live_try);
                count(&mut census, &character.moves, print_moves);
                // Which characters the ways told apart are of, for whoever looks.
                eprintln!(
                    "withheld {} opponents' unseen {} {}",
                    census.withheld - withheld,
                    census.opponents_live_try - opponents,
                    definition.display()
                );
            }
            Err(_) => census.unread += 1,
        }
    }
    println!("{census:#?}");
}
