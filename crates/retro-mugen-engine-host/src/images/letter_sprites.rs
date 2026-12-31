//! [`LetterSprites`]: what a text given an `angle`, `xangle` or `yangle` draws its letters with.
//!
//! A text is otherwise written as one engine text item a line, from the font's packed pages.
//! A turned text is drawn a letter at a time instead, each letter its glyph's sprite turned with
//! the text, as Ikemen-GO draws each glyph of a text as a sprite carrying the text's turn. Where
//! each letter lands, and the point it turns about, is the text's layout (`views/text.rs` and
//! `views/turned_letters.rs`); the sprites it draws are made here.
//!
//! A letter's sprite is its glyph as a sprite element of that glyph shows it: its pixels, with
//! its axis, an indexed glyph through the colour bank the text chooses with index 0 transparent,
//! a true-colour glyph as it is, premultiplied as true-colour sprites are. Each is made the first
//! time a text asks for it, while its screen prepares, and found again without allocating.
//! Banks of a palette-bank font share one image of a glyph, each with a palette variant of its
//! own; a true-colour glyph has one image for every bank.

use std::collections::HashMap;
use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_fonts::{Font as MugenFont, FontFile, Glyph, GlyphPixels};

use crate::images::indexed_image_view;
use crate::images::palette_cache::PaletteCache;
use crate::images::sprite_texture::{ItemSource, SpriteTexture};
use crate::images::true_color::true_color_image;
use crate::images::warm_up::WarmUp;

/// Index 0 of an indexed glyph is transparent, as a sprite's is.
const GLYPH_MASK: MaskPolicy = MaskPolicy::Index0Transparent;

/// A letter as a text asks for it: of which font, by its address, in which colour bank.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct LetterKey {
    font: usize,
    bank: i32,
    character: char,
}

/// A glyph's image: of which font, by its address, from which sprite group.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    font: usize,
    group: i32,
    character: char,
}

/// The engine image of a glyph.
#[derive(Clone, Copy)]
enum GlyphImage {
    Indexed(IndexedImage),
    TrueColor(Image),
}

/// Where letters' images are made, and what is told of them: the screen's atlas, its palettes
/// and its warm-up.
pub(crate) struct LetterImages<'a> {
    pub(crate) atlas: Atlas,
    pub(crate) palettes: &'a mut PaletteCache,
    pub(crate) warm_up: &'a mut WarmUp,
}

/// The letters a screen's turned texts have asked for, made once each.
#[derive(Default)]
pub(crate) struct LetterSprites {
    /// `None` for a letter its bank draws nothing for, or of a font that isn't a bitmap font, so
    /// it isn't looked for again.
    letters: HashMap<LetterKey, Option<SpriteTexture>>,
    glyph_images: HashMap<GlyphKey, GlyphImage>,
    /// The fonts letters were made from, held so that each address stays its font's while the
    /// screen's images exist.
    fonts: Vec<Arc<MugenFont>>,
}

impl LetterSprites {
    /// `character`'s sprite in `font` through colour bank `bank`, made with `images` the first
    /// time. `None` when the bank has no glyph for it, its glyph has no pixels, or `font` is a
    /// TrueType font, which is never written a letter at a time.
    pub(crate) fn letter(
        &mut self,
        renderer: &mut Renderer,
        images: LetterImages<'_>,
        font: &Arc<MugenFont>,
        bank: i32,
        character: char,
    ) -> anyhow::Result<Option<SpriteTexture>> {
        let address = Arc::as_ptr(font) as usize;
        let key = LetterKey {
            font: address,
            bank,
            character,
        };
        if let Some(found) = self.letters.get(&key) {
            return Ok(*found);
        }
        if !self.fonts.iter().any(|held| Arc::ptr_eq(held, font)) {
            self.fonts.push(Arc::clone(font));
        }
        let made = match font.as_ref() {
            MugenFont::Bitmap(bitmap) => self.letter_sprite(renderer, images, address, bitmap, bank, character)?,
            MugenFont::TrueType(_) => None,
        };
        self.letters.insert(key, made);
        Ok(made)
    }

