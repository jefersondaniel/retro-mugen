//! M.U.G.E.N values in the engine's units: blend weights, colours, palettes
//! and clip rectangles.

use engine::prelude::*;
use engine::BlendWeight;
use mugen_geometry::Rectangle;
use mugen_sprites::{Blending, Color as SpriteColor, Palette as SpritePalette, FULL_WEIGHT as FULL_MUGEN_WEIGHT};

/// The largest 8-bit colour channel, which is 1.0 in the engine's colours.
pub(crate) const MAXIMUM_CHANNEL_VALUE: f32 = u8::MAX as f32;

/// The engine blend mode for a M.U.G.E.N blending.
pub fn blend_mode(blending: Blending) -> BlendMode {
    match blending {
        Blending::None => BlendMode::Alpha,
        Blending::Subtract => BlendMode::Subtract,
        Blending::Add {
            source_weight: FULL_MUGEN_WEIGHT,
            destination_weight: FULL_MUGEN_WEIGHT,
        } => BlendMode::Add,
        Blending::Add {
            source_weight,
            destination_weight,
        } => BlendMode::AlphaSrcDst {
            src: engine_weight(source_weight),
            dst: engine_weight(destination_weight),
        },
    }
}

/// A M.U.G.E.N weight (out of 256) as an engine weight, kept exact: `208`
/// is 0.8125, not the nearest 255th, which rounds some colours one level
/// away. M.U.G.E.N allows weights above full strength; the
/// engine can't go past it, so they are capped there.
pub(crate) fn engine_weight(weight: u16) -> BlendWeight {
    let capped = weight.min(FULL_MUGEN_WEIGHT);
    BlendWeight::new(f32::from(capped) / f32::from(FULL_MUGEN_WEIGHT))
        .expect("a weight capped at full strength lies in 0.0..=1.0")
}

/// An 8-bit colour as an opaque engine colour.
pub(crate) fn engine_color(color: SpriteColor) -> Color {
    Color::rgb(
        color.red as f32 / MAXIMUM_CHANNEL_VALUE,
        color.green as f32 / MAXIMUM_CHANNEL_VALUE,
        color.blue as f32 / MAXIMUM_CHANNEL_VALUE,
    )
}

pub(crate) fn engine_palette(palette: &SpritePalette) -> anyhow::Result<Palette> {
    let colors: Vec<Color> = palette.colors().iter().copied().map(engine_color).collect();
    Palette::from_colors(colors)
}

/// The engine clip for a rectangle in output pixels. `None` when the
/// rectangle is empty, so nothing clipped to it can show.
pub(crate) fn item_clip(rectangle: Rectangle) -> anyhow::Result<Option<ItemClip>> {
    if rectangle.width() <= 0.0 || rectangle.height() <= 0.0 {
        return Ok(None);
    }
    Ok(Some(ItemClip::screen_xywh(
        rectangle.left,
        rectangle.top,
        rectangle.width(),
        rectangle.height(),
    )?))
}

/// The engine clip for a whole layer, from a rectangle in output pixels. It
/// stays put when the layer moves, and moving the layer costs no rebuild.
/// `None` when the rectangle is empty, so nothing on the layer can show.
pub(crate) fn layer_clip(rectangle: Rectangle) -> anyhow::Result<Option<LayerClip>> {
    if rectangle.width() <= 0.0 || rectangle.height() <= 0.0 {
        return Ok(None);
    }
    Ok(Some(LayerClip::screen_xywh(
        rectangle.left,
        rectangle.top,
        rectangle.width(),
        rectangle.height(),
    )?))
}
