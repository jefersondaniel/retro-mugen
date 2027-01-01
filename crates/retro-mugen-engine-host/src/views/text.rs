//! [`TextMaker`], [`WrittenText`] and [`TextLine`]: text as engine text items, one per line.
//!
//! `mugen_fonts` places each line: alignment, the font's offset, the room between lines. The
//! engine then writes the line from there, left to right, with the font's glyphs. Each line is
//! an item of its own because each line is aligned on its own.
//!
//! A text can face the other way, horizontally, vertically or both, as an element's `facing` and
//! `vfacing` say. It is then written as Ikemen-GO writes a text whose scale is signed. A bitmap
//! font's text writes with the font packed with its glyphs mirrored (`font_pages.rs`), on the same
//! items: its lines are aligned as they are unflipped, the pen moving left to right, the font's
//! offset across taken the other way when it faces left, and upside down its lines go up from
//! where it is written ([`facing_bitmap_line`]). A TrueType font's line is drawn as one picture,
//! mirrored as a whole about where the text is written ([`mirrored_truetype_line`]). Text that
//! doesn't face the other way is written as it always was.
//!
//! A flipped line moves once, as a whole, by what its maker says a flipped text moves
//! ([`TextLine::shifted_when_flipped`]): a fight screen's text by one of its pixels, any other text
//! not at all. Glyphs are drawn where they are placed, indexed or true-colour alike, with no
//! shift of a fraction of a pixel. Follows Ikemen-GO.
//!
//! A bitmap text that turns, as an element's `angle`, `xangle` and `yangle` turn it, turns as one
//! piece about its origin: where its first line starts unaligned, the font's offset included, at
//! the top of its letters. Follows Ikemen-GO. The engine's text items can't turn, so such a text is
//! written a letter at a time (`turned_letters.rs`), only to draw that one turned line: each
//! glyph's sprite is placed where the unturned line puts it, then turned with the line. A
//! TrueType text has no glyph sprites, and is written unturned on its line items.

use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_animations::Flip;
use mugen_fonts::TAB_SPACE_COUNT;
use mugen_fonts::{
    pen_advance, place_bitmap_lines, place_truetype_line, wrap_text_into, write_bitmap_line_text, BitmapLineMeasure,
    Font as MugenFont, FontFile, FontSelection, GlyphCodes, GlyphSet, LineMeasure, PrefixLineMeasure,
    RightAlignedShift, TextAlignment, TextWrap, Tint, FULL_INTENSITY,
};
use mugen_geometry::CoordinateSpace;
use mugen_screens::FONT_COUNT;

use crate::images::{BitmapGlyphKinds, ScreenFont, ScreenImages};
use crate::views::draw_layer::DrawLayer;
use crate::views::turned_letters::{LaidOutLetters, LetterStyle, LetterTurn, PlacedLetter, TurnedLetters};

/// The fonts of a motif (or a storyboard, or a fight screen), by their `fontN` number.
pub(crate) type MotifFonts = [Option<Arc<MugenFont>>; FONT_COUNT];

/// How many units wide Ikemen-GO's text space is across a motif whose screen is 4:3 or narrower:
/// a wrapping text's room and its lines are counted in whole units of it (see
/// [`text_units_per_output_pixel`]).
const TEXT_SPACE_WIDTH: f32 = 320.0;
/// The shape of the part of a wider motif that the text space spans: 4 across, 3 down.
const TEXT_SPACE_SHAPE_ACROSS: u64 = 4;
const TEXT_SPACE_SHAPE_DOWN: u64 = 3;
/// The most bytes the lines made ready for a text take together. Our own bound: a text that can
/// wrap before any letter takes a line for each, every one with room for the whole text, so its
/// lines grow with the square of its length. This is enough for one of 128 letters.
pub(crate) const MOST_PREPARED_BYTES: usize = 64 * 1024;
/// A centred text's room is its nearer side's, twice: as far on either side of it.
const CENTRED_TEXT_SIDES: f32 = 2.0;

/// A wrapping text's room counted in whole output pixels: for a box of the engine's own, laid
/// out in output pixels rather than a motif's.
pub(crate) const WHOLE_OUTPUT_PIXELS: f32 = 1.0;

/// What a text is prepared with: any letter of one byte, which every font writes as it is.
const PREPARED_FILLER: char = '0';
/// A line placed only to find where a turned text's first line starts: any one-line text, as a
/// line aligned left starts where it is written, whatever it says.
const ORIGIN_LINE: &str = "0";

/// The most a TrueType text's tint channel can be: the 8-bit maximum.
const TRUETYPE_CHANNEL_LIMIT: u16 = u8::MAX as u16;

/// How far right a right-aligned text of the fight screen moves: not at all. Follows Ikemen-GO,
/// which writes the fight screen's texts where their width puts them.
pub(crate) const FIGHT_SCREEN_SHIFT: RightAlignedShift = RightAlignedShift::NONE;

/// How far right a right-aligned text the host writes at the output's own pixels moves, in its own
/// boxes and menus: one output pixel, as a motif's text drawn at the output's size does. Our own
/// rule, for screens Ikemen-GO doesn't have.
pub(crate) const OUTPUT_PIXEL_SHIFT: RightAlignedShift = RightAlignedShift::new(1.0);

/// How far right a right-aligned text of a screen drawn in `space` moves, so it ends on its
/// anchor's column: one of the screen's pixels, whatever the text's own scale. Follows Ikemen-GO,
/// which moves a motif's right-aligned texts so.
pub(crate) fn screen_pixel_shift(space: &CoordinateSpace) -> RightAlignedShift {
    RightAlignedShift::new(space.scale)
}

/// How every line of a text is written: what doesn't change from line to line.
#[derive(Clone)]
struct LineStyle {
    font: Font,
    font_size: u32,
    scale: Vec2,
    color: Color,
    /// The colour bank of a bitmap font.
    palette: Option<Palette>,
    options: TextOptions,
}

/// One line of a text, as the engine writes it.
struct EngineLine {
    text: String,
    position: Vec2,
    style: LineStyle,
}

