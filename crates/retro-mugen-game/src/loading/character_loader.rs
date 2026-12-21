//! [`CharacterLoader`]: all a fight needs of a character.
//!
//! A character's `.def`, actions, constants, commands and states are read whole, and only
//! what a fight uses is kept. States compile a part per frame. Its sprite file is read whole and
//! kept for the fight, which decodes each sprite when it is to show (see
//! [`CharacterSpriteSource`]): before the fight, only where each sprite its actions show lies in
//! the file is found. Its palettes come from the sprite file and from its `.act` files.

use std::collections::HashSet;
use std::sync::Arc;

use mugen_animations::{Animation, AnimationFile, ElementDuration};
use mugen_characters::{
    CharacterData, CharacterDefinition, CharacterPalettes, CharacterSize, ChosenPalette, MoveCatalogInput,
    PlayerConstants, VictoryQuotes, FIRST_PALETTE_SPRITES, PALETTE_COUNT,
};
use mugen_commands::CommandList;
use mugen_file_system::{parent_folder, ContentPath, FileBytes, FileCache, FirstFound};
use mugen_sounds::SoundFile;
use mugen_sprites::{ReadPalette, ReadStep, SpriteError, SpriteFileReader, SpriteId, SpriteLookup};
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::TextFile;

use super::character_sprite_source::CharacterSpriteSource;
use super::file_format::{ActionsFormat, CharacterDefinitionFormat, PaletteFormat, SoundFormat, TextFormat};
use super::{FileNeed, FileStep, LoadError, LoadStep, Progress, Slot, WhenMissing};

/// One of a fight's characters that a character file is, by its index among them, and the
/// palette chosen for it, from 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CharacterShown {
    pub character: usize,
    pub palette: usize,
}

/// The sprites a character shows, for the host, which decodes each when it is to show.
#[derive(Clone, PartialEq, Debug)]
pub struct CharacterSprites {
    /// The indices of the fight's characters that show them.
    pub characters: Vec<usize>,
    /// The palette each of those chose, from 0, in the same order.
    pub chosen_palettes: Vec<usize>,
    /// Its sprite file, with the twelve palettes that can be chosen and every other its SFF v2
    /// file lists, all read, which a remap can draw the sprites in.
    pub source: CharacterSpriteSource,
    /// Those of them the fight screen shows as the character's portraits, which are drawn in
    /// the palette they have in their file as well: empty until the fight they are
    /// read for says.
    pub portraits: Vec<SpriteId>,
}

/// A character, read.
#[derive(Clone, Debug)]
pub struct LoadedCharacter {
    pub data: Arc<CharacterData>,
    /// What its move catalog is made from, until whoever loaded it asks for the catalog: the
    /// character's `moves` are empty until that is put in.
    pub moves_input: Option<MoveCatalogInput>,
    pub sprites: CharacterSprites,
    /// Its sounds. It goes on silently without.
    pub sounds: Option<Arc<SoundFile>>,
    /// The whole files it was read from, to let go of with it.
    pub file_paths: Vec<String>,
    /// What it was read with otherwise than as written, to tell of once it is: each box list of
    /// its actions not written as its header counts.
    pub warnings: Vec<String>,
}

/// The sprites a fight screen's `face` shows in the stock and community games, read with a
/// character's actions' so the fight screen can show them.
const FIGHT_PORTRAITS: [SpriteId; 2] = [SpriteId::new(9000, 0), SpriteId::new(9000, 1)];

/// The sprite file being read, and what has come of it. A fight shows many of a character's
/// sprites, so the file is fetched whole, in one request, and kept for the fight; before it,
/// only where each sprite lies is found, and the palettes read.
struct SpriteFileProgress {
    candidates: Vec<String>,
    reader: SpriteFileReader,
    /// The file, once it has arrived.
    bytes: Option<FileBytes>,
    /// The sprites its actions show, and its fight screen's portraits.
    shown: Vec<SpriteId>,
    palettes: Vec<(usize, ChosenPalette)>,
    /// The palettes an SFF v2 file lists besides those that can be chosen, which a remap may
    /// draw its sprites in.
    other_palettes: Vec<ReadPalette>,
    wanted_palettes: Vec<usize>,
    /// Whether the file was at none of its candidates.
    missing: bool,
}

impl SpriteFileProgress {
    /// Finds `shown_sprites` and the palettes `wanted_palettes`, then reads every other palette
    /// an SFF v2 file lists. Follows Ikemen-GO, where a `RemapPal` may name any palette of the
    /// sprite file. All are read before the fight, which reads none.
    fn new(candidates: Vec<String>, shown_sprites: Vec<SpriteId>, wanted_palettes: Vec<usize>) -> Self {
        let mut reader = SpriteFileReader::new(&shown_sprites);
        for &id in shown_sprites.iter().chain(&FIRST_PALETTE_SPRITES) {
            reader.find(id);
        }
        for &index in &wanted_palettes {
            reader.want_palette(ChosenPalette::id(index));
        }
        reader.want_every_palette();
        Self {
            candidates,
            reader,
            bytes: None,
            shown: shown_sprites,
            palettes: Vec::new(),
            other_palettes: Vec::new(),
            wanted_palettes,
            missing: false,
        }
    }

