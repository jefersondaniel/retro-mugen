//! Where the options screen is drawn, in pixels of the screen: its box, rows, cursor bar and
//! dialog box.

use std::fmt::{Display, Write};

use mugen_fonts::Font;
use mugen_geometry::{IVec2, Rectangle};
use mugen_input::{InputSource, KeyCode, PadInput};

use crate::options::key_config::{
    binding_text, KeyConfigItem, CAPTURE_PROMPT, KEY_CONFIG_COLUMNS, KEY_CONFIG_ROW_SLOTS,
};
use crate::options::rows::{PageRows, SLOTS_PER_ROW};
use crate::options::spacing::{
    MenuSpacing, OptionsMenu, PageShape, BAR_PADDING_UNITS, BAR_REACH_UNITS, KEY_CONFIG_COLUMN_UNITS,
    PLAYER_NAME_GAP_UNITS, ROW_GAP_UNITS,
};
use crate::options::state::OptionsMessage;

// Across, the layout follows Ikemen-GO's default options menu, whose positions are written for
// a 320×240 screen. Here they are counted in units that follow the screen's font, which is 11
// units tall as the stock font is 11 pixels tall on a 240-line screen
// ([`options_font_height`](crate::options_font_height)), so the layout keeps its proportions at
// every resolution. Each column is as wide as Ikemen-GO's, or as wide as its widest row needs
// when that is more: the row's label, a gap and the widest value or hint it can ever show, all
// measured in the font, so a box never changes size as its values change. A motif that says
// where values are written (`item.value.offset`) has them there, as Ikemen-GO does.
//
// Down, each row's text sits in its cursor bar with room above its letters and below them,
// the bars a gap apart, inside a box with a margin all round, under the title; how much of
// each is the motif's `[Option Info]` or our defaults ([`MenuSpacing`]). A row's letters reach
// the font's ascent above the baseline and its descent below, as the font is drawn: Ikemen-GO
// writes a TrueType line on its baseline as a bitmap one, and its cursor
// (`menu.boxcursor.coords`, 10 above the baseline to 3 below) is set for its own bitmap
// font's letters; reading the font's own ascent and descent keeps the letters inside the bar
// for any font.
//
// Every page of a menu must fit the screen's height. When the tallest doesn't, the room is
// taken first from the margins (above the title, below it, inside the box and below the
// players' names), then from the bars' padding and the gap between rows, each down to a floor,
// and then the text is written smaller ([`fit_menu_font`]): a TrueType font at a smaller
// size, a bitmap font, which can't be, once the room is gone altogether, drawn scaled down.
// Our own rule.

/// How tall the options font is in layout units: the stock font's height on a 240-line screen,
/// the height of the screen Ikemen-GO's positions are written for.
const FONT_HEIGHT_UNITS: i32 = 11;
/// How far apart the players' columns stand, from the first's values to the second's labels:
/// Ikemen-GO's key menu, whose columns start 139 units apart (`keymenu.p1.menuoffset` and
/// `keymenu.p2.menuoffset`, 39 and 178) and are 101 wide. Closer on a screen too narrow for it.
const COLUMN_GAP_UNITS: i32 = 38;
/// How wide the panel's borders and the dialog's outline are, in screen pixels.
const BORDER_WIDTH: i32 = 1;
/// A middle is half across: two halves.
const HALVES: i32 = 2;
/// How far past its last corner pixel Ikemen-GO's `boxcursor.coords` box reaches: its corners
/// are pixels of the box, so it ends a pixel past them.
const INCLUSIVE_CORNER: i32 = 1;

/// The least room a page keeps while it is fitted to the screen, in layout units, before its
/// text is written smaller: the bar's padding above and below the letters, the gap between
/// rows, the margins inside the box, around the title and below the box, and below the
/// players' names. Our own rule: the letters never touch the bar's edges, and rows stay about
/// as far apart for their letters as Ikemen-GO's key menu's, 12 for a 9-pixel font.
const BAR_PADDING_FLOOR_UNITS: i32 = 1;
const ROW_GAP_FLOOR_UNITS: i32 = 1;
const BOX_MARGIN_FLOOR_UNITS: i32 = 2;
const TITLE_MARGIN_FLOOR_UNITS: i32 = 3;
const PLAYER_NAME_GAP_FLOOR_UNITS: i32 = 2;
/// How many steps the room goes from its own size to its floor while a page is fitted.
const FIT_STEPS: i32 = 16;
/// The smallest a font is written to fit the screen, in pixels.
const SMALLEST_FONT_HEIGHT: u32 = 1;
/// The scale text is drawn at when it isn't drawn smaller.
const FULL_SCALE: f32 = 1.0;

/// How far a line's letters reach from the point it is written at, its baseline, in screen
/// pixels: `above` it and `below` it, so its ink covers the rows from `baseline - above` up to,
/// not including, `baseline + below`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TextInk {
    pub above: i32,
    pub below: i32,
}

impl TextInk {
    /// How many rows the ink covers.
    pub fn height(self) -> i32 {
        self.above.saturating_add(self.below)
    }
}

/// A TrueType font's ascent above its baseline and its descent, negative below it, at the size
/// the screen writes it, in screen pixels: what the renderer measures the font to be.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TrueTypeLineMetrics {
    pub ascent: f32,
    pub descent: f32,
}

/// The rows of a bitmap line's glyphs below the point it is written at: the point is the
/// line's bottom row.
const BITMAP_ROWS_BELOW_POSITION: i32 = 1;

/// `value` as a whole number of pixels, rounded up, within the range of one.
fn ceiling_pixels(value: f64) -> i32 {
    // A float cast to an integer saturates at the ends of its range.
    value.ceil() as i32
}

/// `value` within the range of a pixel count.
fn saturated(value: i64) -> i32 {
    value.clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

/// What the layout reads of a font's definition: its height, the room below its lines and how
/// far its `Offset` moves them down, in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct FontFrame {
    height: u32,
    line_spacing: i32,
    offset: i32,
}

impl FontFrame {
    fn of(font: &Font) -> Self {
        let (size, spacing, offset) = match font {
            Font::Bitmap(font) => (font.size, font.spacing, font.offset),
            Font::TrueType(font) => (font.size, font.spacing, font.offset),
        };
        Self {
            height: size.height,
            line_spacing: spacing.y,
            offset: offset.y,
        }
    }

    /// Its measures with its text drawn at `scale`, every measure, its offset's too, scaled.
    /// Its letters reach `truetype`'s ascent above the baseline and its descent below; without
    /// them, they stand as a bitmap font's glyphs do, its height tall on the line's bottom row,
    /// the point it is written at.
    fn measures(self, truetype: Option<TrueTypeLineMetrics>, scale: f32) -> OptionsFontMetrics {
        let scale = f64::from(scale);
        let scaled = |pixels: i64| ceiling_pixels(pixels as f64 * scale);
        let height = i64::from(self.height);
        let offset = i64::from(self.offset);
        let ink = match truetype {
            Some(line) => TextInk {
                above: ceiling_pixels(f64::from(line.ascent)).saturating_sub(self.offset),
                below: ceiling_pixels(-f64::from(line.descent)).saturating_add(self.offset),
            },
            None => TextInk {
                above: scaled(height - i64::from(BITMAP_ROWS_BELOW_POSITION) - offset),
                below: scaled(i64::from(BITMAP_ROWS_BELOW_POSITION) + offset),
            },
        };
        let line = (height + i64::from(self.line_spacing)) as f64 * scale;
        OptionsFontMetrics {
            line_height: (line.round() as i32).max(1),
            ink,
        }
    }
}

/// The measures of the options font that its layout is made of, in screen pixels. How wide its
/// texts are is measured apart ([`MeasureText`]): a TrueType font's letters are as wide as their
/// outlines make them, which its `Size` doesn't say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OptionsFontMetrics {
    /// A line's height with the room below it, at least a pixel.
    pub line_height: i32,
    /// Where its letters reach around the baseline.
    pub ink: TextInk,
}

impl OptionsFontMetrics {
    /// The screen's font measured, whatever kind of font it is: its `Size` height and the
    /// `Spacing` below its lines, and its ink, moved by its `Offset`. A bitmap font's glyphs are
    /// its height tall and stand on the line's bottom row, the point it is written at. A
    /// TrueType font's letters reach `truetype`'s ascent above the baseline and its descent
    /// below; while the renderer can't say, they are taken to stand as a bitmap font's do.
    pub fn of(font: &Font, truetype: Option<TrueTypeLineMetrics>) -> Self {
        let truetype = match font {
            Font::TrueType(_) => truetype,
            Font::Bitmap(_) => None,
        };
        FontFrame::of(font).measures(truetype, FULL_SCALE)
    }

    /// Where the baseline of a line centred in a band `height` tall from `top` goes: the ink's
    /// middle at the band's middle, an odd row left over above it.
    fn centred_baseline(self, top: i32, height: i32) -> i32 {
        let room = i64::from(height) - i64::from(self.ink.height()) + 1;
        saturated(i64::from(top) + room / i64::from(HALVES) + i64::from(self.ink.above))
    }

    /// `count` layout units, in pixels: each an eleventh of the line height, rounded down.
    pub fn units(self, count: i32) -> i32 {
        saturated(i64::from(count) * i64::from(self.line_height) / i64::from(FONT_HEIGHT_UNITS))
    }

