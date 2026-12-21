//! File formats: the strategies that turn a file's bytes into data. Where
//! a file is searched for is decided elsewhere (by a [`FileNeed`]); a
//! format only knows how to read the file once it is found.
//!
//! [`FileNeed`]: super::FileNeed

use std::sync::Arc;

use mugen_animations::AnimationFile;
use mugen_characters::CharacterDefinition;
use mugen_config::{Config, SettingsKey};
use mugen_fight::FightScreenDefinition;
use mugen_file_system::{join, parent_folder, FileBytes};
use mugen_fonts::{FontFile, FontVersion2Definition, FontVersion2Kind};
use mugen_screens::{MotifFile, StoryboardDefinition};
use mugen_sounds::SoundFile;
use mugen_sprites::{Palette, SpriteFile};
use mugen_stages::StageDefinition;
use mugen_text::TextFile;

/// How the bytes of one kind of file become data.
pub trait FileFormat {
    type Output;

    /// Whether the data keeps reading the file's bytes after it is built.
    /// Sprite and sound files do: they decode an entry the first time it
    /// is used, from the same bytes. Every other file is read once, and
    /// the cache releases its bytes right after.
    const KEEPS_BYTES: bool;

    /// Reads the file found at `path`. The error says what is wrong.
    fn read(&self, path: &str, bytes: FileBytes) -> Result<Self::Output, String>;
}

/// `mugen.cfg`.
pub struct ConfigFormat;

/// `mugen.cfg` read, and the key its game's saved settings are kept under, which only its bytes
/// give.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct LoadedConfig {
    pub config: Config,
    pub settings_key: SettingsKey,
}

impl FileFormat for ConfigFormat {
    type Output = LoadedConfig;
    const KEEPS_BYTES: bool = false;

    fn read(&self, _path: &str, bytes: FileBytes) -> Result<LoadedConfig, String> {
        Ok(LoadedConfig {
            config: Config::from_text(&TextFile::from_bytes(&bytes)),
            settings_key: SettingsKey::of_config(&bytes),
        })
    }
}

/// A motif's `system.def`, read in the configured language.
pub struct MotifFormat {
    pub language: String,
}

impl FileFormat for MotifFormat {
    type Output = MotifFile;
    const KEEPS_BYTES: bool = false;

    fn read(&self, path: &str, bytes: FileBytes) -> Result<MotifFile, String> {
        Ok(MotifFile::from_text(
            path,
            &TextFile::from_bytes(&bytes),
            &self.language,
        ))
    }
}

/// A storyboard `.def` file, read in the configured language.
pub struct StoryboardFormat {
    pub language: String,
}

impl FileFormat for StoryboardFormat {
    type Output = StoryboardDefinition;
    const KEEPS_BYTES: bool = false;

    fn read(&self, path: &str, bytes: FileBytes) -> Result<StoryboardDefinition, String> {
        Ok(StoryboardDefinition::from_text(
            path,
            &TextFile::from_bytes(&bytes),
            &self.language,
        ))
    }
}

/// A fight's stage's `.def` file, read in the configured language, its camera with `mugen.cfg`'s
/// `[Misc] ForceStageZoomout` applied.
pub struct StageFormat {
    pub language: String,
    /// `[Misc] ForceStageZoomout`, as [`Config::forced_stage_zoom_out`] reads it.
    ///
    /// [`Config::forced_stage_zoom_out`]: mugen_config::Config::forced_stage_zoom_out
    pub forced_zoom_out: Option<f32>,
}

impl FileFormat for StageFormat {
    type Output = StageDefinition;
    const KEEPS_BYTES: bool = false;

    fn read(&self, path: &str, bytes: FileBytes) -> Result<StageDefinition, String> {
        let mut stage = StageDefinition::from_text(path, &TextFile::from_bytes(&bytes), &self.language);
        stage.camera.force_zoom_out(self.forced_zoom_out);
        Ok(stage)
    }
}

/// `fight.def`, read in the configured language.
pub struct FightScreenFormat {
    pub language: String,
}

impl FileFormat for FightScreenFormat {
    type Output = FightScreenDefinition;
    const KEEPS_BYTES: bool = false;

    fn read(&self, path: &str, bytes: FileBytes) -> Result<FightScreenDefinition, String> {
        Ok(FightScreenDefinition::from_localized_text(
            path,
            &TextFile::from_bytes(&bytes),
            &self.language,
        ))
    }
}

/// A character's `.def` file, read in the configured language.
pub struct CharacterDefinitionFormat {
    pub language: String,
}

impl FileFormat for CharacterDefinitionFormat {
    type Output = CharacterDefinition;
    const KEEPS_BYTES: bool = false;

