//! [`OverdrawFillView`]: the black over the stage's back layer where a shake, or a stage
//! shorter than the screen, shows past its top or bottom by more than its `overdrawhigh` or
//! `overdrawlow` allow.

use engine::prelude::*;
use engine::Renderer;
use mugen_geometry::Rectangle;
use mugen_stages::{OverdrawFill, ScreenEdge};

use crate::images::ScreenImages;
use crate::views::draw_layer::DrawLayer;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::view_layers::ViewLayers;

/// One black item, moved to whichever edge needs it.
pub(crate) struct OverdrawFillView {
    item: ItemId,
    output: Rectangle,
    /// Output pixels per game pixel, down the screen.
    scale: f32,
    /// What was last applied: `None` for no fill.
    applied: Option<OverdrawFill>,
}

impl OverdrawFillView {
    /// Makes the fill, hidden, on a layer of its own over the stage's back layer. A shake
    /// doesn't move it.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        output: Rectangle,
        game_height: u32,
    ) -> anyhow::Result<Self> {
        let mut layer = DrawLayer::create(renderer, view_layers, priorities)?;
        let white = images.white(renderer)?;
        let init = layer
            .next_sprite()
            .color_mod(Color::rgba(0.0, 0.0, 0.0, 1.0))
            .visible(false);
        let item = renderer.create_sprite(white.sprite(), init)?;
        Ok(Self {
            item,
            output,
            scale: output.size().y / game_height.max(1) as f32,
            applied: None,
        })
    }

    pub(crate) fn update(&mut self, renderer: &mut Renderer, fill: Option<OverdrawFill>) -> anyhow::Result<()> {
        if self.applied == fill {
            return Ok(());
        }
        self.applied = fill;
        let Some(fill) = fill else {
            renderer.update_sprite(self.item, SpriteMutation::new().visible(false))?;
            return Ok(());
        };
        let height = fill.height as f32 * self.scale;
        let top = match fill.edge {
            ScreenEdge::Top => self.output.top,
            ScreenEdge::Bottom => self.output.bottom - height,
        };
        let position = Vec2::new(self.output.left, top);
        let size = Vec2::new(self.output.size().x, height);
        renderer.update_sprite(
            self.item,
            SpriteMutation::new().position(position).scale(size).visible(true),
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use engine::{RenderPrimitive, ViewportConfig};

    use super::*;

    /// A game twice as small as the output.
    const OUTPUT: UVec2 = UVec2::new(640, 480);
    const GAME_HEIGHT: u32 = 240;

    fn quad_corners(renderer: &mut Renderer) -> Vec<[Vec2; 2]> {
        let mut primitives = Vec::new();
        renderer.render_primitives_into(&mut primitives);
        primitives
            .into_iter()
            .filter_map(|primitive| match primitive {
                RenderPrimitive::Quad(quad) => Some([
                    quad.positions.iter().copied().reduce(Vec2::min).unwrap(),
                    quad.positions.iter().copied().reduce(Vec2::max).unwrap(),
                ]),
                RenderPrimitive::Mesh(_) => None,
            })
            .collect()
    }

    #[test]
    fn the_fill_goes_to_its_edge_as_tall_as_it_is_and_hides_with_none() {
        let mut renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        renderer
            .set_logical_viewport(ViewportConfig {
                size: OUTPUT,
                projection: Projection::Letterbox,
            })
            .unwrap();
        let mut images = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
        let mut view_layers = ViewLayers::new();
        view_layers.set_visible(&mut renderer, true).unwrap();
        let output = Rectangle::new(0.0, 0.0, OUTPUT.x as f32, OUTPUT.y as f32);
        let mut fill = OverdrawFillView::create(
            &mut renderer,
            &mut images,
            &mut view_layers,
            &mut LayerPriorities::default(),
            output,
            GAME_HEIGHT,
        )
        .unwrap();
        assert!(quad_corners(&mut renderer).is_empty());
        let top = OverdrawFill {
            edge: ScreenEdge::Top,
            height: 4,
        };
        fill.update(&mut renderer, Some(top)).unwrap();
        assert_eq!(
            quad_corners(&mut renderer),
            [[Vec2::ZERO, Vec2::new(640.0, 8.0)]],
            "4 game pixels"
        );
        let bottom = OverdrawFill {
            edge: ScreenEdge::Bottom,
            height: 3,
        };
        fill.update(&mut renderer, Some(bottom)).unwrap();
        assert_eq!(
            quad_corners(&mut renderer),
            [[Vec2::new(0.0, 474.0), Vec2::new(640.0, 480.0)]]
        );
        fill.update(&mut renderer, None).unwrap();
        assert!(quad_corners(&mut renderer).is_empty());
    }
}
