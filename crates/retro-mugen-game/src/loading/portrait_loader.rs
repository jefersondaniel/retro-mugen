//! [`PortraitLoader`]: the portraits of the select and versus screens, read a part
//! of each sprite file at a time while the screens run.
//!
//! The small portrait of every character is wanted from the start, and the large
//! ones only while a cursor is on the character. What a cursor is on comes first.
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
    CharacterReference, PortraitSprites, SelectCache, SelectCell, SelectData, FALLBACK_VICTORY_PORTRAIT,
};
use mugen_sprites::{ReadSprite, Sprite, SpriteError, SpriteFileReader, SpriteId};

use super::cached_portrait_reader::CachedPortraitReader;
use super::sprite_file_read::{advance_reader, reads_in_flight, ReaderStep, DECODED_PIXELS_PER_FRAME};

/// How many characters' large portraits are kept. Besides the two cursors', going back to a
/// character just left shows it at once.
const LARGE_PORTRAITS_KEPT: usize = 4;

/// Which of a character's portraits, with the sprite it shows: a portrait is known by both, as
/// the motif chooses the sprite of each.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PortraitKind {
    /// The grid's.
    Small(SpriteId),
    /// A select screen face's, or a versus screen side's.
    Large(SpriteId),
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
    /// A character's large portraits were let go of, to keep few of them.
    Dropped { character: CharacterReference },
    /// The victory screen's portrait was let go of, as the screen ended.
    VictoryDropped { character: CharacterReference },
}

/// How far a portrait has got.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PortraitRead {
    NotWanted,
    Wanted,
    Done,
}

