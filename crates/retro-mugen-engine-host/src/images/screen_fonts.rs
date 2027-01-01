//! [`ScreenFonts`]: the engine fonts a screen writes with, made from M.U.G.E.N fonts.
//!
//! - A bitmap font becomes an engine bitmap font whose pages hold its glyphs as palette indices
//!   (`font_pages.rs`). Its colour banks are palettes a text item draws with, so all of a
//!   font's banks share the pages. Its true-colour glyphs, which are drawn as they are, go on
//!   true-colour pages of the same engine font, made only for a font that has some.
//!   The engine draws each glyph from its own page, in the line's order, so where glyphs of
//!   both kinds overlap, the one further right is on top. A text that faces the
//!   other way writes with another engine font of the same glyphs, each mirrored about its own
//!   axis, made only when such a text is.
//! - A bitmap font is made whole, but for a text that never changes and is made on its own: its
//!   engine font holds the letters it writes alone. A letter may be a picture as large as the
//!   screen, and a font may have many that no text writes.
//! - A bitmap font whose banks are sprite groups (`banktype = sprite`) has an engine font for
//!   each group a text draws, made only when a text first writes in that bank. Every bank's
//!   text is still measured and aligned with group 0's glyphs, so the
//!   engine font only moves the pen past its own glyphs.
//! - A TrueType font becomes an engine TrueType font, from the content's file or, when the
//!   content doesn't have it, from the bundled face that stands in for the file it names
//!   (`font_substitutes.rs`). A text with letters its face lacks, which the bundled
//!   Japanese face may have, gets that face behind the font, once the run has it
//!   (`japanese_face_delivery.rs`): until then such a text waits, and is written once the font
//!   draws it as it will stay.

use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_animations::Flip;
use mugen_fonts::{Font as MugenFont, FontFile, GlyphCodes, GlyphSet, TrueTypeFile, TrueTypeFont};

use crate::images::bundled_faces::latin_face;
use crate::images::font_pages::{pack_glyphs, read_pictures, GlyphKind, ReadPictures};
use crate::images::font_reports::FontReport;
#[cfg(test)]
use crate::images::font_reports::FontReports;
use crate::images::font_substitutes::{substitute_for, BundledFace};
use crate::images::japanese_coverage::japanese_face_may_draw;
use crate::images::japanese_face_delivery::JapaneseFace;
use crate::images::palette_cache::PaletteCache;
use crate::images::shared_fonts::SharedFonts;

/// The largest side of a font page: glyphs spill onto more pages beyond it. Pages this size
/// work on any GPU; only a glyph bigger than that gets a bigger page, of its own.
const PAGE_SIDE_LIMIT: u32 = 1024;

/// Index 0 of a font's glyphs is transparent.
const GLYPH_MASK: MaskPolicy = MaskPolicy::Index0Transparent;

/// What [`ScreenFonts::facing`] gives for a font that waits for the Japanese face.
static WAITING: ScreenFont = ScreenFont::Waiting;

/// Which kinds of glyph a bitmap font has, which decide how its text is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BitmapGlyphKinds {
    /// Palette indices only, drawn through a colour bank, as most fonts are.
    Indexed,
    /// True-colour pixels only, drawn as they are.
    TrueColor,
    /// Both, each glyph drawn its own way.
    Both,
}

impl BitmapGlyphKinds {
    fn of(glyphs: &GlyphSet) -> Self {
        match (glyphs.has_indexed_glyphs(), glyphs.has_true_color_glyphs()) {
            (true, true) => Self::Both,
            (false, true) => Self::TrueColor,
            // A font without glyphs is an indexed one, as it was before true-colour glyphs were
            // kept.
            (_, false) => Self::Indexed,
        }
    }

    /// The kinds of page its engine font holds, in the order they are numbered.
    fn page_kinds(self) -> &'static [GlyphKind] {
        match self {
            Self::Indexed => &[GlyphKind::Indexed],
            Self::TrueColor => &[GlyphKind::TrueColor],
            Self::Both => &[GlyphKind::Indexed, GlyphKind::TrueColor],
        }
    }
}

/// An engine font made from a M.U.G.E.N font.
pub(crate) enum ScreenFont {
    Bitmap {
        /// The engine font of its glyphs, each on a page of its own kind.
        font: Font,
        kinds: BitmapGlyphKinds,
        /// The size its glyphs are drawn at as they are: a bitmap font is only drawn at it,
        /// and stretched by its text items' scale.
        native_height: u32,
    },
    TrueType {
        font: Font,
    },
    /// A font the engine couldn't make: its text isn't drawn.
    Unusable,
    /// A TrueType font whose face is the Japanese face, which the run is still getting: it is
    /// made, and its text written, once the face is here.
    Waiting,
}

