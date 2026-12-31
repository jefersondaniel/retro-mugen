//! [`Illustration`]: the pictures the program draws in its own messages (`illustrations/`),
//! compiled in as PNGs and decoded only when a box that shows one is made.

use std::io::Cursor;

use anyhow::{bail, Context};
use mugen_geometry::Size;

use crate::images::area_average::shrink_by_area;
use crate::images::premultiply::premultiply;

/// A finger tapping a phone's screen. Made for retro-mugen; see `illustrations/README.md`.
const TAP: &[u8] = include_bytes!("../../illustrations/tap.png");
/// A controller. Made for retro-mugen; see `illustrations/README.md`.
const CONTROLLER: &[u8] = include_bytes!("../../illustrations/controller.png");

/// One of the program's pictures.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Illustration {
    /// For the prompt saying a tap starts the sound.
    Tap,
    /// For the prompt saying the game needs a controller.
    Controller,
}

/// A picture's premultiplied pixels and its size.
pub(crate) struct IllustrationPixels {
    pub(crate) size: Size,
    pub(crate) rgba: Vec<u8>,
}

impl Illustration {
    fn png(self) -> &'static [u8] {
        match self {
            Self::Tap => TAP,
            Self::Controller => CONTROLLER,
        }
    }

    /// Its straight pixels, decoded from its PNG, and their size.
    fn decoded(self) -> anyhow::Result<(Size, Vec<u8>)> {
        let mut decoder = png::Decoder::new(Cursor::new(self.png()));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().context("an illustration's PNG")?;
        let buffer_size = reader.output_buffer_size().context("an illustration too large")?;
        let mut rgba = vec![0; buffer_size];
        let frame = reader.next_frame(&mut rgba).context("an illustration's pixels")?;
        if frame.color_type != png::ColorType::Rgba {
            bail!(
                "illustration {self:?} isn't red, green, blue and alpha: {:?}",
                frame.color_type
            );
        }
        rgba.truncate(frame.buffer_size());
        Ok((Size::new(frame.width, frame.height), rgba))
    }

    /// Its pixels made no larger than `side` on either side, keeping its shape, premultiplied:
    /// shrunk once by the area each pixel covers, or as drawn when it is no larger already.
    pub(crate) fn pixels_within(self, side: u32) -> anyhow::Result<IllustrationPixels> {
        let (size, mut rgba) = self.decoded()?;
        let longest = size.width.max(size.height);
        if longest <= side {
            premultiply(&mut rgba);
            return Ok(IllustrationPixels { size, rgba });
        }
        let shrunk_side = |own: u32| (u64::from(own) * u64::from(side) / u64::from(longest)).max(1) as u32;
        let shrunk = Size::new(shrunk_side(size.width), shrunk_side(size.height));
        Ok(IllustrationPixels {
            size: shrunk,
            rgba: shrink_by_area(&rgba, size, shrunk),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Red, green, blue and alpha.
    const RGBA_BYTES: usize = 4;
    /// The size the illustrations are drawn at (`illustrations/README.md`).
    const DRAWN_SIZE: Size = Size::new(512, 512);

    /// The icons leave their corners transparent, and they stay nearly so shrunk, so the panel
    /// shows there.
    const MOST_CORNER_ALPHA: u8 = 8;
    /// Both icons are opaque in their middle.
    const LEAST_MIDDLE_ALPHA: u8 = 250;

    #[test]
    fn every_illustration_decodes_shrinks_to_the_side_asked_white_with_its_corners_clear() {
        for illustration in [Illustration::Tap, Illustration::Controller] {
            let (size, _) = illustration.decoded().unwrap();
            assert_eq!(size, DRAWN_SIZE, "{illustration:?} as drawn");
            for side in [120, 197, 360] {
                let pixels = illustration.pixels_within(side).unwrap();
                assert_eq!(pixels.size, Size::new(side, side), "{illustration:?} at {side}");
                assert_eq!(pixels.rgba.len(), (side * side) as usize * RGBA_BYTES);
                let alpha = |x: u32, y: u32| pixels.rgba[(y * side + x) as usize * RGBA_BYTES + RGBA_BYTES - 1];
                let far = side - 1;
                for (x, y) in [(0, 0), (far, 0), (0, far), (far, far)] {
                    assert!(
                        alpha(x, y) <= MOST_CORNER_ALPHA,
                        "{illustration:?} at {side}: corner {x},{y} is {}",
                        alpha(x, y)
                    );
                }
                assert!(
                    alpha(side / 2, side / 2) >= LEAST_MIDDLE_ALPHA,
                    "{illustration:?} at {side}"
                );
                // White, premultiplied: every colour as bright as its alpha, give or take the
                // rounding of a level, so the tint is all the colour the icon has.
                assert!(pixels.rgba.chunks_exact(RGBA_BYTES).all(|pixel| pixel[..RGBA_BYTES - 1]
                    .iter()
                    .all(|&channel| channel.abs_diff(pixel[RGBA_BYTES - 1]) <= 1)));
            }
        }
    }

    #[test]
    fn an_illustration_asked_larger_than_drawn_keeps_its_own_size() {
        let pixels = Illustration::Tap.pixels_within(700).unwrap();
        assert_eq!(pixels.size, DRAWN_SIZE);
    }
}
