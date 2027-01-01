//! [`GlyphPacking`]: a bitmap font's glyphs on pages a GPU can hold.
//!
//! Glyphs are trimmed to their drawn pixels first: an FNT v1 glyph is a column of the font's
//! whole picture, as tall as the picture, and title fonts draw letters hundreds of pixels tall
//! with most rows empty. What is left goes on pages row by row (shelf packing), a new page when
//! one is full, with a transparent gap between glyphs.
//!
//! Where a glyph's drawn pixels go is kept from the pen, not from the glyph's corner: a glyph's
//! axis is drawn at the pen, so trimming and the axis come to one offset, worked out here when the
//! font is loaded, for each way the font can face ([`mirrored_offset`]).
//!
//! Pages hold glyphs of one kind: palette indices, drawn through a bank, or true-colour pixels,
//! drawn as they are. A true-colour glyph is premultiplied as a
//! true-colour sprite is (`true_color.rs`) and sampled linearly, so its page keeps one
//! transparent pixel beside what it draws where the glyph has one, and around that a ring of the
//! glyph's edge pixels, as sampling clamps at the sprite's edge.
//!
//! A text that faces the other way, horizontally, vertically or both, is written with the font
//! packed mirrored: each glyph's drawn pixels copied the other way round, and its offset from the
//! pen as [`mirrored_offset`] says. Only a font some text writes flipped is packed so, once, when
//! that text is made.
//!
//! Where each glyph goes is known without reading it, so its picture is copied to its page as it is
//! decoded, a row at a time: a letter can be a picture as large as the screen, and several are then
//! never held beside their pages, nor made in one frame.

use std::collections::{HashMap, VecDeque};
use std::ops::RangeInclusive;

use engine::prelude::UVec2;
use mugen_animations::Flip;
use mugen_fonts::{Glyph, GlyphPicture, GlyphRow, GlyphRows, GlyphSet};
use mugen_geometry::IVec2;

use crate::images::premultiply::premultiply;

/// Index 0 of a glyph is transparent, and so is a true-colour pixel of alpha 0: a page starts
/// with all its bytes 0.
const TRANSPARENT: u8 = 0;

/// Red, green, blue and alpha.
const TRUE_COLOR_BYTES: usize = 4;

/// Transparent pixels between glyphs on a page, across and down. Text is placed at fractional
/// positions and scales, so a glyph's edge can fall exactly on the middle of an output pixel; the
/// GPU's rounding can then take that pixel's texture coordinate a hair outside the glyph, and with
/// nearest sampling it reads the next texel over. Without a gap that texel is another glyph's
/// edge, and a line of it shows beside the glyph. One pixel is enough: the rounding moves a
/// coordinate by far less than a texel.
const GUTTER: u32 = 1;

/// Which of a font's glyphs pages hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GlyphKind {
    /// Palette indices, a byte a pixel.
    Indexed,
    /// Red, green, blue and alpha, four bytes a pixel.
    TrueColor,
}

impl GlyphKind {
    pub(crate) fn of(glyph: &Glyph) -> Self {
        if glyph.is_true_color() {
            Self::TrueColor
        } else {
            Self::Indexed
        }
    }

    fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Indexed => 1,
            Self::TrueColor => TRUE_COLOR_BYTES,
        }
    }

    /// Pixels kept around each glyph on a page for what sampling reads past its edge: none for an
    /// indexed glyph, drawn with nearest sampling; one for a true-colour glyph, which is sampled
    /// linearly, so a pixel halfway over its edge reads half of the pixel beyond.
    fn sampling_ring(self) -> u32 {
        match self {
            Self::Indexed => 0,
            Self::TrueColor => 1,
        }
    }
}

/// Where a glyph is on its font's pages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PackedGlyph {
    pub(crate) character: char,
    pub(crate) page: u32,
    /// Its drawn pixels on the page.
    pub(crate) corner: UVec2,
    pub(crate) size: UVec2,
    /// Where its drawn pixels start from the pen, in font pixels: where they are in the glyph,
    /// less the glyph's axis, since a glyph's axis is drawn at the pen.
    pub(crate) offset: IVec2,
    /// How wide the glyph is, drawn pixels or not: what moves the pen.
    pub(crate) width: u32,
}

/// A page of glyph pixels, of the kind its [`PackedGlyphs`] holds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct PackedPage {
    pub(crate) size: UVec2,
    pub(crate) pixels: Vec<u8>,
}

/// A font's glyphs of one kind packed on pages, [`GUTTER`] apart. Page 0 starts with one
/// transparent pixel, drawn for glyphs with no pixels of their own, since a glyph needs some
/// rectangle.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct PackedGlyphs {
    pub(crate) kind: GlyphKind,
    pub(crate) pages: Vec<PackedPage>,
    pub(crate) glyphs: Vec<PackedGlyph>,
    /// Characters whose glyph is bigger than any page can be, left out.
    pub(crate) left_out: Vec<char>,
}

impl PackedPage {
    pub(crate) fn pixel_count(&self) -> u64 {
        u64::from(self.size.x) * u64::from(self.size.y)
    }
}

