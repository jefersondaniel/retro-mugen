//! Bitmap fonts made by tests from their glyphs' widths, without reading a font file.

use std::collections::HashMap;
use std::sync::Arc;

use mugen_geometry::{IVec2, Size};
use mugen_sprites::{Palette, SpritePart};

use crate::glyph_pixels::GlyphSource;
use crate::glyph_set::SpriteBank;
use crate::{BankType, FontFile, Glyph, GlyphPixels, GlyphSet};

/// The palette index every pixel of a test glyph has.
const GLYPH_INDEX: u8 = 1;

/// A palette-bank font of `size`, `spacing` and `offset` whose glyphs are `widths`, each as tall as
/// the font, every pixel of them palette index 1.
pub(crate) fn font_of_widths(size: Size, spacing: IVec2, offset: IVec2, widths: &[(char, u32)]) -> FontFile {
    FontFile {
        size,
        spacing,
        offset,
        bank_type: BankType::Palette,
        glyphs: glyphs_of_widths(size.height, widths),
        sprite_banks: Vec::new(),
        banks: Vec::new(),
    }
}

/// `font` made a sprite-bank font whose group `number` has glyphs `widths`, as
/// [`font_of_widths`] makes them.
pub(crate) fn with_sprite_bank(font: FontFile, number: i32, widths: &[(char, u32)]) -> FontFile {
    let glyphs = glyphs_of_widths(font.size.height, widths);
    let mut sprite_banks = font.sprite_banks;
    sprite_banks.push(SpriteBank { number, glyphs });
    sprite_banks.sort_by_key(|bank| bank.number);
    FontFile {
        bank_type: BankType::Sprite,
        sprite_banks,
        ..font
    }
}

/// Glyphs `height` tall, each as wide as `widths` says, every pixel of them palette index 1.
fn glyphs_of_widths(height: u32, widths: &[(char, u32)]) -> GlyphSet {
    let glyphs: HashMap<u8, Glyph> = widths
        .iter()
        .map(|&(character, width)| {
            let pixels = vec![GLYPH_INDEX; (width * height) as usize];
            let glyph = Glyph {
                size: Size::new(width, height),
                axis: IVec2::ZERO,
                held: SpritePart::whole(Size::new(width, height)),
                drawn: SpritePart::whole(Size::new(width, height)),
                source: GlyphSource::Held(GlyphPixels::Indexed { indices: pixels.into() }),
                sprite_palette: None,
                drawn_in_own_palette: false,
            };
            (character as u8, glyph)
        })
        .collect();
    GlyphSet::new(glyphs, Arc::new(Palette::grayscale()))
}
