//! [`OnlineTextsView`]: what an online screen or the overlay over an online fight writes, from
//! the game's plain [`OnlineView`]: a heading, lines of text, the room code's six digits and a
//! list of items, over a dark panel.
//!
//! The heading, the items and the room code are written in the title menu's fonts, so they look
//! like part of the motif: the heading and the selected item or digit in the active item's font,
//! the rest in the item's. A motif that lacks one of the two writes them in the other, and one
//! that lacks both in the bundled font. A box like the title's box cursor, still, marks the
//! selected item and the digit being changed. Those rows are the title menu's spacing apart.
//!
//! The lines, what a page says, are written as the title's information box writes its text
//! (`information_text_font`): a plain font with every letter a sentence needs, which reads better
//! than a menu's stylised one at length, in whole output pixels, bigger on a bigger screen, its rows its
//! own line height apart. A line too wide for the panel is wrapped at its spaces, or anywhere in a
//! word too wide on its own, by that font's measures. A line that is only a room code is no
//! sentence: it is written large, in the active item's font.
//!
//! Rows come closer only when they wouldn't fit the screen's height, and the block of rows is
//! centred on the screen.
//!
//! The view's texts change only when the screen does: a frame compares what it shows with what
//! was written, and lays anything out again only when they differ, or while a text waits for a
//! face its font needs.

use std::ops::Range;
use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_fonts::{Font as MugenFont, FontSelection, RightAlignedShift, TextAlignment, Tint, FULL_INTENSITY};
use mugen_geometry::{CoordinateSpace, Rectangle};
use mugen_screens::{BoxCursor, MenuDefinition, TitleScreenDefinition};
use mugen_sprites::{Blending, Color as SpriteColor};
use retro_mugen_game::online::{OnlineView, ROOM_CODE_DIGITS};

use crate::images::{blend_mode, engine_color, ScreenImages};
use crate::views::built_in_text::built_in_fonts;
use crate::views::draw_layer::DrawLayer;
use crate::views::information_text_font::information_text_font;
use crate::views::options_view::create_rectangle;
use crate::views::text::{font_named, screen_pixel_shift, MotifFonts, TextLine};

/// The panel behind the texts, subtracted from what is behind it, so a busy title background or
/// a fight shows through it dark enough for the texts to read.
const PANEL_DIMMING: SpriteColor = SpriteColor::new(0xA0, 0xA0, 0xA0);
/// The box behind the selected item and the digit being changed, added to what is behind it: a
/// still glow.
const CURSOR_GLOW: SpriteColor = SpriteColor::new(0x40, 0x40, 0x40);
/// How far the panel stays from the screen's left and right edges on an online screen, as a
/// share of the screen's width. The overlay's band goes from edge to edge.
const SCREEN_MARGIN_SHARE: f32 = 1.0 / 16.0;
/// How far the panel stays from the screen's top and bottom, as a share of its height.
const VERTICAL_MARGIN_SHARE: f32 = 1.0 / 24.0;
/// The room around the texts inside the panel, and around a selected item inside its box, as a
/// share of the title menu's spacing: half a row.
const PADDING_SHARE: f32 = 0.5;
/// The digits of a room code are this many widths of a `0` apart.
const DIGIT_PITCH_IN_DIGITS: f32 = 2.0;
/// What each digit is written from: digit `n` is the letter at `n`.
const DIGIT_LETTERS: &str = "0123456789";
/// The widest letter of a digit: the one a room code's digits are spaced by.
const WIDE_DIGIT: &str = "0";
/// The highest digit.
const HIGHEST_DIGIT: u8 = 9;

/// Where the panel goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PanelPlacement {
    /// An online screen: the panel inside the screen's margins, its full height.
    Screen,
    /// The overlay over a fight: a band from edge to edge, as tall as its texts.
    Band,
}

/// What the texts are written with: the title's menu and information box, the motif's fonts,
/// and where the motif is drawn.
#[derive(Clone, Copy)]
pub(crate) struct OnlineTextsSource<'a> {
    pub(crate) title: &'a TitleScreenDefinition,
    pub(crate) fonts: &'a MotifFonts,
    /// `font/f-6x9.def`, when the content has it: what the information box falls back to.
    pub(crate) medium: Option<&'a Arc<MugenFont>>,
    pub(crate) space: CoordinateSpace,
}