impl PackedGlyphs {
    /// What its pages take.
    pub(crate) fn page_bytes(&self) -> u64 {
        self.pages.iter().map(PackedPage::pixel_count).sum::<u64>() * self.kind.bytes_per_pixel() as u64
    }
}

/// The page being filled.
struct OpenPage {
    pen: UVec2,
    row_height: u32,
    used: UVec2,
}

impl OpenPage {
    /// Page 0, whose first row starts with the blank pixel.
    fn first() -> Self {
        Self {
            pen: UVec2::new(1 + GUTTER, 0),
            row_height: 1,
            used: UVec2::ONE,
        }
    }

    fn empty() -> Self {
        Self {
            pen: UVec2::ZERO,
            row_height: 0,
            used: UVec2::ZERO,
        }
    }
}

/// Where the drawn pixels of a glyph start from the pen along an axis, `size` of them starting
/// `trim` pixels in from the glyph's corner, its axis `axis` pixels in, the glyph mirrored along
/// that axis or not.
///
/// Unmirrored, the glyph's axis is drawn at the pen, so they start `trim - axis` from it.
/// Mirrored, the glyph is moved back from the pen by its axis as it is unmirrored, and mirrored
/// about the corner it then has there: what it draws runs back from that corner as far as it ran
/// on from it, `-(axis + trim + size)` from the pen. Follows Ikemen-GO, which draws a glyph of a
/// text facing the other way at the pen less its axis times its signed scale, the pen moving left
/// to right as it does unmirrored.
fn mirrored_offset(trim: i32, axis: i32, size: u32, mirrored: bool) -> i32 {
    if mirrored {
        -(axis + trim + size as i32)
    } else {
        trim - axis
    }
}

/// Where a glyph's picture is.
#[derive(Clone, Copy)]
enum Place {
    /// It draws nothing.
    Blank,
    /// On a page.
    On {
        page: u32,
        /// The part of it kept, on the page and from the glyph's corner.
        corner: UVec2,
        size: UVec2,
        trim: IVec2,
    },
    /// Nowhere: it is bigger than a texture can be.
    TooBig,
}

/// The pages of a [`GlyphPacking`] being laid out.
struct Packer {
    kind: GlyphKind,
    page_limit: u32,
    texture_limit: u32,
    pages: Vec<OpenPage>,
    /// The page glyphs are being packed on; pages of one big glyph are never it.
    shelf: usize,
    copies: VecDeque<PictureCopy>,
}

impl Packer {
    /// Finds `glyph`'s picture a place, without reading it.
    fn place(&mut self, glyph: &Glyph) -> Place {
        // A true-colour glyph is drawn as its whole sprite, sampled linearly, so the transparent
        // pixel beside a drawn one still shows half of the drawn one when the glyph lands between
        // output pixels: it is held, and kept here.
        let kept = match self.kind {
            GlyphKind::Indexed => glyph.drawn,
            GlyphKind::TrueColor => glyph.held,
        };
        let size = UVec2::new(kept.size.width, kept.size.height);
        if size.min_element() == 0 {
            return Place::Blank;
        }
        // What it takes on its page: the part kept, and its ring.
        let ring = UVec2::splat(self.kind.sampling_ring());
        let space = size + ring * 2;
        if space.max_element() > self.texture_limit {
            return Place::TooBig;
        }
        let (page, space_corner) = self.make_room(space);
        let corner = space_corner + ring;
        self.copies.push_back(PictureCopy {
            glyph: glyph.clone(),
            kept: KeptPart {
                offset: kept.corner - glyph.held.corner,
                size: size.as_ivec2(),
                held: IVec2::new(glyph.held.size.width as i32, glyph.held.size.height as i32),
                ring: ring.x as i32,
            },
            page,
            corner,
            reading: None,
        });
        Place::On {
            page: page as u32,
            corner,
            size,
            trim: kept.corner,
        }
    }

    /// The page and the corner of `space` pixels nothing else takes.
    fn make_room(&mut self, space: UVec2) -> (usize, UVec2) {
        if space.max_element() > self.page_limit {
            let mut own = OpenPage::empty();
            own.used = space;
            self.pages.push(own);
            return (self.pages.len() - 1, UVec2::ZERO);
        }
        let open = &mut self.pages[self.shelf];
        if open.pen.x + space.x > self.page_limit {
            open.pen = UVec2::new(0, open.pen.y + open.row_height + GUTTER);
            open.row_height = 0;
        }
        if open.pen.y + space.y > self.page_limit {
            self.pages.push(OpenPage::empty());
            self.shelf = self.pages.len() - 1;
        }
        let open = &mut self.pages[self.shelf];
        let corner = open.pen;
        open.pen.x += space.x + GUTTER;
        open.row_height = open.row_height.max(space.y);
        open.used = open.used.max(corner + space);
        (self.shelf, corner)
    }

    /// The pages, with nothing on them yet.
    fn blank_pages(&self) -> Vec<PackedPage> {
        let pixel_bytes = self.kind.bytes_per_pixel();
        self.pages
            .iter()
            .map(|page| PackedPage {
                size: page.used,
                pixels: vec![TRANSPARENT; (page.used.x * page.used.y) as usize * pixel_bytes],
            })
            .collect()
    }
}