/// How a TrueType font comes by the Japanese letters it lacks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum JapaneseLetters {
    /// Its face may lack them, and the Japanese face isn't behind it yet.
    Lacking,
    /// Its face is the Japanese face.
    Own,
    /// The Japanese face is behind its face.
    Behind,
    /// The Japanese face couldn't be got: the letters its face lacks draw as its missing glyph.
    Unavailable,
}

/// What a TrueType engine font draws with.
struct TrueTypeFaces {
    /// Its own face, smoothed as the font says, without the Japanese face behind it.
    face: TtfFontData,
    japanese: JapaneseLetters,
    /// The font's file, for messages.
    name: String,
}

/// How an engine font draws a M.U.G.E.N font's glyphs: texts for which it is the same are written
/// with one engine font, whatever bank each is in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DrawnGlyphs {
    /// How its glyphs are mirrored, each about its own axis: always not, for a TrueType font,
    /// whose text mirrors as a whole.
    flip: Flip,
    /// The sprite group of the bitmap font whose glyphs it holds (`FontFile::drawn_group`):
    /// always 0 but for a sprite-bank font, and `None` for a bank its file has no group for,
    /// whose text draws nothing. Always 0 for a TrueType font.
    group: Option<i32>,
    /// The glyphs it holds drawn in their own sprite's palette, as true-colour pixels
    /// (`FontFile::own_palette_glyphs`): none for most fonts, whose banks then share it.
    own_palette: GlyphCodes,
}

impl DrawnGlyphs {
    /// Those of a text in colour bank `bank` of `font`, facing as `flip` says.
    pub(crate) fn of(font: &MugenFont, flip: Flip, bank: i32) -> Self {
        match font {
            MugenFont::Bitmap(bitmap) => Self {
                flip,
                group: bitmap.drawn_group(bank),
                own_palette: bitmap.own_palette_glyphs(bank),
            },
            // It has no palettes.
            MugenFont::TrueType(_) => Self {
                flip: Flip::default(),
                group: Some(0),
                own_palette: GlyphCodes::NONE,
            },
        }
    }
}

/// An engine font, and what it was made from.
struct MadeFont {
    from: Arc<MugenFont>,
    drawn: DrawnGlyphs,
    /// The letters it was made for: every one, unless it was made for one text alone.
    letters: GlyphCodes,
    font: ScreenFont,
    /// What a TrueType font draws with; `None` for a bitmap font.
    truetype: Option<TrueTypeFaces>,
}

/// The engine fonts of one screen, by the M.U.G.E.N font they were made from, how their
/// glyphs are mirrored and which of its sprite groups they hold.
pub(crate) struct ScreenFonts {
    /// Few fonts are in use at a time, so a list searched by address is cheaper than a map.
    fonts: Vec<MadeFont>,
    /// Engine fonts made again with the Japanese face behind them: the screen's texts written
    /// before still use them, until the screen goes.
    replaced: Vec<Font>,
    /// The bitmap font whose letters are being read ahead.
    reading: Option<FontReading>,
    /// The colour banks of bitmap fonts.
    palettes: PaletteCache,
    /// What the run's screens share about fonts.
    shared: SharedFonts,
    /// What the engine holds for the fonts made: their bitmap pages, and the copy of each
    /// TrueType file its faces read.
    held_bytes: u64,
}

/// A bitmap font's letters, read a few at a time before its engine font is made.
struct FontReading {
    font: Arc<MugenFont>,
    /// The sprite group read.
    group: Option<i32>,
    letters: GlyphCodes,
    pictures: ReadPictures,
    /// The glyph to go on from: `None` once all are read.
    next: Option<usize>,
}

impl FontReading {
    fn is_of(&self, font: &Arc<MugenFont>, group: Option<i32>, letters: GlyphCodes) -> bool {
        Arc::ptr_eq(&self.font, font) && self.group == group && self.letters == letters
    }
}

impl ScreenFonts {
    pub(crate) fn new(shared: SharedFonts) -> Self {
        Self {
            fonts: Vec::new(),
            replaced: Vec::new(),
            reading: None,
            palettes: PaletteCache::default(),
            shared,
            held_bytes: 0,
        }
    }

    /// The engine font of `font` in colour bank 0, made the first time.
    pub(crate) fn font(&mut self, renderer: &mut Renderer, font: &Arc<MugenFont>) -> anyhow::Result<&ScreenFont> {
        self.facing(renderer, font, Flip::default(), 0, GlyphCodes::ALL)
    }

