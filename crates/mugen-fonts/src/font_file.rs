//! [`FontFile`]: a loaded bitmap font, whichever format it came from.

use std::sync::Arc;

use mugen_geometry::{IVec2, Size};
use mugen_sprites::{Palette, PictureId, SpriteFile, SpritePart};

use crate::glyph_pixels::{GlyphPixels, GlyphSource};
use crate::glyph_rows::GlyphRows;
use crate::glyph_set::{PaletteBank, SpriteBank};
use crate::{version1, version2, BankType, FontError, FontVersion2Definition, GlyphCodes, GlyphSet};

/// The highest character code a font can have a glyph for: fonts cover
/// 7-bit ASCII only.
pub(crate) const HIGHEST_ASCII_CODE: u8 = 127;

/// The number of the bank a bank the font lacks falls back to.
const FIRST_BANK: i32 = 0;

/// The image of one character: its size, its axis and the pixels of the part of it that draws.
///
/// A glyph is drawn as a sprite at the pen: the glyph's `axis`, scaled, lands on the pen, so
/// its top-left corner is that far left of and above the pen. The axis moves only where the
/// glyph is drawn: the pen still moves past the glyph's width plus the font's spacing, and a
/// line is still measured by its glyphs' widths, so the axis doesn't change alignment either.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Glyph {
    pub size: Size,
    /// The point of the glyph drawn at the pen, from its top-left corner: an FNT v2 glyph's
    /// sprite axis. An FNT v1 glyph has none, so it is 0.
    pub axis: IVec2,
    /// The part of the glyph its pixels are. The rest of an FNT v2 glyph draws nothing: a glyph can
    /// be a picture as large as the screen with a few words on it. An FNT v1 glyph is held whole.
    pub held: SpritePart,
    /// The smallest part of an indexed glyph that holds every pixel that draws: [`Glyph::held`] can
    /// have a pixel around it that doesn't. Of a true-colour glyph, which blends with the pixel
    /// beside what it draws, all that is held. Of no size when nothing draws.
    pub drawn: SpritePart,
    pub(crate) source: GlyphSource,
    /// For an indexed glyph of a file that lists palettes (SFF v2), its own sprite's palette and
    /// colour depth: a bank whose palette has another depth draws the glyph in this palette
    /// ([`FontFile::own_palette_glyphs`]). `None` for any other glyph.
    pub sprite_palette: Option<SpritePalette>,
    /// Whether an indexed glyph is drawn as the true-colour pixels its own sprite's palette gives
    /// ([`GlyphSet::with_own_palettes_drawn`]).
    pub(crate) drawn_in_own_palette: bool,
}

/// The palette an indexed glyph's own sprite is drawn with, and the sprite's colour depth.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SpritePalette {
    pub palette: Arc<Palette>,
    /// Bits per pixel, as the glyph's file gives them for its sprite.
    pub color_depth: u8,
}

/// What a glyph's pixels are of ([`Glyph::picture`]).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct GlyphPicture {
    picture: PictureId,
    drawn_in_own_palette: bool,
}

impl Glyph {
    /// Its pixels, those of [`Glyph::held`]. An FNT v2 glyph's are read from its file each time,
    /// so ask once and keep what is made of them.
    pub fn pixels(&self) -> GlyphPixels {
        let own_palette = self.sprite_palette.as_ref().filter(|_| self.drawn_in_own_palette);
        self.source
            .pixels(self.held.size, own_palette.map(|sprite| sprite.palette.as_ref()))
    }

    /// Its pixels as [`Glyph::pixels`] gives them, a row at a time: a true-colour sprite's are decoded
    /// as they are asked for, where its file allows, and any other glyph's all at once, here.
    pub fn rows(&self) -> GlyphRows {
        match self.source.rows() {
            Some(rows) => GlyphRows::of_sprite(rows, self.held, self.size),
            None => GlyphRows::whole(self.pixels(), self.held.size, self.size),
        }
    }

