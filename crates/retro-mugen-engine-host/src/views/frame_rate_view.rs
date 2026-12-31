//! [`FrameRateView`]: how many frames were drawn in the last second, in a corner of every screen,
//! when the options' Show FPS is on: a [`BandText`].
//!
//! The corner is the bottom right one, raised over the room of online play's statistics line.
//! Fight screens put their life bars, names, faces and timer along the top, and many their power
//! bars along the bottom edge, where titles write their footers too; the debug display is at the
//! bottom left. It stays there whether the statistics line shows or not. Our own choice.
//!
//! It is made when it is first shown and let go of when it is hidden, so a game where it is off
//! holds nothing for it. It is written again only when the number changes, into a string it keeps.

use std::fmt::Write as _;

use engine::prelude::*;
use engine::Renderer;
use mugen_fonts::TextAlignment;
use mugen_geometry::{CoordinateSpace, Rectangle};
use retro_mugen_game::online::StatisticsLines;

use crate::images::SharedFonts;
use crate::views::band_text::BandText;
use crate::views::online_statistics_view::band_height;

/// Under online play's texts over the fight, and over everything else: views hand out priorities
/// from 0 up.
const UNDER_ONLINE_PLAYS_TEXTS: i32 = i32::MAX - 2;
/// How far the number's baseline sits above the band's bottom, and the band's room above and on
/// each side of its letters, in pixels of a motif 320 wide.
const BASELINE_ABOVE_BOTTOM: f32 = 3.0;
const BAND_PADDING: f32 = 2.0;
const SIDE_PADDING: f32 = 4.0;

/// The number of frames drawn a second, on the screen while there is one.
#[derive(Default)]
pub(crate) struct FrameRateView {
    text: Option<BandText>,
    /// What it shows, to write again only when it changes.
    shown: Option<u32>,
    /// The text as last written, kept for its room.
    written: String,
}

impl FrameRateView {
    /// Lets go of its text, with its images and items.
    pub(crate) fn release(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.shown = None;
        match self.text.take() {
            Some(text) => text.destroy(renderer),
            None => Ok(()),
        }
    }

    /// Shows `frames_per_second`, or lets go of the text when there is none.
    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        space: CoordinateSpace,
        frames_per_second: Option<u32>,
    ) -> anyhow::Result<()> {
        let Some(number) = frames_per_second else {
            return self.release(renderer);
        };
        let text = match &mut self.text {
            Some(text) => text,
            None => self.text.insert(BandText::make(
                renderer,
                shared_fonts,
                space,
                TextAlignment::Right,
                UNDER_ONLINE_PLAYS_TEXTS,
            )?),
        };
        let changed = self.shown != Some(number);
        if changed {
            self.shown = Some(number);
            self.written.clear();
            write!(self.written, "{number} FPS")?;
            text.write(renderer, &self.written)?;
            place(text, renderer, space)?;
        }
        text.show(renderer, changed)
    }
}

/// Puts the text at the right edge, over the most room the statistics line takes, and the band
/// around its letters, to the edge.
fn place(text: &mut BandText, renderer: &mut Renderer, space: CoordinateSpace) -> anyhow::Result<()> {
    let scale = text.motif_scale();
    let right = space.local.width as f32;
    let bottom = space.local.height as f32 - band_height(text, StatisticsLines::Two);
    let baseline = bottom - BASELINE_ABOVE_BOTTOM * scale;
    let text_right = right - SIDE_PADDING * scale;
    let band = Rectangle::new(
        text_right - text.width() - SIDE_PADDING * scale,
        baseline - text.line_height() - BAND_PADDING * scale,
        right,
        bottom,
    );
    text.place(renderer, Vec2::new(text_right, baseline), band)
}

#[cfg(test)]
mod tests {
    use engine::RenderStats;
    use mugen_geometry::Size;

    use super::*;
    use crate::views::built_in_text::built_in_font;
    use crate::views::fight_screen_view::combo_allocation_tests::allocations;
    use crate::views::text_tests::Page;