    /// Reads the next of `letters` of `font` in colour bank `bank`, `pixels` of them, so that making
    /// the engine font of those next ([`make`](Self::make)) reads none. False once nothing is left
    /// to read ahead: a font whose letters are drawn in their own palettes, a TrueType one and one
    /// made before have nothing. Only one font at a time is read ahead.
    pub(crate) fn read_ahead(&mut self, font: &Arc<MugenFont>, bank: i32, letters: GlyphCodes, pixels: u64) -> bool {
        let MugenFont::Bitmap(bitmap) = font.as_ref() else {
            return false;
        };
        let group = bitmap.drawn_group(bank);
        let made = |made: &MadeFont| {
            Arc::ptr_eq(&made.from, font) && made.drawn.group == group && made.letters.contains_all(letters)
        };
        let Some(glyphs) = group.and_then(|group| bitmap.group_glyphs(group)) else {
            return false;
        };
        if !bitmap.own_palette_glyphs(bank).is_empty() || self.fonts.iter().any(made) {
            return false;
        }
        if !self
            .reading
            .as_ref()
            .is_some_and(|reading| reading.is_of(font, group, letters))
        {
            self.reading = Some(FontReading {
                font: Arc::clone(font),
                group,
                letters,
                pictures: ReadPictures::new(),
                next: Some(0),
            });
        }
        let Some(FontReading { pictures, next, .. }) = &mut self.reading else {
            return false;
        };
        let Some(from) = *next else {
            return false;
        };
        *next = read_pictures(glyphs, letters, pictures, from, pixels);
        true
    }

    /// The engine font that writes `letters` of `font` in colour bank `bank` facing as `flip` says,
    /// made whole when none made before has them all: for a bitmap font, the glyphs that bank draws,
    /// each mirrored about its own axis as a flipped glyph is drawn; for a TrueType font, whose whole line is mirrored
    /// and which has no banks, the font itself, or [`ScreenFont::Waiting`] while it waits for
    /// its face. A palette-bank font's banks share one engine font: only a sprite-bank font has
    /// one for each bank written in, and a bank that draws other glyphs in their own sprite's
    /// palette one of its own, those glyphs drawn as true colour so no bank's palette reaches
    /// them. Follows Ikemen-GO.
    pub(crate) fn facing(
        &mut self,
        renderer: &mut Renderer,
        font: &Arc<MugenFont>,
        flip: Flip,
        bank: i32,
        letters: GlyphCodes,
    ) -> anyhow::Result<&ScreenFont> {
        let Some(index) = self.made_index(font, flip, bank, letters) else {
            return self.make(renderer, font, flip, bank, GlyphCodes::ALL);
        };
        Ok(&self.fonts[index].font)
    }

    /// Where the engine font of a bitmap font is that [`facing`](Self::facing) gives, when one made
    /// before has `letters`.
    fn made_index(&self, font: &Arc<MugenFont>, flip: Flip, bank: i32, letters: GlyphCodes) -> Option<usize> {
        if matches!(font.as_ref(), MugenFont::TrueType(_)) {
            return None;
        }
        let drawn = DrawnGlyphs::of(font, flip, bank);
        self.fonts
            .iter()
            .position(|made| Arc::ptr_eq(&made.from, font) && made.drawn == drawn && made.letters.contains_all(letters))
    }

    /// The engine font [`facing`](Self::facing) gives, but made with `letters` alone when none made
    /// before has them all. A TrueType font, whose letters are drawn as they are written, is made
    /// as ever.
    pub(crate) fn make(
        &mut self,
        renderer: &mut Renderer,
        font: &Arc<MugenFont>,
        flip: Flip,
        bank: i32,
        letters: GlyphCodes,
    ) -> anyhow::Result<&ScreenFont> {
        let bitmap = match font.as_ref() {
            MugenFont::Bitmap(bitmap) => bitmap,
            MugenFont::TrueType(truetype) => {
                return Ok(match self.truetype_index(renderer, font, truetype, "")? {
                    Some(index) => &self.fonts[index].font,
                    None => &WAITING,
                })
            }
        };
        let drawn = DrawnGlyphs::of(font, flip, bank);
        let index = match self.made_index(font, flip, bank, letters) {
            Some(index) => index,
            None => {
                let mut read = self
                    .reading
                    .take_if(|reading| reading.is_of(font, drawn.group, letters) && drawn.own_palette.is_empty())
                    .map_or_else(ReadPictures::new, |reading| reading.pictures);
                let made = match bitmap_font(
                    renderer,
                    bitmap,
                    drawn,
                    letters,
                    &mut read,
                    &mut self.palettes,
                    &mut self.held_bytes,
                ) {
                    Ok(made) => made,
                    Err(error) => {
                        engine::log::warn!("a bitmap font can't be drawn, so its text isn't: {error}");
                        ScreenFont::Unusable
                    }
                };
                self.fonts.push(MadeFont {
                    from: font.clone(),
                    drawn,
                    letters,
                    font: made,
                    truetype: None,
                });
                self.fonts.len() - 1
            }
        };
        Ok(&self.fonts[index].font)
    }

