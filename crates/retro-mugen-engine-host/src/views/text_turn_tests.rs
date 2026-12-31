//! Text that turns, on the engine's real renderer without a GPU: a motif element's and the fight
//! screen's texts read with an `angle`, `xangle` or `yangle`, written with a font read from its
//! `.def` and sprite files.
//!
//! The whole line turns as one piece about the text's origin, where its first line starts written
//! unaligned: each glyph is laid out as the unturned line lays it out, then turned by the text's
//! angle, its axis going round the origin. The oracle here is a sprite element of each glyph,
//! placed where the line's turn takes the glyph's axis and turned by the same angle. A text facing
//! the other way is laid out as an unturned one facing that way is (`text_facing_tests.rs`), each
//! glyph a sprite element facing that way, mirrored about its axis, its axis twice its own axis
//! back from the pen along each flipped axis, and turned by the angles as they are written.
//! Follows Ikemen-GO.

use std::sync::Arc;

use engine::prelude::*;
use engine::{RenderPrimitive, RenderQuad};
use mugen_animations::{AnimationFile, Flip};
use mugen_elements::ElementDefinition;
use mugen_fonts::{FontSelection, TextAlignment, Tint};
use mugen_sprites::SpriteFile;
use mugen_text::TextFile;

use super::combo_allocation_tests::allocations;
use super::text_facing_tests::{
    assert_same_pixels, bitmap_font, drawn_pixels, every_look, expected_width, facing_keys, flip_signs, glyph,
    glyph_sprites, glyph_sprites_with_an_inked_space, rows_above_the_pen, space, truetype_font, Look, WrittenCounter,
    COUNTERS, FLIPS, FONT_OFFSET, LINE_HEIGHT, LINE_SPACING, REWRITES, SPACING,
};
use crate::views::element_view::{
    element_still_placement, ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
};
use crate::views::sprite_shift::flip_shift;
use crate::views::text::{screen_pixel_shift, TextLine, OUTPUT_PIXEL_SHIFT};
use crate::views::text_tests::Page;
use crate::views::turned_letters::LetterTurn;
use crate::views::turned_sprite::Perspective;

/// Where the motif element is written.
const ELEMENT_AT: Vec2 = Vec2::new(150.0, 120.0);
/// Angles a text is turned by, in degrees: either way, and a quarter turn.
const ANGLES: [f32; 3] = [30.0, -45.0, 90.0];
/// Texts with glyphs of different widths and axes, in either order, and on two lines.
const TEXTS: [&str; 3] = ["12", "21", "1\n21"];
/// Corners this close are the same: turning goes through sines and cosines.
const CLOSE: f32 = 1e-3;

/// How a text is turned, as its keys say.
#[derive(Clone, Copy, Debug)]
struct Turn {
    angle: f32,
    axis_angles: Vec2,
}

impl Turn {
    fn flat(angle: f32) -> Self {
        Self {
            angle,
            axis_angles: Vec2::ZERO,
        }
    }

    fn keys(self, prefix: &str) -> String {
        format!(
            "{prefix}.angle = {}\n{prefix}.xangle = {}\n{prefix}.yangle = {}\n",
            self.angle, self.axis_angles.x, self.axis_angles.y
        )
    }
}

/// Where a text written as `look` says at `at` turns about: where its first line starts
/// unaligned, the font's offset included, at the top of its letters, each taken the other way
/// along a flipped axis.
fn turn_origin(look: Look, at: Vec2) -> Vec2 {
    at + Vec2::new(FONT_OFFSET.x * look.scale, rows_above_the_pen(look.scale)) * flip_signs(look.flip)
}

/// The angle a text turned as `turn` says and facing as `flip` says turns by, as a sprite
/// element facing that way turns.
fn effective_angle(turn: Turn, flip: Flip) -> f32 {
    let element = ElementDefinition {
        angle: turn.angle,
        axis_angles: turn.axis_angles,
        flip,
        ..ElementDefinition::default()
    };
    element_still_placement(&element, Vec2::ZERO, Vec2::ONE).angle
}