    /// Moves the read on. Finding where sprites lie reads their headers alone, so the read ends
    /// in the frame the file arrives. True once it has ended, when the file cache has let go of
    /// the file's bytes.
    fn advance(&mut self, files: &mut FileCache) -> bool {
        // Kept for the fight's sprites, which are read from it as they first show.
        let bytes = match files.first_found_kept(&self.candidates) {
            FirstFound::Pending => return false,
            FirstFound::Ready { bytes, .. } => {
                self.bytes.get_or_insert_with(|| bytes.clone());
                bytes
            }
            FirstFound::Missing => {
                self.missing = true;
                self.reader.abandon(SpriteError::FileMissing);
                self.take_palettes();
                return true;
            }
            FirstFound::Failed { .. } => {
                self.reader
                    .abandon(SpriteError::Corrupt("the sprite file could not be fetched"));
                self.take_palettes();
                return true;
            }
        };
        while let ReadStep::Walk(range) | ReadStep::Read(range) = self.reader.next_step() {
            match usize::try_from(range.start).ok().and_then(|start| bytes.get(start..)) {
                Some(rest) if !rest.is_empty() => {
                    let length = usize::try_from(range.length).unwrap_or(usize::MAX).min(rest.len());
                    self.reader.supply(&rest[..length]);
                }
                _ => self.reader.reached_end(),
            }
            self.take_palettes();
        }
        self.take_palettes();
        for candidate in &self.candidates {
            files.release(candidate);
        }
        true
    }

    /// Keeps each palette the sprite file lists: those wanted by their place, and the others by
    /// their id. An `.act` file the character names for a palette wanted replaces it later
    /// (see [`CharacterLoader::finish`]).
    fn take_palettes(&mut self) {
        while let Some(finished) = self.reader.take_finished_palette() {
            let index = self
                .wanted_palettes
                .iter()
                .copied()
                .find(|&index| ChosenPalette::id(index) == finished.id);
            match index {
                Some(index) => {
                    if let Some(listed) = finished.found {
                        self.palettes.push((index, ChosenPalette::listed(listed)));
                    }
                }
                None if finished.found.is_some() => self.other_palettes.push(finished),
                None => {}
            }
        }
    }

    /// The palettes the sprite file gave, once its read has ended: those that can be chosen it
    /// lists, and every other it lists, which a remap may draw in.
    fn take_character_palettes(&mut self) -> CharacterPalettes {
        let mut palettes = CharacterPalettes::new(FIRST_PALETTE_SPRITES.map(|id| self.reader.palette_source_of(id)));
        for other in self.other_palettes.drain(..) {
            if let Some(listed) = other.found {
                palettes.add_listed(other.id, ChosenPalette::listed(listed));
            }
        }
        for (index, palette) in self.palettes.drain(..) {
            palettes.add(index, palette);
        }
        palettes
    }

    /// Whether the file holds none of the sprites it shows.
    fn holds_none(&self) -> bool {
        self.shown
            .iter()
            .all(|&id| self.reader.lookup(id) != SpriteLookup::Held)
    }

    /// The palettes to look for in `.act` files: every one wanted, whether or not the sprite
    /// file lists it. Follows Ikemen-GO: an `.act` file the character names replaces the palette
    /// an SFF v2 file lists in its place, and gives an SFF v1 file its palettes. Where the
    /// `.act` file is missing or can't be read, a listed palette stays, and that is nothing to
    /// tell of.
    fn palettes_to_read(&self) -> Vec<PaletteToRead> {
        self.wanted_palettes
            .iter()
            .map(|&index| {
                let listed = self.palettes.iter().any(|(kept, _)| *kept == index);
                PaletteToRead {
                    index,
                    when_missing: if listed {
                        WhenMissing::Fallback
                    } else {
                        WhenMissing::Skip
                    },
                }
            })
            .collect()
    }
}

/// A palette to look for in the `.act` file the character names for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct PaletteToRead {
    /// Its place, from 0.
    index: usize,
    /// What its file not being read comes to: the palette the sprite file lists stands in
    /// quietly, when it lists one.
    when_missing: WhenMissing,
}

/// How many lines of state files compile in one frame, so a slow device keeps its frame
/// rate. A state is never left half done, however long it is. A low-end CPU takes around 12 µs
/// per line.
const COMPILED_LINES_PER_FRAME: usize = 400;

/// A character's states, compiling.
struct StatesProgress {
    builder: StatesBuilder,
    /// What is left to compile, in the order that decides which file has a state number.
    files: Vec<StateFileCursor>,
    size: CharacterSize,
    constants: PlayerConstants,
    quotes: VictoryQuotes,
    commands: CommandList,
}