    /// The engine font that writes `text` in the TrueType font `font`: one that draws every
    /// letter of it the run can, the Japanese face behind it when the text needs it. `None`
    /// while it waits for that face, as the text then does.
    pub(crate) fn truetype_writing(
        &mut self,
        renderer: &mut Renderer,
        font: &Arc<MugenFont>,
        truetype: &TrueTypeFont,
        text: &str,
    ) -> anyhow::Result<Option<Font>> {
        Ok(self
            .truetype_index(renderer, font, truetype, text)?
            .and_then(|index| match self.fonts[index].font {
                ScreenFont::TrueType { font } => Some(font),
                _ => None,
            }))
    }

    /// Where the engine font of the TrueType font `font` is, made the first time and made again
    /// with the Japanese face behind it when `text` needs it. `None` while it waits for a face.
    fn truetype_index(
        &mut self,
        renderer: &mut Renderer,
        font: &Arc<MugenFont>,
        truetype: &TrueTypeFont,
        text: &str,
    ) -> anyhow::Result<Option<usize>> {
        let index = match self.fonts.iter().position(|made| Arc::ptr_eq(&made.from, font)) {
            Some(index) => index,
            None => match self.make_truetype(renderer, font, truetype)? {
                Some(made) => {
                    self.fonts.push(made);
                    self.fonts.len() - 1
                }
                None => return Ok(None),
            },
        };
        let Some(faces) = &self.fonts[index].truetype else {
            return Ok(Some(index));
        };
        if !(faces.japanese == JapaneseLetters::Lacking && lacks_japanese_letters(&faces.face, text)) {
            return Ok(Some(index));
        }
        match self.shared.japanese_face.request() {
            JapaneseFace::Ready(japanese) => self.put_japanese_behind(renderer, index, &japanese)?,
            JapaneseFace::Waiting => return Ok(None),
            JapaneseFace::Unavailable => {
                if let Some(faces) = &mut self.fonts[index].truetype {
                    faces.japanese = JapaneseLetters::Unavailable;
                }
            }
        }
        Ok(Some(index))
    }

    /// The engine font of `truetype`, `font`'s. `None` when its face is the Japanese face and
    /// the run is still getting it.
    fn make_truetype(
        &mut self,
        renderer: &mut Renderer,
        font: &Arc<MugenFont>,
        truetype: &TrueTypeFont,
    ) -> anyhow::Result<Option<MadeFont>> {
        let read = read_truetype_file(&truetype.file);
        if let (TrueTypeSource::Own(_), TrueTypeFile::Read { bytes, .. }) = (&read.source, &truetype.file) {
            self.held_bytes += bytes.len() as u64;
        }
        let (face, japanese) = match read.source {
            TrueTypeSource::Own(face) => (face, JapaneseLetters::Lacking),
            TrueTypeSource::Substitute(BundledFace::LiberationSans) => (latin_face().clone(), JapaneseLetters::Lacking),
            TrueTypeSource::Substitute(BundledFace::BizUdGothic) => match self.shared.japanese_face.request() {
                JapaneseFace::Ready(japanese) => (japanese, JapaneseLetters::Own),
                JapaneseFace::Waiting => return Ok(None),
                JapaneseFace::Unavailable => (latin_face().clone(), JapaneseLetters::Unavailable),
            },
        };
        // Told once the font is made, so a font that waits isn't told of twice.
        if let Some(report) = read.report {
            self.shared.reports.tell(report);
        }
        let face = face.smoothing(if truetype.smooth {
            FontSmoothing::AntiAliased
        } else {
            FontSmoothing::None
        });
        let name = font_name(&truetype.file);
        // A face the run already has draws any font's missing letters for nothing more.
        let (drawn, japanese) = match (japanese, self.shared.japanese_face.current()) {
            (JapaneseLetters::Lacking, Some(japanese)) => {
                (face.clone().with_fallback(&japanese), JapaneseLetters::Behind)
            }
            (japanese, _) => (face.clone(), japanese),
        };
        Ok(Some(MadeFont {
            from: font.clone(),
            drawn: DrawnGlyphs::of(font, Flip::default(), 0),
            letters: GlyphCodes::ALL,
            font: ScreenFont::TrueType {
                font: renderer.create_ttf_font(drawn)?,
            },
            truetype: Some(TrueTypeFaces { face, japanese, name }),
        }))
    }

