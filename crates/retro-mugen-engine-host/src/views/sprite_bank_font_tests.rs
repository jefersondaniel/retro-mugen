//! A bitmap font whose colour banks are sprite groups (`banktype = sprite`), on the engine's
//! real renderer without a GPU: a motif element's text, read from its definition, written with
//! a font read from its `.def` and sprite files, and where the engine would draw each glyph.
//!
//! A text in bank `n` of such a font is drawn with the sprites `n, code`: each glyph is that
//! group's sprite, and the pen moves past that sprite's width, or a cell where the group has no
//! sprite for the character. The text is measured, to align it, with group 0's sprites whatever
//! the bank.

use std::sync::Arc;

use engine::prelude::*;
use engine::RenderQuad;
use mugen_animations::AnimationFile;
use mugen_elements::ElementDefinition;
use mugen_fonts::{Font, FontFile, FontVersion2Definition};
use mugen_geometry::{CoordinateSpace, IVec2, Size};
use mugen_sprites::{SpriteFile, SpriteId};
use mugen_text::TextFile;

use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::{sprite_file_written, WrittenSprite};
use crate::views::text::screen_pixel_shift;
use crate::views::text_tests::Page;

/// A space is 4 wide and a line 10 tall, 1 pixel after each glyph.
const SPACING: f32 = 1.0;
const LINE_HEIGHT: u16 = 10;

/// Group 0: "A" 3 wide, "B" 5 and "C" 4. Group 2: "A" 7 wide and "B" 2, and no "C".
const GROUP_ZERO: [(char, u16); 3] = [('A', 3), ('B', 5), ('C', 4)];
const GROUP_TWO: [(char, u16); 2] = [('A', 7), ('B', 2)];
/// The sprite group of the font's other bank.
const OTHER_BANK: i32 = 2;

/// Where the element is written, in the fixture.
const WRITTEN_AT: Vec2 = Vec2::new(100.0, 50.0);

const SCREEN: Size = Size::new(320, 240);

/// The fixture's glyphs, every pixel colour 1.
fn glyph_sprites() -> Arc<SpriteFile> {
    let glyph = |group: i32, (character, width): (char, u16)| WrittenSprite {
        id: SpriteId::new(group, character as i32),
        width,
        height: LINE_HEIGHT,
        axis: IVec2::ZERO,
        indices: vec![1; width as usize * LINE_HEIGHT as usize],
    };
    let sprites: Vec<WrittenSprite> = GROUP_ZERO
        .into_iter()
        .map(|entry| glyph(0, entry))
        .chain(GROUP_TWO.into_iter().map(|entry| glyph(OTHER_BANK, entry)))
        .collect();
    sprite_file_written(&sprites)
}

fn font(bank_type: &str, sprites: &SpriteFile) -> Font {
    let text = format!(
        "[FNT v2]\n[Def]\nType = bitmap\nBankType = {bank_type}\nSize = 4,10\nSpacing = 1,0\nFile = glyphs.sff\n"
    );
    let definition = FontVersion2Definition::from_bytes(text.as_bytes()).unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, sprites).unwrap())
}

/// The element of `keys`, prefixed `glyphs.`, made on `page` with `sprites` as the screen's.
fn make_element(page: &mut Page, sprites: &Arc<SpriteFile>, keys: &str) -> ElementView {
    make_named_element(page, sprites, keys, "glyphs")
}

/// The element of `keys` prefixed `prefix.`, made on `page` with `sprites` as the screen's.
fn make_named_element(page: &mut Page, sprites: &Arc<SpriteFile>, keys: &str, prefix: &str) -> ElementView {
    let text = TextFile::parse(&format!("[Screen]\n{keys}"));
    let element = ElementDefinition::from_section(text.section("Screen").unwrap(), prefix);
    let animations = AnimationFile::default();
    let space = CoordinateSpace::fit_width(SCREEN, SCREEN.width);
    let source = ElementSource {
        sprites,
        animations: &animations,
        fonts: &page.fonts,
        space,
        perspective: None,
        flip_pixel: MOTIF_FLIP_PIXEL,
        frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: screen_pixel_shift(&space),
    };
    let mut view = ElementView::create_on_layer(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        source,
        &element,
        Vec2::ZERO,
    )
    .unwrap();
    view.set_visible(&mut page.renderer, true).unwrap();
    view
}

/// "ABC" centred at the fixture's place, in colour bank `bank`.
fn centred_text(bank: i32) -> String {
    format!(
        "glyphs.font = 1,{bank},0\nglyphs.text = \"ABC\"\nglyphs.offset = {},{}\n",
        WRITTEN_AT.x, WRITTEN_AT.y
    )
}

/// What `bank_type`'s font draws of [`centred_text`] in `bank`: each quad's top-left corner and
/// size.
fn drawn(bank_type: &str, bank: i32) -> Vec<(Vec2, Vec2)> {
    let sprites = glyph_sprites();
    let mut page = Page::new(font(bank_type, &sprites));
    make_element(&mut page, &sprites, &centred_text(bank));
    page.quads()
        .iter()
        .map(|quad: &RenderQuad| (quad.positions[0], quad.positions[3] - quad.positions[0]))
        .collect()
}

/// Where "ABC" starts: centred on its width by group 0, 3 + 1 + 5 + 1 + 4 = 14, exactly
/// half left of the anchor, and on the line's top row, 50 - 10 + 1.
fn line_start() -> Vec2 {
    let width: f32 = GROUP_ZERO.iter().map(|(_, width)| *width as f32).sum::<f32>() + 2.0 * SPACING;
    Vec2::new(WRITTEN_AT.x - width / 2.0, WRITTEN_AT.y - LINE_HEIGHT as f32 + 1.0)
}