/// The part of a glyph its page keeps.
#[derive(Clone, Copy)]
struct KeptPart {
    /// Its corner in the part its font holds, and its size.
    offset: IVec2,
    size: IVec2,
    /// The size of the part its font holds.
    held: IVec2,
    /// How many pixels around it go on the page too ([`GlyphKind::sampling_ring`]).
    ring: i32,
}

impl KeptPart {
    /// The rows of the page row `number` of the held part goes on, counted from the kept part's
    /// first: a row of the ring is the glyph's own beside it, or, past the glyph's edge, its edge
    /// row, as sampling clamps to its sprite's edge.
    fn rows_of(&self, number: i32) -> RangeInclusive<i32> {
        let (first, last) = (-self.ring, self.size.y + self.ring - 1);
        let own = number - self.offset.y;
        let from = if number == 0 { first } else { own };
        let to = if number == self.held.y - 1 { last } else { own };
        from.max(first)..=to.min(last)
    }

    /// The part kept of `source`, a row of the held part, and its ring, into `line`.
    fn write_line(&self, source: &[u8], line: &mut [u8], pixel_bytes: usize) {
        let last = self.held.x - 1;
        let first = self.offset.x - self.ring;
        // Where the line is inside the glyph, it is the glyph's own pixels.
        let before = (-first).max(0) as usize;
        let own = &source[first.max(0) as usize * pixel_bytes..];
        let copied = own.len().min(line.len() - before * pixel_bytes);
        line[before * pixel_bytes..][..copied].copy_from_slice(&own[..copied]);
        let edge = |x: i32| &source[x as usize * pixel_bytes..][..pixel_bytes];
        for pixel in line[..before * pixel_bytes].chunks_exact_mut(pixel_bytes) {
            pixel.copy_from_slice(edge(0));
        }
        for pixel in line[before * pixel_bytes + copied..].chunks_exact_mut(pixel_bytes) {
            pixel.copy_from_slice(edge(last));
        }
    }
}

/// A picture to copy onto its page.
struct PictureCopy {
    glyph: Glyph,
    kept: KeptPart,
    page: usize,
    /// Where its kept part goes on the page, inside its ring.
    corner: UVec2,
    /// What is read of it, once it is begun.
    reading: Option<PictureReading>,
}

/// A picture being read as it is copied.
struct PictureReading {
    rows: GlyphRows,
    /// The row of the held part that comes next.
    next: i32,
    /// A row as its page has it, ring included.
    line: Vec<u8>,
}

/// What is left of a share of pixels after a [`PictureCopy`] took from it.
struct PictureProgress {
    finished: bool,
    left: u64,
}

impl PictureCopy {
    /// Copies its next rows onto `page`, each let go of as the next is read, until `pixels` of it
    /// have been read.
    fn advance(&mut self, page: &mut PackedPage, kind: GlyphKind, flip: Flip, pixels: u64) -> PictureProgress {
        let pixel_bytes = kind.bytes_per_pixel();
        let Self {
            glyph,
            kept,
            corner,
            reading,
            ..
        } = self;
        let mut before = reading.as_ref().map_or(0, |reading| reading.rows.decoded_pixels());
        let PictureReading { rows, next, line } = reading.get_or_insert_with(|| PictureReading {
            rows: glyph.rows(),
            next: 0,
            line: vec![TRANSPARENT; (kept.size.x + kept.ring * 2) as usize * pixel_bytes],
        });
        let mut left = pixels;
        loop {
            let read = rows.decoded_pixels();
            left = left.saturating_sub(read - before);
            before = read;
            if left == 0 {
                return PictureProgress { finished: false, left };
            }
            let source = match rows.next_row() {
                Some(GlyphRow::Above) => continue,
                Some(GlyphRow::Held(source)) => source,
                None => return PictureProgress { finished: true, left },
            };
            let targets = kept.rows_of(*next);
            *next += 1;
            if targets.is_empty() {
                continue;
            }
            kept.write_line(source, line, pixel_bytes);
            // As a true-colour sprite's are, since a glyph of an FNT v2 font is a sprite.
            if kind == GlyphKind::TrueColor {
                premultiply(line);
            }
            if flip.horizontal {
                mirror_line(line, pixel_bytes);
            }
            for y in targets {
                let target_y = corner.y as i32 + if flip.vertical { kept.size.y - 1 - y } else { y };
                let target = target_y as usize * page.size.x as usize + (corner.x as i32 - kept.ring) as usize;
                page.pixels[target * pixel_bytes..][..line.len()].copy_from_slice(line);
            }
        }
    }
}

/// Mirrors a row of pixels, left to right.
fn mirror_line(line: &mut [u8], pixel_bytes: usize) {
    line.reverse();
    // Each pixel's own bytes are back in order.
    for pixel in line.chunks_exact_mut(pixel_bytes) {
        pixel.reverse();
    }
}

/// A font's glyphs of one kind being packed: each has its place from the start, and their pictures
/// are read and copied there a share at a time, as one alone may be as large as the screen.
pub(crate) struct GlyphPacking {
    packed: PackedGlyphs,
    flip: Flip,
    /// The pictures left to copy, the first of them perhaps begun.
    copies: VecDeque<PictureCopy>,
}

