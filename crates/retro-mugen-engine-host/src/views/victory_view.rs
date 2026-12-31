//! [`VictoryView`]: everything the victory screen shows.

use engine::Renderer;
use mugen_backgrounds::BackgroundLayer;
use mugen_elements::ElementDefinition;
use mugen_geometry::{CoordinateSpace, Vec2};
use mugen_screens::{ScreenFade, VictoryScreenDefinition, VictoryScreenState};
use retro_mugen_game::{MotifResources, VersusSession};

use crate::images::{PortraitImages, ScreenImages};
use crate::views::background_view::{prepare_background, viewport, BackgroundSource, BackgroundView};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_layers::{ElementLayers, SCREEN_LAYER_ROOM};
use crate::views::element_view::element_text_line;
use crate::views::face_view::portrait_placement;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::portrait_item::PortraitItem;
use crate::views::screen_clear::ScreenClear;
use crate::views::text::{screen_pixel_shift, MotifFonts, TextLine};
use crate::views::view_layers::ViewLayers;

pub(super) fn background_source(resources: &MotifResources) -> BackgroundSource<'_> {
    BackgroundSource {
        definition: &resources.motif.victory_background,
        sprites: &resources.victory_sprites,
        animations: &resources.motif.animations,
        space: resources.space,
        viewport: viewport(&resources.space),
        camera: Vec2::ZERO,
        parallax_camera_height: 0.0,
        camera_motion: mugen_backgrounds::CameraMotion::STILL,
        zoom: mugen_backgrounds::BackgroundZoom::NONE,
    }
}

/// The victory screen, in drawing order: the background's back elements, the winner's
/// portrait, name and quote, and the background's front elements. The portrait or the quote goes
/// in its band instead when its `layerno` isn't 0 ([`ElementLayers`]).
pub(crate) struct VictoryView {
    images: ScreenImages,
    view_layers: ViewLayers,
    element_layers: ElementLayers,
    back: BackgroundView,
    portrait: PortraitItem,
    texts_layer: DrawLayer,
    winner_texts: WinnerTexts,
    front: BackgroundView,
    /// `None` after hiding, so showing again sets the clear colour.
    applied_fade: Option<ScreenFade>,
    /// What each frame starts from, entering from black.
    screen_clear: ScreenClear,
}