/// The lines are written at a whole number of output pixels per font pixel, as the information
/// box writes at one: one for every this many rows the motif is shown on, rounded, and never
/// under one. It is the default game height, on which the box's text reads at its own size; on
/// a screen 720 rows tall the lines are written twice as big as the box's.
const OUTPUT_ROWS_PER_LINE_SCALE: f32 = 480.0;
const SMALLEST_LINE_SCALE: f32 = 1.0;

/// What each row of the block is, top to bottom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RowKind {
    Heading,
    /// An empty row between parts.
    Gap,
    /// A row of a line, in the lines' font.
    Line,
    /// A line that is only a room code, in the active item's font.
    RoomCode,
    Digits,
    Item,
}

/// Where the texts' two fonts are in their own font table: the item's, and the active item's.
const NORMAL_SLOT: usize = 0;
const ACTIVE_SLOT: usize = 1;
/// The bundled font's colour for the selected item and the heading when the motif has neither
/// title font: a pale yellow, beside the white of the rest.
const HALF_INTENSITY: u16 = FULL_INTENSITY / 2;
const BUILT_IN_ACTIVE_TINT: Tint = Tint {
    red: FULL_INTENSITY,
    green: FULL_INTENSITY,
    blue: HALF_INTENSITY,
};

/// The texts' own font table, and how each of the two is chosen from it, centred: the title's
/// item font and active item font, each standing in for the other when the motif lacks it, and
/// the bundled font for both when it lacks both.
pub(crate) fn readable_fonts(
    menu: &MenuDefinition,
    motif_fonts: &MotifFonts,
    motif_width: u32,
) -> (MotifFonts, [FontSelection; 2]) {
    let in_motif = |selection: FontSelection| font_named(motif_fonts, selection).map(|font| (font.clone(), selection));
    let normal = in_motif(menu.item_font);
    let active = in_motif(menu.active_item_font);
    let built_in = |tint: Tint| {
        let font = built_in_fonts(motif_width)[0].clone();
        let selection = FontSelection {
            font: 0,
            bank: 0,
            alignment: TextAlignment::Center,
            tint,
        };
        font.map(|font| (font, selection))
    };
    let chosen = [
        normal
            .clone()
            .or_else(|| active.clone())
            .or_else(|| built_in(Tint::NONE)),
        active.or(normal).or_else(|| built_in(BUILT_IN_ACTIVE_TINT)),
    ];
    let mut fonts: MotifFonts = Default::default();
    let mut selections = [FontSelection::default(); 2];
    for (slot, choice) in [NORMAL_SLOT, ACTIVE_SLOT].into_iter().zip(chosen) {
        let Some((font, selection)) = choice else {
            continue;
        };
        fonts[slot] = Some(font);
        selections[slot] = FontSelection {
            font: slot as i32,
            alignment: TextAlignment::Center,
            ..selection
        };
    }
    (fonts, selections)
}

/// A text in the item's font and in the active item's, one of which shows.
struct ChosenText {
    lines: [TextLine; 2],
}

impl ChosenText {
    fn new(fonts: [FontSelection; 2], scale: Vec2, right_aligned_shift: RightAlignedShift) -> Self {
        Self {
            lines: fonts.map(|font| TextLine::new(font, Vec2::ZERO, scale, right_aligned_shift)),
        }
    }

    fn waiting(&self) -> bool {
        self.lines.iter().any(TextLine::waiting)
    }

    /// Moves both fonts' texts to `position`, in output pixels.
    fn move_to(&mut self, renderer: &mut Renderer, position: Vec2) -> anyhow::Result<()> {
        for line in &mut self.lines {
            line.move_to(renderer, position)?;
        }
        Ok(())
    }

    /// Writes `text` in both fonts, showing the active one when `chosen`.
    fn write(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        text: &str,
        chosen: bool,
    ) -> anyhow::Result<()> {
        for (index, line) in self.lines.iter_mut().enumerate() {
            line.set_text(renderer, images, layer, fonts, text)?;
            line.set_visible(renderer, chosen == (index == ACTIVE_SLOT))?;
        }
        Ok(())
    }

