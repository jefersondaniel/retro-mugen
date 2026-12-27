//! [`OnlineScreenView`]: every online screen that isn't the match's own, drawn from the game's
//! [`OnlineView`] over the title's background.
//!
//! The online screens have no background of their own and the game keeps no state of one for
//! them, so the title's shows as it starts, still. It is made the first time an online screen
//! shows, so a game nobody plays online makes nothing for it.

use engine::Renderer;
use mugen_backgrounds::{BackgroundLayer, BackgroundState};
use mugen_screens::{ScreenFade, UNFADED_LEVEL};
use mugen_sprites::Color as SpriteColor;
use retro_mugen_game::online::OnlineView;
use retro_mugen_game::MotifResources;

use crate::images::{ScreenImages, SharedFonts};
use crate::views::background_view::{prepare_background, BackgroundView};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::online_texts_view::{OnlineTextsSource, OnlineTextsView, PanelPlacement};
use crate::views::screen_clear::ScreenClear;
use crate::views::title_view::background_source;
use crate::views::view_layers::ViewLayers;

/// The online screens don't fade.
const UNFADED: ScreenFade = ScreenFade {
    level: UNFADED_LEVEL,
    color: SpriteColor::BLACK,
};

/// The title's background, still, its front elements included, and the texts over it.
pub(crate) struct OnlineScreenView {
    images: ScreenImages,
    view_layers: ViewLayers,
    back: BackgroundView,
    front: BackgroundView,
    /// The title's background as it starts, which the online screens show.
    background: BackgroundState,
    texts: OnlineTextsView,
    /// What each frame starts from, entering from black.
    screen_clear: ScreenClear,
}

impl OnlineScreenView {
    /// What the engine holds for its images and fonts.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> u64 {
        self.images.held_bytes(renderer)
    }

    /// Lets go of images it doesn't draw while they take more than they may, once it has shown.
    pub(crate) fn fit_images(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.images.fit(renderer)
    }

    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)?;
        self.images.destroy(renderer)
    }

    /// Makes the background and the panel, hidden, their images within `allowance` beyond what
    /// they draw.
    pub(crate) fn create(
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        priorities: &mut LayerPriorities,
        resources: &MotifResources,
        allowance: u64,
    ) -> anyhow::Result<Self> {
        let mut images = ScreenImages::new(renderer, shared_fonts)?.with_allowance(allowance);
        let mut view_layers = ViewLayers::new();
        let source = background_source(resources);
        prepare_background(
            renderer,
            &mut images,
            source.definition,
            source.sprites,
            source.animations,
        )?;
        let mut background_view = |which, renderer: &mut Renderer, images: &mut ScreenImages| {
            BackgroundView::create(renderer, images, &mut view_layers, priorities, &source, which)
        };
        let back = background_view(BackgroundLayer::Back, renderer, &mut images)?;
        let front = background_view(BackgroundLayer::Front, renderer, &mut images)?;
        let layer = view_layers.create_layer(renderer, priorities)?;
        let texts = OnlineTextsView::create(
            renderer,
            &mut images,
            layer,
            PanelPlacement::Screen,
            OnlineTextsSource {
                title: &resources.motif.title,
                fonts: &resources.fonts,
                medium: resources.options_fonts.fallback.as_ref(),
                space: resources.space,
            },
        )?;
        Ok(Self {
            images,
            view_layers,
            back,
            front,
            background: BackgroundState::new(source.definition),
            texts,
            screen_clear: ScreenClear::new(),
        })
    }

    pub(crate) fn warm_up(&mut self, renderer: &mut Renderer) -> bool {
        self.images.warm_up(renderer)
    }

    pub(crate) fn hide(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.screen_clear.leave();
        self.view_layers.set_visible(renderer, false)
    }

    /// Shows `view`, writing its texts again only when they changed.
    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        view: &OnlineView,
    ) -> anyhow::Result<()> {
        self.view_layers.set_visible(renderer, true)?;
        let clear = resources.motif.title_background.clear_color;
        self.screen_clear.show(renderer, clear, UNFADED);
        let source = background_source(resources);
        self.back
            .update(renderer, &mut self.images, &source, &self.background)?;
        self.front
            .update(renderer, &mut self.images, &source, &self.background)?;
        self.texts.update(renderer, &mut self.images, view)
    }
}
