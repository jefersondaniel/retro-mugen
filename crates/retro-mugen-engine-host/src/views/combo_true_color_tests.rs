//! A combo's text written with a font of both indexed and true-colour glyphs, prepared as a
//! combo's wrapped text is, for as many lines as its room allows, then shown shorter: each glyph
//! is still drawn its own way.

use mugen_fight::{ComboState, FightScreenCombo, FightScreenDefinition};
use mugen_geometry::{CoordinateSpace, Size, Vec2};
use mugen_text::TextFile;

use super::combo_tests::NoPictures;
use super::ComboView;
use crate::views::tests::sprite_file_with_true_color;
use crate::views::text_tests::Page;
use crate::views::true_color_glyph_tests::{font_of, indexed_b, is_true_color, opaque_a, texels, RED, WHITE};

/// How wide each glyph of the font is.
const GLYPH_WIDTH: f32 = 8.0;

#[test]
fn a_wrapped_combo_text_of_both_kinds_draws_each_glyph_its_own_way() {
    // The label "AB" wraps at any character, so it is prepared for as many lines as it has room for
    // letters. The counter's digits aren't in the font, so only the label draws.
    let keys = "[Combo]\nteam1.pos = 30,100\nteam1.counter.font = 1,0,1\nteam1.text.font = 1,0,1\n\
                team1.text.text = AB\nteam1.text.offset = 40,0\nteam1.text.textwrap = c\n";
    let combo: FightScreenCombo = FightScreenDefinition::from_text("fight.def", &TextFile::parse(keys))
        .combos
        .into_iter()
        .next()
        .unwrap();
    let sprites = sprite_file_with_true_color(&[indexed_b()], &[opaque_a()]);
    let mut page = Page::new(font_of(&sprites));
    let space = CoordinateSpace::fit_width(Size::new(320, 240), 320);
    let pictures = NoPictures::new();
    let mut view = ComboView::create(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        pictures.source(&page.fonts, space),
        &combo,
    )
    .unwrap();
    let state = ComboState {
        hits: 12,
        shown_hits: 12,
        timer: combo.display_time,
        shown: true,
        ..Default::default()
    }
    .at_x(30);
    view.update(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        pictures.source(&page.fonts, space),
        &combo,
        &state,
    )
    .unwrap();
    let drawn: Vec<_> = page
        .quads()
        .into_iter()
        .filter(|quad| texels(quad).iter().any(|texel| texel[3] != 0))
        .collect();
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    let (a, b) = (&drawn[0], &drawn[1]);
    assert!(is_true_color(a), "A is true-colour: {:?}", a.texture);
    assert!(texels(a).iter().all(|texel| *texel == RED));
    assert!(!is_true_color(b), "B is indexed: {:?}", b.texture);
    assert!(texels(b).iter().all(|texel| *texel == WHITE));
    // On one line, `B` a glyph after `A`: an indexed glyph is drawn where it is placed.
    assert_eq!(b.positions[0] - a.positions[0], Vec2::new(GLYPH_WIDTH, 0.0));
}