impl VictoryView {
    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)?;
        self.images.destroy(renderer)
    }

    /// Makes the items of the screen, hidden, and what is left of its images: those
    /// [`MenuScreen::plan`](crate::views::menu_screen::MenuScreen::plan) lists are made in `images`
    /// already.
    pub(crate) fn create(
        renderer: &mut Renderer,
        mut images: ScreenImages,
        priorities: &mut LayerPriorities,
        resources: &MotifResources,
    ) -> anyhow::Result<Self> {
        let mut view_layers = ViewLayers::new();
        let definition = &resources.motif.victory;
        let space = resources.space;
        let background = background_source(resources);
        prepare_background(
            renderer,
            &mut images,
            background.definition,
            background.sprites,
            background.animations,
        )?;
        let under = ElementLayers::create_under(renderer, &mut view_layers, priorities)?;
        let back = BackgroundView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            &background,
            BackgroundLayer::Back,
        )?;
        // The screen's own layers draw between its backgrounds, made from priorities set aside
        // for them once the front background and the bands over it are made.
        let mut screen_priorities = priorities.set_aside(SCREEN_LAYER_ROOM);
        let front = BackgroundView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            &background,
            BackgroundLayer::Front,
        )?;
        let mut element_layers = ElementLayers::create(renderer, &mut view_layers, priorities, under)?;
        let mut portrait_layer = DrawLayer::create(renderer, &mut view_layers, &mut screen_priorities)?;
        // The winner's portrait keeps its place among the screen's elements whenever it comes.
        let portrait = match &definition.portrait {
            Some(element) => PortraitItem::on(element_layers.layer_for(element, &mut portrait_layer)),
            None => PortraitItem::on(&mut portrait_layer),
        };
        let texts_layer = DrawLayer::create(renderer, &mut view_layers, &mut screen_priorities)?;
        let winner_texts = WinnerTexts::create(renderer, &mut images, &resources.fonts, definition, &space)?;
        Ok(Self {
            images,
            view_layers,
            element_layers,
            back,
            portrait,
            texts_layer,
            winner_texts,
            front,
            applied_fade: None,
            screen_clear: ScreenClear::new(),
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
        self.applied_fade = None;
        self.screen_clear.leave();
        self.view_layers.set_visible(renderer, false)
    }

    /// Shows the screen, changing what differs from the last frame shown.
    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        session: &VersusSession,
        state: &VictoryScreenState,
        portraits: &PortraitImages,
    ) -> anyhow::Result<()> {
        self.view_layers.set_visible(renderer, true)?;
        let motif = &resources.motif;
        let definition = &motif.victory;
        let fade = state.fade();
        if self.applied_fade != Some(fade) {
            self.applied_fade = Some(fade);
            self.view_layers.set_fade(renderer, fade)?;
        }
        let clear = motif.victory_background.clear_color;
        self.screen_clear.show(renderer, clear, fade);
        let background = background_source(resources);
        self.back
            .update(renderer, &mut self.images, &background, &state.background)?;
        let character = state.winner.as_ref().map(|winner| winner.character);
        if let Some(element) = &definition.portrait {
            let texture = character.and_then(|character| portraits.victory(character));
            let space = resources.space;
            self.portrait.show(renderer, element, character, texture, |character| {
                portrait_placement(
                    space,
                    element,
                    Vec2::ZERO,
                    &session.data,
                    character,
                    motif.local_size.width,
                )
            })?;
        }
        let words = character.map(|character| WinnerWords {
            name: &session.data.characters[character.0].name,
            quote: state.quote_text(definition),
        });
        self.winner_texts.show(
            renderer,
            &mut self.images,
            &mut self.texts_layer,
            Some((&mut self.element_layers, &definition.quote)),
            &resources.fonts,
            words,
        )?;
        self.front
            .update(renderer, &mut self.images, &background, &state.background)
    }

    /// Lets go of the portrait about to be freed.
    pub(crate) fn forget_portrait(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.portrait.remove(renderer)
    }
}

/// What a winner says on the screen.
struct WinnerWords<'a> {
    name: &'a str,
    /// The winner's quote, or `winquote.text` for one without.
    quote: Option<&'a str>,
}

/// The texts only a winner shows: its name and its quote. After a match nobody won, neither
/// shows, only the background.
struct WinnerTexts {
    name: Option<TextLine>,
    quote: Option<TextLine>,
}

impl WinnerTexts {
    /// The winner's name and quote as `definition` writes them, hidden till a winner shows. The
    /// quote's font is made now, facing as the quote does.
    fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        fonts: &MotifFonts,
        definition: &VictoryScreenDefinition,
        space: &CoordinateSpace,
    ) -> anyhow::Result<Self> {
        let name = definition.name_font.map(|font| {
            TextLine::new(
                font,
                space.to_output(definition.name_offset),
                Vec2::splat(space.scale),
                screen_pixel_shift(space),
            )
        });
        let quote = element_text_line(renderer, images, fonts, &definition.quote, space)?;
        Ok(Self { name, quote })
    }

    /// Writes what `words` says on `layer`, the quote in its band when `quote_band` puts it in
    /// one, or hides both texts when there is no winner, so a name or a quote shown before doesn't
    /// stay.
    fn show(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        quote_band: Option<(&mut ElementLayers, &ElementDefinition)>,
        fonts: &MotifFonts,
        words: Option<WinnerWords>,
    ) -> anyhow::Result<()> {
        let shown = words.is_some();
        if let Some(name) = &mut self.name {
            if let Some(words) = &words {
                name.set_text(renderer, images, layer, fonts, words.name)?;
            }
            name.set_visible(renderer, shown)?;
        }
        if let Some(quote) = &mut self.quote {
            if let Some(text) = words.as_ref().and_then(|words| words.quote) {
                let layer = match quote_band {
                    Some((element_layers, element)) => element_layers.layer_for(element, layer),
                    None => layer,
                };
                quote.set_text(renderer, images, layer, fonts, text)?;
            }
            quote.set_visible(renderer, shown)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "victory_view_tests.rs"]
mod victory_view_tests;
