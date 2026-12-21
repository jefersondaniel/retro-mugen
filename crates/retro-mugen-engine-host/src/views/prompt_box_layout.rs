//! [`prompt_box_size`] and [`lay_out_prompt`]: how big the box a prompt of the program's is shown
//! in, a share of the title's F1 box, which covers the screen, and where its icon and its words go inside it,
//! laid out as a card: the icon at the left, in the middle of the box's height, and beside it a
//! large title, the text below it, and the closing line at the bottom of the box.
//!
//! The text's letters start at a fifteenth of the box's height, the title's larger, and are made
//! smaller, a step at a time, only as far as they must be for the title to keep to two lines and
//! the text to leave half a line above the closing line. In a box too small for them at the
//! least size, the title is left out: the text says it all. Where the words wrap is measured, so
//! the layout needs only how many lines a text takes and how far the letters of a line reach
//! below its height, as a `p` or a `y` does: the text fits only with its last line's lowest
//! letters above the closing line's room, and the closing line's lowest letters keep to the
//! panel inside the box's frame however small its gap below.
//!
//! The box keeps the title's F1 box's own margin, least letter height and closing-line gap, given
//! for a screen [`REFERENCE_SCREEN_HEIGHT`] lines tall and grown or shrunk with the output's
//! height ([`PromptMetrics`]), so every box of the program looks the same at any resolution. Our
//! own rule.

use mugen_geometry::{IVec2, Size};

use crate::views::information_box_view::{closing_gap_below, panel, TEXT_LEFT as INFORMATION_TEXT_LEFT};
use crate::views::information_text_font::program_line_gap;

/// The screen height [`PromptMetrics`]' reference values are given for: M.U.G.E.N's own 240
/// lines.
const REFERENCE_SCREEN_HEIGHT: u32 = 240;
/// At the reference height, the least margin between the box's frame and its words: the title's
/// F1 box's own.
const REFERENCE_TEXT_LEFT: i32 = INFORMATION_TEXT_LEFT;
/// At the reference height, the least height of letters, and the line height of the font the
/// title's F1 box writes with, `font/f-6x9.def`: its 8-pixel letters and the pixel between its
/// lines. The smallest the program's messages are read at.
const REFERENCE_MINIMUM_TEXT_HEIGHT: u32 = 9;

/// How far a prompt's box keeps from the screen's edges when the screen is too small for it.
const SCREEN_MARGIN: u32 = 8;
/// A prompt's box is this many sixths as tall as the title's F1 box, which covers the screen,
/// leaving a twelfth of the screen showing above it and below…
const PROMPT_HEIGHT_SIXTHS: u32 = 5;
const SIXTHS: u32 = 6;
/// …and a card of 3 by 2, half again as wide as it is tall, where the screen is wide enough.
const CARD_WIDTH: u32 = 3;
const CARD_HEIGHT: u32 = 2;
/// A prompt's text starts this share of its box's height tall, a fifteenth: on a phone, where the
/// game is shrunk to a few inches, it reads like the phone's own text.
const TEXT_SHARE_OF_BOX_HEIGHT: u32 = 15;
/// The words and the icon keep this share of the box's height from its frame, never less than
/// [`PromptMetrics::text_left`], whatever their size.
const PADDING_SHARE_OF_BOX_HEIGHT: u32 = 15;
/// The title's letters are this many tenths as tall as the text's.
const TITLE_TENTHS_OF_TEXT: u32 = 13;
/// The title keeps to this many lines, the letters made smaller where it would take more.
const MOST_TITLE_LINES: usize = 2;
/// The icon's room is a square no wider than this share of the box, in hundredths, and no taller
/// than the box leaves inside its padding…
const ICON_PERCENT_OF_BOX_WIDTH: u32 = 40;
/// …and the icon takes this share of its room, in hundredths, so it doesn't crowd the words and
/// leaves their column wider.
const ICON_PERCENT_OF_ROOM: u32 = 70;
/// A box shorter than this, on a tiny screen, has no icon: its words take the whole width, which
/// they need there, and a picture that small would tell nothing.
const LEAST_BOX_HEIGHT_FOR_AN_ICON: u32 = 120;
/// Each step that makes letters smaller makes them this many tenths as tall.
const SHRINK_TENTHS: u32 = 9;
const TENTHS: u32 = 10;
const PERCENT: u32 = 100;

