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

use crate::images::premultiply::premultiply;
use crate::images::sprite_texture::HeldPart;

/// Red, green, blue and alpha.
const RGBA_BYTES: usize = 4;

/// The engine image of the part of a true-colour sprite of `size` that draws, from its straight
/// `rgba` pixels, known to be `opaque` or not, and which part that is. A sprite that draws nothing
/// keeps its first pixel, so that it is still a sprite, with its size and axis.
pub(crate) fn drawn_true_color_image(size: Size, rgba: Vec<u8>, opaque: bool) -> anyhow::Result<(HeldPart, ImageData)> {
    let (part, held) = trim_true_color(size, rgba, opaque);
    if held.is_empty() {
        let pixel = Size::new(1, 1);
        let image = true_color_image(pixel.width, pixel.height, vec![0; RGBA_BYTES], false)?;
        return Ok((SpritePart::whole(pixel).into(), image));
    }
    Ok((
        part.into(),
        true_color_image(part.size.width, part.size.height, held, opaque)?,
    ))
}

/// `image`, made from the true-colour sprite `id` of `file`, of all of it when `whole`, else of what
/// it draws: the engine needn't keep its pixels, as they are read from the file again if the GPU
/// loses them. On a device with little memory the pictures of a title screen would otherwise be
/// held twice, by the program and by the GPU.
pub(crate) fn read_again_from(image: ImageData, file: &Arc<SpriteFile>, id: SpriteId, whole: bool) -> ImageData {
    let file = Arc::clone(file);
    image.made_again_by(move || {
        let sprite = file.decode(id).ok()?;
        let SpritePixels::TrueColor { rgba, opaque } = sprite.pixels else {
            return None;
        };
        let mut rgba = match whole {
            true => rgba,
            false => trim_true_color(sprite.size, rgba, opaque).1,
        };
        if rgba.is_empty() {
            rgba = vec![0; RGBA_BYTES];
        }
        if !opaque {
            premultiply(&mut rgba);
        }
        Some(rgba)
    })
}

/// The engine image of a true-colour sprite's straight `rgba` pixels, known to be `opaque` or not:
/// premultiplied and sampled linearly.
pub(crate) fn true_color_image(width: u32, height: u32, mut rgba: Vec<u8>, opaque: bool) -> anyhow::Result<ImageData> {
    if !opaque {
        premultiply(&mut rgba);
    }
    Ok(ImageData::premultiplied_rgba8(width, height, rgba)?.with_filter(TextureFilter::Linear))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_true_color_image_is_premultiplied_and_sampled_linearly() {
        let image = true_color_image(1, 1, vec![100, 200, 50, 51], false).unwrap();
        assert_eq!(image.alpha_mode(), AlphaMode::Premultiplied);
        assert_eq!(image.filter(), TextureFilter::Linear);
        // 100, 200 and 50 at a fifth of full alpha.
        assert_eq!(image.pixels(), [20, 40, 10, 51]);
    }
}
