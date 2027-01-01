//! FNT v2: a `.def` file whose `[Def]` names either an SFF file holding the
//! glyphs as sprites `0, code`, or a TrueType font file. An SFF font's colour
//! banks are its palettes `0, bank`, or with `banktype = sprite` its sprite
//! groups: bank `n` draws sprites `n, code` instead.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use mugen_geometry::{IVec2, Size};
use mugen_sprites::{
    drawn_indices_part, trim_indices, trim_true_color, Palette, PaletteId, PictureId, SpriteFile, SpriteId, SpritePart,
    SpritePixels,
};
use mugen_text::{TextFile, TextSection, ValueSource};

use crate::font_file::HIGHEST_ASCII_CODE;
use crate::glyph_pixels::{GlyphSource, SpriteGlyph};
use crate::glyph_set::{PaletteBank, SpriteBank};
use crate::{BankType, FontError, FontFile, Glyph, GlyphSet, SpritePalette};

/// The sprite group of the glyphs text is measured with, and the palette group of the banks.
const GLYPH_GROUP: i32 = 0;

/// `type` of a font drawn from a TrueType file. Any other type, `bitmap` as documented, is a font
/// whose glyphs are sprites.
const TRUETYPE_TYPE: &str = "truetype";
/// `banktype` of a font whose banks are sprite groups. Any other bank type, `palette` as
/// documented, is a font whose banks are palettes.
const SPRITE_BANK_TYPE: &str = "sprite";
/// `blend` when it is missing: smooth edges.
const SMOOTH_BY_DEFAULT: bool = true;
/// The palette number of bank 0: palette `0, 0`.
const FIRST_BANK: i32 = 0;
/// A bank's colour depth when its palette has [`Palette::COLOR_COUNT`] colours. Follows Ikemen-GO.
const FULL_PALETTE_DEPTH: u8 = 8;
/// How many colours a palette drawn with 5-bit sprites has, and the depth a bank gets for one.
/// Follows Ikemen-GO.
const FIVE_BIT_PALETTE_COLORS: usize = 32;
const FIVE_BIT_PALETTE_DEPTH: u8 = 5;
/// A bank's colour depth when its palette has any other count, or its file lacks it: no sprite's,
/// so every indexed glyph draws in its own palette. Follows Ikemen-GO.
const NO_BANK_DEPTH: u8 = 0;

/// What draws an FNT v2 font's glyphs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FontVersion2Kind {
    /// Sprites of an SFF file, relative to the `.def` file's folder.
    Bitmap { sprite_file: String },
    /// A TrueType file (`.ttf`, or the first font of a `.ttc`), relative to
    /// the `.def` file's folder.
    TrueType {
        font_file: String,
        /// `blend`: smooth edges (1) or solid ones (0).
        smooth: bool,
    },
}

/// The `.def` file of an FNT v2 font, read before the file it names is
/// loaded.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FontVersion2Definition {
    /// For a bitmap font, the width of a space and of unknown characters, and
    /// the line height. For a TrueType font, `height` is the size it opens at.
    pub size: Size,
    pub spacing: IVec2,
    pub offset: IVec2,
    /// `banktype`: what a text's colour bank chooses. Only a bitmap font has banks.
    pub bank_type: BankType,
    pub kind: FontVersion2Kind,
}