impl EngineLine {
    fn init(&self, layer: LayerId, depth: i32, visible: bool) -> TextInit {
        let style = &self.style;
        let init = TextInit::new(style.font, layer)
            .text(self.text.clone())
            .font_size_px(style.font_size)
            .position(self.position)
            .scale(style.scale)
            .color(style.color)
            .options(style.options)
            .z(depth)
            .visible(visible);
        match &style.palette {
            Some(palette) => init.palette(palette.clone()),
            None => init,
        }
    }
}

/// A text laid out for the engine: its lines, and how wide its widest is. A text that changes
/// keeps it, so laying out its next text reuses the lines and their strings, and a timer that
/// counts down allocates nothing once its lines have the room.
#[derive(Default)]
struct LaidOutText {
    /// The first [`count`](Self::count) are this layout's; those after keep their room.
    lines: Vec<EngineLine>,
    count: usize,
    /// In output pixels.
    width: f32,
    /// The same in font pixels, unscaled.
    font_width: f32,
    /// A text whose letters turn: its letters, in place of lines, kept for their room. Only
    /// such a text has them, so others keep no room for them.
    letters: Option<Box<LaidOutLetters>>,
    /// Whether it waits for a face its font needs (`ScreenFonts::truetype_writing`): it is laid
    /// out as no lines until then, and laid out again once the face is here.
    waiting: bool,
}

impl LaidOutText {
    fn clear(&mut self) {
        self.count = 0;
        self.width = 0.0;
        self.font_width = 0.0;
        self.waiting = false;
        if let Some(laid_out) = &mut self.letters {
            laid_out.letters.clear();
        }
    }

    fn push(&mut self, text: &str, position: Vec2, style: &LineStyle) {
        self.push_written(position, style, |written| {
            written.clear();
            written.push_str(text);
        });
    }

    /// Adds a line whose text `write` writes into the line's kept string, so a line written
    /// again allocates nothing once it has the room.
    fn push_written(&mut self, position: Vec2, style: &LineStyle, write: impl FnOnce(&mut String)) {
        match self.lines.get_mut(self.count) {
            Some(line) => {
                write(&mut line.text);
                line.position = position;
                line.style.clone_from(style);
            }
            None => {
                let mut text = String::new();
                write(&mut text);
                self.lines.push(EngineLine {
                    text,
                    position,
                    style: style.clone(),
                });
            }
        }
        self.count += 1;
    }

    fn lines(&self) -> &[EngineLine] {
        &self.lines[..self.count]
    }
}

/// How a text is written: with what, how big, and which way it faces.
#[derive(Clone, PartialEq, Debug)]
struct TextLook {
    selection: FontSelection,
    /// Output pixels to a font pixel.
    scale: Vec2,
    /// How far right it moves when right-aligned.
    right_aligned_shift: RightAlignedShift,
    flip: Flip,
    /// How far, in output pixels, the text moves along each axis it is flipped on.
    flip_pixel: f32,
    /// How it turns, when it does: kept apart, as few texts turn.
    turn: Option<Box<LetterTurn>>,
    /// Whether its text never changes once written: see [`TextLine::written_once`].
    written_once: bool,
}

impl TextLook {
    fn new(selection: FontSelection, scale: Vec2, right_aligned_shift: RightAlignedShift) -> Self {
        Self {
            selection,
            scale,
            right_aligned_shift,
            flip: Flip::default(),
            flip_pixel: 0.0,
            turn: None,
            written_once: false,
        }
    }

    /// How far a flipped text moves, on each axis it is flipped on.
    fn flip_shift(&self) -> Vec2 {
        let moved = |flipped: bool| if flipped { self.flip_pixel } else { 0.0 };
        Vec2::new(moved(self.flip.horizontal), moved(self.flip.vertical))
    }
}

/// What multiplies a scale to mirror along each axis `flip` flips.
fn mirroring(flip: Flip) -> Vec2 {
    let sign = |flipped: bool| if flipped { -1.0 } else { 1.0 };
    Vec2::new(sign(flip.horizontal), sign(flip.vertical))
}