    /// `count` layout units of room, in pixels: rounded to the nearest, and a pixel at least
    /// when there is any, so a small font keeps some room.
    fn room(self, count: i32) -> i32 {
        if count <= 0 {
            return 0;
        }
        let half_unit = i64::from(FONT_HEIGHT_UNITS / HALVES);
        let pixels = (i64::from(count) * i64::from(self.line_height) + half_unit) / i64::from(FONT_HEIGHT_UNITS);
        saturated(pixels).max(1)
    }

    /// How wide `text` is taken to be while the font can't measure it: each character as wide as
    /// the font is tall, wider than the letters of common fonts, so the box still holds it.
    pub fn estimated_width(self, text: &str) -> i32 {
        saturated(text.chars().count() as i64 * i64::from(self.line_height))
    }

    /// The least room between a row's label and its value or hint: as wide as the font is tall.
    fn label_gap(self) -> i32 {
        self.units(FONT_HEIGHT_UNITS)
    }
}

/// One menu's measures in screen pixels: its font's, and its spacing for that font, fitted to
/// the screen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MenuMetrics {
    pub font: OptionsFontMetrics,
    /// The scale its text is drawn at: below 1 for a bitmap font drawn smaller to fit.
    pub text_scale: f32,
    /// The room above the screen's own title, which the box keeps below it too, and between the
    /// title's letters and the box.
    title_above: i32,
    title_below: i32,
    /// The room between the box's borders and its bars, across and down.
    box_margin_x: i32,
    box_margin_y: i32,
    /// How far a bar reaches past its row's text, left and right.
    reach_left: i32,
    reach_right: i32,
    /// The room inside a bar above its row's letters and below them.
    padding_above: i32,
    padding_below: i32,
    /// The room between one row's bar and the next's.
    row_gap: i32,
    /// The room the players' names keep below them, besides a row's gap.
    player_name_gap: i32,
    /// How far each row is moved across from the one above it.
    row_shift: i32,
    /// Where a row's value ends across from its label's left end, when the motif says; else its
    /// column is as wide as its widest row and at least `least_column_width`.
    value_end: Option<i32>,
    least_column_width: i32,
    /// How far a row's value is written below the row's baseline.
    value_drop: i32,
}

/// Which of a menu's room a step of fitting takes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FitStage {
    Margins,
    Rows,
}

impl MenuMetrics {
    /// `spacing` in pixels for the font `font` measures, before it is fitted to the screen.
    pub fn new(font: OptionsFontMetrics, spacing: &MenuSpacing) -> Self {
        Self::drawn_at(font, spacing, FULL_SCALE)
    }

    /// As [`Self::new`], for text drawn at `text_scale`.
    fn drawn_at(font: OptionsFontMetrics, spacing: &MenuSpacing, text_scale: f32) -> Self {
        let value_drop = spacing.value_offset.map_or(0, |offset| font.units(offset.y));
        // The letters of a row's label and of its value, which may be written lower or higher.
        let ink_above = font.ink.above.saturating_add(value_drop.saturating_neg().max(0));
        let ink_below = font.ink.below.saturating_add(value_drop.max(0));
        let value_end_units = spacing
            .value_offset
            .map_or(spacing.least_value_offset, |offset| offset.x);
        let (reach_left, reach_right, mut padding_above, mut padding_below) = match spacing.cursor_box {
            Some(corners) => (
                font.units(corners.left.saturating_neg()),
                font.units(
                    corners
                        .right
                        .saturating_add(INCLUSIVE_CORNER)
                        .saturating_sub(value_end_units),
                )
                .max(0),
                font.units(corners.top.saturating_neg())
                    .saturating_sub(ink_above)
                    .max(0),
                font.units(corners.bottom.saturating_add(INCLUSIVE_CORNER))
                    .saturating_sub(ink_below)
                    .max(0),
            ),
            None => (
                font.room(BAR_REACH_UNITS),
                font.room(BAR_REACH_UNITS),
                font.room(BAR_PADDING_UNITS),
                font.room(BAR_PADDING_UNITS),
            ),
        };
        let ink_height = ink_above.saturating_add(ink_below);
        let row_gap = match spacing.item_spacing {
            Some(spacing) => {
                // The motif's spacing holds the letters at least; the bar's padding gives way
                // to it as evenly as it can, and what is left is the gap.
                let room = font.units(spacing.y).saturating_sub(ink_height).max(0);
                let padding = padding_above.saturating_add(padding_below);
                if padding > room {
                    padding_above = saturated(i64::from(padding_above) * i64::from(room) / i64::from(padding));
                    padding_below = room - padding_above;
                }
                room - padding_above - padding_below
            }
            None => font.room(ROW_GAP_UNITS),
        };
        let mut metrics = Self {
            font,
            text_scale,
            title_above: font.room(spacing.title_margins.x),
            title_below: font.room(spacing.title_margins.y),
            box_margin_x: font.room(spacing.box_margins.x),
            box_margin_y: font.room(spacing.box_margins.y),
            reach_left,
            reach_right,
            padding_above,
            padding_below,
            row_gap,
            player_name_gap: font.room(PLAYER_NAME_GAP_UNITS),
            row_shift: spacing.item_spacing.map_or(0, |spacing| font.units(spacing.x)),
            value_end: spacing.value_offset.map(|offset| font.units(offset.x)),
            least_column_width: font.units(spacing.least_value_offset),
            value_drop,
        };
        if let Some(spacing) = spacing.player_name_spacing {
            metrics.player_name_gap = font.units(spacing).saturating_sub(metrics.row_spacing()).max(0);
        }
        metrics
    }

    /// The letters of a row's label and value, above the label's baseline and below it.
    fn row_ink(self) -> TextInk {
        TextInk {
            above: self
                .font
                .ink
                .above
                .saturating_add(self.value_drop.saturating_neg().max(0)),
            below: self.font.ink.below.saturating_add(self.value_drop.max(0)),
        }
    }

    /// From one row's bar to the next's.
    pub fn row_spacing(self) -> i32 {
        self.bar_height().saturating_add(self.row_gap)
    }

    /// How tall a cursor bar is: its row's letters and the padding around them.
    pub fn bar_height(self) -> i32 {
        self.padding_above
            .saturating_add(self.row_ink().height())
            .saturating_add(self.padding_below)
    }

    /// Where a page's box starts: below the title's room and letters.
    fn box_top(self) -> i32 {
        self.title_above
            .saturating_add(self.font.ink.height())
            .saturating_add(self.title_below)
    }

    /// How tall a page shaped `shape` is, its borders included.
    fn box_height(self, shape: PageShape) -> i32 {
        let names = if shape.player_names { self.player_name_gap } else { 0 };
        let height = i64::from(HALVES) * (i64::from(BORDER_WIDTH) + i64::from(self.box_margin_y))
            + i64::from(slots_down(last_row_slot(shape), self.row_spacing()))
            + i64::from(self.bar_height())
            + i64::from(names);
        saturated(height)
    }

    /// Whether every page shaped as one of `shapes` ends within a screen `screen_height` tall,
    /// with as much room below it as above the title.
    pub fn fits(self, screen_height: i32, shapes: &[PageShape]) -> bool {
        shapes.iter().all(|&shape| {
            let bottom = i64::from(self.box_top()) + i64::from(self.box_height(shape)) + i64::from(self.title_above);
            bottom <= i64::from(screen_height)
        })
    }

    /// These measures, with room taken until every page shaped as one of `shapes` fits a screen
    /// `screen_height` tall: first from the margins, then from the rows, each a step at a time
    /// down to its floor. As they are when they fit already, and at every floor when even that
    /// doesn't fit.
    pub fn fitted(self, screen_height: i32, shapes: &[PageShape]) -> Self {
        self.fitted_toward(self.floors(), screen_height, shapes)
    }

    /// As [`Self::fitted`], and when even every floor doesn't fit, the room taken on toward
    /// none at all, margins first: what a bitmap font gives before it is drawn smaller.
    fn fitted_fully(self, screen_height: i32, shapes: &[PageShape]) -> Self {
        let at_floors = self.fitted(screen_height, shapes);
        if at_floors.fits(screen_height, shapes) {
            return at_floors;
        }
        at_floors.fitted_toward(at_floors.without_room(), screen_height, shapes)
    }

    fn fitted_toward(self, floors: Self, screen_height: i32, shapes: &[PageShape]) -> Self {
        let mut fitted = self;
        for stage in [FitStage::Margins, FitStage::Rows] {
            let from = fitted;
            for step in 0..=FIT_STEPS {
                fitted = from.toward(floors, stage, step);
                if fitted.fits(screen_height, shapes) {
                    return fitted;
                }
            }
        }
        fitted
    }

    /// The least of each room, no more than the room itself.
    fn floors(self) -> Self {
        let floor = |room: i32, units: i32| room.min(self.font.room(units));
        Self {
            title_above: floor(self.title_above, TITLE_MARGIN_FLOOR_UNITS),
            title_below: floor(self.title_below, TITLE_MARGIN_FLOOR_UNITS),
            box_margin_y: floor(self.box_margin_y, BOX_MARGIN_FLOOR_UNITS),
            player_name_gap: floor(self.player_name_gap, PLAYER_NAME_GAP_FLOOR_UNITS),
            padding_above: floor(self.padding_above, BAR_PADDING_FLOOR_UNITS),
            padding_below: floor(self.padding_below, BAR_PADDING_FLOOR_UNITS),
            row_gap: floor(self.row_gap, ROW_GAP_FLOOR_UNITS),
            ..self
        }
    }

    /// No room at all down: the letters alone.
    fn without_room(self) -> Self {
        Self {
            title_above: 0,
            title_below: 0,
            box_margin_y: 0,
            player_name_gap: 0,
            padding_above: 0,
            padding_below: 0,
            row_gap: 0,
            ..self
        }
    }

