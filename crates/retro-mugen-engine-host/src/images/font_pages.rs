//! [`pack_glyphs`]: a bitmap font's glyphs on pages a GPU can hold.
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
//! drawn as they are. A font's glyphs of the other kind are packed as the blank pixel, so they
//! move the pen as they do and draw nothing there. A true-colour glyph is premultiplied as a
//! true-colour sprite is (`true_color.rs`) and sampled linearly, so its page keeps one
//! transparent pixel beside what it draws where the glyph has one, and around that a ring of the
//! glyph's edge pixels, as sampling clamps at the sprite's edge.
//!
//! A text that faces the other way, horizontally, vertically or both, is written with the font
//! packed mirrored: each glyph's drawn pixels copied the other way round, and its offset from the
//! pen as [`mirrored_offset`] says. Only a font some text writes flipped is packed so, once, when
//! that text is made.

use std::collections::HashMap;

use engine::prelude::UVec2;
use mugen_animations::Flip;
use mugen_fonts::{Glyph, GlyphCodes, GlyphPicture, GlyphPixels, GlyphSet};
use mugen_geometry::IVec2;

use crate::images::premultiply::premultiply;

/// Index 0 of a glyph is transparent, and so is a true-colour pixel of alpha 0: a page starts
/// with all its bytes 0.
const TRANSPARENT: u8 = 0;

/// Red, green, blue and alpha.
const TRUE_COLOR_BYTES: usize = 4;
/// Where a true-colour pixel's alpha is among its bytes.
const ALPHA_BYTE: usize = 3;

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

