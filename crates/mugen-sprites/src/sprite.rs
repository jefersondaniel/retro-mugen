//! Decoded sprites and what the index knows about a sprite before decoding.

use std::sync::Arc;

use mugen_geometry::{IVec2, Size};

use crate::encoding::pcx;
use crate::{Palette, SpriteError};

/// Red, green, blue and alpha.
const RGBA_BYTES: usize = 4;
const TRANSPARENT_ALPHA: u8 = 0;
const OPAQUE_ALPHA: u8 = u8::MAX;

/// The pixels of a decoded sprite, one row after another. Two are equal when their pixels and
/// palettes are: a largest index, or being opaque, is what the pixels say, known or not.
#[derive(Clone, Debug)]
pub enum SpritePixels {
    /// One palette index per pixel. Index 0 is the transparent colour when
    /// the sprite is drawn masked.
    Indexed {
        indices: Vec<u8>,
        palette: Arc<Palette>,
        /// The largest of `indices` when decoding knew it without reading them again: exactly
        /// the largest, never more, for an engine that checks palettes against it. `None` when
        /// it isn't known (PNG rows taken as they are, plain PCX data, pixels made otherwise).
        /// An image of no pixels has 0. Whatever changes `indices` sets it again.
        largest_index: Option<u8>,
    },
    /// Four bytes (red, green, blue, alpha) per pixel.
    TrueColor {
        rgba: Vec<u8>,
        /// Whether decoding knew that every pixel has full alpha, without looking at them: they
        /// then draw to their edges, and multiplying them by their alpha changes nothing. False
        /// when it isn't known. Whatever changes `rgba` sets it again.
        opaque: bool,
    },
}

impl PartialEq for SpritePixels {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Indexed { indices, palette, .. },
                Self::Indexed {
                    indices: other_indices,
                    palette: other_palette,
                    ..
                },
            ) => indices == other_indices && palette == other_palette,
            (Self::TrueColor { rgba, .. }, Self::TrueColor { rgba: other_rgba, .. }) => rgba == other_rgba,
            (Self::Indexed { .. }, Self::TrueColor { .. }) | (Self::TrueColor { .. }, Self::Indexed { .. }) => false,
        }
    }
}

/// A decoded sprite.
#[derive(Clone, PartialEq, Debug)]
pub struct Sprite {
    pub size: Size,
    /// The point of the image placed at the sprite's position, counted from
    /// its top-left corner.
    pub axis: IVec2,
    pub pixels: SpritePixels,
}

impl Sprite {
    /// Decodes a standalone 8-bit PCX image, such as the one inside an FNT
    /// v1 font. Its last 768 bytes are its palette, as in Ikemen-GO; an
    /// image too short to hold one is grayscale.
    pub fn from_pcx(data: &[u8]) -> Result<Self, SpriteError> {
        let size = pcx::image_size(data)?;
        let (pixels, palette) = match data.len().checked_sub(pcx::PALETTE_LENGTH) {
            Some(palette_start) if palette_start >= pcx::HEADER_LENGTH => (
                &data[..palette_start],
                Palette::from_bytes(&data[palette_start..], pcx::COLOR_STRIDE),
            ),
            _ => (data, Palette::grayscale()),
        };
        let decoded = pcx::decode_indices(pixels, size, Vec::new())?;
        Ok(Self {
            size,
            axis: IVec2::ZERO,
            pixels: SpritePixels::Indexed {
                indices: decoded.indices,
                palette: Arc::new(palette),
                largest_index: decoded.largest_index,
            },
        })
    }

    /// The image as red, green, blue, alpha bytes. With `masked`, palette
    /// index 0 becomes fully transparent.
    pub fn to_rgba(&self, masked: bool) -> Vec<u8> {
        match &self.pixels {
            SpritePixels::TrueColor { rgba, .. } => rgba.clone(),
            SpritePixels::Indexed { indices, palette, .. } => {
                let mut rgba = Vec::with_capacity(indices.len() * RGBA_BYTES);
                for &index in indices {
                    let color = palette.color(index);
                    let alpha = if masked && index == Palette::TRANSPARENT_INDEX {
                        TRANSPARENT_ALPHA
                    } else {
                        OPAQUE_ALPHA
                    };
                    rgba.extend_from_slice(&[color.red, color.green, color.blue, alpha]);
                }
                rgba
            }
        }
    }
}

/// What the index says about a sprite, known without decoding it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SpriteInfo {
    pub size: Size,
    pub axis: IVec2,
    /// Bits per pixel, as the file gives them: an SFF v2 sprite's header says, 8 for a sprite
    /// of 256 colours, 5 for one of 32, 24 or 32 for a true-colour one; every SFF v1 sprite is
    /// [`PCX_COLOR_DEPTH`]; a sprite without pixels [`NO_COLOR_DEPTH`].
    pub color_depth: u8,
}

/// The colour depth of an SFF v1 sprite: a PCX image of 256 colours.
pub const PCX_COLOR_DEPTH: u8 = 8;
/// The colour depth of a sprite without pixels.
pub const NO_COLOR_DEPTH: u8 = 0;