/// Lays out `text` written as `look` says at `position` (output pixels; `y` the baseline of the
/// first line), into `laid_out`. Nothing when the selection names no font this screen has.
fn lay_out(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    fonts: &MotifFonts,
    look: &TextLook,
    text: &str,
    position: Vec2,
    laid_out: &mut LaidOutText,
) -> anyhow::Result<()> {
    laid_out.clear();
    let (selection, scale, flip) = (look.selection, look.scale, look.flip);
    let Some(font) = font_named(fonts, selection) else {
        return Ok(());
    };
    // A flipped text moves once, as a whole, on each axis it is flipped on: what it turns about
    // too.
    let position = position + look.flip_shift();
    if let (Some(turn), MugenFont::Bitmap(bitmap)) = (look.turn.as_deref(), font.as_ref()) {
        return lay_out_letters(renderer, images, font, bitmap, look, *turn, text, position, laid_out);
    }
    let screen_fonts = images.fonts();
    let letters = match look.written_once {
        true => GlyphCodes::of_text(text),
        false => GlyphCodes::ALL,
    };
    match (
        font.as_ref(),
        screen_fonts.facing(renderer, font, flip, selection.bank, letters)?,
    ) {
        (
            MugenFont::Bitmap(bitmap),
            &ScreenFont::Bitmap {
                font: engine_font,
                kinds,
                native_height,
            },
        ) => {
            // Indexed glyphs are drawn through the bank, sampled nearest; true-colour glyphs
            // through no bank, premultiplied and sampled linearly as a true-colour sprite is.
            // A font of both kinds writes each line as one item too, so the line's glyphs are
            // drawn left to right, each over the one before it, whatever their kinds.
            let bank = match kinds {
                BitmapGlyphKinds::Indexed | BitmapGlyphKinds::Both => Some(screen_fonts.bank(bitmap, selection.bank)?),
                BitmapGlyphKinds::TrueColor => None,
            };
            let filter = match kinds {
                BitmapGlyphKinds::Indexed => TextureFilter::Nearest,
                BitmapGlyphKinds::TrueColor | BitmapGlyphKinds::Both => TextureFilter::Linear,
            };
            let style = LineStyle {
                font: engine_font,
                font_size: native_height,
                scale,
                color: bitmap_tint(selection.tint),
                palette: bank,
                // At the game's size or larger, glyphs land where they are placed, between output
                // pixels too, as sprites do. Drawn smaller (a libretro frame on a small screen, a
                // phone screen, window or browser canvas smaller than the game), each glyph snaps
                // to the drawing's pixel grid, so nearest sampling keeps the same texels of every
                // copy of a letter. The filter is for true-colour pages: the
                // engine samples indexed ones nearest.
                options: TextOptions::default().snap(TextSnap::WhenMinified).filter(filter),
            };
            let lines = place_bitmap_lines(
                bitmap,
                text,
                position,
                selection.alignment,
                scale,
                look.right_aligned_shift,
            );
            for line in lines {
                let at = facing_bitmap_line(line.position, position, bitmap, scale, flip);
                laid_out.push_written(at, &style, |written| write_bitmap_line_text(line.text, written));
            }
            laid_out.font_width = text
                .split('\n')
                .map(|line| mugen_fonts::measure_line(bitmap, line))
                .fold(0.0, f32::max);
            laid_out.width = laid_out.font_width * scale.x;
        }
        (MugenFont::TrueType(truetype), &ScreenFont::TrueType { .. } | &ScreenFont::Waiting) => {
            // The font that draws this text's letters: made again with the Japanese face behind
            // it when the text needs that face, or none while the face is on its way.
            let Some(font) = images.fonts().truetype_writing(renderer, font, truetype, text)? else {
                laid_out.waiting = true;
                return Ok(());
            };
            // Opened at its size in output pixels, so letters are drawn at the size they show
            // at, and stretched by what rounding the size leaves.
            let height = truetype.size.height.max(1) as f32;
            let font_size = (height * scale.y).round().max(1.0) as u32;
            let item_scale = scale * height / font_size as f32;
            let ascent = renderer
                .font_metrics(font, font_size)?
                .map_or(font_size as f32, |metrics| metrics.ascent)
                * item_scale.y;
            let style = LineStyle {
                font,
                font_size,
                // Mirrored as a whole: see `mirrored_truetype_line` for where it goes.
                scale: item_scale * mirroring(flip),
                color: truetype_tint(selection.tint),
                palette: None,
                options: TextOptions::default(),
            };
            for (index, line) in text.split('\n').enumerate() {
                if line.is_empty() {
                    continue;
                }
                let measured = renderer.measure_text(font, font_size, line)?.map_or(0.0, |size| size.x);
                // Back in font pixels, unscaled: mirroring or flattening it can't lose the width.
                laid_out.font_width = laid_out.font_width.max(measured * height / font_size as f32);
                let width = measured * item_scale.x;
                let placed = place_truetype_line(
                    truetype,
                    index,
                    width,
                    ascent,
                    position,
                    selection.alignment,
                    scale,
                    look.right_aligned_shift,
                );
                let anchor = Vec2::new(
                    position.x + right_aligned_pixels(selection.alignment, look.right_aligned_shift),
                    position.y,
                );
                let placed = mirrored_truetype_line(placed, anchor, flip);
                laid_out.push(line, placed, &style);
            }
            // Signed, as a bitmap font's is: a mirrored text measures leftwards.
            laid_out.width = laid_out.font_width * scale.x;
        }
        // A font the engine couldn't make writes nothing.
        _ => {}
    }
    Ok(())
}

/// How far right of where its width puts it a line aligned as `alignment` says moves: `shift`
/// for a right-aligned line, nothing for any other.
fn right_aligned_pixels(alignment: TextAlignment, shift: RightAlignedShift) -> f32 {
    match alignment {
        TextAlignment::Right => shift.pixels,
        TextAlignment::Left | TextAlignment::Center => 0.0,
    }
}

/// Where a bitmap line goes, placed at `placed` as [`place_bitmap_lines`] places it unflipped for
/// a text written at `anchor` with `font` at `scale`, when the text faces as `flip` says.
///
/// Follows Ikemen-GO, which writes such a text with its scale signed. Facing left, the line is
/// aligned as it is unflipped, its pen moving left to right, but the font's offset across is
/// taken the other way from where it is written. Upside down, everything that places a line down
/// is taken the other way: its glyphs' hang from its bottom row and the room between lines, so
/// its lines go up from where the text is written. Each glyph is then mirrored about its corner
/// (`font_pages.rs`).
fn facing_bitmap_line(placed: Vec2, anchor: Vec2, font: &FontFile, scale: Vec2, flip: Flip) -> Vec2 {
    let x = if flip.horizontal {
        placed.x - 2.0 * font.offset.x as f32 * scale.x
    } else {
        placed.x
    };
    let y = if flip.vertical {
        2.0 * anchor.y - placed.y
    } else {
        placed.y
    };
    Vec2::new(x, y)
}

/// Where a glyph's axis goes, written at `pen` with its axis `axis` pixels in from its corner at
/// `scale`, the text facing as `flip` says: at the pen, or, along each axis the text is flipped
/// on, twice its axis back from it, where the glyph mirrored about its corner puts it
/// (`font_pages.rs`). Follows Ikemen-GO.
fn facing_glyph_axis(pen: Vec2, axis: Vec2, scale: Vec2, flip: Flip) -> Vec2 {
    let back = |flipped: bool| if flipped { 2.0 } else { 0.0 };
    pen - axis * scale * Vec2::new(back(flip.horizontal), back(flip.vertical))
}

/// Where the corner of a TrueType line's picture goes, the line placed unmirrored with its corner
/// at `placed` for a text written at `anchor`, once the picture is mirrored as `flip` says: the
/// picture is drawn from its corner the other way along each mirrored axis.
///
/// Follows Ikemen-GO, which writes a TrueType text facing the other way from where it is written
/// with its scale, offset, alignment and the room between its lines signed: each line is mirrored
/// about the text's anchor, across, the place a right-aligned line moves to included, and down,
/// so its lines go up from it.
fn mirrored_truetype_line(placed: Vec2, anchor: Vec2, flip: Flip) -> Vec2 {
    let mirrored = |flipped: bool, at: f32, about: f32| if flipped { 2.0 * about - at } else { at };
    Vec2::new(
        mirrored(flip.horizontal, placed.x, anchor.x),
        mirrored(flip.vertical, placed.y, anchor.y),
    )
}

