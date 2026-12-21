//! How one part of a combo is measured to place the other, read from a real `[Combo]` section,
//! drawn with real fonts and looked at in what the engine would draw.

use std::sync::Arc;

use mugen_animations::AnimationFile;
use mugen_fight::{ComboHits, ComboState, FightScreenCombo, FightScreenDefinition};
use mugen_fonts::{Font, FontFile, FontVersion2Definition};
use mugen_geometry::{CoordinateSpace, Size, Vec2};
use mugen_sprites::{SpriteFile, SpriteId};
use mugen_text::TextFile;

use super::ComboView;
use crate::views::element_view::{fight_flip_pixel, ElementSource, FIGHT_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::sprite_file_of;
use crate::views::text::FIGHT_SCREEN_SHIFT;
use crate::views::text_tests::Page;

use super::combo_tests::LABEL;
use super::text_facing_tests::truetype_font;

/// The motif's `localcoord` width: the stock 320, which is also the game's width and the width it
/// draws to.
const LOCAL_WIDTH: u32 = 320;
/// Each digit `d` of [`numbered_font`] is `d` and this many pixels wide, so a glyph's width says
/// which digit it is.
const DIGIT_WIDTH_BEYOND_ITS_VALUE: u16 = 2;
/// The label's letters, far wider than every digit.
const LETTER_WIDTH: u16 = 20;
/// The room the font leaves between glyphs.
const SPACING: f32 = 1.0;
/// `COMBO`: five letters and the room between them.
const LABEL_WIDTH: f32 = 5.0 * LETTER_WIDTH as f32 + 4.0 * SPACING;
/// How far a part's own `offset` puts the label from where it is placed.
const TEXT_OFFSET: f32 = 12.0;
/// Where each side rests.
const FIRST_REST: f32 = 30.0;
const SECOND_REST: f32 = 290.0;

/// A font whose digit `d` is `d + 2` pixels wide, with the letters of `COMBO`, 1 pixel apart.
fn numbered_font() -> Font {
    let digits = (0..10u16).map(|digit| {
        (
            SpriteId::new(0, i32::from(b'0') + i32::from(digit)),
            digit + DIGIT_WIDTH_BEYOND_ITS_VALUE,
        )
    });
    let letters = "COMB"
        .chars()
        .map(|letter| (SpriteId::new(0, letter as i32), LETTER_WIDTH));
    let glyphs: Vec<_> = digits.chain(letters).collect();
    let sprites = sprite_file_of(&glyphs, |_| 0);
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 2,4\nSpacing = 1,0\nFile = font.sff\n").unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap())
}

/// How wide [`numbered_font`] writes `digits`, in font pixels.
fn digits_width(digits: &str) -> f32 {
    let glyphs: f32 = digits
        .bytes()
        .map(|digit| f32::from(digit - b'0') + f32::from(DIGIT_WIDTH_BEYOND_ITS_VALUE))
        .sum();
    glyphs + SPACING * (digits.len() - 1) as f32
}

/// How wide the widest digit, 9, is.
const WIDEST_DIGIT: u16 = 9 + DIGIT_WIDTH_BEYOND_ITS_VALUE;

/// Which digit a glyph `width` output pixels wide is, at a scale of `scale` output pixels to a
/// font pixel; `None` for a letter, even one scaled down a little.
fn digit_of(width: f32, scale: f32) -> Option<u8> {
    let font_width = (width / scale).round() as u16;
    (font_width <= WIDEST_DIGIT).then(|| (font_width - DIGIT_WIDTH_BEYOND_ITS_VALUE) as u8)
}

/// A glyph drawn: where its left edge is placed, and how wide it is.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Glyph {
    left: f32,
    width: f32,
}

/// A fight screen's combos, as `keys` write `[Combo]`, drawn at `output_scale` output pixels to
/// a motif pixel, with [`numbered_font`] as font 1 and, when `font_zero`, as font 0 too.
struct Screen {
    page: Page,
    sprites: Arc<SpriteFile>,
    definition: FightScreenDefinition,
    space: CoordinateSpace,
}

