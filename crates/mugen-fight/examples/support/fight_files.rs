//! A character and a stage from a game folder, read at once, for what runs a fight without
//! a game around it: tests and benchmarks. A game reads them a part per frame.
//!
//! Files are asked of a [`FileSource`], so the same code runs where there is no file system: a
//! browser's page hands them over.

use std::path::{Path, PathBuf};

use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterDefinition, CharacterSize, PlayerConstants};
use mugen_commands::CommandList;
use mugen_fight::{FightData, FightScreenDefinition};
use mugen_geometry::Size;
use mugen_stages::StageDefinition;
use mugen_states::{StateFileCursor, StatesBuilder};
use mugen_text::{TextFile, ValueSource};

/// More lines than any one state has, as nothing here has to share a frame.
const ALL_AT_ONCE: usize = usize::MAX;

/// Where files come from.
pub trait FileSource {
    /// The bytes of the file at `path`, when it is there.
    fn read(&self, path: &Path) -> Option<Vec<u8>>;
}

/// The machine's own files.
pub struct DiskFiles;

impl FileSource for DiskFiles {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        std::fs::read(path).ok()
    }
}

pub fn read_text_from(source: &dyn FileSource, path: &Path) -> Result<TextFile, String> {
    source
        .read(path)
        .map(|bytes| TextFile::from_bytes(&bytes))
        .ok_or_else(|| format!("{} isn't there", path.display()))
}

pub fn read_text(path: &Path) -> Result<TextFile, String> {
    read_text_from(&DiskFiles, path)
}

/// The game's settings, which name its motif.
const SETTINGS_PATH: &str = "data/mugen.cfg";
/// The game's folder of shared files, where a file a character names is looked for last.
const DATA_FOLDER: &str = "data";

/// The folder of the motif the game's settings name, where a file a character names is looked
/// for after beside the character and in the game's folder: a game may keep the states its
/// characters share there. `None` when the settings name no motif.
pub fn motif_folder(source: &dyn FileSource, game: &Path) -> Option<PathBuf> {
    let settings = read_text_from(source, &game.join(SETTINGS_PATH)).ok()?;
    let motif = settings.section("Options")?.text("motif")?.replace('\\', "/");
    Path::new(&motif).parent().map(|folder| game.join(folder))
}

/// A text file a character in `folder` names, the first found of
/// [`named_file_candidates`].
pub fn read_named(
    source: &dyn FileSource,
    game: &Path,
    folder: &Path,
    motif_folder: Option<&Path>,
    written: &str,
) -> Result<TextFile, String> {
    let written = written.replace('\\', "/");
    named_file_candidates(game, folder, motif_folder, &written)
        .into_iter()
        .find_map(|path| source.read(&path))
        .map(|bytes| TextFile::from_bytes(&bytes))
        .ok_or_else(|| format!("{written} isn't there"))
}

/// Where a file a character in `folder` names as `written` is looked for, in order, each place
/// once: beside the character, in the game's folder, beside the game's motif, then in the game's
/// `data/`. So a copy beside the character wins over the game's shared ones. Follows Ikemen-GO's
/// order for the files a character names, which the game's own loader follows for common states.
pub fn named_file_candidates(game: &Path, folder: &Path, motif_folder: Option<&Path>, written: &str) -> Vec<PathBuf> {
    let data = game.join(DATA_FOLDER);
    let folders = [Some(folder), Some(game), motif_folder, Some(data.as_path())];
    let mut candidates: Vec<PathBuf> = Vec::new();
    for folder in folders.into_iter().flatten() {
        let path = folder.join(written);
        if !candidates.contains(&path) {
            candidates.push(path);
        }
    }
    candidates
}

/// What is read of a character, before it is put together.
pub struct CharacterText {
    pub definition: CharacterDefinition,
    pub constants: TextFile,
    pub commands: TextFile,
    pub state_files: Vec<TextFile>,
    pub actions: TextFile,
}

