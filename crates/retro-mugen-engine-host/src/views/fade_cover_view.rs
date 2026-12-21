//! [`FadeCoverView`]: a storyboard scene's fade through a colour other than black.

use engine::prelude::*;
use engine::Renderer;
use mugen_geometry::Rectangle;
use mugen_screens::{SceneDefinition, ScreenFade};
use mugen_sprites::Color as SpriteColor;

use crate::images::{engine_color, ScreenImages};
use crate::views::draw_layer::DrawLayer;
use crate::views::fade_colors::kept_share;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::view_layers::ViewLayers;

/// One rectangle of the fade's colour over the whole picture, as opaque as the share the fade
/// covers. Follows Ikemen-GO. A fade through black needs none: it is multiplied into what draws,
/// as [`FadeColors`](crate::views::fade_colors::FadeColors) says.
pub(crate) struct FadeCoverView {
    item: ItemId,
    /// What it shows, as last applied: `None` while it is hidden.
    applied: Option<Color>,
}

impl FadeCoverView {
    /// Whether `scene` fades through a colour the cover draws.
    pub(crate) fn is_needed_by(scene: &SceneDefinition) -> bool {
        [scene.fade_in, scene.fade_out]
            .iter()
            .any(|fade| fade.time > 0 && fade.color != SpriteColor::BLACK)
    }

    /// Makes the cover, hidden, over `output`, on a layer of its own above every layer made
    /// before it.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        output: Rectangle,
    ) -> anyhow::Result<Self> {
        let mut layer = DrawLayer::from_layer(view_layers.create_unfaded_layer(renderer, priorities)?);
        let white = images.white(renderer)?;
        // Rounded up to whole pixels, so it covers the last row of a picture whose height isn't
        // whole, as the output is rounded.
        let size = output.size().ceil();
        let init = layer
            .next_sprite()
            .position(output.position())
            .scale(size)
            .blend(BlendMode::Alpha)
            .visible(false);
        Ok(Self {
            item: renderer.create_sprite(white.sprite(), init)?,
            applied: None,
        })
    }

    /// Shows `fade`, or hides the cover for a fade that covers nothing or goes through black.
    pub(crate) fn set_fade(&mut self, renderer: &mut Renderer, fade: ScreenFade) -> anyhow::Result<()> {
        let wanted = cover_color(fade);
        if self.applied == wanted {
            return Ok(());
        }
        self.applied = wanted;
        let mutation = match wanted {
            Some(color) => SpriteMutation::new().color_mod(color).visible(true),
            None => SpriteMutation::new().visible(false),
        };
        renderer.update_sprite(self.item, mutation)?;
        Ok(())
    }
}

/// The colour and opacity `fade` covers the picture with, if it does.
fn cover_color(fade: ScreenFade) -> Option<Color> {
    let covered = 1.0 - kept_share(fade.level);
    (covered > 0.0 && fade.color != SpriteColor::BLACK).then(|| Color {
        a: covered,
        ..engine_color(fade.color)
    })
}