/// `offset` turned by `degrees`: a positive angle turns counter-clockwise on the screen, whose y
/// goes down.
fn turned_by(offset: Vec2, degrees: f32) -> Vec2 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Vec2::new(offset.x * cos + offset.y * sin, -offset.x * sin + offset.y * cos)
}

/// Where each letter's pen of `text` written as `look` says at `at` goes once the whole text is
/// turned flat by `turn`'s angle about its origin.
fn turned_pens(text: &str, look: Look, turn: Turn, at: Vec2) -> Vec<(char, Vec2)> {
    let origin = turn_origin(look, at);
    let angle = effective_angle(turn, look.flip);
    expected_pens(text, look, at)
        .into_iter()
        .map(|(character, pen)| (character, origin + turned_by(pen - origin, angle)))
        .collect()
}

/// Where the axis of each letter of `text` written as `look` says at `at` is expected: each line
/// starting from its measured width and its own line, the next one down, or up upside down, the
/// pen moving past each glyph's width and the font's spacing, and each glyph's axis twice its own
/// axis back from the pen along each flipped axis.
fn expected_pens(text: &str, look: Look, at: Vec2) -> Vec<(char, Vec2)> {
    let scale = look.scale;
    let signs = flip_signs(look.flip);
    let line_step = (f32::from(LINE_HEIGHT) + LINE_SPACING) * scale * signs.y;
    let hang = Vec2::new(FONT_OFFSET.x * scale, rows_above_the_pen(scale)) * signs;
    let mut pens = Vec::new();
    for (index, line) in text.split('\n').enumerate() {
        let at = at + Vec2::new(0.0, index as f32 * line_step);
        let width = expected_width(line, scale);
        let start = match look.alignment {
            1 => at.x,
            0 => at.x - width / 2.0,
            _ => at.x - width + 1.0,
        };
        let mut pen = Vec2::new(start, at.y) + hang;
        for character in line.chars() {
            let back = (Vec2::ONE - signs) * glyph(character).axis.as_vec2() * scale;
            pens.push((character, pen - back));
            pen.x += (f32::from(glyph(character).width) + SPACING) * scale;
        }
    }
    pens
}

/// What the motif elements whose keys are `elements`, each prefixed `elementN.` for its place
/// N, draw together on one page, seen in `perspective`.
fn drawn(elements: &[String], perspective: Option<Perspective>) -> Vec<RenderPrimitive> {
    drawn_with(glyph_sprites(), elements, perspective)
}

/// [`drawn`] with the font's glyphs from `sprites`.
fn drawn_with(sprites: Arc<SpriteFile>, elements: &[String], perspective: Option<Perspective>) -> Vec<RenderPrimitive> {
    let mut page = Page::new(bitmap_font(&sprites));
    let keys: String = elements.concat();
    let text = TextFile::parse(&format!("[Screen]\n{keys}"));
    let section = text.section("Screen").unwrap();
    let animations = AnimationFile::default();
    let source = ElementSource {
        sprites: &sprites,
        animations: &animations,
        fonts: &page.fonts,
        space: space(),
        perspective,
        flip_pixel: MOTIF_FLIP_PIXEL,
        frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: screen_pixel_shift(&space()),
    };
    let mut views = Vec::new();
    for index in 0..elements.len() {
        let element = ElementDefinition::from_section(section, &format!("element{index}"));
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
        views.push(view);
    }
    let mut primitives = Vec::new();
    page.renderer.render_primitives_into(&mut primitives);
    primitives
}

fn quads(primitives: &[RenderPrimitive]) -> Vec<RenderQuad> {
    primitives
        .iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Quad(quad) => Some(quad.clone()),
            RenderPrimitive::Mesh(_) => None,
        })
        .collect()
}

/// A mesh's corner as it is seen: where it is drawn, and its depth weight.
#[derive(Clone, Copy, Debug)]
struct SeenCorner {
    position: Vec2,
    weight: f32,
}

impl SeenCorner {
    fn is_close_to(self, other: Self) -> bool {
        self.position.distance(other.position) < CLOSE && (self.weight - other.weight).abs() < CLOSE
    }
}

