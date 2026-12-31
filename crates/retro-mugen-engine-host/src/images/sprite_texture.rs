//! [`SpriteTexture`]: a sprite as the engine draws it, and [`ItemSource`], the
//! engine image an item shows.

use engine::prelude::*;
use mugen_sprites::SpritePart;

/// What an engine item shows: a palette variant of an indexed image, or a
/// true-colour image. Unlike the engine's sources it is `Copy` and can be
/// compared.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ItemSource {
    PaletteVariant(PaletteVariant),
    Image(Image),
}

impl ItemSource {
    pub(crate) fn sprite(self) -> SpriteSource {
        match self {
            ItemSource::PaletteVariant(variant) => SpriteSource::PaletteVariant(variant),
            ItemSource::Image(image) => SpriteSource::Image(image),
        }
    }

    pub(crate) fn mesh(self) -> MeshSource {
        match self {
            ItemSource::PaletteVariant(variant) => MeshSource::PaletteVariant(variant),
            ItemSource::Image(image) => MeshSource::Image(image),
        }
    }
}

/// A sprite made ready to draw: its engine image, with the palette and
/// mask already chosen, and the sprite's size and axis.
///
/// The image can hold only the part of the sprite that draws. The sprite is placed, spaced and
/// measured by its own `size` and `axis`, and its item drawn with [`Self::origin`] and
/// [`Self::drawn_size`], so it shows where the whole of it would.
#[derive(Clone, Copy)]
pub struct SpriteTexture {
    pub(crate) source: ItemSource,
    pub size: Vec2,
    pub axis: Vec2,
    /// The part of the sprite its image holds.
    pub(crate) held: HeldPart,
}

/// The part of a sprite its image holds, in the sprite's pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct HeldPart {
    /// Its top-left corner, from the sprite's.
    pub(crate) corner: Vec2,
    pub(crate) size: Vec2,
}

impl HeldPart {
    /// All of a sprite of `size`.
    pub(crate) fn whole(size: Vec2) -> Self {
        Self {
            corner: Vec2::ZERO,
            size,
        }
    }

    /// Whether `part` of the sprite is within it.
    pub(crate) fn has(&self, part: SpritePart) -> bool {
        let part = Self::from(part);
        self.corner.cmple(part.corner).all() && (part.corner + part.size).cmple(self.corner + self.size).all()
    }
}

impl From<SpritePart> for HeldPart {
    fn from(part: SpritePart) -> Self {
        Self {
            corner: part.corner.as_vec2(),
            size: part.size.as_vec2(),
        }
    }
}

impl SpriteTexture {
    /// The sprite's axis from the corner of what its image holds: the point of the image its item
    /// is placed, turned and flipped about.
    pub(crate) fn origin(&self) -> Vec2 {
        self.axis - self.held.corner
    }

    /// The size of what its image holds.
    pub(crate) fn drawn_size(&self) -> Vec2 {
        self.held.size
    }

    /// Whether it is a palette variant of an indexed image, rather than a true-colour image.
    #[cfg(test)]
    pub(crate) fn is_paletted(&self) -> bool {
        matches!(self.source, ItemSource::PaletteVariant(_))
    }
}