    /// A screen of the stock low resolution motif's size, and the counter over it.
    struct Counter {
        page: Page,
        view: FrameRateView,
        space: CoordinateSpace,
    }

    impl Counter {
        fn new() -> Self {
            Self {
                page: Page::new((*built_in_font(8)).clone()),
                view: FrameRateView::default(),
                space: CoordinateSpace::fit_width(Size::new(320, 240), 320),
            }
        }

        /// A frame that shows `number`, and how many allocations it took.
        fn show(&mut self, number: Option<u32>) -> usize {
            let shared_fonts = SharedFonts::default();
            let before = allocations();
            self.view
                .show(&mut self.page.renderer, &shared_fonts, self.space, number)
                .unwrap();
            allocations() - before
        }

        /// Draws the frame: what is drawn from its left to its right end and from its top to its bottom, `None`
        /// when nothing is.
        fn drawn(&mut self) -> Option<Rectangle> {
            let quads = self.page.quads();
            // A host reports each frame it drew: what it drew is uploaded then.
            self.page.renderer.record_render(&RenderStats::default());
            // A quad of no size only uploads a picture.
            let shown = quads.iter().filter(|quad| quad.positions != [Vec2::ZERO; 4]);
            let corners = shown.flat_map(|quad| quad.positions);
            corners.fold(None, |drawn: Option<Rectangle>, corner| {
                let drawn = drawn.unwrap_or(Rectangle::new(corner.x, corner.y, corner.x, corner.y));
                Some(Rectangle::new(
                    drawn.left.min(corner.x),
                    drawn.top.min(corner.y),
                    drawn.right.max(corner.x),
                    drawn.bottom.max(corner.y),
                ))
            })
        }
    }

    #[test]
    fn the_counter_shows_updates_and_goes() {
        let mut counter = Counter::new();
        counter.show(None);
        assert!(counter.view.text.is_none(), "nothing is made while it is off");
        assert_eq!(counter.drawn(), None);

        counter.show(Some(60));
        // Its pictures are uploaded with a frame drawn.
        counter.drawn();
        counter.show(Some(60));
        assert_eq!(counter.view.written, "60 FPS");
        let sixty = counter.drawn().expect("the counter");
        counter.show(Some(144));
        assert_eq!(counter.view.written, "144 FPS");
        let wider = counter.drawn().expect("the counter");
        assert!(wider.left < sixty.left, "the band is as wide as the text");
        assert_eq!(
            (wider.right, wider.bottom),
            (sixty.right, sixty.bottom),
            "it stays in its corner"
        );

        counter.show(None);
        assert!(counter.view.text.is_none(), "nothing is held once it is off");
        assert_eq!(counter.drawn(), None);
        counter.show(Some(60));
        counter.drawn();
        counter.show(Some(60));
        assert!(counter.drawn().is_some(), "on again");
    }

    /// Clear of a fight's bars along the top and of the statistics line along the bottom.
    #[test]
    fn the_counter_is_at_the_right_over_the_statistics_lines_room() {
        let mut counter = Counter::new();
        counter.show(Some(60));
        counter.drawn();
        counter.show(Some(60));
        let drawn = counter.drawn().expect("the counter");
        let text = counter.view.text.as_ref().unwrap();
        assert_eq!(drawn.right, 320.0);
        assert!(drawn.left > 320.0 * 0.8, "{drawn:?}");
        assert!(drawn.top > 240.0 * 0.8, "{drawn:?}");
        assert!(
            drawn.bottom <= 240.0 - band_height(text, StatisticsLines::Two),
            "{drawn:?}"
        );
    }

    #[test]
    fn a_frame_with_the_same_number_allocates_nothing() {
        let mut counter = Counter::new();
        for number in [None, Some(60)] {
            for _ in 0..3 {
                counter.show(number);
                counter.drawn();
            }
            let allocated: usize = (0..10).map(|_| counter.show(number)).sum();
            assert_eq!(allocated, 0, "{number:?}");
        }
    }
}