    /// What its pixels are of, known without reading them: two glyphs of one set with the same one
    /// have the same [`Glyph::held`] and [`Glyph::pixels`], and can differ in their axis. `None` for
    /// a glyph that is no sprite.
    pub fn picture(&self) -> Option<GlyphPicture> {
        self.source.picture().map(|picture| GlyphPicture {
            picture: picture.clone(),
            drawn_in_own_palette: self.drawn_in_own_palette,
        })
    }

    /// Whether [`Glyph::pixels`] are true-colour ones, known without reading them.
    pub fn is_true_color(&self) -> bool {
        self.source.is_true_color() || (self.drawn_in_own_palette && self.sprite_palette.is_some())
    }
}

/// A loaded bitmap font.
#[derive(Clone, PartialEq, Debug)]
pub struct FontFile {
    /// The width of a space (and of unknown characters), and the line
    /// height.
    pub size: Size,
    /// Extra space after each glyph, and between lines.
    pub spacing: IVec2,
    /// Moves every glyph. Positive `y` moves down.
    pub offset: IVec2,
    pub(crate) bank_type: BankType,
    /// The glyphs of sprite group 0, which every text is measured, aligned and wrapped with,
    /// whatever its bank: the ones a palette-bank font draws, and bank 0 of a
    /// sprite-bank font.
    pub(crate) glyphs: GlyphSet,
    /// A sprite-bank font's other banks, by number. Empty for a palette-bank font.
    pub(crate) sprite_banks: Vec<SpriteBank>,
    /// A palette-bank font's banks, in order of their numbers, each number once: numbered from 0,
    /// one for each palette an FNT v2 font's file lists, or each bank an FNT v1 font's `colors`
    /// makes. Empty for a sprite-bank font.
    pub(crate) banks: Vec<PaletteBank>,
}

impl FontFile {
    /// Whether these bytes are an FNT v1 file. Other fonts are `.def` text.
    pub fn is_version1(bytes: &[u8]) -> bool {
        version1::has_signature(bytes)
    }

    pub fn from_version1(bytes: &[u8]) -> Result<Self, FontError> {
        version1::read(bytes)
    }

    /// Reads an FNT v2 `.def` file.
    pub fn read_version2_definition(bytes: &[u8]) -> Result<FontVersion2Definition, FontError> {
        FontVersion2Definition::from_bytes(bytes)
    }

    /// Builds an FNT v2 font from its definition and its SFF file. The glyph
    /// of character code `c` is sprite `0, c`. With `banktype = palette`, bank `k` is palette
    /// `0, k`; with `banktype = sprite`, it is the glyphs `k, c`.
    ///
    /// The font keeps the file and reads a glyph's pixels from it when they are asked for.
    pub fn from_version2(definition: &FontVersion2Definition, sprites: &SpriteFile) -> Result<Self, FontError> {
        version2::build(definition, sprites)
    }

    /// Every glyph text is measured with, by character code: sprite group 0's.
    pub fn glyphs(&self) -> impl Iterator<Item = (char, &Glyph)> {
        self.glyphs.glyphs()
    }

    /// The glyph text is measured with: sprite group 0's.
    pub fn glyph(&self, character: char) -> Option<&Glyph> {
        self.glyphs.glyph(character)
    }

    pub fn bank_type(&self) -> BankType {
        self.bank_type
    }

    /// The sprite group whose glyphs draw a text in colour bank `bank`: 0 for a palette-bank
    /// font, whose banks change colours only; the bank itself for a sprite-bank font, `None`
    /// when its file has no such group, which then draws nothing, each character taking a cell's
    /// room.
    pub fn drawn_group(&self, bank: i32) -> Option<i32> {
        match self.bank_type {
            BankType::Palette => Some(0),
            BankType::Sprite => self.group_glyphs(bank).map(|_| bank),
        }
    }

    /// The glyphs a text in colour bank `bank` is drawn with: its drawn group's
    /// ([`FontFile::drawn_group`]), `None` when the bank has no group.
    pub fn drawn_glyphs(&self, bank: i32) -> Option<&GlyphSet> {
        self.drawn_group(bank).and_then(|group| self.group_glyphs(group))
    }

