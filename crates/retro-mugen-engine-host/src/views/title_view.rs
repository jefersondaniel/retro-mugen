//! [`TitleView`]: everything the title screen shows.

use engine::Renderer;
use mugen_backgrounds::BackgroundLayer;
use mugen_geometry::Vec2;
use mugen_screens::{ScreenFade, TitleScreenState};
use mugen_sprites::Color as SpriteColor;
use retro_mugen_game::MotifResources;

use crate::images::ScreenImages;
use crate::views::background_view::{prepare_background, viewport, BackgroundSource, BackgroundView};
use crate::views::box_cursor_view::BoxCursorView;
use crate::views::information_box_view::{InformationBoxSource, InformationBoxView};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::menu_view::{MenuSource, MenuView};
use crate::views::screen_clear::ScreenClear;
use crate::views::title_footer_view::TitleFooterView;
use crate::views::view_layers::ViewLayers;

/// The title screen. From the bottom up: the background's back layers, every menu item, the box
/// cursor over all of them, the background's front layers, the line along the bottom and, over
/// everything, the information box. Follows Ikemen-GO, which draws the cursor after the items and
/// the footer over the front background.
pub(crate) struct TitleView {
    images: ScreenImages,
    view_layers: ViewLayers,
    back: BackgroundView,
    box_cursor: Option<BoxCursorView>,
    menu: Option<MenuView>,
    information_box: InformationBoxView,
    footer: TitleFooterView,
    front: BackgroundView,
    /// `None` after hiding, so showing again sets the clear colour.
    applied_fade: Option<ScreenFade>,
    /// What each frame starts from, entering from black.
    screen_clear: ScreenClear,
}

pub(super) fn background_source(resources: &MotifResources) -> BackgroundSource<'_> {
    BackgroundSource {
        definition: &resources.motif.title_background,
        sprites: &resources.title_sprites,
        animations: &resources.motif.animations,
        space: resources.space,
        viewport: viewport(&resources.space),
        camera: Vec2::ZERO,
        parallax_camera_height: 0.0,
        camera_motion: mugen_backgrounds::CameraMotion::STILL,
        zoom: mugen_backgrounds::BackgroundZoom::NONE,
    }
}

impl TitleView {
    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)?;
        self.images.destroy(renderer)
    }

    /// Makes every item of the screen, hidden, and what is left of its images: those
    /// [`MenuScreen::plan`](crate::views::menu_screen::MenuScreen::plan) lists are made in `images`
    /// already.
    pub(crate) fn create(
        renderer: &mut Renderer,
        mut images: ScreenImages,
        priorities: &mut LayerPriorities,
        resources: &MotifResources,
    ) -> anyhow::Result<Self> {
        let mut view_layers = ViewLayers::new();
        let screen = retro_mugen_game::output_size(&resources.space);
        let background = background_source(resources);
        prepare_background(
            renderer,
            &mut images,
            background.definition,
            background.sprites,
            background.animations,
        )?;
        let back = BackgroundView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            &background,
            BackgroundLayer::Back,
        )?;
        let menu_source = MenuSource {
            title: &resources.motif.title,
            space: &resources.space,
            fonts: &resources.fonts,
        };
        let menu = MenuView::create(renderer, &mut images, &mut view_layers, priorities, menu_source)?;
        // Made after the items, so it draws over every one of them.
        let box_cursor = BoxCursorView::create(renderer, &mut images, &mut view_layers, priorities, menu_source)?;
        let front = BackgroundView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            &background,
            BackgroundLayer::Front,
        )?;
        let footer = TitleFooterView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            resources.options_fonts.small.as_ref(),
            resources.space,
        )?;
        let information_box = InformationBoxView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            InformationBoxSource {
                title: &resources.motif.title,
                motif_fonts: &resources.fonts,
                medium: resources.options_fonts.fallback.as_ref(),
                screen,
            },
        )?;
        Ok(Self {
            images,
            view_layers,
            back,
            box_cursor,
            menu,
            information_box,
            footer,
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
        state: &TitleScreenState,
    ) -> anyhow::Result<()> {
        self.view_layers.set_visible(renderer, true)?;
        let fade = state.fade();
        if self.applied_fade != Some(fade) {
            self.applied_fade = Some(fade);
            self.view_layers.set_fade(renderer, fade)?;
        }
        // A background without `bgclearcolor` clears every frame to its default, black, so no
        // frame draws over the one before. Follows Ikemen-GO.
        let clear = resources
            .motif
            .title_background
            .clear_color
            .unwrap_or(SpriteColor::BLACK);
        self.screen_clear.show(renderer, Some(clear), fade);
        let source = background_source(resources);
        self.back
            .update(renderer, &mut self.images, &source, &state.background)?;
        let title = &resources.motif.title;
        if let Some(box_cursor) = &mut self.box_cursor {
            box_cursor.update(renderer, state.box_cursor_look(title))?;
        }
        if let Some(menu) = &mut self.menu {
            menu.update(renderer, state.menu_look())?;
        }
        self.information_box.update(renderer, state.shows_information_box())?;
        self.footer
            .update(renderer, state.footer_look(resources.space.local.height))?;
        self.front
            .update(renderer, &mut self.images, &source, &state.background)
    }
}
