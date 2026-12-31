//! [`FaceView`]: a player's large portrait, on the select and versus screens.

use std::sync::Arc;

use engine::Renderer;
use mugen_animations::AnimationFrame;
use mugen_elements::ElementDefinition;
use mugen_geometry::{CoordinateSpace, Vec2};
use mugen_screens::{CharacterReference, LargePortraitPlace, SelectData};
use mugen_sprites::{SpriteFile, SpriteId};

use crate::images::{PortraitImages, PortraitLook, ScreenImages};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_layers::ElementLayers;
use crate::views::element_view::{ElementSource, ElementView};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::portrait_item::{PortraitItem, PortraitPlacement};
use crate::views::view_layers::ViewLayers;

/// How a character's portraits are scaled to fit a motif: both are measured by
/// their widths.
pub(crate) fn character_scale(motif_width: u32, character_width: u32) -> f32 {
    motif_width as f32 / character_width.max(1) as f32
}

/// How a portrait element shows a character's portrait at `anchor`, in motif pixels.
pub(crate) fn portrait_placement(
    space: CoordinateSpace,
    element: &ElementDefinition,
    anchor: Vec2,
    data: &SelectData,
    character: CharacterReference,
    motif_width: u32,
) -> PortraitPlacement {
    let fit = character_scale(motif_width, data.characters[character.0].local_width);
    PortraitPlacement {
        position: space.to_output(anchor + element.offset),
        scale: Vec2::splat(space.scale * fit) * element.scale,
        space,
    }
}

/// What a face shows this frame.
pub(crate) struct FaceLook<'a> {
    pub(crate) character: Option<CharacterReference>,
    pub(crate) place: LargePortraitPlace,
    /// Which of the character's sprites the face shows: `None` for none.
    pub(crate) sprite: Option<SpriteId>,
    pub(crate) loading_frame: Option<AnimationFrame>,
    pub(crate) data: &'a SelectData,
    pub(crate) sprites: &'a Arc<SpriteFile>,
    pub(crate) motif_width: u32,
    pub(crate) space: CoordinateSpace,
}

/// One player's large portrait, and what shows until it arrives.
pub(crate) struct FaceView {
    portrait: PortraitItem,
    loading: ElementView,
}

impl FaceView {
    /// The face of the portrait element `face`, with `loading` showing until its portrait
    /// arrives, each in its place, under what the screen makes after it, whenever the portrait
    /// comes or changes.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        element_layers: &mut ElementLayers,
        source: ElementSource,
        face: &ElementDefinition,
        loading: &ElementDefinition,
    ) -> anyhow::Result<Self> {
        let mut layer = DrawLayer::create(renderer, view_layers, priorities)?;
        let loading = ElementView::create_on_layer(
            renderer,
            images,
            element_layers.layer_for(loading, &mut layer),
            source,
            loading,
            Vec2::ZERO,
        )?;
        let portrait = PortraitItem::on(element_layers.layer_for(face, &mut layer));
        Ok(Self { portrait, loading })
    }

    /// Shows the portrait `element`, the face it was made for, shows as `look` says.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        element: &ElementDefinition,
        portraits: &PortraitImages,
        look: FaceLook,
    ) -> anyhow::Result<()> {
        let FaceLook {
            character,
            place,
            sprite,
            loading_frame,
            data,
            sprites,
            motif_width,
            space,
        } = look;
        // One that names no sprite shows nothing and waits for nothing.
        let shown = match (character, sprite) {
            (Some(character), Some(_)) => portraits.large(character, place),
            _ => PortraitLook::NOTHING,
        };
        self.portrait
            .show(renderer, element, character, shown.texture, |character| {
                portrait_placement(space, element, Vec2::ZERO, data, character, motif_width)
            })?;
        self.loading.set_visible(renderer, shown.waiting)?;
        if shown.waiting {
            self.loading.show_frame(renderer, images, sprites, loading_frame)?;
        }
        Ok(())
    }

    pub(crate) fn forget(&mut self, renderer: &mut Renderer, character: CharacterReference) -> anyhow::Result<()> {
        self.portrait.forget(renderer, character)
    }

    pub(crate) fn remove_portrait(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.portrait.remove(renderer)
    }
}