/// The steps after the `.def`, which say what they read.
struct CharacterFileSteps {
    definition: CharacterDefinition,
    actions: Slot<FileStep<ActionsFormat>>,
    constants: Slot<FileStep<TextFormat>>,
    commands: Slot<FileStep<TextFormat>>,
    /// `st`, unless it is the file of constants, and `st0` to `st9`.
    state_files: Vec<Slot<FileStep<TextFormat>>>,
    common_states: Slot<FileStep<TextFormat>>,
    sounds: Slot<FileStep<SoundFormat>>,
    states_progress: Option<StatesProgress>,
    sprite_file: Option<SpriteFileProgress>,
    palette_files: Option<Vec<(usize, Slot<FileStep<PaletteFormat>>)>>,
}

/// Reads what a fight shows of a character.
pub struct CharacterLoader {
    shown: Vec<CharacterShown>,
    /// The motif's folder, one of the places `stcommon` may be looked for.
    motif_folder: String,
    /// The width of the game it is read for, which its boxes are scaled to.
    game_width: u32,
    /// `mugen.cfg`'s language, which picks the sections of its `.def`, constants and commands,
    /// such as `[ja.Quotes]`.
    language: String,
    definition: Slot<FileStep<CharacterDefinitionFormat>>,
    steps: Option<CharacterFileSteps>,
    /// The whole files it may have asked for.
    file_paths: Vec<String>,
}

impl CharacterLoader {
    /// Starts reading the character whose `.def` is at `definition_path`, shown as `shown` of a
    /// fight's characters, in a game `game_width` wide. `language` picks the
    /// sections its files are read from, such as `[ja.Quotes]` or `[ja.Data]`.
    pub fn new(
        definition_path: &str,
        shown: Vec<CharacterShown>,
        motif_folder: &str,
        game_width: u32,
        language: &str,
    ) -> Self {
        let need = FileNeed::new(
            format!("the character {definition_path}"),
            vec![definition_path.to_string()],
            WhenMissing::Fail,
        );
        Self {
            shown,
            motif_folder: motif_folder.to_string(),
            game_width,
            language: language.to_string(),
            definition: Slot::Loading(FileStep::new(
                Some(need),
                CharacterDefinitionFormat {
                    language: language.to_string(),
                },
            )),
            steps: None,
            file_paths: vec![definition_path.to_string()],
        }
    }

    /// Every whole file it may have asked for so far.
    pub fn file_paths(&self) -> &[String] {
        &self.file_paths
    }

    /// A step for a file it can't go without, or none when it wasn't named.
    fn text_step(
        &mut self,
        definition: &CharacterDefinition,
        what: &str,
        written: Option<&str>,
    ) -> Slot<FileStep<TextFormat>> {
        let motif_folder = self.motif_folder.clone();
        let need = written.map(|written| {
            let candidates = if what == COMMANDS {
                definition.candidates(written)
            } else {
                state_file_candidates(definition, &motif_folder, written)
            };
            FileNeed::new(format!("{}: {what}", definition.path), candidates, WhenMissing::Fail)
        });
        if let Some(need) = &need {
            self.file_paths.extend(need.candidates.iter().cloned());
        }
        Slot::Loading(FileStep::new(need, TextFormat))
    }

    fn start_files(&mut self, definition: CharacterDefinition) -> CharacterFileSteps {
        let actions_need = FileNeed::new(
            format!("{}: its actions", definition.path),
            definition.candidates(&definition.files.animation),
            WhenMissing::Fail,
        );
        self.file_paths.extend(actions_need.candidates.iter().cloned());
        let files = definition.files.clone();
        let constants = self.text_step(&definition, "its constants", files.constants.as_deref());
        let commands = self.text_step(&definition, COMMANDS, files.commands.as_deref());
        // When its first state file is its constants' file, that file is read once, for both.
        let state_files = files
            .states
            .iter()
            .enumerate()
            .map(|(index, written)| {
                if index == 0 && files.constants.as_deref() == Some(written.as_str()) {
                    Slot::Loading(FileStep::new(None, TextFormat))
                } else {
                    self.text_step(&definition, "its states", Some(written))
                }
            })
            .collect();
        let common_states = match files.common_states.as_deref() {
            Some(written) => {
                let need = FileNeed::new(
                    format!("{}: its common states", definition.path),
                    self.common_states_candidates(&definition, written),
                    WhenMissing::Fail,
                );
                self.file_paths.extend(need.candidates.iter().cloned());
                Slot::Loading(FileStep::new(Some(need), TextFormat))
            }
            None => Slot::Loading(FileStep::new(None, TextFormat)),
        };
        let sounds_need = files.sound.as_deref().map(|written| {
            FileNeed::new(
                format!("{}: its sounds", definition.path),
                definition.candidates(written),
                WhenMissing::Skip,
            )
        });
        if let Some(need) = &sounds_need {
            self.file_paths.extend(need.candidates.iter().cloned());
        }
        CharacterFileSteps {
            sounds: Slot::Loading(FileStep::new(sounds_need, SoundFormat)),
            actions: Slot::Loading(FileStep::new(Some(actions_need), ActionsFormat)),
            constants,
            commands,
            state_files,
            common_states,
            states_progress: None,
            sprite_file: None,
            palette_files: None,
            definition,
        }
    }