/// Lays out `text` as [`lay_out`] does, written with `bitmap` (`font`'s) as `look` says, a letter
/// at a time, the whole text turning as `turn` says about [`turn_origin`].
#[allow(clippy::too_many_arguments)]
fn lay_out_letters(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    font: &Arc<MugenFont>,
    bitmap: &FontFile,
    look: &TextLook,
    turn: LetterTurn,
    text: &str,
    position: Vec2,
    laid_out: &mut LaidOutText,
) -> anyhow::Result<()> {
    let (selection, scale, flip) = (look.selection, look.scale, look.flip);
    let style = LetterStyle {
        turn,
        flip,
        scale,
        tint: bitmap_tint(selection.tint),
        origin: turn_origin(bitmap, position, scale, flip),
    };
    let laid_out_letters = laid_out.letters.get_or_insert_with(|| {
        Box::new(LaidOutLetters {
            letters: Vec::new(),
            style,
        })
    });
    laid_out_letters.style = style;
    laid_out_letters.letters.clear();
    let lines = place_bitmap_lines(
        bitmap,
        text,
        position,
        selection.alignment,
        scale,
        look.right_aligned_shift,
    );
    for line in lines {
        // Each letter's axis where the unturned line puts it: the pen moves left to right past
        // each glyph and the font's spacing, in output pixels kept as floats so no rounding adds
        // up along the line, and a mirrored glyph's axis goes back from it. Follows Ikemen-GO.
        let mut pen = facing_bitmap_line(line.position, position, bitmap, scale, flip);
        for character in line.text.chars() {
            if !moves_pen_only(character) {
                if let Some(texture) = images.letter(renderer, font, selection.bank, character)? {
                    // The glyph is mirrored about its own axis.
                    let pen = facing_glyph_axis(pen, texture.axis, scale, flip);
                    laid_out_letters.letters.push(PlacedLetter { texture, pen });
                }
            }
            pen.x += pen_advance(bitmap, selection.bank, character) * scale.x;
        }
    }
    laid_out.font_width = text
        .split('\n')
        .map(|line| mugen_fonts::measure_line(bitmap, line))
        .fold(0.0, f32::max);
    laid_out.width = laid_out.font_width * scale.x;
    Ok(())
}

/// What a bitmap text written at `position` and facing as `flip` says turns about, in output
/// pixels: where its first line starts written from there unaligned, the font's offset included,
/// at the top of its letters, as [`facing_bitmap_line`] places it. Follows Ikemen-GO, which turns
/// a text about where it is written, moved by its font's offset at its signed scale.
fn turn_origin(bitmap: &FontFile, position: Vec2, scale: Vec2, flip: Flip) -> Vec2 {
    place_bitmap_lines(
        bitmap,
        ORIGIN_LINE,
        position,
        TextAlignment::Left,
        scale,
        RightAlignedShift::NONE,
    )
    .next()
    .map_or(position, |line| {
        facing_bitmap_line(line.position, position, bitmap, scale, flip)
    })
}

