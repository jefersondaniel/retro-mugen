//! [`OnlineStatisticsView`]: the line along the bottom of an online fight, when the options'
//! Online Statistics is on: the connection's and rollback's numbers an
//! [`OnlineStatisticsReading`] holds, as a [`BandText`] across the screen. It is written in two
//! lines where one doesn't fit the screen's width.
//!
//! It is made the first time it shows, so a game where nobody turns it on makes nothing for it.
//! It is written again only when the reading changes, twice a second at most, into a string it
//! keeps.

use engine::prelude::*;
use engine::Renderer;
use mugen_fonts::TextAlignment;
use mugen_geometry::{CoordinateSpace, Rectangle};
use retro_mugen_game::online::{OnlineStatisticsReading, StatisticsLines};

use crate::images::SharedFonts;
use crate::views::band_text::BandText;

/// Under online play's band over the fight, which says more urgent things, and over everything
/// else: views hand out priorities from 0 up.
const UNDER_THE_ONLINE_OVERLAY: i32 = i32::MAX - 1;
/// How far the last line's baseline sits above the bottom, and the band's room above the first
/// line's letters, in pixels of a motif 320 wide.
const BOTTOM: f32 = 3.0;
const BAND_PADDING: f32 = 2.0;
/// How far the text stays from the screen's left and right edges, in the same pixels.
const SIDE_MARGIN: f32 = 4.0;

/// How tall the band is with `lines` of `text`, from the bottom of the screen, in the motif's
/// pixels.
pub(crate) fn band_height(text: &BandText, lines: StatisticsLines) -> f32 {
    let line_count = match lines {
        StatisticsLines::One => 1.0,
        StatisticsLines::Two => 2.0,
    };
    line_count * text.line_height() + (BOTTOM + BAND_PADDING) * text.motif_scale()
}

/// The statistics line of an online fight.
#[derive(Default)]
pub(crate) struct OnlineStatisticsView {
    text: Option<BandText>,
    /// How many lines it was written in last, for the band.
    lines: Option<StatisticsLines>,
    /// What it shows, to write again only when it changes.
    shown: Option<OnlineStatisticsReading>,
    /// The line as last written, kept for its room.
    written: String,
}

impl OnlineStatisticsView {
    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        match self.text {
            Some(text) => text.destroy(renderer),
            None => Ok(()),
        }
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
            return match &mut self.text {
                Some(text) => text.hide(renderer),
                None => Ok(()),
            };
        };
        let text = match &mut self.text {
            Some(text) => text,
            None => self.text.insert(BandText::make(
                renderer,
                shared_fonts,
                space,
                TextAlignment::Center,
                UNDER_THE_ONLINE_OVERLAY,
            )?),
        };
        let changed = self.shown.as_ref() != Some(reading);
        if changed {
            self.shown = Some(*reading);
            let lines = write(text, renderer, space, reading, &mut self.written)?;
            if self.lines != Some(lines) {
                self.lines = Some(lines);
                place(text, renderer, space, lines)?;
            }
        }
        text.show(renderer, changed)
    }
}

/// Writes `reading` in one line, or two where one is wider than the screen, measured anew for each
/// reading, and says which.
fn write(
    text: &mut BandText,
    renderer: &mut Renderer,
    space: CoordinateSpace,
    reading: &OnlineStatisticsReading,
    written: &mut String,
) -> anyhow::Result<StatisticsLines> {
    reading.write(written, StatisticsLines::One);
    text.write(renderer, written)?;
    let room = space.local.width as f32 - 2.0 * SIDE_MARGIN * text.motif_scale();
    let lines = fitting_lines(text.width(), room);
    if lines == StatisticsLines::Two {
        reading.write(written, lines);
        text.write(renderer, written)?;
    }
    Ok(lines)
}

/// Puts the text along the bottom, its last line `BOTTOM` above it, and the band from above its
/// first line's letters to the bottom, across the screen.
fn place(
    text: &mut BandText,
    renderer: &mut Renderer,
    space: CoordinateSpace,
    lines: StatisticsLines,
) -> anyhow::Result<()> {
    let (width, bottom) = (space.local.width as f32, space.local.height as f32);
    let top = bottom - band_height(text, lines);
    let first_baseline = top + BAND_PADDING * text.motif_scale() + text.line_height();
    let band = Rectangle::new(0.0, top, width, bottom);
    text.place(renderer, Vec2::new(width / 2.0, first_baseline), band)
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