    /// Makes the TrueType font at `index` again, `japanese` behind its face. Its texts written
    /// before keep the font they were written with until they are written again.
    fn put_japanese_behind(
        &mut self,
        renderer: &mut Renderer,
        index: usize,
        japanese: &TtfFontData,
    ) -> anyhow::Result<()> {
        let made = &mut self.fonts[index];
        let Some(faces) = &mut made.truetype else {
            return Ok(());
        };
        let font = renderer.create_ttf_font(faces.face.clone().with_fallback(japanese))?;
        if let ScreenFont::TrueType { font: before } = std::mem::replace(&mut made.font, ScreenFont::TrueType { font })
        {
            self.replaced.push(before);
        }
        faces.japanese = JapaneseLetters::Behind;
        self.shared.reports.tell(FontReport::Information(format!(
            "{}: the Japanese letters it lacks are drawn with the bundled font, {}",
            faces.name,
            BundledFace::BizUdGothic.name()
        )));
        Ok(())
    }

    /// How many engine fonts it has made, one for each M.U.G.E.N font, way its glyphs face and
    /// sprite group drawn.
    #[cfg(test)]
    pub(crate) fn made_fonts(&self) -> usize {
        self.fonts.len()
    }

    /// The palette a bitmap font's text in colour bank `bank` draws its indexed glyphs with
    /// (`FontFile::bank`).
    pub(crate) fn bank(&mut self, font: &FontFile, bank: i32) -> anyhow::Result<Palette> {
        let key = self.palettes.add(font.bank(bank))?;
        Ok(self.palettes.engine(key))
    }

    /// What the engine holds for the fonts made so far: their bitmap pages, and the copies of
    /// TrueType files their faces read.
    pub(crate) fn held_bytes(&self) -> u64 {
        self.held_bytes
    }

    /// Unloads every font, with the text items using them.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        for made in self.fonts {
            match made.font {
                ScreenFont::Bitmap { font, .. } | ScreenFont::TrueType { font } => renderer.unload_font(font)?,
                ScreenFont::Unusable | ScreenFont::Waiting => {}
            }
        }
        for font in self.replaced {
            renderer.unload_font(font)?;
        }
        Ok(())
    }
}

/// Whether `text` has a letter `face` lacks that the bundled Japanese face may have. Asked once
/// for each text written, not each frame. Line breaks and other controls draw nothing.
fn lacks_japanese_letters(face: &TtfFontData, text: &str) -> bool {
    text.chars()
        .any(|letter| !letter.is_control() && !face.has_glyph(letter) && japanese_face_may_draw(letter))
}

/// The engine font of `letters` among a bitmap font's glyphs, drawn as `drawn` says: a font without
/// glyphs for a group the file doesn't have, each character taking a cell's room.
fn bitmap_font(
    renderer: &mut Renderer,
    font: &FontFile,
    drawn: DrawnGlyphs,
    letters: GlyphCodes,
    read: &mut ReadPictures,
    palettes: &mut PaletteCache,
    page_bytes: &mut u64,
) -> anyhow::Result<ScreenFont> {
    let (made, lettered);
    let group_glyphs = drawn.group.and_then(|group| font.group_glyphs(group));
    let wanted = match group_glyphs {
        Some(glyphs) if letters != GlyphCodes::ALL => {
            lettered = glyphs.only(letters);
            Some(&lettered)
        }
        glyphs => glyphs,
    };
    let glyphs = match wanted {
        Some(glyphs) if drawn.own_palette.is_empty() => glyphs,
        Some(glyphs) => {
            made = glyphs.with_own_palettes_drawn(drawn.own_palette);
            &made
        }
        None => {
            made = GlyphSet::empty();
            &made
        }
    };
    let (kinds, data) = bitmap_font_data(
        font,
        glyphs,
        read,
        palettes,
        renderer.max_texture_size(),
        drawn.flip,
        page_bytes,
    )?;
    Ok(ScreenFont::Bitmap {
        font: renderer.create_bitmap_font(data)?,
        kinds,
        native_height: native_height(font),
    })
}

/// The height a bitmap font is drawn at: its own, at least a pixel, as the engine needs one.
fn native_height(font: &FontFile) -> u32 {
    font.size.height.max(1)
}

