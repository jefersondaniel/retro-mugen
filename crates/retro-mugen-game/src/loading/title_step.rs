//! [`TitleStep`]: the title screen's files, all loading side by side.

use std::sync::Arc;

use mugen_file_system::FileCache;
use mugen_fonts::Font;
use mugen_screens::FONT_COUNT;
use mugen_sounds::SoundFile;
use mugen_sprites::SpriteFile;

use super::{
    FileStep, FontStep, LoadError, LoadStep, OptionsFontStep, OptionsFonts, Progress, Slot, SoundFormat, SpriteFormat,
    TitleNeeds,
};

/// The files the title screen draws and plays from.
pub struct TitleFiles {
    pub sprites: Arc<SpriteFile>,
    pub motif_sprites: Arc<SpriteFile>,
    pub select_sprites: Arc<SpriteFile>,
    pub versus_sprites: Arc<SpriteFile>,
    pub victory_sprites: Arc<SpriteFile>,
    pub options_sprites: Arc<SpriteFile>,
    pub sounds: Option<Arc<SoundFile>>,
    pub fonts: [Option<Arc<Font>>; FONT_COUNT],
    pub options_fonts: OptionsFonts,
}

/// Loads the files of [`TitleNeeds`]. Every file is requested on the first
/// poll, so they all travel at once.
pub struct TitleStep {
    sprites: Slot<FileStep<SpriteFormat>>,
    motif_sprites: Slot<FileStep<SpriteFormat>>,
    select_sprites: Slot<FileStep<SpriteFormat>>,
    versus_sprites: Slot<FileStep<SpriteFormat>>,
    victory_sprites: Slot<FileStep<SpriteFormat>>,
    options_sprites: Slot<FileStep<SpriteFormat>>,
    sounds: Slot<FileStep<SoundFormat>>,
    fonts: [Slot<FontStep>; FONT_COUNT],
    options_fonts: Slot<OptionsFontStep>,
}

impl TitleStep {
    pub fn new(needs: TitleNeeds) -> Self {
        Self {
            sprites: Slot::Loading(FileStep::new(Some(needs.sprites), SpriteFormat)),
            motif_sprites: Slot::Loading(FileStep::new(needs.motif_sprites, SpriteFormat)),
            select_sprites: Slot::Loading(FileStep::new(needs.select_sprites, SpriteFormat)),
            versus_sprites: Slot::Loading(FileStep::new(needs.versus_sprites, SpriteFormat)),
            victory_sprites: Slot::Loading(FileStep::new(needs.victory_sprites, SpriteFormat)),
            options_sprites: Slot::Loading(FileStep::new(needs.options_sprites, SpriteFormat)),
            sounds: Slot::Loading(FileStep::new(needs.sounds, SoundFormat)),
            fonts: needs.fonts.map(|need| Slot::Loading(FontStep::new(need))),
            options_fonts: Slot::Loading(OptionsFontStep::new(needs.options_fonts)),
        }
    }
}

impl LoadStep for TitleStep {
    type Output = TitleFiles;

    fn poll(&mut self, files: &mut FileCache) -> Result<Progress<TitleFiles>, LoadError> {
        // `&=` polls every file each frame, even after one is found waiting.
        let mut done = self.sprites.poll(files)?.is_done();
        done &= self.motif_sprites.poll(files)?.is_done();
        done &= self.select_sprites.poll(files)?.is_done();
        done &= self.versus_sprites.poll(files)?.is_done();
        done &= self.victory_sprites.poll(files)?.is_done();
        done &= self.options_sprites.poll(files)?.is_done();
        done &= self.sounds.poll(files)?.is_done();
        for font in &mut self.fonts {
            done &= font.poll(files)?.is_done();
        }
        done &= self.options_fonts.poll(files)?.is_done();
        if !done {
            return Ok(Progress::Waiting);
        }
        let sprites = self
            .sprites
            .take_loaded()
            .expect("the sprite file is required: loading fails without it");
        let motif_sprites = self.motif_sprites.take_loaded().unwrap_or_else(|| sprites.clone());
        Ok(Progress::Done(TitleFiles {
            select_sprites: self
                .select_sprites
                .take_loaded()
                .unwrap_or_else(|| motif_sprites.clone()),
            versus_sprites: self
                .versus_sprites
                .take_loaded()
                .unwrap_or_else(|| motif_sprites.clone()),
            victory_sprites: self
                .victory_sprites
                .take_loaded()
                .unwrap_or_else(|| motif_sprites.clone()),
            options_sprites: self
                .options_sprites
                .take_loaded()
                .unwrap_or_else(|| motif_sprites.clone()),
            motif_sprites,
            sprites,
            sounds: self.sounds.take_loaded(),
            fonts: self.fonts.each_mut().map(Slot::take_loaded),
            options_fonts: self.options_fonts.take_loaded(),
        }))
    }
}