impl FontVersion2Definition {
    /// Reads a `.def` file: its `[Def]`. Follows Ikemen-GO: only `[Def]` is read, so a file
    /// without a `[FNT v2]` section is a font too.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FontError> {
        let text = TextFile::from_bytes(bytes);
        let definition = text.section("Def").ok_or(FontError::MissingSection("Def"))?;
        Self::from_section(definition)
    }

    /// Reads `[Def]`.
    pub fn from_section(definition: &TextSection) -> Result<Self, FontError> {
        let file = || -> Result<String, FontError> {
            Ok(definition
                .text("file")
                .ok_or_else(|| definition.missing("file"))?
                .to_string())
        };
        // Follows Ikemen-GO: `truetype`, in any case, is a TrueType font, and every other `type`,
        // a missing, blank or unknown one too, a bitmap font.
        let is_truetype = definition
            .text("type")
            .is_some_and(|kind| kind.eq_ignore_ascii_case(TRUETYPE_TYPE));
        let kind = if is_truetype {
            FontVersion2Kind::TrueType {
                font_file: file()?,
                // Smooth unless `blend` is written as 0.
                smooth: definition
                    .float("blend")
                    .map_or(SMOOTH_BY_DEFAULT, |blend| blend != 0.0),
            }
        } else {
            FontVersion2Kind::Bitmap { sprite_file: file()? }
        };
        // Follows Ikemen-GO: `sprite`, in any case, makes sprite banks, and every other
        // `banktype`, a blank or unknown one too, palette banks.
        let bank_type = match definition.text("banktype") {
            Some(bank_type) if bank_type.eq_ignore_ascii_case(SPRITE_BANK_TYPE) => BankType::Sprite,
            _ => BankType::Palette,
        };
        let size: IVec2 = definition.get_or_default("size");
        Ok(Self {
            // A negative size reads as 0, which leaves glyphs without room.
            size: Size::new(size.x.max(0) as u32, size.y.max(0) as u32),
            spacing: definition.get_or_default("spacing"),
            offset: definition.get_or_default("offset"),
            bank_type,
            kind,
        })
    }

    /// The definition with a motif's `fontN.height`. Follows Ikemen-GO: a TrueType font opens at
    /// that height instead of its own, its width left as it is; a bitmap font ignores it.
    pub fn with_height(mut self, height: Option<u32>) -> Self {
        if let (FontVersion2Kind::TrueType { .. }, Some(height)) = (&self.kind, height) {
            self.size.height = height;
        }
        self
    }
}

pub(crate) fn build(definition: &FontVersion2Definition, sprites: &SpriteFile) -> Result<FontFile, FontError> {
    let GlyphGroups { mut groups, palette } = read_glyph_groups(definition.bank_type, sprites)?;
    let glyphs = groups
        .remove(&GLYPH_GROUP)
        .unwrap_or_else(|| GlyphSet::new(HashMap::new(), palette));
    let banks = match definition.bank_type {
        BankType::Palette => read_palette_banks(sprites, &glyphs),
        BankType::Sprite => Vec::new(),
    };
    Ok(FontFile {
        size: definition.size,
        spacing: definition.spacing,
        offset: definition.offset,
        bank_type: definition.bank_type,
        glyphs,
        // In order of their numbers, as the map gives them.
        sprite_banks: groups
            .into_iter()
            .map(|(number, glyphs)| SpriteBank { number, glyphs })
            .collect(),
        banks,
    })
}

/// A group's glyphs as they are read: by character code. Every group's indexed glyphs are drawn
/// in the same palette when no bank's is chosen: the font's ([`GlyphGroups::palette`]).
#[derive(Default)]
struct GroupBeingRead {
    glyphs: HashMap<u8, Glyph>,
}

/// The glyph sets of a font's sprite groups, and the palette their indexed glyphs are drawn in
/// when no bank's palette is chosen.
struct GlyphGroups {
    /// By group: group 0 alone for a palette-bank font, every group for a sprite-bank font.
    groups: BTreeMap<i32, GlyphSet>,
    /// Bank 0's palette, as Ikemen-GO draws a sprite-bank font's indexed glyphs, and as a
    /// palette-bank font falls back to: see [`font_palette`].
    palette: Arc<Palette>,
}

/// What a font keeps of a picture of its file, once read: every glyph that shows it takes it from
/// here.
struct ReadPicture {
    /// The part of it that draws.
    held: SpritePart,
    /// The part of an indexed one that draws, without what is held around it ([`Glyph::drawn`]).
    drawn: SpritePart,
    /// The palette of one of indices; `None` for a true-colour one.
    palette: Option<Arc<Palette>>,
}

