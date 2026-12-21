//! [`EnvironmentColorView`]: `EnvColor`, the screen filled with one colour, under or over.

use engine::prelude::*;
use engine::Renderer;
use mugen_fight::EnvironmentColor;
use mugen_geometry::Rectangle;

use crate::images::{ScreenImages, MAXIMUM_CHANNEL_VALUE};
use crate::views::draw_layer::DrawLayer;

/// The fill, on the two layers it can be drawn on.
///
/// Follows Ikemen-GO: while it is on, the stage and the fight screen's first layer don't show.
/// The fill under the players lies over the stage's back and the fight screen's first layer,
/// under the sorted sprites; the other lies over them and the stage's front. The fight screen's
/// second and last layers, what goes on top and the announcements of those layers are drawn
/// over either.
pub(crate) struct EnvironmentColorView {
    /// The fill when `EnvColor` says `under`.
    under: ItemId,
    /// The fill otherwise.
    over: ItemId,
    output: Rectangle,
    applied: Option<EnvironmentColor>,
}

impl EnvironmentColorView {
    /// Makes the fill, hidden, at the top of `under` and `over`.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        under: &mut DrawLayer,
        over: &mut DrawLayer,
        output: Rectangle,
    ) -> anyhow::Result<Self> {
        let white = images.white(renderer)?;
        let fill = |renderer: &mut Renderer, layer: &mut DrawLayer| {
            let init = layer
                .next_sprite()
                .position(output.position())
                .scale(output.size())
                .visible(false);
            renderer.create_sprite(white.sprite(), init)
        };
        Ok(Self {
            under: fill(renderer, under)?,
            over: fill(renderer, over)?,
            output,
            applied: None,
        })
    }

    /// Shows `environment` while it is on, on the layer it says.
    pub(crate) fn update(&mut self, renderer: &mut Renderer, environment: EnvironmentColor) -> anyhow::Result<()> {
        if self.applied == Some(environment) {
            return Ok(());
        }
        self.applied = Some(environment);
        let channel = |value: i32| shown_channel(value) as f32 / MAXIMUM_CHANNEL_VALUE;
        let [red, green, blue] = environment.color;
        let color = Color::rgb(channel(red), channel(green), channel(blue));
        let on = environment.is_on();
        for (item, shown) in [
            (self.under, on && environment.under),
            (self.over, on && !environment.under),
        ] {
            renderer.update_sprite(
                item,
                SpriteMutation::new()
                    .position(self.output.position())
                    .scale(self.output.size())
                    .color_mod(color)
                    .visible(shown),
            )?;
        }
        Ok(())
    }
}

/// The channel value, from 0 to [`MAXIMUM_CHANNEL_VALUE`], that a written `EnvColor` channel
/// `value` fills with. Follows Ikemen-GO: its lowest byte, so a channel outside 0 to 255 wraps
/// round (-1 fills with 255, 256 with 0) rather than being held at either end.
fn shown_channel(value: i32) -> i32 {
    i32::from(value.to_le_bytes()[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channel_outside_0_to_255_keeps_its_lowest_byte() {
        for (written, shown) in [
            (-1, 255),
            (0, 0),
            (128, 128),
            (255, 255),
            (256, 0),
            (300, 44),
            (-256, 0),
        ] {
            assert_eq!(shown_channel(written), shown, "{written}");
        }
    }
}