    fn common_states_candidates(&self, definition: &CharacterDefinition, written: &str) -> Vec<String> {
        common_states_candidates(definition, &self.motif_folder, written)
    }

    /// Everything its states need is read: takes it all, and starts compiling.
    fn start_states(steps: &mut CharacterFileSteps, language: &str) -> Result<StatesProgress, LoadError> {
        let definition = &steps.definition;
        let broken = |reason: String| LoadError::Broken {
            path: definition.path.clone(),
            reason,
        };
        let constants_text = steps
            .constants
            .take_loaded()
            .ok_or_else(|| broken("it names no constants".to_string()))?;
        let commands_text = match steps.commands.take_loaded() {
            Some(text) => text,
            None => without_commands(),
        };
        if definition.files.states.is_empty() {
            return Err(broken("it names no states".to_string()));
        }
        let constants =
            PlayerConstants::from_text(&constants_text, definition.local_size.width, language).map_err(&broken)?;
        let size = CharacterSize::from_text(&constants_text, language);
        let quotes = VictoryQuotes::from_text(&constants_text, language);
        let commands = CommandList::from_text(&commands_text, language);
        let first_is_constants = definition.files.constants.as_deref() == Some(definition.files.states[0].as_str());
        let mut files = Vec::new();
        let mut constants_text = Some(constants_text);
        for (index, step) in steps.state_files.iter_mut().enumerate() {
            let file: Option<TextFile> = if index == 0 && first_is_constants {
                constants_text.take()
            } else {
                step.take_loaded()
            };
            if let Some(file) = file {
                files.push(StateFileCursor::new(file, true));
            }
        }
        // After the state files: of a state written twice, M.U.G.E.N keeps the one of the file it
        // reads first, as people found, and the `.cmd`'s state -1 is taken to be one such:
        // https://mugenguild.com/forum/topics/multiple-statedef-2sstatedef-3s-95013.msg843094.html#msg843094
        files.push(StateFileCursor::new(commands_text, true));
        if let Some(common) = steps.common_states.take_loaded() {
            files.push(StateFileCursor::new(common, true));
        }
        files.reverse();
        Ok(StatesProgress {
            builder: StatesBuilder::new(&commands),
            files,
            size,
            constants,
            quotes,
            commands,
        })
    }

    /// Compiles a part of its states. True once none are left.
    fn advance_states(steps: &mut CharacterFileSteps) -> Result<bool, LoadError> {
        let definition_path = steps.definition.path.clone();
        let progress = steps.states_progress.as_mut().expect("it has started");
        if let Some(file) = progress.files.last_mut() {
            let finished = progress
                .builder
                .advance(file, COMPILED_LINES_PER_FRAME)
                .map_err(|error| LoadError::Broken {
                    path: definition_path,
                    reason: error.to_string(),
                })?;
            if finished {
                progress.files.pop();
            }
        }
        Ok(progress.files.is_empty())
    }

    fn palette_steps(
        definition: &CharacterDefinition,
        palettes: Vec<PaletteToRead>,
        file_paths: &mut Vec<String>,
    ) -> Vec<(usize, Slot<FileStep<PaletteFormat>>)> {
        palettes
            .into_iter()
            .filter(|palette| palette.index < PALETTE_COUNT)
            .map(|PaletteToRead { index, when_missing }| {
                // A palette that can't be read isn't there: what shows it keeps its
                // own colours.
                let need = definition.files.palettes[index].as_deref().map(|written| {
                    FileNeed::new(
                        format!("{}: its palette {}", definition.path, index + 1),
                        definition.candidates(written),
                        when_missing,
                    )
                });
                if let Some(need) = &need {
                    file_paths.extend(need.candidates.iter().cloned());
                }
                (index, Slot::Loading(FileStep::new(need, PaletteFormat)))
            })
            .collect()
    }

