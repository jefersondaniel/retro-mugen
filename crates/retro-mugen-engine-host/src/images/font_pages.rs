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

use engine::prelude::UVec2;
use mugen_animations::Flip;
use mugen_fonts::{Glyph, GlyphPixels, GlyphSet};
use mugen_geometry::IVec2;

use crate::images::true_color::premultiply;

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
/// true-colour sprite's are, since a glyph of an FNT v2 font is a sprite. Made once, as the font
/// is packed.
fn premultiplied(rgba: &[u8]) -> Vec<u8> {
    let mut pixels = rgba.to_vec();
    premultiply(&mut pixels);
    pixels
}

/// Packs the glyphs of `kind` among `glyphs` on pages at most `page_limit` pixels on a side, each mirrored
/// as `flip` says ([`mirrored_offset`]). A glyph bigger than that gets a page of its own, up to
/// `texture_limit`; one bigger still is left out. Its glyphs of the other kind are the blank
/// pixel, as wide as they are.
pub(crate) fn pack_glyphs(
    glyphs: &GlyphSet,
    kind: GlyphKind,
    page_limit: u32,
    texture_limit: u32,
    flip: Flip,
) -> PackedGlyphs {
    let mut packed = PackedGlyphs {
        kind,
        pages: Vec::new(),
        glyphs: Vec::new(),
        left_out: Vec::new(),
    };
    let ring = UVec2::splat(kind.sampling_ring());
    // Glyph pixels to copy, by glyph: the pixels, read once, the part of them kept, and their page.
    let mut copies: Vec<(usize, GlyphPixels, DrawnPart, u32)> = Vec::new();
    let mut pages: Vec<OpenPage> = vec![OpenPage::first()];
    // The page glyphs are being packed on; pages of one big glyph are never it.
    let mut shelf = 0;
    for (character, glyph) in glyphs.glyphs() {
        let drawn = (GlyphKind::of(glyph) == kind)
            .then(|| glyph.pixels())
            .and_then(|pixels| drawn_part(&pixels, kind, glyph.held.size.width).map(|drawn| (pixels, drawn)));
        let Some((pixels, drawn)) = drawn else {
            packed.glyphs.push(PackedGlyph {
                character,
                page: 0,
                corner: UVec2::ZERO,
                size: UVec2::ONE,
                offset: IVec2::ZERO,
                width: glyph.size.width,
            });
            continue;
        };
        let kept = kept_part(drawn, kind, UVec2::new(glyph.held.size.width, glyph.held.size.height));
        let size = kept.size;
        // What it takes on its page: the part kept, and its ring.
        let space = size + ring * 2;
        let (page, space_corner) = if space.x > page_limit || space.y > page_limit {
            if space.x > texture_limit || space.y > texture_limit {
                packed.left_out.push(character);
                continue;
            }
            let mut own = OpenPage::empty();
            own.used = space;
            pages.push(own);
            (pages.len() - 1, UVec2::ZERO)
        } else {
            let open = &mut pages[shelf];
            if open.pen.x + space.x > page_limit {
                open.pen = UVec2::new(0, open.pen.y + open.row_height + GUTTER);
                open.row_height = 0;
            }
            if open.pen.y + space.y > page_limit {
                pages.push(OpenPage::empty());
                shelf = pages.len() - 1;
            }
            let open = &mut pages[shelf];
            let corner = open.pen;
            open.pen.x += space.x + GUTTER;
            open.row_height = open.row_height.max(space.y);
            open.used = open.used.max(corner + space);
            (shelf, corner)
        };
        let trim = glyph.held.corner + kept.offset.as_ivec2();
        packed.glyphs.push(PackedGlyph {
            character,
            page: page as u32,
            corner: space_corner + ring,
            size,
            offset: IVec2::new(
                mirrored_offset(trim.x, glyph.axis.x, size.x, flip.horizontal),
                mirrored_offset(trim.y, glyph.axis.y, size.y, flip.vertical),
            ),
            width: glyph.size.width,
        });
        copies.push((packed.glyphs.len() - 1, pixels, kept, page as u32));
    }
    let pixel_bytes = kind.bytes_per_pixel();
    packed.pages = pages
        .iter()
        .map(|page| PackedPage {
            size: page.used,
            pixels: vec![TRANSPARENT; (page.used.x * page.used.y) as usize * pixel_bytes],
        })
        .collect();
    for (glyph_index, glyph_pixels, kept, page) in copies {
        let PackedGlyph { character, corner, .. } = packed.glyphs[glyph_index];
        let Some(glyph) = glyphs.glyph(character) else {
            continue;
        };
        let glyph_size = UVec2::new(glyph.held.size.width, glyph.held.size.height);
        let source_pixels = match &glyph_pixels {
            GlyphPixels::Indexed { indices } => std::borrow::Cow::Borrowed(&indices[..]),
            GlyphPixels::TrueColor { rgba } => std::borrow::Cow::Owned(premultiplied(rgba)),
        };
        let page = &mut packed.pages[page as usize];
        // The part kept and its ring, each pixel of the ring the glyph's own beside it, or, past
        // the glyph's edge, its edge pixel, as sampling clamps to its sprite's edge.
        let space = kept.size.as_ivec2() + ring.as_ivec2() * 2;
        for y in 0..space.y {
            for x in 0..space.x {
                let inside = IVec2::new(x, y) - ring.as_ivec2();
                let source = (kept.offset.as_ivec2() + inside).clamp(IVec2::ZERO, glyph_size.as_ivec2() - IVec2::ONE);
                let mirror = |at: i32, length: i32, mirrored: bool| if mirrored { length - 1 - at } else { at };
                let target = corner.as_ivec2()
                    + IVec2::new(
                        mirror(inside.x, kept.size.x as i32, flip.horizontal),
                        mirror(inside.y, kept.size.y as i32, flip.vertical),
                    );
                let source = (source.y as usize * glyph_size.x as usize + source.x as usize) * pixel_bytes;
                let target = (target.y as usize * page.size.x as usize + target.x as usize) * pixel_bytes;
                page.pixels[target..target + pixel_bytes].copy_from_slice(&source_pixels[source..source + pixel_bytes]);
            }
        }
    }
    packed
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
            GlyphKind::Indexed,
            page_limit,
            texture_limit,
            Flip::default(),
        )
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
