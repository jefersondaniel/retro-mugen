//! [`PortraitItem`]: a sprite showing a character's portrait, and what shows until
//! it arrives. The grid has one per cell, and the faces one per player.

use engine::prelude::*;
use engine::Renderer;
use mugen_elements::ElementDefinition;
use mugen_geometry::CoordinateSpace;
use mugen_screens::CharacterReference;

use crate::images::{ItemSource, SpriteTexture};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{element_clip, element_still_placement};
use crate::views::placed_item::PlacedItem;

/// How a portrait element shows a character's portrait.
pub(crate) struct PortraitPlacement {
    /// In output pixels.
    pub(crate) position: Vec2,
    /// The element's scale, the output's and the one that fits the character's
    /// coordinates to the motif's.
    pub(crate) scale: Vec2,
    /// The motif's coordinates, which the element's window is in.
    pub(crate) space: CoordinateSpace,
}

/// Which portrait an item shows, compared to see if it changed.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    character: CharacterReference,
    source: ItemSource,
}

/// A sprite that shows one character's portrait at a time, always at the same place in the order
/// of what is drawn.
pub(crate) struct PortraitItem {
    layer: LayerId,
    /// Set aside when it is made, so a portrait shown later, or another shown in its place,
    /// draws over what was made before it and under what was made after, as a screen draws
    /// its parts in the same order every frame (Ikemen-GO).
    depth: i32,
    item: Option<PlacedItem>,
    shown: Option<Shown>,
}

impl PortraitItem {
    /// One whose sprites go on `layer`, at the next depth, set aside now.
    pub(crate) fn on(layer: &mut DrawLayer) -> Self {
        Self {
            layer: layer.id,
            depth: layer.next_depth(),
            item: None,
            shown: None,
        }
    }

    /// Shows `texture`, the portrait of `character`, in a new sprite when it isn't
    /// the one shown. Nothing shows when `texture` is `None`.
    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        element: &ElementDefinition,
        character: Option<CharacterReference>,
        texture: Option<SpriteTexture>,
        place: impl FnOnce(CharacterReference) -> PortraitPlacement,
    ) -> anyhow::Result<()> {
        let wanted = character.zip(texture).map(|(character, texture)| Shown {
            character,
            source: texture.source,
        });
        if self.shown == wanted {
            return Ok(());
        }
        self.remove(renderer)?;
        let (Some(character), Some(texture), Some(wanted)) = (character, texture, wanted) else {
            return Ok(());
        };
        let placement = place(character);
        let Some(clip) = element_clip(element, &placement.space)? else {
            return Ok(());
        };
        self.item = PlacedItem::create(
            renderer,
            self.layer,
            self.depth,
            &texture,
            &element_still_placement(element, placement.position, placement.scale),
            None,
            clip,
            true,
        )?;
        self.shown = Some(wanted);
        Ok(())
    }

    /// Lets go of its sprite.
    pub(crate) fn remove(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.shown = None;
        match self.item.take() {
            Some(placed) => renderer.destroy_item(placed.item),
            None => Ok(()),
        }
    }

    /// Lets go of its sprite if it shows `character`.
    pub(crate) fn forget(&mut self, renderer: &mut Renderer, character: CharacterReference) -> anyhow::Result<()> {
        if self.shown.is_some_and(|shown| shown.character == character) {
            self.remove(renderer)?;
        }
        Ok(())
    }
}