/// Whether `character` only moves a bitmap line's pen and is never drawn: a space or a tab.
/// Follows Ikemen-GO: a carriage return is a letter as any other, drawn with the font's glyph for
/// it when the font has one, as a line of engine text items draws it.
fn moves_pen_only(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

/// Makes the sprite of every glyph the bank `selection` chooses draws `font` with, for a text
/// whose letters turn: what writing any text later needs, made while its screen prepares.
fn make_letters(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    font: &Arc<MugenFont>,
    selection: FontSelection,
) -> anyhow::Result<()> {
    if let MugenFont::Bitmap(bitmap) = font.as_ref() {
        for (character, _) in bitmap
            .drawn_glyphs(selection.bank)
            .into_iter()
            .flat_map(GlyphSet::glyphs)
            .filter(|(character, _)| !moves_pen_only(*character))
        {
            images.letter(renderer, font, selection.bank, character)?;
        }
    }
    Ok(())
}

/// The font a selection names, when this screen has it.
pub(crate) fn font_named(fonts: &MotifFonts, selection: FontSelection) -> Option<&Arc<MugenFont>> {
    usize::try_from(selection.font)
        .ok()
        .and_then(|index| fonts.get(index))
        .and_then(Option::as_ref)
}

/// A bitmap font's tint, which multiplies its colours.
fn bitmap_tint(tint: Tint) -> Color {
    let channel = |value: u16| value as f32 / FULL_INTENSITY as f32;
    Color::rgb(channel(tint.red), channel(tint.green), channel(tint.blue))
}

/// A TrueType font's tint, the colour its letters are written in, each channel at most 255.
fn truetype_tint(tint: Tint) -> Color {
    let channel = |value: u16| value.min(TRUETYPE_CHANNEL_LIMIT) as f32 / TRUETYPE_CHANNEL_LIMIT as f32;
    Color::rgb(channel(tint.red), channel(tint.green), channel(tint.blue))
}

/// A line's item, where it is, and how big.
struct WrittenLine {
    item: ItemId,
    position: Vec2,
    /// Output pixels to a font pixel.
    scale: Vec2,
    /// The font it writes with: a TrueType font made again with the Japanese face behind it
    /// writes with the new one from its next text.
    font: Font,
}

/// The items of a written text, one per line it writes. A text that writes fewer lines than it
/// did keeps the items it no longer needs, hidden, for when it writes more again: a wrapped text
/// whose room changes back and forth makes no items once it has had its most lines.
#[derive(Default)]
pub(crate) struct WrittenText {
    lines: Vec<WrittenLine>,
    /// How many of `lines` it writes now; the rest are hidden.
    written: usize,
    /// What every line is clipped to, the lines a rewrite makes included.
    clip: Option<ItemClip>,
    /// The letters of a text whose letters turn, which writes no lines. Only such a text has
    /// them.
    letters: Option<Box<TurnedLetters>>,
}

impl WrittenText {
    pub(crate) fn set_visible(&self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        for line in &self.lines[..self.written] {
            renderer.update_text(line.item, TextMutation::new().visible(visible))?;
        }
        match &self.letters {
            Some(letters) => letters.set_visible(renderer, visible),
            None => Ok(()),
        }
    }

    pub(crate) fn set_clip(&mut self, renderer: &mut Renderer, clip: ItemClip) -> anyhow::Result<()> {
        self.clip = Some(clip);
        for line in &self.lines {
            renderer.update_text(line.item, TextMutation::new().clip(clip))?;
        }
        match &mut self.letters {
            Some(letters) => letters.set_clip(renderer, clip),
            None => Ok(()),
        }
    }

    /// Moves every line it writes by `shift`, in output pixels, its turned letters shown when
    /// `visible`.
    pub(crate) fn move_by(&mut self, renderer: &mut Renderer, shift: Vec2, visible: bool) -> anyhow::Result<()> {
        for line in &mut self.lines[..self.written] {
            line.position += shift;
            renderer.update_text(line.item, TextMutation::new().position(line.position))?;
        }
        match &mut self.letters {
            Some(letters) => letters.move_by(renderer, shift, visible),
            None => Ok(()),
        }
    }

    /// Writes `laid_out` with the items it has, hiding those it doesn't need and making more
    /// when it has too few. New items go on top of `layer`.
    fn rewrite(
        &mut self,
        renderer: &mut Renderer,
        layer: &mut DrawLayer,
        laid_out: &LaidOutText,
        visible: bool,
    ) -> anyhow::Result<()> {
        let lines = laid_out.lines();
        for unneeded in self.lines.iter().take(self.written).skip(lines.len()) {
            renderer.update_text(unneeded.item, TextMutation::new().visible(false))?;
        }
        let was_written = self.written;
        self.written = lines.len();
        for (index, line) in lines.iter().enumerate() {
            match self.lines.get_mut(index) {
                // A text's size, colour and bank never change: only what it says, where and how
                // big, as a counter pulses, and its font when the font is made again with a face
                // behind it. The engine copies the text into the item's own string.
                Some(written) => {
                    if written.font != line.style.font {
                        renderer.update_text(written.item, TextMutation::new().font(line.style.font))?;
                        written.font = line.style.font;
                    }
                    renderer.set_text(written.item, &line.text)?;
                    if written.position != line.position {
                        renderer.update_text(written.item, TextMutation::new().position(line.position))?;
                        written.position = line.position;
                    }
                    if written.scale != line.style.scale {
                        renderer.update_text(written.item, TextMutation::new().scale(line.style.scale))?;
                        written.scale = line.style.scale;
                    }
                    if index >= was_written {
                        renderer.update_text(written.item, TextMutation::new().visible(visible))?;
                    }
                }
                None => {
                    let item = renderer.create_text(line.init(layer.id, layer.next_depth(), visible))?;
                    if let Some(clip) = self.clip {
                        renderer.update_text(item, TextMutation::new().clip(clip))?;
                    }
                    self.lines.push(WrittenLine {
                        item,
                        position: line.position,
                        scale: line.style.scale,
                        font: line.style.font,
                    });
                }
            }
        }
        let Some(laid_out) = &laid_out.letters else {
            return Ok(());
        };
        let clip = self.clip;
        let letters = self
            .letters
            .get_or_insert_with(|| Box::new(TurnedLetters::clipped(clip)));
        letters.rewrite(renderer, layer, laid_out, visible)
    }

    /// Its line items, those it writes and those it keeps hidden, and its letters'.
    #[cfg(test)]
    pub(crate) fn items(&self) -> Vec<ItemId> {
        let lines = self.lines.iter().map(|line| line.item);
        let letters = self.letters.iter().flat_map(|letters| letters.items());
        lines.chain(letters).collect()
    }

    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        for line in self.lines {
            renderer.destroy_item(line.item)?;
        }
        match self.letters {
            Some(letters) => letters.destroy(renderer),
            None => Ok(()),
        }
    }
}

/// Writes texts that never change, hidden, on top of a layer.
pub(crate) struct TextMaker<'a> {
    pub(crate) layer: &'a mut DrawLayer,
    pub(crate) fonts: &'a MotifFonts,
    /// Output pixels per font pixel: the screen's scale, times an element's `scale`.
    pub(crate) scale: Vec2,
    /// How far right a right-aligned text moves.
    pub(crate) right_aligned_shift: RightAlignedShift,
}

impl TextMaker<'_> {
    pub(crate) fn make(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        selection: FontSelection,
        text: &str,
        position: Vec2,
    ) -> anyhow::Result<WrittenText> {
        let mut laid_out = LaidOutText::default();
        let look = TextLook::new(selection, self.scale, self.right_aligned_shift);
        lay_out(renderer, images, self.fonts, &look, text, position, &mut laid_out)?;
        let mut written = WrittenText::default();
        written.rewrite(renderer, self.layer, &laid_out, false)?;
        Ok(written)
    }
}

/// How a text is broken into lines, as an element's wraps: lines no wider than the room
/// between `left` and `right`, in output pixels, that its alignment leaves it from where it is
/// written, both counted in whole units, `units_per_output_pixel` to an output pixel (see
/// [`TextLine::room`]).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct LineWrap {
    pub(crate) wrap: TextWrap,
    pub(crate) left: f32,
    pub(crate) right: f32,
    pub(crate) units_per_output_pixel: f32,
}

/// How many units of the text space a wrapping motif text's room and lines are counted in are
/// an output pixel, in `space`. Follows Ikemen-GO, whose text space is 320 units across the
/// motif's width, or across a 4:3 part of it as tall as the motif when the motif is wider; none
/// for a space with no width, where nothing is drawn.
pub(crate) fn text_units_per_output_pixel(space: &CoordinateSpace) -> f32 {
    let (width, height) = (u64::from(space.local.width), u64::from(space.local.height));
    let across = if width * TEXT_SPACE_SHAPE_DOWN > height * TEXT_SPACE_SHAPE_ACROSS {
        height as f32 * TEXT_SPACE_SHAPE_ACROSS as f32 / TEXT_SPACE_SHAPE_DOWN as f32
    } else {
        width as f32
    };
    let output_across = across * space.scale;
    if output_across > 0.0 {
        TEXT_SPACE_WIDTH / output_across
    } else {
        0.0
    }
}

/// A line measure counting in whole units: `measure`'s width, in font pixels, times
/// `units_per_font_pixel`, rounded. Follows Ikemen-GO, which rounds a line's width at its scale
/// before comparing it with the room, so a line half a unit past the room no longer fits.
pub(crate) struct WholeUnitLineMeasure<M> {
    pub(crate) measure: M,
    pub(crate) units_per_font_pixel: f32,
}

