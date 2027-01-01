//! [`PortraitLoader`]: the portraits of the select and versus screens, read a part
//! of each sprite file at a time while the screens run.
//!
//! The small portrait of every character is wanted from the start, and the large
//! ones only once a place needs them ([`NeededPortraits`]), as a cursor comes to the character:
//! then for every place the screen may need them in, so that the other player's cursor finds them
//! there. What a cursor is on comes first.
//! Which sprite each portrait is comes from the motif ([`PortraitSprites`]): only
//! those are read, never the rest of the file.
//! Whatever arrives goes out as an event; nothing here reaches the screens' state,
//! so how fast files come never changes what happens on them.
//!
//! A character the session's select cache holds has its select and versus portraits decoded
//! from the cache, within the same budget, and its sprite file isn't read for them.
//! The victory screen's portrait is always read from the sprite file.
//!
//! A select screen face and a versus portrait show the sprite the motif names for them, and
//! nothing when the character lacks it. The victory screen alone falls back, on `9000,1`.
//! Follows Ikemen-GO.
//!
//! A character past the grid's cells has no grid portrait to read; its large and victory
//! portraits are read as any other's, as arcade mode and random picks may choose it.

use std::sync::Arc;

use mugen_file_system::FileCache;
use mugen_screens::{
    CharacterReference, LargePortraitPlace, LargePortraitPlaces, PortraitSprites, SelectCache, SelectCell, SelectData,
    FALLBACK_VICTORY_PORTRAIT,
};
use mugen_sprites::{ReadSprite, Sprite, SpriteError, SpriteFileReader, SpriteId};

use super::cached_portrait_reader::CachedPortraitReader;
use super::needed_portraits::NeededPortraits;
use super::sprite_file_read::{
    advance_reader, give_what_is_next, let_go_when_finished, reads_in_flight, ReaderStep, DECODED_PIXELS_PER_FRAME,
};

/// How many characters' large portraits are kept. Besides the two cursors', going back to a
/// character just left shows it at once.
const LARGE_PORTRAITS_KEPT: usize = 4;

/// Which of a character's portraits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PortraitKind {
    /// The grid's, with the sprite it shows.
    Small(SpriteId),
    /// The large ones in these places, which all show the same sprite.
    Large(LargePortraitPlaces),
    /// The victory screen's: the sprite its motif names, else `9000,1`.
    Victory,
}

/// What happened to a portrait.
#[derive(Clone, PartialEq, Debug)]
pub enum PortraitChange {
    Loaded {
        character: CharacterReference,
        kind: PortraitKind,
        sprite: Sprite,
    },
    /// The portrait can't be shown, and no more is tried for it this session.
    /// A sprite file found nowhere was reported once already, with where it was
    /// looked for ([`SpriteError::FileMissing`]).
    Unavailable {
        character: CharacterReference,
        kind: PortraitKind,
        reason: SpriteError,
    },
    /// A character's large portraits were let go of, to keep few of them, but for those in the
    /// places `kept`, which are needed still.
    Dropped {
        character: CharacterReference,
        kept: LargePortraitPlaces,
    },
    /// The victory screen's portrait was let go of, as the screen ended.
    VictoryDropped { character: CharacterReference },
}

impl PortraitChange {
    /// Whose portrait it is.
    pub fn character(&self) -> CharacterReference {
        match *self {
            Self::Loaded { character, .. }
            | Self::Unavailable { character, .. }
            | Self::Dropped { character, .. }
            | Self::VictoryDropped { character } => character,
        }
    }
}

/// How far a portrait has got.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PortraitRead {
    NotWanted,
    Wanted,
    Done,
    /// The character lacks it, or it can't be read: it isn't tried again.
    Missing,
}

/// The sprites read of every character, from the motif.
struct ReadSprites {
    /// The grid's: wanted from the start, of each character with a cell. `None` when the grid
    /// shows none.
    small: Option<SpriteId>,
    /// The large portraits', by [`LargePortraitPlace::index`]: wanted while their place needs the
    /// character.
    large: [Option<SpriteId>; LargePortraitPlace::COUNT],
    /// Every one of them, each once.
    every: Vec<SpriteId>,
}

impl ReadSprites {
    /// A reader that remembers where each of them is when it passes it, so wanting one later
    /// costs no second walk.
    fn file_reader(&self) -> SpriteFileReader {
        SpriteFileReader::new(&self.every)
    }
}

/// Where a character's portraits come from. One for each character, made as the session
/// starts: its size costs nothing per frame, and boxing the reader would cost an allocation for
/// each character read from its file, the usual case.
#[allow(clippy::large_enum_variant)]
enum PortraitReader {
    /// Its sprite file, a part at a time.
    File(SpriteFileReader),
    /// The select cache.
    Cache(CachedPortraitReader),
}

impl PortraitReader {
    fn want(&mut self, id: SpriteId) {
        match self {
            Self::File(reader) => reader.want(id),
            Self::Cache(reader) => reader.want(id),
        }
    }

    fn want_no_sprite_but(&mut self, kept: Option<SpriteId>) {
        match self {
            Self::File(reader) => reader.want_no_sprite_but(kept),
            Self::Cache(reader) => reader.want_no_sprite_but(kept),
        }
    }

    /// Whether any sprite wanted isn't read yet.
    fn is_busy(&self) -> bool {
        match self {
            Self::File(reader) => reader.is_busy(),
            Self::Cache(reader) => reader.is_busy(),
        }
    }

    fn take_finished(&mut self) -> Option<ReadSprite> {
        match self {
            Self::File(reader) => reader.take_finished(),
            Self::Cache(reader) => reader.take_finished(),
        }
    }
}

/// The reads for one character.
struct CharacterPortraits {
    /// Where its sprite file may be, in the order to try.
    candidates: Vec<String>,
    /// Which of them is being read.
    candidate: usize,
    reader: PortraitReader,
    small: PortraitRead,
    /// By [`LargePortraitPlace::index`]. A sprite several places show is read once for those that
    /// want it.
    large: [PortraitRead; LargePortraitPlace::COUNT],
}

impl CharacterPortraits {
    /// Reads from `cached` when the select cache holds the character, else from its sprite file.
    /// A character without a cell, `in_grid` false, has no grid portrait to read.
    fn new(
        candidates: Vec<String>,
        sprites: &ReadSprites,
        cached: Option<CachedPortraitReader>,
        in_grid: bool,
    ) -> Self {
        let mut portraits = Self {
            candidates,
            candidate: 0,
            reader: match cached {
                Some(cached) => PortraitReader::Cache(cached),
                None => PortraitReader::File(sprites.file_reader()),
            },
            // A grid that shows no portrait, or no cell of the character, has none to read.
            small: match sprites.small {
                Some(_) if in_grid => PortraitRead::Wanted,
                _ => PortraitRead::Done,
            },
            large: [PortraitRead::NotWanted; LargePortraitPlace::COUNT],
        };
        portraits.want_again(sprites);
        portraits
    }

    fn path(&self) -> Option<&str> {
        self.candidates.get(self.candidate).map(String::as_str)
    }

    /// Whether it has something to go on with when no cursor is on it.
    fn needs_reading_for_the_grid(&self) -> bool {
        self.small == PortraitRead::Wanted
    }

    /// Asks its reader for every portrait wanted.
    fn want_again(&mut self, sprites: &ReadSprites) {
        if let (Some(sprite), PortraitRead::Wanted) = (sprites.small, self.small) {
            self.reader.want(sprite);
        }
        for (sprite, read) in sprites.large.iter().zip(self.large) {
            if let (&Some(sprite), PortraitRead::Wanted) = (sprite, read) {
                self.reader.want(sprite);
            }
        }
    }

    /// Wants the large portraits in `places` not read yet.
    fn want_large(&mut self, places: LargePortraitPlaces, sprites: &ReadSprites) {
        for place in places.iter().map(LargePortraitPlace::index) {
            if let (Some(sprite), PortraitRead::NotWanted) = (sprites.large[place], self.large[place]) {
                self.large[place] = PortraitRead::Wanted;
                self.reader.want(sprite);
            }
        }
    }

    /// Reads no large portrait, as no cursor is on it any more: those wanted are wanted again when
    /// one comes back. The grid's goes on.
    fn want_no_large(&mut self, sprites: &ReadSprites) {
        let for_the_grid = sprites.small.filter(|_| self.needs_reading_for_the_grid());
        self.reader.want_no_sprite_but(for_the_grid);
        for read in &mut self.large {
            if *read == PortraitRead::Wanted {
                *read = PortraitRead::NotWanted;
            }
        }
    }