/// A prompt box's margin, least letter height and closing-line gap on a screen of one height, in
/// the box's pixels: the reference values grown or shrunk with the screen's height, rounded to
/// whole pixels and a pixel at least.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PromptMetrics {
    /// The least margin between the box's frame and its words.
    pub(crate) text_left: i32,
    /// Letters are never smaller than this.
    pub(crate) minimum_text_height: u32,
    /// The closing line keeps at least this far from the box's bottom edge.
    pub(crate) closing_gap_below: i32,
}

impl PromptMetrics {
    /// The metrics on a screen `screen_height` pixels tall. The closing line keeps as far from the
    /// bottom edge as the title's F1 box's closing line does, written with its font.
    pub(crate) fn for_screen_height(screen_height: u32) -> Self {
        let scaled = |value: u32| {
            let reference = u64::from(REFERENCE_SCREEN_HEIGHT);
            let grown = (u64::from(value) * u64::from(screen_height) + reference / 2) / reference;
            grown.clamp(1, u64::from(u32::MAX)) as u32
        };
        let reference_gap = closing_gap_below(REFERENCE_MINIMUM_TEXT_HEIGHT as i32);
        Self {
            text_left: scaled(REFERENCE_TEXT_LEFT as u32) as i32,
            minimum_text_height: scaled(REFERENCE_MINIMUM_TEXT_HEIGHT),
            closing_gap_below: scaled(reference_gap as u32) as i32,
        }
    }
}

/// How big a prompt's box is on a screen `screen` pixels big: five sixths of the title's box's
/// height, a card half again as wide, made narrower where the screen is too narrow, so it stays
/// on the screen. On a screen so short that its letters would be at their least, the title's box
/// itself, kept from the screen's edges, which leaves them more width.
pub(crate) fn prompt_box_size(screen: Size) -> Size {
    let room = |screen_side: u32| screen_side.saturating_sub(2 * SCREEN_MARGIN).max(1);
    let fitted = |screen_side: u32, box_side: u64| box_side.min(u64::from(room(screen_side))).max(1) as u32;
    // The title's box covers the screen.
    let height = u64::from(screen.height) * u64::from(PROMPT_HEIGHT_SIXTHS) / u64::from(SIXTHS);
    let height = fitted(screen.height, height);
    let metrics = PromptMetrics::for_screen_height(screen.height);
    if height / TEXT_SHARE_OF_BOX_HEIGHT <= metrics.minimum_text_height {
        return Size::new(room(screen.width), room(screen.height));
    }
    let width = u64::from(height) * u64::from(CARD_WIDTH) / u64::from(CARD_HEIGHT);
    Size::new(fitted(screen.width, width), height)
}

/// A square, in the box's pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Square {
    pub(crate) top_left: IVec2,
    pub(crate) side: u32,
}

/// Where a text is written, in the box's pixels: its first line's top-left corner, the right edge
/// its lines wrap at, and how tall its letters are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WordsPlace {
    pub(crate) top_left: IVec2,
    pub(crate) right: i32,
    pub(crate) height: u32,
}

/// The words of a prompt.
#[derive(Clone, Copy)]
pub(crate) struct PromptWords<'a> {
    pub(crate) title: &'a str,
    pub(crate) text: &'a str,
    pub(crate) closing: &'a str,
}

/// Where a prompt's parts go in its box.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PromptLayout {
    /// `None` in a box too small for one.
    pub(crate) icon: Option<Square>,
    /// `None` in a box too small for the title, the text and the closing line at the least size.
    pub(crate) title: Option<WordsPlace>,
    pub(crate) text: WordsPlace,
    pub(crate) closing: WordsPlace,
}

/// `height` a step smaller, by a pixel at least, never under `least`.
fn shrunk(height: u32, least: u32) -> u32 {
    (height * SHRINK_TENTHS / TENTHS)
        .min(height.saturating_sub(1))
        .max(least)
}

/// How a prompt's words are measured: how many lines a text takes with letters a height tall in a
/// room that wide, and how far below a line of letters a height tall its lowest letters reach.
pub(crate) trait PromptMeasure {
    fn line_count(&mut self, text: &str, height: u32, room: u32) -> usize;
    /// In whole pixels below the line's height, the font's descent rounded up.
    fn depth_below(&mut self, height: u32) -> i32;
}

