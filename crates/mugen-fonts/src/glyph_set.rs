//! [`GlyphSet`]: the glyphs a text is drawn with, one for each character code the set has.

use std::collections::HashMap;
use std::sync::Arc;

use mugen_sprites::Palette;

use crate::font_file::HIGHEST_ASCII_CODE;
use crate::{Glyph, GlyphCodes, GlyphPixels};

/// The palette index a glyph leaves transparent.
const TRANSPARENT_INDEX: u8 = 0;
/// The alpha of a true-colour pixel that shows its whole colour.
const OPAQUE_ALPHA: u8 = u8::MAX;

/// Glyphs by character code, and the palette their indexed pixels are drawn with when no colour
/// bank chooses one.
///
/// A bitmap font has one set its text is measured with. An FNT v2 font with `banktype = sprite`
/// has one more for each other sprite group of its file, and a text in colour bank `n` draws the
/// set of group `n`.
#[derive(Clone, PartialEq, Debug)]
pub struct GlyphSet {
    glyphs: HashMap<u8, Glyph>,
    /// The palette that draws a glyph no bank's palette is chosen for: an FNT v2 font's bank 0
    /// palette, the same for every group, and an FNT v1 font's bank 0.
    palette: Arc<Palette>,
    /// The glyphs bank 0 draws in their own sprite's palette ([`GlyphSet::glyphs_of_another_depth`]).
    own_palette_glyphs: GlyphCodes,
}

impl GlyphSet {
    pub(crate) fn new(glyphs: HashMap<u8, Glyph>, palette: Arc<Palette>) -> Self {
        Self {
            glyphs,
            palette,
            own_palette_glyphs: GlyphCodes::NONE,
        }
    }

    /// The same set, bank 0 drawing `own_palette_glyphs` in their own sprite's palette.
    pub(crate) fn with_own_palette_glyphs(mut self, own_palette_glyphs: GlyphCodes) -> Self {
        self.own_palette_glyphs = own_palette_glyphs;
        self
    }

    /// The glyphs whose sprite's colour depth differs from `bank_depth`, a bank palette's: those
    /// the bank draws in their own sprite's palette. Only a glyph that keeps its sprite's palette
    /// can be one.
    pub(crate) fn glyphs_of_another_depth(&self, bank_depth: u8) -> GlyphCodes {
        let mut codes = GlyphCodes::NONE;
        for (&code, glyph) in &self.glyphs {
            if glyph
                .sprite_palette
                .as_ref()
                .is_some_and(|sprite| sprite.color_depth != bank_depth)
            {
                codes.insert(code);
            }
        }
        codes
    }

    /// The glyphs bank 0 draws in their own sprite's palette.
    pub fn own_palette_glyphs(&self) -> GlyphCodes {
        self.own_palette_glyphs
    }

    /// The same glyphs, each of `codes` that is indexed and keeps its sprite's palette made the
    /// true-colour pixels that palette draws, index 0 transparent: as a renderer drawing a bank's
    /// indexed glyphs through one palette draws a bank's glyphs of their own palette.
    pub fn with_own_palettes_drawn(&self, codes: GlyphCodes) -> GlyphSet {
        let mut drawn = self.clone();
        for (&code, glyph) in drawn.glyphs.iter_mut() {
            if !codes.contains(char::from(code)) {
                continue;
            }
            let (GlyphPixels::Indexed { indices }, Some(sprite)) = (&glyph.pixels, &glyph.sprite_palette) else {
                continue;
            };
            let rgba: Vec<u8> = indices
                .iter()
                .flat_map(|&index| match index {
                    TRANSPARENT_INDEX => [0; 4],
                    index => {
                        let color = sprite.palette.color(index);
                        [color.red, color.green, color.blue, OPAQUE_ALPHA]
                    }
                })
                .collect();
            glyph.pixels = GlyphPixels::TrueColor { rgba: rgba.into() };
        }
        drawn
    }

    /// A set without glyphs: everything in it is drawn as nothing, taking a cell's room. It draws
    /// no indexed glyph, so its palette is never seen: a neutral ramp.
    pub fn empty() -> Self {
        Self::new(HashMap::new(), Arc::new(Palette::grayscale()))
    }

    /// Every glyph, by character code.
    pub fn glyphs(&self) -> impl Iterator<Item = (char, &Glyph)> {
        (1..=HIGHEST_ASCII_CODE).filter_map(|code| self.glyphs.get(&code).map(|glyph| (char::from(code), glyph)))
    }

    pub fn glyph(&self, character: char) -> Option<&Glyph> {
        u8::try_from(character as u32)
            .ok()
            .and_then(|code| self.glyphs.get(&code))
    }

    /// The palette its indexed glyphs are drawn with when no colour bank's is.
    pub fn palette(&self) -> &Arc<Palette> {
        &self.palette
    }

    /// Whether any of its glyphs are true-colour. Only an FNT v2 font's can be.
    pub fn has_true_color_glyphs(&self) -> bool {
        self.glyphs.values().any(|glyph| glyph.pixels.is_true_color())
    }

    /// Whether any of its glyphs are palette indices.
    pub fn has_indexed_glyphs(&self) -> bool {
        self.glyphs.values().any(|glyph| !glyph.pixels.is_true_color())
    }

    pub fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }
}

/// How the colour bank a text names changes how a bitmap font draws: FNT v2's `banktype`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BankType {
    /// `palette`, and a font that doesn't say: bank `n` is palette `0, n` of the font's file,
    /// which the same glyphs are drawn through. Every FNT v1 font's banks are palettes too.
    #[default]
    Palette,
    /// `sprite`: bank `n` is the glyphs of sprite group `n`. Follows Ikemen-GO: the indexed
    /// glyphs of every group are drawn through bank 0's palette, the file's palette `0, 0` (or
    /// the first it lists).
    Sprite,
}

/// A colour bank of a palette-bank font: the palette, and the number a text names it by.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct PaletteBank {
    pub(crate) number: i32,
    pub(crate) palette: Arc<Palette>,
    /// The glyphs it draws in their own sprite's palette ([`crate::FontFile::own_palette_glyphs`]).
    pub(crate) own_palette_glyphs: GlyphCodes,
}

/// A colour bank of a sprite-bank font other than bank 0: the glyphs of sprite group `number`.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct SpriteBank {
    pub(crate) number: i32,
    pub(crate) glyphs: GlyphSet,
}
