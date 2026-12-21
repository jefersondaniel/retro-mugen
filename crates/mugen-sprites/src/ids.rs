//! The ids that name sprites and palettes inside a sprite file.

use mugen_text::{FromValue, ValueList};

/// A sprite, as written in M.U.G.E.N files: `spriteno = 0,1`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SpriteId {
    pub group: i32,
    pub image: i32,
}

impl SpriteId {
    pub const fn new(group: i32, image: i32) -> Self {
        Self { group, image }
    }
}

/// `group, image`. A missing image number reads as 0.
impl FromValue for SpriteId {
    fn from_value(value: &str) -> Option<Self> {
        let list = ValueList::new(value);
        Some(SpriteId::new(list.integer(0)?, list.integer(1).unwrap_or(0)))
    }
}

/// A palette of an SFF v2 file, as `group, item`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct PaletteId {
    pub group: i32,
    pub item: i32,
}

impl PaletteId {
    pub const fn new(group: i32, item: i32) -> Self {
        Self { group, item }
    }
}