/// Where `words` go in a box `size` pixels big, with `metrics`' margin, least letter height and
/// closing-line gap, its words measured by `measure`.
pub(crate) fn lay_out_prompt(
    metrics: PromptMetrics,
    size: Size,
    words: PromptWords,
    measure: &mut impl PromptMeasure,
) -> PromptLayout {
    let least = metrics.minimum_text_height;
    let mut text_height = (size.height / TEXT_SHARE_OF_BOX_HEIGHT).max(least);
    loop {
        let (layout, fits) = lay_out_with(metrics, size, words, text_height, Title::Shown, measure);
        if fits {
            return layout;
        }
        if text_height == least {
            let (untitled, fits) = lay_out_with(metrics, size, words, text_height, Title::LeftOut, measure);
            return if fits { untitled } else { layout };
        }
        text_height = shrunk(text_height, least);
    }
}

/// Whether a layout has the title.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Title {
    Shown,
    LeftOut,
}

/// Where `words` go in a box `size` pixels big with the text's letters `text_height` tall, the
/// title shown or left out as `title` says, and whether they fit it so.
fn lay_out_with(
    metrics: PromptMetrics,
    size: Size,
    words: PromptWords,
    text_height: u32,
    title: Title,
    measure: &mut impl PromptMeasure,
) -> (PromptLayout, bool) {
    let width = size.width as i32;
    let height = size.height as i32;
    let title_height = text_height * TITLE_TENTHS_OF_TEXT / TENTHS;
    let padding = ((size.height / PADDING_SHARE_OF_BOX_HEIGHT) as i32).max(metrics.text_left);
    let icon = icon_square(size, padding);
    let words_left = icon.map_or(padding, |icon| icon.top_left.x + icon.side as i32 + padding);
    let right = width - padding;
    let room = (right - words_left).max(1) as u32;
    let place = |top: i32, height: u32| WordsPlace {
        top_left: IVec2::new(words_left, top),
        right,
        height,
    };
    let title_lines = match title {
        Title::Shown => measure.line_count(words.title, title_height, room),
        Title::LeftOut => 0,
    };
    let text_lines = measure.line_count(words.text, text_height, room);
    let closing_lines = measure.line_count(words.closing, text_height, room);
    let text_depth = measure.depth_below(text_height);
    let title_top = padding;
    // The text keeps half its letters' height from the title above it.
    let text_top = match title {
        Title::Shown => title_top + lines_height(title_lines, title_height) + text_height as i32 / 2,
        Title::LeftOut => title_top,
    };
    // The closing line keeps its gap below its letters' height, and its lowest letters to the
    // panel inside the frame.
    let closing_bottom = (height - metrics.closing_gap_below.max(padding)).min(panel(size).bottom_right.y - text_depth);
    let closing_top = closing_bottom - lines_height(closing_lines, text_height);
    // At least half a line between the text, its last line's lowest letters included, and the
    // closing line.
    let text_bottom = text_top + lines_height(text_lines, text_height) + text_depth + text_height as i32 / 2;
    let fits = title_lines <= MOST_TITLE_LINES && text_bottom <= closing_top;
    let layout = PromptLayout {
        icon,
        title: (title == Title::Shown).then(|| place(title_top, title_height)),
        text: place(text_top, text_height),
        closing: place(closing_top, text_height),
    };
    (layout, fits)
}

/// The icon's square in a box `size` pixels big whose words keep `padding` from its frame: at its
/// left, in the middle of its height. `None` in a box too small for one.
fn icon_square(size: Size, padding: i32) -> Option<Square> {
    if size.height < LEAST_BOX_HEIGHT_FOR_AN_ICON {
        return None;
    }
    let tallest = size.height as i32 - 2 * padding;
    let widest = (size.width * ICON_PERCENT_OF_BOX_WIDTH / PERCENT) as i32;
    let side = tallest.min(widest) * ICON_PERCENT_OF_ROOM as i32 / PERCENT as i32;
    (side > 0).then(|| Square {
        top_left: IVec2::new(padding, (size.height as i32 - side) / 2),
        side: side as u32,
    })
}