impl ReadPicture {
    fn read(sprites: &SpriteFile, id: SpriteId) -> Result<Self, FontError> {
        let image = sprites.decode(id)?;
        Ok(match image.pixels {
            SpritePixels::Indexed { indices, palette, .. } => Self {
                drawn: drawn_indices_part(image.size, &indices),
                held: trim_indices(image.size, indices).0,
                palette: Some(palette),
            },
            SpritePixels::TrueColor { rgba, opaque } => {
                let held = trim_true_color(image.size, rgba, opaque).0;
                Self {
                    held,
                    drawn: held,
                    palette: None,
                }
            }
        })
    }
}

/// The glyph sets of the font's sprite groups. A sprite numbered 1 to 127 is the glyph of that
/// character code; others are no glyph. Every glyph's picture is decoded now, so that a file with a
/// broken one is no font, and to find the part of it that draws; its pixels are then let go, and
/// read again from the file, which the glyphs share, when something is drawn with them. Fonts link
/// the letters their author didn't draw to one other letter, which can be a picture as large as the
/// screen: it is decoded once.
fn read_glyph_groups(bank_type: BankType, sprites: &SpriteFile) -> Result<GlyphGroups, FontError> {
    let mut groups: BTreeMap<i32, GroupBeingRead> = BTreeMap::new();
    // The palette of the first indexed glyph, in file order: the font's palette in a file that
    // lists none.
    let mut first_glyph_palette: Option<Arc<Palette>> = None;
    // Only a file that lists palettes has banks that can differ from a glyph's own: in one that
    // lists none, every bank draws every glyph. Follows Ikemen-GO.
    let lists_palettes = !sprites.palettes().is_empty();
    let file = Arc::new(sprites.clone());
    let mut pictures: HashMap<PictureId, ReadPicture> = HashMap::new();
    for id in sprites.ids() {
        let wanted_group = id.group == GLYPH_GROUP || bank_type == BankType::Sprite;
        let Ok(code) = u8::try_from(id.image) else {
            continue;
        };
        if !wanted_group || !(1..=HIGHEST_ASCII_CODE).contains(&code) {
            continue;
        }
        let group = groups.entry(id.group).or_default();
        // A second sprite with the same number is no glyph: the first is.
        if group.glyphs.contains_key(&code) {
            continue;
        }
        let (Some(info), Some(picture)) = (sprites.info(id), sprites.picture(id)) else {
            continue;
        };
        let read = match pictures.entry(picture.clone()) {
            Entry::Occupied(read) => read.into_mut(),
            Entry::Vacant(unread) => unread.insert(ReadPicture::read(sprites, id)?),
        };
        // A glyph is drawn as the sprite it is: through the font's banks when it is indexed,
        // as its own colours and alpha when it is true-colour.
        if let Some(palette) = &read.palette {
            first_glyph_palette.get_or_insert_with(|| Arc::clone(palette));
        }
        let sprite_palette = read
            .palette
            .as_ref()
            .filter(|_| lists_palettes)
            .map(|palette| SpritePalette {
                palette: Arc::clone(palette),
                color_depth: info.color_depth,
            });
        group.glyphs.insert(
            code,
            Glyph {
                size: info.size,
                axis: info.axis,
                held: read.held,
                drawn: read.drawn,
                source: GlyphSource::Sprite(SpriteGlyph {
                    file: Arc::clone(&file),
                    id,
                    picture,
                    true_color: read.palette.is_none(),
                }),
                sprite_palette,
                drawn_in_own_palette: false,
            },
        );
    }
    let palette = font_palette(sprites, first_glyph_palette);
    // Every group is drawn through bank 0: a sprite-bank font's always, and a palette-bank font's
    // when a text names a bank it lacks.
    let bank_zero_depth = bank_color_depth(sprites, FIRST_BANK);
    Ok(GlyphGroups {
        groups: groups
            .into_iter()
            .map(|(number, group)| {
                let glyphs = GlyphSet::new(group.glyphs, palette.clone());
                let own_palette_glyphs = glyphs.glyphs_of_another_depth(bank_zero_depth);
                (number, glyphs.with_own_palette_glyphs(own_palette_glyphs))
            })
            .collect(),
        palette,
    })
}