impl GlyphPacking {
    /// Lays the glyphs of `kind` among `glyphs` out on pages at most `page_limit` pixels on a side,
    /// each mirrored as `flip` says ([`mirrored_offset`]), and reads none of them. A glyph bigger
    /// than that gets a page of its own, up to `texture_limit`; one bigger still is left out. Glyphs
    /// that show the same picture ([`Glyph::picture`]) share its place, and it is read once for all
    /// of them.
    pub(crate) fn new(glyphs: &GlyphSet, kind: GlyphKind, page_limit: u32, texture_limit: u32, flip: Flip) -> Self {
        let mut packer = Packer {
            kind,
            page_limit,
            texture_limit,
            pages: vec![OpenPage::first()],
            shelf: 0,
            copies: VecDeque::new(),
        };
        let mut places: HashMap<GlyphPicture, Place> = HashMap::new();
        let mut packed = Vec::new();
        let mut left_out = Vec::new();
        for (character, glyph) in glyphs.glyphs().filter(|(_, glyph)| GlyphKind::of(glyph) == kind) {
            let place = match glyph.picture() {
                Some(picture) => *places.entry(picture).or_insert_with(|| packer.place(glyph)),
                None => packer.place(glyph),
            };
            let width = glyph.size.width;
            packed.push(match place {
                Place::Blank => PackedGlyph {
                    character,
                    page: 0,
                    corner: UVec2::ZERO,
                    size: UVec2::ONE,
                    offset: IVec2::ZERO,
                    width,
                },
                Place::On {
                    page,
                    corner,
                    size,
                    trim,
                } => PackedGlyph {
                    character,
                    page,
                    corner,
                    size,
                    offset: IVec2::new(
                        mirrored_offset(trim.x, glyph.axis.x, size.x, flip.horizontal),
                        mirrored_offset(trim.y, glyph.axis.y, size.y, flip.vertical),
                    ),
                    width,
                },
                Place::TooBig => {
                    left_out.push(character);
                    continue;
                }
            });
        }
        Self {
            packed: PackedGlyphs {
                kind,
                pages: packer.blank_pages(),
                glyphs: packed,
                left_out,
            },
            flip,
            copies: packer.copies,
        }
    }

    /// Reads and copies the next rows of the pictures, until `pixels` of them have been read: a
    /// picture that can only be read whole is, though larger. Gives what is left of `pixels`: some
    /// only once every picture is on its page.
    pub(crate) fn advance(&mut self, pixels: u64) -> u64 {
        let mut left = pixels;
        while left > 0 {
            let Some(copy) = self.copies.front_mut() else {
                break;
            };
            let page = &mut self.packed.pages[copy.page];
            let progress = copy.advance(page, self.packed.kind, self.flip, left);
            left = progress.left;
            if progress.finished {
                self.copies.pop_front();
            }
        }
        left
    }

    /// The glyphs, where they are or go on the pages.
    pub(crate) fn packed(&self) -> &PackedGlyphs {
        &self.packed
    }

    /// Takes the pixels of page `number`, once every picture is on its page: they are then no longer
    /// held here.
    pub(crate) fn take_page(&mut self, number: usize) -> Option<PackedPage> {
        let page = self.packed.pages.get_mut(number)?;
        Some(PackedPage {
            size: page.size,
            pixels: std::mem::take(&mut page.pixels),
        })
    }
}

#[cfg(test)]
mod tests {
    use mugen_fonts::{FontFile, FontVersion2Definition, GlyphPixels};
    use mugen_geometry::Vec2;
    use mugen_sprites::SpriteId;

    use super::*;
    use crate::views::tests::sprite_file_with;

    /// A font whose glyphs are the given sprites: `(character, width, height, drawn rows)`.
    fn font(glyphs: &[(char, u16, u16, std::ops::Range<u16>)]) -> FontFile {
        let sprites: Vec<_> = glyphs
            .iter()
            .map(|(character, width, height, rows)| {
                let indices: Vec<u8> = (0..*height)
                    .flat_map(|row| (0..*width).map(move |_| u8::from(rows.contains(&row))))
                    .collect();
                (SpriteId::new(0, *character as i32), *width, *height, indices)
            })
            .collect();
        let file = sprite_file_with(&sprites);
        let definition = FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 4,8\nFile = font.sff\n").unwrap();
        FontFile::from_version2(&definition, &file).unwrap()
    }

    /// The glyphs of `kind` among `glyphs`, packed at once.
    fn pack_glyphs(
        glyphs: &GlyphSet,
        kind: GlyphKind,
        page_limit: u32,
        texture_limit: u32,
        flip: Flip,
    ) -> PackedGlyphs {
        let mut packing = GlyphPacking::new(glyphs, kind, page_limit, texture_limit, flip);
        packing.advance(u64::MAX);
        assert!(packing.copies.is_empty());
        packing.packed
    }

    fn pack_glyphs_indexed(font: &FontFile, page_limit: u32, texture_limit: u32) -> PackedGlyphs {
        pack_glyphs(
            font.group_glyphs(0).unwrap(),
            GlyphKind::Indexed,
            page_limit,
            texture_limit,
            Flip::default(),
        )
    }

