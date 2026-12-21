//! [`ScreenImages`]: the engine images one screen shows, in an atlas of its
//! own.

use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_fonts::Font as MugenFont;
use mugen_sprites::{Palette as SpritePalette, Sprite, SpriteFile, SpriteId, SpritePixels};

use crate::images::illustrations::Illustration;
use crate::images::letter_sprites::{LetterImages, LetterSprites};
use crate::images::palette_cache::PaletteCache;
use crate::images::screen_fonts::ScreenFonts;
use crate::images::sprite_images::SpriteFileImages;
use crate::images::sprite_texture::{ItemSource, SpriteTexture};
use crate::images::true_color::true_color_image;
use crate::images::warm_up::WarmUp;
use crate::images::{indexed_image_view, DecodeBuffer, SharedFonts};

/// The colour channel value of the plain white image rectangles are drawn
/// with.
const WHITE_CHANNEL: u8 = u8::MAX;

/// Bytes per pixel of an RGBA image.
const RGBA_BYTES: usize = 4;

/// The images of one screen: its sprites and a plain white image, all in
/// one engine atlas so they draw in few batches, and the fonts it writes with. Every image is
/// made the first time it is asked for and uploaded by [`warm_up`]; ask for
/// all of them before the screen first shows. [`destroy`] frees them all
/// at once, with every item still showing them.
///
/// [`warm_up`]: ScreenImages::warm_up
/// [`destroy`]: ScreenImages::destroy
pub struct ScreenImages {
    atlas: Atlas,
    /// Few files are in use at a time, so a list searched by address is
    /// cheaper than a map.
    sprite_files: Vec<SpriteFileImages>,
    fonts: ScreenFonts,
    /// The sprites of the letters its turned texts write, a letter at a time.
    letters: LetterSprites,
    /// A 1×1 white image, tinted to fill rectangles.
    white: Option<ItemSource>,
    /// The palettes of sprites that came on their own: most are shared by thousands of them,
    /// and making a palette costs a low-end CPU more than making a variant with it.
    palettes: PaletteCache,
    warm_up: WarmUp,
    /// What the screen's sprites are decoded into, one after another.
    decode_buffer: DecodeBuffer,
    #[cfg(test)]
    file_searches: usize,
}

/// One of a screen's sprite files, found once by [`ScreenImages::bind`]. A screen's files are
/// only ever added to, so it stays the same file while the screen's images exist.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct BoundSpriteFile(usize);

impl ScreenImages {
    /// The images of a new screen. What is told of its fonts goes to `shared_fonts`, the run's.
    pub fn new(renderer: &mut Renderer, shared_fonts: &SharedFonts) -> anyhow::Result<Self> {
        Ok(Self {
            atlas: renderer.create_atlas()?,
            sprite_files: Vec::new(),
            fonts: ScreenFonts::new(shared_fonts.clone()),
            letters: LetterSprites::default(),
            white: None,
            palettes: PaletteCache::default(),
            warm_up: WarmUp::default(),
            decode_buffer: DecodeBuffer::default(),
            #[cfg(test)]
            file_searches: 0,
        })
    }

    /// A sprite ready to draw with `mask`, made the first time. Absent when
    /// the sprite is missing or can't be decoded.
    pub fn sprite(
        &mut self,
        renderer: &mut Renderer,
        file: &Arc<SpriteFile>,
        id: SpriteId,
        mask: MaskPolicy,
    ) -> anyhow::Result<Option<SpriteTexture>> {
        let bound = self.bind(file);
        self.bound_sprite(renderer, bound, id, mask)
    }

    /// The images of `file`, found or made once, for a view that draws from it every tick to
    /// pass to [`Self::bound_sprite`]: how many other files the screen has then costs nothing.
    pub(crate) fn bind(&mut self, file: &Arc<SpriteFile>) -> BoundSpriteFile {
        #[cfg(test)]
        {
            self.file_searches += 1;
        }
        let index = match self.sprite_files.iter().position(|images| images.holds(file)) {
            Some(index) => index,
            None => {
                self.sprite_files.push(SpriteFileImages::new(file, self.atlas));
                self.sprite_files.len() - 1
            }
        };
        BoundSpriteFile(index)
    }