    /// `stage`'s room `step` steps of [`FIT_STEPS`] of the way to `floors`.
    fn toward(self, floors: Self, stage: FitStage, step: i32) -> Self {
        let left = i64::from(FIT_STEPS - step);
        let shrink = |room: i32, floor: i32| {
            saturated(i64::from(floor) + (i64::from(room) - i64::from(floor)) * left / i64::from(FIT_STEPS))
        };
        match stage {
            FitStage::Margins => Self {
                title_above: shrink(self.title_above, floors.title_above),
                title_below: shrink(self.title_below, floors.title_below),
                box_margin_y: shrink(self.box_margin_y, floors.box_margin_y),
                player_name_gap: shrink(self.player_name_gap, floors.player_name_gap),
                ..self
            },
            FitStage::Rows => Self {
                padding_above: shrink(self.padding_above, floors.padding_above),
                padding_below: shrink(self.padding_below, floors.padding_below),
                row_gap: shrink(self.row_gap, floors.row_gap),
                ..self
            },
        }
    }

    /// The room above and below the dialog's words: half a row's spacing.
    fn dialog_padding(self) -> i32 {
        self.row_spacing() / HALVES
    }
}

/// The largest of the heights from `smallest` to `largest` at which `measure` says the pages
/// fit, with its measures; `smallest`'s when none does. The pages are taken to fit at every
/// height below one they fit at.
fn largest_fitting<T>(smallest: u32, largest: u32, mut measure: impl FnMut(u32) -> (T, bool)) -> T {
    let (mut low, mut high) = (smallest, largest);
    let mut found = None;
    while low <= high {
        let middle = low + (high - low) / 2;
        let (measured, fits) = measure(middle);
        if fits {
            found = Some(measured);
            low = middle + 1;
        } else if middle == smallest {
            break;
        } else {
            high = middle - 1;
        }
    }
    found.unwrap_or_else(|| measure(smallest).0)
}

/// The font `menu`'s pages are written in, and its measures, so that each of them fits a screen
/// `screen_height` tall with `spacing`: `font` itself when they fit with some room taken
/// ([`MenuMetrics::fitted`]). Else a TrueType font is written at the largest smaller size they
/// fit at, measured each time with `ink_at`, which gives its ascent and descent at a height. A
/// bitmap font, which has one size, gives its room up altogether first, and is then drawn
/// scaled down, by whole pixels of its height, until they fit. `None` for the font when it is
/// `font` itself.
pub fn fit_menu_font(
    font: &Font,
    menu: OptionsMenu,
    spacing: &MenuSpacing,
    screen_height: i32,
    ink_at: &mut dyn FnMut(u32) -> Option<TrueTypeLineMetrics>,
) -> (Option<Font>, MenuMetrics) {
    let shapes = menu.shapes();
    match font {
        Font::TrueType(truetype) => {
            let full_height = truetype.size.height.max(SMALLEST_FONT_HEIGHT);
            let mut at = |height: u32| {
                let written = (height != truetype.size.height).then(|| {
                    let mut smaller = truetype.clone();
                    // The letters keep their proportions: the width shrinks with the height.
                    let width = u64::from(truetype.size.width) * u64::from(height) / u64::from(full_height);
                    smaller.size.width = width as u32;
                    smaller.size.height = height;
                    Font::TrueType(smaller)
                });
                let font_metrics = OptionsFontMetrics::of(written.as_ref().unwrap_or(font), ink_at(height));
                let metrics = MenuMetrics::new(font_metrics, spacing).fitted(screen_height, &shapes);
                let fits = metrics.fits(screen_height, &shapes);
                ((written, metrics), fits)
            };
            let (whole, fits) = at(truetype.size.height);
            if fits {
                return whole;
            }
            largest_fitting(SMALLEST_FONT_HEIGHT, full_height - 1, at)
        }
        Font::Bitmap(_) => (None, fit_bitmap(FontFrame::of(font), menu, spacing, screen_height)),
    }
}

/// The measures of `menu`'s pages written in a bitmap font framed as `frame`, fitted to a
/// screen `screen_height` tall: with some room taken, then with all of it, and then the text
/// drawn scaled down, by whole pixels of the font's height, until they fit.
fn fit_bitmap(frame: FontFrame, menu: OptionsMenu, spacing: &MenuSpacing, screen_height: i32) -> MenuMetrics {
    let shapes = menu.shapes();
    let full_height = frame.height.max(SMALLEST_FONT_HEIGHT);
    let at = |height: u32| {
        let scale = height as f32 / full_height as f32;
        let metrics =
            MenuMetrics::drawn_at(frame.measures(None, scale), spacing, scale).fitted_fully(screen_height, &shapes);
        (metrics, metrics.fits(screen_height, &shapes))
    };
    let (whole, fits) = at(full_height);
    if fits {
        return whole;
    }
    largest_fitting(SMALLEST_FONT_HEIGHT, full_height - 1, at)
}

/// How wide a text is written in the options font, in screen pixels.
pub type MeasureText<'a> = dyn FnMut(&str) -> i32 + 'a;

/// A rectangle given by its corners, in whole screen pixels.
fn rectangle(left: i32, top: i32, right: i32, bottom: i32) -> Rectangle {
    Rectangle::new(left as f32, top as f32, right as f32, bottom as f32)
}

/// The inside of a box `width` from `left` and `height` from `top`, within its border.
fn inside(left: i32, top: i32, width: i32, height: i32) -> Rectangle {
    rectangle(
        left.saturating_add(BORDER_WIDTH),
        top.saturating_add(BORDER_WIDTH),
        left.saturating_add(width).saturating_sub(BORDER_WIDTH),
        top.saturating_add(height).saturating_sub(BORDER_WIDTH),
    )
}

/// Where a column of rows is written: its labels' left end and its values' right end, in screen
/// pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ColumnPlace {
    pub label_left: i32,
    pub value_right: i32,
}

impl ColumnPlace {
    /// Its middle, where a header over it is centred.
    fn middle(self) -> i32 {
        saturated((i64::from(self.label_left) + i64::from(self.value_right)) / i64::from(HALVES))
    }
}

/// The room a box's rows ask for, measured row by row.
struct ColumnRoom<'measure, 'text> {
    measure: &'measure mut MeasureText<'text>,
    label_gap: i32,
    /// The widest row: its label, the gap and its widest value or hint.
    widest_row: i32,
    /// Where a value is written to be measured.
    text: String,
}

impl<'measure, 'text> ColumnRoom<'measure, 'text> {
    fn new(measure: &'measure mut MeasureText<'text>, metrics: OptionsFontMetrics) -> Self {
        Self {
            measure,
            label_gap: metrics.label_gap(),
            widest_row: 0,
            text: String::new(),
        }
    }

    /// A row writing `label` on its left and any one of `values` on its right, or nothing there
    /// when there are none.
    fn row<T: Display>(&mut self, label: &str, values: impl IntoIterator<Item = T>) {
        let mut widest_value = None;
        for value in values {
            self.text.clear();
            write!(self.text, "{value}").expect("writing to a string can't fail");
            let width = (self.measure)(&self.text);
            widest_value = Some(widest_value.map_or(width, |widest: i32| widest.max(width)));
        }
        let label_width = (self.measure)(label);
        let value_room = widest_value.map_or(0, |width| self.label_gap.saturating_add(width));
        self.widest_row = self.widest_row.max(label_width.saturating_add(value_room));
    }
}

/// Where one row's texts are written in a column, in screen pixels: its label's left end on
/// its baseline, and its value's right end on the value's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RowPlace {
    pub label: IVec2,
    pub value: IVec2,
}

/// How far `slot` slots reach at `per_row` for each row of them.
fn slots_down(slot: i32, per_row: i32) -> i32 {
    saturated(i64::from(slot) * i64::from(per_row) / i64::from(SLOTS_PER_ROW))
}

/// The slot of the last row of a page shaped `shape`.
fn last_row_slot(shape: PageShape) -> i32 {
    (shape.row_slots - SLOTS_PER_ROW).max(0)
}

/// Where one page's box and rows are, in screen pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PageLayout {
    pub menu: MenuMetrics,
    screen_width: i32,
    /// The box the rows are written in, its borders included: its left, top, width and height.
    pub box_left: i32,
    pub box_top: i32,
    pub box_width: i32,
    pub box_height: i32,
    /// How many columns of rows it has, how wide each one's text is, and how far apart they
    /// stand.
    column_count: i32,
    column_width: i32,
    column_gap: i32,
    /// Whether its first row holds the players' names.
    player_names: bool,
    /// How far right of the box's room its first column starts, so that rows moved left by
    /// the menu's row shift stay in it.
    shifted_left: i32,
}

impl PageLayout {
    /// The box of the page with `rows` on a screen `screen_width` pixels wide, its rows' texts
    /// measured with `measure`: each value a row steps through, and its hint.
    pub fn new(rows: PageRows, menu: MenuMetrics, screen_width: i32, measure: &mut MeasureText) -> Self {
        let mut room = ColumnRoom::new(measure, menu.font);
        let page = rows.page();
        for row in rows.iter() {
            room.row(row.label(), row.every_value());
            room.row(row.label(), row.hint());
        }
        // The motif's value offset places the values of a single column, as Ikemen-GO's menus
        // have; a page with a column for each player keeps them as wide as their rows and at
        // least as narrow as the key config's least, Ikemen-GO's `keymenu.item.value.offset`,
        // so both fit across the screen.
        let column_width = match (page.columns(), menu.value_end) {
            (1, Some(end)) => end,
            (1, None) => room.widest_row.max(menu.least_column_width),
            _ => room
                .widest_row
                .max(menu.least_column_width.min(menu.font.units(KEY_CONFIG_COLUMN_UNITS))),
        };
        let shape = PageShape {
            row_slots: rows.row_slots(),
            player_names: page.shows_player_names(),
        };
        Self::laid_out(page.columns() as i32, column_width, shape, menu, screen_width)
    }

