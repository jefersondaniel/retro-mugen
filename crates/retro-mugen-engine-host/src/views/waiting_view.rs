//! [`WaitingView`]: what shows between the title and the select screen, while the
//! session loads: the motif's waiting element, on black when it gives none.

use engine::prelude::*;
use engine::Renderer;
use mugen_elements::ElementState;
use retro_mugen_game::MotifResources;

use crate::images::ScreenImages;
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::screen_clear::clear_to_black;
use crate::views::text::screen_pixel_shift;
use crate::views::view_layers::ViewLayers;

pub(crate) struct WaitingView {
    images: ScreenImages,
    view_layers: ViewLayers,
    element: ElementView,
    shown: bool,
}

impl WaitingView {
    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)?;
        self.images.destroy(renderer)
    }

    /// Makes the screen's element, its images in `images`.
    pub(crate) fn create(
        renderer: &mut Renderer,
        mut images: ScreenImages,
        priorities: &mut LayerPriorities,
        resources: &MotifResources,
    ) -> anyhow::Result<Self> {
        let mut view_layers = ViewLayers::new();
        let mut layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let source = ElementSource {
            sprites: &resources.motif_sprites,
            animations: &resources.motif.animations,
            fonts: &resources.fonts,
            space: resources.space,
            perspective: None,
            flip_pixel: MOTIF_FLIP_PIXEL,
            frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: screen_pixel_shift(&resources.space),
        };
        // Its one element, whatever its `layerno`: the screen has nothing else to draw it among.
        let mut element = ElementView::create_on_layer(
            renderer,
            &mut images,
            &mut layer,
            source,
            &resources.motif.title.loading_wait,
            Vec2::ZERO,
        )?;
        element.set_visible(renderer, true)?;
        Ok(Self {
            images,
            view_layers,
            element,
            shown: false,
        })
    }

    pub(crate) fn warm_up(&mut self, renderer: &mut Renderer) -> bool {
        self.images.warm_up(renderer)
    }

    /// What the engine holds for the screen's images and fonts.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> u64 {
        self.images.held_bytes(renderer)
    }

    /// Lets go of images it doesn't draw while they take more than they may, once it has shown.
    pub(crate) fn fit_images(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.images.fit(renderer)
    }

    pub(crate) fn hide(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.shown = false;
        self.view_layers.set_visible(renderer, false)
    }

    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        animation: &ElementState,
    ) -> anyhow::Result<()> {
        if !self.shown {
            self.shown = true;
            self.view_layers.set_visible(renderer, true)?;
            clear_to_black(renderer);
        }
        let motif = &resources.motif;
        let frame = motif.title.loading_wait.animation_frame(&motif.animations, animation);
        self.element
            .show_frame(renderer, &mut self.images, &resources.motif_sprites, frame)
    }
}
