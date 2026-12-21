//! [`DrawLayer`]: an engine layer and the order of what is drawn on it.

use engine::prelude::*;
use engine::Renderer;

use crate::views::layer_priorities::LayerPriorities;
use crate::views::view_layers::ViewLayers;

/// An engine layer. Items added later draw over those added earlier.
pub(crate) struct DrawLayer {
    pub(crate) id: LayerId,
    next_z: i32,
}

impl DrawLayer {
    pub(crate) fn create(
        renderer: &mut Renderer,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            id: view_layers.create_layer(renderer, priorities)?,
            next_z: 0,
        })
    }

    pub(crate) fn from_layer(id: LayerId) -> Self {
        Self { id, next_z: 0 }
    }

    /// A layer whose items go from depth `first` up, above what was put there below it.
    pub(crate) fn at_depth(id: LayerId, first: i32) -> Self {
        Self { id, next_z: first }
    }

    /// A sprite to go on top of what the layer holds.
    pub(crate) fn next_sprite(&mut self) -> SpriteInit {
        let z = self.next_depth();
        self.sprite_at(z)
    }

    /// A depth above what the layer holds, for what may change places later.
    pub(crate) fn next_depth(&mut self) -> i32 {
        let z = self.next_z;
        self.next_z += 1;
        z
    }

    /// Sets aside the next `room` depths, for what is made later but draws under what the layer
    /// is given from now on. Gives the first.
    pub(crate) fn set_aside(&mut self, room: i32) -> i32 {
        let first = self.next_z;
        self.next_z = self.next_z.saturating_add(room);
        first
    }

    /// A sprite at a depth [`next_depth`](Self::next_depth) gave.
    pub(crate) fn sprite_at(&self, depth: i32) -> SpriteInit {
        SpriteInit::new(self.id).z(depth)
    }
}