    #[test]
    fn letters_packed_a_share_at_a_time_are_packed_as_those_packed_at_once() {
        use crate::views::tests::{sprite_file_with_true_color, WrittenTrueColorSprite};
        const SIDE: u16 = 20;
        let letter = |character: char, drawn: std::ops::Range<u16>| WrittenTrueColorSprite {
            id: SpriteId::new(0, character as i32),
            width: SIDE,
            height: SIDE,
            axis: IVec2::ZERO,
            rgba: (0..SIDE * SIDE)
                .flat_map(|at| [at as u8, 200, 90, if drawn.contains(&(at / SIDE)) { 128 } else { 0 }])
                .collect(),
        };
        // One drawn to its edges, one only in its middle, and one that draws nothing.
        let letters = [letter('A', 0..SIDE), letter('B', 8..11), letter('C', 0..0)];
        let file = sprite_file_with_true_color(&[], &letters);
        let definition = FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 4,8\nFile = font.sff\n").unwrap();
        let font = FontFile::from_version2(&definition, &file).unwrap();
        let glyphs = font.group_glyphs(0).unwrap();
        for (character, glyph) in glyphs.glyphs() {
            let (mut rows, mut read) = (glyph.rows(), Vec::new());
            while let Some(row) = rows.next_row() {
                if let GlyphRow::Held(row) = row {
                    read.extend_from_slice(row);
                }
            }
            assert_eq!(
                GlyphPixels::TrueColor { rgba: read.into() },
                glyph.pixels(),
                "{character}"
            );
        }
        for flip in [
            Flip::default(),
            Flip {
                horizontal: true,
                vertical: true,
            },
        ] {
            // Three rows a share, less than any letter: 20 rows of A, and the 12 of B down to the
            // last it holds.
            let mut packing = GlyphPacking::new(glyphs, GlyphKind::TrueColor, 64, 4096, flip);
            let mut shares = 0;
            while !packing.copies.is_empty() {
                packing.advance(u64::from(SIDE) * 3);
                shares += 1;
            }
            assert!((11..=12).contains(&shares), "{shares}");
            let at_once = pack_glyphs(glyphs, GlyphKind::TrueColor, 64, 4096, flip);
            assert_eq!(packing.packed, at_once);
            assert!(at_once.pages[0].pixels.contains(&200u8.div_ceil(2)), "drawn");
        }
    }

    #[test]
    fn glyphs_are_trimmed_to_what_they_draw() {
        let packed = pack_glyphs_indexed(&font(&[('A', 6, 700, 100..140), ('B', 3, 5, 0..0)]), 64, 4096);
        let a = packed.glyphs.iter().find(|glyph| glyph.character == 'A').unwrap();
        assert_eq!(a.size, UVec2::new(6, 40));
        assert_eq!(a.offset, IVec2::new(0, 100));
        assert_eq!(a.width, 6);
        let b = packed.glyphs.iter().find(|glyph| glyph.character == 'B').unwrap();
        assert_eq!(
            (b.page, b.corner, b.size),
            (0, UVec2::ZERO, UVec2::ONE),
            "nothing drawn: the blank pixel"
        );
        assert_eq!(b.width, 3, "it still moves the pen");
        let page = &packed.pages[a.page as usize];
        let at = |x: u32, y: u32| page.pixels[(y * page.size.x + x) as usize];
        assert_eq!(at(a.corner.x, a.corner.y), 1);
        assert_eq!(at(0, 0), 0, "the blank pixel");
    }

    #[test]
    fn a_mirrored_glyph_is_packed_the_other_way_round_and_placed_back_from_the_pen() {
        use crate::views::tests::{sprite_file_written, WrittenSprite};
        // 5 by 4, its axis 1 right and 1 down of its top-left, drawing three pixels of the square
        // at columns 1 and 2, rows 1 and 2: all but its bottom-right.
        let mut indices = vec![0; 5 * 4];
        for (column, row) in [(1, 1), (2, 1), (1, 2)] {
            indices[row * 5 + column] = 1;
        }
        let file = sprite_file_written(&[WrittenSprite {
            id: SpriteId::new(0, 'A' as i32),
            width: 5,
            height: 4,
            axis: IVec2::new(1, 1),
            indices,
        }]);
        let definition = FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 5,4\nFile = font.sff\n").unwrap();
        let font = FontFile::from_version2(&definition, &file).unwrap();
        let packed = |horizontal: bool, vertical: bool| {
            let flip = Flip { horizontal, vertical };
            pack_glyphs(font.group_glyphs(0).unwrap(), GlyphKind::Indexed, 64, 4096, flip).glyphs[0]
        };
        let upright = packed(false, false);
        assert_eq!((upright.offset, upright.size), (IVec2::new(0, 0), UVec2::new(2, 2)));
        // Its axis, drawn at the pen, is its column 1 and row 1, where what it draws starts.
        // Mirrored, it is moved back from the pen by its axis, 1, and mirrored about the corner
        // it has there: what it draws, 1 in from that corner and 2 long, runs back from it to
        // 1 + 1 + 2 = 4 before the pen, across, down or both. Follows Ikemen-GO.
        assert_eq!(packed(true, false).offset, IVec2::new(-4, 0));
        assert_eq!(packed(false, true).offset, IVec2::new(0, -4));
        assert_eq!(packed(true, true).offset, IVec2::new(-4, -4));
        for (horizontal, vertical) in [(false, false), (true, false), (false, true), (true, true)] {
            let flip = Flip { horizontal, vertical };
            let glyphs = pack_glyphs(font.group_glyphs(0).unwrap(), GlyphKind::Indexed, 64, 4096, flip);
            let glyph = glyphs.glyphs[0];
            let page = &glyphs.pages[glyph.page as usize];
            let at = |x: u32, y: u32| page.pixels[((glyph.corner.y + y) * page.size.x + glyph.corner.x + x) as usize];
            let drawn: Vec<u8> = (0..2)
                .flat_map(|y| (0..2).map(move |x| (x, y)))
                .map(|(x, y)| at(x, y))
                .collect();
            // The blank pixel is where the bottom-right one goes, mirrored as the glyph is.
            let blank = match (horizontal, vertical) {
                (false, false) => 3,
                (true, false) => 2,
                (false, true) => 1,
                (true, true) => 0,
            };
            let expected: Vec<u8> = (0..4).map(|index| u8::from(index != blank)).collect();
            assert_eq!(drawn, expected, "{flip:?}");
        }
    }