impl<M: LineMeasure> LineMeasure for WholeUnitLineMeasure<M> {
    fn start_line(&mut self) {
        self.measure.start_line();
    }

    fn width_with(&mut self, line: &str, letter: char) -> f32 {
        (self.measure.width_with(line, letter) * self.units_per_font_pixel).round()
    }
}

/// A text that changes now and then. Its items change only when the text does.
pub(crate) struct TextLine {
    look: TextLook,
    /// In output pixels.
    position: Vec2,
    /// The text as given, before any wrapping.
    text: String,
    /// How it breaks into lines, when it does.
    wrap: Option<LineWrap>,
    /// The text as wrapped, kept for its room.
    wrapped: String,
    /// The room it was last wrapped to, in whole units (see [`LineWrap`]).
    wrapped_room: Option<f32>,
    /// Its lines as last laid out, kept for their room.
    laid_out: LaidOutText,
    written: WrittenText,
    /// How wide the text is unwrapped, in output pixels.
    width: f32,
    /// The same in font pixels, unscaled.
    font_width: f32,
    visible: bool,
    /// Whether its text waits for a face its font needs: it is written again, even unchanged,
    /// until it doesn't.
    waiting: bool,
}

impl TextLine {
    /// A text line written as `selection` says at `position`, in output pixels, `scale` output
    /// pixels to a font pixel, moved right by `right_aligned_shift` when it is right-aligned.
    pub(crate) fn new(
        selection: FontSelection,
        position: Vec2,
        scale: Vec2,
        right_aligned_shift: RightAlignedShift,
    ) -> Self {
        Self {
            look: TextLook::new(selection, scale, right_aligned_shift),
            position,
            text: String::new(),
            wrap: None,
            wrapped: String::new(),
            wrapped_room: None,
            laid_out: LaidOutText::default(),
            written: WrittenText::default(),
            width: 0.0,
            font_width: 0.0,
            visible: true,
            waiting: false,
        }
    }

    /// The same text line, facing as `flip` says, as an element's text with `facing` or `vfacing`
    /// at -1 is drawn.
    pub(crate) fn flipped(mut self, flip: Flip) -> Self {
        self.look.flip = flip;
        self
    }

    /// The same text line, moved `pixel` output pixels along each axis it is flipped on: a fight
    /// screen's text, by one of the fight screen's pixels. A text made without it doesn't move.
    /// Follows Ikemen-GO, which moves only the fight screen's flipped texts.
    pub(crate) fn shifted_when_flipped(mut self, pixel: f32) -> Self {
        self.look.flip_pixel = pixel;
        self
    }

    /// The same text line, for a text that never changes: an engine font that has its letters
    /// writes it, though it may not have others.
    pub(crate) fn written_once(mut self) -> Self {
        self.look.written_once = true;
        self
    }

    /// The same text line, turned as `turn` says, when it says it turns: as an element's text
    /// with an `angle`, `xangle` or `yangle` is drawn, as one piece about its origin.
    pub(crate) fn turned(mut self, turn: Option<LetterTurn>) -> Self {
        self.look.turn = turn.map(Box::new);
        self
    }

    /// Whether it is written a letter at a time, to turn as one piece: a bitmap text that turns.
    fn writes_letters(&self, fonts: &MotifFonts) -> bool {
        self.look.turn.is_some()
            && font_named(fonts, self.look.selection).is_some_and(|font| matches!(font.as_ref(), MugenFont::Bitmap(_)))
    }

    /// Makes the engine font it writes with, facing as it does, without writing anything: for a
    /// line made while its screen prepares and written only once the screen shows, so that its
    /// first words don't make the font, a mirrored one above all, on the frame they show. A text
    /// whose letters turn makes its font's every letter instead.
    pub(crate) fn make_font(
        &self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        fonts: &MotifFonts,
    ) -> anyhow::Result<()> {
        let Some(font) = font_named(fonts, self.look.selection) else {
            return Ok(());
        };
        if self.writes_letters(fonts) {
            return make_letters(renderer, images, font, self.look.selection);
        }
        images.fonts().facing(
            renderer,
            font,
            self.look.flip,
            self.look.selection.bank,
            GlyphCodes::ALL,
        )?;
        Ok(())
    }

    /// The same text line, its texts broken into lines as `wrap` says.
    pub(crate) fn wrapped(mut self, wrap: Option<LineWrap>) -> Self {
        self.wrap = wrap.filter(|wrap| wrap.wrap != TextWrap::None);
        self
    }

    /// Shows `text`, keeping the items when it hasn't changed. A text line that wraps breaks it
    /// into lines first.
    pub(crate) fn set_text(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        text: &str,
    ) -> anyhow::Result<()> {
        if self.text == text && !self.waiting {
            return Ok(());
        }
        self.text.clear();
        self.text.push_str(text);
        self.write(renderer, images, layer, fonts)
    }

    /// Writes its text again while it waits for a face its font needs, and does nothing
    /// otherwise. A caller that writes a text only when it changes calls it each frame, so the
    /// text is written once the face is here: nothing else writes it then.
    pub(crate) fn write_waiting(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
    ) -> anyhow::Result<()> {
        if !self.waiting {
            return Ok(());
        }
        self.write(renderer, images, layer, fonts)
    }

    /// Whether its text waits for a face its font needs, and so isn't written yet.
    pub(crate) fn waiting(&self) -> bool {
        self.waiting
    }

    /// Makes, hidden, the room any text of up to `most_bytes` bytes and `line_breaks` line breaks
    /// of its own needs: its strings, and an engine item for each line it can break into, each
    /// with room for the whole text written, its tabs as spaces. Writing such a text later, as a
    /// counter does each time it changes, then allocates nothing here. It still shows nothing
    /// until a text is written. A text whose lines would take more than [`MOST_PREPARED_BYTES`]
    /// isn't prepared: it is written whole all the same, making its room as it goes.
    pub(crate) fn prepare(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        most_bytes: usize,
        line_breaks: usize,
    ) -> anyhow::Result<()> {
        let Some(most_lines) = self.lay_out_longest(renderer, images, fonts, most_bytes, line_breaks)? else {
            return Ok(());
        };
        self.text.reserve(most_bytes);
        // Its letters, and a line break before each.
        self.wrapped.reserve(most_bytes + most_lines);
        self.written.rewrite(renderer, layer, &self.laid_out, false)?;
        self.laid_out.clear();
        self.written.rewrite(renderer, layer, &self.laid_out, false)
    }