/// The sprites read of every character, from the motif.
struct ReadSprites {
    /// The grid's: wanted from the start, of each character with a cell. `None` when the grid
    /// shows none.
    small: Option<SpriteId>,
    /// The large portraits', each once: wanted while a cursor is on the character.
    large: Vec<SpriteId>,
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
    /// One for each of [`ReadSprites::large`].
    large: Vec<PortraitRead>,
    /// Whether the cache holds bytes fetched for a read that hasn't finished.
    holds_bytes: bool,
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
            large: vec![PortraitRead::NotWanted; sprites.large.len()],
            holds_bytes: false,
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
        for (&sprite, &read) in sprites.large.iter().zip(&self.large) {
            if read == PortraitRead::Wanted {
                self.reader.want(sprite);
            }
        }
    }

    /// Wants the large portraits not read yet.
    fn want_large(&mut self, sprites: &ReadSprites) {
        for (&sprite, read) in sprites.large.iter().zip(&mut self.large) {
            if *read == PortraitRead::NotWanted {
                *read = PortraitRead::Wanted;
                self.reader.want(sprite);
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
            match advance_reader(reader, path, files, reads_in_flight) {
                ReaderStep::Moved => self.holds_bytes = reader.is_busy(),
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

    /// The portraits that were waiting for `finished`, now done: the grid's, a large one, or
    /// both when they show the same sprite, which is read once.
    fn take_waiting(&mut self, finished: SpriteId, sprites: &ReadSprites) -> [Option<PortraitKind>; 2] {
        let small = sprites.small == Some(finished) && self.small == PortraitRead::Wanted;
        if small {
            self.small = PortraitRead::Done;
        }
        // Each large sprite is listed once.
        let large = sprites
            .large
            .iter()
            .zip(&mut self.large)
            .find(|(&sprite, read)| sprite == finished && **read == PortraitRead::Wanted)
            .map(|(_, read)| *read = PortraitRead::Done)
            .is_some();
        [
            small.then_some(PortraitKind::Small(finished)),
            large.then_some(PortraitKind::Large(finished)),
        ]
    }

    /// Forgets its large portraits, to read them again when a cursor comes back.
    fn drop_large(&mut self) {
        self.large.fill(PortraitRead::NotWanted);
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
    /// Reads the motif's sprite and [`FALLBACK_VICTORY_PORTRAIT`], in case the character lacks
    /// it.
    reader: SpriteFileReader,
    wanted: SpriteId,
    /// The reads, as they finish.
    finished: Vec<ReadSprite>,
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
            finished: Vec::new(),
            done: false,
        }
    }

    fn reader(wanted: SpriteId) -> SpriteFileReader {
        let mut reader = SpriteFileReader::new(&[wanted, FALLBACK_VICTORY_PORTRAIT]);
        reader.want(wanted);
        reader.want(FALLBACK_VICTORY_PORTRAIT);
        reader
    }

    /// How many reads finish: one when the wanted sprite is the fallback itself.
    fn reads(&self) -> usize {
        if self.wanted == FALLBACK_VICTORY_PORTRAIT {
            1
        } else {
            2
        }
    }

    fn advance(&mut self, files: &mut FileCache, reads_in_flight: usize) {
        while let Some(path) = self.candidates.get(self.candidate) {
            match advance_reader(&mut self.reader, path, files, reads_in_flight) {
                ReaderStep::Moved | ReaderStep::Waiting | ReaderStep::Idle => return,
                ReaderStep::Missing => {
                    self.candidate += 1;
                    self.reader = Self::reader(self.wanted);
                }
            }
        }
        files.report_left_out(&self.candidates, portraits_file);
        self.reader.abandon(SpriteError::FileMissing);
    }

    /// The portrait, once every read has finished: the wanted sprite, else the fallback.
    fn take_result(&mut self) -> Option<Result<Sprite, SpriteError>> {
        while let Some(finished) = self.reader.take_finished() {
            self.finished.push(finished);
        }
        if self.done || self.finished.len() < self.reads() {
            return None;
        }
        self.done = true;
        let position = |id: SpriteId| self.finished.iter().position(|read| read.id == id);
        let wanted = position(self.wanted).expect("it was wanted");
        let chosen = match &self.finished[wanted].result {
            Ok(_) => wanted,
            Err(_) => position(FALLBACK_VICTORY_PORTRAIT).expect("it was wanted"),
        };
        Some(self.finished.swap_remove(chosen).result)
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
            large: sprites.large(),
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
            victory_sprite: sprites.victory,
            victory: None,
            candidates,
        }
    }

    /// Reads the victory screen's portrait of `winner`, and lets go of the last one when it
    /// changes.
    pub fn poll_victory(
        &mut self,
        files: &mut FileCache,
        winner: Option<CharacterReference>,
        changes: &mut Vec<PortraitChange>,
    ) {
        let reading = self.victory.as_ref().map(|victory| victory.character);
        if reading != winner {
            if let Some(victory) = self.victory.take() {
                if let Some(path) = victory.path() {
                    files.release_range(path);
                }
                if victory.done {
                    changes.push(PortraitChange::VictoryDropped {
                        character: victory.character,
                    });
                }
            }
            if let (Some(character), Some(sprite)) = (winner, self.victory_sprite) {
                self.victory = Some(VictoryPortrait::new(
                    character,
                    self.candidates[character.0].clone(),
                    sprite,
                ));
            }
        }
        let Some(victory) = &mut self.victory else { return };
        if victory.done {
            return;
        }
        victory.advance(files, reads_in_flight(files));
        if let Some(result) = victory.take_result() {
            let character = victory.character;
            changes.push(match result {
                Ok(sprite) => PortraitChange::Loaded {
                    character,
                    kind: PortraitKind::Victory,
                    sprite,
                },
                Err(error) => PortraitChange::Unavailable {
                    character,
                    kind: PortraitKind::Victory,
                    reason: error,
                },
            });
        }
    }

    /// Moves reads on, the characters in `shown` first: those the cursors are on.
    pub fn poll(
        &mut self,
        files: &mut FileCache,
        shown: [Option<CharacterReference>; 2],
        changes: &mut Vec<PortraitChange>,
    ) {
        let reads_in_flight = reads_in_flight(files);
        let mut budget = DECODED_PIXELS_PER_FRAME;
        for character in shown.into_iter().flatten() {
            self.characters[character.0].want_large(&self.sprites);
            self.advance(character, files, reads_in_flight, &shown, &mut budget, changes);
        }
        for index in 0..self.characters.len() {
            let character = CharacterReference(index);
            if shown.contains(&Some(character)) {
                continue;
            }
            if self.characters[index].needs_reading_for_the_grid() {
                if budget > 0 {
                    self.advance(character, files, reads_in_flight, &shown, &mut budget, changes);
                }
            } else if self.characters[index].holds_bytes {
                // Waiting for a cursor to come back: what it fetched needn't wait too.
                // Only once, as another reader may be going through the same file.
                self.characters[index].holds_bytes = false;
                if let Some(path) = self.characters[index].path() {
                    files.release_range(path);
                }
            }
        }
    }

    fn advance(
        &mut self,
        character: CharacterReference,
        files: &mut FileCache,
        reads_in_flight: usize,
        shown: &[Option<CharacterReference>; 2],
        budget: &mut u32,
        changes: &mut Vec<PortraitChange>,
    ) {
        if *budget > 0 {
            self.characters[character.0].advance(files, reads_in_flight, &self.sprites, *budget);
        }
        while let Some(finished) = self.characters[character.0].reader.take_finished() {
            self.finish(character, finished, shown, budget, changes);
        }
    }

    fn finish(
        &mut self,
        character: CharacterReference,
        finished: ReadSprite,
        shown: &[Option<CharacterReference>; 2],
        budget: &mut u32,
        changes: &mut Vec<PortraitChange>,
    ) {
        let [small, large] = self.characters[character.0].take_waiting(finished.id, &self.sprites);
        let result = finished.result;
        if let Ok(sprite) = &result {
            *budget = budget.saturating_sub(sprite.size.width.saturating_mul(sprite.size.height));
        }
        match (small, large) {
            // A sprite both the grid and a face show goes to each.
            (Some(small), Some(large)) => {
                changes.push(portrait_change(character, small, result.clone()));
                self.hand_on_large(character, large, result, shown, changes);
            }
            (Some(small), None) => changes.push(portrait_change(character, small, result)),
            (None, Some(large)) => self.hand_on_large(character, large, result, shown, changes),
            (None, None) => {}
        }
    }

    /// Hands a large portrait on, with room made for it when it shows.
    fn hand_on_large(
        &mut self,
        character: CharacterReference,
        kind: PortraitKind,
        result: Result<Sprite, SpriteError>,
        shown: &[Option<CharacterReference>; 2],
        changes: &mut Vec<PortraitChange>,
    ) {
        if result.is_ok() {
            self.keep_large(character, shown, changes);
        }
        changes.push(portrait_change(character, kind, result));
    }

    /// Makes room for one more character's large portraits: the oldest no cursor is on goes.
    fn keep_large(
        &mut self,
        character: CharacterReference,
        shown: &[Option<CharacterReference>; 2],
        changes: &mut Vec<PortraitChange>,
    ) {
        if self.large_kept.contains(&character) {
            return;
        }
        if self.large_kept.len() >= LARGE_PORTRAITS_KEPT {
            let oldest = self.large_kept.iter().position(|kept| !shown.contains(&Some(*kept)));
            if let Some(oldest) = oldest {
                let dropped = self.large_kept.remove(oldest);
                self.characters[dropped.0].drop_large();
                changes.push(PortraitChange::Dropped { character: dropped });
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
            loader.poll(&mut files, [shown, None], &mut changes);
            loader.poll_victory(&mut files, shown, &mut changes);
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
            loader.poll(&mut files, [shown, None], &mut changes);
            loader.poll_victory(&mut files, shown, &mut changes);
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
                loader.poll(&mut files, [Some(ONE), None], &mut changes);
                loader.poll_victory(&mut files, Some(ONE), &mut changes);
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
        Arc::new(SelectCache::from_bytes(&select_cache_bytes(named, file)).unwrap())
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
            loader.poll(&mut files, [Some(ONE), None], &mut changes);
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
                (PortraitKind::Large(LARGE_PORTRAIT), LARGE_WIDTH)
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
                (PortraitKind::Large(SMALL_PORTRAIT), Ok(SMALL_WIDTH)),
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
            (every_portrait(), Ok(THIRD_WIDTH)),
            (without_third, Err(SpriteError::MissingSprite(THIRD_PORTRAIT))),
        ] {
            let expected = [
                (PortraitKind::Small(SMALL_PORTRAIT), Ok(SMALL_WIDTH)),
                (PortraitKind::Large(THIRD_PORTRAIT), large),
            ];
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
        let cache = Arc::new(SelectCache::from_bytes(&bytes).unwrap());
        let mut loader = PortraitLoader::new(&data(), &PortraitSprites::default(), Some(&cache));
        let mut files = FileCache::new();
        let mut changes = Vec::new();
        for _ in 0..FRAMES {
            loader.poll(&mut files, [Some(ONE), None], &mut changes);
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
                (PortraitKind::Large(LARGE_PORTRAIT), LARGE_WIDTH)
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
                (PortraitKind::Large(LARGE_PORTRAIT), LARGE_WIDTH),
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
                (PortraitKind::Large(SMALL_PORTRAIT), SMALL_WIDTH),
                (PortraitKind::Small(LARGE_PORTRAIT), LARGE_WIDTH),
                (PortraitKind::Large(LARGE_PORTRAIT), LARGE_WIDTH),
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
        loader.poll(&mut files, [None, None], &mut changes);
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
                (PortraitKind::Large(SMALL_PORTRAIT), SMALL_WIDTH),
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
            for _ in 0..frames {
                self.loader.poll(&mut self.files, shown, &mut self.changes);
                for request in self.files.take_requests() {
                    self.in_flight.push((self.delay, request));
                }
                let mut index = 0;
                while index < self.in_flight.len() {
                    if self.in_flight[index].0 > 0 {
                        self.in_flight[index].0 -= 1;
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

        /// How many times `character`'s large portrait of `sprite` arrived, and was let go of.
        fn large_arrivals_and_drops(&self, character: CharacterReference, sprite: SpriteId) -> (usize, usize) {
            let arrivals = self.changes.iter().filter(|change| {
                matches!(change, PortraitChange::Loaded { character: of, kind: PortraitKind::Large(shown), .. }
                    if *of == character && *shown == sprite)
            });
            let drops = self
                .changes
                .iter()
                .filter(|change| matches!(change, PortraitChange::Dropped { character: of } if *of == character));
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
            [
                (PortraitKind::Large(SMALL_PORTRAIT), Ok(SMALL_WIDTH)),
                (PortraitKind::Victory, Ok(THIRD_WIDTH)),
            ],
            "the sprites named, without 9000,1"
        );
        assert_eq!(
            seen(&[(LARGE_PORTRAIT, LARGE_WIDTH)]),
            [
                (PortraitKind::Large(SMALL_PORTRAIT), missing(SMALL_PORTRAIT)),
                (PortraitKind::Victory, Ok(LARGE_WIDTH)),
            ],
            "9000,1 alone"
        );
        assert_eq!(
            seen(&[(SpriteId::new(0, 0), SMALL_WIDTH)]),
            [
                (PortraitKind::Large(SMALL_PORTRAIT), missing(SMALL_PORTRAIT)),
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
        assert_eq!(visit.large_arrivals_and_drops(ONE, LARGE_PORTRAIT), (1, 1));
        assert_eq!(
            visit.large_arrivals_and_drops(CharacterReference(1), LARGE_PORTRAIT),
            (1, 1)
        );
        assert_eq!(
            visit.large_arrivals_and_drops(CharacterReference(2), LARGE_PORTRAIT),
            (1, 0)
        );
        visit.frames(Some(ONE), FRAMES);
        assert_eq!(
            visit.large_arrivals_and_drops(ONE, LARGE_PORTRAIT),
            (2, 1),
            "read again"
        );
    }

    #[test]
    fn a_portrait_arriving_after_the_cursor_left_shows_once_it_comes_back() {
        const DELAY: usize = 3;
        let mut visit = Visit::new(2, PortraitSprites::default(), every_portrait(), DELAY);
        let second = CharacterReference(1);
        // Long enough for the walk to start, not for the large portrait to arrive.
        visit.frames(Some(ONE), DELAY);
        assert_eq!(visit.large_arrivals_and_drops(ONE, LARGE_PORTRAIT), (0, 0));
        visit.frames(Some(second), FRAMES);
        assert_eq!(visit.large_arrivals_and_drops(second, LARGE_PORTRAIT), (1, 0));
        visit.frames(Some(ONE), FRAMES);
        assert_eq!(visit.large_arrivals_and_drops(ONE, LARGE_PORTRAIT), (1, 0));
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
    fn both_cursors_on_a_character_show_its_large_portrait_once() {
        let mut visit = Visit::new(1, PortraitSprites::default(), every_portrait(), 1);
        visit.frames_with_cursors([Some(ONE), Some(ONE)], FRAMES);
        assert_eq!(visit.large_arrivals_and_drops(ONE, LARGE_PORTRAIT), (1, 0));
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
            [
                (ONE, PortraitKind::Small(SMALL_PORTRAIT)),
                (past_the_grid, PortraitKind::Large(LARGE_PORTRAIT)),
            ]
        );
    }
}
