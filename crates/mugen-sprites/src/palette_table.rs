//! The palettes a sprite file holds, numbered by slot, so sprites that
//! share a palette point at the same slot.

use std::sync::Arc;

use crate::{IdentifiedPalette, Palette, PaletteId};

/// Every palette of a sprite file. SFF v1 adds a slot each time a sprite
/// carries its own palette; SFF v2 adds one slot per listed palette, in
/// file order, and keeps its id.
#[derive(Clone, Debug)]
pub(crate) struct PaletteTable {
    slots: Vec<Arc<Palette>>,
    identified: Vec<IdentifiedPalette>,
    /// Given to sprites without a palette, and to those of a table without slots: a grey ramp
    /// (our own rule, so such a sprite still shows its shapes). One shared copy, so every such
    /// sprite uses the same palette.
    fallback: Arc<Palette>,
}

impl Default for PaletteTable {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            identified: Vec::new(),
            fallback: Arc::new(Palette::grayscale()),
        }
    }
}

impl PaletteTable {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            slots: Vec::with_capacity(capacity),
            ..Self::default()
        }
    }

    /// Adds an SFF v1 palette and returns its slot.
    pub fn add(&mut self, palette: Palette) -> usize {
        self.slots.push(Arc::new(palette));
        self.slots.len() - 1
    }

    /// Adds an SFF v2 palette of `color_count` colours, as its header says, under its id and
    /// returns its slot.
    pub fn add_identified(&mut self, id: PaletteId, palette: Arc<Palette>, color_count: usize) -> usize {
        self.identified.push(IdentifiedPalette {
            id,
            palette: palette.clone(),
            color_count,
        });
        self.slots.push(palette);
        self.slots.len() - 1
    }

    pub fn get(&self, slot: usize) -> Option<&Arc<Palette>> {
        self.slots.get(slot)
    }

    /// The palette in a slot. A slot the table doesn't have gives the first slot's palette, as
    /// Ikemen-GO does; no slot, or a table without slots, gives the fallback.
    pub fn get_or_fallback(&self, slot: Option<usize>) -> &Arc<Palette> {
        let Some(slot) = slot else {
            return &self.fallback;
        };
        self.slots
            .get(slot)
            .or_else(|| self.slots.first())
            .unwrap_or(&self.fallback)
    }

    pub fn fallback(&self) -> &Arc<Palette> {
        &self.fallback
    }

    /// The SFF v2 palettes with their ids, in file order.
    pub fn identified(&self) -> &[IdentifiedPalette] {
        &self.identified
    }

    /// The first SFF v2 palette with this id.
    pub fn find(&self, id: PaletteId) -> Option<&Arc<Palette>> {
        self.identified
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| &entry.palette)
    }
}
