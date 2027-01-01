//! [`GlyphPixels`]: what a glyph draws, and where a font gets it from.

use std::fmt;
use std::sync::Arc;

use mugen_geometry::Size;
use mugen_sprites::{
    trim_indices, trim_true_color, Palette, PictureId, SpriteFile, SpriteId, SpritePixels, SpriteRows,
};

/// The palette index a glyph leaves transparent.
const TRANSPARENT_INDEX: u8 = 0;
/// The alpha of a true-colour pixel that shows its whole colour.
const OPAQUE_ALPHA: u8 = u8::MAX;
/// Red, green, blue and alpha.
const TRUE_COLOR_BYTES: usize = 4;

/// The pixels of a glyph's held part, row by row, as its sprite holds them. Each glyph is drawn as the sprite it
/// is, so one font can hold glyphs of both kinds, and each is drawn its own way.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum GlyphPixels {
    /// Palette indices, drawn through the colour bank a text chooses. Index 0 is transparent.
    Indexed { indices: Arc<[u8]> },
    /// Red, green, blue and alpha bytes, from a true-colour sprite (an SFF v2 PNG24 or PNG32):
    /// drawn as they are, with their alpha, through no palette, so a text's bank doesn't change
    /// them.
    TrueColor { rgba: Arc<[u8]> },
}

impl GlyphPixels {
    fn is_true_color(&self) -> bool {
        matches!(self, Self::TrueColor { .. })
    }

    /// These pixels as the true-colour ones `palette` draws, index 0 transparent.
    fn drawn_in(&self, palette: &Palette) -> Self {
        let Self::Indexed { indices } = self else {
            return self.clone();
        };
        let rgba: Vec<u8> = indices
            .iter()
            .flat_map(|&index| match index {
                TRANSPARENT_INDEX => [0; TRUE_COLOR_BYTES],
                index => {
                    let color = palette.color(index);
                    [color.red, color.green, color.blue, OPAQUE_ALPHA]
                }
            })
            .collect();
        Self::TrueColor { rgba: rgba.into() }
    }
}

/// Where a glyph's pixels are.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum GlyphSource {
    /// In memory: an FNT v1 glyph, a few bytes cut from its font's one picture.
    Held(GlyphPixels),
    /// In the font's sprite file. A text is drawn from pages made of the glyphs once, so a font
    /// that kept their pixels too would hold every letter twice, and a font of large true-colour
    /// letters takes tens of megabytes.
    Sprite(SpriteGlyph),
}

/// A glyph that is a sprite of its font's file, decoded each time its pixels are asked for.
#[derive(Clone)]
pub(crate) struct SpriteGlyph {
    pub(crate) file: Arc<SpriteFile>,
    pub(crate) id: SpriteId,
    /// The picture of the file it shows, which other glyphs may show too.
    pub(crate) picture: PictureId,
    /// Whether the sprite is true-colour.
    pub(crate) true_color: bool,
}

impl SpriteGlyph {
    /// The pixels of the part of the sprite that draws, which is `held` large. The sprite was
    /// decoded once as its font was read, so this fails only when the file changed since: the
    /// glyph is then blank.
    fn pixels(&self, held: Size) -> GlyphPixels {
        let blank = || match self.true_color {
            true => GlyphPixels::TrueColor {
                rgba: vec![0; held.width as usize * held.height as usize * TRUE_COLOR_BYTES].into(),
            },
            false => GlyphPixels::Indexed {
                indices: vec![TRANSPARENT_INDEX; held.width as usize * held.height as usize].into(),
            },
        };
        let Ok(sprite) = self.file.decode(self.id) else {
            return blank();
        };
        let (part, pixels) = match sprite.pixels {
            SpritePixels::Indexed { indices, .. } => {
                let (part, indices) = trim_indices(sprite.size, indices);
                (
                    part,
                    GlyphPixels::Indexed {
                        indices: indices.into(),
                    },
                )
            }
            SpritePixels::TrueColor { rgba, opaque } => {
                let (part, rgba) = trim_true_color(sprite.size, rgba, opaque);
                (part, GlyphPixels::TrueColor { rgba: rgba.into() })
            }
        };
        if part.size == held && pixels.is_true_color() == self.true_color {
            pixels
        } else {
            blank()
        }
    }
}

impl PartialEq for SpriteGlyph {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.file, &other.file)
    }
}

impl Eq for SpriteGlyph {}

impl fmt::Debug for SpriteGlyph {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("SpriteGlyph").field(&self.id).finish()
    }
}

impl GlyphSource {
    pub(crate) fn is_true_color(&self) -> bool {
        match self {
            Self::Held(pixels) => pixels.is_true_color(),
            Self::Sprite(sprite) => sprite.true_color,
        }
    }

    /// The rows of its sprite, when they can be decoded one by one.
    pub(crate) fn rows(&self) -> Option<SpriteRows> {
        match self {
            Self::Sprite(sprite) if sprite.true_color => sprite.file.rows(sprite.id),
            _ => None,
        }
    }

    /// The picture of its font's file, for a glyph that is a sprite.
    pub(crate) fn picture(&self) -> Option<&PictureId> {
        match self {
            Self::Held(_) => None,
            Self::Sprite(sprite) => Some(&sprite.picture),
        }
    }

    /// The pixels, `held` large, drawn in `palette` when they are indices and it is given.
    pub(crate) fn pixels(&self, held: Size, palette: Option<&Palette>) -> GlyphPixels {
        let pixels = match self {
            Self::Held(pixels) => pixels.clone(),
            Self::Sprite(sprite) => sprite.pixels(held),
        };
        match palette {
            Some(palette) => pixels.drawn_in(palette),
            None => pixels,
        }
    }
}
