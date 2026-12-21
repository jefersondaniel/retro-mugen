//! [`OnlineStatisticsView`]: the line along the bottom of an online fight, when the options'
//! Online Statistics is on: the connection's and rollback's numbers an
//! [`OnlineStatisticsReading`] holds, in the bundled font, small, over a dimmed band so it reads
//! over any stage. It is written in two lines where one doesn't fit the screen's width.
//!
//! It is made the first time it shows, so a game where nobody turns it on makes nothing for it.
//! It is written again only when the reading changes, twice a second at most, into a string it
//! keeps. It never holds the fight: the screens' warm-up doesn't wait for it, and it shows once
//! its pictures are uploaded.

use engine::prelude::*;
use engine::Renderer;
use mugen_fonts::{FontSelection, TextAlignment, Tint};
use mugen_geometry::{CoordinateSpace, Rectangle};
use mugen_sprites::{Blending, Color as SpriteColor};
use retro_mugen_game::online::{OnlineStatisticsReading, StatisticsLines};

use crate::images::{blend_mode, engine_color, ScreenImages, SharedFonts};
use crate::views::built_in_text::{built_in_font, BUILT_IN_WIDTH};
use crate::views::draw_layer::DrawLayer;
use crate::views::options_view::create_rectangle;
use crate::views::text::{screen_pixel_shift, MotifFonts, TextLine};
use crate::views::view_layers::ViewLayers;

/// Under online play's band over the fight, which says more urgent things, and over everything
/// else: views hand out priorities from 0 up.
const UNDER_THE_ONLINE_OVERLAY: i32 = i32::MAX - 1;
/// How tall its text is, in pixels of a motif 320 wide: a little smaller than the debug display's.
const TEXT_HEIGHT: u32 = 7;
/// How far the last line's baseline sits above the bottom, and the band's room above the first
/// line's letters, in pixels of a motif 320 wide.
const BOTTOM: f32 = 3.0;
const BAND_PADDING: f32 = 2.0;
/// How far the text stays from the screen's left and right edges, in the same pixels.
const SIDE_MARGIN: f32 = 4.0;
/// The band, subtracted from what is behind it, as online play's band is.
const BAND_DIMMING: SpriteColor = SpriteColor::new(0xA0, 0xA0, 0xA0);

/// What is made once it first shows.
struct StatisticsText {
    images: ScreenImages,
    view_layers: ViewLayers,
    layer: DrawLayer,
    fonts: MotifFonts,
    line: TextLine,
    band: ItemId,
    space: CoordinateSpace,
    /// The motif's pixels a line takes, and the room the text has across.
    line_height: f32,
    room: f32,
    /// How many lines it was written in last, for the band.
    lines: Option<StatisticsLines>,
    /// Its first pictures are uploaded: it can show.
    ready: bool,
    visible: bool,
}

/// The statistics line of an online fight.
#[derive(Default)]
pub(crate) struct OnlineStatisticsView {
    text: Option<StatisticsText>,
    /// What it shows, to write again only when it changes.
    shown: Option<OnlineStatisticsReading>,
    /// The line as last written, kept for its room.
    written: String,
}

impl OnlineStatisticsView {
    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        if let Some(text) = self.text {
            text.view_layers.destroy(renderer)?;
            text.images.destroy(renderer)?;
        }
        Ok(())
    }

    /// Shows `reading`, or hides the line when there is none. Nothing is made until one first
    /// shows.
    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        space: CoordinateSpace,
        reading: Option<&OnlineStatisticsReading>,
    ) -> anyhow::Result<()> {
        let Some(reading) = reading else {
            self.shown = None;
            if let Some(text) = &mut self.text {
                text.set_visible(renderer, false)?;
            }
            return Ok(());
        };
        if self.text.is_none() {
            self.text = Some(StatisticsText::make(renderer, shared_fonts, space)?);
        }
        let Some(text) = &mut self.text else {
            return Ok(());
        };
        if self.shown.as_ref() != Some(reading) {
            self.shown = Some(*reading);
            text.write(renderer, reading, &mut self.written)?;
            // A letter new to it is asked for with this frame, which doesn't wait for it.
            let uploading = text.images.warm_up(renderer);
            text.ready = text.ready || !uploading;
        } else if !text.ready {
            // Its first pictures are asked for each frame until they are uploaded; the fight
            // goes on meanwhile, without the line.
            text.ready = !text.images.warm_up(renderer);
        }
        text.set_visible(renderer, text.ready)
    }
}

