//! The 256 colours of an indexed sprite.

use std::sync::Arc;

use crate::{Color, PaletteId};

/// The 256 colours of an indexed sprite.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Palette {
    colors: [Color; Palette::COLOR_COUNT],
}

impl Palette {
    /// One colour for each value of an 8-bit pixel.
    pub const COLOR_COUNT: usize = 256;
    /// The index drawn as transparent when a sprite is drawn masked.
    pub const TRANSPARENT_INDEX: u8 = 0;
    /// Red, green and blue, in an `.act` file.
    const ACT_COLOR_STRIDE: usize = 3;
    /// The colours of an `.act` file.
    const ACT_LENGTH: usize = Self::COLOR_COUNT * Self::ACT_COLOR_STRIDE;

    pub fn new(colors: [Color; Palette::COLOR_COUNT]) -> Self {
        Self { colors }
    }

    /// Reads up to 256 colours of `stride` bytes each (red, green, blue,
    /// then any padding). Missing colours are black.
    pub fn from_bytes(bytes: &[u8], stride: usize) -> Self {
        let mut colors = [Color::BLACK; Palette::COLOR_COUNT];
        for (color, chunk) in colors.iter_mut().zip(bytes.chunks_exact(stride)) {
            *color = Color::new(chunk[0], chunk[1], chunk[2]);
        }
        Self { colors }
    }

    /// Reads an `.act` file, whose colours are stored last first. `None` when it
    /// is too short to hold all of them.
    pub fn from_act(bytes: &[u8]) -> Option<Self> {
        let colors = bytes.get(..Self::ACT_LENGTH)?;
        let mut palette = Self::from_bytes(colors, Self::ACT_COLOR_STRIDE);
        palette.colors.reverse();
        Some(palette)
    }

    /// Used when a sprite has no palette of its own.
    pub fn grayscale() -> Self {
        let mut colors = [Color::BLACK; Palette::COLOR_COUNT];
        for (index, color) in colors.iter_mut().enumerate() {
            *color = Color::new(index as u8, index as u8, index as u8);
        }
        Self { colors }
    }

    pub fn color(&self, index: u8) -> Color {
        self.colors[index as usize]
    }

    pub fn colors(&self) -> &[Color; Palette::COLOR_COUNT] {
        &self.colors
    }

    pub fn colors_mut(&mut self) -> &mut [Color; Palette::COLOR_COUNT] {
        &mut self.colors
    }
}

/// An SFF v2 palette and its id.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IdentifiedPalette {
    pub id: PaletteId,
    pub palette: Arc<Palette>,
    /// How many colours its header says it has: 256 for most, 32 for one drawn with 5-bit
    /// sprites, whatever its colours past those are.
    pub color_count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_act_file_stores_its_colours_last_first() {
        let mut bytes = vec![0; 768];
        bytes[..3].copy_from_slice(&[1, 2, 3]);
        bytes[765..].copy_from_slice(&[4, 5, 6]);
        let palette = Palette::from_act(&bytes).unwrap();
        assert_eq!(palette.color(255), Color::new(1, 2, 3));
        assert_eq!(palette.color(0), Color::new(4, 5, 6));
    }

    #[test]
    fn a_short_act_file_is_no_palette() {
        assert!(Palette::from_act(&[0; 767]).is_none());
    }
}