impl CharacterText {
    /// Reads every text file of the character whose `.def` is at `definition`.
    pub fn read(source: &dyn FileSource, game: &Path, definition: &Path) -> Result<Self, String> {
        let folder = definition.parent().ok_or("a .def has a folder")?;
        let path = definition.to_string_lossy().replace('\\', "/");
        let definition =
            CharacterDefinition::from_text(&path, &read_text_from(source, definition)?, mugen_text::NO_LANGUAGE)
                .ok_or_else(|| format!("{path} names too little"))?;
        let files = &definition.files;
        let constants_name = files.constants.as_deref().ok_or("it names no constants")?;
        let commands_name = files.commands.as_deref().ok_or("it names no commands")?;
        let motif_folder = motif_folder(source, game);
        let motif_folder = motif_folder.as_deref();
        let constants = read_named(source, game, folder, motif_folder, constants_name)?;
        let commands = read_named(source, game, folder, motif_folder, commands_name)?;
        let mut state_files = Vec::new();
        if files.states.is_empty() {
            return Err("it names no states".to_string());
        }
        for written in &files.states {
            state_files.push(read_named(source, game, folder, motif_folder, written)?);
        }
        state_files.push(commands.clone());
        if let Some(common) = &files.common_states {
            state_files.push(read_named(source, game, folder, motif_folder, common)?);
        }
        let actions = read_named(source, game, folder, motif_folder, &files.animation)?;
        Ok(Self {
            definition,
            constants,
            commands,
            state_files,
            actions,
        })
    }

    /// The character, for a game `game_width` wide, as a fight has it. What the computer knows of
    /// its moves isn't worked out: a fight never reads it.
    pub fn compile(self, game_width: u32) -> Result<CharacterData, String> {
        let local_size = self.definition.local_size;
        let constants = PlayerConstants::from_text(&self.constants, local_size.width, mugen_text::NO_LANGUAGE)?;
        let commands = CommandList::from_text(&self.commands, mugen_text::NO_LANGUAGE);
        let mut builder = StatesBuilder::new(&commands);
        for file in self.state_files {
            let mut cursor = StateFileCursor::new(file, true);
            builder
                .advance(&mut cursor, ALL_AT_ONCE)
                .map_err(|error| format!("{error}"))?;
        }
        let mut data = CharacterData::new(
            local_size,
            CharacterSize::from_text(&self.constants, mugen_text::NO_LANGUAGE),
            constants,
            AnimationFile::from_text(&self.actions),
            commands,
            builder.finish(),
            game_width,
        )
        .ok_or("it has no actions")?;
        data.name = self.definition.name;
        data.author = self.definition.author;
        data.version = self.definition.version;
        Ok(data)
    }
}

pub fn read_character(game: &Path, definition: &Path, game_width: u32) -> Result<CharacterData, String> {
    CharacterText::read(&DiskFiles, game, definition)?.compile(game_width)
}

/// What a fight between `first` and `second` reads, on a game of `game_size`.
pub struct FightFiles {
    pub stage: StageDefinition,
    pub fight_screen: FightScreenDefinition,
    pub first: CharacterData,
    pub second: CharacterData,
    pub game_size: Size,
}

impl FightFiles {
    pub fn data(&self) -> FightData<'_> {
        FightData::versus(
            &self.stage,
            &self.fight_screen,
            [&self.first, &self.second],
            self.game_size,
        )
    }
}

/// `chars/<name>/<name>.def`, the way a stock character is laid out.
pub fn stock_definition(game: &Path, name: &str) -> PathBuf {
    game.join("chars").join(name).join(format!("{name}.def"))
}

pub fn read_stage(game: &Path, file: &str) -> Result<StageDefinition, String> {
    read_stage_from(&DiskFiles, game, file)
}

pub fn read_stage_from(source: &dyn FileSource, game: &Path, file: &str) -> Result<StageDefinition, String> {
    let path = game.join("stages").join(file);
    Ok(StageDefinition::from_text(
        file,
        &read_text_from(source, &path)?,
        mugen_text::NO_LANGUAGE,
    ))
}