    /// As [`Self::sprite`], from a file bound before.
    pub(crate) fn bound_sprite(
        &mut self,
        renderer: &mut Renderer,
        bound: BoundSpriteFile,
        id: SpriteId,
        mask: MaskPolicy,
    ) -> anyhow::Result<Option<SpriteTexture>> {
        let found = self.sprite_files[bound.0].texture(renderer, id, mask, &mut self.decode_buffer)?;
        // Each texture is added once, when it is made: no search through those made before.
        Ok(found.map(|found| {
            if found.made_now {
                self.warm_up.add_new(found.texture.source);
            }
            found.texture
        }))
    }

    /// How many times a sprite file has been looked for among the screen's.
    #[cfg(test)]
    pub(crate) fn file_searches(&self) -> usize {
        self.file_searches
    }

    /// Makes the image of a sprite that came on its own, with a texture for each of
    /// `palettes`. A sprite without pixels has none. A true-colour sprite has one
    /// texture for all of them.
    pub fn add_sprite(
        &mut self,
        renderer: &mut Renderer,
        sprite: Sprite,
        palettes: &[Arc<SpritePalette>],
        mask: MaskPolicy,
    ) -> anyhow::Result<Vec<SpriteTexture>> {
        if sprite.size.width == 0 || sprite.size.height == 0 {
            self.decode_buffer.give_back_unmade(sprite);
            return Ok(Vec::new());
        }
        let size = Vec2::new(sprite.size.width as f32, sprite.size.height as f32);
        let axis = Vec2::new(sprite.axis.x as f32, sprite.axis.y as f32);
        let mut sources = Vec::with_capacity(palettes.len());
        match sprite.pixels {
            SpritePixels::Indexed {
                indices, largest_index, ..
            } => {
                let view = indexed_image_view(sprite.size, &indices, largest_index)?;
                let image = renderer.create_indexed_image_in_from_view(self.atlas, view)?;
                self.decode_buffer.give_back(indices);
                for palette in palettes {
                    let key = self.palettes.add(palette)?;
                    let variant = renderer.palette_variant(image, self.palettes.engine(key), mask)?;
                    let source = ItemSource::PaletteVariant(variant);
                    if !sources.contains(&source) {
                        self.warm_up.add_new(source);
                    }
                    sources.push(source);
                }
            }
            SpritePixels::TrueColor { rgba } => {
                let data = true_color_image(sprite.size.width, sprite.size.height, rgba)?;
                let source = ItemSource::Image(renderer.create_image_in(self.atlas, data)?);
                self.warm_up.add_new(source);
                sources.resize(palettes.len(), source);
            }
        }
        Ok(sources
            .into_iter()
            .map(|source| SpriteTexture { source, size, axis })
            .collect())
    }

    /// `character`'s glyph in `font` through colour bank `bank`, as a turned text draws it: the
    /// glyph's sprite, with its axis, made the first time and found again without allocating.
    /// `None` when the bank has no glyph for it.
    pub(crate) fn letter(
        &mut self,
        renderer: &mut Renderer,
        font: &Arc<MugenFont>,
        bank: i32,
        character: char,
    ) -> anyhow::Result<Option<SpriteTexture>> {
        let images = LetterImages {
            atlas: self.atlas,
            palettes: &mut self.palettes,
            warm_up: &mut self.warm_up,
        };
        self.letters.letter(renderer, images, font, bank, character)
    }

    /// The engine fonts of the fonts this screen writes with.
    pub(crate) fn fonts(&mut self) -> &mut ScreenFonts {
        &mut self.fonts
    }

    /// A 1×1 white image, made the first time. Opaque, so premultiplying it changes nothing and
    /// neither does its filter; made as true-colour sprites are, so that what it fills batches
    /// with them on the atlas page they share.
    pub(crate) fn white(&mut self, renderer: &mut Renderer) -> anyhow::Result<ItemSource> {
        if let Some(white) = self.white {
            return Ok(white);
        }
        let image = renderer.create_image_in(self.atlas, true_color_image(1, 1, vec![WHITE_CHANNEL; RGBA_BYTES])?)?;
        let white = ItemSource::Image(image);
        self.white = Some(white);
        self.warm_up.add(white);
        Ok(white)
    }