    /// The key config's box on a screen `screen_width` pixels wide, for the keyboard and the
    /// pads alike: each player's column holds a button's label beside any key's or pad input's
    /// binding, Config all, Default and Exit with their keys, and what is asked for an input on a
    /// row of its own.
    pub fn key_config(menu: MenuMetrics, screen_width: i32, measure: &mut MeasureText) -> Self {
        let mut room = ColumnRoom::new(measure, menu.font);
        let keys = KeyCode::ALL.iter().map(|&key| Some(InputSource::Key(key)));
        let pad_inputs = PadInput::ALL.iter().map(|&input| Some(InputSource::Pad(input)));
        let bindings = || keys.clone().chain(pad_inputs.clone()).chain([None]).map(binding_text);
        for item in (0..KEY_CONFIG_COLUMNS).flat_map(KeyConfigItem::column) {
            match item {
                KeyConfigItem::Button { player: 0, .. } => room.row(item.label(), bindings()),
                // Its texts are the first player's.
                KeyConfigItem::Button { .. } => {}
                _ => room.row(item.label(), item.hint()),
            }
        }
        room.row(CAPTURE_PROMPT, None::<&str>);
        let column_width = menu
            .value_end
            .unwrap_or_else(|| room.widest_row.max(menu.least_column_width));
        let shape = PageShape {
            row_slots: KEY_CONFIG_ROW_SLOTS,
            player_names: true,
        };
        Self::laid_out(KEY_CONFIG_COLUMNS as i32, column_width, shape, menu, screen_width)
    }

    /// `columns` columns of text `column_width` wide side by side, as far apart as Ikemen-GO's
    /// key menu's where the screen has room and never so close that their bars are nearer than
    /// the box's margin or their texts than the label gap, in a box that holds their bars,
    /// however far the rows are moved across, with its margin inside its borders, centred
    /// across the screen, and as tall as `shape`.
    fn laid_out(columns: i32, column_width: i32, shape: PageShape, menu: MenuMetrics, screen_width: i32) -> Self {
        let columns = columns.max(1);
        let gaps = columns - 1;
        let farthest_shift = slots_down(last_row_slot(shape), menu.row_shift);
        let sides = saturated(
            i64::from(HALVES) * (i64::from(BORDER_WIDTH) + i64::from(menu.box_margin_x))
                + i64::from(menu.reach_left)
                + i64::from(menu.reach_right)
                + i64::from(farthest_shift).abs(),
        );
        let column_gap = if gaps == 0 {
            0
        } else {
            let least = menu
                .reach_right
                .saturating_add(menu.box_margin_x)
                .saturating_add(menu.reach_left)
                .max(menu.font.label_gap());
            let room = (i64::from(screen_width) - i64::from(sides) - i64::from(columns) * i64::from(column_width))
                / i64::from(gaps);
            saturated(room).min(menu.font.units(COLUMN_GAP_UNITS)).max(least)
        };
        let box_width = saturated(
            i64::from(columns) * i64::from(column_width) + i64::from(gaps) * i64::from(column_gap) + i64::from(sides),
        );
        Self {
            menu,
            screen_width,
            box_left: saturated((i64::from(screen_width) - i64::from(box_width)) / i64::from(HALVES)),
            box_top: menu.box_top(),
            box_width,
            box_height: menu.box_height(shape),
            column_count: columns,
            column_width,
            column_gap,
            player_names: shape.player_names,
            shifted_left: farthest_shift.saturating_neg().max(0),
        }
    }

    fn box_right(&self) -> i32 {
        self.box_left.saturating_add(self.box_width)
    }

    fn box_bottom(&self) -> i32 {
        self.box_top.saturating_add(self.box_height)
    }

    /// The dark panel behind the rows: the box within its frame.
    pub fn panel(&self) -> Rectangle {
        inside(self.box_left, self.box_top, self.box_width, self.box_height)
    }

    /// The box's frame: its left, right, top and bottom lines, closed at the corners, with no
    /// line over another.
    pub fn borders(&self) -> [Rectangle; 4] {
        let (left, top, right, bottom) = (self.box_left, self.box_top, self.box_right(), self.box_bottom());
        let inner_left = left.saturating_add(BORDER_WIDTH);
        let inner_right = right.saturating_sub(BORDER_WIDTH);
        [
            rectangle(left, top, inner_left, bottom),
            rectangle(inner_right, top, right, bottom),
            rectangle(inner_left, top, inner_right, top.saturating_add(BORDER_WIDTH)),
            rectangle(inner_left, bottom.saturating_sub(BORDER_WIDTH), inner_right, bottom),
        ]
    }

    /// The top of the bar of the row drawn `slot` slots down ([`PageRows::row_slot`]): bars a
    /// row's spacing apart, the first the box's margin inside its border, and those below the
    /// players' names their gap lower.
    fn bar_top(&self, slot: i32) -> i32 {
        let below_names = if self.player_names && slot > 0 {
            self.menu.player_name_gap
        } else {
            0
        };
        let top = i64::from(self.box_top)
            + i64::from(BORDER_WIDTH)
            + i64::from(self.menu.box_margin_y)
            + i64::from(slots_down(slot, self.menu.row_spacing()))
            + i64::from(below_names);
        saturated(top)
    }

    /// How far the row drawn `slot` slots down is moved across: the menu's row shift for each
    /// row of slots above it.
    fn row_shift(&self, slot: i32) -> i32 {
        slots_down(slot, self.menu.row_shift)
    }

    /// The baseline of the row drawn `slot` slots down, its label's: its letters the bar's
    /// padding below its top.
    pub fn row_baseline(&self, slot: i32) -> i32 {
        self.bar_top(slot)
            .saturating_add(self.menu.padding_above)
            .saturating_add(self.menu.row_ink().above)
    }

    /// Where the row drawn `slot` slots down writes its texts in `column`: its label from the
    /// column's left end, its value to its right end, both moved across with the row, and the
    /// value as far down as the motif's value offset says.
    pub fn row_place(&self, slot: i32, column: ColumnPlace) -> RowPlace {
        let (baseline, shift) = (self.row_baseline(slot), self.row_shift(slot));
        RowPlace {
            label: IVec2::new(column.label_left.saturating_add(shift), baseline),
            value: IVec2::new(
                column.value_right.saturating_add(shift),
                baseline.saturating_add(self.menu.value_drop),
            ),
        }
    }

    /// Its columns of rows, from the left: the page's one, or each player's. Their rows are
    /// moved across from there as [`Self::row_place`] says.
    pub fn columns(&self) -> impl Iterator<Item = ColumnPlace> + '_ {
        (0..self.column_count).map(|column| self.column(column))
    }

    fn column(&self, column: i32) -> ColumnPlace {
        let first = i64::from(self.box_left)
            + i64::from(BORDER_WIDTH)
            + i64::from(self.menu.box_margin_x)
            + i64::from(self.menu.reach_left)
            + i64::from(self.shifted_left);
        let label_left = first + i64::from(column) * (i64::from(self.column_width) + i64::from(self.column_gap));
        ColumnPlace {
            label_left: saturated(label_left),
            value_right: saturated(label_left + i64::from(self.column_width)),
        }
    }

    /// The bar behind the row drawn `slot` slots down in `column`: its letters and their padding
    /// down, reaching past the column's text on each side, moved across with the row.
    pub fn column_bar(&self, slot: i32, column: ColumnPlace) -> Rectangle {
        let (top, shift) = (self.bar_top(slot), self.row_shift(slot));
        rectangle(
            column
                .label_left
                .saturating_add(shift)
                .saturating_sub(self.menu.reach_left),
            top,
            column
                .value_right
                .saturating_add(shift)
                .saturating_add(self.menu.reach_right),
            top.saturating_add(self.menu.bar_height()),
        )
    }

    /// Where player `player`'s name is centred over their column: its baseline, on the box's
    /// first row.
    pub fn player_name_anchor(&self, player: usize) -> IVec2 {
        IVec2::new(self.column(player as i32).middle(), self.row_baseline(0))
    }

    /// Where the screen's own title is centred, when the motif gives none: its baseline, across
    /// the screen's middle, its letters ending the title's margin above the box.
    pub fn title_anchor(&self) -> IVec2 {
        IVec2::new(
            self.screen_width / HALVES,
            self.box_top
                .saturating_sub(self.menu.title_below)
                .saturating_sub(self.menu.font.ink.below),
        )
    }

    /// The dialog box over this page, where what Load and Save say is written, each measured
    /// with `measure`: as wide as the widest with the label gap's room on each side, a line or
    /// its letters tall, whichever is more, with half a row's spacing above and below, centred
    /// over the page's box, and no wider than the screen.
    pub fn dialog(&self, measure: &mut MeasureText) -> DialogLayout {
        let font = self.menu.font;
        let widest = OptionsMessage::ALL
            .iter()
            .map(|message| measure(message.text()))
            .fold(0, i32::max);
        let halves = i64::from(HALVES);
        let width = saturated(i64::from(widest) + halves * i64::from(font.label_gap())).min(self.screen_width.max(0));
        let height = saturated(
            i64::from(font.line_height.max(font.ink.height())) + halves * i64::from(self.menu.dialog_padding()),
        );
        let centred_left = i64::from(self.box_left) + (i64::from(self.box_width) - i64::from(width)) / halves;
        let left = saturated(centred_left).clamp(0, (self.screen_width - width).max(0));
        let top = i64::from(self.box_top) + (i64::from(self.box_height) - i64::from(height)) / halves;
        DialogLayout {
            metrics: font,
            left,
            top: saturated(top),
            width,
            height,
        }
    }
}

