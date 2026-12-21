//! [`FadeBarsView`]: the black bars that close over a fight when its intro is skipped, and open
//! again on the fight.
//!
//! Follows Ikemen-GO's shutter: two solid black bars, one from the top and one from the bottom
//! edge, each covering its share of half the screen as the fade closes them, and as much again
//! as it opens them. They start at the edge, with no soft border.

use engine::prelude::*;
use engine::Renderer;
use mugen_geometry::Rectangle;

use crate::images::ScreenImages;
use crate::views::draw_layer::DrawLayer;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::view_layers::ViewLayers;

/// The colour of the bars.
const BAR_COLOR: Color = Color::rgb(0.0, 0.0, 0.0);
/// How many bars close: one from each of the top and bottom edges.
const BAR_COUNT: usize = 2;

/// The bars, at the top and the bottom of the output.
pub(crate) struct FadeBarsView {
    /// The top bar, then the bottom one.
    bars: [ItemId; BAR_COUNT],
    output: Rectangle,
    /// How far each bar reaches into the output, in whole output pixels, as last applied: `None`
    /// while hidden.
    applied: Option<i32>,
}

impl FadeBarsView {
    /// Makes the bars, hidden, on a layer screen fades leave alone.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        output: Rectangle,
    ) -> anyhow::Result<Self> {
        let mut layer = DrawLayer::from_layer(view_layers.create_unfaded_layer(renderer, priorities)?);
        let white = images.white(renderer)?;
        let mut bar = |renderer: &mut Renderer| {
            let init = layer.next_sprite().color_mod(BAR_COLOR).visible(false);
            renderer.create_sprite(white.sprite(), init)
        };
        let top = bar(renderer)?;
        let bottom = bar(renderer)?;
        Ok(Self {
            bars: [top, bottom],
            output,
            applied: None,
        })
    }

    /// Shows the bars as far as they have `closed`, from 0 to 1, or hides them when there are none.
    pub(crate) fn update(&mut self, renderer: &mut Renderer, closed: Option<f32>) -> anyhow::Result<()> {
        let reach = closed.map(|closed| bar_reach(closed, self.output.height()));
        if self.applied == reach {
            return Ok(());
        }
        self.applied = reach;
        let Some(reach) = reach else {
            for bar in self.bars {
                renderer.update_sprite(bar, SpriteMutation::new().visible(false))?;
            }
            return Ok(());
        };
        let height = reach as f32;
        let size = Vec2::new(self.output.width(), height);
        let tops = [self.output.top, self.output.bottom - height];
        for (bar, top) in self.bars.into_iter().zip(tops) {
            renderer.update_sprite(
                bar,
                SpriteMutation::new()
                    .position(Vec2::new(self.output.left, top))
                    .scale(size)
                    .visible(reach > 0),
            )?;
        }
        Ok(())
    }
}

/// How far each bar reaches into an output `height` pixels tall when `progress` of the way
/// closed: that share of half the output, the odd row counted in, in whole pixels.
fn bar_reach(progress: f32, height: f32) -> i32 {
    let half = (height / BAR_COUNT as f32).ceil();
    (progress.clamp(0.0, 1.0) * half).floor() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_bars_meet_in_the_middle_and_open_ones_cover_nothing() {
        assert_eq!(bar_reach(0.0, 480.0), 0);
        assert_eq!(bar_reach(1.0, 480.0), 240);
        assert_eq!(bar_reach(1.0, 481.0), 241, "an odd row is covered by both");
    }

    #[test]
    fn bars_close_in_whole_pixels_by_their_share() {
        assert_eq!(bar_reach(0.5, 480.0), 120);
        assert_eq!(bar_reach(1.0 / 3.0, 100.0), 16);
        assert_eq!(bar_reach(2.0, 100.0), 50, "never past the middle");
    }
}