/// An engine bitmap font holding `glyphs`, one of `font`'s glyph sets, each mirrored about its
/// axis as `flip` says, on pages of its own kind: indexed glyphs drawn through bank 0 unless a
/// text item names another bank's palette, true-colour ones as they are, through no palette. A
/// font of both kinds has its indexed pages first, then its true-colour ones. Glyphs go on pages
/// no side of which is above `texture_limit`.
///
/// Every glyph is followed by its width plus the font's spacing; spaces and characters the font
/// lacks by a cell, a space's width plus the spacing. That is how the pen moves along a line, so
/// placing the line is all that is left (`mugen_fonts::place_bitmap_lines`). Each glyph is drawn
/// from the pen, its own axis left of and above it, which [`pack_glyphs`]
/// works out once here: drawing a text adds nothing for it.
fn bitmap_font_data(
    font: &FontFile,
    glyphs: &GlyphSet,
    read: &mut ReadPictures,
    palettes: &mut PaletteCache,
    texture_limit: u32,
    flip: Flip,
    page_bytes: &mut u64,
) -> anyhow::Result<(BitmapGlyphKinds, BitmapFontData)> {
    let kinds = BitmapGlyphKinds::of(glyphs);
    let spacing = font.spacing.x as f32;
    let cell = font.size.width as f32 + spacing;
    let mut data = BitmapFontData::builder(BitmapFontMetrics::native_glyph_height_px(native_height(font)))
        .default_advance_px(cell)
        .space_advance_px(cell);
    // The number of the next kind's first page.
    let mut first_page = 0;
    for &kind in kinds.page_kinds() {
        let packed = pack_glyphs(
            glyphs,
            read,
            kind,
            PAGE_SIDE_LIMIT.min(texture_limit),
            texture_limit,
            flip,
        );
        if !packed.left_out.is_empty() {
            engine::log::warn!(
                "glyphs {:?} of a font are bigger than this GPU's textures and aren't drawn",
                packed.left_out
            );
        }
        let bank_zero = match kind {
            GlyphKind::Indexed => Some(palettes.add(font.bank(0))?),
            GlyphKind::TrueColor => None,
        };
        let page_count = packed.pages.len() as u32;
        for (number, page) in packed.pages.into_iter().enumerate() {
            *page_bytes += page.pixels.len() as u64;
            let id = BitmapFontPageId::new(first_page + number as u32);
            data = data.page(match bank_zero {
                Some(bank_zero) => BitmapFontPageData::indexed(
                    id,
                    page.size,
                    page.pixels,
                    palettes.engine(bank_zero),
                    BitmapFontColorMode::palette_lookup(GLYPH_MASK),
                )?,
                None => BitmapFontPageData::premultiplied_rgba(id, page.size, page.pixels)?,
            });
        }
        // Each glyph comes from the pages of its own kind: on the other kind's it is blank.
        let own_kind = packed
            .glyphs
            .into_iter()
            .filter(|glyph| kinds != BitmapGlyphKinds::Both || glyph_kind(glyphs, glyph.character) == Some(kind));
        for glyph in own_kind {
            data = data.glyph(
                BitmapGlyph::new(glyph.character)
                    .page(BitmapFontPageId::new(first_page + glyph.page))
                    .source_rect(BitmapGlyphRect::xywh(
                        glyph.corner.x,
                        glyph.corner.y,
                        glyph.size.x,
                        glyph.size.y,
                    )?)
                    .offset_px(glyph.offset.as_vec2())
                    .advance_px(glyph.width as f32 + spacing),
            );
        }
        first_page += page_count;
    }
    Ok((kinds, data.build()?))
}

/// The kind of `character`'s glyph in `glyphs`, when it has one.
fn glyph_kind(glyphs: &GlyphSet, character: char) -> Option<GlyphKind> {
    glyphs.glyph(character).map(GlyphKind::of)
}

/// The face a TrueType font is drawn with.
enum TrueTypeSource {
    /// The content's own file.
    Own(TtfFontData),
    /// A bundled face, standing in for a file the content doesn't have or can't be read.
    Substitute(BundledFace),
}

/// A TrueType font's face, and what to tell of it.
struct TrueTypeRead {
    source: TrueTypeSource,
    report: Option<FontReport>,
}

/// What a font's outlines say, and what is told: a file that can't be read is warned of, one
/// the content doesn't have is mentioned, each with the bundled face drawing it instead, and the
/// program's own font, chosen on purpose for a text content can't name a font for, isn't told of.
fn read_truetype_file(file: &TrueTypeFile) -> TrueTypeRead {
    match file {
        TrueTypeFile::Read { name, bytes } => match TtfFontData::from_bytes(bytes) {
            Ok(face) => TrueTypeRead {
                source: TrueTypeSource::Own(face),
                report: None,
            },
            Err(error) => {
                let substitute = substitute_for(name);
                TrueTypeRead {
                    source: TrueTypeSource::Substitute(substitute),
                    report: Some(FontReport::Warning(format!(
                        "{name}: {error}; its text is drawn with the bundled font, {}",
                        substitute.name()
                    ))),
                }
            }
        },
        TrueTypeFile::Missing { name } => {
            let substitute = substitute_for(name);
            TrueTypeRead {
                source: TrueTypeSource::Substitute(substitute),
                report: Some(FontReport::Information(format!(
                    "{name} isn't in the content; its text is drawn with the bundled font, {}",
                    substitute.name()
                ))),
            }
        }
        TrueTypeFile::HostFont => TrueTypeRead {
            source: TrueTypeSource::Substitute(BundledFace::LiberationSans),
            report: None,
        },
    }
}

