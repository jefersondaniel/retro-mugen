//! [`ScreenImages`]: the engine images one screen shows, in an atlas of its
//! own.

use std::sync::Arc;

use engine::prelude::*;
use engine::{AtlasConfig, Renderer};
use mugen_fonts::Font as MugenFont;
use mugen_sprites::{Palette as SpritePalette, Sprite, SpriteFile, SpriteId, SpritePixels};

use crate::images::gpu_budget::no_longer_kept;
use crate::images::illustrations::Illustration;
use crate::images::letter_sprites::{LetterImages, LetterSprites};
use crate::images::palette_cache::PaletteCache;
use crate::images::screen_fonts::ScreenFonts;
use crate::images::sprite_images::{HeldSprite, SpriteFileImages};
use crate::images::sprite_texture::{HeldPart, ItemSource, SpriteTexture};
use crate::images::sprite_use::SpriteUse;
use crate::images::true_color::{drawn_true_color_image, true_color_image};
use crate::images::warm_up::WarmUp;
use crate::images::{indexed_image_view, DecodeBuffer, SharedFonts};

/// The colour channel value of the plain white image rectangles are drawn
/// with.
const WHITE_CHANNEL: u8 = u8::MAX;

/// Bytes per pixel of an RGBA image.
const RGBA_BYTES: usize = 4;

/// Texels on a side of the atlas's pages: the smallest there are. A larger image has a texture of
/// its own, of its size alone, and so has a sprite of more than a quarter of a side
/// ([`SpriteFileImages`]): on a page of 2048 texels, a true-colour picture of 1280 by 720 took
/// 8 MiB or more for its 3.5. Images let go of also give their memory back sooner from smaller
/// pages.
pub(crate) const SCREEN_PAGE_SIZE: u32 = AtlasConfig::SMALLEST_PAGE_SIZE;

/// The part of what a screen may keep that the images asked for last always have, one in this
/// many, however much the screen draws: a counter's digits or a short animation aren't read again
/// from their file each time they change.
const LATELY_ASKED_PART: u64 = 8;

/// The most a screen may be allowed to keep for its large true-colour sprites to be held by the GPU
/// alone. A device that may keep more has the memory for both, and drawing one the GPU let go of
/// then costs it no decode. Our own choice: about 550 MiB free.
const MOST_ONLY_ON_THE_GPU: u64 = 160 * 1024 * 1024;