    /// Starts on the next candidate path, wanting the same portraits.
    fn try_next_candidate(&mut self, sprites: &ReadSprites) {
        self.candidate += 1;
        self.reader = PortraitReader::File(sprites.file_reader());
        self.want_again(sprites);
    }

    /// Fetches what the reader needs and gives it the bytes that have arrived, as
    /// long as it needs more and they are there. From the select cache, decodes up to `budget`
    /// pixels of what is wanted.
    fn advance(&mut self, files: &mut FileCache, reads_in_flight: usize, sprites: &ReadSprites, budget: u32) {
        if let PortraitReader::Cache(cached) = &mut self.reader {
            cached.decode_wanted(budget);
            if !cached.is_damaged() {
                return;
            }
            // A damaged cache doesn't make a whole file's portrait unavailable: the character's
            // own file is read for every portrait not shown yet.
            self.reader = PortraitReader::File(sprites.file_reader());
            self.want_again(sprites);
        }
        while let Some(path) = self.candidates.get(self.candidate) {
            let PortraitReader::File(reader) = &mut self.reader else {
                return;
            };
            let step = advance_reader(reader, path, files, reads_in_flight);
            match step {
                ReaderStep::Moved => {}
                ReaderStep::Waiting | ReaderStep::Idle => return,
                ReaderStep::Missing => self.try_next_candidate(sprites),
            }
        }
        // Every candidate is missing: said once, with every place looked in.
        files.report_left_out(&self.candidates, portraits_file);
        if let PortraitReader::File(reader) = &mut self.reader {
            reader.abandon(SpriteError::FileMissing);
        }
    }

    /// Whether the grid's portrait was waiting for `finished`, which is done now.
    fn take_waiting_small(&mut self, finished: SpriteId, sprites: &ReadSprites) -> bool {
        let waiting = sprites.small == Some(finished) && self.small == PortraitRead::Wanted;
        if waiting {
            self.small = PortraitRead::Done;
        }
        waiting
    }

    /// The places of the large portraits that were waiting for `finished`, done now. When it is
    /// `missing` and one waited, those are all the places that show it, and none asks again.
    fn take_waiting_large(&mut self, finished: SpriteId, missing: bool, sprites: &ReadSprites) -> LargePortraitPlaces {
        let shows = |place: &LargePortraitPlace| sprites.large[place.index()] == Some(finished);
        let waiting: LargePortraitPlaces = LargePortraitPlace::ALL
            .into_iter()
            .filter(shows)
            .filter(|place| self.large[place.index()] == PortraitRead::Wanted)
            .collect();
        let (done, read) = match missing && !waiting.is_empty() {
            true => (
                LargePortraitPlace::ALL.into_iter().filter(shows).collect(),
                PortraitRead::Missing,
            ),
            false => (waiting, PortraitRead::Done),
        };
        for place in done.iter() {
            self.large[place.index()] = read;
        }
        done
    }

    /// Whether any of its large portraits was handed on and not let go of since.
    fn holds_large(&self) -> bool {
        self.large.contains(&PortraitRead::Done)
    }

    /// Counts its large portraits in `places`, and no others, as handed on. Those being read, or
    /// missing, stay so.
    fn hold_large(&mut self, places: LargePortraitPlaces) {
        for place in LargePortraitPlace::ALL {
            let read = &mut self.large[place.index()];
            if matches!(read, PortraitRead::NotWanted | PortraitRead::Done) {
                *read = match places.contains(place) {
                    true => PortraitRead::Done,
                    false => PortraitRead::NotWanted,
                };
            }
        }
    }

    /// Forgets its large portraits but those in the places `kept`, to read them again when
    /// they are needed again. Says whether one had been handed on.
    fn drop_large_except(&mut self, kept: LargePortraitPlaces) -> bool {
        let mut dropped = false;
        for place in LargePortraitPlace::ALL {
            let read = &mut self.large[place.index()];
            if !kept.contains(place) && matches!(read, PortraitRead::Wanted | PortraitRead::Done) {
                dropped |= *read == PortraitRead::Done;
                *read = PortraitRead::NotWanted;
            }
        }
        dropped
    }
}

/// What became of portrait `kind` of `character`.
fn portrait_change(
    character: CharacterReference,
    kind: PortraitKind,
    result: Result<Sprite, SpriteError>,
) -> PortraitChange {
    match result {
        Ok(sprite) => PortraitChange::Loaded {
            character,
            kind,
            sprite,
        },
        Err(error) => PortraitChange::Unavailable {
            character,
            kind,
            reason: error,
        },
    }
}

/// What a character's sprite file is called when its portraits find it nowhere.
fn portraits_file() -> String {
    "a character's sprite file, read for its portraits".to_string()
}

/// The victory screen's portrait, read on its own.
struct VictoryPortrait {
    character: CharacterReference,
    candidates: Vec<String>,
    candidate: usize,
    /// Reads the motif's sprite, then [`FALLBACK_VICTORY_PORTRAIT`] if the character lacks it.
    reader: SpriteFileReader,
    wanted: SpriteId,
    done: bool,
}

impl VictoryPortrait {
    fn new(character: CharacterReference, candidates: Vec<String>, wanted: SpriteId) -> Self {
        Self {
            character,
            candidates,
            candidate: 0,
            reader: Self::reader(wanted),
            wanted,
            done: false,
        }
    }

    fn reader(wanted: SpriteId) -> SpriteFileReader {
        let mut reader = SpriteFileReader::new(&[wanted, FALLBACK_VICTORY_PORTRAIT]);
        reader.want(wanted);
        reader
    }

    /// Reads on, and gives the portrait once read: the wanted sprite, else the fallback.
    fn advance(&mut self, files: &mut FileCache, reads_in_flight: usize) -> Option<Result<Sprite, SpriteError>> {
        while let Some(path) = self.candidates.get(self.candidate) {
            let step = give_what_is_next(&mut self.reader, path, files, reads_in_flight);
            if step == ReaderStep::Missing {
                self.candidate += 1;
                self.reader = Self::reader(self.wanted);
                continue;
            }
            // The fallback is wanted before the file's bytes are let go of: a server that ignores
            // ranges would send them all again.
            let read = Self::take_read_or_fall_back(&mut self.reader);
            if step == ReaderStep::Moved {
                let_go_when_finished(&self.reader, path, files);
            }
            return read;
        }
        files.report_left_out(&self.candidates, portraits_file);
        Some(Err(SpriteError::FileMissing))
    }

    fn take_read_or_fall_back(reader: &mut SpriteFileReader) -> Option<Result<Sprite, SpriteError>> {
        let read = reader.take_finished()?;
        if read.result.is_err() && read.id != FALLBACK_VICTORY_PORTRAIT {
            reader.want(FALLBACK_VICTORY_PORTRAIT);
            return None;
        }
        Some(read.result)
    }

    fn path(&self) -> Option<&str> {
        self.candidates.get(self.candidate).map(String::as_str)
    }
}

/// Reads the portraits of a session.
pub struct PortraitLoader {
    sprites: ReadSprites,
    characters: Vec<CharacterPortraits>,
    /// The characters whose large portraits are held, oldest first.
    large_kept: Vec<CharacterReference>,
    /// The needs every other large portrait was let go of for, in the last poll. While they stay
    /// the same no other can have come, as only those needed are read then.
    only_kept_for: Option<NeededPortraits>,
    /// The sprite the victory screen shows, from its motif.
    victory_sprite: Option<SpriteId>,
    victory: Option<VictoryPortrait>,
    /// Where each character's sprite file may be.
    candidates: Vec<Vec<String>>,
}