/// A glyph's bytes: one a pixel when indexed, four when true-colour.
fn glyph_bytes(pixels: &GlyphPixels) -> &[u8] {
    match pixels {
        GlyphPixels::Indexed { indices } => indices,
        GlyphPixels::TrueColor { rgba } => rgba,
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
/// rectangle, and for glyphs of the other kind.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct PackedGlyphs {
    pub(crate) kind: GlyphKind,
    pub(crate) pages: Vec<PackedPage>,
    pub(crate) glyphs: Vec<PackedGlyph>,
    /// Characters whose glyph is bigger than any page can be, left out.
    pub(crate) left_out: Vec<char>,
}

/// The pixels a glyph draws: their rectangle within the part of it its font holds.
struct DrawnPart {
    offset: UVec2,
    size: UVec2,
}

/// The smallest rectangle holding every pixel `pixels` draws; `None` when it draws none. An
/// indexed pixel draws unless it is index 0, a true-colour one unless its alpha is 0.
fn drawn_part(pixels: &GlyphPixels, kind: GlyphKind, width: u32) -> Option<DrawnPart> {
    if width == 0 {
        return None;
    }
    let pixel_bytes = kind.bytes_per_pixel();
    let mut lowest = UVec2::MAX;
    let mut highest = UVec2::ZERO;
    for (row, line) in glyph_bytes(pixels)
        .chunks_exact(width as usize * pixel_bytes)
        .enumerate()
    {
        for (column, pixel) in line.chunks_exact(pixel_bytes).enumerate() {
            let drawn = match kind {
                GlyphKind::Indexed => pixel[0] != TRANSPARENT,
                GlyphKind::TrueColor => pixel[ALPHA_BYTE] != TRANSPARENT,
            };
            if drawn {
                let at = UVec2::new(column as u32, row as u32);
                lowest = lowest.min(at);
                highest = highest.max(at);
            }
        }
    }
    (lowest != UVec2::MAX).then(|| DrawnPart {
        offset: lowest,
        size: highest - lowest + UVec2::ONE,
    })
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

/// The part of a glyph its page keeps, from the part it draws, both within the part its font holds,
/// which is `glyph_size`: that part, and for a true-colour
/// glyph one more pixel each way the glyph has one. A true-colour glyph is drawn as its whole
/// sprite, sampled linearly, so the transparent pixel beside a drawn one still shows half of the
/// drawn one when the glyph lands between output pixels.
fn kept_part(drawn: DrawnPart, kind: GlyphKind, glyph_size: UVec2) -> DrawnPart {
    match kind {
        GlyphKind::Indexed => drawn,
        GlyphKind::TrueColor => {
            let low = drawn.offset.saturating_sub(UVec2::ONE);
            let high = (drawn.offset + drawn.size + UVec2::ONE).min(glyph_size);
            DrawnPart {
                offset: low,
                size: high - low,
            }
        }
    }
}

/// A true-colour glyph's pixels as they are sampled: each colour multiplied by its alpha, as a
/// true-colour sprite's are, since a glyph of an FNT v2 font is a sprite. Made as the font is
/// packed.
fn premultiplied(rgba: &[u8]) -> Vec<u8> {
    let mut pixels = rgba.to_vec();
    premultiply(&mut pixels);
    pixels
}

/// The pixels of one font's pictures, read before the font is packed.
pub(crate) type ReadPictures = HashMap<GlyphPicture, GlyphPixels>;

/// Reads the pictures of `letters` among `glyphs` that draw something into `read`, from the glyph
/// numbered `next` on, until those read have `pixels` or more: a larger one is still read. Gives the number of the
/// next, `None` when no glyph is left.
pub(crate) fn read_pictures(
    glyphs: &GlyphSet,
    letters: GlyphCodes,
    read: &mut ReadPictures,
    next: usize,
    pixels: u64,
) -> Option<usize> {
    let mut read_now = 0;
    let wanted = glyphs.glyphs().filter(|(character, _)| letters.contains(*character));
    for (number, (_, glyph)) in wanted.enumerate().skip(next) {
        if read_now >= pixels {
            return Some(number);
        }
        let Some(picture) = glyph.picture() else {
            continue;
        };
        if glyph.held.size.width == 0 || glyph.held.size.height == 0 || read.contains_key(&picture) {
            continue;
        }
        read.insert(picture, glyph.pixels());
        read_now += u64::from(glyph.size.width) * u64::from(glyph.size.height);
    }
    None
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

/// A picture to copy onto its page.
struct PictureCopy {
    /// Read once, `held` large.
    pixels: GlyphPixels,
    held: UVec2,
    kept: DrawnPart,
    page: usize,
    corner: UVec2,
}

/// The pages of [`pack_glyphs`] being filled.
struct Packer {
    kind: GlyphKind,
    page_limit: u32,
    texture_limit: u32,
    pages: Vec<OpenPage>,
    /// The page glyphs are being packed on; pages of one big glyph are never it.
    shelf: usize,
    copies: Vec<PictureCopy>,
}

impl Packer {
    /// Reads `glyph`'s picture, unless it is among those `read`, and finds it a place.
    fn place(&mut self, glyph: &Glyph, read: &mut ReadPictures) -> Place {
        let held = UVec2::new(glyph.held.size.width, glyph.held.size.height);
        let pixels = glyph
            .picture()
            .and_then(|picture| read.remove(&picture))
            .unwrap_or_else(|| glyph.pixels());
        let Some(drawn) = drawn_part(&pixels, self.kind, held.x) else {
            return Place::Blank;
        };
        let kept = kept_part(drawn, self.kind, held);
        let size = kept.size;
        // What it takes on its page: the part kept, and its ring.
        let ring = UVec2::splat(self.kind.sampling_ring());
        let space = size + ring * 2;
        if space.max_element() > self.texture_limit {
            return Place::TooBig;
        }
        let (page, space_corner) = self.make_room(space);
        let corner = space_corner + ring;
        let trim = glyph.held.corner + kept.offset.as_ivec2();
        self.copies.push(PictureCopy {
            pixels,
            held,
            kept,
            page,
            corner,
        });
        Place::On {
            page: page as u32,
            corner,
            size,
            trim,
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

    /// The pages, every picture copied where it was placed, mirrored as `flip` says.
    fn into_pages(self, flip: Flip) -> Vec<PackedPage> {
        let pixel_bytes = self.kind.bytes_per_pixel();
        let mut pages: Vec<_> = self
            .pages
            .iter()
            .map(|page| PackedPage {
                size: page.used,
                pixels: vec![TRANSPARENT; (page.used.x * page.used.y) as usize * pixel_bytes],
            })
            .collect();
        // Each picture is let go of once copied: a large font's together take much memory.
        for copy in self.copies {
            copy.write(&mut pages[copy.page], self.kind, flip);
        }
        pages
    }
}

impl PictureCopy {
    fn write(&self, page: &mut PackedPage, kind: GlyphKind, flip: Flip) {
        let pixel_bytes = kind.bytes_per_pixel();
        let ring = kind.sampling_ring() as i32;
        let source_pixels = match &self.pixels {
            GlyphPixels::Indexed { indices } => std::borrow::Cow::Borrowed(&indices[..]),
            GlyphPixels::TrueColor { rgba } => std::borrow::Cow::Owned(premultiplied(rgba)),
        };
        let kept = &self.kept;
        let row_bytes = |width: u32| width as usize * pixel_bytes;
        let mut line = vec![TRANSPARENT; row_bytes(kept.size.x + ring as u32 * 2)];
        // The part kept and its ring, each pixel of the ring the glyph's own beside it, or, past
        // the glyph's edge, its edge pixel, as sampling clamps to its sprite's edge.
        for y in -ring..kept.size.y as i32 + ring {
            let source_y = (kept.offset.y as i32 + y).clamp(0, self.held.y as i32 - 1);
            let source = &source_pixels[source_y as usize * row_bytes(self.held.x)..][..row_bytes(self.held.x)];
            self.write_line(source, &mut line, pixel_bytes, ring);
            if flip.horizontal {
                mirror_line(&mut line, pixel_bytes);
            }
            let target_y = self.corner.y as i32 + if flip.vertical { kept.size.y as i32 - 1 - y } else { y };
            let target = target_y as usize * row_bytes(page.size.x) + row_bytes(self.corner.x - ring as u32);
            page.pixels[target..target + line.len()].copy_from_slice(&line);
        }
    }

    /// The part kept of `source`, a row of the glyph, and its ring, into `line`.
    fn write_line(&self, source: &[u8], line: &mut [u8], pixel_bytes: usize, ring: i32) {
        let last = self.held.x as i32 - 1;
        let first = self.kept.offset.x as i32 - ring;
        // Where the line is inside the glyph, it is the glyph's own pixels.
        let before = (-first).max(0) as usize;
        let own = (first.max(0) as usize * pixel_bytes)..;
        let own = &source[own];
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

/// Mirrors a row of pixels, left to right.
fn mirror_line(line: &mut [u8], pixel_bytes: usize) {
    line.reverse();
    // Each pixel's own bytes are back in order.
    for pixel in line.chunks_exact_mut(pixel_bytes) {
        pixel.reverse();
    }
}

/// Packs the glyphs of `kind` among `glyphs` on pages at most `page_limit` pixels on a side, each mirrored
/// as `flip` says ([`mirrored_offset`]). A glyph bigger than that gets a page of its own, up to
/// `texture_limit`; one bigger still is left out. Its glyphs of the other kind are the blank
/// pixel, as wide as they are. Glyphs that show the same picture ([`Glyph::picture`]) share its
/// place, and it is read once for all of them. Those already `read` aren't read again.
pub(crate) fn pack_glyphs(
    glyphs: &GlyphSet,
    read: &mut ReadPictures,
    kind: GlyphKind,
    page_limit: u32,
    texture_limit: u32,
    flip: Flip,
) -> PackedGlyphs {
    let mut packer = Packer {
        kind,
        page_limit,
        texture_limit,
        pages: vec![OpenPage::first()],
        shelf: 0,
        copies: Vec::new(),
    };
    let mut places: HashMap<GlyphPicture, Place> = HashMap::new();
    let mut packed = Vec::new();
    let mut left_out = Vec::new();
    for (character, glyph) in glyphs.glyphs() {
        let place = if GlyphKind::of(glyph) != kind {
            Place::Blank
        } else if let Some(picture) = glyph.picture() {
            *places.entry(picture).or_insert_with(|| packer.place(glyph, read))
        } else {
            packer.place(glyph, read)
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
    PackedGlyphs {
        kind,
        pages: packer.into_pages(flip),
        glyphs: packed,
        left_out,
    }
}

#[cfg(test)]
mod tests {
    use mugen_fonts::{FontFile, FontVersion2Definition};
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

    fn pack_glyphs_indexed(font: &FontFile, page_limit: u32, texture_limit: u32) -> PackedGlyphs {
        pack_glyphs(
            font.group_glyphs(0).unwrap(),
            &mut ReadPictures::new(),
            GlyphKind::Indexed,
            page_limit,
            texture_limit,
            Flip::default(),
        )
    }

    #[test]
    fn letters_read_a_few_at_a_time_are_packed_as_those_read_at_once() {
        let font = font(&[
            ('A', 6, 10, 2..5),
            ('B', 3, 5, 0..0),
            ('C', 4, 8, 1..8),
            ('D', 7, 7, 0..7),
        ]);
        let glyphs = font.group_glyphs(0).unwrap();
        let (mut read, mut next, mut calls) = (ReadPictures::new(), Some(0), 0);
        while let Some(from) = next {
            next = read_pictures(glyphs, GlyphCodes::ALL, &mut read, from, 1);
            calls += 1;
        }
        // A letter a call, and B, which draws nothing, isn't read.
        assert_eq!((read.len(), calls), (3, 3));
        let ahead = pack_glyphs(glyphs, &mut read, GlyphKind::Indexed, 64, 4096, Flip::default());
        assert!(read.is_empty(), "each is used, and let go of");
        let at_once = pack_glyphs_indexed(&font, 64, 4096);
        let pages = |packed: &PackedGlyphs| -> Vec<_> {
            packed
                .pages
                .iter()
                .map(|page| (page.size, page.pixels.clone()))
                .collect()
        };
        let places = |packed: &PackedGlyphs| -> Vec<_> {
            let glyphs = packed.glyphs.iter();
            glyphs
                .map(|glyph| (glyph.character, glyph.page, glyph.corner, glyph.size, glyph.offset))
                .collect()
        };
        assert_eq!(pages(&ahead), pages(&at_once));
        assert_eq!(places(&ahead), places(&at_once));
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
            pack_glyphs(
                font.group_glyphs(0).unwrap(),
                &mut ReadPictures::new(),
                GlyphKind::Indexed,
                64,
                4096,
                flip,
            )
            .glyphs[0]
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
            let glyphs = pack_glyphs(
                font.group_glyphs(0).unwrap(),
                &mut ReadPictures::new(),
                GlyphKind::Indexed,
                64,
                4096,
                flip,
            );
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
            &mut ReadPictures::new(),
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
            &mut ReadPictures::new(),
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