/// The colour depth of the font's bank `number`: that of its file's palette `0, number`, the
/// first of that id, as its colour count gives it. Follows Ikemen-GO: 8 for a palette of 256
/// colours, 5 for one of 32, and [`NO_BANK_DEPTH`] for any other count or a palette the file
/// lacks, even when the bank takes bank 0's colours.
fn bank_color_depth(sprites: &SpriteFile, number: i32) -> u8 {
    let id = PaletteId::new(GLYPH_GROUP, number);
    match sprites.palettes().iter().find(|listed| listed.id == id) {
        Some(listed) if listed.color_count == Palette::COLOR_COUNT => FULL_PALETTE_DEPTH,
        Some(listed) if listed.color_count == FIVE_BIT_PALETTE_COLORS => FIVE_BIT_PALETTE_DEPTH,
        _ => NO_BANK_DEPTH,
    }
}

/// The palette of the font's bank 0, which every group's indexed glyphs are drawn in when no
/// bank's palette is chosen. Follows Ikemen-GO: the file's palette `0, 0`, or without one the
/// first palette it lists; in a file that lists none (an SFF v1 file), the palette of the first
/// indexed glyph, `first_glyph_palette`. A font without indexed glyphs draws none, so its palette
/// is never seen: a neutral ramp.
fn font_palette(sprites: &SpriteFile, first_glyph_palette: Option<Arc<Palette>>) -> Arc<Palette> {
    listed_bank_zero(sprites)
        .or(first_glyph_palette)
        .unwrap_or_else(|| Arc::new(Palette::grayscale()))
}

/// Bank 0's palette among those the file lists: `0, 0`, or the first listed.
fn listed_bank_zero(sprites: &SpriteFile) -> Option<Arc<Palette>> {
    sprites
        .palette(PaletteId::new(GLYPH_GROUP, FIRST_BANK))
        .or_else(|| sprites.palettes().first().map(|listed| &listed.palette))
        .cloned()
}

