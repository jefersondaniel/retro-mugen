//! [`MotifLoader`]: the top of loading. It reads as the list of steps it
//! takes: the configuration, the motif it names, then the files of the
//! logo and title screens.

use std::sync::Arc;

use mugen_config::{Config, SettingsKey, CONFIG_PATH};
use mugen_file_system::FileCache;
use mugen_fonts::Font;
use mugen_geometry::CoordinateSpace;
use mugen_screens::{MotifFile, FONT_COUNT};
use mugen_sounds::SoundFile;
use mugen_sprites::SpriteFile;

use super::output::{motif_space, output_size};
use super::{
    ConfigFormat, FileNeed, FileStep, LoadError, LoadStep, LoadedConfig, LogoNeeds, MotifFormat, OptionsFonts,
    Progress, Slot, Storyboard, StoryboardStep, TitleFiles, TitleNeeds, TitleStep, WhenMissing,
};

/// Everything the motif's screens use: the logo, the title, the select and the
/// versus screens. Loaded once, then only read.
#[derive(Clone, Debug)]
pub struct MotifResources {
    pub config: Config,
    /// What the game's saved settings are kept under, from `mugen.cfg`'s bytes.
    pub settings_key: SettingsKey,
    pub motif: MotifFile,
    /// Where the motif is drawn on the output.
    pub space: CoordinateSpace,
    /// The sprites of the title background.
    pub title_sprites: Arc<SpriteFile>,
    /// The motif's sprites: what the select and versus screens' elements draw.
    pub motif_sprites: Arc<SpriteFile>,
    /// The sprites of the select background.
    pub select_sprites: Arc<SpriteFile>,
    /// The sprites of the versus background.
    pub versus_sprites: Arc<SpriteFile>,
    /// The sprites of the victory background.
    pub victory_sprites: Arc<SpriteFile>,
    /// The sprites of the options background.
    pub options_sprites: Arc<SpriteFile>,
    pub sounds: Option<Arc<SoundFile>>,
    /// The fonts the motif names, by their `fontN` number.
    pub fonts: [Option<Arc<Font>>; FONT_COUNT],
    /// The program's fonts the options screen writes with, sized for the output.
    pub options_fonts: OptionsFonts,
    pub logo: Option<Storyboard>,
}

impl MotifResources {
    fn new(config: LoadedConfig, motif: MotifFile, logo: Option<Storyboard>, title: TitleFiles) -> Self {
        let LoadedConfig { config, settings_key } = config;
        Self {
            space: motif_space(motif.local_size, config.game_size),
            config,
            settings_key,
            motif,
            title_sprites: title.sprites,
            motif_sprites: title.motif_sprites,
            select_sprites: title.select_sprites,
            versus_sprites: title.versus_sprites,
            victory_sprites: title.victory_sprites,
            options_sprites: title.options_sprites,
            sounds: title.sounds,
            fonts: title.fonts,
            options_fonts: title.options_fonts,
            logo,
        }
    }
}

/// Loads [`MotifResources`], a little more each frame. Each part moves into
/// the resources when loading ends, so the loader keeps no copy and can be
/// dropped.
pub struct MotifLoader {
    config: Slot<ConfigStep>,
    motif: Slot<MotifStep>,
    logo: Slot<StoryboardStep>,
    title: Slot<TitleStep>,
}

impl Default for MotifLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl MotifLoader {
    pub fn new() -> Self {
        Self {
            config: Slot::NotStarted,
            motif: Slot::NotStarted,
            logo: Slot::NotStarted,
            title: Slot::NotStarted,
        }
    }
}

impl MotifLoader {
    /// The key the game's saved settings are kept under, once `mugen.cfg` has been read and
    /// until loading ends. The motif `mugen.cfg` names is asked for only then, so loading ends a
    /// frame later at the earliest.
    pub fn settings_key(&self) -> Option<&SettingsKey> {
        match &self.config {
            Slot::Loaded(loaded) => Some(&loaded.settings_key),
            _ => None,
        }
    }
}

impl LoadStep for MotifLoader {
    type Output = MotifResources;

    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<MotifResources>, LoadError> {
        // 1. `mugen.cfg` says which motif to use.
        let Progress::Done(LoadedConfig { config, .. }) = self.config.poll_with(files, ConfigStep::new)? else {
            return Ok(Progress::Waiting);
        };
        // 2. The motif says what each screen needs.
        let Progress::Done(motif) = self.motif.poll_with(files, || MotifStep::new(config))? else {
            return Ok(Progress::Waiting);
        };
        // 3. The logo and the title screen load side by side: both are
        //    polled every frame.
        let logo_done = self
            .logo
            .poll_with(files, || {
                StoryboardStep::new(LogoNeeds::of(motif).storyboard, &config.language)
            })?
            .is_done();
        let title_done = self
            .title
            .poll_with(files, || {
                // The options screen's text is sized for the screen the motif is drawn on.
                let screen = output_size(&motif_space(motif.local_size, config.game_size));
                TitleStep::new(TitleNeeds::of(motif, screen.height))
            })?
            .is_done();
        if !(logo_done && title_done) {
            return Ok(Progress::Waiting);
        }
        // 4. Everything moves into the resources.
        Ok(Progress::Done(MotifResources::new(
            self.config.take_loaded(),
            self.motif.take_loaded(),
            self.logo.take_loaded(),
            self.title.take_loaded(),
        )))
    }
}

/// `mugen.cfg`, or the default settings when there is none.
struct ConfigStep(FileStep<ConfigFormat>);

impl ConfigStep {
    fn new() -> Self {
        let need = FileNeed::new("the configuration", vec![CONFIG_PATH.to_string()], WhenMissing::Skip);
        Self(FileStep::new(Some(need), ConfigFormat))
    }
}

impl LoadStep for ConfigStep {
    type Output = LoadedConfig;

    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<LoadedConfig>, LoadError> {
        Ok(self.0.poll(files)?.map(Option::unwrap_or_default))
    }
}

/// The motif `mugen.cfg` names, or `data/system.def` when that one is
/// missing. Loading fails without a motif.
struct MotifStep(FileStep<MotifFormat>);

impl MotifStep {
    fn new(config: &Config) -> Self {
        let candidates = vec![config.motif.clone(), Config::FALLBACK_MOTIF.to_string()];
        let need = FileNeed::new("the motif", candidates, WhenMissing::Fail);
        let format = MotifFormat {
            language: config.language.clone(),
        };
        Self(FileStep::new(Some(need), format))
    }
}

impl LoadStep for MotifStep {
    type Output = MotifFile;

    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<MotifFile>, LoadError> {
        Ok(self
            .0
            .poll(files)?
            .map(|motif| motif.expect("a missing motif fails loading")))
    }
}
