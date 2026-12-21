//! [`MoveCatalogStep`]: the barrier a fight's characters wait at for their move catalogs, and
//! for their rehearsals.

use std::sync::Arc;

use mugen_characters::MoveCatalog;

use super::{JobTag, LoadError, LoadedCharacter, MoveCatalogDesk, RehearsalKey};

/// What a character still waits for.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Waiting {
    /// Its catalog, asked of the desk with this tag, for a game this wide.
    Catalog {
        tag: JobTag,
        game_width: u32,
    },
    /// Its catalog is in, and its rehearsal isn't asked for yet: another of these characters,
    /// which is the same character, is being rehearsed, and this one takes what is kept of
    /// that.
    Rehearsal {
        key: RehearsalKey,
    },
    /// What its rehearsal measures, asked of the desk with this tag.
    Measurements {
        tag: JobTag,
        key: RehearsalKey,
    },
    Nothing,
}

/// Asks for the catalog of each character that was read, puts each into its character as it
/// comes back, and then asks for the rehearsal of each character that wasn't rehearsed in
/// this run, and puts what it measured into the catalog. All of it is worked out on the
/// host's background workers, several characters side by side where it has several; none of
/// it on the game's thread, so a fight that is being played while characters are read, as
/// survival's is, keeps its frames. Whoever loads characters holds them here until all of it
/// is done, so a fight never starts with a computer player that knows less of a character on
/// one run than on another.
///
/// Which worker finishes first changes nothing: each result is put into its own character,
/// and a character is rehearsed once however many of these are the same one.
///
/// A rehearsal that isn't over puts nothing into a catalog: left before it ends, the fight
/// isn't started at all, and a host that says it doesn't rehearse starts every fight on what
/// the characters' files say.
#[derive(Default)]
pub struct MoveCatalogStep {
    /// One for each character, in their order.
    waiting: Option<Vec<Waiting>>,
}

impl MoveCatalogStep {
    /// Moves it on for `characters`, the same ones in the same order each time. True once
    /// every catalog is in its character, rehearsed. The error says why that will never be:
    /// the host can't work in the background, or a worker failed.
    pub fn poll<'a>(
        &mut self,
        characters: impl Iterator<Item = &'a mut LoadedCharacter>,
        desk: &mut MoveCatalogDesk,
    ) -> Result<bool, LoadError> {
        let mut characters: Vec<&mut LoadedCharacter> = characters.collect();
        let waiting = self.waiting.get_or_insert_with(|| {
            let inputs = characters.iter_mut().map(|character| character.moves_input.take());
            inputs
                .map(|input| match input {
                    Some(input) => Waiting::Catalog {
                        game_width: input.game_width,
                        tag: desk.ask_for_catalog(input),
                    },
                    None => Waiting::Nothing,
                })
                .collect()
        });
        for (index, character) in characters.iter_mut().enumerate() {
            if let Waiting::Catalog { tag, game_width } = waiting[index] {
                let Some(catalog) = desk.take_catalog(tag)? else {
                    continue;
                };
                let key = RehearsalKey {
                    definition: character.file_paths.first().cloned().unwrap_or_default(),
                    digest: catalog.digest(),
                    game_width,
                };
                *moves_of(character) = catalog;
                waiting[index] = if desk.rehearsed.rehearses() {
                    Waiting::Rehearsal { key }
                } else {
                    Waiting::Nothing
                };
            }
            if let Waiting::Rehearsal { key } = &waiting[index] {
                if let Some(kept) = desk.rehearsed.of(key) {
                    moves_of(character).clone_from(kept);
                    desk.counters.rehearsals_kept += 1;
                    waiting[index] = Waiting::Nothing;
                } else if !is_being_rehearsed(waiting, key) {
                    let key = key.clone();
                    let tag = desk.ask_for_rehearsal(Arc::clone(&character.data), key.game_width);
                    waiting[index] = Waiting::Measurements { tag, key };
                }
            }
            if let Waiting::Measurements { tag, key } = &waiting[index] {
                let Some(rehearsed) = desk.take_rehearsed(*tag)? else {
                    continue;
                };
                // The worker that rehearsed the character let go of it before it answered.
                let moves = moves_of(character);
                moves.take_measurements(rehearsed.measurements);
                // The jump-ins and landings rehearsed after it are kept with the rest, so that a
                // character read again takes them too.
                moves.set_jump_ins(rehearsed.jump_ins);
                moves.set_landing(rehearsed.landing);
                desk.rehearsed.keep(key.clone(), moves.clone());
                waiting[index] = Waiting::Nothing;
            }
        }
        Ok(waiting.iter().all(|waiting| *waiting == Waiting::Nothing))
    }
}

/// Whether one of the characters waited for is being rehearsed that `key` tells too.
fn is_being_rehearsed(waiting: &[Waiting], key: &RehearsalKey) -> bool {
    waiting
        .iter()
        .any(|waiting| matches!(waiting, Waiting::Measurements { key: theirs, .. } if theirs == key))
}

/// The catalog of a character that was just read, to put into: nothing else holds the
/// character before its fight has it.
fn moves_of(character: &mut LoadedCharacter) -> &mut MoveCatalog {
    let data = Arc::get_mut(&mut character.data).expect("a character just read is held once");
    &mut data.moves
}
