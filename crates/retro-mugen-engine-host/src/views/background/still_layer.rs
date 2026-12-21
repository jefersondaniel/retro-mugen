//! [`StillLayer`]: the engine layer that consecutive still elements share.
//!
//! Nothing on it changes while the screen shows, so the engine keeps it
//! cached and it costs nothing per frame.

use engine::prelude::*;
use engine::Renderer;
use mugen_backgrounds::{tile_positions, BackgroundElement, BackgroundKind, ElementLook};

use crate::images::{item_clip, ScreenImages};
use crate::views::background::copy_plan::{element_mask, element_window, CopyPlan};
use crate::views::background::parallax::{rows_vertical_scale, warm_up_repeating, ParallaxMesh};
use crate::views::background_view::BackgroundSource;

/// A layer of still elements, with the depth of the next item on it.
pub(crate) struct StillLayer {
    layer: LayerId,
    next_z: i32,
}

impl StillLayer {
    pub(crate) fn new(layer: LayerId) -> Self {
        Self { layer, next_z: 0 }
    }

    fn next_z(&mut self) -> i32 {
        let z = self.next_z;
        self.next_z += 1;
        z
    }

    /// Adds a still element's items, once. Elements that show nothing add
    /// none.
    pub(crate) fn add(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        source: &BackgroundSource,
        element: &BackgroundElement,
        look: &ElementLook,
    ) -> anyhow::Result<()> {
        let window = element_window(element, source);
        let clip = match window {
            Some(window) => match item_clip(window)? {
                Some(clip) => Some(clip),
                None => return Ok(()),
            },
            None => None,
        };
        let sprite = look.picture.sprite;
        let Some(texture) = images.sprite(renderer, source.sprites, sprite, element_mask(element))? else {
            return Ok(());
        };
        if let BackgroundKind::Parallax { widths, .. } = element.kind {
            warm_up_repeating(images, element, widths, &texture);
            let mut mesh = ParallaxMesh::default();
            // A still parallax shows one picture: no row more than its own.
            let vertical_scale = rows_vertical_scale(element, source);
            mesh.fill(element, widths, &texture, look, source, vertical_scale, 0);
            if mesh.is_empty() {
                return Ok(());
            }
            let z = self.next_z();
            let init = mesh.init(self.layer, &texture, look, clip, z)?;
            renderer.create_mesh(init)?;
            return Ok(());
        }
        let plan = CopyPlan::new(element, look, &texture, source);
        for copy in tile_positions(element, plan.spacing_size, plan.draw_scale, plan.area) {
            let mut init = plan
                .sprite_init(self.layer, look, &texture, copy + plan.offset)
                .z(self.next_z());
            init.clip = clip;
            renderer.create_sprite(texture.source.sprite(), init)?;
        }
        Ok(())
    }
}