impl Screen {
    fn new(keys: &str, output_scale: f32, font_zero: bool) -> Self {
        let mut page = Page::new(numbered_font());
        if font_zero {
            page.fonts[0] = Some(Arc::new(numbered_font()));
        }
        let output_width = (LOCAL_WIDTH as f32 * output_scale) as u32;
        Self {
            page,
            sprites: sprite_file_of(&[], |_| 0),
            definition: FightScreenDefinition::from_text("fight.def", &TextFile::parse(&format!("[Combo]\n{keys}"))),
            space: CoordinateSpace::fit_width(Size::new(LOCAL_WIDTH, 240), output_width),
        }
    }

    fn combo(&self, side: usize) -> &FightScreenCombo {
        &self.definition.combos[side]
    }

    /// Side `side`'s combo view, made as the fight screen makes it.
    fn view(&mut self, side: usize) -> ComboView {
        let source = ElementSource {
            sprites: &self.sprites,
            animations: &self.definition.animations,
            fonts: &self.page.fonts,
            space: self.space,
            perspective: None,
            flip_pixel: fight_flip_pixel(&self.space),
            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: FIGHT_SCREEN_SHIFT,
        };
        let combo = &self.definition.combos[side];
        ComboView::create(
            &mut self.page.renderer,
            &mut self.page.images,
            &mut self.page.layer,
            source,
            combo,
        )
        .unwrap()
    }

    /// Shows side `side`'s combo as `state` has it, and gives the glyphs drawn, left to right.
    fn show(&mut self, view: &mut ComboView, side: usize, state: &ComboState) -> Vec<Glyph> {
        let source = ElementSource {
            sprites: &self.sprites,
            animations: &self.definition.animations,
            fonts: &self.page.fonts,
            space: self.space,
            perspective: None,
            flip_pixel: fight_flip_pixel(&self.space),
            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: FIGHT_SCREEN_SHIFT,
        };
        view.update(
            &mut self.page.renderer,
            &mut self.page.images,
            &mut self.page.layer,
            source,
            &self.definition.combos[side],
            state,
        )
        .unwrap();
        self.page
            .quads()
            .iter()
            .map(|quad| Glyph {
                left: quad.positions[0].x,
                width: quad.positions[1].x - quad.positions[0].x,
            })
            .collect()
    }

    /// Side `side`'s combo resting where it does with `hits`, its parts' pictures made this tick.
    fn at_rest(&self, side: usize, hits: i32) -> ComboState {
        let combo = self.combo(side);
        let mut state = ComboState::default();
        state.step(
            combo,
            ComboHits {
                added: hits,
                goes_on: true,
                damaged: false,
            },
            LOCAL_WIDTH,
        );
        state = state.at_x(combo.resting_x(LOCAL_WIDTH));
        state.step_pictures(combo, &AnimationFile::default());
        state
    }

    fn output(&self, x: f32) -> f32 {
        self.space.to_output(Vec2::new(x, 0.0)).x
    }
}

/// Where a glyph is placed, for comparing: to a thousandth of a pixel.
fn near(left: f32, right: f32) -> bool {
    (left - right).abs() < 1.0e-3
}

/// The first side's label, `COMBO`, after a counter at `counter.scale = 0.9`, and the second
/// side's counter before a label at `text.scale = 0.9`.
const SCALED_PARTS: &str = "team1.pos = 30,100\nteam1.counter.font = 1,0,1\nteam1.counter.scale = 0.9,1\n\
                            team1.text.font = 1,0,1\nteam1.text.text = COMBO\nteam1.text.offset = 12,0\n\
                            team2.pos = 290,100\nteam2.counter.font = 1,0,-1\n\
                            team2.text.font = 1,0,-1\nteam2.text.text = COMBO\nteam2.text.scale = 0.9,1\n\
                            team2.text.offset = 12,0\n";

