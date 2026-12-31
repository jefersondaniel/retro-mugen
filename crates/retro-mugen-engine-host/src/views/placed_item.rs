//! [`PlacedItem`]: a still picture placed once, as a sprite item, or as a mesh when it turns in
//! depth.

use engine::prelude::*;
use engine::Renderer;
use mugen_fight::SpritePlacement;

use crate::images::SpriteTexture;
use crate::views::sprite_turn::turn_radians;
use crate::views::turned_sprite::{placed_turned_corners, Perspective, TURNED_TRIANGLES};

/// A still picture's item: a sprite, or a mesh when its placement turns in depth.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct PlacedItem {
    pub(crate) item: ItemId,
    /// Whether `item` is a mesh.
    in_depth: bool,
}

impl PlacedItem {
    /// Makes `texture` placed by `placement` on `layer` at `depth`. `None` when it is turned
    /// nearer the eye than anything is drawn, as nothing is drawn then. It is drawn where it is
    /// placed: one whose flip moves it, as a fight screen's portrait, has its
    /// [`flip_shift`](crate::views::sprite_shift::flip_shift) in `placement`'s position already.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create(
        renderer: &mut Renderer,
        layer: LayerId,
        depth: i32,
        texture: &SpriteTexture,
        placement: &SpritePlacement,
        perspective: Option<Perspective>,
        clip: Option<ItemClip>,
        visible: bool,
    ) -> anyhow::Result<Option<Self>> {
        let flip = placement.flip;
        if placement.depth_angles == Vec2::ZERO {
            let mut init = SpriteInit::new(layer)
                .z(depth)
                .position(placement.position)
                .scale(placement.scale)
                .rotation(turn_radians(placement.angle))
                .origin(texture.origin())
                .flip_h(flip.horizontal)
                .flip_v(flip.vertical)
                .visible(visible);
            if let Some(clip) = clip {
                init = init.clip(clip);
            }
            let item = renderer.create_sprite(texture.source.sprite(), init)?;
            return Ok(Some(Self { item, in_depth: false }));
        }
        let Some(corners) = placed_turned_corners(placement, texture, perspective) else {
            return Ok(None);
        };
        let geometry = MeshGeometry::indexed_triangles(corners.to_vec(), TURNED_TRIANGLES.to_vec())?;
        let mut init = MeshInit::new(layer, texture.source.mesh(), geometry)
            .z(depth)
            .visible(visible);
        if let Some(clip) = clip {
            init = init.clip(clip);
        }
        let item = renderer.create_mesh(init)?;
        Ok(Some(Self { item, in_depth: true }))
    }

    pub(crate) fn set_visible(&self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        if self.in_depth {
            renderer.update_mesh(self.item, MeshMutation::new().visible(visible))?;
        } else {
            renderer.update_sprite(self.item, SpriteMutation::new().visible(visible))?;
        }
        Ok(())
    }
}