    #[test]
    fn letters_linked_to_one_picture_share_its_place_and_keep_their_own_axis() {
        use crate::views::tests::sprite_file_bytes_of_sizes;
        // Where an SFF v2 file keeps what makes its second sprite a link to its first, its axis
        // 2 pixels in: after a header of 512 bytes and one sprite's node of 28.
        const SECOND_SPRITE: usize = 512 + 28;
        const AXIS_X: usize = SECOND_SPRITE + 8;
        const LINKED_INDEX: usize = SECOND_SPRITE + 12;
        const DATA_LENGTH: usize = SECOND_SPRITE + 20;
        let letters = ['A', 'B', 'C'].map(|letter| (SpriteId::new(0, letter as i32), 6, 4));
        let mut bytes = sprite_file_bytes_of_sizes(&letters);
        bytes[AXIS_X..][..2].copy_from_slice(&2u16.to_le_bytes());
        bytes[LINKED_INDEX..][..2].copy_from_slice(&0u16.to_le_bytes());
        bytes[DATA_LENGTH..][..4].copy_from_slice(&0u32.to_le_bytes());
        let file = mugen_sprites::SpriteFile::parse(bytes.into()).unwrap();
        let definition = FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 6,4\nFile = font.sff\n").unwrap();
        let packed = pack_glyphs_indexed(&FontFile::from_version2(&definition, &file).unwrap(), 64, 4096);
        let [a, b, c] = [0, 1, 2].map(|index| packed.glyphs[index]);
        assert_eq!((a.page, a.corner, a.size), (b.page, b.corner, b.size), "one place");
        assert_eq!((a.offset, b.offset), (IVec2::ZERO, IVec2::new(-2, 0)));
        assert_ne!(a.corner, c.corner, "another picture, though it looks the same");
    }

    #[test]
    fn glyphs_fill_pages_and_spill_onto_new_ones() {
        let glyphs: Vec<_> = ('A'..='J').map(|character| (character, 30, 30, 0..30)).collect();
        let packed = pack_glyphs_indexed(&font(&glyphs), 64, 4096);
        // Two 30-pixel glyphs fit in a 64-pixel row, beside page 0's blank pixel too, and two
        // rows fill a page: ten glyphs take three pages.
        assert_eq!(packed.pages.len(), 3);
        assert!(packed.pages.iter().all(|page| page.size.x <= 64 && page.size.y <= 64));
        for glyph in &packed.glyphs {
            let page = &packed.pages[glyph.page as usize];
            assert!(glyph.corner.x + glyph.size.x <= page.size.x && glyph.corner.y + glyph.size.y <= page.size.y);
        }
    }

    /// Whether every pixel next to `glyph`'s rectangle on its page, across, down or corner to
    /// corner, is transparent.
    fn ringed_by_nothing(packed: &PackedGlyphs, glyph: &PackedGlyph) -> bool {
        let page = &packed.pages[glyph.page as usize];
        let low = glyph.corner.as_ivec2() - IVec2::ONE;
        let high = (glyph.corner + glyph.size).as_ivec2();
        (low.y..=high.y).all(|y| {
            (low.x..=high.x).all(|x| {
                let inside = x > low.x && x < high.x && y > low.y && y < high.y;
                let off_page = x < 0 || y < 0 || x >= page.size.x as i32 || y >= page.size.y as i32;
                inside || off_page || page.pixels[(y * page.size.x as i32 + x) as usize] == TRANSPARENT
            })
        })
    }