/// The font's palette banks, by number. Follows Ikemen-GO: the font has a bank for each palette
/// its file lists, of any group, numbered from 0, and bank `n` is the file's palette `0, n`, the
/// first of that number; a number whose palette the file lacks takes bank 0's colours. A file that
/// lists no palette has no bank, and its glyphs are drawn in the font's palette. Each bank draws
/// those of `glyphs` whose sprite has another colour depth than its palette in their own palette.
fn read_palette_banks(sprites: &SpriteFile, glyphs: &GlyphSet) -> Vec<PaletteBank> {
    let Some(bank_zero) = listed_bank_zero(sprites) else {
        return Vec::new();
    };
    (0..sprites.palettes().len())
        .map(|number| {
            let number = number as i32;
            let palette = sprites
                .palette(PaletteId::new(GLYPH_GROUP, number))
                .cloned()
                .unwrap_or_else(|| bank_zero.clone());
            PaletteBank {
                number,
                palette,
                own_palette_glyphs: glyphs.glyphs_of_another_depth(bank_color_depth(sprites, number)),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GlyphPixels;

    use mugen_sprites::{Color, PaletteId, SpriteId};

    use crate::written_sprite_file::{sprite_file, WrittenPalette, WrittenSprite, INDEXED_DEPTH};
    use crate::{measure_line, pen_advance};

    /// The definition of a `.def` file whose `[Def]` holds `keys` and names a file.
    fn definition(keys: &str) -> FontVersion2Definition {
        let text = format!("[Def]\n{keys}File = a.sff\n");
        FontFile::read_version2_definition(text.as_bytes()).unwrap()
    }

    #[test]
    fn reads_the_bank_type_and_takes_anything_but_sprite_as_palette() {
        for font_type in ["", "Type = truetype\n"] {
            let bank_type = |keys: &str| definition(&format!("{font_type}{keys}")).bank_type;
            assert_eq!(bank_type(""), BankType::Palette, "missing");
            assert_eq!(bank_type("BankType = Sprite\n"), BankType::Sprite);
            assert_eq!(bank_type("banktype = SPRITE\n"), BankType::Sprite);
            assert_eq!(bank_type("BankType = palette\n"), BankType::Palette);
            assert_eq!(bank_type("BankType =\n"), BankType::Palette, "blank");
            assert_eq!(bank_type("BankType = sprites\n"), BankType::Palette, "unknown");
        }
    }

    #[test]
    fn any_type_but_truetype_is_a_bitmap_font_and_no_fnt_v2_section_is_needed() {
        let bitmap = FontVersion2Kind::Bitmap {
            sprite_file: "a.sff".to_string(),
        };
        assert_eq!(definition("").kind, bitmap, "missing");
        assert_eq!(definition("Type =\n").kind, bitmap, "blank");
        assert_eq!(definition("Type = vector\n").kind, bitmap, "unknown");
        assert_eq!(definition("Type = Bitmap\n").kind, bitmap);
        assert!(matches!(
            definition("Type = TrueType\n").kind,
            FontVersion2Kind::TrueType { .. }
        ));
        assert!(
            FontFile::read_version2_definition(b"[Info]\n[Def]\nFile = a.sff\n").is_ok(),
            "only [Def] is read"
        );
        assert_eq!(
            FontFile::read_version2_definition(b"[FNT v2]\n"),
            Err(FontError::MissingSection("Def"))
        );
    }

    fn color(level: u8) -> Color {
        Color::new(level, level, level)
    }

    /// A glyph sprite of `width` by 2, every pixel index 1, drawn on the file's palette `palette`.
    fn glyph(group: i32, character: char, width: u16, palette: usize) -> WrittenSprite {
        WrittenSprite {
            id: SpriteId::new(group, character as i32),
            width,
            height: 2,
            index: 1,
            palette,
            color_depth: INDEXED_DEPTH,
        }
    }

    /// A font of `bank_type` with `sprites` and `palettes`, made from its definition: size 4 by
    /// 2, spacing 1.
    fn built_font(bank_type: BankType, sprites: &[WrittenSprite], palettes: &[WrittenPalette]) -> FontFile {
        let definition = FontVersion2Definition {
            size: Size::new(4, 2),
            spacing: IVec2::new(1, 0),
            offset: IVec2::ZERO,
            bank_type,
            kind: FontVersion2Kind::Bitmap {
                sprite_file: "a.sff".to_string(),
            },
        };
        FontFile::from_version2(&definition, &sprite_file(sprites, palettes)).unwrap()
    }

    fn read_font(bank_type: &str, sprites: &[WrittenSprite], palettes: &[WrittenPalette]) -> FontFile {
        let text = format!("[FNT v2]\n[Def]\nBankType = {bank_type}\nSize = 4,2\nSpacing = 1,0\nFile = a.sff\n");
        let definition = FontFile::read_version2_definition(text.as_bytes()).unwrap();
        FontFile::from_version2(&definition, &sprite_file(sprites, palettes)).unwrap()
    }

    fn palettes(listed: &[(i32, i32, u8)]) -> Vec<WrittenPalette> {
        listed
            .iter()
            .map(|&(group, item, level)| WrittenPalette {
                id: PaletteId::new(group, item),
                color: color(level),
                color_count: Palette::COLOR_COUNT,
            })
            .collect()
    }

    /// The red of colour 1 of the palette `font` draws bank `bank` in.
    fn bank_level(font: &FontFile, bank: i32) -> u8 {
        font.bank(bank).color(1).red
    }

    #[test]
    fn a_bank_is_the_palette_of_its_number_wherever_the_file_lists_it() {
        let sprites = [glyph(0, 'A', 3, 0)];
        let font = built_font(
            BankType::Palette,
            &sprites,
            &palettes(&[(0, 2, 20), (0, 0, 5), (0, 1, 10)]),
        );
        assert_eq!(font.bank_count(), 3, "a bank for each palette the file lists");
        assert_eq!(bank_level(&font, 0), 5, "palette 0,0");
        assert_eq!(bank_level(&font, 1), 10, "palette 0,1, listed third");
        assert_eq!(bank_level(&font, 2), 20, "palette 0,2, listed first");
    }

    /// A palette of `color_count` colours, every one of them `level` grey.
    fn palette_of(group: i32, item: i32, level: u8, color_count: usize) -> WrittenPalette {
        WrittenPalette {
            id: PaletteId::new(group, item),
            color: color(level),
            color_count,
        }
    }

    #[test]
    fn a_glyph_whose_sprite_has_another_depth_than_its_banks_palette_is_drawn_in_its_own() {
        // Bank 0 is a palette of 256 colours, bank 1 one of 16; "A" is an 8-bit sprite on bank
        // 0's palette, "B" a 5-bit one.
        let sprites = [
            glyph(0, 'A', 3, 0),
            WrittenSprite {
                color_depth: 5,
                ..glyph(0, 'B', 3, 0)
            },
        ];
        let font = built_font(
            BankType::Palette,
            &sprites,
            &[palette_of(0, 0, 5, Palette::COLOR_COUNT), palette_of(0, 1, 10, 16)],
        );
        let drawn_level = |bank: i32, character: char| font.glyph_palette(bank, character).color(1).red;
        assert_eq!(bank_level(&font, 1), 10, "bank 1 is the 16-colour palette");
        assert_eq!(drawn_level(1, 'A'), 5, "its own palette, not bank 1's");
        assert_eq!(drawn_level(0, 'A'), 5, "bank 0's, of its depth");
        assert!(!font.own_palette_glyphs(0).contains('A'));
        assert!(
            font.own_palette_glyphs(0).contains('B'),
            "a 5-bit sprite in a 256-colour bank"
        );
        assert!(font.own_palette_glyphs(1).contains('A') && font.own_palette_glyphs(1).contains('B'));
        assert_eq!(
            font.own_palette_glyphs(7),
            font.own_palette_glyphs(0),
            "a bank it lacks is bank 0"
        );
        // Drawn in its own palette, a glyph is that palette's colours, index 0 left transparent.
        let drawn = font.glyphs.with_own_palettes_drawn(font.own_palette_glyphs(1));
        assert!(drawn.glyph('A').unwrap().is_true_color());
        match drawn.glyph('A').unwrap().pixels() {
            GlyphPixels::TrueColor { rgba } => assert_eq!(rgba[..4], [5, 5, 5, u8::MAX]),
            GlyphPixels::Indexed { .. } => panic!("drawn in its own colours"),
        }
    }

    #[test]
    fn a_5_bit_glyph_in_a_32_colour_bank_takes_the_bank_and_sprite_banks_compare_with_bank_zero() {
        let five_bit = WrittenSprite {
            color_depth: 5,
            ..glyph(0, 'A', 3, 0)
        };
        let font = built_font(BankType::Palette, &[five_bit], &[palette_of(0, 0, 5, 32)]);
        assert!(font.own_palette_glyphs(0).is_empty(), "both of 5 bits");
        // A sprite-bank font's groups are drawn through bank 0's palette.
        let sprites = [glyph(0, 'A', 3, 0), glyph(1, 'A', 3, 0)];
        let font = built_font(BankType::Sprite, &sprites, &[palette_of(0, 0, 5, 16)]);
        assert!(font.own_palette_glyphs(0).contains('A') && font.own_palette_glyphs(1).contains('A'));
        let font = built_font(BankType::Sprite, &sprites, &[palette_of(0, 0, 5, Palette::COLOR_COUNT)]);
        assert!(font.own_palette_glyphs(1).is_empty());
    }

    #[test]
    fn a_number_without_its_palette_takes_bank_zeros_colours() {
        let sprites = [glyph(0, 'A', 3, 0)];
        let font = built_font(
            BankType::Palette,
            &sprites,
            &palettes(&[(0, 0, 5), (0, 3, 30), (4, 0, 40)]),
        );
        assert_eq!(font.bank_count(), 3, "banks 0 to 2, as the file lists three palettes");
        assert_eq!(bank_level(&font, 1), 5, "no palette 0,1: bank 0's colours");
        assert_eq!(bank_level(&font, 2), 5);
        assert_eq!(
            bank_level(&font, 3),
            5,
            "past the banks, bank 0, though the file has palette 0,3"
        );
        assert_eq!(bank_level(&font, -1), 5, "a negative bank is bank 0");
        let doubled = built_font(
            BankType::Palette,
            &sprites,
            &palettes(&[(0, 0, 5), (0, 1, 10), (0, 1, 11)]),
        );
        assert_eq!(bank_level(&doubled, 1), 10, "the first palette of a number");
    }

    #[test]
    fn without_palette_0_0_bank_0_is_the_first_palette_listed() {
        let sprites = [glyph(0, 'A', 3, 0)];
        let font = built_font(BankType::Palette, &sprites, &palettes(&[(2, 0, 40), (0, 1, 10)]));
        assert_eq!(bank_level(&font, 0), 40, "palette 2,0, listed first");
        assert_eq!(bank_level(&font, 1), 10, "palette 0,1");
        assert_eq!(bank_level(&font, 9), 40, "a bank the font lacks is bank 0");
    }

    /// A sprite-bank font: group 0 has "A" 3 wide and "C" 2 wide, on palette 0,0; group 2 has "A"
    /// 6 wide and "B" 5 wide, on palette 3,0. The file has palettes 0,1 and 0,2 too.
    fn sprite_bank_glyphs() -> ([WrittenSprite; 4], Vec<WrittenPalette>) {
        let sprites = [
            glyph(0, 'A', 3, 0),
            glyph(2, 'A', 6, 3),
            glyph(0, 'C', 2, 0),
            glyph(2, 'B', 5, 3),
        ];
        (sprites, palettes(&[(0, 0, 0), (0, 1, 1), (0, 2, 20), (3, 0, 30)]))
    }

    #[test]
    fn a_sprite_bank_draws_its_own_groups_glyphs_and_is_measured_with_group_0() {
        let (sprites, palettes) = sprite_bank_glyphs();
        let font = built_font(BankType::Sprite, &sprites, &palettes);
        assert_eq!(font.drawn_group(2), Some(2));
        assert_eq!(font.drawn_glyph(2, 'A').unwrap().size.width, 6);
        assert_eq!(pen_advance(&font, 2, 'A'), 7.0, "group 2's A, and the spacing");
        assert_eq!(pen_advance(&font, 2, 'C'), 5.0, "group 2 has no C: a space's cell");
        assert_eq!(pen_advance(&font, 0, 'A'), 4.0, "group 0's A");
        assert_eq!(font.drawn_group(5), None, "no group 5");
        assert!(font.drawn_glyphs(5).is_none());
        assert_eq!(pen_advance(&font, 5, 'A'), 5.0, "a bank with no group: a space's cell");
        // Group 0's A is 3, its B missing, so measured as a space of 4.
        assert_eq!(measure_line(&font, "AB"), 3.0 + 1.0 + 4.0);
        for bank in [0, 2, 5] {
            assert_eq!(bank_level(&font, bank), 0, "bank {bank} is drawn in palette 0,0");
        }
        assert_eq!(font.bank_count(), 0, "a sprite-bank font has no palette banks");
    }

    #[test]
    fn a_palette_bank_font_draws_only_group_0() {
        let (sprites, palettes) = sprite_bank_glyphs();
        let font = read_font("palette", &sprites, &palettes);
        assert_eq!(font.drawn_group(2), Some(0), "bank 2 is a palette for group 0's glyphs");
        assert!(font.group_glyphs(2).is_none(), "other groups aren't glyphs");
        assert_eq!(font.bank(2).color(1).red, 20, "palette 0,2");
        assert_eq!(font.bank(1).color(1).red, 1, "palette 0,1");
        assert_eq!(font.bank(7).color(1).red, 0, "a bank the font lacks is bank 0");
    }

    #[test]
    fn reads_a_version2_definition() {
        let text = "[FNT v2]\n[Def]\nType = bitmap\nSize = 8, -3\nSpacing = 1\nOffset = 0, 2\nFile = font.sff\n";
        let definition = FontFile::read_version2_definition(text.as_bytes()).unwrap();
        assert_eq!(definition.size, Size::new(8, 0));
        assert_eq!(definition.spacing, IVec2::new(1, 0));
        assert_eq!(definition.offset, IVec2::new(0, 2));
        assert_eq!(
            definition.kind,
            FontVersion2Kind::Bitmap {
                sprite_file: "font.sff".to_string()
            }
        );
        let unknown = FontFile::read_version2_definition(b"[Def]\nType = outline\nFile = font.sff\n").unwrap();
        assert_eq!(
            unknown.kind,
            FontVersion2Kind::Bitmap {
                sprite_file: "font.sff".to_string()
            },
            "an unknown type is bitmap, and no [FNT v2] section is needed"
        );
        let missing_file = FontFile::read_version2_definition(b"[FNT v2]\n[Def]\nSize = 8,8\n").unwrap_err();
        assert_eq!(
            missing_file.to_string(),
            "font: line 2: [Def] file is missing or invalid"
        );
    }

    #[test]
    fn reads_a_truetype_definition_and_a_motif_height() {
        let text = "[FNT v2]\n[Def]\nType = truetype\nSize = 18,36\nSpacing = 1,1\nOffset = 0,2\nFile = arial.ttf\n";
        let definition = FontFile::read_version2_definition(text.as_bytes()).unwrap();
        assert_eq!(definition.size, Size::new(18, 36));
        assert_eq!(definition.offset, IVec2::new(0, 2));
        assert_eq!(
            definition.kind,
            FontVersion2Kind::TrueType {
                font_file: "arial.ttf".to_string(),
                smooth: true
            },
            "smooth by default"
        );
        assert_eq!(
            definition.clone().with_height(Some(22)).size,
            Size::new(18, 22),
            "the height replaced, the width as it was"
        );
        assert_eq!(definition.with_height(None).size, Size::new(18, 36));
    }

    #[test]
    fn blend_0_draws_solid_edges_and_a_bitmap_font_ignores_a_motif_height() {
        let smooth = |keys: &str| match definition(&format!("Type = truetype\n{keys}")).kind {
            FontVersion2Kind::TrueType { smooth, .. } => smooth,
            FontVersion2Kind::Bitmap { .. } => panic!("a TrueType font"),
        };
        assert!(smooth(""));
        assert!(smooth("Blend =\n"), "blank: the default");
        assert!(smooth("Blend = 1\n"));
        assert!(!smooth("Blend = 0\n"));
        let truetype = FontVersion2Definition {
            size: Size::new(18, 36),
            ..definition("Type = truetype\n")
        };
        assert_eq!(truetype.with_height(Some(12)).size, Size::new(18, 12));
        let bitmap = FontVersion2Definition {
            size: Size::new(8, 8),
            ..definition("")
        };
        assert_eq!(bitmap.with_height(Some(22)).size, Size::new(8, 8));
    }
}