/// The images of one screen: its sprites and a plain white image, the small ones in
/// one engine atlas so they draw in few batches, and the fonts it writes with. Every image is
/// made the first time it is asked for and uploaded by [`warm_up`]; [`prepare`] all of them
/// before the screen first shows. [`destroy`] frees them all
/// at once, with every item still showing them.
///
/// A screen that may keep only so much ([`with_allowance`]) prepares what fits, and makes the rest
/// when it shows. Then [`fit`], once a frame, lets go of the sprites asked for longest ago that no
/// item draws. What it draws is never left out.
///
/// [`warm_up`]: ScreenImages::warm_up
/// [`prepare`]: ScreenImages::prepare
/// [`with_allowance`]: ScreenImages::with_allowance
/// [`fit`]: ScreenImages::fit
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
    /// What its atlas may take before it stops preparing sprites and lets go of some.
    allowance: u64,
    /// How many sprites have been asked for: what says which was asked for longest ago.
    asked: u64,
    /// How many had been when it last [`fit`](Self::fit).
    asked_at_fit: u64,
    /// Whether it has had to let go of sprites: what it prepared from then on would push out what
    /// it prepared before, which shows sooner.
    lets_go: bool,
    /// The sprites it holds, listed again each time some are to go: kept for its room.
    held: Vec<HeldSprite>,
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
            atlas: renderer.create_atlas_with(AtlasConfig {
                page_size: SCREEN_PAGE_SIZE,
            })?,
            sprite_files: Vec::new(),
            fonts: ScreenFonts::new(shared_fonts.clone()),
            letters: LetterSprites::default(),
            white: None,
            palettes: PaletteCache::default(),
            warm_up: WarmUp::default(),
            decode_buffer: DecodeBuffer::default(),
            allowance: u64::MAX,
            asked: 0,
            asked_at_fit: 0,
            lets_go: false,
            held: Vec::new(),
            #[cfg(test)]
            file_searches: 0,
        })
    }

    /// The same images, whose atlas may take `allowance` bytes beyond what the screen draws.
    pub(crate) fn with_allowance(mut self, allowance: u64) -> Self {
        self.allowance = allowance;
        self
    }

    /// Whether to prepare another sprite: its atlas takes less than it may, and always has.
    pub(crate) fn has_room(&self, renderer: &Renderer) -> bool {
        self.allowance == u64::MAX || !self.lets_go && self.atlas_bytes(renderer) < self.allowance
    }

    /// Whether only the GPU holds the pixels of its large true-colour sprites, which are read from
    /// their file again if they are needed: where memory is short enough to bound the screen.
    fn reads_again(&self) -> bool {
        self.allowance <= MOST_ONLY_ON_THE_GPU
    }

    /// Makes a sprite ahead, so that no frame does, unless there is no room to keep it: it is then
    /// made when it is first asked for.
    pub(crate) fn prepare(
        &mut self,
        renderer: &mut Renderer,
        file: &Arc<SpriteFile>,
        id: SpriteId,
        drawn: impl Into<SpriteUse>,
    ) -> anyhow::Result<()> {
        if self.has_room(renderer) {
            self.sprite(renderer, file, id, drawn)?;
        }
        Ok(())
    }

    /// Lets go of the sprites asked for longest ago that no item draws, shown or hidden, until the
    /// atlas takes what it may. Called between frames of the screen, when every texture given out
    /// is on an item: one kept anywhere else is asked for again before it is drawn.
    pub(crate) fn fit(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        // An item that shows another sprite asks for it, made now or before, and leaves its last.
        let unchanged = std::mem::replace(&mut self.asked_at_fit, self.asked) == self.asked;
        if unchanged || self.atlas_bytes(renderer) <= self.allowance {
            return Ok(());
        }
        self.lets_go = true;
        self.held.clear();
        for (file, images) in self.sprite_files.iter().enumerate() {
            images.list_held(file, &mut self.held);
        }
        self.held.sort_unstable_by_key(|held| held.last_asked);
        let mut lately_asked = 0;
        while let Some(last) = self.held.last() {
            lately_asked += last.bytes;
            if lately_asked > self.allowance / LATELY_ASKED_PART {
                break;
            }
            self.held.pop();
        }
        for held in &self.held {
            self.sprite_files[held.file].let_go_if_unused(renderer, held.image, &mut self.warm_up)?;
            if self.atlas_bytes(renderer) <= self.allowance {
                break;
            }
        }
        Ok(())
    }

    /// A sprite ready to draw as `drawn` says, made the first time. Absent when
    /// the sprite is missing or can't be decoded.
    pub fn sprite(
        &mut self,
        renderer: &mut Renderer,
        file: &Arc<SpriteFile>,
        id: SpriteId,
        drawn: impl Into<SpriteUse>,
    ) -> anyhow::Result<Option<SpriteTexture>> {
        let bound = self.bind(file);
        self.bound_sprite(renderer, bound, id, drawn)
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
        drawn: impl Into<SpriteUse>,
    ) -> anyhow::Result<Option<SpriteTexture>> {
        self.asked += 1;
        let read_again = self.reads_again();
        let found = self.sprite_files[bound.0].texture(
            renderer,
            id,
            drawn.into(),
            read_again,
            &mut self.decode_buffer,
            self.asked,
        )?;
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
        let mut held = HeldPart::whole(size);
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
            SpritePixels::TrueColor { rgba, opaque } => {
                let (part, data) = drawn_true_color_image(sprite.size, rgba, opaque)?;
                held = part;
                let source = ItemSource::Image(renderer.create_image_in(self.atlas, data)?);
                self.warm_up.add_new(source);
                sources.resize(palettes.len(), source);
            }
        }
        Ok(sources
            .into_iter()
            .map(|source| SpriteTexture {
                source,
                size,
                axis,
                held,
            })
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
        let image = renderer.create_image_in(
            self.atlas,
            true_color_image(1, 1, vec![WHITE_CHANNEL; RGBA_BYTES], true)?,
        )?;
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
        let size = Vec2::new(pixels.size.width as f32, pixels.size.height as f32);
        Ok(SpriteTexture {
            source,
            size,
            axis: Vec2::ZERO,
            held: HeldPart::whole(size),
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

    /// Asks this frame's render to upload the images made so far of a screen still being made,
    /// which nothing waits for.
    pub(crate) fn send(&mut self, renderer: &mut Renderer) {
        self.warm_up.send(renderer);
    }

    /// Stops the warm-up: images asked for from now on upload when they arrive, as once a warm-up
    /// has finished.
    pub(crate) fn end_warm_up(&mut self) {
        self.warm_up.finish();
    }

    /// What the screen's images take: its atlas, and the sprites with a texture of their own.
    pub(crate) fn atlas_bytes(&self, renderer: &Renderer) -> u64 {
        let atlas = renderer
            .atlas_memory(self.atlas)
            .map_or(0, |memory| memory.total_bytes());
        let own_textures: u64 = self.sprite_files.iter().map(SpriteFileImages::own_texture_bytes).sum();
        atlas + own_textures
    }

    /// What the engine holds for the screen: its atlas, and its fonts' pages and faces.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> u64 {
        self.atlas_bytes(renderer) + self.fonts.held_bytes()
    }

    /// Frees every image and font, with the palette variants and items showing them.
    pub fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        let only_on_the_gpu = self.sprite_files.iter().map(SpriteFileImages::only_on_the_gpu).sum();
        self.fonts.destroy(renderer)?;
        for images in self.sprite_files {
            images.destroy_own_textures(renderer)?;
        }
        renderer.destroy_atlas(self.atlas)?;
        no_longer_kept(renderer, only_on_the_gpu);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use engine::{RendererBackendCaps, RendererConfig};
    use mugen_geometry::IVec2;

    use super::*;
    use crate::views::tests::{
        sprite_file_bytes_of_sizes, sprite_file_with_true_color, WrittenSprite, WrittenTrueColorSprite,
    };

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

    fn renderer() -> Renderer {
        engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(RendererConfig::default())
            .unwrap()
    }

    /// A side no atlas page takes, so that each image has a texture of its own and its bytes are
    /// the atlas's.
    const LARGE_SIDE: u16 = SCREEN_PAGE_SIZE as u16;
    const LARGE_BYTES: u64 = LARGE_SIDE as u64 * LARGE_SIDE as u64;

    /// A file of `count` sprites, each [`LARGE_SIDE`] square.
    fn large_sprites(count: i32) -> Arc<SpriteFile> {
        let sizes: Vec<_> = (0..count)
            .map(|image| (sprite(image), LARGE_SIDE, LARGE_SIDE))
            .collect();
        Arc::new(SpriteFile::parse(sprite_file_bytes_of_sizes(&sizes).into()).unwrap())
    }

    /// Sprites too large to share a page take their own size alone, are let go of as the others,
    /// and are gone with the screen, which an item may still show.
    #[test]
    fn a_sprite_few_of_which_fit_on_a_page_takes_its_own_size_alone() {
        const SIDE: u16 = 100;
        const SHARED_SIDE: u16 = SCREEN_PAGE_SIZE as u16 / 4;
        const BYTES: u64 = SIDE as u64 * SIDE as u64;
        let mut renderer = renderer();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default())
            .unwrap()
            .with_allowance(2 * BYTES);
        // The last two share a page.
        let sizes = [
            (sprite(0), SIDE, SIDE),
            (sprite(1), SIDE, SIDE),
            (sprite(2), SIDE, SIDE),
            (sprite(3), SHARED_SIDE, SHARED_SIDE),
            (sprite(4), SHARED_SIDE, SHARED_SIDE),
        ];
        let file = Arc::new(SpriteFile::parse(sprite_file_bytes_of_sizes(&sizes).into()).unwrap());
        let mask = MaskPolicy::Index0Transparent;
        for image in 0..3 {
            images.sprite(&mut renderer, &file, sprite(image), mask).unwrap();
        }
        assert_eq!(images.atlas_bytes(&renderer), 3 * BYTES);
        images.fit(&mut renderer).unwrap();
        assert_eq!(images.atlas_bytes(&renderer), 2 * BYTES);

        for image in [3, 4] {
            images.sprite(&mut renderer, &file, sprite(image), mask).unwrap();
        }
        // A page starts half as tall as it can grow.
        let page = u64::from(SCREEN_PAGE_SIZE) * u64::from(SCREEN_PAGE_SIZE) / 2;
        assert_eq!(images.atlas_bytes(&renderer), 2 * BYTES + page);

        let layer = renderer.create_layer(LayerConfig::default()).unwrap();
        let shown = images.sprite(&mut renderer, &file, sprite(2), mask).unwrap().unwrap();
        let item = renderer
            .create_sprite(shown.source.sprite(), SpriteInit::new(layer))
            .unwrap();
        images.destroy(&mut renderer).unwrap();
        assert!(renderer.update_sprite(item, SpriteMutation::new()).is_err());
    }

    #[test]
    fn preparing_stops_where_the_room_ends_and_the_rest_is_made_when_asked_for() {
        let mut renderer = renderer();
        let allowance = 2 * LARGE_BYTES;
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default())
            .unwrap()
            .with_allowance(allowance);
        let file = large_sprites(4);
        let mask = MaskPolicy::Index0Transparent;
        for image in 0..4 {
            images.prepare(&mut renderer, &file, sprite(image), mask).unwrap();
        }
        assert_eq!(images.atlas_bytes(&renderer), allowance);
        assert!(images.sprite(&mut renderer, &file, sprite(3), mask).unwrap().is_some());
        assert_eq!(images.atlas_bytes(&renderer), allowance + LARGE_BYTES);
    }

    #[test]
    fn the_sprites_asked_for_longest_ago_go_and_never_one_an_item_draws() {
        let mut renderer = renderer();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default())
            .unwrap()
            .with_allowance(2 * LARGE_BYTES);
        let file = large_sprites(4);
        let mask = MaskPolicy::Index0Transparent;
        let layer = renderer.create_layer(LayerConfig::default()).unwrap();
        let drawn = images.sprite(&mut renderer, &file, sprite(0), mask).unwrap().unwrap();
        // Hidden: it could show again with nothing asking for its picture.
        let item = renderer
            .create_sprite(drawn.source.sprite(), SpriteInit::new(layer).visible(false))
            .unwrap();
        for image in [1, 2, 3] {
            images.sprite(&mut renderer, &file, sprite(image), mask).unwrap();
        }
        images.fit(&mut renderer).unwrap();
        assert_eq!(images.atlas_bytes(&renderer), 2 * LARGE_BYTES);

        // The one drawn and the last asked for are still made: asking for them makes nothing.
        for image in [0, 3] {
            images.sprite(&mut renderer, &file, sprite(image), mask).unwrap();
        }
        assert_eq!(images.atlas_bytes(&renderer), 2 * LARGE_BYTES);
        renderer
            .update_sprite(item, SpriteMutation::new().visible(true))
            .unwrap();

        // One that went is made again.
        assert!(images.sprite(&mut renderer, &file, sprite(1), mask).unwrap().is_some());
        assert_eq!(images.atlas_bytes(&renderer), 3 * LARGE_BYTES);
    }

    /// A side whose true-colour image has a texture of its own.
    const TRUE_COLOR_SIDE: u16 = SCREEN_PAGE_SIZE as u16 + 1;
    const TRUE_COLOR_BYTES: u64 = TRUE_COLOR_SIDE as u64 * TRUE_COLOR_SIDE as u64 * RGBA_BYTES as u64;

    /// Sprites 0 and 1 are large and indexed, 2 and 3 large and true-colour, 4 small and true-colour.
    fn sprites_of_both_kinds() -> Arc<SpriteFile> {
        let true_color = |image, side: u16| WrittenTrueColorSprite {
            id: sprite(image),
            width: side,
            height: side,
            axis: IVec2::ZERO,
            rgba: vec![u8::MAX; usize::from(side) * usize::from(side) * RGBA_BYTES],
        };
        let indexed = |image| WrittenSprite {
            id: sprite(image),
            width: LARGE_SIDE,
            height: LARGE_SIDE,
            axis: IVec2::ZERO,
            indices: vec![1; usize::from(LARGE_SIDE) * usize::from(LARGE_SIDE)],
        };
        sprite_file_with_true_color(
            &[indexed(0), indexed(1)],
            &[
                true_color(2, TRUE_COLOR_SIDE),
                true_color(3, TRUE_COLOR_SIDE),
                true_color(4, SIDE),
            ],
        )
    }

    #[test]
    fn with_little_memory_the_gpu_keeps_more_by_the_pictures_only_it_holds() {
        let mut renderer = renderer();
        let usual = renderer.texture_budget().resident_bytes;
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default())
            .unwrap()
            .with_allowance(TRUE_COLOR_BYTES);
        let file = sprites_of_both_kinds();
        let mask = MaskPolicy::Index0Transparent;
        for (image, raised) in [(0, 0), (4, 0), (2, 1), (1, 1), (3, 2), (2, 2)] {
            assert!(images
                .sprite(&mut renderer, &file, sprite(image), mask)
                .unwrap()
                .is_some());
            assert_eq!(
                renderer.texture_budget().resident_bytes,
                usual + raised * TRUE_COLOR_BYTES,
                "after sprite {image}"
            );
        }

        // The one asked for longest ago goes, with what it raised the budget by.
        images.fit(&mut renderer).unwrap();
        assert_eq!(renderer.texture_budget().resident_bytes, usual + TRUE_COLOR_BYTES);
        images.destroy(&mut renderer).unwrap();
        assert_eq!(renderer.texture_budget().resident_bytes, usual);
    }

    #[test]
    fn a_picture_the_engine_copies_is_not_read_again() {
        let mask = MaskPolicy::Index0Transparent;
        let raised = |renderer: &mut Renderer, uses: &[SpriteUse]| {
            let usual = renderer.texture_budget().resident_bytes;
            let mut images = ScreenImages::new(renderer, &SharedFonts::default())
                .unwrap()
                .with_allowance(TRUE_COLOR_BYTES);
            let file = sprites_of_both_kinds();
            for &drawn in uses {
                assert!(images.sprite(renderer, &file, sprite(2), drawn).unwrap().is_some());
            }
            let raised = renderer.texture_budget().resident_bytes - usual;
            images.destroy(renderer).unwrap();
            assert_eq!(renderer.texture_budget().resident_bytes, usual);
            raised
        };
        let (still, repeated) = (SpriteUse::whole(mask, false), SpriteUse::whole(mask, true));

        let mut usual = renderer();
        assert_eq!(raised(&mut usual, &[still]), TRUE_COLOR_BYTES);
        assert_eq!(raised(&mut usual, &[repeated]), 0);
        // Used both ways it has one image, made as its first use asks.
        assert_eq!(raised(&mut usual, &[still, repeated]), TRUE_COLOR_BYTES);
        assert_eq!(raised(&mut usual, &[repeated, still]), 0);

        // Larger than a texture can be: drawn from tiles.
        let mut small = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(RendererConfig {
                backend_caps: RendererBackendCaps {
                    max_texture_size: UVec2::splat(u32::from(TRUE_COLOR_SIDE) - 1),
                    ..RendererBackendCaps::default()
                },
                ..RendererConfig::default()
            })
            .unwrap();
        assert_eq!(raised(&mut small, &[still]), 0);
    }

    #[test]
    fn with_plenty_of_memory_the_program_keeps_the_pixels_and_the_gpu_its_usual_budget() {
        let mut renderer = renderer();
        let usual = renderer.texture_budget();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default())
            .unwrap()
            .with_allowance(MOST_ONLY_ON_THE_GPU + 1);
        let file = sprites_of_both_kinds();
        for image in 0..5 {
            images
                .sprite(&mut renderer, &file, sprite(image), MaskPolicy::Index0Transparent)
                .unwrap();
        }
        assert_eq!(renderer.texture_budget(), usual);
        images.destroy(&mut renderer).unwrap();
        assert_eq!(renderer.texture_budget(), usual);
    }

    #[test]
    fn a_sprite_goes_once_its_item_shows_one_made_before() {
        let mut renderer = renderer();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default())
            .unwrap()
            .with_allowance(LARGE_BYTES);
        let file = large_sprites(2);
        let mask = MaskPolicy::Index0Transparent;
        let layer = renderer.create_layer(LayerConfig::default()).unwrap();
        let items = [0, 1].map(|image| {
            let drawn = images
                .sprite(&mut renderer, &file, sprite(image), mask)
                .unwrap()
                .unwrap();
            renderer
                .create_sprite(drawn.source.sprite(), SpriteInit::new(layer))
                .unwrap()
        });
        images.fit(&mut renderer).unwrap();
        assert_eq!(images.atlas_bytes(&renderer), 2 * LARGE_BYTES, "both are drawn");

        let other = images.sprite(&mut renderer, &file, sprite(1), mask).unwrap().unwrap();
        renderer
            .update_sprite(items[0], SpriteMutation::new().source(other.source.sprite()))
            .unwrap();
        images.fit(&mut renderer).unwrap();
        assert_eq!(images.atlas_bytes(&renderer), LARGE_BYTES);
    }

    #[test]
    fn a_screen_that_has_let_go_of_a_sprite_prepares_no_more() {
        let mut renderer = renderer();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default())
            .unwrap()
            .with_allowance(LARGE_BYTES * 5 / 2);
        let file = large_sprites(5);
        let mask = MaskPolicy::Index0Transparent;
        for image in 0..3 {
            images.prepare(&mut renderer, &file, sprite(image), mask).unwrap();
        }
        images.fit(&mut renderer).unwrap();
        // Room for a part of another, which would push out the next to show.
        assert_eq!(images.atlas_bytes(&renderer), 2 * LARGE_BYTES);
        images.prepare(&mut renderer, &file, sprite(3), mask).unwrap();
        assert_eq!(images.atlas_bytes(&renderer), 2 * LARGE_BYTES);
        assert!(images.sprite(&mut renderer, &file, sprite(4), mask).unwrap().is_some());
        assert_eq!(images.atlas_bytes(&renderer), 3 * LARGE_BYTES);
    }

    #[test]
    fn a_screen_that_takes_all_it_may_and_no_more_lets_go_of_nothing() {
        let mut renderer = renderer();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default())
            .unwrap()
            .with_allowance(2 * LARGE_BYTES);
        let file = large_sprites(2);
        for image in 0..2 {
            images
                .prepare(&mut renderer, &file, sprite(image), MaskPolicy::Index0Transparent)
                .unwrap();
        }
        images.fit(&mut renderer).unwrap();
        assert_eq!(images.atlas_bytes(&renderer), 2 * LARGE_BYTES);
    }

    #[test]
    fn a_screen_without_an_allowance_keeps_everything() {
        let mut renderer = renderer();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default()).unwrap();
        let file = large_sprites(4);
        for image in 0..4 {
            images
                .prepare(&mut renderer, &file, sprite(image), MaskPolicy::Index0Transparent)
                .unwrap();
        }
        images.fit(&mut renderer).unwrap();
        assert_eq!(images.atlas_bytes(&renderer), 4 * LARGE_BYTES);
    }
}