    #[test]
    fn a_transparent_gap_parts_every_glyph_from_the_next() {
        // Glyphs that draw every pixel, wrapping onto a second row and a second page.
        let mut glyphs: Vec<_> = ('A'..='P').map(|character| (character, 9, 7, 0..7)).collect();
        glyphs.push(('Z', 2, 2, 0..0));
        let packed = pack_glyphs_indexed(&font(&glyphs), 32, 4096);
        assert!(packed.pages.len() > 1, "{:?}", packed.pages.len());
        assert!(packed.glyphs.iter().any(|glyph| glyph.page == 0 && glyph.corner.y > 0));
        for glyph in &packed.glyphs {
            assert!(ringed_by_nothing(&packed, glyph), "{glyph:?}");
        }
    }

    #[test]
    fn a_glyph_bigger_than_a_page_gets_its_own_and_one_bigger_than_a_texture_none() {
        let packed = pack_glyphs_indexed(&font(&[('A', 100, 10, 0..10), ('B', 300, 10, 0..10)]), 64, 200);
        let a = packed.glyphs.iter().find(|glyph| glyph.character == 'A').unwrap();
        assert_eq!(packed.pages[a.page as usize].size, UVec2::new(100, 10));
        assert_eq!(packed.left_out, ['B']);
    }

    #[test]
    fn a_true_color_glyph_keeps_what_linear_sampling_reads_around_it() {
        use crate::views::tests::{sprite_file_with_true_color, WrittenTrueColorSprite};
        const RED: [u8; 4] = [200, 30, 40, 255];
        const BLUE_CLEAR: [u8; 4] = [10, 20, 250, 0];
        // 3 by 2: one opaque pixel in the top-left corner, the rest fully transparent.
        let rgba = [RED, BLUE_CLEAR, BLUE_CLEAR, BLUE_CLEAR, BLUE_CLEAR, BLUE_CLEAR].concat();
        let file = sprite_file_with_true_color(
            &[],
            &[WrittenTrueColorSprite {
                id: SpriteId::new(0, 'A' as i32),
                width: 3,
                height: 2,
                axis: IVec2::ZERO,
                rgba,
            }],
        );
        let definition = FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 3,2\nFile = font.sff\n").unwrap();
        let font = FontFile::from_version2(&definition, &file).unwrap();
        let packed = pack_glyphs(
            font.group_glyphs(0).unwrap(),
            GlyphKind::TrueColor,
            64,
            4096,
            Flip::default(),
        );
        let glyph = packed.glyphs[0];
        // What it draws and one transparent pixel right of and below it, which the glyph has.
        assert_eq!((glyph.size, glyph.offset), (UVec2::new(2, 2), IVec2::ZERO));
        let page = &packed.pages[glyph.page as usize];
        let at = |x: i32, y: i32| {
            let at = (((glyph.corner.y as i32 + y) * page.size.x as i32 + glyph.corner.x as i32 + x) * 4) as usize;
            <[u8; 4]>::try_from(&page.pixels[at..at + 4]).unwrap()
        };
        assert_eq!(at(0, 0), RED);
        assert_eq!(
            [at(1, 0), at(0, 1), at(1, 1)],
            [[0; 4]; 3],
            "transparent, so premultiplied to nothing, whatever colour it held"
        );
        // Past the glyph's left and top edges, its edge pixels, as sampling clamps there.
        assert_eq!([at(-1, 0), at(0, -1), at(-1, -1)], [RED; 3]);
        // Past the part kept but inside the glyph: the glyph's own transparent pixel.
        assert_eq!(at(2, 0), [0; 4]);
    }

    /// Red, green, blue and alpha, each from 0 to 1.
    type Sample = [f32; 4];

    /// How far apart [`engine_and_expected`] samples, in texels.
    const SAMPLE_STEP: f32 = 0.25;

    /// A linear sample at `at`, in texels from the top-left corner of the first, from `texel`,
    /// as a GPU takes one: the four texels around it, by how near their centres are.
    fn linear_sample(texel: impl Fn(i32, i32) -> Sample, at: Vec2) -> Sample {
        let from_centres = at - Vec2::splat(0.5);
        let low = from_centres.floor();
        let weight = from_centres - low;
        let corner = low.as_ivec2();
        let mut sample = [0.0; 4];
        for (step, share) in [
            (IVec2::new(0, 0), (1.0 - weight.x) * (1.0 - weight.y)),
            (IVec2::new(1, 0), weight.x * (1.0 - weight.y)),
            (IVec2::new(0, 1), (1.0 - weight.x) * weight.y),
            (IVec2::new(1, 1), weight.x * weight.y),
        ] {
            let at = corner + step;
            for (channel, value) in sample.iter_mut().zip(texel(at.x, at.y)) {
                *channel += value * share;
            }
        }
        sample
    }

    fn to_sample(pixel: &[u8]) -> Sample {
        [0, 1, 2, 3].map(|channel| f32::from(pixel[channel]) / 255.0)
    }

    /// A sample this close to the expected one is the same: premultiplying rounds each colour to
    /// a whole level, at most one off the exact product.
    const ONE_LEVEL: f32 = 1.0 / 255.0 + 1e-5;

