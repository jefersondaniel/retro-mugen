//! [`SpriteUse`]: how a screen draws a sprite, as far as its image depends on it.

use engine::prelude::*;

/// How a screen draws a sprite, as far as its image depends on it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SpriteUse {
    pub(crate) mask: MaskPolicy,
    /// Whether its image holds all of it, even what draws nothing: for a mesh that places the
    /// sprite's own rows or repeats it, empty edges and all.
    pub(crate) whole: bool,
}

impl SpriteUse {
    /// Drawn with `mask` by a mesh that needs all of the sprite.
    pub(crate) fn whole(mask: MaskPolicy) -> Self {
        Self { mask, whole: true }
    }
}

/// Drawn as an item of its own, which needs only what the sprite draws.
impl From<MaskPolicy> for SpriteUse {
    fn from(mask: MaskPolicy) -> Self {
        Self { mask, whole: false }
    }
}