/// Whatever the output scale, the label follows the counter by its width at its scale, as
/// it is and not cut to whole pixels. Follows Ikemen-GO.
#[test]
fn a_scaled_measured_width_places_the_other_part_as_it_is_at_any_output_scale() {
    const COUNTER_SCALE: f32 = 0.9;
    for output_scale in [1.0, 1.5, 0.75] {
        let mut screen = Screen::new(SCALED_PARTS, output_scale, false);
        let mut view = screen.view(0);
        let state = screen.at_rest(0, 12);
        let glyphs = screen.show(&mut view, 0, &state);
        let label = glyphs
            .iter()
            .find(|glyph| digit_of(glyph.width, output_scale).is_none())
            .unwrap();
        let expected = screen.output(FIRST_REST + digits_width("12") * COUNTER_SCALE + TEXT_OFFSET);
        assert!(
            near(label.left, expected),
            "{output_scale}×: {} against {expected}",
            label.left
        );
    }
}

#[test]
fn a_whole_measured_width_places_the_other_part_as_it_did() {
    // At a scale of 1.
    let keys = SCALED_PARTS.replace("scale = 0.9,1", "scale = 1,1");
    for output_scale in [1.0, 1.5, 0.75] {
        let mut screen = Screen::new(&keys, output_scale, false);
        let mut view = screen.view(0);
        let state = screen.at_rest(0, 12);
        let glyphs = screen.show(&mut view, 0, &state);
        let label = glyphs
            .iter()
            .find(|glyph| digit_of(glyph.width, output_scale).is_none())
            .unwrap();
        let expected = screen.output(FIRST_REST + digits_width("12") + TEXT_OFFSET);
        assert!(
            near(label.left, expected),
            "{output_scale}×: {} against {expected}",
            label.left
        );
    }
}

/// The first side's label, `COMBO`, with no counter given.
const FIRST_LABEL_ALONE: &str =
    "team1.pos = 30,100\nteam1.text.font = 1,0,1\nteam1.text.text = COMBO\nteam1.text.offset = 12,0\n";

/// The second side's label, `COMBO`, after a counter written with font 1, or none when
/// `counter` is false.
fn second_label(counter: bool) -> String {
    let counter = if counter { "team2.counter.font = 1,0,-1\n" } else { "" };
    format!(
        "team2.pos = 290,100\n{counter}team2.text.font = 1,0,-1\nteam2.text.text = COMBO\nteam2.text.offset = 12,0\n"
    )
}

/// Follows Ikemen-GO: a counter not given has no font, so it writes nothing and takes no room,
/// even with a font 0 to write it with.
#[test]
fn a_first_side_counter_not_given_leaves_its_label_where_the_combo_is() {
    let mut screen = Screen::new(FIRST_LABEL_ALONE, 1.0, true);
    let mut view = screen.view(0);
    let state = screen.at_rest(0, 12);
    let glyphs = screen.show(&mut view, 0, &state);
    assert!(
        glyphs.iter().all(|glyph| digit_of(glyph.width, 1.0).is_none()),
        "no number"
    );
    assert_eq!(glyphs.len(), LABEL.len());
    assert!(
        near(glyphs[0].left, screen.output(FIRST_REST + TEXT_OFFSET)),
        "{glyphs:?}"
    );
}

/// Follows Ikemen-GO: the second side's label is written where the combo is, so it stays there
/// whether a counter goes before it or not.
#[test]
fn a_second_side_counter_not_given_leaves_its_label_where_it_was() {
    let label_of = |counter: bool| {
        let mut screen = Screen::new(&second_label(counter), 1.0, true);
        let mut view = screen.view(1);
        let state = screen.at_rest(1, 12);
        let glyphs = screen.show(&mut view, 1, &state);
        let letters: Vec<Glyph> = glyphs
            .into_iter()
            .filter(|glyph| digit_of(glyph.width, 1.0).is_none())
            .collect();
        assert_eq!(letters.len(), LABEL.len());
        letters
    };
    let alone = label_of(false);
    assert_eq!(alone, label_of(true));
    // Written from the right, it ends at its offset from there.
    let last = alone.last().unwrap();
    assert!(near(last.left + last.width, SECOND_REST + TEXT_OFFSET), "{last:?}");
}