    /// Puts it together, once everything has ended.
    fn finish(&self, steps: &mut CharacterFileSteps) -> Result<LoadedCharacter, LoadError> {
        let definition = &steps.definition;
        let sprite_file = steps.sprite_file.as_mut().expect("everything has ended");
        let mut palettes = sprite_file.take_character_palettes();
        // A palette read from an `.act` file wins over the one the sprite file lists for the same
        // place, as it is added after it.
        for (index, step) in steps.palette_files.as_mut().expect("everything has ended") {
            if let Some(palette) = step.take_loaded() {
                palettes.add(*index, ChosenPalette::from_act(palette));
            }
        }
        if sprite_file.missing {
            // Said once, with every place looked in, as the reason the character can't be used.
            return Err(LoadError::Missing {
                what: format!("the sprite file of {}", definition.path),
                candidates: sprite_file.candidates.clone(),
            });
        }
        if sprite_file.holds_none() {
            return Err(LoadError::Broken {
                path: definition.path.clone(),
                reason: "none of the sprites it shows is in its sprite file".to_string(),
            });
        }
        let actions = steps.actions.take_loaded().expect("missing actions fail loading");
        let mut warnings: Vec<String> = actions
            .problems()
            .iter()
            .map(|problem| {
                format!(
                    "{}: its actions in {}, {problem}",
                    definition.path, definition.files.animation
                )
            })
            .collect();
        let progress = steps.states_progress.take().expect("everything has ended");
        warnings.extend(
            progress
                .builder
                .problems()
                .iter()
                .map(|problem| format!("{}: left out of its states: {problem}", definition.path)),
        );
        let states = progress.builder.finish();
        let mut data = CharacterData::new(
            definition.local_size,
            progress.size,
            progress.constants,
            actions,
            progress.commands,
            states,
            self.game_width,
        )
        .ok_or_else(|| LoadError::Broken {
            path: definition.path.clone(),
            reason: "it has no actions".to_string(),
        })?;
        data.quotes = progress.quotes;
        data.name = definition.name.clone();
        data.display_name = definition.display_name.clone();
        data.author = definition.author.clone();
        data.version = definition.version;
        let moves_input = MoveCatalogInput::of(&mut data, self.game_width);
        let bytes = sprite_file.bytes.take().expect("a file that was found arrived");
        let reader = std::mem::replace(&mut sprite_file.reader, SpriteFileReader::new(&[]));
        let source = CharacterSpriteSource::new(reader, bytes, Arc::new(palettes), &sprite_file.shown);
        Ok(LoadedCharacter {
            data: Arc::new(data),
            moves_input: Some(moves_input),
            sprites: CharacterSprites {
                characters: self.shown.iter().map(|shown| shown.character).collect(),
                chosen_palettes: self.shown.iter().map(|shown| shown.palette).collect(),
                source,
                portraits: Vec::new(),
            },
            sounds: steps.sounds.take_loaded(),
            file_paths: self.file_paths.clone(),
            warnings,
        })
    }
}

impl LoadStep for CharacterLoader {
    type Output = LoadedCharacter;

    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<LoadedCharacter>, LoadError> {
        if self.steps.is_none() {
            if !self.definition.poll(files)?.is_done() {
                return Ok(Progress::Waiting);
            }
            let definition = self.definition.take_loaded().expect("a missing .def fails loading");
            self.steps = Some(self.start_files(definition));
        }
        let mut steps = self.steps.take().expect("just started");
        let progress = self.poll_steps(&mut steps, files);
        self.steps = Some(steps);
        progress
    }
}

impl CharacterLoader {
    fn poll_steps(
        &mut self,
        steps: &mut CharacterFileSteps,
        files: &mut FileCache,
    ) -> Result<Progress<LoadedCharacter>, LoadError> {
        if steps.states_progress.is_none() {
            // `&=` polls every file each frame, even after one is found waiting.
            let mut texts_read = steps.constants.poll(files)?.is_done();
            texts_read &= steps.commands.poll(files)?.is_done();
            texts_read &= steps.sounds.poll(files)?.is_done();
            texts_read &= steps.common_states.poll(files)?.is_done();
            for state_file in &mut steps.state_files {
                texts_read &= state_file.poll(files)?.is_done();
            }
            if texts_read {
                steps.states_progress = Some(Self::start_states(steps, &self.language)?);
            }
        }
        let states_compiled = steps.states_progress.is_some() && Self::advance_states(steps)?;
        let Progress::Done(actions) = steps.actions.poll(files)? else {
            return Ok(Progress::Waiting);
        };
        let actions = actions.as_ref().expect("missing actions fail loading");
        if steps.sprite_file.is_none() {
            if actions.is_empty() {
                return Err(LoadError::Broken {
                    path: steps.definition.path.clone(),
                    reason: "it has no actions".to_string(),
                });
            }
            let mut seen = HashSet::new();
            // The portraits a fight screen shows are the character's own sprites, which no action
            // may show: the stock and community games' are these.
            let shown: Vec<SpriteId> = actions
                .iter()
                .flat_map(|action| action.sprites())
                .chain(FIGHT_PORTRAITS)
                .filter(|sprite| seen.insert(*sprite))
                .collect();
            // Every palette that can be chosen: a remap may draw the sprites in any of them.
            let wanted_palettes: Vec<usize> = (0..PALETTE_COUNT).collect();
            let candidates = steps.definition.candidates(&steps.definition.files.sprite);
            self.file_paths.extend(candidates.iter().cloned());
            steps.sprite_file = Some(SpriteFileProgress::new(candidates, shown, wanted_palettes));
        }
        let sprite_file = steps.sprite_file.as_mut().expect("just started");
        if steps.palette_files.is_none() {
            if !sprite_file.advance(files) {
                return Ok(Progress::Waiting);
            }
            steps.palette_files = Some(Self::palette_steps(
                &steps.definition,
                sprite_file.palettes_to_read(),
                &mut self.file_paths,
            ));
        }
        let mut done = states_compiled;
        for (_, step) in steps.palette_files.as_mut().expect("just started") {
            done &= step.poll(files)?.is_done();
        }
        if !done {
            return Ok(Progress::Waiting);
        }
        self.finish(steps).map(Progress::Done)
    }
}