    /// Makes the sprite of `character` in `bitmap`, the font at `address`, through colour bank
    /// `bank`.
    fn letter_sprite(
        &mut self,
        renderer: &mut Renderer,
        images: LetterImages<'_>,
        address: usize,
        bitmap: &FontFile,
        bank: i32,
        character: char,
    ) -> anyhow::Result<Option<SpriteTexture>> {
        let (Some(group), Some(glyph)) = (bitmap.drawn_group(bank), bitmap.drawn_glyph(bank, character)) else {
            return Ok(None);
        };
        if glyph.held.size.width == 0 || glyph.held.size.height == 0 {
            return Ok(None);
        }
        let glyph_key = GlyphKey {
            font: address,
            group,
            character,
        };
        let image = match self.glyph_images.get(&glyph_key) {
            Some(image) => *image,
            None => {
                let image = glyph_image(renderer, images.atlas, glyph)?;
                self.glyph_images.insert(glyph_key, image);
                image
            }
        };
        let source = match image {
            GlyphImage::Indexed(image) => {
                // The bank's palette, or the glyph's own sprite's where the bank draws it so.
                let palette = images.palettes.add(bitmap.glyph_palette(bank, character))?;
                let variant = renderer.palette_variant(image, images.palettes.engine(palette), GLYPH_MASK)?;
                ItemSource::PaletteVariant(variant)
            }
            GlyphImage::TrueColor(image) => ItemSource::Image(image),
        };
        images.warm_up.add(source);
        Ok(Some(SpriteTexture {
            source,
            size: Vec2::new(glyph.held.size.width as f32, glyph.held.size.height as f32),
            // From the held part's corner, so it is drawn where the whole glyph would be.
            axis: (glyph.axis - glyph.held.corner).as_vec2(),
        }))
    }
}

/// The engine image of `glyph`'s pixels in `atlas`: indexed, or premultiplied and sampled
/// linearly as a true-colour sprite is.
fn glyph_image(renderer: &mut Renderer, atlas: Atlas, glyph: &Glyph) -> anyhow::Result<GlyphImage> {
    Ok(match &glyph.pixels {
        GlyphPixels::Indexed { indices } => GlyphImage::Indexed(
            renderer.create_indexed_image_in_from_view(atlas, indexed_image_view(glyph.held.size, indices, None)?)?,
        ),
        GlyphPixels::TrueColor { rgba } => GlyphImage::TrueColor(renderer.create_image_in(
            atlas,
            true_color_image(glyph.held.size.width, glyph.held.size.height, rgba.to_vec())?,
        )?),
    })
}

#[cfg(test)]
mod tests {
    use engine::RendererConfig;
    use mugen_fonts::FontVersion2Definition;
    use mugen_geometry::IVec2;
    use mugen_sprites::SpriteId;

    use super::*;
    use crate::images::{ScreenImages, SharedFonts};
    use crate::views::tests::{sprite_file_with_true_color, WrittenSprite, WrittenTrueColorSprite};

    /// A palette-bank font of an indexed `1`, 3 by 4 with its axis at 1,4, and a true-colour `2`,
    /// 2 by 2 with its axis at its corner.
    fn font() -> Arc<MugenFont> {
        let file = sprite_file_with_true_color(
            &[WrittenSprite {
                id: SpriteId::new(0, '1' as i32),
                width: 3,
                height: 4,
                axis: IVec2::new(1, 4),
                indices: vec![1; 12],
            }],
            &[WrittenTrueColorSprite {
                id: SpriteId::new(0, '2' as i32),
                width: 2,
                height: 2,
                axis: IVec2::ZERO,
                rgba: vec![u8::MAX; 16],
            }],
        );
        let definition = FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 3,4\nFile = font.sff\n").unwrap();
        Arc::new(MugenFont::Bitmap(FontFile::from_version2(&definition, &file).unwrap()))
    }

    fn screen() -> (Renderer, ScreenImages) {
        let mut renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(RendererConfig::default())
            .unwrap();
        let images = ScreenImages::new(&mut renderer, &SharedFonts::default()).unwrap();
        (renderer, images)
    }

    #[test]
    fn a_true_color_letter_is_its_glyphs_image_with_its_axis_and_a_missing_one_none() {
        let (mut renderer, mut images) = screen();
        let font = font();
        let two = images.letter(&mut renderer, &font, 0, '2').unwrap().unwrap();
        assert!(!two.is_paletted(), "a true-colour glyph is drawn as it is");
        assert_eq!((two.size, two.axis), (Vec2::new(2.0, 2.0), Vec2::ZERO));
        let in_another_bank = images.letter(&mut renderer, &font, 1, '2').unwrap().unwrap();
        assert!(in_another_bank.source == two.source, "one image for every bank");
        assert!(
            images.letter(&mut renderer, &font, 0, 'Z').unwrap().is_none(),
            "a letter without a glyph has no sprite"
        );
    }

    #[test]
    fn an_indexed_letter_is_drawn_through_its_bank_and_made_once() {
        let (mut renderer, mut images) = screen();
        let font = font();
        let one = images.letter(&mut renderer, &font, 0, '1').unwrap().unwrap();
        assert!(one.is_paletted(), "an indexed glyph is drawn through its bank");
        assert_eq!((one.size, one.axis), (Vec2::new(3.0, 4.0), Vec2::new(1.0, 4.0)));
        let again = images.letter(&mut renderer, &font, 0, '1').unwrap().unwrap();
        assert!(again.source == one.source, "found, not made again");
    }
}