    fn hide(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        for line in &mut self.lines {
            line.set_visible(renderer, false)?;
        }
        Ok(())
    }

    /// How wide the text shown is, in output pixels.
    fn width(&self) -> f32 {
        self.lines[ACTIVE_SLOT].width()
    }
}

/// One row a line of the view is wrapped into: which line, and the part of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct WrappedRow {
    pub(crate) line: usize,
    pub(crate) text: Range<usize>,
}

/// The rows of `text` (line `line` of a view) no wider than `room` as `measure` measures them,
/// added to `rows`: broken after the last space that fits, or, in a word too wide for a row on
/// its own, after its last letter that fits. Every row holds a letter at least, and an empty
/// line is one empty row. The spaces a row breaks at are written in neither row.
pub(crate) fn wrap_line(
    line: usize,
    text: &str,
    room: f32,
    measure: &mut impl FnMut(&str) -> anyhow::Result<f32>,
    rows: &mut Vec<WrappedRow>,
) -> anyhow::Result<()> {
    let mut start = 0;
    loop {
        let rest = &text[start..];
        if measure(rest)? <= room {
            rows.push(WrappedRow {
                line,
                text: start..text.len(),
            });
            return Ok(());
        }
        let mut end = None;
        for (index, letter) in rest.char_indices() {
            if letter == ' ' && index > 0 {
                if measure(rest[..index].trim_end())? > room {
                    break;
                }
                end = Some(index);
            }
        }
        let end = match end {
            Some(end) => end,
            None => longest_fitting_prefix(rest, room, measure)?,
        };
        let row = &rest[..end];
        rows.push(WrappedRow {
            line,
            text: start..start + row.trim_end().len(),
        });
        let after = &rest[end..];
        start += end + (after.len() - after.trim_start().len());
        if start >= text.len() {
            return Ok(());
        }
    }
}

/// How many bytes of `text` its longest start no wider than `room` holds: one letter at least.
fn longest_fitting_prefix(
    text: &str,
    room: f32,
    measure: &mut impl FnMut(&str) -> anyhow::Result<f32>,
) -> anyhow::Result<usize> {
    let mut fitting = text.chars().next().map_or(text.len(), char::len_utf8);
    for (index, letter) in text.char_indices().skip(1) {
        let end = index + letter.len_utf8();
        if measure(&text[..end])? > room {
            break;
        }
        fitting = end;
    }
    Ok(fitting)
}

/// An online screen's or the overlay's texts, panel and cursor boxes, on one layer.
pub(crate) struct OnlineTextsView {
    layer: DrawLayer,
    placement: PanelPlacement,
    space: CoordinateSpace,
    /// The title menu's spacing, in motif pixels: the most rows are apart.
    spacing: f32,
    /// Where the box behind a selected item reaches above and below its text's baseline, in
    /// motif pixels: the title's box cursor's top and bottom.
    cursor: BoxCursor,
    panel: ItemId,
    item_cursor: ItemId,
    digit_cursor: ItemId,
    heading: TextLine,
    /// Measures in the item's font: a digit, to space the code's.
    measurer: TextLine,
    /// The lines' font table and selection, as the information box chooses them, centred.
    line_fonts: MotifFonts,
    line_font: FontSelection,
    /// Output pixels per font pixel of the lines.
    line_scale: f32,
    /// From one row of a line to the next, in motif pixels.
    line_advance: f32,
    /// Measures lines to wrap them, in their font.
    line_measurer: TextLine,
    line_rows: Vec<TextLine>,
    /// The lines that are only a room code.
    code_rows: Vec<ChosenText>,
    item_rows: Vec<ChosenText>,
    digits: [ChosenText; ROOM_CODE_DIGITS],
    item_fonts: [FontSelection; 2],
    /// The two fonts `item_fonts` choose, in slots of their own.
    fonts: MotifFonts,
    /// The rows the lines were last wrapped into.
    wrapped: Vec<WrappedRow>,
    /// What each row of the block was last, top to bottom.
    layout: Vec<RowKind>,
    /// What was written last, to write again only when it changes.
    shown: Option<OnlineView>,
}