/// What `text_step` says it reads for the command file.
const COMMANDS: &str = "its commands";

/// Where a character's constants or state file `written` is looked for, in order, with the motif
/// in `motif_folder`: beside the character, at the content root, beside the motif, then in
/// `data/`, as its `stcommon` is ([`common_states_candidates`]). Follows Ikemen-GO, which looks
/// for state files there; a character's own file is always found first.
fn state_file_candidates(definition: &CharacterDefinition, motif_folder: &str, written: &str) -> Vec<String> {
    common_states_candidates(definition, motif_folder, written)
}

/// The commands of a character whose `.def` names no command file: none. Follows Ikemen-GO,
/// which reads a command file only when one is named, so such a character loads, and its states
/// see no command as held. A command file that is named but can't be read still keeps the
/// character from loading.
fn without_commands() -> TextFile {
    TextFile::default()
}

/// Where the `stcommon` file `definition` names as `written` may be, in the order to try, with
/// the motif in `motif_folder`: beside the character, at the content root, beside the motif, then
/// in `data/` ([`ContentPath::CommonStates`]). Follows Ikemen-GO.
pub(crate) fn common_states_candidates(
    definition: &CharacterDefinition,
    motif_folder: &str,
    written: &str,
) -> Vec<String> {
    ContentPath::CommonStates {
        folder: parent_folder(&definition.path),
        motif_folder,
    }
    .candidates(written)
}

/// The sprite each action shows first: that of its first element that lasts, as one of no
/// ticks is passed over when the action starts. An action whose elements all last none shows
/// its first.
pub fn first_frames(actions: &AnimationFile) -> impl Iterator<Item = SpriteId> + '_ {
    actions.iter().filter_map(first_frame)
}

/// The sprite `action` shows first, as [`first_frames`] says. `None` for an action with no
/// elements.
pub fn first_frame(action: &Animation) -> Option<SpriteId> {
    let elements = action.elements();
    elements
        .iter()
        .find(|element| element.duration != ElementDuration::Ticks(0))
        .or_else(|| elements.first())
        .map(|element| element.sprite)
}

#[cfg(test)]
mod tests {
    use mugen_file_system::{FileAnswer, FileCache};
    use mugen_sprites::{PaletteId, SpriteId};
    use mugen_states::ControllerKind;

    use super::*;
    use crate::tests::sprite_file_of_widths;

    const PATH: &str = "chars/one/one.sff";

    /// Reads `file` as a character's that shows `shown`.
    fn read(file: &[u8], shown: &[SpriteId]) -> SpriteFileProgress {
        read_with_palettes(file, shown, Vec::new())
    }

    /// Reads `file` as a character's that shows `shown`, wanting the palettes at `wanted`.
    fn read_with_palettes(file: &[u8], shown: &[SpriteId], wanted: Vec<usize>) -> SpriteFileProgress {
        let mut progress = SpriteFileProgress::new(vec![PATH.to_string()], shown.to_vec(), wanted);
        let mut files = FileCache::new();
        for _ in 0..100 {
            if progress.advance(&mut files) {
                return progress;
            }
            for request in files.take_requests() {
                files.complete(request, FileAnswer::Found(file.into()));
            }
        }
        panic!("the read never ended")
    }

    #[test]
    fn nothing_is_decoded_before_the_fight_and_each_sprite_is_found() {
        let ids = [SpriteId::new(0, 0), SpriteId::new(0, 1), SpriteId::new(5, 0)];
        // One row of pixels each, a byte a pixel.
        let file = sprite_file_of_widths(&[(ids[0], 10), (ids[1], 20), (ids[2], 40)]);
        let progress = read(&file, &ids);
        assert!(ids.iter().all(|&id| progress.reader.lookup(id) == SpriteLookup::Held));
        assert!(!progress.holds_none());
        let lacking = read(&file, &[SpriteId::new(7, 7)]);
        assert!(lacking.holds_none());
    }