/// Both parts write the hits shown, which the counter is measured with.
#[test]
fn both_parts_write_the_hits_shown() {
    const HITS: i32 = 5;
    let keys = "team1.pos = 30,100\nteam1.counter.font = 1,0,1\nteam1.text.font = 1,0,1\n\
                team1.text.text = %i\nteam1.text.offset = 12,0\n";
    let mut screen = Screen::new(keys, 1.0, false);
    let mut view = screen.view(0);
    let state = screen.at_rest(0, HITS);
    let glyphs = screen.show(&mut view, 0, &state);
    assert_eq!(view.counter.as_ref().unwrap().written, HITS.to_string());
    assert_eq!(view.text.as_ref().unwrap().written, HITS.to_string());
    let digits: Vec<Option<u8>> = glyphs.iter().map(|glyph| digit_of(glyph.width, 1.0)).collect();
    assert_eq!(digits, [Some(HITS as u8); 2]);
    let counter_width = digits_width(&HITS.to_string());
    let expected = screen.output(FIRST_REST + counter_width + TEXT_OFFSET);
    assert!(near(glyphs[1].left, expected), "{glyphs:?}");
}

/// The second side's counter goes before its label by the label's width at its scale, as it is
/// and not cut to whole pixels. Follows Ikemen-GO.
#[test]
fn a_scaled_label_moves_the_second_sides_counter_by_its_width_as_it_is() {
    const TEXT_SCALE: f32 = 0.9;
    let counter_right = |keys: &str| {
        let mut screen = Screen::new(keys, 1.0, false);
        let mut view = screen.view(1);
        let state = screen.at_rest(1, 12);
        let glyphs = screen.show(&mut view, 1, &state);
        glyphs
            .iter()
            .filter(|glyph| digit_of(glyph.width, 1.0).is_some())
            .map(|glyph| glyph.left + glyph.width)
            .fold(f32::NEG_INFINITY, f32::max)
    };
    let unscaled = counter_right(&SCALED_PARTS.replace("team2.text.scale = 0.9,1", "team2.text.scale = 1,1"));
    let scaled = counter_right(SCALED_PARTS);
    let moved = LABEL_WIDTH * (1.0 - TEXT_SCALE);
    assert!(near(scaled - unscaled, moved), "{scaled} - {unscaled} against {moved}");
    // Written from the right, it ends the label's scaled width before where the combo is.
    let expected = SECOND_REST - LABEL_WIDTH * TEXT_SCALE;
    assert!(near(scaled, expected), "{scaled} against {expected}");
}

/// The number of [`truetype_counter`]'s counter's font, a TrueType one.
const TRUETYPE_FONT: usize = 2;

/// The first side's label after a counter written with a TrueType font at `scale` across.
fn truetype_counter(scale: f32) -> Screen {
    let keys = format!(
        "team1.pos = 30,100\nteam1.counter.font = {TRUETYPE_FONT},0,1\nteam1.counter.scale = {scale},1\n\
         team1.text.font = 1,0,1\nteam1.text.text = COMBO\nteam1.text.offset = 12,0\n"
    );
    let mut screen = Screen::new(&keys, 1.0, false);
    screen.page.fonts[TRUETYPE_FONT] = Some(Arc::new(truetype_font()));
    screen
}