impl OnlineTextsView {
    /// Makes the panel and the cursor boxes on `layer`, hidden. The texts are made as they are
    /// first written, over them.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: LayerId,
        placement: PanelPlacement,
        source: OnlineTextsSource,
    ) -> anyhow::Result<Self> {
        let mut layer = DrawLayer::from_layer(layer);
        let panel = create_rectangle(
            renderer,
            images,
            &mut layer,
            Rectangle::default(),
            engine_color(PANEL_DIMMING),
            blend_mode(Blending::Subtract),
        )?;
        let mut cursor_box = |renderer: &mut Renderer, layer: &mut DrawLayer| {
            create_rectangle(
                renderer,
                images,
                layer,
                Rectangle::default(),
                engine_color(CURSOR_GLOW),
                blend_mode(Blending::ADD),
            )
        };
        let item_cursor = cursor_box(renderer, &mut layer)?;
        let digit_cursor = cursor_box(renderer, &mut layer)?;
        let menu = &source.title.menu;
        let (fonts, item_fonts) = readable_fonts(menu, source.fonts, source.space.local.width);
        let scale = Vec2::splat(source.space.scale);
        let shift = screen_pixel_shift(&source.space);
        let (line_fonts, line_font) = information_text_font(source.title, source.fonts, source.medium);
        let line_font = FontSelection {
            alignment: TextAlignment::Center,
            ..line_font
        };
        let line_scale = (source.space.size().y / OUTPUT_ROWS_PER_LINE_SCALE)
            .round()
            .max(SMALLEST_LINE_SCALE);
        let line_height = font_named(&line_fonts, line_font).map_or(0.0, |font| font.line_height());
        let line_advance = line_height * line_scale / source.space.scale;
        Ok(Self {
            layer,
            placement,
            space: source.space,
            spacing: menu.spacing.max(1) as f32,
            cursor: menu.box_cursor.unwrap_or(BoxCursor::DEFAULT),
            panel,
            item_cursor,
            digit_cursor,
            heading: TextLine::new(item_fonts[ACTIVE_SLOT], Vec2::ZERO, scale, shift),
            measurer: TextLine::new(item_fonts[NORMAL_SLOT], Vec2::ZERO, scale, shift),
            line_measurer: TextLine::new(line_font, Vec2::ZERO, Vec2::splat(line_scale), shift),
            line_fonts,
            line_font,
            line_scale,
            line_advance,
            line_rows: Vec::new(),
            code_rows: Vec::new(),
            item_rows: Vec::new(),
            digits: std::array::from_fn(|_| ChosenText::new(item_fonts, scale, shift)),
            item_fonts,
            fonts,
            wrapped: Vec::new(),
            layout: Vec::new(),
            shown: None,
        })
    }

    /// Writes `view` when it isn't what was written last, or when a text waits for a face.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view: &OnlineView,
    ) -> anyhow::Result<()> {
        if self.shown.as_ref() == Some(view) && !self.waiting() {
            return Ok(());
        }
        self.write(renderer, images, view)?;
        match &mut self.shown {
            Some(shown) => shown.clone_from(view),
            None => self.shown = Some(view.clone()),
        }
        Ok(())
    }

    fn waiting(&self) -> bool {
        self.heading.waiting()
            || self.line_rows.iter().any(TextLine::waiting)
            || self.code_rows.iter().any(ChosenText::waiting)
            || self.item_rows.iter().any(ChosenText::waiting)
            || self.digits.iter().any(ChosenText::waiting)
    }

    fn write(&mut self, renderer: &mut Renderer, images: &mut ScreenImages, view: &OnlineView) -> anyhow::Result<()> {
        let fonts = &self.fonts;
        let line_fonts = &self.line_fonts;
        let (space, cursor) = (self.space, self.cursor);
        let local = space.local.as_vec2();
        let padding = self.spacing * PADDING_SHARE;
        let side_margin = match self.placement {
            PanelPlacement::Screen => local.x * SCREEN_MARGIN_SHARE,
            PanelPlacement::Band => 0.0,
        };
        let vertical_margin = local.y * VERTICAL_MARGIN_SHARE;
        // The room in motif pixels, and in the lines' font pixels.
        let room = local.x - 2.0 * (side_margin.max(padding) + padding);
        let line_room = room * space.scale / self.line_scale;
        self.wrapped.clear();
        let line_measurer = &mut self.line_measurer;
        let mut measure_line = |text: &str| line_measurer.measure(renderer, images, line_fonts, text);
        for (index, line) in view.lines.iter().enumerate() {
            if is_room_code(line) {
                self.wrapped.push(WrappedRow {
                    line: index,
                    text: 0..line.len(),
                });
                continue;
            }
            wrap_line(index, line, line_room, &mut measure_line, &mut self.wrapped)?;
        }
        let digit_pitch = self.measurer.measure(renderer, images, fonts, WIDE_DIGIT)? * DIGIT_PITCH_IN_DIGITS;

        // The heading, the lines, the digits and the items, with a gap between parts.
        self.layout.clear();
        self.layout.push(RowKind::Heading);
        if !self.wrapped.is_empty() {
            self.layout.push(RowKind::Gap);
            for row in &self.wrapped {
                let text = &view.lines[row.line][row.text.clone()];
                self.layout.push(if is_room_code(text) {
                    RowKind::RoomCode
                } else {
                    RowKind::Line
                });
            }
        }
        if view.code_entry.is_some() {
            self.layout.extend([RowKind::Gap, RowKind::Digits]);
        }
        if !view.items.is_empty() {
            self.layout.push(RowKind::Gap);
            self.layout.extend(view.items.iter().map(|_| RowKind::Item));
        }
        let (spacing, line_advance) = (self.spacing, self.line_advance);
        let height_of = |kind: RowKind| match kind {
            RowKind::Line => line_advance,
            RowKind::Heading | RowKind::Gap | RowKind::RoomCode | RowKind::Digits | RowKind::Item => spacing,
        };
        // Two rows of the lines are their font's line apart; a row in a menu font is a menu row
        // from the rows beside it, so its large letters don't crowd the lines' small ones.
        let advance_between = |above: RowKind, below: RowKind| height_of(above).max(height_of(below));
        // From the top of the first row's box to the bottom of the last one's, with the padding.
        let row_reach = (cursor.bottom_right.y - cursor.top_left.y) as f32;
        let room_for_rows = local.y - 2.0 * (vertical_margin + padding) - row_reach;
        let advances: f32 = self
            .layout
            .windows(2)
            .map(|pair| advance_between(pair[0], pair[1]))
            .sum();
        let closer = match advances > room_for_rows && advances > 0.0 {
            true => room_for_rows / advances,
            false => 1.0,
        };
        let block_height = advances * closer + row_reach;
        let block_top = (local.y - block_height) / 2.0;
        let middle = local.x / 2.0;
        let to_output = |x: f32, y: f32| space.to_output(Vec2::new(x, y));

        let panel = match self.placement {
            PanelPlacement::Screen => Rectangle::new(
                side_margin,
                vertical_margin,
                local.x - side_margin,
                local.y - vertical_margin,
            ),
            PanelPlacement::Band => {
                Rectangle::new(0.0, block_top - padding, local.x, block_top + block_height + padding)
            }
        };
        place_box(renderer, space, self.panel, Some(panel))?;

        let item_scale = Vec2::splat(space.scale);
        let shift = screen_pixel_shift(&space);
        let line_scale = Vec2::splat(self.line_scale);
        let codes = self.layout.iter().filter(|kind| **kind == RowKind::RoomCode).count();
        let lines = self.wrapped.len() - codes;
        while self.line_rows.len() < lines {
            self.line_rows
                .push(TextLine::new(self.line_font, Vec2::ZERO, line_scale, shift));
        }
        while self.code_rows.len() < codes {
            self.code_rows.push(ChosenText::new(self.item_fonts, item_scale, shift));
        }
        while self.item_rows.len() < view.items.len() {
            self.item_rows.push(ChosenText::new(self.item_fonts, item_scale, shift));
        }

        let layer = &mut self.layer;
        let (mut wrapped_used, mut lines_used, mut codes_used, mut items_used) = (0, 0, 0, 0);
        let mut digit_box = None;
        let mut item_box = None;
        let mut baseline = block_top - cursor.top_left.y as f32;
        for (index, &kind) in self.layout.iter().enumerate() {
            if index > 0 {
                baseline += advance_between(self.layout[index - 1], kind) * closer;
            }
            let position = to_output(middle, baseline);
            match kind {
                RowKind::Heading => {
                    self.heading.move_to(renderer, position)?;
                    self.heading.set_text(renderer, images, layer, fonts, view.heading)?;
                    self.heading.set_visible(renderer, true)?;
                }
                RowKind::Gap => {}
                RowKind::Line | RowKind::RoomCode => {
                    let wrapped = &self.wrapped[wrapped_used];
                    wrapped_used += 1;
                    let text = &view.lines[wrapped.line][wrapped.text.clone()];
                    if kind == RowKind::Line {
                        let row = &mut self.line_rows[lines_used];
                        lines_used += 1;
                        row.move_to(renderer, position)?;
                        row.set_text(renderer, images, layer, line_fonts, text)?;
                        row.set_visible(renderer, true)?;
                    } else {
                        let row = &mut self.code_rows[codes_used];
                        codes_used += 1;
                        row.move_to(renderer, position)?;
                        row.write(renderer, images, layer, fonts, text, true)?;
                    }
                }
                RowKind::Digits => {
                    let Some(entry) = view.code_entry else {
                        continue;
                    };
                    for (digit_index, digit) in self.digits.iter_mut().enumerate() {
                        let value = usize::from(entry.digits[digit_index].min(HIGHEST_DIGIT));
                        let letter = &DIGIT_LETTERS[value..value + 1];
                        let offset = digit_index as f32 - (ROOM_CODE_DIGITS as f32 - 1.0) / 2.0;
                        let x = middle + offset * digit_pitch;
                        let active = digit_index == entry.active_digit;
                        digit.move_to(renderer, to_output(x, baseline))?;
                        digit.write(renderer, images, layer, fonts, letter, active)?;
                        if active {
                            digit_box = Some(cursor_box(cursor, x, baseline, digit_pitch / 2.0));
                        }
                    }
                }
                RowKind::Item => {
                    let row = &mut self.item_rows[items_used];
                    let selected = view.selected_item == Some(items_used);
                    row.move_to(renderer, position)?;
                    row.write(renderer, images, layer, fonts, view.items[items_used], selected)?;
                    if selected {
                        let half_width = row.width() / space.scale / 2.0 + padding;
                        item_box = Some(cursor_box(cursor, middle, baseline, half_width));
                    }
                    items_used += 1;
                }
            }
        }
        for row in &mut self.line_rows[lines_used..] {
            row.set_visible(renderer, false)?;
        }
        for row in self.code_rows[codes_used..]
            .iter_mut()
            .chain(&mut self.item_rows[items_used..])
        {
            row.hide(renderer)?;
        }
        if view.code_entry.is_none() {
            for digit in &mut self.digits {
                digit.hide(renderer)?;
            }
        }
        place_box(renderer, space, self.digit_cursor, digit_box)?;
        place_box(renderer, space, self.item_cursor, item_box)
    }
}

/// Whether `text` is a room code, shown among the lines of the screen that gives it: digits
/// only. It stands out, large, in the active item's font, and isn't wrapped.
fn is_room_code(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The box behind a text centred at `x` whose baseline is at `baseline`, `half_width` to each
/// side, in motif pixels: as tall as the title's box cursor.
fn cursor_box(cursor: BoxCursor, x: f32, baseline: f32, half_width: f32) -> Rectangle {
    Rectangle::new(
        x - half_width,
        baseline + cursor.top_left.y as f32,
        x + half_width,
        baseline + cursor.bottom_right.y as f32,
    )
}

/// Puts `item` over `rectangle`, in motif pixels, or hides it.
fn place_box(
    renderer: &mut Renderer,
    space: CoordinateSpace,
    item: ItemId,
    rectangle: Option<Rectangle>,
) -> anyhow::Result<()> {
    let mutation = match rectangle {
        Some(rectangle) => {
            let output = rectangle.scaled(Vec2::splat(space.scale)).translated(space.offset);
            SpriteMutation::new()
                .position(output.position())
                .scale(output.size())
                .visible(true)
        }
        None => SpriteMutation::new().visible(false),
    };
    renderer.update_sprite(item, mutation)?;
    Ok(())
}