/// A TrueType font's name, for messages: its file's, or what the host's own font is.
fn font_name(file: &TrueTypeFile) -> String {
    match file {
        TrueTypeFile::Read { name, .. } | TrueTypeFile::Missing { name } => name.clone(),
        TrueTypeFile::HostFont => "the program's own font".to_string(),
    }
}

/// Tells of `font`'s file as making its engine font would, without making it.
#[cfg(test)]
fn tell_of(font: &TrueTypeFont, reports: &FontReports) {
    if let Some(report) = read_truetype_file(&font.file).report {
        reports.tell(report);
    }
}

#[cfg(test)]
mod tests {
    use mugen_fonts::FontVersion2Definition;
    use mugen_geometry::IVec2;
    use mugen_sprites::{Palette, SpriteId};

    use super::*;
    use crate::views::tests::{sprite_file_with_palette_colors, WrittenSprite};

    /// The kinds of glyph the engine font of an FNT v2 font of one 8-bit glyph holds, in a file
    /// whose one palette has `color_count` colours.
    fn glyph_kinds_with_a_palette_of(color_count: usize) -> BitmapGlyphKinds {
        let glyph = WrittenSprite {
            id: SpriteId::new(0, 'A' as i32),
            width: 2,
            height: 2,
            axis: IVec2::ZERO,
            indices: vec![1; 4],
        };
        let file = sprite_file_with_palette_colors(&[glyph], color_count);
        let definition = FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 2,2\nFile = a.sff\n").unwrap();
        let font = Arc::new(MugenFont::Bitmap(FontFile::from_version2(&definition, &file).unwrap()));
        let mut renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        let mut fonts = ScreenFonts::new(SharedFonts::default());
        let kinds = match fonts.font(&mut renderer, &font).unwrap() {
            ScreenFont::Bitmap { kinds, .. } => *kinds,
            _ => panic!("a bitmap font"),
        };
        fonts.destroy(&mut renderer).unwrap();
        kinds
    }

    /// A glyph whose sprite has another colour depth than its bank's palette is drawn in its own
    /// sprite's palette, as true-colour pixels no bank's palette reaches. Follows Ikemen-GO.
    #[test]
    fn a_glyph_of_another_depth_than_its_banks_palette_is_drawn_in_its_own_colours() {
        assert_eq!(glyph_kinds_with_a_palette_of(16), BitmapGlyphKinds::TrueColor);
        assert_eq!(
            glyph_kinds_with_a_palette_of(Palette::COLOR_COUNT),
            BitmapGlyphKinds::Indexed,
            "of the bank's depth, drawn through the bank"
        );
    }

    /// An FNT v2 font of these letters, each a picture of its own.
    fn font_of(letters: &[char]) -> Arc<MugenFont> {
        let glyphs: Vec<_> = letters
            .iter()
            .map(|&letter| WrittenSprite {
                id: SpriteId::new(0, letter as i32),
                width: 40,
                height: 40,
                axis: IVec2::ZERO,
                indices: vec![1; 40 * 40],
            })
            .collect();
        let file = sprite_file_with_palette_colors(&glyphs, Palette::COLOR_COUNT);
        let definition = FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 40,40\nFile = a.sff\n").unwrap();
        Arc::new(MugenFont::Bitmap(FontFile::from_version2(&definition, &file).unwrap()))
    }

    #[test]
    fn a_font_made_for_some_letters_holds_them_alone_and_writes_no_others() {
        let font = font_of(&['N', 'Y', '~']);
        let mut renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        let mut whole = ScreenFonts::new(SharedFonts::default());
        whole.font(&mut renderer, &font).unwrap();

        let mut fonts = ScreenFonts::new(SharedFonts::default());
        let answer = GlyphCodes::of_text("Y");
        // A letter a call, as the screen it is for is made a share a frame.
        while fonts.read_ahead(&font, 0, answer, 1) {}
        fonts.make(&mut renderer, &font, Flip::default(), 0, answer).unwrap();
        let of_one_letter = fonts.held_bytes();
        assert!(
            of_one_letter > 0 && of_one_letter < whole.held_bytes(),
            "{of_one_letter} bytes, and {} for the whole font",
            whole.held_bytes()
        );
        // A text of that letter uses it; one with another has the font made whole.
        fonts.facing(&mut renderer, &font, Flip::default(), 0, answer).unwrap();
        assert_eq!(fonts.held_bytes(), of_one_letter);
        fonts
            .facing(&mut renderer, &font, Flip::default(), 0, GlyphCodes::of_text("N"))
            .unwrap();
        assert_eq!(fonts.held_bytes(), of_one_letter + whole.held_bytes());
        fonts.destroy(&mut renderer).unwrap();
        whole.destroy(&mut renderer).unwrap();
    }