    fn read(&self, path: &str, bytes: FileBytes) -> Result<CharacterDefinition, String> {
        CharacterDefinition::from_text(path, &TextFile::from_bytes(&bytes), &self.language)
            .ok_or_else(|| "it doesn't name its sprites and actions".to_string())
    }
}

/// A character's `.air` file.
pub struct ActionsFormat;

impl FileFormat for ActionsFormat {
    type Output = AnimationFile;
    const KEEPS_BYTES: bool = false;

    fn read(&self, _path: &str, bytes: FileBytes) -> Result<AnimationFile, String> {
        Ok(AnimationFile::from_text(&TextFile::from_bytes(&bytes)))
    }
}

/// A text file whose reader needs more than it can know from the file alone, such as a
/// character's commands, which its states refer to by name.
pub struct TextFormat;

impl FileFormat for TextFormat {
    type Output = TextFile;
    const KEEPS_BYTES: bool = false;

    fn read(&self, _path: &str, bytes: FileBytes) -> Result<TextFile, String> {
        Ok(TextFile::from_bytes(&bytes))
    }
}

/// An `.act` palette.
pub struct PaletteFormat;

impl FileFormat for PaletteFormat {
    type Output = Palette;
    const KEEPS_BYTES: bool = false;

    fn read(&self, _path: &str, bytes: FileBytes) -> Result<Palette, String> {
        Palette::from_act(&bytes).ok_or_else(|| "it is too short to hold a palette".to_string())
    }
}

/// An SFF sprite file. Only its index is read now.
pub struct SpriteFormat;

impl FileFormat for SpriteFormat {
    type Output = Arc<SpriteFile>;
    const KEEPS_BYTES: bool = true;

    fn read(&self, _path: &str, bytes: FileBytes) -> Result<Arc<SpriteFile>, String> {
        SpriteFile::parse(bytes)
            .map(Arc::new)
            .map_err(|error| error.to_string())
    }
}

/// An SND sound file. Only its index is read now.
pub struct SoundFormat;

impl FileFormat for SoundFormat {
    type Output = Arc<SoundFile>;
    const KEEPS_BYTES: bool = true;

    fn read(&self, _path: &str, bytes: FileBytes) -> Result<Arc<SoundFile>, String> {
        SoundFile::parse(bytes).map(Arc::new).map_err(|error| error.to_string())
    }
}

/// What a font file named in a motif holds.
pub enum FontFileContents {
    /// An FNT v1 file: the whole font.
    Version1(FontFile),
    /// An FNT v2 `.def` file: its glyphs are in the file it names, a sprite
    /// file or a TrueType file.
    Version2 {
        definition: FontVersion2Definition,
        /// The file it names, next to the `.def` file.
        glyphs_path: String,
    },
}

/// A font file named in a motif: FNT v1, or an FNT v2 `.def`.
pub struct FontFormat;

impl FileFormat for FontFormat {
    type Output = FontFileContents;
    const KEEPS_BYTES: bool = false;

    fn read(&self, path: &str, bytes: FileBytes) -> Result<FontFileContents, String> {
        if FontFile::is_version1(&bytes) {
            return FontFile::from_version1(&bytes)
                .map(FontFileContents::Version1)
                .map_err(|error| error.to_string());
        }
        let definition = FontFile::read_version2_definition(&bytes).map_err(|error| error.to_string())?;
        let written = match &definition.kind {
            FontVersion2Kind::Bitmap { sprite_file } => sprite_file,
            FontVersion2Kind::TrueType { font_file, .. } => font_file,
        };
        let glyphs_path = join(parent_folder(path), written);
        Ok(FontFileContents::Version2 {
            definition,
            glyphs_path,
        })
    }
}

/// The sprite file of an FNT v2 font. Every glyph is decoded into the font
/// at once, so the sprite file's bytes are not kept.
pub struct FontSpritesFormat {
    pub definition: FontVersion2Definition,
}

impl FileFormat for FontSpritesFormat {
    type Output = FontFile;
    const KEEPS_BYTES: bool = false;

    fn read(&self, _path: &str, bytes: FileBytes) -> Result<FontFile, String> {
        let sprites = SpriteFile::parse(bytes).map_err(|error| error.to_string())?;
        FontFile::from_version2(&self.definition, &sprites).map_err(|error| error.to_string())
    }
}

/// A TrueType font file, kept whole: whoever draws the text reads its outlines.
pub struct TrueTypeFormat;

impl FileFormat for TrueTypeFormat {
    type Output = FileBytes;
    const KEEPS_BYTES: bool = false;

    fn read(&self, _path: &str, bytes: FileBytes) -> Result<FileBytes, String> {
        Ok(bytes)
    }
}