/// Follows Ikemen-GO: a counter's width is its measured width times its scale across, signed
/// as the scale is, so a mirrored counter moves its label back by it, and a flattened one not
/// at all.
#[test]
fn a_mirrored_or_flattened_truetype_counter_places_the_label_by_its_signed_width() {
    let label_left = |scale: f32| {
        let mut screen = truetype_counter(scale);
        let mut view = screen.view(0);
        let state = screen.at_rest(0, 12);
        let glyphs = screen.show(&mut view, 0, &state);
        let measured = view.counter.as_ref().unwrap().line.font_width();
        assert!(measured > 0.0, "the counter is measured unscaled");
        let label = glyphs
            .iter()
            .filter(|glyph| glyph.width == f32::from(LETTER_WIDTH))
            .map(|glyph| glyph.left)
            .fold(f32::INFINITY, f32::min);
        (label, measured)
    };
    let (mirrored, measured) = label_left(-1.0);
    assert!(
        near(mirrored, FIRST_REST - measured + TEXT_OFFSET),
        "{mirrored} with {measured}"
    );
    let (flattened, _) = label_left(0.0);
    assert!(near(flattened, FIRST_REST + TEXT_OFFSET), "{flattened}");
}

/// The first side's counter, shaking, before its label.
const SHAKING: &str = "team1.pos = 30,100\nteam1.counter.font = 1,0,1\nteam1.counter.shake = 1\n\
                       team1.text.font = 1,0,1\nteam1.text.text = COMBO\nteam1.text.offset = 12,0\n";

/// A shaking counter's glyphs and its label's, drawn as `state` has them, with the counter
/// pulsing from its first tick.
fn drawn_shaking(screen: &mut Screen, view: &mut ComboView, mut state: ComboState) -> (Vec<Glyph>, Vec<Glyph>) {
    state.shake_ticks_left = PULSE_TICKS;
    let glyphs = screen.show(view, 0, &state);
    glyphs
        .into_iter()
        .partition(|glyph| glyph.width != f32::from(LETTER_WIDTH))
}

/// How long [`drawn_shaking`]'s counter has left to pulse: its whole pulse.
const PULSE_TICKS: i32 = 8;

/// Follows Ikemen-GO: a shaking counter pulses in size about where it is written from; it isn't
/// pushed sideways, and its label stays where its unpulsed width puts it.
#[test]
fn a_shaking_counter_pulses_where_it_is_and_leaves_its_label_be() {
    let mut screen = Screen::new(SHAKING, 1.0, false);
    let mut view = screen.view(0);
    let resting = screen.at_rest(0, 12);
    let mut pulsing = resting;
    pulsing.shake_ticks_left = PULSE_TICKS;
    let scale = pulsing.counter_scale();
    assert!(scale > 1.0, "it pulses bigger first");
    let (counter, label) = drawn_shaking(&mut screen, &mut view, resting);
    assert!(near(counter[0].left, FIRST_REST), "{counter:?}");
    let first_digit = digits_width("1");
    assert!(near(counter[0].width, first_digit * scale), "{counter:?}");
    assert!(
        near(label[0].left, FIRST_REST + digits_width("12") + TEXT_OFFSET),
        "{label:?}"
    );
}

/// Follows Ikemen-GO: a counter sliding in moves its label with it, pulsing or not.
#[test]
fn a_shaking_counter_slides_in_together_with_its_text() {
    const SLID: i32 = 20;
    let mut screen = Screen::new(SHAKING, 1.0, false);
    let mut view = screen.view(0);
    let resting = screen.at_rest(0, 12);
    let (counter_at_rest, label_at_rest) = drawn_shaking(&mut screen, &mut view, resting);
    let sliding = resting.at_x(resting.x() as i32 - SLID);
    let (counter, label) = drawn_shaking(&mut screen, &mut view, sliding);
    let slid = SLID as f32;
    assert!(near(counter[0].left, counter_at_rest[0].left - slid), "{counter:?}");
    assert!(near(label[0].left, label_at_rest[0].left - slid), "{label:?}");
}