/// Every mesh's corners, in one order.
fn mesh_corners(primitives: &[RenderPrimitive]) -> Vec<SeenCorner> {
    let mut corners: Vec<SeenCorner> = primitives
        .iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Mesh(mesh) => Some(mesh),
            RenderPrimitive::Quad(_) => None,
        })
        .flat_map(|mesh| {
            mesh.geometry
                .vertices()
                .iter()
                .map(|vertex| SeenCorner {
                    position: mesh.transform.transform_point(vertex.position),
                    weight: vertex.w,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    corners.sort_by(|first, second| {
        first
            .position
            .x
            .total_cmp(&second.position.x)
            .then(first.position.y.total_cmp(&second.position.y))
            .then(first.weight.total_cmp(&second.weight))
    });
    corners
}

/// A text element writing `text` as `look` says at `at`, turned as `turn` says.
fn text_element(text: &str, look: Look, turn: Turn) -> String {
    let text = text.replace('\n', "\\n");
    format!(
        "{}element0.text = \"{text}\"\n{}",
        look.keys("element0", ELEMENT_AT),
        turn.keys("element0")
    )
}

/// The oracle: a sprite element of each letter's glyph with its axis where the text's turn about
/// its origin takes the letter's pen, scaled, mirrored and turned as the text is.
fn letter_sprite_elements(text: &str, look: Look, turn: Turn, at: Vec2) -> Vec<String> {
    pens_as_sprite_elements(turned_pens(text, look, turn, at), look, turn)
}

/// A sprite element of each letter's glyph with its axis at its pen in `pens`, scaled, mirrored
/// and turned as `look` and `turn` say.
fn pens_as_sprite_elements(pens: Vec<(char, Vec2)>, look: Look, turn: Turn) -> Vec<String> {
    pens.into_iter()
        .enumerate()
        .map(|(index, (character, pen))| {
            let prefix = format!("element{index}");
            format!(
                "{prefix}.spr = 0,{}\n{prefix}.offset = {},{}\n{prefix}.scale = {},{}\n{}{}",
                character as i32,
                pen.x,
                pen.y,
                look.scale,
                look.scale,
                facing_keys(&prefix, look.flip),
                turn.keys(&prefix)
            )
        })
        .collect()
}

#[test]
fn a_quarter_turn_stands_the_line_up_from_its_origin() {
    // "12" left-aligned at scale 1: the "1" starts at the origin, so it turns in place, and the
    // "2", its width and the spacing to the right, goes as far straight up.
    let look = Look {
        alignment: 1,
        scale: 1.0,
        flip: FLIPS[0],
    };
    let turn = Turn::flat(90.0);
    let origin = turn_origin(look, ELEMENT_AT);
    let advance = f32::from(glyph('1').width) + SPACING;
    let pens = vec![('1', origin), ('2', origin + Vec2::new(0.0, -advance))];
    let written = drawn(&[text_element("12", look, turn)], None);
    let sprites = drawn(&pens_as_sprite_elements(pens, look, turn), None);
    assert_same_pixels(&drawn_pixels(&quads(&written)), &drawn_pixels(&quads(&sprites)), "90");
}

#[test]
fn the_whole_text_turns_about_its_origin_as_its_letters_sprites_would() {
    for look in every_look() {
        for angle in ANGLES {
            for text in TEXTS {
                let turn = Turn::flat(angle);
                let case = format!("{look:?} {angle} \"{text}\"");
                let written = drawn(&[text_element(text, look, turn)], None);
                let sprites = drawn(&letter_sprite_elements(text, look, turn, ELEMENT_AT), None);
                assert_same_pixels(&drawn_pixels(&quads(&written)), &drawn_pixels(&quads(&sprites)), &case);
            }
        }
    }
}

#[test]
fn a_turned_space_only_moves_the_pen_even_when_the_font_has_a_sprite_for_it() {
    for look in every_look() {
        let turn = Turn::flat(ANGLES[0]);
        let element = [text_element("1 2", look, turn)];
        let case = format!("{look:?}");
        let with_space = drawn_with(glyph_sprites_with_an_inked_space(), &element, None);
        let without = drawn(&element, None);
        assert_same_pixels(
            &drawn_pixels(&quads(&with_space)),
            &drawn_pixels(&quads(&without)),
            &case,
        );
    }
}

#[test]
fn a_text_turned_in_depth_turns_as_one_piece_about_its_origin() {
    // Seen straight on, a turn about the upright axis narrows everything across by its cosine
    // about the origin, and one about the horizontal axis everything down: as sprites of the
    // letters turned the same way, their axes brought that much nearer the origin. Letters inked to
    // every edge: the corners of a letter's mesh are then its sprite's.
    let depth_turns = [
        (Vec2::new(0.0, 60.0), Vec2::new(0.5, 1.0)),
        (Vec2::new(60.0, 0.0), Vec2::new(1.0, 0.5)),
    ];
    for flip in FLIPS {
        let look = Look {
            alignment: 0,
            scale: 2.0,
            flip,
        };
        for (axis_angles, narrowing) in depth_turns {
            let turn = Turn {
                angle: 0.0,
                axis_angles,
            };
            let case = format!("{flip:?} {axis_angles}");
            let written = drawn(&[text_element("11", look, turn)], None);
            assert!(quads(&written).is_empty(), "{case}: every letter is a mesh");
            let origin = turn_origin(look, ELEMENT_AT);
            let pens = expected_pens("11", look, ELEMENT_AT)
                .into_iter()
                .map(|(character, pen)| (character, origin + (pen - origin) * narrowing))
                .collect();
            let sprites = drawn(&pens_as_sprite_elements(pens, look, turn), None);
            let (written, sprites) = (mesh_corners(&written), mesh_corners(&sprites));
            assert_eq!(written.len(), sprites.len(), "{case}");
            assert!(!written.is_empty(), "{case}");
            for (one, other) in written.iter().zip(&sprites) {
                assert!(one.is_close_to(*other), "{case}: {written:?} {sprites:?}");
            }
        }
    }
}

#[test]
fn every_fight_screen_counter_turns_as_one_piece_and_keeps_doing_so_rewritten() {
    for counter in COUNTERS {
        let at = counter.position() + counter.offset();
        for flip in FLIPS {
            let look = Look {
                alignment: 1,
                scale: 2.0,
                flip,
            };
            let turn = Turn::flat(30.0);
            let mut written = WrittenCounter::new(counter, look, &turn.keys("{element}"), "21");
            for text in ["21"].into_iter().chain(REWRITES) {
                if text != "21" {
                    written.rewrite(text);
                }
                let case = format!("{counter:?} {flip:?} \"{text}\"");
                // The fight screen moves a text its facing flips one of its units along each
                // flipped axis once it is turned, Ikemen-GO's phantom pixel: its letters' sprites,
                // drawn here on a motif screen, are moved as far.
                let phantom_pixel = flip_shift(flip.horizontal, flip.vertical);
                let pens = turned_pens(text, look, turn, at)
                    .into_iter()
                    .map(|(character, pen)| (character, pen + phantom_pixel))
                    .collect();
                let sprites = drawn(&pens_as_sprite_elements(pens, look, turn), None);
                assert_same_pixels(
                    &drawn_pixels(&written.page.quads()),
                    &drawn_pixels(&quads(&sprites)),
                    &case,
                );
            }
        }
    }
}

#[test]
fn a_text_that_doesnt_turn_makes_no_letters_and_writes_lines_as_it_did() {
    let look = Look {
        alignment: 1,
        scale: 1.0,
        flip: FLIPS[1],
    };
    let unturned = drawn(&[text_element("12", look, Turn::flat(0.0))], None);
    let control = drawn(
        &[format!("{}element0.text = \"12\"\n", look.keys("element0", ELEMENT_AT))],
        None,
    );
    let items = |primitives: &[RenderPrimitive]| quads(primitives).len();
    assert_eq!(items(&unturned), items(&control));
    assert_same_pixels(
        &drawn_pixels(&quads(&unturned)),
        &drawn_pixels(&quads(&control)),
        "an angle of 0 is no angle",
    );
    // Both letters of one line are one engine text item.
    let item_ids: Vec<ItemId> = quads(&unturned).iter().map(|quad| quad.item).collect();
    assert!(item_ids.windows(2).all(|pair| pair[0] == pair[1]), "{item_ids:?}");
    let turned = drawn(&[text_element("12", look, Turn::flat(30.0))], None);
    let item_ids: Vec<ItemId> = quads(&turned).iter().map(|quad| quad.item).collect();
    assert_eq!(item_ids.len(), 2);
    assert_ne!(item_ids[0], item_ids[1], "a turned text draws a sprite a letter");
}

#[test]
fn a_truetype_text_is_drawn_as_it_was_whatever_its_angle() {
    // A TrueType line is one engine text item, which can't turn: it is drawn unturned.
    let keys =
        |angle: f32| format!("title.font = 1,0,1\ntitle.text = \"AB\"\ntitle.offset = 40,40\ntitle.angle = {angle}\n");
    let quads_of = |keys: &str| {
        super::text_facing_tests::motif_element_quads(truetype_font(), keys)
            .iter()
            .map(|quad| quad.positions)
            .collect::<Vec<_>>()
    };
    assert_eq!(quads_of(&keys(30.0)), quads_of(&keys(0.0)));
}

/// A text line written with font 1, turned as `turn` says, its room made for `most_bytes`.
fn prepared_turned_line(page: &mut Page, turn: Turn, most_bytes: usize) -> TextLine {
    let selection = FontSelection {
        font: 1,
        bank: 0,
        alignment: TextAlignment::Left,
        tint: Tint::NONE,
    };
    let element = ElementDefinition {
        angle: turn.angle,
        axis_angles: turn.axis_angles,
        ..ElementDefinition::default()
    };
    let mut line =
        TextLine::new(selection, ELEMENT_AT, Vec2::ONE, OUTPUT_PIXEL_SHIFT).turned(LetterTurn::of(&element, None));
    line.prepare(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        &page.fonts,
        most_bytes,
        0,
    )
    .unwrap();
    line
}

#[test]
fn a_prepared_turned_text_rewritten_or_moved_allocates_nothing() {
    for turn in [
        Turn::flat(30.0),
        Turn {
            angle: 0.0,
            axis_angles: Vec2::new(30.0, 20.0),
        },
    ] {
        let mut page = Page::new(bitmap_font(&glyph_sprites()));
        let mut line = prepared_turned_line(&mut page, turn, 4);
        let items = line.items().len();
        for (index, text) in ["1", "12", "2112", "", "21", "1"].into_iter().enumerate() {
            let before = allocations();
            line.set_text(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts, text)
                .unwrap();
            line.move_to(&mut page.renderer, ELEMENT_AT + Vec2::new(index as f32, 0.0))
                .unwrap();
            assert_eq!(allocations() - before, 0, "{turn:?} \"{text}\"");
        }
        assert_eq!(line.items().len(), items, "{turn:?}: no more items than prepared");
    }
}

#[test]
fn a_turned_text_moved_turns_about_its_moved_origin() {
    let look = Look {
        alignment: 1,
        scale: 1.0,
        flip: FLIPS[0],
    };
    let turn = Turn::flat(-45.0);
    let mut page = Page::new(bitmap_font(&glyph_sprites()));
    let mut line = prepared_turned_line(&mut page, turn, 4);
    line.set_text(&mut page.renderer, &mut page.images, &mut page.layer, &page.fonts, "21")
        .unwrap();
    let moved_to = ELEMENT_AT + Vec2::new(13.0, -7.0);
    line.move_to(&mut page.renderer, moved_to).unwrap();
    let sprites = drawn(&letter_sprite_elements("21", look, turn, moved_to), None);
    assert_same_pixels(&drawn_pixels(&page.quads()), &drawn_pixels(&quads(&sprites)), "moved");
}