impl PortraitLoader {
    /// Reads `data`'s portraits: the sprites `sprites` says the motif's portraits show. Those of
    /// a character `select_cache` holds are decoded from it.
    pub fn new(data: &SelectData, sprites: &PortraitSprites, select_cache: Option<&Arc<SelectCache>>) -> Self {
        let candidates: Vec<Vec<String>> = data
            .characters
            .iter()
            .map(|character| character.sprite_candidates())
            .collect();
        let read = ReadSprites {
            small: sprites.grid,
            large: LargePortraitPlace::ALL.map(|place| sprites.large_in(place)),
            every: sprites.read_before_a_fight(),
        };
        let cached = |definition_path: &str| {
            let cache = select_cache?;
            let character = cache.character(definition_path)?;
            Some(CachedPortraitReader::new(cache.clone(), character.clone()))
        };
        // Characters past the grid's cells have none.
        let mut in_grid = vec![false; data.characters.len()];
        for (_, cell) in data.cells() {
            if let SelectCell::Character(character) = cell {
                in_grid[character.0] = true;
            }
        }
        Self {
            characters: candidates
                .iter()
                .zip(&data.characters)
                .zip(in_grid)
                .map(|((candidates, character), in_grid)| {
                    CharacterPortraits::new(candidates.clone(), &read, cached(&character.definition_path), in_grid)
                })
                .collect(),
            sprites: read,
            large_kept: Vec::new(),
            only_kept_for: None,
            victory_sprite: sprites.victory,
            victory: None,
            candidates,
        }
    }

    /// Moves reads on: that of the victory screen's portrait of `winner`, those of the characters
    /// `needed`, then the grid's. What nobody reads any more is let go of before anything is asked
    /// for, as both may be of one file.
    pub fn poll(
        &mut self,
        files: &mut FileCache,
        needed: &NeededPortraits,
        winner: Option<CharacterReference>,
        changes: &mut Vec<PortraitChange>,
    ) {
        self.let_go_of_victory_but(winner, files, changes);
        self.let_go_of_reads_left(needed, files);
        self.read_victory(files, winner, changes);
        self.read_needed(files, needed, changes);
    }

    /// Lets go of the victory screen's portrait when it isn't `winner`'s.
    fn let_go_of_victory_but(
        &mut self,
        winner: Option<CharacterReference>,
        files: &mut FileCache,
        changes: &mut Vec<PortraitChange>,
    ) {
        let Some(victory) = self.victory.take_if(|victory| Some(victory.character) != winner) else {
            return;
        };
        if victory.done {
            changes.push(PortraitChange::VictoryDropped {
                character: victory.character,
            });
        } else if let Some(path) = victory.path() {
            files.abandon_range(path);
        }
    }

    /// Stops reading the large portraits of characters no cursor is on any more, so that each that
    /// arrives is needed. What was fetched and decoded for them goes: it needn't wait for a cursor
    /// to come back. Only once, as another reader may be going through the same file.
    fn let_go_of_reads_left(&mut self, needed: &NeededPortraits, files: &mut FileCache) {
        for (index, portraits) in self.characters.iter_mut().enumerate() {
            let for_the_grid = portraits.needs_reading_for_the_grid();
            let for_a_cursor = portraits.large.contains(&PortraitRead::Wanted);
            let left = portraits.reader.is_busy()
                && (for_a_cursor || !for_the_grid)
                && needed.places_of(CharacterReference(index)).is_empty();
            if !left {
                continue;
            }
            portraits.want_no_large(&self.sprites);
            // The grid's read goes on in the same file.
            if let (false, Some(path)) = (for_the_grid, portraits.path()) {
                files.abandon_range(path);
            }
        }
    }

    /// Reads the victory screen's portrait of `winner`.
    fn read_victory(
        &mut self,
        files: &mut FileCache,
        winner: Option<CharacterReference>,
        changes: &mut Vec<PortraitChange>,
    ) {
        if let (None, Some(character), Some(sprite)) = (&self.victory, winner, self.victory_sprite) {
            let candidates = self.candidates[character.0].clone();
            self.victory = Some(VictoryPortrait::new(character, candidates, sprite));
        }
        let Some(victory) = &mut self.victory else { return };
        if victory.done {
            return;
        }
        if let Some(result) = victory.advance(files, reads_in_flight(files)) {
            victory.done = true;
            changes.push(portrait_change(victory.character, PortraitKind::Victory, result));
        }
    }

    /// Reads the portraits of the characters `needed`, then the grid's.
    fn read_needed(&mut self, files: &mut FileCache, needed: &NeededPortraits, changes: &mut Vec<PortraitChange>) {
        if needed.no_others && self.only_kept_for != Some(*needed) {
            self.drop_all_but(needed, changes);
        }
        self.only_kept_for = needed.no_others.then_some(*needed);
        let reads_in_flight = reads_in_flight(files);
        let mut budget = DECODED_PIXELS_PER_FRAME;
        for character in needed.each_character() {
            self.characters[character.0].want_large(needed.places_to_read(character), &self.sprites);
            self.advance(character, files, reads_in_flight, needed, &mut budget, changes);
        }
        for index in 0..self.characters.len() {
            let character = CharacterReference(index);
            let needed_now = !needed.places_of(character).is_empty();
            if !needed_now && self.characters[index].needs_reading_for_the_grid() && budget > 0 {
                self.advance(character, files, reads_in_flight, needed, &mut budget, changes);
            }
        }
    }

    /// The host holds `character`'s large portraits in `places`, and in no others.
    pub fn large_portraits_held(&mut self, character: CharacterReference, places: LargePortraitPlaces) {
        self.characters[character.0].hold_large(places);
    }

    /// Lets go of every large portrait `needed` doesn't have.
    fn drop_all_but(&mut self, needed: &NeededPortraits, changes: &mut Vec<PortraitChange>) {
        for (index, portraits) in self.characters.iter_mut().enumerate() {
            let character = CharacterReference(index);
            let kept = needed.places_of(character);
            if portraits.drop_large_except(kept) {
                changes.push(PortraitChange::Dropped { character, kept });
            }
        }
        let characters = &self.characters;
        self.large_kept
            .retain(|character| characters[character.0].holds_large());
    }

    fn advance(
        &mut self,
        character: CharacterReference,
        files: &mut FileCache,
        reads_in_flight: usize,
        needed: &NeededPortraits,
        budget: &mut u32,
        changes: &mut Vec<PortraitChange>,
    ) {
        if *budget > 0 {
            self.characters[character.0].advance(files, reads_in_flight, &self.sprites, *budget);
        }
        while let Some(finished) = self.characters[character.0].reader.take_finished() {
            self.finish(character, finished, needed, budget, changes);
        }
    }

    fn finish(
        &mut self,
        character: CharacterReference,
        finished: ReadSprite,
        needed: &NeededPortraits,
        budget: &mut u32,
        changes: &mut Vec<PortraitChange>,
    ) {
        let result = finished.result;
        let portraits = &mut self.characters[character.0];
        let small = portraits.take_waiting_small(finished.id, &self.sprites);
        let large = portraits.take_waiting_large(finished.id, result.is_err(), &self.sprites);
        if let Ok(sprite) = &result {
            *budget = budget.saturating_sub(sprite.size.width.saturating_mul(sprite.size.height));
        }
        let small = small.then_some(PortraitKind::Small(finished.id));
        match (small, large.is_empty()) {
            // A sprite both the grid and a face show goes to each.
            (Some(small), false) => {
                changes.push(portrait_change(character, small, result.clone()));
                self.hand_on_large(character, large, result, needed, changes);
            }
            (Some(small), true) => changes.push(portrait_change(character, small, result)),
            (None, false) => self.hand_on_large(character, large, result, needed, changes),
            (None, true) => {}
        }
    }

    /// Hands on the large portrait in `places`, with room made for it when it shows.
    fn hand_on_large(
        &mut self,
        character: CharacterReference,
        places: LargePortraitPlaces,
        result: Result<Sprite, SpriteError>,
        needed: &NeededPortraits,
        changes: &mut Vec<PortraitChange>,
    ) {
        if result.is_ok() {
            self.keep_large(character, needed, changes);
        }
        changes.push(portrait_change(character, PortraitKind::Large(places), result));
    }

