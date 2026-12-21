//! [`PaletteCache`]: engine palettes made from M.U.G.E.N palettes.

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_sprites::Palette as SpritePalette;

use crate::images::engine_values::engine_palette;

/// Engine palettes made from M.U.G.E.N palettes, by the palette's address.
#[derive(Default)]
pub(crate) struct PaletteCache {
    palettes: HashMap<usize, CachedPalette>,
}

/// An engine palette and the M.U.G.E.N palette it was made from, held so
/// its address stays its own.
struct CachedPalette {
    _source: Arc<SpritePalette>,
    engine: Palette,
}

impl PaletteCache {
    /// The key of a palette, made into an engine palette the first time.
    pub(crate) fn add(&mut self, palette: &Arc<SpritePalette>) -> anyhow::Result<usize> {
        let key = Arc::as_ptr(palette) as usize;
        if let Entry::Vacant(entry) = self.palettes.entry(key) {
            entry.insert(CachedPalette {
                _source: palette.clone(),
                engine: engine_palette(palette)?,
            });
        }
        Ok(key)
    }

    pub(crate) fn engine(&self, key: usize) -> Palette {
        self.palettes[&key].engine.clone()
    }
}

/// A palette variant for a mask, made the first time it is asked for.
pub(crate) fn variant(
    renderer: &mut Renderer,
    slot: &mut Option<PaletteVariant>,
    image: IndexedImage,
    palette: impl FnOnce() -> Palette,
    mask: MaskPolicy,
) -> anyhow::Result<PaletteVariant> {
    if let Some(variant) = slot {
        return Ok(*variant);
    }
    let variant = renderer.palette_variant(image, palette(), mask)?;
    *slot = Some(variant);
    Ok(variant)
}
