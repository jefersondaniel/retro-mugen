//! [`OnlineOverlayView`]: what online play shows over its fight, as the game's
//! [`online_overlay`](retro_mugen_game::RetroMugenGame::online_overlay) says: the choice to leave the match, or
//! the notice that nothing has come from the opponent for a moment. It is a dimmed band across
//! the screen with the online screens' texts on it, over everything the fight draws.
//!
//! It is made the first time it shows, so a game nobody plays online makes nothing for it.

use engine::Renderer;
use retro_mugen_game::online::OnlineView;
use retro_mugen_game::MotifResources;

use crate::images::{ScreenImages, SharedFonts};
use crate::views::online_texts_view::{OnlineTextsSource, OnlineTextsView, PanelPlacement};
use crate::views::view_layers::ViewLayers;

/// Over every layer any view makes, before or after it, as the word PAUSE over a screen is: views
/// hand out priorities from 0 up. The two never show together: that word never shows over a
/// fight.
const OVER_EVERY_VIEW: i32 = i32::MAX;

pub(crate) struct OnlineOverlayView {
    images: ScreenImages,
    /// Its one layer, shown or hidden whole.
    view_layers: ViewLayers,
    texts: OnlineTextsView,
    shown: bool,
}

impl OnlineOverlayView {
    pub(crate) fn create(
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        resources: &MotifResources,
    ) -> anyhow::Result<Self> {
        let mut images = ScreenImages::new(renderer, shared_fonts)?;
        let mut view_layers = ViewLayers::new();
        let layer = view_layers.create_unfaded_layer_at(renderer, OVER_EVERY_VIEW)?;
        let texts = OnlineTextsView::create(
            renderer,
            &mut images,
            layer,
            PanelPlacement::Band,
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
            texts,
            shown: false,
        })
    }

    pub(crate) fn warm_up(&mut self, renderer: &mut Renderer) -> bool {
        self.images.warm_up(renderer)
    }

    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)?;
        self.images.destroy(renderer)
    }

    /// Shows `overlay` over the fight, or hides the band when there is none.
    pub(crate) fn show(&mut self, renderer: &mut Renderer, overlay: Option<&OnlineView>) -> anyhow::Result<()> {
        if let Some(view) = overlay {
            self.texts.update(renderer, &mut self.images, view)?;
        }
        let shown = overlay.is_some();
        if shown == self.shown {
            return Ok(());
        }
        self.shown = shown;
        if shown {
            // Made now, its texts' pictures are uploaded with this frame.
            let _ = self.images.warm_up(renderer);
        }
        self.view_layers.set_visible(renderer, shown)
    }
}