/// How tall `lines` lines of letters `height` pixels tall are, with the gaps between them.
fn lines_height(lines: usize, height: u32) -> i32 {
    let gaps = lines.saturating_sub(1) as i32 * program_line_gap(height) as i32;
    lines as i32 * height as i32 + gaps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompts_box_is_a_share_of_the_titles_box_fitted_to_the_screen() {
        // Five sixths of the 720 the title's box covers, and half again as wide.
        assert_eq!(prompt_box_size(Size::new(1280, 720)), Size::new(900, 600));
        assert_eq!(prompt_box_size(Size::new(1920, 1080)), Size::new(1350, 900));
        assert_eq!(
            prompt_box_size(Size::new(400, 1080)),
            Size::new(400 - 2 * SCREEN_MARGIN, 900),
            "made narrower to stay on a narrow screen"
        );
        assert_eq!(
            prompt_box_size(Size::new(320, 40)),
            Size::new(320 - 2 * SCREEN_MARGIN, 40 - 2 * SCREEN_MARGIN),
            "on a very short screen, the title's box fitted to it"
        );
    }

    #[test]
    fn the_margin_least_letters_and_closing_gap_grow_with_the_screens_height() {
        let reference = PromptMetrics::for_screen_height(REFERENCE_SCREEN_HEIGHT);
        assert_eq!(
            reference,
            PromptMetrics {
                text_left: INFORMATION_TEXT_LEFT,
                minimum_text_height: REFERENCE_MINIMUM_TEXT_HEIGHT,
                closing_gap_below: closing_gap_below(REFERENCE_MINIMUM_TEXT_HEIGHT as i32),
            },
            "the title's F1 box's own at 240 lines"
        );
        let doubled = PromptMetrics::for_screen_height(2 * REFERENCE_SCREEN_HEIGHT);
        assert_eq!(doubled.text_left, 2 * reference.text_left);
        assert_eq!(doubled.minimum_text_height, 2 * reference.minimum_text_height);
        assert_eq!(doubled.closing_gap_below, 2 * reference.closing_gap_below);
        let at_720 = PromptMetrics::for_screen_height(720);
        assert_eq!(at_720.minimum_text_height, 27);
        assert_eq!(PromptMetrics::for_screen_height(1).text_left, 1, "a pixel at least");
    }

    /// Words of a prompt, long enough to wrap in a small box.
    const WORDS: PromptWords<'static> = PromptWords {
        title: "A title of some words",
        text: "A text long enough to take a few lines in a small box, and one in a wide one.",
        closing: "Press a button.",
    };

    /// How many lines `text` takes with letters `height` tall in `room` pixels, each letter half
    /// as wide as it is tall.
    fn lines_of(text: &str, height: u32, room: u32) -> usize {
        let letter_width = (height / 2).max(1);
        let per_line = (room / letter_width).max(1) as usize;
        text.chars().count().div_ceil(per_line).max(1)
    }

    /// The lowest letters reach this share of their height below their line, as a `p` does.
    const DEPTH_SHARE_OF_HEIGHT: u32 = 4;

    fn depth_of(height: u32) -> i32 {
        (height / DEPTH_SHARE_OF_HEIGHT) as i32
    }

    /// Words measured by [`lines_of`] and [`depth_of`].
    struct HalfWidthLetters;

    impl PromptMeasure for HalfWidthLetters {
        fn line_count(&mut self, text: &str, height: u32, room: u32) -> usize {
            lines_of(text, height, room)
        }

        fn depth_below(&mut self, height: u32) -> i32 {
            depth_of(height)
        }
    }

    /// Where the bottom of the words at `place`, `lines` lines of them, is: their last line's
    /// lowest letters.
    fn bottom(place: WordsPlace, lines: usize) -> i32 {
        place.top_left.y + lines_height(lines, place.height) + depth_of(place.height)
    }

    /// Words whose lowest letters reach a row below their line, however small.
    struct LettersReachingARowBelow;

    impl PromptMeasure for LettersReachingARowBelow {
        fn line_count(&mut self, text: &str, height: u32, room: u32) -> usize {
            lines_of(text, height, room)
        }

        fn depth_below(&mut self, _height: u32) -> i32 {
            1
        }
    }

    #[test]
    fn the_closing_lines_lowest_letters_keep_to_the_panel_however_small_its_gap() {
        // A 60-line screen's box, whose closing gap is small.
        let metrics = PromptMetrics::for_screen_height(60);
        let size = Size::new(304, 44);
        let layout = lay_out_prompt(metrics, size, WORDS, &mut LettersReachingARowBelow);
        let room = (layout.closing.right - layout.closing.top_left.x) as u32;
        let closing_lines = lines_of(WORDS.closing, layout.closing.height, room);
        let lowest_letters = layout.closing.top_left.y + lines_height(closing_lines, layout.closing.height) + 1;
        assert_eq!(lowest_letters, panel(size).bottom_right.y, "{layout:?}");
    }

    #[test]
    fn the_icon_is_at_the_left_in_the_middle_of_the_box_with_the_words_beside_it() {
        // A 720-line screen's box.
        let metrics = PromptMetrics::for_screen_height(720);
        let size = Size::new(900, 600);
        let layout = lay_out_prompt(metrics, size, WORDS, &mut HalfWidthLetters);
        let icon = layout.icon.expect("room for an icon");
        let icon_middle = icon.top_left.y + icon.side as i32 / 2;
        assert!((icon_middle - size.height as i32 / 2).abs() <= 1, "{icon:?}");
        let icon_right = icon.top_left.x + icon.side as i32;
        for place in [layout.title.unwrap(), layout.text, layout.closing] {
            assert!(place.top_left.x > icon_right, "the words beside the icon: {place:?}");
            assert!(place.right <= size.width as i32 - metrics.text_left);
        }
    }

    #[test]
    fn a_tiny_box_has_no_icon_and_letters_never_under_the_least() {
        let metrics = PromptMetrics::for_screen_height(REFERENCE_SCREEN_HEIGHT);
        let size = Size::new(150, 60);
        let layout = lay_out_prompt(metrics, size, WORDS, &mut HalfWidthLetters);
        assert_eq!(layout.icon, None);
        for place in [layout.text, layout.closing] {
            assert!(place.height >= metrics.minimum_text_height, "{place:?}");
            assert!(place.top_left.x >= metrics.text_left);
        }
        let least = metrics.minimum_text_height;
        assert_eq!(shrunk(least, least), least, "never under the least");
    }

    #[test]
    fn a_box_too_short_for_the_title_leaves_it_out() {
        let metrics = PromptMetrics::for_screen_height(REFERENCE_SCREEN_HEIGHT);
        let size = Size::new(304, 60);
        let words = PromptWords {
            text: "A text of two lines in a box this wide at the least letter size, and no more.",
            ..WORDS
        };
        let layout = lay_out_prompt(metrics, size, words, &mut HalfWidthLetters);
        assert_eq!(layout.title, None, "the text says it all");
        assert_eq!(
            layout.text.top_left.y,
            metrics
                .text_left
                .max(size.height as i32 / PADDING_SHARE_OF_BOX_HEIGHT as i32)
        );
        let room = (layout.text.right - layout.text.top_left.x) as u32;
        let text_bottom = bottom(layout.text, lines_of(words.text, layout.text.height, room));
        assert!(text_bottom <= layout.closing.top_left.y, "{layout:?}");
    }

    #[test]
    fn the_title_text_and_closing_line_follow_one_another_down_to_the_bottom() {
        // A 480-line screen's box.
        let metrics = PromptMetrics::for_screen_height(480);
        let size = Size::new(600, 400);
        let layout = lay_out_prompt(metrics, size, WORDS, &mut HalfWidthLetters);
        let title = layout.title.expect("room for the title");
        let room = |place: WordsPlace| (place.right - place.top_left.x) as u32;
        let title_bottom = bottom(title, lines_of(WORDS.title, title.height, room(title)));
        let text_bottom = bottom(layout.text, lines_of(WORDS.text, layout.text.height, room(layout.text)));
        let closing_lines = lines_of(WORDS.closing, layout.closing.height, room(layout.closing));
        assert!(title.height > layout.text.height, "a larger title");
        assert!(title_bottom <= layout.text.top_left.y, "{layout:?}");
        assert!(text_bottom <= layout.closing.top_left.y, "{layout:?}");
        let padding = (size.height / PADDING_SHARE_OF_BOX_HEIGHT) as i32;
        assert_eq!(
            layout.closing.top_left.y + lines_height(closing_lines, layout.closing.height),
            size.height as i32 - metrics.closing_gap_below.max(padding),
            "the closing line at the bottom"
        );
    }
}
