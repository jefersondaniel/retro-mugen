//! True-colour sprite pixels as they are drawn.
//!
//! A true-colour sprite (SFF v2 PNG24 or PNG32) is given to the engine as a premultiplied image
//! it samples linearly, so a pixel between two of different alpha mixes their colours by alpha.
//! Paletted sprites never come here: they stay nearest and unmultiplied.
//!
//! Each colour is multiplied by its alpha once, as the image is made, the way Ikemen-GO does it
//! for every true-colour sprite: stage, screen elements, fighters, portraits and glyphs alike.

use std::sync::Arc;

use engine::prelude::*;
use mugen_geometry::Size;
use mugen_sprites::{trim_true_color, SpriteFile, SpriteId, SpritePart, SpritePixels};

use crate::images::sprite_texture::HeldPart;

/// Red, green, blue and alpha.
const RGBA_BYTES: usize = 4;
/// Where a pixel's alpha is among its bytes.
const ALPHA_BYTE: usize = 3;
/// A level of 255: full alpha, or the brightest colour.
const FULL_LEVEL: u32 = u8::MAX as u32;
/// What spreads an 8-bit level over 16 bits: 255 becomes 65535.
const SIXTEEN_BIT_SPREAD: u32 = 0x101;
/// What takes a 16-bit level back to 8 bits, dropping the low byte.
const BACK_TO_EIGHT_BITS: u32 = 8;

/// Multiplies every colour of `rgba` by its alpha. Follows Ikemen-GO, which converts straight
/// colours as Go's colour packages do: the colour spread over 16 bits, times the alpha over 255,
/// rounded down, then its low byte dropped. So an opaque pixel keeps its colours, a transparent
/// one has none left, and the rest are at most one level brighter than the colour times the
/// alpha over 255, rounded down.
pub(crate) fn premultiply(rgba: &mut [u8]) {
    for pixel in rgba.chunks_exact_mut(RGBA_BYTES) {
        let alpha = u32::from(pixel[ALPHA_BYTE]);
        for channel in &mut pixel[..ALPHA_BYTE] {
            *channel = premultiplied_level(*channel, alpha);
        }
    }
}

/// `level` multiplied by `alpha`, both from 0 to 255, as [`premultiply`] multiplies them.
fn premultiplied_level(level: u8, alpha: u32) -> u8 {
    let spread = u32::from(level) * SIXTEEN_BIT_SPREAD;
    // At most 65535: a byte once shifted back.
    ((spread * alpha / FULL_LEVEL) >> BACK_TO_EIGHT_BITS) as u8
}

/// The engine image of the part of a true-colour sprite of `size` that draws, from its straight
/// `rgba` pixels, and which part that is. A sprite that draws nothing keeps its first pixel, so
/// that it is still a sprite, with its size and axis.
pub(crate) fn drawn_true_color_image(size: Size, rgba: Vec<u8>) -> anyhow::Result<(HeldPart, ImageData)> {
    let (part, held) = trim_true_color(size, rgba);
    if held.is_empty() {
        let pixel = Size::new(1, 1);
        let image = true_color_image(pixel.width, pixel.height, vec![0; RGBA_BYTES])?;
        return Ok((SpritePart::whole(pixel).into(), image));
    }
    Ok((part.into(), true_color_image(part.size.width, part.size.height, held)?))
}

/// `image`, made from the true-colour sprite `id` of `file`, of all of it when `whole`, else of what
/// it draws: the engine needn't keep its pixels, as they are read from the file again if the GPU
/// loses them. On a device with little memory the pictures of a title screen would otherwise be
/// held twice, by the program and by the GPU.
pub(crate) fn read_again_from(image: ImageData, file: &Arc<SpriteFile>, id: SpriteId, whole: bool) -> ImageData {
    let file = Arc::clone(file);
    image.made_again_by(move || {
        let sprite = file.decode(id).ok()?;
        let SpritePixels::TrueColor { rgba } = sprite.pixels else {
            return None;
        };
        let mut rgba = match whole {
            true => rgba,
            false => trim_true_color(sprite.size, rgba).1,
        };
        if rgba.is_empty() {
            rgba = vec![0; RGBA_BYTES];
        }
        premultiply(&mut rgba);
        Some(rgba)
    })
}

/// The engine image of a true-colour sprite's straight `rgba` pixels: premultiplied and
/// sampled linearly.
pub(crate) fn true_color_image(width: u32, height: u32, mut rgba: Vec<u8>) -> anyhow::Result<ImageData> {
    premultiply(&mut rgba);
    Ok(ImageData::premultiplied_rgba8(width, height, rgba)?.with_filter(TextureFilter::Linear))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_multiplied_by_alpha_as_ikemen_go_converts_them() {
        #[rustfmt::skip]
        let mut rgba = vec![
            // Opaque: as it was.
            200, 100, 1, 255,
            // Transparent: no colour left.
            200, 100, 1, 0,
            // Half: 255 at 128 is 128, and 200 at 128 a hundred.
            255, 200, 0, 128,
            // Where rounding down and rounding to the nearest part: 4 at 191 is 2.996 levels,
            // which the 16-bit spread takes to 3; 10 at 127 is 4.98 levels, kept at 4.
            4, 10, 255, 191,
            10, 4, 128, 127,
        ];
        premultiply(&mut rgba);
        #[rustfmt::skip]
        let expected = [
            200, 100, 1, 255,
            0, 0, 0, 0,
            128, 100, 0, 128,
            3, 7, 191, 191,
            4, 1, 63, 127,
        ];
        assert_eq!(rgba, expected);
    }

    #[test]
    fn a_true_color_image_is_premultiplied_and_sampled_linearly() {
        let image = true_color_image(1, 1, vec![100, 200, 50, 51]).unwrap();
        assert_eq!(image.alpha_mode(), AlphaMode::Premultiplied);
        assert_eq!(image.filter(), TextureFilter::Linear);
        // 100, 200 and 50 at a fifth of full alpha.
        assert_eq!(image.pixels(), [20, 40, 10, 51]);
    }
}