    /// The one true-colour glyph of `width` by `height` `pixels`, row by row, with its axis at
    /// its top-left corner, packed.
    fn packed_true_color_glyph(width: u16, height: u16, pixels: &[[u8; 4]]) -> PackedGlyphs {
        use crate::views::tests::{sprite_file_with_true_color, WrittenTrueColorSprite};
        let file = sprite_file_with_true_color(
            &[],
            &[WrittenTrueColorSprite {
                id: SpriteId::new(0, 'A' as i32),
                width,
                height,
                axis: IVec2::ZERO,
                rgba: pixels.concat(),
            }],
        );
        let definition = FontVersion2Definition::from_bytes(
            format!("[FNT v2]\n[Def]\nSize = {width},{height}\nFile = font.sff\n").as_bytes(),
        )
        .unwrap();
        let font = FontFile::from_version2(&definition, &file).unwrap();
        pack_glyphs(
            font.group_glyphs(0).unwrap(),
            GlyphKind::TrueColor,
            64,
            4096,
            Flip::default(),
        )
    }

    /// Linear samples a [`SAMPLE_STEP`] apart over the rectangle a packed true-colour glyph draws,
    /// taken from its page as the engine takes them, each beside the sample expected there: the
    /// glyph's own pixels, each colour multiplied by its alpha, sampled linearly and clamped at
    /// the glyph's edge.
    fn engine_and_expected(width: u16, height: u16, pixels: &[[u8; 4]]) -> Vec<(Vec2, Sample, Sample)> {
        let packed = packed_true_color_glyph(width, height, pixels);
        let glyph = packed.glyphs[0];
        let page = &packed.pages[glyph.page as usize];
        let on_page = |x: i32, y: i32| {
            let at = IVec2::new(glyph.corner.x as i32 + x, glyph.corner.y as i32 + y);
            let at = (at.y as usize * page.size.x as usize + at.x as usize) * 4;
            to_sample(&page.pixels[at..at + 4])
        };
        // With its axis at its corner, where the drawn rectangle starts in the glyph.
        let start = glyph.offset;
        let in_glyph = |x: i32, y: i32| {
            let at = (start + IVec2::new(x, y)).clamp(IVec2::ZERO, IVec2::new(width as i32 - 1, height as i32 - 1));
            let [red, green, blue, alpha] = to_sample(&pixels[(at.y * width as i32 + at.x) as usize]);
            [red * alpha, green * alpha, blue * alpha, alpha]
        };
        let steps = (glyph.size.as_vec2() / SAMPLE_STEP).as_uvec2();
        let mut samples = Vec::new();
        for y in 0..=steps.y {
            for x in 0..=steps.x {
                let at = Vec2::new(x as f32, y as f32) * SAMPLE_STEP;
                samples.push((at, linear_sample(on_page, at), linear_sample(in_glyph, at)));
            }
        }
        samples
    }

    fn assert_samples_alike(samples: &[(Vec2, Sample, Sample)], case: &str) {
        for (at, engine, expected) in samples {
            let alike = engine
                .iter()
                .zip(expected)
                .all(|(engine, expected)| (engine - expected).abs() <= ONE_LEVEL);
            assert!(alike, "{case} at {at}: {engine:?} for {expected:?}");
        }
    }

    /// Two colours without blue, and a transparent blue, so that any blue sampled comes from a
    /// transparent pixel's colour.
    const OPAQUE_RED: [u8; 4] = [200, 30, 0, 255];
    const OPAQUE_GREEN: [u8; 4] = [20, 220, 0, 255];
    const CLEAR_BLUE: [u8; 4] = [10, 20, 250, 0];

    #[test]
    fn sampling_around_a_lone_opaque_pixel_fades_it_into_nothing() {
        let mut pixels = [CLEAR_BLUE; 9];
        pixels[4] = OPAQUE_RED;
        assert_samples_alike(&engine_and_expected(3, 3, &pixels), "a lone pixel");
    }

    #[test]
    fn sampling_beside_a_transparent_pixel_between_two_colours_mixes_neither_into_it() {
        let pixels = [OPAQUE_RED, CLEAR_BLUE, OPAQUE_GREEN];
        let samples = engine_and_expected(3, 1, &pixels);
        assert_samples_alike(&samples, "between two colours");
        // Halfway between red and the transparent pixel: half of red, and none of its blue.
        let (_, halfway, _) = samples.iter().find(|(at, _, _)| *at == Vec2::new(1.0, 0.5)).unwrap();
        assert!((halfway[0] - 100.0 / 255.0).abs() <= ONE_LEVEL, "{halfway:?}");
        assert_eq!(halfway[2], 0.0, "{halfway:?}");
    }

    #[test]
    fn sampling_between_pixels_of_different_alpha_mixes_their_colours_by_alpha() {
        let pixels = [
            [4, 10, 255, 191],
            [255, 200, 0, 128],
            [10, 4, 128, 127],
            [90, 180, 30, 64],
        ];
        assert_samples_alike(&engine_and_expected(2, 2, &pixels), "different alphas");
        // Each colour is multiplied by its alpha once, as a true-colour sprite's is.
        let packed = packed_true_color_glyph(2, 2, &pixels);
        let glyph = packed.glyphs[0];
        let page = &packed.pages[glyph.page as usize];
        let first = ((glyph.corner.y * page.size.x + glyph.corner.x) * 4) as usize;
        assert_eq!(page.pixels[first..first + 4], [3, 7, 191, 191]);
    }
}