    /// Makes the room [`measure`](Self::measure) needs for any text [`prepare`](Self::prepare)
    /// would make room for, without engine items: measuring such a text later allocates nothing.
    pub(crate) fn prepare_measuring(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        fonts: &MotifFonts,
        most_bytes: usize,
        line_breaks: usize,
    ) -> anyhow::Result<()> {
        self.lay_out_longest(renderer, images, fonts, most_bytes, line_breaks)?;
        self.laid_out.clear();
        Ok(())
    }

    /// Lays out the longest text of up to `most_bytes` bytes and `line_breaks` line breaks of its
    /// own, for the room it takes. Gives how many lines that is, `None` when such a text isn't
    /// prepared.
    fn lay_out_longest(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        fonts: &MotifFonts,
        most_bytes: usize,
        line_breaks: usize,
    ) -> anyhow::Result<Option<usize>> {
        if most_bytes == 0 {
            return Ok(None);
        }
        // A text that wraps can break before any letter, so it may take a line for each; one that
        // doesn't breaks only at its own line breaks. Each line has a letter at least.
        let most_lines = if self.wrap.is_some() {
            most_bytes
        } else {
            (line_breaks + 1).min(most_bytes)
        };
        if self.writes_letters(fonts) {
            // A letter a byte at most, whatever its lines: as many of any letter the font has,
            // and every letter's sprite.
            let Some(font) = font_named(fonts, self.look.selection) else {
                return Ok(None);
            };
            make_letters(renderer, images, font, self.look.selection)?;
            let MugenFont::Bitmap(bitmap) = font.as_ref() else {
                return Ok(None);
            };
            // A letter that draws: one that only moves the pen, a line break or an empty glyph
            // makes no letter, so it would prepare none.
            let Some((filler, _)) = bitmap.drawn_glyphs(self.look.selection.bank).and_then(|glyphs| {
                glyphs.glyphs().find(|(character, glyph)| {
                    !moves_pen_only(*character)
                        && *character != '\n'
                        && glyph.held.size.width > 0
                        && glyph.held.size.height > 0
                })
            }) else {
                return Ok(None);
            };
            let letters = filler.to_string().repeat(most_bytes);
            lay_out(
                renderer,
                images,
                fonts,
                &self.look,
                &letters,
                self.position,
                &mut self.laid_out,
            )?;
            return Ok(Some(most_lines));
        }
        // Every line as long as the whole text written could be: a tab, its widest byte, as the
        // spaces it becomes.
        let line_bytes = most_bytes.saturating_mul(TAB_SPACE_COUNT);
        if line_bytes.saturating_mul(most_lines) > MOST_PREPARED_BYTES {
            return Ok(None);
        }
        let line = PREPARED_FILLER.to_string().repeat(line_bytes);
        let every_line = vec![line.as_str(); most_lines].join("\n");
        lay_out(
            renderer,
            images,
            fonts,
            &self.look,
            &every_line,
            self.position,
            &mut self.laid_out,
        )?;
        Ok(Some(most_lines))
    }

    /// How wide `text` is unwrapped, in font pixels and unscaled, without writing it or changing
    /// what the line shows: for a text that is only measured.
    pub(crate) fn measure(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        fonts: &MotifFonts,
        text: &str,
    ) -> anyhow::Result<f32> {
        lay_out(
            renderer,
            images,
            fonts,
            &self.look,
            text,
            self.position,
            &mut self.laid_out,
        )?;
        let width = self.laid_out.font_width;
        self.laid_out.clear();
        Ok(width)
    }

    /// Moves the text to `position`, in output pixels. A text that wraps is wrapped again when
    /// its room there isn't the room it was wrapped to, as a text wraps where it is drawn.
    pub(crate) fn place(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        position: Vec2,
    ) -> anyhow::Result<()> {
        match self.wrap {
            Some(wrap)
                if self
                    .wrapped_room
                    .is_some_and(|room| room != self.room(wrap, position.x)) =>
            {
                self.position = position;
                self.write(renderer, images, layer, fonts)
            }
            _ => self.move_to(renderer, position),
        }
    }

    /// Wraps its text between `left` and `right`, in output pixels, from now on: for a text
    /// whose room changes where it stays, as a bar's fill written with a font wraps within the
    /// fill's moving stretch. Its lines are laid out again only when the room that leaves, in
    /// whole units, isn't the room they were wrapped to. Nothing for a text that doesn't wrap.
    pub(crate) fn wrap_within(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        left: f32,
        right: f32,
    ) -> anyhow::Result<()> {
        let Some(wrap) = self.wrap.as_mut() else {
            return Ok(());
        };
        (wrap.left, wrap.right) = (left, right);
        let wrap = *wrap;
        if self.wrapped_room == Some(self.room(wrap, self.position.x)) {
            return Ok(());
        }
        self.write(renderer, images, layer, fonts)
    }

    /// Lays its text out where it is, wrapped when it wraps, and writes it.
    fn write(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
    ) -> anyhow::Result<()> {
        let mut wrapped = std::mem::take(&mut self.wrapped);
        let written = self.write_wrapped_into(renderer, images, layer, fonts, &mut wrapped);
        self.wrapped = wrapped;
        written
    }

    fn write_wrapped_into(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        wrapped: &mut String,
    ) -> anyhow::Result<()> {
        if let Some(wrap) = self.wrap {
            let room = self.room(wrap, self.position.x);
            self.wrapped_room = Some(room);
            self.font_width = self.wrap_into(renderer, images, fonts, room, wrap, wrapped)?;
            self.width = self.font_width * self.look.scale.x;
        }
        let shown = if self.wrap.is_some() {
            wrapped.as_str()
        } else {
            self.text.as_str()
        };
        lay_out(
            renderer,
            images,
            fonts,
            &self.look,
            shown,
            self.position,
            &mut self.laid_out,
        )?;
        if self.wrap.is_none() {
            self.width = self.laid_out.width;
            self.font_width = self.laid_out.font_width;
        }
        self.waiting = self.laid_out.waiting;
        self.written.rewrite(renderer, layer, &self.laid_out, self.visible)
    }