    /// Makes room for one more character's large portraits: the oldest not needed goes. There is one,
    /// as only portraits needed arrive, and there are no more places than characters kept.
    fn keep_large(
        &mut self,
        character: CharacterReference,
        needed: &NeededPortraits,
        changes: &mut Vec<PortraitChange>,
    ) {
        if self.large_kept.contains(&character) {
            return;
        }
        if self.large_kept.len() >= LARGE_PORTRAITS_KEPT {
            let oldest = self
                .large_kept
                .iter()
                .position(|&kept| needed.places_of(kept).is_empty());
            if let Some(oldest) = oldest {
                let dropped = self.large_kept.remove(oldest);
                self.characters[dropped.0].drop_large_except(LargePortraitPlaces::NONE);
                changes.push(PortraitChange::Dropped {
                    character: dropped,
                    kept: LargePortraitPlaces::NONE,
                });
            }
        }
        self.large_kept.push(character);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use mugen_file_system::{FileAnswer, FileRequest, RangeBytes};
    use mugen_screens::{
        CharacterLine, SelectCharacter, SelectFile, SelectFileEntry, SelectStage, DEFAULT_ORDER, LARGE_PORTRAIT,
        SMALL_PORTRAIT,
    };
    use mugen_text::SourceLocation;

    use super::*;
    use crate::tests::sprite_file_of_widths;

    const ONE: CharacterReference = CharacterReference(0);
    const THIRD_PORTRAIT: SpriteId = SpriteId::new(9000, 2);
    /// The widths the character's sprites are told apart by.
    const SMALL_WIDTH: u32 = 1;
    const LARGE_WIDTH: u32 = 2;
    const THIRD_WIDTH: u32 = 3;
    /// Enough frames for every read to finish.
    const FRAMES: usize = 20;

    /// The width the characters' portraits were made for.
    const LOCAL_WIDTH: u32 = 320;

    /// What the select screen needs with the players' cursors on `shown`: each player's own face
    /// and side of the versus screen.
    fn under_cursors(shown: [Option<CharacterReference>; 2]) -> NeededPortraits {
        let mut needed = NeededPortraits::default();
        for (player, character) in shown.into_iter().enumerate() {
            needed = needed
                .with(LargePortraitPlace::Face(player), character)
                .with(LargePortraitPlace::Versus(player), character);
        }
        needed
    }

    /// The large portraits in `places`.
    fn large_in<const PLACES: usize>(places: [LargePortraitPlace; PLACES]) -> PortraitKind {
        PortraitKind::Large(places.into_iter().collect())
    }

    /// Those of player `player`: their face, and their side of the versus screen.
    fn large_of(player: usize) -> PortraitKind {
        large_in([LargePortraitPlace::Face(player), LargePortraitPlace::Versus(player)])
    }

    /// A grid of one row of `columns` cells, with a line for each of `names`, each fought on one
    /// stage: those past the grid have no cell. Built field by field, as reading `select.def`
    /// and the characters' files isn't under test here.
    fn select_data(names: &[String], columns: usize) -> SelectData {
        let entries = names
            .iter()
            .zip(1..)
            .map(|(name, line)| {
                SelectFileEntry::Character(CharacterLine {
                    definition_path: format!("chars/{name}/{name}.def"),
                    written_as_folder: false,
                    stage: Some("stages/a.def".to_string()),
                    includes_stage: true,
                    music: None,
                    order: DEFAULT_ORDER,
                    location: SourceLocation { line },
                })
            })
            .collect();
        let file = SelectFile {
            entries,
            ..SelectFile::default()
        };
        let characters = names
            .iter()
            .map(|name| {
                Some(SelectCharacter {
                    definition_path: format!("chars/{name}/{name}.def"),
                    sprite_file: format!("{name}.sff"),
                    name: name.clone(),
                    local_width: LOCAL_WIDTH,
                    palette_keymap: Default::default(),
                    palettes: 1,
                    default_palettes: vec![0],
                    intro_storyboard: None,
                    ending_storyboard: None,
                })
            })
            .collect();
        let stage = SelectStage {
            definition_path: "stages/a.def".to_string(),
            name: "A".to_string(),
        };
        SelectData::new(1, columns, &file, characters, Vec::new(), Vec::new(), stage)
    }

    /// One character, `chars/one/one.def`, in the grid's one cell.
    fn data() -> SelectData {
        select_data(&["one".to_string()], 1)
    }

    /// The character's file: `9000,0`, `9000,1` and `9000,2`, or those of `sprites`.
    fn sprite_file(sprites: &[(SpriteId, u32)]) -> Vec<u8> {
        let sprites: Vec<_> = sprites.iter().map(|&(id, width)| (id, width as u8)).collect();
        sprite_file_of_widths(&sprites)
    }

    fn every_portrait() -> Vec<u8> {
        sprite_file(&[
            (SMALL_PORTRAIT, SMALL_WIDTH),
            (LARGE_PORTRAIT, LARGE_WIDTH),
            (THIRD_PORTRAIT, THIRD_WIDTH),
        ])
    }

    /// Answers each read of the character's file with its bytes.
    fn serve(files: &mut FileCache, file: &[u8]) {
        for request in files.take_requests() {
            let range = request.range.expect("sprite files are read in parts");
            let start = (range.start as usize).min(file.len());
            let end = (range.end() as usize).min(file.len());
            let answer = FileAnswer::FoundRange(RangeBytes {
                start: range.start,
                bytes: file[start..end].into(),
                file_length: Some(file.len() as u64),
            });
            files.complete(request, answer);
        }
    }

    /// Every change of `FRAMES` frames with the first cursor on `shown`, as `(kind, width)`
    /// for each portrait loaded.
    fn loaded(sprites: PortraitSprites, file: &[u8], shown: Option<CharacterReference>) -> Vec<(PortraitKind, u32)> {
        let mut loader = PortraitLoader::new(&data(), &sprites, None);
        let mut files = FileCache::new();
        let mut changes = Vec::new();
        for _ in 0..FRAMES {
            loader.poll(&mut files, &under_cursors([shown, None]), shown, &mut changes);
            serve(&mut files, file);
        }
        changes
            .into_iter()
            .map(|change| match change {
                PortraitChange::Loaded { kind, sprite, .. } => (kind, sprite.size.width),
                other => panic!("only portraits arrive: {other:?}"),
            })
            .collect()
    }

    /// What became of each portrait over `FRAMES` frames with the first cursor on `shown`: its
    /// width when it loaded, or why it is unavailable.
    fn outcomes(
        sprites: PortraitSprites,
        file: &[u8],
        shown: Option<CharacterReference>,
    ) -> Vec<(PortraitKind, Result<u32, SpriteError>)> {
        let mut loader = PortraitLoader::new(&data(), &sprites, None);
        let mut files = FileCache::new();
        let mut changes = Vec::new();
        for _ in 0..FRAMES {
            loader.poll(&mut files, &under_cursors([shown, None]), shown, &mut changes);
            serve(&mut files, file);
        }
        changes.into_iter().map(outcome).collect()
    }

    /// What `change` says of a portrait: its width when it loaded, or why it is unavailable.
    fn outcome(change: PortraitChange) -> (PortraitKind, Result<u32, SpriteError>) {
        match change {
            PortraitChange::Loaded { kind, sprite, .. } => (kind, Ok(sprite.size.width)),
            PortraitChange::Unavailable { kind, reason, .. } => (kind, Err(reason)),
            other => panic!("only portraits arrive: {other:?}"),
        }
    }

    /// The motif's faces and versus portraits all showing `sprite`.
    fn large_portraits_showing(sprite: SpriteId) -> PortraitSprites {
        PortraitSprites {
            faces: [Some(sprite); 2],
            versus: [Some(sprite); 2],
            ..PortraitSprites::default()
        }
    }

    #[test]
    fn a_sprite_file_found_nowhere_is_one_warning_over_two_sessions() {
        let mut files = FileCache::new();
        let mut reported = Vec::new();
        for _session in 0..2 {
            let mut loader = PortraitLoader::new(&data(), &PortraitSprites::default(), None);
            let mut changes = Vec::new();
            for _ in 0..FRAMES {
                loader.poll(&mut files, &under_cursors([Some(ONE), None]), Some(ONE), &mut changes);
                for request in files.take_requests() {
                    files.complete(request, FileAnswer::NotFound);
                }
            }
            assert!(!changes.is_empty());
            assert!(
                changes.iter().all(|change| matches!(
                    change,
                    PortraitChange::Unavailable {
                        reason: SpriteError::FileMissing,
                        ..
                    }
                )),
                "the portraits tell the file is missing, not that it is broken: {changes:?}"
            );
            reported.extend(files.take_missing_files());
            // A session ends: what was read in parts goes.
            files.forget_ranges();
        }
        assert_eq!(reported.len(), 1, "{reported:?}");
        assert!(reported[0].to_string().contains("chars/one/one.sff"), "{}", reported[0]);
    }

    /// A select cache holding the character, with the portraits of `file`, for a motif that names
    /// no sprites.
    fn select_cache_of(file: &[u8]) -> Arc<SelectCache> {
        select_cache_for(&PortraitSprites::default(), file)
    }

    /// [`select_cache_of`], for a motif whose portraits show `named`.
    fn select_cache_for(named: &PortraitSprites, file: &[u8]) -> Arc<SelectCache> {
        Arc::new(SelectCache::from_bytes(select_cache_bytes(named, file).into()).unwrap())
    }

    /// The bytes of [`select_cache_for`].
    fn select_cache_bytes(named: &PortraitSprites, file: &[u8]) -> Vec<u8> {
        let file = mugen_sprites::SpriteFile::parse(file.into()).unwrap();
        let named = named.read_before_a_fight();
        let decoded: Vec<(SpriteId, Sprite)> = named
            .iter()
            .copied()
            .filter(|&id| file.contains(id))
            .map(|id| (id, file.decode(id).unwrap()))
            .collect();
        let portraits: Vec<mugen_screens::CachedPortrait<'_>> = decoded
            .iter()
            .map(|(id, sprite)| mugen_screens::CachedPortrait { id: *id, sprite })
            .collect();
        let mut writer = mugen_screens::SelectCacheWriter::new(b"", mugen_text::NO_LANGUAGE, &named);
        writer.add(&data().characters[0], &portraits).unwrap();
        writer.into_bytes().unwrap()
    }

    /// Every change of `FRAMES` frames with the first cursor on the character, read from
    /// `cache`; no file is asked for.
    fn changes_from(cache: &Arc<SelectCache>) -> Vec<PortraitChange> {
        changes_from_showing(cache, PortraitSprites::default())
    }

    /// [`changes_from`], with the motif's portraits showing `sprites`.
    fn changes_from_showing(cache: &Arc<SelectCache>, sprites: PortraitSprites) -> Vec<PortraitChange> {
        let mut loader = PortraitLoader::new(&data(), &sprites, Some(cache));
        let mut files = FileCache::new();
        let mut changes = Vec::new();
        for _ in 0..FRAMES {
            loader.poll(&mut files, &under_cursors([Some(ONE), None]), None, &mut changes);
            assert!(files.take_requests().is_empty(), "nothing is fetched");
        }
        changes
    }

    #[test]
    fn a_character_the_select_cache_holds_shows_its_portraits_from_it() {
        let widths: Vec<(PortraitKind, u32)> = changes_from(&select_cache_of(&every_portrait()))
            .into_iter()
            .map(|change| match change {
                PortraitChange::Loaded { kind, sprite, .. } => (kind, sprite.size.width),
                other => panic!("only portraits arrive: {other:?}"),
            })
            .collect();
        assert_eq!(
            widths,
            [
                (PortraitKind::Small(SMALL_PORTRAIT), SMALL_WIDTH),
                (large_of(0), LARGE_WIDTH)
            ]
        );
        // One without 9000,1 shows the sprite the motif names for its face all the same.
        let without_large = sprite_file(&[(SMALL_PORTRAIT, SMALL_WIDTH), (THIRD_PORTRAIT, THIRD_WIDTH)]);
        let changes = changes_from_showing(
            &select_cache_of(&without_large),
            large_portraits_showing(SMALL_PORTRAIT),
        );
        assert_eq!(
            changes.into_iter().map(outcome).collect::<Vec<_>>(),
            [
                (PortraitKind::Small(SMALL_PORTRAIT), Ok(SMALL_WIDTH)),
                (large_of(0), Ok(SMALL_WIDTH)),
            ]
        );
    }

    /// Follows Ikemen-GO: a portrait shows the sprite named whatever its number, and nothing of a
    /// character without it, which has another where the portrait would fall back on one.
    #[test]
    fn a_face_naming_9000_2_shows_it_or_nothing_from_the_file_and_from_the_cache() {
        let named = large_portraits_showing(THIRD_PORTRAIT);
        let without_third = sprite_file(&[(SMALL_PORTRAIT, SMALL_WIDTH), (LARGE_PORTRAIT, LARGE_WIDTH)]);
        for (file, large) in [
            (every_portrait(), (large_of(0), Ok(THIRD_WIDTH))),
            // Every place that shows it lacks it, whoever's cursor asked.
            (
                without_third,
                (
                    large_in(LargePortraitPlace::ALL),
                    Err(SpriteError::MissingSprite(THIRD_PORTRAIT)),
                ),
            ),
        ] {
            let expected = [(PortraitKind::Small(SMALL_PORTRAIT), Ok(SMALL_WIDTH)), large];
            let sorted = |mut outcomes: Vec<(PortraitKind, Result<u32, SpriteError>)>| {
                outcomes.sort_by_key(|(kind, _)| matches!(kind, PortraitKind::Large(_)));
                outcomes
            };
            assert_eq!(sorted(outcomes(named, &file, Some(ONE))), expected);
            let cached = changes_from_showing(&select_cache_for(&named, &file), named);
            assert_eq!(
                sorted(cached.into_iter().map(outcome).collect()),
                expected,
                "from the cache"
            );
        }
    }

    #[test]
    fn a_portrait_that_doesnt_decode_from_the_cache_is_read_from_the_file() {
        let file = every_portrait();
        let mut bytes = select_cache_bytes(&PortraitSprites::default(), &file);
        // A byte of the first portrait's compressed pixels, in the cache's own sprite file.
        let pixels = bytes.windows(4).position(|window| window == b"IDAT").unwrap() + 4;
        bytes[pixels] ^= 0xFF;
        let cache = Arc::new(SelectCache::from_bytes(bytes.into()).unwrap());
        let mut loader = PortraitLoader::new(&data(), &PortraitSprites::default(), Some(&cache));
        let mut files = FileCache::new();
        let mut changes = Vec::new();
        for _ in 0..FRAMES {
            loader.poll(&mut files, &under_cursors([Some(ONE), None]), None, &mut changes);
            serve(&mut files, &file);
        }
        let widths: Vec<(PortraitKind, u32)> = changes
            .into_iter()
            .map(|change| match change {
                PortraitChange::Loaded { kind, sprite, .. } => (kind, sprite.size.width),
                other => panic!("only portraits arrive: {other:?}"),
            })
            .collect();
        assert_eq!(
            widths,
            [
                (PortraitKind::Small(SMALL_PORTRAIT), SMALL_WIDTH),
                (large_of(0), LARGE_WIDTH)
            ]
        );
    }

    #[test]
    fn without_sprites_named_the_grid_reads_9000_0_and_a_cursor_9000_1() {
        let loaded = loaded(PortraitSprites::default(), &every_portrait(), Some(ONE));
        // In the order they are in the file.
        assert_eq!(
            loaded,
            [
                (PortraitKind::Small(SMALL_PORTRAIT), SMALL_WIDTH),
                (large_of(0), LARGE_WIDTH),
            ]
        );
    }

    #[test]
    fn each_portrait_reads_the_sprite_the_motif_names_and_no_other() {
        // The grid and the faces' sprites swapped, and the versus screen's as the grid's. The
        // file's 9000,2 is read for none of them.
        let sprites = PortraitSprites {
            grid: Some(LARGE_PORTRAIT),
            faces: [Some(SMALL_PORTRAIT); 2],
            versus: [Some(LARGE_PORTRAIT); 2],
            victory: None,
        };
        let mut loaded = loaded(sprites, &every_portrait(), Some(ONE));
        loaded.sort_by_key(|&(_, width)| width);
        assert_eq!(
            loaded,
            [
                (large_in([LargePortraitPlace::Face(0)]), SMALL_WIDTH),
                (PortraitKind::Small(LARGE_PORTRAIT), LARGE_WIDTH),
                (large_in([LargePortraitPlace::Versus(0)]), LARGE_WIDTH),
            ]
        );
    }

    #[test]
    fn no_cursor_on_a_character_reads_only_its_grid_portrait() {
        let sprites = PortraitSprites {
            grid: Some(LARGE_PORTRAIT),
            ..PortraitSprites::default()
        };
        let loaded = loaded(sprites, &every_portrait(), None);
        assert_eq!(loaded, [(PortraitKind::Small(LARGE_PORTRAIT), LARGE_WIDTH)]);
    }

    #[test]
    fn a_grid_showing_no_sprite_reads_nothing() {
        let sprites = PortraitSprites {
            grid: None,
            ..PortraitSprites::default()
        };
        let mut loader = PortraitLoader::new(&data(), &sprites, None);
        let mut files = FileCache::new();
        let mut changes = Vec::new();
        loader.poll(&mut files, &NeededPortraits::default(), None, &mut changes);
        assert!(files.take_requests().is_empty());
        assert!(changes.is_empty());
    }

    #[test]
    fn a_sprite_the_grid_and_a_face_both_show_is_read_once_for_both() {
        let sprites = PortraitSprites {
            faces: [Some(SMALL_PORTRAIT); 2],
            versus: [Some(SMALL_PORTRAIT); 2],
            ..PortraitSprites::default()
        };
        let loaded = loaded(sprites, &every_portrait(), Some(ONE));
        assert_eq!(
            loaded,
            [
                (PortraitKind::Small(SMALL_PORTRAIT), SMALL_WIDTH),
                (large_of(0), SMALL_WIDTH),
            ]
        );
    }

    #[test]
    fn the_victory_portrait_is_its_sprite_else_9000_1() {
        let victory = |wanted: SpriteId, file: &[u8]| {
            let sprites = PortraitSprites {
                grid: None,
                faces: [None; 2],
                versus: [None; 2],
                victory: Some(wanted),
            };
            loaded(sprites, file, Some(ONE))
        };
        assert_eq!(
            victory(THIRD_PORTRAIT, &every_portrait()),
            [(PortraitKind::Victory, THIRD_WIDTH)]
        );
        let without_third = sprite_file(&[(SMALL_PORTRAIT, SMALL_WIDTH), (LARGE_PORTRAIT, LARGE_WIDTH)]);
        assert_eq!(
            victory(THIRD_PORTRAIT, &without_third),
            [(PortraitKind::Victory, LARGE_WIDTH)]
        );
        // 9000,1 itself is read once, and arrives.
        assert_eq!(
            victory(LARGE_PORTRAIT, &every_portrait()),
            [(PortraitKind::Victory, LARGE_WIDTH)]
        );
    }

    /// A select screen of `count` characters, `chars/c<n>/c<n>.sff` each, whose portraits a
    /// cursor goes through, their reads answered `delay` frames after they are asked for.
    struct Visit {
        loader: PortraitLoader,
        files: FileCache,
        contents: HashMap<String, Vec<u8>>,
        delay: usize,
        /// A file whose answers stay on their way until let through.
        held_back: Option<&'static str>,
        /// Reads on their way, with the frames left before their answer.
        in_flight: Vec<(usize, FileRequest)>,
        changes: Vec<PortraitChange>,
    }

    impl Visit {
        /// `count` characters, each in a cell of one row.
        fn new(count: usize, sprites: PortraitSprites, file: Vec<u8>, delay: usize) -> Self {
            Self::with_columns(count, count, sprites, file, delay)
        }

        /// `count` characters, on a grid of one row of `columns` cells: those past it have none.
        fn with_columns(count: usize, columns: usize, sprites: PortraitSprites, file: Vec<u8>, delay: usize) -> Self {
            let names: Vec<String> = (0..count).map(|number| format!("c{number}")).collect();
            let contents = names
                .iter()
                .map(|name| (format!("chars/{name}/{name}.sff"), file.clone()))
                .collect();
            let data = select_data(&names, columns);
            Self {
                loader: PortraitLoader::new(&data, &sprites, None),
                files: FileCache::new(),
                contents,
                delay,
                held_back: None,
                in_flight: Vec::new(),
                changes: Vec::new(),
            }
        }

        /// `frames` frames with the first cursor on `shown`.
        fn frames(&mut self, shown: Option<CharacterReference>, frames: usize) {
            self.frames_with_cursors([shown, None], frames);
        }

        /// `frames` frames with the cursors on `shown`.
        fn frames_with_cursors(&mut self, shown: [Option<CharacterReference>; 2], frames: usize) {
            self.frames_needing(under_cursors(shown), frames);
        }

        /// `frames` frames with the screen needing `needed`.
        fn frames_needing(&mut self, needed: NeededPortraits, frames: usize) {
            self.frames_with_winner(needed, None, frames);
        }

        /// [`frames_needing`](Self::frames_needing), with the victory screen showing `winner`.
        fn frames_with_winner(&mut self, needed: NeededPortraits, winner: Option<CharacterReference>, frames: usize) {
            for _ in 0..frames {
                self.loader.poll(&mut self.files, &needed, winner, &mut self.changes);
                for request in self.files.take_requests() {
                    self.in_flight.push((self.delay, request));
                }
                let mut index = 0;
                while index < self.in_flight.len() {
                    let (frames_left, request) = &mut self.in_flight[index];
                    if *frames_left > 0 || self.held_back == Some(request.path.as_str()) {
                        *frames_left = frames_left.saturating_sub(1);
                        index += 1;
                        continue;
                    }
                    let (_, request) = self.in_flight.remove(index);
                    let range = request.range.expect("sprite files are read in parts");
                    let answer = match self.contents.get(&request.path) {
                        None => FileAnswer::NotFound,
                        Some(file) => {
                            let start = (range.start as usize).min(file.len());
                            let end = (range.end() as usize).min(file.len());
                            FileAnswer::FoundRange(RangeBytes {
                                start: range.start,
                                bytes: file[start..end].into(),
                                file_length: Some(file.len() as u64),
                            })
                        }
                    };
                    self.files.complete(request, answer);
                }
            }
        }

        /// How many times large portraits of `character` arrived, and were let go of.
        fn large_arrivals_and_drops(&self, character: CharacterReference) -> (usize, usize) {
            let arrivals = self.changes.iter().filter(|change| {
                matches!(change, PortraitChange::Loaded { character: of, kind: PortraitKind::Large(_), .. }
                    if *of == character)
            });
            let drops = self
                .changes
                .iter()
                .filter(|change| matches!(change, PortraitChange::Dropped { character: of, .. } if *of == character));
            (arrivals.count(), drops.count())
        }
    }

    /// Follows Ikemen-GO: a face and a versus portrait show the sprite the motif names or
    /// nothing, and the victory screen falls back on 9000,1.
    #[test]
    fn a_portrait_shows_the_sprite_named_and_only_the_victory_screen_falls_back_on_9000_1() {
        let missing = |sprite: SpriteId| Err(SpriteError::MissingSprite(sprite));
        let seen = |file: &[(SpriteId, u32)]| {
            let sprites = PortraitSprites {
                grid: None,
                victory: Some(THIRD_PORTRAIT),
                ..large_portraits_showing(SMALL_PORTRAIT)
            };
            let mut seen = outcomes(sprites, &sprite_file(file), Some(ONE));
            seen.sort_by_key(|(kind, _)| *kind == PortraitKind::Victory);
            seen
        };
        assert_eq!(
            seen(&[(SMALL_PORTRAIT, SMALL_WIDTH), (THIRD_PORTRAIT, THIRD_WIDTH)]),
            [(large_of(0), Ok(SMALL_WIDTH)), (PortraitKind::Victory, Ok(THIRD_WIDTH)),],
            "the sprites named, without 9000,1"
        );
        assert_eq!(
            seen(&[(LARGE_PORTRAIT, LARGE_WIDTH)]),
            [
                (large_in(LargePortraitPlace::ALL), missing(SMALL_PORTRAIT)),
                (PortraitKind::Victory, Ok(LARGE_WIDTH)),
            ],
            "9000,1 alone"
        );
        assert_eq!(
            seen(&[(SpriteId::new(0, 0), SMALL_WIDTH)]),
            [
                (large_in(LargePortraitPlace::ALL), missing(SMALL_PORTRAIT)),
                (PortraitKind::Victory, missing(LARGE_PORTRAIT)),
            ],
            "neither"
        );
    }

    #[test]
    fn a_character_visited_again_after_four_others_reads_its_large_portrait_again() {
        const CHARACTERS: usize = 6;
        let mut visit = Visit::new(CHARACTERS, PortraitSprites::default(), every_portrait(), 0);
        for number in 0..CHARACTERS {
            visit.frames(Some(CharacterReference(number)), FRAMES);
        }
        // Four kept: the fifth and sixth let go of the first two, oldest first.
        assert_eq!(visit.large_arrivals_and_drops(ONE), (1, 1));
        assert_eq!(visit.large_arrivals_and_drops(CharacterReference(1)), (1, 1));
        assert_eq!(visit.large_arrivals_and_drops(CharacterReference(2)), (1, 0));
        visit.frames(Some(ONE), FRAMES);
        assert_eq!(visit.large_arrivals_and_drops(ONE), (2, 1), "read again");
    }

    #[test]
    fn a_portrait_arriving_after_the_cursor_left_shows_once_it_comes_back() {
        const DELAY: usize = 3;
        let mut visit = Visit::new(2, PortraitSprites::default(), every_portrait(), DELAY);
        let second = CharacterReference(1);
        // Long enough for the walk to start, not for the large portrait to arrive.
        visit.frames(Some(ONE), DELAY);
        assert_eq!(visit.large_arrivals_and_drops(ONE), (0, 0));
        visit.frames(Some(second), FRAMES);
        assert_eq!(visit.large_arrivals_and_drops(second), (1, 0));
        visit.frames(Some(ONE), FRAMES);
        assert_eq!(visit.large_arrivals_and_drops(ONE), (1, 0));
        assert!(
            !visit
                .changes
                .iter()
                .any(|change| matches!(change, PortraitChange::Unavailable { .. })),
            "{:?}",
            visit.changes
        );
    }

    #[test]
    fn reads_left_when_the_cursor_moves_on_keep_no_bytes_or_pixels() {
        const DELAY: usize = 3;
        const CHARACTERS: usize = 6;
        let sprites = PortraitSprites {
            grid: None,
            ..PortraitSprites::default()
        };
        // Left at each point of the read: before its first answer, and between two.
        for stay in 1..3 * DELAY {
            let mut visit = Visit::new(CHARACTERS, sprites, every_portrait(), DELAY);
            for number in 0..CHARACTERS {
                visit.frames(Some(CharacterReference(number)), stay);
            }
            visit.frames(None, FRAMES);
            assert!(visit.in_flight.is_empty());
            assert_eq!(visit.files.held_bytes(), 0, "{stay} frames on each");
            for portraits in &visit.loader.characters {
                assert!(!portraits.reader.is_busy(), "{stay} frames on each");
            }
        }
    }

    /// Two characters of one sprite file, and the victory screen's portrait of one of them.
    #[test]
    fn letting_go_of_a_read_discards_nothing_the_next_one_of_the_same_file_asks_for() {
        const DELAY: usize = 3;
        let nobody = NeededPortraits::default();
        let second = CharacterReference(1);
        for from_victory in [true, false] {
            // Left at each point of the read, before it has finished.
            for stay in 1..4 * DELAY {
                let mut visit = Visit::new(2, PortraitSprites::default(), every_portrait(), DELAY);
                visit.loader.characters[1].candidates = visit.loader.characters[0].candidates.clone();
                visit.loader.victory_sprite = Some(LARGE_PORTRAIT);
                // The grid's have been read.
                visit.frames(None, 2 * FRAMES);
                visit.files = FileCache::recording();
                match from_victory {
                    true => visit.frames_with_winner(nobody, Some(ONE), stay),
                    false => visit.frames(Some(ONE), stay),
                }
                let on_its_way = visit.in_flight.first().and_then(|(_, request)| request.range);
                let asked_before = visit.files.history().len();
                visit.frames(Some(second), 2 * FRAMES);
                assert_eq!(visit.large_arrivals_and_drops(second), (1, 0));
                let asked_next = visit
                    .files
                    .history()
                    .get(asked_before)
                    .and_then(|request| request.range);
                if let (Some(on_its_way), Some(next)) = (on_its_way, asked_next) {
                    assert!(
                        !(on_its_way.start..on_its_way.end()).contains(&next.start),
                        "{next:?} was in {on_its_way:?}, {stay} frames in, from the victory screen: {from_victory}"
                    );
                }
            }
        }
    }

    #[test]
    fn both_cursors_on_a_character_show_its_large_portrait_once() {
        let mut visit = Visit::new(1, PortraitSprites::default(), every_portrait(), 1);
        visit.frames_with_cursors([Some(ONE), Some(ONE)], FRAMES);
        assert_eq!(visit.large_arrivals_and_drops(ONE), (1, 0));
    }

    #[test]
    fn the_victory_screen_reads_no_further_than_its_own_sprite() {
        const WIDTH: u32 = 200;
        const OTHER_SPRITES: u32 = 20;
        let mut sprites = vec![(THIRD_PORTRAIT, WIDTH)];
        sprites.extend((0..OTHER_SPRITES as _).map(|image| (SpriteId::new(1, image), WIDTH)));
        sprites.push((LARGE_PORTRAIT, WIDTH));
        let file = sprite_file(&sprites);
        let nothing_else = PortraitSprites {
            grid: None,
            victory: Some(THIRD_PORTRAIT),
            ..PortraitSprites::default()
        };
        let mut visit = Visit::new(1, nothing_else, file.clone(), 0);
        visit.files = FileCache::recording();
        visit.frames_with_winner(NeededPortraits::default(), Some(ONE), FRAMES);
        assert_eq!(visit.changes.len(), 1);
        let reached = visit
            .files
            .history()
            .iter()
            .filter_map(|request| Some(request.range?.end()))
            .max();
        assert!(
            reached.unwrap() < file.len() as u64 / 2,
            "{reached:?} of {}",
            file.len()
        );
    }

    /// Both players have picked a leader and are on a partner, as in Team Versus, when the file of
    /// a character passed over before answers with every portrait at once.
    #[test]
    fn a_character_passed_over_before_its_grid_portrait_came_makes_no_fifth_large_one() {
        use LargePortraitPlace::{Face, Versus};
        let passed_over = CharacterReference(4);
        let mut visit = Visit::new(5, PortraitSprites::default(), every_portrait(), 0);
        visit.held_back = Some("chars/c4/c4.sff");
        visit.frames(Some(passed_over), 1);
        let needed = [Face(0), Face(1), Versus(0), Versus(1)]
            .into_iter()
            .enumerate()
            .fold(NeededPortraits::default(), |needed, (index, place)| {
                needed.with(place, Some(CharacterReference(index)))
            });
        visit.frames_needing(needed, FRAMES);
        assert_eq!(visit.loader.large_kept.len(), LARGE_PORTRAITS_KEPT);
        visit.held_back = None;
        visit.frames_needing(needed, FRAMES);
        assert!(!visit.loader.characters[passed_over.0].needs_reading_for_the_grid());
        assert_eq!(visit.loader.large_kept.len(), LARGE_PORTRAITS_KEPT);
        assert_eq!(visit.large_arrivals_and_drops(passed_over), (0, 0));
    }

    /// Such a server answers each read with the whole file.
    #[test]
    fn the_victory_fallback_needs_no_second_download_from_a_server_that_ignores_ranges() {
        const WIDTH: u32 = 200;
        const OTHER_SPRITES: u32 = 20;
        let mut sprites: Vec<_> = (0..OTHER_SPRITES as _)
            .map(|image| (SpriteId::new(1, image), WIDTH))
            .collect();
        sprites.insert(0, (LARGE_PORTRAIT, LARGE_WIDTH));
        let file = sprite_file(&sprites);
        let named = PortraitSprites {
            grid: None,
            victory: Some(THIRD_PORTRAIT),
            ..PortraitSprites::default()
        };
        let mut loader = PortraitLoader::new(&data(), &named, None);
        let mut files = FileCache::new();
        let (mut changes, mut downloads) = (Vec::new(), 0);
        // A step of the read each frame.
        for _ in 0..2 * OTHER_SPRITES {
            loader.poll(&mut files, &NeededPortraits::default(), Some(ONE), &mut changes);
            for request in files.take_requests() {
                downloads += 1;
                let whole = RangeBytes {
                    start: 0,
                    bytes: file.as_slice().into(),
                    file_length: Some(file.len() as u64),
                };
                files.complete(request, FileAnswer::FoundRange(whole));
            }
        }
        assert!(files.host_ignores_ranges());
        let outcomes: Vec<_> = changes.into_iter().map(outcome).collect();
        assert_eq!(outcomes, [(PortraitKind::Victory, Ok(LARGE_WIDTH))]);
        assert_eq!(downloads, 1);
        assert_eq!(files.held_bytes(), 0);
    }

    #[test]
    fn a_character_past_the_grid_reads_no_grid_portrait_and_its_large_one_once_shown() {
        let past_the_grid = CharacterReference(1);
        let mut visit = Visit::with_columns(2, 1, PortraitSprites::default(), every_portrait(), 0);
        let portraits = |changes: &[PortraitChange]| -> Vec<(CharacterReference, PortraitKind)> {
            changes
                .iter()
                .map(|change| match change {
                    PortraitChange::Loaded { character, kind, .. } => (*character, *kind),
                    other => panic!("only portraits arrive: {other:?}"),
                })
                .collect()
        };
        visit.frames(None, FRAMES);
        assert_eq!(portraits(&visit.changes), [(ONE, PortraitKind::Small(SMALL_PORTRAIT))]);
        // An arcade opponent or a random pick from past the grid shows on the versus screen.
        visit.frames(Some(past_the_grid), FRAMES);
        assert_eq!(
            portraits(&visit.changes),
            [(ONE, PortraitKind::Small(SMALL_PORTRAIT)), (past_the_grid, large_of(0)),]
        );
    }
    /// The large portraits handed on and let go of, in order.
    fn large_changes(changes: &[PortraitChange]) -> Vec<(CharacterReference, &'static str, LargePortraitPlaces)> {
        changes
            .iter()
            .filter_map(|change| match change {
                PortraitChange::Loaded {
                    character,
                    kind: PortraitKind::Large(places),
                    ..
                } => Some((*character, "arrived in", *places)),
                PortraitChange::Dropped { character, kept } => Some((*character, "kept in", *kept)),
                _ => None,
            })
            .collect()
    }

    fn places<const PLACES: usize>(places: [LargePortraitPlace; PLACES]) -> LargePortraitPlaces {
        places.into_iter().collect()
    }

    #[test]
    fn with_no_other_place_named_a_cursor_reads_those_of_its_own_player_only() {
        use LargePortraitPlace::{Face, Versus};
        let mut visit = Visit::new(1, PortraitSprites::default(), every_portrait(), 0);
        visit.frames_with_cursors([Some(ONE), None], FRAMES);
        visit.frames_with_cursors([Some(ONE), Some(ONE)], FRAMES);
        assert_eq!(
            large_changes(&visit.changes),
            [
                (ONE, "arrived in", places([Face(0), Versus(0)])),
                (ONE, "arrived in", places([Face(1), Versus(1)])),
            ]
        );
    }

    #[test]
    fn a_character_a_cursor_comes_to_is_read_once_for_every_place_that_may_need_it() {
        use LargePortraitPlace::{Face, Versus};
        // The versus screen shows another sprite.
        let sprites = PortraitSprites {
            versus: [Some(THIRD_PORTRAIT); 2],
            ..PortraitSprites::default()
        };
        let second = CharacterReference(1);
        let mut visit = Visit::new(2, sprites, every_portrait(), 0);
        let on = |shown| under_cursors(shown).that_may_be_needed_in(places(LargePortraitPlace::ALL));
        visit.frames_needing(on([Some(ONE), None]), FRAMES);
        visit.frames_needing(on([None, Some(ONE)]), FRAMES);
        visit.frames_needing(on([Some(ONE), Some(ONE)]), FRAMES);
        let read = |character| {
            [
                (character, "arrived in", places([Face(0), Face(1)])),
                (character, "arrived in", places([Versus(0), Versus(1)])),
            ]
        };
        assert_eq!(large_changes(&visit.changes), read(ONE));
        // Once no place may change, the computer's is read for where it shows alone.
        visit.changes.clear();
        let picked = NeededPortraits::default()
            .with(Face(0), Some(ONE))
            .with(Versus(0), Some(ONE))
            .with(Versus(1), Some(second));
        visit.frames_needing(picked.with_no_others(true), FRAMES);
        assert_eq!(
            large_changes(&visit.changes),
            [
                (ONE, "kept in", places([Face(0), Versus(0)])),
                (second, "arrived in", places([Versus(1)])),
            ]
        );
    }

    #[test]
    fn once_no_others_are_needed_all_but_those_go_and_are_read_again_when_needed_again() {
        use LargePortraitPlace::{Face, Versus};
        let second = CharacterReference(1);
        let mut visit = Visit::new(2, PortraitSprites::default(), every_portrait(), 0);
        visit.frames(Some(second), FRAMES);
        visit.frames(Some(ONE), FRAMES);
        visit.changes.clear();
        // Its pick is final: what shows on the select screen stays.
        let final_pick = under_cursors([Some(ONE), None]).with_no_others(true);
        visit.frames_needing(final_pick, FRAMES);
        assert_eq!(large_changes(&visit.changes), [(second, "kept in", places([]))]);
        visit.changes.clear();
        // The versus screen has been drawn.
        let versus = NeededPortraits::default()
            .with(Versus(0), Some(ONE))
            .with_no_others(true);
        visit.frames_needing(versus, FRAMES);
        assert_eq!(large_changes(&visit.changes), [(ONE, "kept in", places([Versus(0)]))]);
        visit.changes.clear();
        // Back on the select screen.
        visit.frames(Some(ONE), FRAMES);
        visit.frames(Some(second), FRAMES);
        assert_eq!(
            large_changes(&visit.changes),
            [
                (ONE, "arrived in", places([Face(0)])),
                (second, "arrived in", places([Face(0), Versus(0)])),
            ]
        );
    }

    #[test]
    fn a_portrait_the_host_still_holds_isnt_read_again() {
        use LargePortraitPlace::{Face, Versus};
        let mut visit = Visit::new(1, PortraitSprites::default(), every_portrait(), 0);
        visit.frames(Some(ONE), FRAMES);
        let versus = NeededPortraits::default()
            .with(Versus(0), Some(ONE))
            .with_no_others(true);
        visit.frames_needing(versus, 1);
        visit.loader.large_portraits_held(ONE, places([Face(0), Versus(0)]));
        visit.frames_needing(versus, FRAMES);
        visit.changes.clear();
        // Back on the select screen, and on the versus screen again.
        visit.frames(Some(ONE), FRAMES);
        assert_eq!(large_changes(&visit.changes), []);
        visit.frames_needing(versus, FRAMES);
        assert_eq!(large_changes(&visit.changes), [(ONE, "kept in", places([Versus(0)]))]);
    }

    #[test]
    fn a_portrait_is_read_for_the_places_the_host_says_it_doesnt_hold() {
        let second = || under_cursors([None, Some(ONE)]);
        let mut visit = Visit::new(1, PortraitSprites::default(), every_portrait(), 0);
        visit.frames(Some(ONE), FRAMES);
        // One image serves every place.
        visit.loader.large_portraits_held(ONE, places(LargePortraitPlace::ALL));
        visit.changes.clear();
        visit.frames_needing(second(), FRAMES);
        assert_eq!(large_changes(&visit.changes), []);
        // It went since.
        visit.loader.large_portraits_held(ONE, LargePortraitPlaces::NONE);
        visit.frames_needing(second(), FRAMES);
        assert_eq!(visit.large_arrivals_and_drops(ONE), (1, 0));
    }

    #[test]
    fn a_portrait_still_being_read_arrives_only_where_it_is_still_needed() {
        use LargePortraitPlace::Versus;
        const DELAY: usize = 3;
        let mut visit = Visit::new(1, PortraitSprites::default(), every_portrait(), DELAY);
        visit.frames(Some(ONE), DELAY);
        let versus = NeededPortraits::default()
            .with(Versus(0), Some(ONE))
            .with_no_others(true);
        visit.frames_needing(versus, FRAMES);
        assert_eq!(
            large_changes(&visit.changes),
            [(ONE, "arrived in", places([Versus(0)]))]
        );
    }

    #[test]
    fn a_missing_portrait_is_told_once_however_often_it_is_needed() {
        let small_only = sprite_file(&[(SMALL_PORTRAIT, SMALL_WIDTH)]);
        let mut visit = Visit::new(1, PortraitSprites::default(), small_only, 0);
        visit.frames_with_cursors([Some(ONE), None], FRAMES);
        let nothing = NeededPortraits::default().with_no_others(true);
        visit.frames_needing(nothing, FRAMES);
        visit.frames_with_cursors([None, Some(ONE)], FRAMES);
        let told = visit
            .changes
            .iter()
            .filter(|change| matches!(change, PortraitChange::Unavailable { .. }));
        assert_eq!(told.count(), 1, "{:?}", visit.changes);
    }
}