    /// An SFF v2 file of one sprite, `0,0`, one pixel of colour 1 on its first palette, and the
    /// palettes of `listed`, of 256 colours each, whose colour 1's red is given with each.
    fn listed_palettes_file(listed: &[(PaletteId, u8)]) -> Vec<u8> {
        const HEADER_LENGTH: usize = 512;
        const SIGNATURE: &[u8] = b"ElecbyteSpr\0";
        /// The file's version, 2.01, lowest part first.
        const VERSION: [u8; 4] = [0, 1, 0, 2];
        const VERSION_AT: usize = 12;
        const SPRITE_TABLE: usize = 36;
        const SPRITE_COUNT: usize = 40;
        const PALETTE_TABLE: usize = 44;
        const PALETTE_COUNT_AT: usize = 48;
        const LITERAL_DATA: usize = 52;
        const LITERAL_DATA_LENGTH: usize = 56;
        const TRANSLATED_DATA: usize = 60;
        const SPRITE_HEADER_LENGTH: usize = 28;
        /// Where a sprite's header has its size, colour depth and data.
        const SPRITE_WIDTH: usize = 4;
        const SPRITE_HEIGHT: usize = 6;
        const SPRITE_COLOR_DEPTH: usize = 15;
        const SPRITE_DATA_OFFSET: usize = 16;
        const SPRITE_DATA_LENGTH: usize = 20;
        const PALETTE_HEADER_LENGTH: usize = 16;
        /// Where a palette's header has its id, colours and data.
        const PALETTE_GROUP: usize = 0;
        const PALETTE_ITEM: usize = 2;
        const PALETTE_COLOR_COUNT: usize = 4;
        const PALETTE_DATA_OFFSET: usize = 8;
        const PALETTE_DATA_LENGTH: usize = 12;
        const COLOR_COUNT: usize = 256;
        /// Red, green, blue and an unused byte.
        const COLOR_STRIDE: usize = 4;
        /// Bits a pixel of an indexed sprite takes.
        const COLOR_DEPTH: u8 = 8;
        let put_u16 = |bytes: &mut Vec<u8>, at: usize, value: usize| {
            bytes[at..at + 2].copy_from_slice(&(value as u16).to_le_bytes())
        };
        let put_u32 = |bytes: &mut Vec<u8>, at: usize, value: usize| {
            bytes[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes())
        };
        let palette_table = HEADER_LENGTH + SPRITE_HEADER_LENGTH;
        let literal_data = palette_table + listed.len() * PALETTE_HEADER_LENGTH;
        let palette_length = COLOR_COUNT * COLOR_STRIDE;
        let pixel_offset = listed.len() * palette_length;
        let mut bytes = vec![0u8; literal_data];
        bytes[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
        bytes[VERSION_AT..VERSION_AT + VERSION.len()].copy_from_slice(&VERSION);
        put_u32(&mut bytes, SPRITE_TABLE, HEADER_LENGTH);
        put_u32(&mut bytes, SPRITE_COUNT, 1);
        put_u32(&mut bytes, PALETTE_TABLE, palette_table);
        put_u32(&mut bytes, PALETTE_COUNT_AT, listed.len());
        put_u32(&mut bytes, LITERAL_DATA, literal_data);
        put_u32(&mut bytes, LITERAL_DATA_LENGTH, pixel_offset + 1);
        put_u32(&mut bytes, TRANSLATED_DATA, literal_data + pixel_offset + 1);
        // The sprite: 1×1, raw, its data after the palettes', on the first palette.
        let sprite = HEADER_LENGTH;
        put_u16(&mut bytes, sprite + SPRITE_WIDTH, 1);
        put_u16(&mut bytes, sprite + SPRITE_HEIGHT, 1);
        bytes[sprite + SPRITE_COLOR_DEPTH] = COLOR_DEPTH;
        put_u32(&mut bytes, sprite + SPRITE_DATA_OFFSET, pixel_offset);
        put_u32(&mut bytes, sprite + SPRITE_DATA_LENGTH, 1);
        for (index, &(id, _)) in listed.iter().enumerate() {
            let header = palette_table + index * PALETTE_HEADER_LENGTH;
            put_u16(&mut bytes, header + PALETTE_GROUP, id.group as usize);
            put_u16(&mut bytes, header + PALETTE_ITEM, id.item as usize);
            put_u16(&mut bytes, header + PALETTE_COLOR_COUNT, COLOR_COUNT);
            put_u32(&mut bytes, header + PALETTE_DATA_OFFSET, index * palette_length);
            put_u32(&mut bytes, header + PALETTE_DATA_LENGTH, palette_length);
        }
        for &(_, red) in listed {
            let mut colors = vec![0u8; palette_length];
            colors[COLOR_STRIDE] = red;
            bytes.extend(colors);
        }
        bytes.push(1);
        bytes
    }

    #[test]
    fn every_palette_an_sff_v2_file_lists_is_read_for_a_remap() {
        let first = PaletteId::new(1, 1);
        let second_group = PaletteId::new(2, 1);
        let past_the_twelve = PaletteId::new(1, 13);
        let file = listed_palettes_file(&[(first, 10), (second_group, 20), (past_the_twelve, 30)]);
        let standing = SpriteId::new(0, 0);
        let mut progress = read_with_palettes(&file, &[standing], (0..PALETTE_COUNT).collect());
        let palettes = progress.take_character_palettes();
        assert_eq!(
            palettes.get(0).expect("1,1, one of the twelve").palette.color(1).red,
            10
        );
        let source = palettes
            .remap_source(progress.reader.palette_source_in(standing, &file))
            .expect("it is listed on 1,1");
        assert_eq!(source.id, first);
        for (destination, red) in [(second_group, 20), (past_the_twelve, 30)] {
            let remapped = palettes.remapped(source, destination).expect("read with the file");
            assert_eq!(remapped.color(1).red, red, "{destination:?}");
        }
        assert!(
            palettes.remapped(source, PaletteId::new(3, 1)).is_none(),
            "one it doesn't list"
        );
    }

    #[test]
    fn a_kept_source_decodes_each_sprite_as_often_as_asked_and_knows_the_largest() {
        let ids = [SpriteId::new(0, 0), SpriteId::new(0, 1)];
        let file = sprite_file_of_widths(&[(ids[0], 10), (ids[1], 20)]);
        let mut progress = read(&file, &ids);
        let palettes = Arc::new(CharacterPalettes::new(
            FIRST_PALETTE_SPRITES.map(|id| progress.reader.palette_source_of(id)),
        ));
        let reader = std::mem::replace(&mut progress.reader, SpriteFileReader::new(&[]));
        let mut source = CharacterSpriteSource::new(reader, file.into(), palettes, &ids);
        let largest = source.largest().expect("the larger of the two");
        assert_eq!(largest.size.width, 20);
        assert_eq!(largest.bytes(), 20);
        let later = source.decode(ids[1]).expect("read when it shows");
        assert_eq!(later.sprite.size.width, 20);
        assert_eq!(source.decode(ids[1]), Some(later), "and again, the same");
        assert!(source.decode(SpriteId::new(7, 7)).is_none(), "one the file lacks");
        assert!(source.lacks(SpriteId::new(7, 7)));
    }

    /// Reads the character at `chars/one/one.def` out of `files`.
    fn load_character(files: &[(&str, &[u8])]) -> LoadedCharacter {
        const GAME_WIDTH: u32 = 320;
        const MOST_FRAMES: usize = 100;
        let shown = vec![CharacterShown {
            character: 0,
            palette: 0,
        }];
        let mut loader = CharacterLoader::new("chars/one/one.def", shown, "data", GAME_WIDTH, mugen_text::NO_LANGUAGE);
        let mut cache = FileCache::new();
        for _ in 0..MOST_FRAMES {
            if let Progress::Done(loaded) = loader.poll(&mut cache).expect("a whole character") {
                return loaded;
            }
            for request in cache.take_requests() {
                let found = files.iter().find(|(path, _)| *path == request.path);
                let answer = found.map_or(FileAnswer::NotFound, |(_, bytes)| FileAnswer::Found((*bytes).into()));
                cache.complete(request, answer);
            }
        }
        panic!("the read never ended")
    }

    #[test]
    fn a_state_files_state_minus_1_is_kept_whole_over_the_commands_files() {
        let standing = sprite_file_of_widths(&[(SpriteId::new(0, 0), 10)]);
        let load = |second_state_file: &[u8]| {
            let character = load_character(&[
                (
                    "chars/one/one.def",
                    b"[Info]\nname = One\n[Files]\nsprite = one.sff\nanim = one.air\ncns = one.cns\nst = one.cns\n\
                      st1 = more.st\ncmd = one.cmd\n",
                ),
                ("chars/one/one.sff", &standing),
                ("chars/one/one.air", b"[Begin Action 0]\n0,0, 0,0, 5\n"),
                (
                    "chars/one/one.cns",
                    b"[Data]\nlife = 1000\n[Statedef 0]\n[State 0, 1]\ntype = Null\ntrigger1 = 1\n",
                ),
                ("chars/one/more.st", second_state_file),
                (
                    "chars/one/one.cmd",
                    b"[Statedef -1]\n[State -1, 1]\ntype = Null\ntrigger1 = 1\n[State -1, 2]\ntype = Null\ntrigger1 = 1\n",
                ),
            ]);
            let states = &character.data.states;
            // State 0's one controller is the first; the rest are state -1's.
            (1..states.controller_count() as u32)
                .map(|number| states.controller(number).kind)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            load(b"[Statedef -1]\n[State -1, 1]\ntype = Turn\ntrigger1 = 1\n"),
            [ControllerKind::Turn],
            "the state file's, and nothing of the commands file's"
        );
        assert_eq!(
            load(b""),
            [ControllerKind::Null, ControllerKind::Null],
            "the commands file's where no state file has one"
        );
    }

    #[test]
    fn state_files_are_looked_for_beside_the_character_then_the_root_the_motif_and_data() {
        let definition = CharacterDefinition::from_text(
            "chars/one/one.def",
            &TextFile::parse(
                "[Info]\nname = One\n[Files]\nsprite = one.sff\nanim = one.air\ncns = one.cns\nst = one.st\n",
            ),
            mugen_text::NO_LANGUAGE,
        )
        .expect("a definition");
        assert_eq!(
            state_file_candidates(&definition, "data/skin", "extra.st"),
            ["chars/one/extra.st", "extra.st", "data/skin/extra.st", "data/extra.st"]
        );
        assert_eq!(
            state_file_candidates(&definition, "data", "extra.st"),
            ["chars/one/extra.st", "extra.st", "data/extra.st"],
            "each place once"
        );
        assert!(without_commands().sections().is_empty(), "no commands without a file");
    }
}