    /// `illustration` made no larger than `side` pixels, shrunk once now, with the pixels it
    /// covers averaged, to be drawn at that size, or drawn larger when it is smaller: a picture
    /// of its own, premultiplied and sampled linearly as a true-colour sprite is. Each call makes
    /// it again, for a view that makes it once.
    pub(crate) fn illustration(
        &mut self,
        renderer: &mut Renderer,
        illustration: Illustration,
        side: u32,
    ) -> anyhow::Result<SpriteTexture> {
        let pixels = illustration.pixels_within(side)?;
        let data = ImageData::premultiplied_rgba8(pixels.size.width, pixels.size.height, pixels.rgba)?
            .with_filter(TextureFilter::Linear);
        let source = ItemSource::Image(renderer.create_image_in(self.atlas, data)?);
        self.warm_up.add_new(source);
        Ok(SpriteTexture {
            source,
            size: Vec2::new(pixels.size.width as f32, pixels.size.height as f32),
            axis: Vec2::ZERO,
        })
    }

    /// Asks the warm-up to upload, with the images, what a mesh of `source` wrapping as `wrap`
    /// samples, which can be a copy of the image made for that wrap.
    pub(crate) fn warm_up_mesh(&mut self, source: ItemSource, wrap: MeshWrap) {
        self.warm_up.add_mesh(source, wrap);
    }

    /// Asks this frame's render to upload the images made so far. True
    /// while the renderer has not caught up: the program then keeps showing
    /// what it shows and holds the game, so a screen's first frames are not
    /// slowed by uploads.
    pub fn warm_up(&mut self, renderer: &mut Renderer) -> bool {
        self.warm_up.advance(renderer)
    }

    /// Stops the warm-up: images asked for from now on upload when they arrive, as once a warm-up
    /// has finished.
    pub(crate) fn end_warm_up(&mut self) {
        self.warm_up.finish();
    }

    /// What the screen's atlas takes, pages and images too large for one.
    pub(crate) fn atlas_bytes(&self, renderer: &Renderer) -> u64 {
        renderer
            .atlas_memory(self.atlas)
            .map_or(0, |memory| memory.total_bytes())
    }

    /// What the engine holds for the screen: its atlas, and its fonts' pages and faces.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> u64 {
        self.atlas_bytes(renderer) + self.fonts.held_bytes()
    }

    /// Frees every image and font, with the palette variants and items showing them.
    pub fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.fonts.destroy(renderer)?;
        renderer.destroy_atlas(self.atlas)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use engine::RendererConfig;

    use super::*;
    use crate::views::tests::sprite_file_bytes_of_sizes;

    fn sprite(image: i32) -> SpriteId {
        SpriteId::new(0, image)
    }

    /// The side of the one sprite with pixels.
    const SIDE: u16 = 24;

    #[test]
    fn the_decode_buffer_stays_with_the_screen_past_a_sprite_missing_or_of_no_pixels() {
        let mut renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(RendererConfig::default())
            .unwrap();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default()).unwrap();
        // The first sprite, of no data, links to itself: it shows nothing.
        let bytes = sprite_file_bytes_of_sizes(&[(sprite(1), 0, 0), (sprite(0), SIDE, SIDE)]);
        let file = Arc::new(SpriteFile::parse(bytes.into()).unwrap());
        let mask = MaskPolicy::Index0Transparent;
        assert!(images.sprite(&mut renderer, &file, sprite(0), mask).unwrap().is_some());
        let kept = images.decode_buffer.held().as_ptr();
        assert!(
            images.decode_buffer.held().capacity() > 0,
            "the sprite's indices came back"
        );

        for absent_or_empty in [sprite(7), sprite(1)] {
            assert!(images
                .sprite(&mut renderer, &file, absent_or_empty, mask)
                .unwrap()
                .is_none());
            assert_eq!(images.decode_buffer.held().as_ptr(), kept, "{absent_or_empty:?}");
        }
    }
}