    /// The room a text written at `x` has within `wrap`'s edges, in whole units (see
    /// [`LineWrap`]). Follows Ikemen-GO: a left-aligned text has the room up to the right edge, a
    /// right-aligned one the room back to the left edge, and a centred one twice the room to the
    /// nearer edge, each rounded to a whole unit.
    fn room(&self, wrap: LineWrap, x: f32) -> f32 {
        let units = |output_pixels: f32| (output_pixels * wrap.units_per_output_pixel).round();
        match self.look.selection.alignment {
            TextAlignment::Left => units(wrap.right - x),
            TextAlignment::Center => units((x - wrap.left).min(wrap.right - x) * CENTRED_TEXT_SIDES),
            TextAlignment::Right => units(x - wrap.left),
        }
    }

    /// Its text broken into lines no wider than `room` whole units as `wrap` says, each line's
    /// width at its scale rounded to whole units as the room is counted, into `wrapped`. Gives
    /// how wide the text is unwrapped, in font pixels.
    fn wrap_into(
        &self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        fonts: &MotifFonts,
        room: f32,
        wrap: LineWrap,
        wrapped: &mut String,
    ) -> anyhow::Result<f32> {
        let units_per_font_pixel = self.look.scale.x * wrap.units_per_output_pixel;
        let text = self.text.as_str();
        let unwrapped = |wrapped: &mut String| {
            wrapped.clear();
            wrapped.push_str(text);
        };
        let Some(entry) = font_named(fonts, self.look.selection) else {
            unwrapped(wrapped);
            return Ok(0.0);
        };
        let widest = match entry.as_ref() {
            MugenFont::Bitmap(bitmap) => {
                let mut measure = WholeUnitLineMeasure {
                    measure: BitmapLineMeasure::new(bitmap, self.look.selection.bank),
                    units_per_font_pixel,
                };
                wrap_text_into(text, room, wrap.wrap, &mut measure, wrapped);
                text.split('\n')
                    .map(|line| mugen_fonts::measure_line(bitmap, line))
                    .fold(0.0, f32::max)
            }
            MugenFont::TrueType(truetype) => {
                // While its font waits for a face, the text isn't written either.
                let Some(font) = images.fonts().truetype_writing(renderer, entry, truetype, text)? else {
                    unwrapped(wrapped);
                    return Ok(0.0);
                };
                // A TrueType text is measured at the font's own size, as the room is counted.
                let size = truetype.size.height.max(1);
                let mut measure = |line: &str| {
                    renderer
                        .measure_text(font, size, line)
                        .ok()
                        .flatten()
                        .map_or(0.0, |size| size.x)
                };
                let mut whole_units = WholeUnitLineMeasure {
                    measure: PrefixLineMeasure::new(&mut measure),
                    units_per_font_pixel,
                };
                wrap_text_into(text, room, wrap.wrap, &mut whole_units, wrapped);
                text.split('\n').map(&mut measure).fold(0.0, f32::max)
            }
        };
        Ok(widest)
    }

    /// Its line items, those it writes and those it keeps hidden.
    #[cfg(test)]
    pub(crate) fn items(&self) -> Vec<ItemId> {
        self.written.items()
    }

    /// The bytes its strings keep room for: its text, the text wrapped, and its laid-out lines.
    #[cfg(test)]
    pub(crate) fn kept_bytes(&self) -> usize {
        let lines: usize = self.laid_out.lines.iter().map(|line| line.text.capacity()).sum();
        self.text.capacity() + self.wrapped.capacity() + lines
    }

    /// Its written lines, for a text that won't change again.
    pub(crate) fn into_written(self) -> WrittenText {
        self.written
    }

    /// Shows only what is inside `clip`.
    pub(crate) fn set_clip(&mut self, renderer: &mut Renderer, clip: ItemClip) -> anyhow::Result<()> {
        self.written.set_clip(renderer, clip)
    }

    /// How wide the text is unwrapped, in output pixels, as it is measured to place what goes
    /// beside it.
    pub(crate) fn width(&self) -> f32 {
        self.width
    }

    /// [`width`](Self::width) in font pixels, unscaled.
    pub(crate) fn font_width(&self) -> f32 {
        self.font_width
    }

    /// Writes the text at `scale` output pixels to a font pixel from now on, about where it is
    /// written from, as a counter that pulses is: laid out again only when the scale changes.
    pub(crate) fn set_scale(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        scale: Vec2,
    ) -> anyhow::Result<()> {
        if self.look.scale == scale {
            return Ok(());
        }
        self.look.scale = scale;
        if self.text.is_empty() {
            return Ok(());
        }
        self.write(renderer, images, layer, fonts)
    }

    /// Moves the text to `position`, in output pixels.
    pub(crate) fn move_to(&mut self, renderer: &mut Renderer, position: Vec2) -> anyhow::Result<()> {
        let shift = position - self.position;
        if shift == Vec2::ZERO {
            return Ok(());
        }
        self.position = position;
        self.written.move_by(renderer, shift, self.visible)
    }

    pub(crate) fn set_visible(&mut self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        if self.visible == visible {
            return Ok(());
        }
        self.visible = visible;
        self.written.set_visible(renderer, visible)
    }
}

#[cfg(test)]
mod flip_shift_tests {
    use super::*;

    #[test]
    fn a_flipped_text_moves_only_when_its_maker_says_and_only_on_its_flipped_axes() {
        let selection = FontSelection {
            font: 0,
            bank: 0,
            alignment: TextAlignment::Left,
            tint: Tint::NONE,
        };
        let flipped = Flip {
            horizontal: true,
            vertical: false,
        };
        let line = TextLine::new(selection, Vec2::ZERO, Vec2::ONE, OUTPUT_PIXEL_SHIFT).flipped(flipped);
        assert_eq!(line.look.flip_shift(), Vec2::ZERO, "a motif's text doesn't move");
        let line = line.shifted_when_flipped(2.0);
        assert_eq!(line.look.flip_shift(), Vec2::new(2.0, 0.0), "a fight screen's does");
    }
}
