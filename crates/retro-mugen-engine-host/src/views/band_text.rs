//! [`BandText`]: a small text of the program's own in the bundled font, over a dimmed band so that
//! it reads on any picture: online play's statistics line, and the frames drawn a second.
//!
//! It never holds the game: the screens' warm-up doesn't wait for it, and it shows once its
//! pictures are uploaded.

use engine::prelude::*;
use engine::Renderer;
use mugen_fonts::{FontSelection, TextAlignment, Tint};
use mugen_geometry::{CoordinateSpace, Rectangle};
use mugen_sprites::{Blending, Color as SpriteColor};

use crate::images::{blend_mode, engine_color, ScreenImages, SharedFonts};
use crate::views::built_in_text::{built_in_font, BUILT_IN_WIDTH};
use crate::views::draw_layer::DrawLayer;
use crate::views::options_view::create_rectangle;
use crate::views::text::{screen_pixel_shift, MotifFonts, TextLine};
use crate::views::view_layers::ViewLayers;

/// How tall its text is, in pixels of a motif 320 wide: a little smaller than the debug display's.
const TEXT_HEIGHT: u32 = 7;
/// The band, subtracted from what is behind it, as online play's band is.
const BAND_DIMMING: SpriteColor = SpriteColor::new(0xA0, 0xA0, 0xA0);

/// The text and its band. Its distances are in the motif's pixels.
pub(crate) struct BandText {
    images: ScreenImages,
    view_layers: ViewLayers,
    layer: DrawLayer,
    fonts: MotifFonts,
    line: TextLine,
    band: ItemId,
    space: CoordinateSpace,
    line_height: f32,
    /// Its first pictures are uploaded: it can show.
    ready: bool,
    visible: bool,
}

impl BandText {
    /// Makes it, hidden and with nothing written, aligned as `alignment` says and drawn at
    /// `priority`.
    pub(crate) fn make(
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        space: CoordinateSpace,
        alignment: TextAlignment,
        priority: i32,
    ) -> anyhow::Result<Self> {
        let mut images = ScreenImages::new(renderer, shared_fonts)?;
        let mut view_layers = ViewLayers::new();
        let mut layer = DrawLayer::from_layer(view_layers.create_unfaded_layer_at(renderer, priority)?);
        let band = create_rectangle(
            renderer,
            &mut images,
            &mut layer,
            Rectangle::default(),
            engine_color(BAND_DIMMING),
            blend_mode(Blending::Subtract),
        )?;
        let font = built_in_font((TEXT_HEIGHT * space.local.width.max(1) / BUILT_IN_WIDTH).max(1));
        let line_height = font.line_height();
        let mut fonts: MotifFonts = Default::default();
        fonts[0] = Some(font);
        let selection = FontSelection {
            font: 0,
            bank: 0,
            alignment,
            tint: Tint::NONE,
        };
        let line = TextLine::new(
            selection,
            Vec2::ZERO,
            Vec2::splat(space.scale),
            screen_pixel_shift(&space),
        );
        view_layers.set_visible(renderer, false)?;
        Ok(Self {
            images,
            view_layers,
            layer,
            fonts,
            line,
            band,
            space,
            line_height,
            ready: false,
            visible: false,
        })
    }

    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)?;
        self.images.destroy(renderer)
    }

    /// How many of the motif's pixels one of a motif 320 wide takes, which its views' distances
    /// are given in.
    pub(crate) fn motif_scale(&self) -> f32 {
        self.space.local.width.max(1) as f32 / BUILT_IN_WIDTH as f32
    }

    /// How tall each of its lines is.
    pub(crate) fn line_height(&self) -> f32 {
        self.line_height
    }

    /// How wide what it says is.
    pub(crate) fn width(&self) -> f32 {
        self.line.width() / self.space.scale
    }

    /// Says `text`.
    pub(crate) fn write(&mut self, renderer: &mut Renderer, text: &str) -> anyhow::Result<()> {
        self.line
            .set_text(renderer, &mut self.images, &mut self.layer, &self.fonts, text)
    }

    /// Puts the text's first baseline at `baseline`, and the band over `band`.
    pub(crate) fn place(&mut self, renderer: &mut Renderer, baseline: Vec2, band: Rectangle) -> anyhow::Result<()> {
        self.line.move_to(renderer, self.space.to_output(baseline))?;
        let top_left = self.space.to_output(Vec2::new(band.left, band.top));
        let bottom_right = self.space.to_output(Vec2::new(band.right, band.bottom));
        renderer.update_sprite(
            self.band,
            SpriteMutation::new()
                .position(top_left)
                .scale(bottom_right - top_left)
                .visible(true),
        )?;
        Ok(())
    }

    /// Shows it once its first pictures are uploaded, which are asked for each frame until then.
    /// After it was `written` again, a letter new to it is asked for with this frame, which
    /// doesn't wait for it.
    pub(crate) fn show(&mut self, renderer: &mut Renderer, written: bool) -> anyhow::Result<()> {
        if written || !self.ready {
            let uploading = self.images.warm_up(renderer);
            self.ready = self.ready || !uploading;
        }
        self.set_visible(renderer, self.ready)
    }

    pub(crate) fn hide(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.set_visible(renderer, false)
    }

    fn set_visible(&mut self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        if self.visible == visible {
            return Ok(());
        }
        self.visible = visible;
        self.view_layers.set_visible(renderer, visible)
    }
}
