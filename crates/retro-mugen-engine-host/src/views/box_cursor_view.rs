//! [`BoxCursorView`]: the menu's box cursor.
//!
//! It has a layer of its own, and moving it to another menu item leaves the menu's letters
//! cached.
//!
//! The cursor is one white sprite mixed with what is under it: its opacity is the glow the title
//! state gives it each frame, what is under it showing through by the rest, so the box pulses
//! between faint and bright. Moving it to another item moves its layer. Follows Ikemen-GO, whose
//! box cursor is a rectangle mixed with source weight `alpha` and destination weight
//! `255 - alpha` as its pulse rises and falls.

use engine::prelude::*;
use engine::Renderer;
use mugen_geometry::{CoordinateSpace, IVec2};
use mugen_screens::{BoxCursor, BoxCursorLook};
use mugen_sprites::Color as SpriteColor;

use crate::images::{ScreenImages, MAXIMUM_CHANNEL_VALUE};
use crate::views::draw_layer::DrawLayer;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::menu_view::MenuSource;
use crate::views::view_layers::ViewLayers;

/// How the cursor is drawn over the screen: mixed with what is under it by its opacity.
const CURSOR_BLENDING: BlendMode = BlendMode::Alpha;

pub(crate) struct BoxCursorView {
    layer: LayerId,
    item: ItemId,
    cursor: BoxCursor,
    space: CoordinateSpace,
    applied: Option<Option<BoxCursorLook>>,
}

impl BoxCursorView {
    /// `None` when the menu has no box cursor.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        source: MenuSource,
    ) -> anyhow::Result<Option<Self>> {
        let menu = &source.title.menu;
        let Some(cursor) = menu.box_cursor else {
            return Ok(None);
        };
        // Follows Ikemen-GO: the cursor keeps to its own box alone, which it fills, so its layer
        // isn't clipped. The menu's window doesn't cut it, and it shows even when the window is
        // empty and the items don't.
        let layer = view_layers.create_layer(renderer, priorities)?;
        let white = images.white(renderer)?;
        let init = DrawLayer::from_layer(layer)
            .next_sprite()
            .blend(CURSOR_BLENDING)
            .visible(false);
        let item = renderer.create_sprite(white.sprite(), init)?;
        Ok(Some(Self {
            layer,
            item,
            cursor,
            space: *source.space,
            applied: None,
        }))
    }

    /// Shows the cursor as `look` says, glowing around the selected item, or hides it when there
    /// is none.
    pub(crate) fn update(&mut self, renderer: &mut Renderer, look: Option<BoxCursorLook>) -> anyhow::Result<()> {
        if self.applied == Some(look) {
            return Ok(());
        }
        self.applied = Some(look);
        let Some(look) = look else {
            renderer.update_sprite(self.item, SpriteMutation::new().visible(false))?;
            return Ok(());
        };
        let (corner, size) = self.placed(look.anchor);
        renderer.set_layer_transform(self.layer, Transform2D::translation(corner))?;
        renderer.update_sprite(
            self.item,
            SpriteMutation::new()
                .scale(size)
                .color_mod(glow_color(look.color))
                .visible(true),
        )?;
        Ok(())
    }

    /// Where the cursor goes around the item at `anchor`, and how big it is, in output pixels.
    /// Both corners of its coords are covered, so it is one pixel wider and taller than they are
    /// apart. Its corner is cut down to a whole output pixel and its size rounded to one.
    /// Follows Ikemen-GO.
    fn placed(&self, anchor: Vec2) -> (Vec2, Vec2) {
        let corner = self.space.to_output(anchor + self.cursor.top_left.as_vec2()).trunc();
        let covered = self.cursor.bottom_right - self.cursor.top_left + IVec2::ONE;
        let size = (covered.as_vec2() * self.space.scale).round().max(Vec2::ZERO);
        (corner, size)
    }
}

/// The colour and opacity the cursor is drawn with for the glow `glow` the title state gives: its
/// brightest channel is how opaque the box is, and the glow's hue, at full brightness, its colour.
/// A white glow draws a white box, as opaque as the glow is bright; a black one, nothing.
fn glow_color(glow: SpriteColor) -> Color {
    let brightest = glow.red.max(glow.green).max(glow.blue);
    if brightest == 0 {
        return Color::rgba(1.0, 1.0, 1.0, 0.0);
    }
    let brightest = f32::from(brightest);
    let hue = |channel: u8| f32::from(channel) / brightest;
    Color::rgba(
        hue(glow.red),
        hue(glow.green),
        hue(glow.blue),
        brightest / MAXIMUM_CHANNEL_VALUE,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glow_is_the_boxs_opacity_and_its_hue_the_boxs_colour() {
        assert_eq!(
            glow_color(SpriteColor::new(51, 51, 51)),
            Color::rgba(1.0, 1.0, 1.0, 0.2),
            "a grey glow: a white box a fifth opaque"
        );
        assert_eq!(
            glow_color(SpriteColor::new(255, 255, 255)),
            Color::rgba(1.0, 1.0, 1.0, 1.0)
        );
        assert_eq!(glow_color(SpriteColor::new(0, 0, 0)).a, 0.0, "no glow shows nothing");
        let tinted = glow_color(SpriteColor::new(20, 40, 40));
        assert_eq!((tinted.r, tinted.g, tinted.b), (0.5, 1.0, 1.0));
        assert_eq!(tinted.a, 40.0 / MAXIMUM_CHANNEL_VALUE);
    }
}
