//! [`ScreenPauseView`]: the word PAUSE over a screen that isn't a fight. A fight draws its own
//! ([`PauseView`](super::pause_view::PauseView)).

use engine::Renderer;
use retro_mugen_game::MotifResources;

use crate::images::{ScreenImages, SharedFonts};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{ElementSource, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::pause_view::{PauseWord, Placement};
use crate::views::text::screen_pixel_shift;
use crate::views::view_layers::ViewLayers;

/// Over every layer any view makes, before or after it: views hand out priorities from 0 up.
const OVER_EVERY_VIEW: i32 = i32::MAX;

/// The word PAUSE over the screen shown. It is made the first time a screen pauses, so a game
/// nobody pauses makes nothing for it.
///
/// Any screen can be paused, so it shows over any screen, drawn into its frame as the screen's
/// own layers are: our own rule, as Ikemen-GO pauses only fights. Once the game goes on the word is
/// hidden.
pub(crate) struct ScreenPauseView {
    images: ScreenImages,
    /// Its one layer, which holds the word, shown or hidden whole.
    view_layers: ViewLayers,
    shown: bool,
}

impl ScreenPauseView {
    /// What the engine holds for its images and fonts.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> u64 {
        self.images.held_bytes(renderer)
    }

    pub(crate) fn create(
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        resources: &MotifResources,
    ) -> anyhow::Result<Self> {
        let mut images = ScreenImages::new(renderer, shared_fonts)?;
        let mut view_layers = ViewLayers::new();
        let mut layer = DrawLayer::from_layer(view_layers.create_unfaded_layer_at(renderer, OVER_EVERY_VIEW)?);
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
        let mut pause_word = PauseWord::create(
            renderer,
            &mut images,
            &mut layer,
            Placement::in_motif(resources.space),
            source,
        )?;
        pause_word.set_visible(renderer, true)?;
        Ok(Self {
            images,
            view_layers,
            shown: false,
        })
    }

    /// Shows the word while `paused`, and hides it otherwise.
    pub(crate) fn show(&mut self, renderer: &mut Renderer, paused: bool) -> anyhow::Result<()> {
        if self.shown == paused {
            return Ok(());
        }
        self.shown = paused;
        self.view_layers.set_visible(renderer, paused)
    }
}