impl StatisticsText {
    fn make(renderer: &mut Renderer, shared_fonts: &SharedFonts, space: CoordinateSpace) -> anyhow::Result<Self> {
        let mut images = ScreenImages::new(renderer, shared_fonts)?;
        let mut view_layers = ViewLayers::new();
        let mut layer = DrawLayer::from_layer(view_layers.create_unfaded_layer_at(renderer, UNDER_THE_ONLINE_OVERLAY)?);
        let band = create_rectangle(
            renderer,
            &mut images,
            &mut layer,
            Rectangle::default(),
            engine_color(BAND_DIMMING),
            blend_mode(Blending::Subtract),
        )?;
        let motif_width = space.local.width.max(1);
        let motif_scale = motif_width as f32 / BUILT_IN_WIDTH as f32;
        let height = (TEXT_HEIGHT * motif_width / BUILT_IN_WIDTH).max(1);
        let font = built_in_font(height);
        let line_height = font.line_height();
        let mut fonts: MotifFonts = Default::default();
        fonts[0] = Some(font);
        let selection = FontSelection {
            font: 0,
            bank: 0,
            alignment: TextAlignment::Center,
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
            room: space.local.width as f32 - 2.0 * SIDE_MARGIN * motif_scale,
            lines: None,
            ready: false,
            visible: false,
        })
    }

    fn set_visible(&mut self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        if self.visible == visible {
            return Ok(());
        }
        self.visible = visible;
        self.view_layers.set_visible(renderer, visible)
    }

    /// Writes `reading` in one line, or two where one is wider than the screen, measured anew
    /// for each reading, and puts the band behind it.
    fn write(
        &mut self,
        renderer: &mut Renderer,
        reading: &OnlineStatisticsReading,
        written: &mut String,
    ) -> anyhow::Result<()> {
        reading.write(written, StatisticsLines::One);
        self.line
            .set_text(renderer, &mut self.images, &mut self.layer, &self.fonts, written)?;
        let lines = fitting_lines(self.line.width() / self.space.scale, self.room);
        if lines == StatisticsLines::Two {
            reading.write(written, lines);
            self.line
                .set_text(renderer, &mut self.images, &mut self.layer, &self.fonts, written)?;
        }
        if self.lines != Some(lines) {
            self.lines = Some(lines);
            self.place(renderer, lines)?;
        }
        Ok(())
    }

    /// Puts the text along the bottom, its last line `BOTTOM` above it, and the band from above
    /// its first line's letters to the bottom, across the screen.
    fn place(&mut self, renderer: &mut Renderer, lines: StatisticsLines) -> anyhow::Result<()> {
        let local = self.space.local;
        let motif_scale = local.width.max(1) as f32 / BUILT_IN_WIDTH as f32;
        let extra_lines = match lines {
            StatisticsLines::One => 0.0,
            StatisticsLines::Two => 1.0,
        };
        let bottom = local.height as f32;
        let first_baseline = bottom - BOTTOM * motif_scale - extra_lines * self.line_height;
        let band_top = first_baseline - self.line_height - BAND_PADDING * motif_scale;
        let centre = local.width as f32 / 2.0;
        self.line
            .move_to(renderer, self.space.to_output(Vec2::new(centre, first_baseline)))?;
        let top_left = self.space.to_output(Vec2::new(0.0, band_top));
        let bottom_right = self.space.to_output(Vec2::new(local.width as f32, bottom));
        renderer.update_sprite(
            self.band,
            SpriteMutation::new()
                .position(top_left)
                .scale(bottom_right - top_left)
                .visible(true),
        )?;
        Ok(())
    }
}

/// How many lines a reading takes: one when its one line, `one_line_width` wide, fits the `room`
/// across, else two. Each reading is measured, so a shorter one goes back to one line.
fn fitting_lines(one_line_width: f32, room: f32) -> StatisticsLines {
    if one_line_width > room {
        StatisticsLines::Two
    } else {
        StatisticsLines::One
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_takes_two_lines_only_while_one_is_too_wide() {
        let room = 300.0;
        let widths = [280.0, 320.0, 290.0, 300.0];
        let lines = widths.map(|width| fitting_lines(width, room));
        assert_eq!(
            lines,
            [
                StatisticsLines::One,
                StatisticsLines::Two,
                StatisticsLines::One,
                StatisticsLines::One
            ]
        );
    }
}
