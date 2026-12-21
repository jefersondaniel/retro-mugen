//! [`SpriteTexture`]: a sprite as the engine draws it, and [`ItemSource`], the
//! engine image an item shows.

use engine::prelude::*;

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
#[derive(Clone, Copy)]
pub struct SpriteTexture {
    pub(crate) source: ItemSource,
    pub size: Vec2,
    pub axis: Vec2,
}

impl SpriteTexture {
    /// Whether it is a palette variant of an indexed image, rather than a true-colour image.
    #[cfg(test)]
    pub(crate) fn is_paletted(&self) -> bool {
        matches!(self.source, ItemSource::PaletteVariant(_))
    }
}