    /// The glyph `character` is drawn with in colour bank `bank` ([`FontFile::drawn_glyphs`]).
    pub fn drawn_glyph(&self, bank: i32, character: char) -> Option<&Glyph> {
        self.drawn_glyphs(bank).and_then(|glyphs| glyphs.glyph(character))
    }

    /// The glyphs of sprite group `group`, when the font has them: group 0 always, other groups
    /// only in a sprite-bank font.
    pub fn group_glyphs(&self, group: i32) -> Option<&GlyphSet> {
        if group == 0 {
            return Some(&self.glyphs);
        }
        self.sprite_banks
            .binary_search_by_key(&group, |bank| bank.number)
            .ok()
            .map(|index| &self.sprite_banks[index].glyphs)
    }

    /// The palette a text in colour bank `bank` draws its indexed glyphs with. Follows Ikemen-GO.
    /// A palette-bank font draws in the bank's palette, and a bank it lacks, a negative one too,
    /// in bank 0's; a font with no banks at all, in its glyphs' palette (an FNT v2 font whose file
    /// lists no palette: its first glyph's). A sprite-bank font draws the indexed glyphs of every
    /// group, and a bank without a group, through bank 0's palette, which its glyph sets keep.
    pub fn bank(&self, bank: i32) -> &Arc<Palette> {
        match self.bank_type {
            BankType::Palette => self
                .palette_bank(bank)
                .or_else(|| self.palette_bank(FIRST_BANK))
                .unwrap_or_else(|| self.glyphs.palette()),
            BankType::Sprite => self.drawn_glyphs(bank).unwrap_or(&self.glyphs).palette(),
        }
    }

    /// The palette of the palette bank numbered `number`, when the font has one.
    fn palette_bank(&self, number: i32) -> Option<&Arc<Palette>> {
        self.palette_bank_entry(number).map(|bank| &bank.palette)
    }

    /// The palette bank numbered `number`, when the font has one.
    fn palette_bank_entry(&self, number: i32) -> Option<&PaletteBank> {
        self.banks
            .binary_search_by_key(&number, |bank| bank.number)
            .ok()
            .map(|index| &self.banks[index])
    }

    /// The glyphs a text in colour bank `bank` draws in their own sprite's palette rather than
    /// the bank's: in a file that lists palettes, each indexed glyph whose sprite's colour depth
    /// differs from that of the bank's palette. A palette-bank font's bank it lacks is bank 0, and
    /// a sprite-bank font compares every group's glyphs with bank 0's palette. Follows Ikemen-GO,
    /// where a palette's colour depth is 8 for 256 colours, 5 for 32, and none for any other
    /// count or a bank whose palette its file lacks.
    pub fn own_palette_glyphs(&self, bank: i32) -> GlyphCodes {
        match self.bank_type {
            BankType::Palette => self
                .palette_bank_entry(bank)
                .or_else(|| self.palette_bank_entry(FIRST_BANK))
                .map_or(GlyphCodes::NONE, |bank| bank.own_palette_glyphs),
            BankType::Sprite => self.drawn_glyphs(bank).unwrap_or(&self.glyphs).own_palette_glyphs(),
        }
    }

    /// The palette `character`'s indexed glyph is drawn with in colour bank `bank`: its own
    /// sprite's when the bank draws it so ([`FontFile::own_palette_glyphs`]), the bank's
    /// otherwise ([`FontFile::bank`]).
    pub fn glyph_palette(&self, bank: i32, character: char) -> &Arc<Palette> {
        let own = self
            .own_palette_glyphs(bank)
            .contains(character)
            .then(|| self.drawn_glyph(bank, character))
            .flatten()
            .and_then(|glyph| glyph.sprite_palette.as_ref());
        match own {
            Some(own) => &own.palette,
            None => self.bank(bank),
        }
    }

    /// How many palette banks it has.
    pub fn bank_count(&self) -> usize {
        self.banks.len()
    }
}