/// Each glyph of `glyphs` at the pen, in order, the pen moving past each glyph's width and the
/// spacing, each drawn where it is placed.
fn glyphs_from(start: Vec2, glyphs: &[(char, u16)]) -> Vec<(Vec2, Vec2)> {
    let mut pen = start;
    glyphs
        .iter()
        .map(|(_, width)| {
            let quad = (pen, Vec2::new(*width as f32, LINE_HEIGHT as f32));
            pen.x += *width as f32 + SPACING;
            quad
        })
        .collect()
}

#[test]
fn a_sprite_bank_draws_its_groups_glyphs_aligned_by_group_0() {
    // "A" and "B" of group 2, each moving the pen past its own width; group 2 has no "C", so it
    // takes a cell and draws nothing. The line still starts where group 0's widths put it.
    assert_eq!(drawn("sprite", OTHER_BANK), glyphs_from(line_start(), &GROUP_TWO));
    assert_eq!(
        glyphs_from(line_start(), &GROUP_TWO),
        [
            (Vec2::new(93.0, 41.0), Vec2::new(7.0, 10.0)),
            (Vec2::new(101.0, 41.0), Vec2::new(2.0, 10.0)),
        ],
        "two literal cells, for a reader checking the rule"
    );
    assert_eq!(
        drawn("sprite", 0),
        glyphs_from(line_start(), &GROUP_ZERO),
        "bank 0 is group 0"
    );
}

#[test]
fn a_bank_the_file_has_no_group_for_draws_nothing() {
    assert_eq!(
        drawn("sprite", 1),
        [],
        "the file has no sprite 1, code for any character"
    );
    assert_eq!(drawn("sprite", -1), []);
}

#[test]
fn a_palette_bank_font_draws_group_0_in_every_bank() {
    // The same file read as a palette-bank font: bank 2 is only a palette, and the glyphs are
    // group 0's.
    assert_eq!(drawn("palette", OTHER_BANK), glyphs_from(line_start(), &GROUP_ZERO));
    assert_eq!(drawn("palette", 1), glyphs_from(line_start(), &GROUP_ZERO));
}

#[test]
fn each_bank_written_in_makes_its_own_engine_font_once() {
    let sprites = glyph_sprites();
    for (bank_type, engine_fonts) in [("sprite", 2), ("palette", 1)] {
        let mut page = Page::new(font(bank_type, &sprites));
        for bank in [0, OTHER_BANK, 0, OTHER_BANK] {
            make_element(&mut page, &sprites, &centred_text(bank));
        }
        assert_eq!(
            page.images.fonts().made_fonts(),
            engine_fonts,
            "{bank_type}: an engine font for each group drawn, made the first time only"
        );
    }
}

/// Corners this close are the same: turning goes through sines and cosines.
const CLOSE: f32 = 1e-3;

/// The corners of the quads that `bank_type`'s font and the elements of `keys`, each prefixed as
/// one of `prefixes`, draw on one page.
fn drawn_corners(bank_type: &str, keys: &str, prefixes: &[String]) -> Vec<[Vec2; 4]> {
    let sprites = glyph_sprites();
    let mut page = Page::new(font(bank_type, &sprites));
    for prefix in prefixes {
        make_named_element(&mut page, &sprites, keys, prefix);
    }
    page.quads().iter().map(|quad| quad.positions).collect()
}

#[test]
fn a_turned_sprite_bank_text_turns_its_groups_glyphs_as_one_piece_about_its_origin() {
    // Turned, the letters are still bank 2's: "A" and "B" of group 2, where the pen puts them
    // unturned, the pen moving past group 2's widths from where group 0's widths start the line,
    // then the whole line turned about its origin, where it would start unaligned; "C", which
    // group 2 lacks, draws nothing.
    const TURN: f32 = 30.0;
    let glyphs = ["glyphs".to_string()];
    let turned = |bank: i32| format!("{}glyphs.angle = {TURN}\n", centred_text(bank));
    let written = drawn_corners("sprite", &turned(OTHER_BANK), &glyphs);
    // The oracle: each of those glyphs as a sprite element with its axis where the line's turn
    // takes the pen, turned as much: counter-clockwise on the screen, whose y goes down.
    let origin = Vec2::new(WRITTEN_AT.x, line_start().y);
    let (sin, cos) = TURN.to_radians().sin_cos();
    let turned_pen = |pen: Vec2| {
        let offset = pen - origin;
        origin + Vec2::new(offset.x * cos + offset.y * sin, -offset.x * sin + offset.y * cos)
    };
    let mut pen = line_start();
    let mut keys = String::new();
    let mut prefixes = Vec::new();
    for (index, (character, width)) in GROUP_TWO.into_iter().enumerate() {
        let prefix = format!("letter{index}");
        let at = turned_pen(pen);
        keys += &format!(
            "{prefix}.spr = {OTHER_BANK},{}\n{prefix}.offset = {},{}\n{prefix}.angle = {TURN}\n",
            character as i32, at.x, at.y
        );
        prefixes.push(prefix);
        pen.x += width as f32 + SPACING;
    }
    let letters = drawn_corners("sprite", &keys, &prefixes);
    assert_eq!(written.len(), GROUP_TWO.len(), "{written:?}");
    let same = written.iter().zip(&letters).all(|(corners, expected)| {
        corners
            .iter()
            .zip(expected)
            .all(|(corner, expected)| (*corner - *expected).abs().max_element() < CLOSE)
    });
    assert!(
        same && written.len() == letters.len(),
        "{written:?}, expected {letters:?}"
    );
    assert!(
        drawn_corners("sprite", &turned(1), &glyphs).is_empty(),
        "a bank the file has no group for draws nothing, turned too"
    );
}