/// Where the dialog box and its words are, in screen pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DialogLayout {
    metrics: OptionsFontMetrics,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl DialogLayout {
    fn right(&self) -> i32 {
        self.left.saturating_add(self.width)
    }

    fn bottom(&self) -> i32 {
        self.top.saturating_add(self.height)
    }

    /// The box's inside, within its outline.
    pub fn fill(&self) -> Rectangle {
        inside(self.left, self.top, self.width, self.height)
    }

    /// Its outline: left, right, top and bottom, corners included.
    pub fn outline(&self) -> [Rectangle; 4] {
        let (left, top, right, bottom) = (self.left, self.top, self.right(), self.bottom());
        [
            rectangle(left, top, left.saturating_add(BORDER_WIDTH), bottom),
            rectangle(right.saturating_sub(BORDER_WIDTH), top, right, bottom),
            rectangle(left, top, right, top.saturating_add(BORDER_WIDTH)),
            rectangle(left, bottom.saturating_sub(BORDER_WIDTH), right, bottom),
        ]
    }

    /// The baseline of its words: their ink centred in the box's height.
    pub fn baseline(&self) -> i32 {
        self.metrics.centred_baseline(self.top, self.height)
    }

    /// Where a message is centred: the box's middle.
    pub fn middle(&self) -> i32 {
        self.left.saturating_add(self.width / HALVES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::rows::{OfferedRows, OptionsPage};
    use crate::options::spacing::CursorBox;

    /// The screen heights the stock `mugen.cfg` suggests, a 16:9 screen 640 wide, and the
    /// smallest a game has.
    const SCREEN_HEIGHTS: [u32; 5] = [240, 360, 480, 720, 1080];
    /// The narrowest screen for a height: 4:3, as a 320×240 motif is drawn.
    const NARROW_WIDTH: u32 = 4;
    const NARROW_HEIGHT: u32 = 3;
    const WIDE_SCREEN_WIDTH: i32 = 1280;
    /// The stock font's width for its height, from its `Size`, 6 by 11, and the pixel between
    /// letters from its `Spacing`: wider than the average of Arial's letters.
    const STOCK_WIDTH: i32 = 6;
    const STOCK_HEIGHT: i32 = 11;
    const STOCK_LETTER_SPACING: i32 = 1;

    const MENUS: [OptionsMenu; 2] = [OptionsMenu::Pages, OptionsMenu::KeyConfig];

    /// Rows' labels, each with every text that may be written on its right.
    type RowTexts = Vec<(&'static str, Vec<String>)>;
    /// A measure of texts in a font.
    type Letters = Box<dyn FnMut(&str) -> i32>;

    /// A TrueType font's ascent and descent, in ems, as a renderer measures it.
    #[derive(Clone, Copy, Debug)]
    struct Ems {
        ascent: f32,
        descent: f32,
    }

    /// The stock options font's: Liberation Sans reaches 0.905 of an em above its baseline and
    /// 0.212 below.
    const STOCK_EMS: Ems = Ems {
        ascent: 0.905,
        descent: -0.212,
    };
    /// A tall font, whose letters reach 1.36 of its height, as Open Sans's do: the font a
    /// screenpack may give.
    const TALL_EMS: Ems = Ems {
        ascent: 1.069,
        descent: -0.293,
    };
    /// Fonts whose ink sits differently around the baseline: tall capitals with short
    /// descenders, and deep descenders.
    const OTHER_EMS: [Ems; 3] = [
        TALL_EMS,
        Ems {
            ascent: 1.0,
            descent: -0.05,
        },
        Ems {
            ascent: 0.75,
            descent: -0.45,
        },
    ];
    /// How far a font's `Offset` may move its lines, down and up, in pixels.
    const OFFSETS: [i32; 3] = [0, 3, -2];

    /// The stand-in font on a screen `screen_height` tall, moved by `offset` down.
    fn stand_in(screen_height: u32, offset: i32) -> Font {
        let mut font = crate::options_font_stand_in(screen_height);
        font.offset.y = offset;
        Font::TrueType(font)
    }

    /// The ascent and descent `ems` give a font `height` pixels tall.
    fn line_at(ems: Ems, height: u32) -> TrueTypeLineMetrics {
        TrueTypeLineMetrics {
            ascent: ems.ascent * height as f32,
            descent: ems.descent * height as f32,
        }
    }

    /// `font`'s measures as the renderer reports `ems` for it at its height.
    fn measured(font: &Font, ems: Ems) -> OptionsFontMetrics {
        let Font::TrueType(truetype) = font else {
            unreachable!("only TrueType fonts have their ascent measured")
        };
        OptionsFontMetrics::of(font, Some(line_at(ems, truetype.size.height)))
    }

    /// The stock font's measures on a screen `screen_height` tall, at its full size.
    fn stock_at(screen_height: u32) -> OptionsFontMetrics {
        measured(&stand_in(screen_height, 0), STOCK_EMS)
    }

    /// `menu`'s measures with the stock font and the default spacing on a screen
    /// `screen_height` tall, before they are fitted.
    fn unfitted(screen_height: u32, menu: OptionsMenu) -> MenuMetrics {
        MenuMetrics::new(stock_at(screen_height), &MenuSpacing::default_for(menu))
    }

    /// `font`, measured as `ems` say, or as a bitmap font stands when `None`, fitted for `menu`
    /// on a screen `screen_height` tall: the font it is written in, and the measures.
    fn fit(font: &Font, ems: Option<Ems>, menu: OptionsMenu, screen_height: u32) -> (Option<Font>, MenuMetrics) {
        let spacing = MenuSpacing::default_for(menu);
        let mut ink_at = |height: u32| ems.map(|ems| line_at(ems, height));
        fit_menu_font(font, menu, &spacing, screen_height as i32, &mut ink_at)
    }

    /// Both menus' measures, fitted.
    fn fitted_menus(font: &Font, ems: Option<Ems>, screen_height: u32) -> [MenuMetrics; 2] {
        MENUS.map(|menu| fit(font, ems, menu, screen_height).1)
    }

    /// Every font the rules are checked with on a screen `screen_height` tall, each with how
    /// the renderer measures it: the stock one, those with other ascents and descents, each
    /// moved by every offset, and the same fonts standing as bitmap fonts do, as when the
    /// renderer can't measure them.
    fn every_font_at(screen_height: u32) -> Vec<(Font, Option<Ems>)> {
        OFFSETS
            .iter()
            .flat_map(|&offset| {
                let font = stand_in(screen_height, offset);
                let ems = [Some(STOCK_EMS), None].into_iter().chain(OTHER_EMS.map(Some));
                ems.map(move |ems| (font.clone(), ems))
            })
            .collect()
    }

    fn narrow_width(screen_height: u32) -> i32 {
        (screen_height * NARROW_WIDTH / NARROW_HEIGHT) as i32
    }

    /// Each character as wide as the stock font's `Size` says for the font's height.
    fn stock_letters(metrics: OptionsFontMetrics) -> Letters {
        let width = metrics.line_height * STOCK_WIDTH / STOCK_HEIGHT + STOCK_LETTER_SPACING;
        Box::new(move |text: &str| text.chars().count() as i32 * width)
    }

    /// Each character as wide as the font is tall: the estimate, and a font far wider than the
    /// stock one.
    fn wide_letters(metrics: OptionsFontMetrics) -> Letters {
        Box::new(move |text: &str| metrics.estimated_width(text))
    }

    /// Every page, with and without the rows only some games have.
    fn every_page() -> impl Iterator<Item = PageRows> {
        [OfferedRows::EVERY, OfferedRows::default()]
            .into_iter()
            .flat_map(|offered| OptionsPage::ALL.map(|page| page.rows(offered)))
    }

    /// The rows of `page` in a game that offers them all.
    fn rows_of(page: OptionsPage) -> PageRows {
        page.rows(OfferedRows::EVERY)
    }

    /// Each of `rows` with every text that may be written on its right.
    fn page_rows(rows: PageRows) -> RowTexts {
        rows.iter()
            .map(|row| {
                let values = row.every_value().into_iter().map(|value| value.to_string());
                (row.label(), values.chain(row.hint().map(String::from)).collect())
            })
            .collect()
    }

    /// The key config's rows, with every binding and hint either column may write.
    fn key_config_rows() -> RowTexts {
        let sources = KeyCode::ALL
            .iter()
            .map(|&key| Some(InputSource::Key(key)))
            .chain(PadInput::ALL.iter().map(|&input| Some(InputSource::Pad(input))))
            .chain([None]);
        let bindings: Vec<String> = sources.map(|source| binding_text(source).to_string()).collect();
        let items = (0..KEY_CONFIG_COLUMNS).flat_map(KeyConfigItem::column);
        let rows = items.map(|item| match item {
            KeyConfigItem::Button { .. } => (item.label(), bindings.clone()),
            _ => (item.label(), item.hint().map(String::from).into_iter().collect()),
        });
        rows.chain([(CAPTURE_PROMPT, Vec::new())]).collect()
    }

    /// Each page, laid out with `pages`, and the key config, with `key_config`, on a screen
    /// `screen_width` wide, their texts measured with `letters`.
    fn every_layout(
        [pages, key_config]: [MenuMetrics; 2],
        screen_width: i32,
        letters: fn(OptionsFontMetrics) -> Letters,
    ) -> Vec<(PageLayout, RowTexts)> {
        let mut layouts: Vec<_> = every_page()
            .map(|page| {
                let layout = PageLayout::new(page, pages, screen_width, &mut letters(pages.font));
                (layout, page_rows(page))
            })
            .collect();
        let layout = PageLayout::key_config(key_config, screen_width, &mut letters(key_config.font));
        layouts.push((layout, key_config_rows()));
        layouts
    }

    /// Every slot of `layout` a row can be drawn at, which holds the whole row.
    fn row_slots(layout: &PageLayout) -> impl Iterator<Item = i32> + '_ {
        (0..).take_while(|&slot| layout.column_bar(slot, layout.column(0)).bottom as i32 <= layout.box_bottom())
    }

    fn columns_of(layout: &PageLayout) -> Vec<ColumnPlace> {
        layout.columns().collect()
    }

    /// The rows a line's ink covers when written on `baseline`: from its top to, not including,
    /// its bottom.
    fn ink_rows(metrics: OptionsFontMetrics, baseline: i32) -> (i32, i32) {
        (baseline - metrics.ink.above, baseline + metrics.ink.below)
    }

    /// Whether ink from `top` to `bottom` is inside the band from `band_top` to `band_bottom`
    /// and centred in it, an odd row left over on either side.
    fn centred_in(top: i32, bottom: i32, band_top: i32, band_bottom: i32) -> bool {
        let room_above = top - band_top;
        let room_below = band_bottom - bottom;
        room_above >= 0 && room_below >= 0 && (room_above - room_below).abs() <= 1
    }

    #[test]
    fn a_unit_is_an_eleventh_of_the_line() {
        let metrics = stock_at(720);
        assert_eq!(metrics.line_height, 33);
        assert_eq!(metrics.units(FONT_HEIGHT_UNITS), 33);
        assert_eq!(stock_at(240).units(150), 150, "Ikemen-GO's pixels at 240");
    }

    /// Every row keeps the label gap between its label and its widest value, in each column,
    /// whatever the resolution and however wide the font's letters.
    #[test]
    fn every_label_keeps_a_gap_before_its_widest_value_at_every_resolution() {
        for screen_height in SCREEN_HEIGHTS {
            let menus = fitted_menus(&stand_in(screen_height, 0), Some(STOCK_EMS), screen_height);
            for letters in [stock_letters as fn(_) -> _, wide_letters] {
                for (layout, rows) in every_layout(menus, narrow_width(screen_height), letters) {
                    let metrics = layout.menu.font;
                    let mut measure = letters(metrics);
                    for column in layout.columns() {
                        for (label, values) in &rows {
                            let label_right = column.label_left + measure(label);
                            let widest = values.iter().map(|value| measure(value)).max();
                            let value_left = widest.map_or(column.value_right, |widest| {
                                column.value_right - widest - metrics.label_gap()
                            });
                            assert!(label_right <= value_left, "{label:?} in {column:?} of {layout:?}");
                        }
                    }
                }
            }
        }
    }

    /// The rule of fitting: with the stock font and with a tall one, every page of both menus,
    /// the key config's sixteen rows included, fits a 4:3 screen of every height, its title on
    /// the screen above it and every row's letters inside their bar.
    #[test]
    fn every_page_fits_the_screen_with_the_stock_font_and_a_tall_one() {
        for screen_height in SCREEN_HEIGHTS {
            for ems in [STOCK_EMS, TALL_EMS] {
                let menus = fitted_menus(&stand_in(screen_height, 0), Some(ems), screen_height);
                let width = narrow_width(screen_height);
                for (layout, _) in every_layout(menus, width, stock_letters) {
                    let metrics = layout.menu.font;
                    assert!(layout.box_left >= 0, "{layout:?}");
                    assert!(layout.box_right() <= width, "{layout:?}");
                    assert!(
                        layout.box_bottom() <= screen_height as i32,
                        "{screen_height}: {layout:?}"
                    );
                    let (title_top, title_bottom) = ink_rows(metrics, layout.title_anchor().y);
                    assert!(title_top >= 0, "the title is on the screen");
                    assert!(title_bottom < layout.box_top, "and above the box");
                    for slot in row_slots(&layout) {
                        let (top, bottom) = ink_rows(metrics, layout.row_baseline(slot));
                        let bar = layout.column_bar(slot, layout.column(0));
                        assert!(top >= bar.top as i32 && bottom <= bar.bottom as i32, "{layout:?}");
                    }
                }
            }
        }
    }

    /// A menu that fits keeps all its room; one that doesn't gives up its margins before its
    /// rows' room, and its rows' room before its text's size.
    #[test]
    fn fitting_takes_the_margins_first_then_the_rows_then_the_text() {
        let shapes = OptionsMenu::Pages.shapes();
        let roomy = unfitted(720, OptionsMenu::Pages);
        let needed = shapes
            .iter()
            .map(|&shape| roomy.box_top() + roomy.box_height(shape) + roomy.title_above)
            .max()
            .unwrap();
        assert_eq!(roomy.fitted(needed, &shapes), roomy, "it fits already");

        let margins_only = roomy.fitted(needed - 1, &shapes);
        assert_eq!(
            margins_only.row_spacing(),
            roomy.row_spacing(),
            "the rows keep their room"
        );
        assert!(margins_only.box_top() < roomy.box_top());

        let floors = roomy.floors();
        let tight = roomy.fitted(needed / 2, &shapes);
        assert_eq!(tight, floors, "at every floor when nothing fits");
        assert!(
            tight.padding_above > 0 && tight.padding_below > 0,
            "the letters never touch the bar"
        );

        let (font, fitted) = fit(&stand_in(720, 0), Some(STOCK_EMS), OptionsMenu::Pages, 720);
        let Some(Font::TrueType(smaller)) = font else {
            panic!("the stock font is written smaller to fit sixteen rows with room");
        };
        assert!(fitted.fits(720, &shapes));
        let one_larger = smaller.size.height + 1;
        let mut larger = smaller.clone();
        larger.size.height = one_larger;
        let larger = OptionsFontMetrics::of(&Font::TrueType(larger), Some(line_at(STOCK_EMS, one_larger)));
        let at_floors = MenuMetrics::new(larger, &MenuSpacing::default_for(OptionsMenu::Pages)).fitted(720, &shapes);
        assert!(!at_floors.fits(720, &shapes), "the largest size that fits");
    }

    /// A font taller than the screen has room for is written smaller until its pages fit, even
    /// while the renderer can't say how far its letters reach.
    #[test]
    fn a_font_too_tall_is_written_smaller_until_its_pages_fit() {
        let Font::TrueType(stock) = stand_in(240, 0) else {
            unreachable!("the stand-in is a TrueType font")
        };
        let mut tall = stock.clone();
        tall.size.height = 40;
        for ems in [None, Some(TALL_EMS)] {
            let (written, metrics) = fit(&Font::TrueType(tall.clone()), ems, OptionsMenu::KeyConfig, 240);
            let Some(Font::TrueType(written)) = written else {
                panic!("written smaller")
            };
            assert!(written.size.height < tall.size.height);
            assert!(metrics.fits(240, &OptionsMenu::KeyConfig.shapes()));
        }
    }

    /// Follows Ikemen-GO: where its rows fit, the main page's column is its 150 units and the
    /// box is centred; the bar reaches past the text and the box past the bar, as our spacing
    /// says.
    #[test]
    fn the_main_page_is_ikemen_gos_menu_where_its_rows_fit() {
        let menu = unfitted(720, OptionsMenu::Pages);
        let layout = PageLayout::new(
            rows_of(OptionsPage::Main),
            menu,
            WIDE_SCREEN_WIDTH,
            &mut stock_letters(menu.font),
        );
        let [column] = columns_of(&layout).try_into().unwrap();
        assert_eq!(column.value_right - column.label_left, 450, "150 units of 3 pixels");
        let bar = layout.column_bar(0, column);
        assert_eq!(
            (bar.left, bar.right),
            (column.label_left as f32 - 24.0, column.value_right as f32 + 24.0)
        );
        let panel = layout.panel();
        assert_eq!(
            (bar.left - panel.left, panel.right - bar.right),
            (18.0, 18.0),
            "the box's margin"
        );
        assert_eq!(layout.box_left, (WIDE_SCREEN_WIDTH - layout.box_width) / 2, "centred");
    }

    #[test]
    fn a_wider_font_widens_the_box_to_its_widest_row() {
        let menu = unfitted(720, OptionsMenu::Pages);
        let measure = &mut wide_letters(menu.font);
        let layout = PageLayout::new(rows_of(OptionsPage::Team), menu, WIDE_SCREEN_WIDTH, measure);
        let widest = page_rows(rows_of(OptionsPage::Team))
            .iter()
            .map(|(label, values)| {
                let value = values.iter().map(|value| measure(value)).max();
                measure(label) + value.map_or(0, |value| menu.font.label_gap() + value)
            })
            .max()
            .unwrap();
        let [column] = columns_of(&layout).try_into().unwrap();
        assert_eq!(column.value_right - column.label_left, widest);
        assert!(widest > menu.least_column_width);
        assert_eq!(layout.box_left, (WIDE_SCREEN_WIDTH - layout.box_width) / 2, "centred");
    }

    /// Each player's column is as wide as the other, and the columns and their bars stay apart:
    /// Ikemen-GO's 38 units where the screen has room, closer where it hasn't, never so close
    /// that the bars are nearer than the box's margin.
    #[test]
    fn the_players_columns_stand_apart() {
        let menu = unfitted(720, OptionsMenu::KeyConfig);
        let measure = &mut stock_letters(menu.font);
        let distance = |layout: &PageLayout| {
            let [first, second] = columns_of(layout).try_into().unwrap();
            assert_eq!(
                first.value_right - first.label_left,
                second.value_right - second.label_left
            );
            let (first_bar, second_bar) = (layout.column_bar(0, first), layout.column_bar(0, second));
            assert!(
                second_bar.left - first_bar.right >= menu.box_margin_x as f32,
                "{first_bar:?} near {second_bar:?}"
            );
            second.label_left - first.value_right
        };
        let roomy = PageLayout::key_config(menu, WIDE_SCREEN_WIDTH, measure);
        assert_eq!(distance(&roomy), menu.font.units(COLUMN_GAP_UNITS));
        let pages = unfitted(720, OptionsMenu::Pages);
        let input = PageLayout::new(rows_of(OptionsPage::Input), pages, WIDE_SCREEN_WIDTH, measure);
        assert_eq!(distance(&input), menu.font.units(COLUMN_GAP_UNITS));
        let cramped = PageLayout::key_config(menu, roomy.box_width - 1, measure);
        assert!(distance(&cramped) < distance(&roomy));
        let squeezed = PageLayout::key_config(menu, 0, measure);
        assert_eq!(
            distance(&squeezed),
            menu.reach_right + menu.box_margin_x + menu.reach_left
        );
    }

    #[test]
    fn the_players_names_are_centred_over_their_columns() {
        let menu = unfitted(720, OptionsMenu::Pages);
        let layout = PageLayout::new(
            rows_of(OptionsPage::Input),
            menu,
            WIDE_SCREEN_WIDTH,
            &mut stock_letters(menu.font),
        );
        for (player, column) in layout.columns().enumerate() {
            let anchor = layout.player_name_anchor(player);
            assert_eq!(anchor.x, (column.label_left + column.value_right) / 2);
            assert_eq!(anchor.y, layout.row_baseline(0));
        }
    }

    #[test]
    fn the_panel_sits_within_a_closed_frame_whose_lines_dont_overlap() {
        let menu = unfitted(240, OptionsMenu::Pages);
        let layout = PageLayout::new(rows_of(OptionsPage::Team), menu, 320, &mut stock_letters(menu.font));
        let (left, top) = (layout.box_left, layout.box_top);
        let (right, bottom) = (left + layout.box_width, top + layout.box_height);
        assert_eq!(layout.panel(), rectangle(left + 1, top + 1, right - 1, bottom - 1));
        assert_eq!(
            layout.borders(),
            [
                rectangle(left, top, left + 1, bottom),
                rectangle(right - 1, top, right, bottom),
                rectangle(left + 1, top, right - 1, top + 1),
                rectangle(left + 1, bottom - 1, right - 1, bottom),
            ]
        );
    }

    /// Our own rule: the dialog holds each message with the label gap's room on each side, a
    /// line or its ink tall, whichever is more, with half a row's spacing above and below,
    /// centred over the page's box, and its words' ink centred in it.
    #[test]
    fn the_dialog_holds_each_message_centred_over_the_page() {
        for screen_height in SCREEN_HEIGHTS {
            let [menu, _] = fitted_menus(&stand_in(screen_height, 0), Some(STOCK_EMS), screen_height);
            let metrics = menu.font;
            let width = narrow_width(screen_height);
            for page in every_page() {
                let measure = &mut wide_letters(metrics);
                let layout = PageLayout::new(page, menu, width, measure);
                let dialog = layout.dialog(measure);
                assert!(dialog.left >= 0 && dialog.left + dialog.width <= width, "{dialog:?}");
                let widest = OptionsMessage::ALL.iter().map(|message| measure(message.text())).max();
                let room = dialog.width - 2 * metrics.label_gap();
                assert!(widest.unwrap() <= room || dialog.width == width, "{page:?}");
                let line = metrics.line_height.max(metrics.ink.height());
                assert_eq!(dialog.height, line + 2 * menu.dialog_padding());
                let page_middle = layout.box_left + layout.box_width / 2;
                assert!(
                    (dialog.middle() - page_middle).abs() <= 1 || dialog.left == 0,
                    "{page:?}: centred across"
                );
                let page_centre = layout.box_top + layout.box_height / 2;
                assert!(
                    (dialog.top + dialog.height / 2 - page_centre).abs() <= 1,
                    "{page:?}: and down"
                );
                let (top, bottom) = ink_rows(metrics, dialog.baseline());
                assert!(
                    centred_in(top, bottom, dialog.top, dialog.top + dialog.height),
                    "{page:?}"
                );
            }
        }
    }

    /// The rule the bar keeps for any font: each row's ink, from the font's ascent above the
    /// baseline to its descent below, inside its bar with room above and below, centred, on
    /// every page and at every resolution, whatever the font's ascent, descent and offset.
    #[test]
    fn every_rows_ink_is_centred_in_its_bar_with_room_whatever_the_font() {
        for screen_height in SCREEN_HEIGHTS {
            for (font, ems) in every_font_at(screen_height) {
                let menus = fitted_menus(&font, ems, screen_height);
                for (layout, _) in every_layout(menus, narrow_width(screen_height), stock_letters) {
                    let metrics = layout.menu.font;
                    for slot in row_slots(&layout) {
                        let (top, bottom) = ink_rows(metrics, layout.row_baseline(slot));
                        for column in layout.columns() {
                            let bar = layout.column_bar(slot, column);
                            let (bar_top, bar_bottom) = (bar.top as i32, bar.bottom as i32);
                            assert!(
                                centred_in(top, bottom, bar_top, bar_bottom),
                                "slot {slot}: ink {top}..{bottom} in {bar:?}, {metrics:?}"
                            );
                            assert!(top > bar_top && bottom < bar_bottom, "room around the letters");
                        }
                    }
                }
            }
        }
    }

    /// The players' names keep their ink clear of the first row's bar, the bars stay apart and
    /// inside the panel with its margin, and the title's ink is above the box with room.
    #[test]
    fn the_names_bars_and_title_keep_their_room_whatever_the_font() {
        for screen_height in SCREEN_HEIGHTS {
            for (font, ems) in every_font_at(screen_height) {
                let menus = fitted_menus(&font, ems, screen_height);
                for (layout, _) in every_layout(menus, narrow_width(screen_height), stock_letters) {
                    let (menu, panel) = (layout.menu, layout.panel());
                    for (player, column) in layout.columns().enumerate() {
                        if layout.player_names {
                            let (_, name_bottom) = ink_rows(menu.font, layout.player_name_anchor(player).y);
                            assert!(
                                name_bottom < layout.column_bar(SLOTS_PER_ROW, column).top as i32,
                                "{menu:?}"
                            );
                        }
                        for slot in row_slots(&layout) {
                            let bar = layout.column_bar(slot, column);
                            assert!(bar.top > panel.top && bar.bottom < panel.bottom, "{bar:?} {panel:?}");
                            assert!(bar.left > panel.left && bar.right < panel.right, "{bar:?} {panel:?}");
                            let next = layout.column_bar(slot + SLOTS_PER_ROW, column);
                            assert!(bar.bottom <= next.top, "{bar:?} meets {next:?}");
                        }
                    }
                    let (title_top, title_bottom) = ink_rows(menu.font, layout.title_anchor().y);
                    assert!(title_top >= 0 && title_bottom < layout.box_top, "{menu:?}");
                }
            }
        }
    }

    /// With room to spare, our spacing leaves room everywhere: the bar's padding is 3 units
    /// above and below the letters, the bars 2 apart, the box's margin 6 across and 4 down,
    /// the names 4 more apart, and the title 6 from the top and from the box.
    #[test]
    fn with_room_to_spare_the_defaults_leave_room_everywhere() {
        let menu = unfitted(720, OptionsMenu::KeyConfig);
        assert_eq!((menu.padding_above, menu.padding_below, menu.row_gap), (9, 9, 6));
        assert_eq!((menu.box_margin_x, menu.box_margin_y), (18, 12));
        assert_eq!((menu.reach_left, menu.reach_right), (24, 24));
        assert_eq!(menu.player_name_gap, 12);
        assert_eq!((menu.title_above, menu.title_below), (18, 18));
    }

    /// Ikemen-GO's keys mean here what they mean there, for the stock font on a 240-line
    /// screen, a unit a pixel: rows 14 apart, and a bar whose corners are pixels of it, from 10
    /// above the baseline to 3 below, and from 5 left of the label to 4 past the value offset:
    /// 160 by 14.
    #[test]
    fn ikemen_gos_keys_space_the_rows_and_the_bar() {
        let spacing = MenuSpacing {
            item_spacing: Some(IVec2::new(0, 14)),
            cursor_box: Some(CursorBox {
                left: -5,
                top: -10,
                right: 154,
                bottom: 3,
            }),
            ..MenuSpacing::default_for(OptionsMenu::Pages)
        };
        let font = stock_at(240);
        let menu = MenuMetrics::new(font, &spacing);
        assert_eq!(menu.row_spacing(), 14);
        assert_eq!(menu.bar_height(), 14);
        assert_eq!((menu.reach_left, menu.reach_right), (5, 5));
        assert_eq!(menu.padding_above + font.ink.above, 10);
        assert_eq!(menu.padding_below + font.ink.below, 4);
        let placed = MenuMetrics::new(
            font,
            &MenuSpacing {
                value_offset: Some(IVec2::new(150, 0)),
                ..spacing
            },
        );
        let layout = PageLayout::new(rows_of(OptionsPage::Team), placed, 320, &mut stock_letters(font));
        let column = layout.column(0);
        assert_eq!(
            column.value_right - column.label_left,
            150,
            "the values end at the offset"
        );
        let bar = layout.column_bar(0, column);
        assert_eq!(bar.right - bar.left, 160.0);
        let tight = MenuSpacing {
            item_spacing: Some(IVec2::new(0, font.ink.height() + 1)),
            cursor_box: None,
            ..spacing
        };
        let squeezed = MenuMetrics::new(font, &tight);
        assert_eq!(squeezed.row_spacing(), font.ink.height() + 1, "the padding gives way");
        assert_eq!(squeezed.row_gap, 0);
        let names = MenuMetrics::new(
            font,
            &MenuSpacing {
                player_name_spacing: Some(20),
                ..spacing
            },
        );
        assert_eq!(names.player_name_gap, 20 - 14);
    }

    /// Ikemen-GO's `item.spacing` x moves each row, and its bar, that far across from the one
    /// above; the box holds every row, moved right or left.
    #[test]
    fn the_item_spacings_x_moves_each_row_across() {
        let font = stock_at(240);
        let straight = MenuMetrics::new(font, &MenuSpacing::default_for(OptionsMenu::Pages));
        for shift in [3, -3] {
            let spacing = MenuSpacing {
                item_spacing: Some(IVec2::new(shift, straight.row_spacing())),
                ..MenuSpacing::default_for(OptionsMenu::Pages)
            };
            let menu = MenuMetrics::new(font, &spacing);
            let layout = PageLayout::new(
                rows_of(OptionsPage::Main),
                menu,
                WIDE_SCREEN_WIDTH,
                &mut stock_letters(font),
            );
            let column = layout.column(0);
            let panel = layout.panel();
            for slot in row_slots(&layout) {
                let place = layout.row_place(slot, column);
                assert_eq!(place.label.x, column.label_left + slot * shift / SLOTS_PER_ROW);
                assert_eq!(place.value.x, column.value_right + slot * shift / SLOTS_PER_ROW);
                let bar = layout.column_bar(slot, column);
                assert_eq!(bar.left as i32, place.label.x - menu.reach_left);
                assert!(
                    bar.left > panel.left && bar.right < panel.right,
                    "{shift}: {bar:?} in {panel:?}"
                );
            }
        }
    }

    /// Ikemen-GO's `item.value.offset` writes a single column's values with their right end
    /// that far from the label and that far down, whatever the rows measure; the bar holds the
    /// lower letters too. The input page's two columns stay as wide as their rows.
    #[test]
    fn the_value_offset_places_the_values() {
        let font = stock_at(720);
        let spacing = MenuSpacing {
            value_offset: Some(IVec2::new(160, 2)),
            ..MenuSpacing::default_for(OptionsMenu::Pages)
        };
        let menu = MenuMetrics::new(font, &spacing);
        let layout = PageLayout::new(
            rows_of(OptionsPage::Team),
            menu,
            WIDE_SCREEN_WIDTH,
            &mut wide_letters(font),
        );
        let column = layout.column(0);
        assert_eq!(column.value_right - column.label_left, font.units(160));
        let place = layout.row_place(0, column);
        assert_eq!(place.value.y - place.label.y, font.units(2));
        let bar = layout.column_bar(0, column);
        let (_, value_bottom) = ink_rows(font, place.value.y);
        let (label_top, _) = ink_rows(font, place.label.y);
        assert!(
            label_top > bar.top as i32 && value_bottom < bar.bottom as i32,
            "{bar:?}"
        );
        let input = PageLayout::new(
            rows_of(OptionsPage::Input),
            menu,
            WIDE_SCREEN_WIDTH,
            &mut wide_letters(font),
        );
        let measured = PageLayout::new(
            rows_of(OptionsPage::Input),
            MenuMetrics::new(font, &MenuSpacing::default_for(OptionsMenu::Pages)),
            WIDE_SCREEN_WIDTH,
            &mut wide_letters(font),
        );
        assert_eq!(input.column_width, measured.column_width);
    }

    /// A bitmap font has one size: on a screen too small for its pages it gives up its room
    /// altogether, and then is drawn scaled down, until every page fits.
    #[test]
    fn a_bitmap_font_gives_up_its_room_then_is_drawn_smaller() {
        let shapes = OptionsMenu::KeyConfig.shapes();
        let spacing = MenuSpacing::default_for(OptionsMenu::KeyConfig);
        let frame = |height| FontFrame {
            height,
            line_spacing: 0,
            offset: 0,
        };
        let at_floors = MenuMetrics::new(frame(12).measures(None, FULL_SCALE), &spacing).fitted(240, &shapes);
        assert!(!at_floors.fits(240, &shapes), "twelve pixels don't fit at the floors");
        let roomless = fit_bitmap(frame(12), OptionsMenu::KeyConfig, &spacing, 240);
        assert!(roomless.fits(240, &shapes));
        assert_eq!(roomless.text_scale, FULL_SCALE, "giving the room up is enough");
        let scaled = fit_bitmap(frame(20), OptionsMenu::KeyConfig, &spacing, 240);
        assert!(scaled.fits(240, &shapes));
        assert!(scaled.text_scale < FULL_SCALE);
        let one_larger = (scaled.text_scale * 20.0).round() as u32 + 1;
        let larger = MenuMetrics::drawn_at(
            frame(20).measures(None, one_larger as f32 / 20.0),
            &spacing,
            one_larger as f32 / 20.0,
        )
        .fitted_fully(240, &shapes);
        assert!(!larger.fits(240, &shapes), "the largest scale that fits");
    }

    /// Nothing a motif or a font can give overflows: distances and sizes at the ends of their
    /// range lay a page out without a panic.
    #[test]
    fn extreme_distances_and_sizes_never_overflow() {
        let extreme = MenuSpacing {
            item_spacing: Some(IVec2::new(i32::MIN, i32::MAX)),
            cursor_box: Some(CursorBox {
                left: i32::MIN,
                top: i32::MIN,
                right: i32::MAX,
                bottom: i32::MAX,
            }),
            value_offset: Some(IVec2::new(i32::MAX, i32::MIN)),
            least_value_offset: i32::MAX,
            box_margins: IVec2::new(i32::MAX, i32::MAX),
            player_name_spacing: Some(i32::MAX),
            title_margins: IVec2::new(i32::MAX, i32::MAX),
        };
        let Font::TrueType(mut huge) = stand_in(240, i32::MAX) else {
            unreachable!("the stand-in is a TrueType font")
        };
        huge.size.height = u32::MAX;
        huge.spacing.y = i32::MAX;
        let fonts = [Font::TrueType(huge), stand_in(240, i32::MIN)];
        for font in &fonts {
            for menu in MENUS {
                let mut ink_at = |height: u32| Some(line_at(TALL_EMS, height));
                for spacing in [extreme, MenuSpacing::default_for(menu)] {
                    let (_, metrics) = fit_menu_font(font, menu, &spacing, i32::MAX, &mut ink_at);
                    let (_, small) = fit_menu_font(font, menu, &spacing, 0, &mut ink_at);
                    for metrics in [metrics, small] {
                        let layouts = [
                            PageLayout::new(
                                rows_of(OptionsPage::Input),
                                metrics,
                                i32::MAX,
                                &mut wide_letters(metrics.font),
                            ),
                            PageLayout::key_config(metrics, i32::MIN, &mut wide_letters(metrics.font)),
                        ];
                        for layout in layouts {
                            let column = layout.column(1);
                            let _ = (layout.row_place(i32::MAX, column), layout.column_bar(i32::MAX, column));
                            let _ = (layout.panel(), layout.borders(), layout.title_anchor());
                            let dialog = layout.dialog(&mut wide_letters(metrics.font));
                            let _ = (dialog.fill(), dialog.outline(), dialog.baseline(), dialog.middle());
                        }
                    }
                }
            }
        }
        let frame = FontFrame {
            height: u32::MAX,
            line_spacing: i32::MAX,
            offset: i32::MIN,
        };
        let _ = fit_bitmap(frame, OptionsMenu::KeyConfig, &extreme, 240);
    }

    /// A TrueType font measured stands by its ascent and descent; one the renderer can't
    /// measure, as a bitmap font: its height above the point it is written at but a row, which
    /// is below it. Its offset moves both.
    #[test]
    fn the_ink_follows_the_fonts_ascent_descent_and_offset() {
        let font = stand_in(720, 0);
        let stock = measured(&font, STOCK_EMS);
        assert_eq!(
            stock.ink,
            TextInk { above: 30, below: 7 },
            "0.905 and 0.212 of 33 pixels"
        );
        let unmeasured = OptionsFontMetrics::of(&font, None);
        assert_eq!(unmeasured.ink, TextInk { above: 32, below: 1 });
        let moved = measured(&stand_in(720, 3), STOCK_EMS);
        assert_eq!(moved.ink, TextInk { above: 27, below: 10 }, "3 pixels down");
        assert_eq!(
            moved.line_height, stock.line_height,
            "the offset leaves the rows' spacing"
        );
    }
}