    fn report(file: TrueTypeFile) -> Option<FontReport> {
        read_truetype_file(&file).report
    }

    fn substitute(file: TrueTypeFile) -> Option<BundledFace> {
        match read_truetype_file(&file).source {
            TrueTypeSource::Own(_) => None,
            TrueTypeSource::Substitute(face) => Some(face),
        }
    }

    #[test]
    fn the_hosts_own_font_is_chosen_without_a_word() {
        assert_eq!(substitute(TrueTypeFile::HostFont), Some(BundledFace::LiberationSans));
        assert_eq!(
            report(TrueTypeFile::HostFont),
            None,
            "no file was asked for, so none is missing"
        );
    }

    #[test]
    fn a_missing_file_is_named_with_the_font_drawing_it() {
        assert_eq!(
            report(TrueTypeFile::Missing {
                name: "font/arial.ttf".to_string()
            }),
            Some(FontReport::Information(
                "font/arial.ttf isn't in the content; its text is drawn with the bundled font, Liberation Sans"
                    .to_string()
            ))
        );
        assert_eq!(
            report(TrueTypeFile::Missing {
                name: "font/msgothic.ttc".to_string()
            }),
            Some(FontReport::Information(
                "font/msgothic.ttc isn't in the content; its text is drawn with the bundled font, BIZ UDGothic"
                    .to_string()
            ))
        );
        assert_eq!(
            substitute(TrueTypeFile::Missing {
                name: "font/verdana.ttf".to_string()
            }),
            Some(BundledFace::LiberationSans),
            "a name the table doesn't know"
        );
    }

    #[test]
    fn a_file_that_cant_be_read_is_warned_of_and_one_that_can_draws_its_text() {
        let broken = TrueTypeFile::Read {
            name: "font/msgothic.ttc".to_string(),
            bytes: b"not a font".as_slice().into(),
        };
        assert_eq!(substitute(broken.clone()), Some(BundledFace::BizUdGothic));
        let Some(FontReport::Warning(message)) = report(broken) else {
            panic!("a warning");
        };
        assert!(message.starts_with("font/msgothic.ttc: "), "{message}");
        assert!(
            message.ends_with("; its text is drawn with the bundled font, BIZ UDGothic"),
            "{message}"
        );

        let good = TrueTypeFile::Read {
            name: "font/good.ttf".to_string(),
            bytes: include_bytes!("../../fonts/LiberationSans-Regular.ttf")
                .as_slice()
                .into(),
        };
        assert_eq!(substitute(good.clone()), None, "the content's own face");
        assert_eq!(report(good), None);
    }

    #[test]
    fn only_letters_the_japanese_face_may_have_need_it() {
        let latin = latin_face();
        assert!(!lacks_japanese_letters(latin, "KUNG FU MAN\nwins!"));
        assert!(lacks_japanese_letters(latin, "カンフーマン"));
        assert!(lacks_japanese_letters(latin, "Round 漢"));
        assert!(!lacks_japanese_letters(latin, "😀"), "the Japanese face has no emoji");
    }

    fn truetype(file: TrueTypeFile) -> TrueTypeFont {
        TrueTypeFont {
            size: mugen_geometry::Size::new(6, 11),
            spacing: mugen_geometry::IVec2::ZERO,
            offset: mugen_geometry::IVec2::ZERO,
            smooth: true,
            file,
        }
    }

    #[test]
    fn each_run_tells_of_its_own_fonts_once() {
        let missing = truetype(TrueTypeFile::Missing {
            name: "font/arial.ttf".to_string(),
        });
        let broken = truetype(TrueTypeFile::Read {
            name: "font/broken.ttf".to_string(),
            bytes: b"not a font".as_slice().into(),
        });
        let host_font = truetype(TrueTypeFile::HostFont);
        // Two runs in one process, as after a reset: each makes its screens' fonts three times.
        let runs = [FontReports::default(), FontReports::default()];
        for reports in &runs {
            for _ in 0..3 {
                for font in [&missing, &broken, &host_font] {
                    tell_of(font, reports);
                }
            }
        }
        for reports in &runs {
            let told = reports.told();
            assert_eq!(told.len(), 2, "{told:?}");
            assert!(told[0].starts_with("font/arial.ttf isn't in the content"), "{told:?}");
            assert!(told[1].starts_with("font/broken.ttf: "), "{told:?}");
        }
    }
}
