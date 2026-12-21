//! A combo counter's lines: the hits go only where a line's text has a conversion such as `%i`,
//! and the lines are placed from what they show. The first tests place lines made by hand;
//! the last read their combo from a `fight.def` and measure the glyphs it draws.

use std::sync::Arc;

use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementType};
use mugen_fight::{ComboState, FightScreenCombo, FightScreenDefinition};
use mugen_fonts::{Font, FontFile, FontSelection, FontVersion2Definition, TextAlignment, TextWrap, Tint};
use mugen_geometry::{CoordinateSpace, IVec2, Size, Vec2};
use mugen_sprites::{SpriteFile, SpriteId};
use mugen_text::TextFile;

use super::{ComboView, CountText, DEFAULT_COUNTER_FORMAT};
use crate::views::element_view::{fight_flip_pixel, ElementSource, FIGHT_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::sprite_file_of;
use crate::views::text::{MotifFonts, FIGHT_SCREEN_SHIFT};
use crate::views::text_tests::Page;

/// How wide each digit is, and each letter, so their quads tell them apart.
const DIGIT_WIDTH: f32 = 3.0;
const LETTER_WIDTH: f32 = 4.0;
/// The font's spacing between glyphs.
const SPACING: f32 = 1.0;
/// `text.offset`'s x, as the stock motifs have it.
const TEXT_OFFSET: f32 = 12.0;
pub(super) const LABEL: &str = "COMBO";

fn written(format: &str, hits: i32) -> String {
    let mut written = String::from("left over");
    CountText::parse(format).write_into(hits, &mut written);
    written
}

#[test]
fn the_hits_go_only_where_a_text_has_its_placeholder() {
    assert_eq!(written(" COMBO", 2), " COMBO");
    assert_eq!(written("%i COMBO", 2), "2 COMBO");
    assert_eq!(written("COMBO %i!", 12), "COMBO 12!");
    assert_eq!(written(DEFAULT_COUNTER_FORMAT, 2), "2", "the counter's own default");
    assert_eq!(written("", 2), "", "a label with no text");
    // Only the first `%i` takes the hits; anything else is written as it is.
    assert_eq!(written("%i of %i", 3), "3 of %i", "a second placeholder");
    assert_eq!(written("%d COMBO", 2), "%d COMBO", "not a placeholder of hits");
    assert_eq!(written("%03i COMBO", 2), "%03i COMBO", "a width and zeros aren't read");
    assert_eq!(written("%%i", 7), "%7", "the first `%i`, whatever is before it");
    assert_eq!(written("%i", -5), "-5");
}

#[test]
fn a_long_text_is_written_whole() {
    let long = "COMBO ".repeat(100);
    assert_eq!(written(&format!("%i {long}"), 1234), format!("1234 {long}"));
}

/// Digits 3 pixels wide and the label's letters 4, on a font 2×4 with spacing 1.
pub(super) fn font() -> Font {
    let digits = ('0'..='9').map(|digit| (SpriteId::new(0, digit as i32), DIGIT_WIDTH as u16));
    let letters = "COMB"
        .chars()
        .map(|letter| (SpriteId::new(0, letter as i32), LETTER_WIDTH as u16));
    let glyphs: Vec<_> = digits.chain(letters).collect();
    let sprites = sprite_file_of(&glyphs, |_| 0);
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 2,4\nSpacing = 1,2\nFile = font.sff\n").unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap())
}

pub(super) fn text_element(text: &str, alignment: TextAlignment, offset_x: f32) -> ElementDefinition {
    ElementDefinition {
        element_type: ElementType::Text {
            font: FontSelection {
                font: 1,
                bank: 0,
                alignment,
                tint: Tint::NONE,
            },
            text: text.to_string(),
        },
        offset: Vec2::new(offset_x, 0.0),
        ..Default::default()
    }
}

/// A side's combo with `label` beside its counter, resting at `x`, the stock motifs' way.
pub(super) fn combo(label: &str, from_right: bool, x: i32) -> FightScreenCombo {
    let alignment = if from_right {
        TextAlignment::Right
    } else {
        TextAlignment::Left
    };
    FightScreenCombo {
        position: IVec2::new(x, 100),
        mirrors_position: false,
        start_x: 0,
        counter: text_element("", alignment, 0.0),
        counter_shakes: false,
        text: text_element(label, alignment, TEXT_OFFSET),
        display_time: 90,
        from_right,
    }
}

/// A combo shown at rest with `hits`.
pub(super) fn state(combo: &FightScreenCombo, hits: i32) -> ComboState {
    ComboState {
        hits,
        shown_hits: hits,
        timer: combo.display_time,
        shown: true,
        ..Default::default()
    }
    .at_x(resting_x(combo))
}

/// The left edges of what is drawn, where the text places them, digits apart from letters.
struct Shown {
    digits: Vec<f32>,
    letters: Vec<f32>,
}

fn show(page: &mut Page, view: &mut ComboView, combo: &FightScreenCombo, hits: i32) -> Shown {
    let pictures = NoPictures::new();
    view.update(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        pictures.source(&page.fonts, space()),
        combo,
        &state(combo, hits),
    )
    .unwrap();
    let mut shown = Shown {
        digits: Vec::new(),
        letters: Vec::new(),
    };
    for quad in page.quads() {
        let width = quad.positions[3].x - quad.positions[0].x;
        let left = quad.positions[0].x;
        if width == DIGIT_WIDTH {
            shown.digits.push(left);
        } else {
            assert_eq!(width, LETTER_WIDTH, "{quad:?}");
            shown.letters.push(left);
        }
    }
    shown
}

/// The combo's view, made on `page` as the fight screen makes it.
pub(super) fn make(page: &mut Page, combo: &FightScreenCombo) -> ComboView {
    let pictures = NoPictures::new();
    ComboView::create(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        pictures.source(&page.fonts, space()),
        combo,
    )
    .unwrap()
}

pub(super) fn space() -> CoordinateSpace {
    CoordinateSpace::fit_width(Size::new(320, 240), 320)
}

/// What a combo of texts alone is drawn from besides its fonts: no sprites and no actions.
pub(super) struct NoPictures {
    sprites: Arc<SpriteFile>,
    animations: AnimationFile,
}

impl NoPictures {
    pub(super) fn new() -> Self {
        Self {
            sprites: sprite_file_of(&[], |_| 0),
            animations: AnimationFile::default(),
        }
    }

    pub(super) fn source<'a>(&'a self, fonts: &'a MotifFonts, space: CoordinateSpace) -> ElementSource<'a> {
        ElementSource {
            sprites: &self.sprites,
            animations: &self.animations,
            fonts,
            space,
            perspective: None,
            flip_pixel: fight_flip_pixel(&space),
            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: FIGHT_SCREEN_SHIFT,
        }
    }
}

fn label_width() -> f32 {
    LABEL.len() as f32 * (LETTER_WIDTH + SPACING) - SPACING
}

#[test]
fn a_literal_label_follows_the_counter_without_a_number_of_its_own() {
    let mut page = Page::new(font());
    let combo = combo(LABEL, false, 30);
    let mut view = make(&mut page, &combo);
    let one_digit = show(&mut page, &mut view, &combo, 9);
    assert_eq!(view.text.as_ref().unwrap().written, LABEL);
    assert_eq!(view.text.as_ref().unwrap().line.width(), label_width());
    assert_eq!(one_digit.digits, [30.0], "only the counter's");
    assert_eq!(one_digit.letters[0], 30.0 + DIGIT_WIDTH + TEXT_OFFSET);
    // A second digit pushes the label along by its width and spacing.
    let two_digits = show(&mut page, &mut view, &combo, 10);
    assert_eq!(view.text.as_ref().unwrap().written, LABEL);
    assert_eq!(two_digits.digits.len(), 2);
    assert_eq!(two_digits.letters.len(), LABEL.len());
    assert_eq!(two_digits.letters[0], one_digit.letters[0] + DIGIT_WIDTH + SPACING);
}

#[test]
fn from_the_right_a_literal_label_stays_and_the_counter_grows_leftwards() {
    let mut page = Page::new(font());
    let combo = combo(LABEL, true, 290);
    let mut view = make(&mut page, &combo);
    let one_digit = show(&mut page, &mut view, &combo, 9);
    assert_eq!(view.text.as_ref().unwrap().written, LABEL);
    assert_eq!(one_digit.letters.len(), LABEL.len());
    // The counter ends where the label, which ends at the resting place, starts.
    let label_start = one_digit.letters[0];
    let counter_end = one_digit.digits[0] + DIGIT_WIDTH;
    assert_eq!(label_start - counter_end, TEXT_OFFSET, "the same gap as from the left");
    let two_digits = show(&mut page, &mut view, &combo, 10);
    assert_eq!(two_digits.letters, one_digit.letters, "the label stays put");
    assert_eq!(two_digits.digits.len(), 2);
    assert_eq!(two_digits.digits[1], one_digit.digits[0], "the last digit stays put");
    assert_eq!(two_digits.digits[0], one_digit.digits[0] - DIGIT_WIDTH - SPACING);
}

#[test]
fn a_label_with_no_text_shows_nothing_and_takes_no_room() {
    let mut page = Page::new(font());
    let combo = combo("", false, 30);
    let mut view = make(&mut page, &combo);
    let shown = show(&mut page, &mut view, &combo, 12);
    assert_eq!(shown.digits, [30.0, 30.0 + DIGIT_WIDTH + SPACING]);
    assert!(shown.letters.is_empty());
    assert_eq!(view.text.as_ref().unwrap().written, "");
}

#[test]
fn a_label_with_a_placeholder_writes_the_hits_into_it() {
    let mut page = Page::new(font());
    let combo = combo("%i", false, 30);
    let mut view = make(&mut page, &combo);
    let shown = show(&mut page, &mut view, &combo, 7);
    assert_eq!(view.text.as_ref().unwrap().written, "7");
    assert_eq!(shown.digits, [30.0, 30.0 + DIGIT_WIDTH + TEXT_OFFSET]);
}

#[test]
fn a_label_writes_a_width_and_zeros_as_they_are_written() {
    let mut page = Page::new(font());
    let combo = combo("%03i COMBO", false, 30);
    let mut view = make(&mut page, &combo);
    show(&mut page, &mut view, &combo, 7);
    assert_eq!(view.text.as_ref().unwrap().written, "%03i COMBO");
}

/// The lines of letters drawn, each as the left edges of its letters, top to bottom.
fn letter_lines(page: &mut Page) -> Vec<Vec<f32>> {
    let mut lines: Vec<(f32, Vec<f32>)> = Vec::new();
    for quad in page.quads() {
        let width = quad.positions[3].x - quad.positions[0].x;
        if width != LETTER_WIDTH {
            continue;
        }
        let corner = quad.positions[0];
        match lines.iter_mut().find(|(top, _)| *top == corner.y) {
            Some((_, letters)) => letters.push(corner.x),
            None => lines.push((corner.y, vec![corner.x])),
        }
    }
    lines.sort_by(|first, second| first.0.total_cmp(&second.0));
    lines.into_iter().map(|(_, letters)| letters).collect()
}

#[test]
fn a_wrapping_label_wraps_where_it_is_drawn_and_is_placed_by_its_whole_width() {
    // Our own rule: a label that wraps does so at the screen's edge, from where it is drawn.
    let mut page = Page::new(font());
    let mut combo = combo(LABEL, false, 290);
    combo.text.text_wrap = TextWrap::Characters;
    let mut view = make(&mut page, &combo);
    show(&mut page, &mut view, &combo, 9);
    // From 290 + 3 + 12, 15 pixels are left: three letters and the room between them.
    let start = 290.0 + DIGIT_WIDTH + TEXT_OFFSET;
    let step = LETTER_WIDTH + SPACING;
    assert_eq!(
        letter_lines(&mut page),
        [vec![start, start + step, start + 2.0 * step], vec![start, start + step]]
    );
    let line = &view.text.as_ref().unwrap().line;
    assert_eq!(line.width(), label_width(), "measured by its whole width");
}

// The tests above place lines whose fonts are already aligned for their side. The ones below
// read the combo from a `fight.def`, as a fight does, and measure the glyphs drawn.

/// The font of the fixture: a `2` 62 pixels wide, as wide as every other digit but `1`, which
/// is narrower, and a label letter `R` 139 wide, with no spacing and no offset.
const WIDE_DIGIT_WIDTH: u16 = 62;
const NARROW_DIGIT_WIDTH: u16 = 30;
const LABEL_LETTER_WIDTH: u16 = 139;
const LABEL_GLYPH: f32 = LABEL_LETTER_WIDTH as f32;
const WIDE_DIGIT: f32 = WIDE_DIGIT_WIDTH as f32;
/// `text.offset`'s x in the fixture's fragment: the room left between the parts.
const FRAGMENT_GAP: f32 = 5.0;
/// Where the fixture's fragment rests on the first side, its `pos`.
const FRAGMENT_REST: i32 = 100;
/// The `localcoord` width of the motif the combos are read in: the stock 320.
pub(super) const MOTIF_WIDTH: u32 = 320;

/// Where `combo` rests across, in the motif the combos are read in.
pub(super) fn resting_x(combo: &FightScreenCombo) -> i32 {
    combo.resting_x(MOTIF_WIDTH)
}

/// Where the unprefixed layout puts the second side's counter, for a first side resting at `x`.
/// Follows Ikemen-GO: mirrored across the motif's width, with no column added.
fn mirrored(x: i32) -> i32 {
    MOTIF_WIDTH as i32 - x
}

fn wide_font() -> Font {
    let digits = ('0'..='9').map(|digit| {
        let width = if digit == '1' {
            NARROW_DIGIT_WIDTH
        } else {
            WIDE_DIGIT_WIDTH
        };
        (SpriteId::new(0, digit as i32), width)
    });
    let glyphs: Vec<_> = digits
        .chain([(SpriteId::new(0, 'R' as i32), LABEL_LETTER_WIDTH)])
        .collect();
    let sprites = sprite_file_of(&glyphs, |_| 0);
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 62,139\nSpacing = 0,0\nFile = font.sff\n")
            .unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap())
}

/// The fixture's `[Combo]`, the old shared layout resting at `x`, its fonts' alignment as
/// `alignment` writes it, and `extra` keys after.
fn old_layout(x: i32, alignment: &str, extra: &str) -> String {
    format!(
        "[Combo]\npos = {x},180\nstart.x = -40\ncounter.font = 1,0{alignment}\ncounter.shake = 0\n\
         text.font = 1,0{alignment}\ntext.text = R\ntext.offset = 5,0\ndisplaytime = 100\n{extra}"
    )
}

/// Both sides' combos, as the fight screen reads them from `fight.def`.
fn read_combos(text: &str) -> [FightScreenCombo; 2] {
    FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(text)).combos
}

/// How far across the output a part's glyphs reach.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Extent {
    left: f32,
    right: f32,
}

impl Extent {
    fn width(&self) -> f32 {
        self.right - self.left
    }

    fn joined(self, other: Extent) -> Extent {
        Extent {
            left: self.left.min(other.left),
            right: self.right.max(other.right),
        }
    }
}

/// Where the counter's glyphs and the label's are drawn.
struct Drawn {
    counter: Extent,
    label: Extent,
}

impl Drawn {
    /// The room between the counter's last glyph and the label's first.
    fn gap(&self) -> f32 {
        self.label.left - self.counter.right
    }
}

/// Draws `combo` with `hits`, the counter at `x`, on a page of its own, and measures the
/// glyphs drawn: those `label_width` wide are the label's.
fn draw_at(combo: &FightScreenCombo, hits: i32, x: i32, label_width: f32) -> Drawn {
    let mut page = Page::new(wide_font());
    let mut view = make(&mut page, combo);
    let mut state = state(combo, hits);
    state = state.at_x(x);
    let pictures = NoPictures::new();
    view.update(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        pictures.source(&page.fonts, space()),
        combo,
        &state,
    )
    .unwrap();
    let mut counter: Option<Extent> = None;
    let mut label: Option<Extent> = None;
    for quad in page.quads() {
        let across = quad.positions.map(|position| position.x);
        let glyph = Extent {
            left: across.into_iter().fold(f32::INFINITY, f32::min),
            right: across.into_iter().fold(f32::NEG_INFINITY, f32::max),
        };
        let part = if glyph.width() == label_width {
            &mut label
        } else {
            &mut counter
        };
        *part = Some(part.map_or(glyph, |extent| extent.joined(glyph)));
    }
    Drawn {
        counter: counter.expect("the counter's glyphs"),
        label: label.expect("the label's glyphs"),
    }
}

/// [`draw_at`] where the combo rests.
fn draw(combo: &FightScreenCombo, hits: i32, label_width: f32) -> Drawn {
    draw_at(combo, hits, resting_x(combo), label_width)
}

#[test]
fn the_old_layout_leaves_its_text_offset_between_the_parts_on_both_sides() {
    let [first, second] = read_combos(&old_layout(FRAGMENT_REST, "", ""));
    let drawn = draw(&first, 2, LABEL_GLYPH);
    assert_eq!(
        drawn.counter.left, FRAGMENT_REST as f32,
        "the number starts where it rests"
    );
    assert_eq!(drawn.gap(), FRAGMENT_GAP);
    // From the right, the label ends its offset past where it rests, and the number before it.
    let drawn = draw(&second, 2, LABEL_GLYPH);
    assert_eq!(resting_x(&second), mirrored(FRAGMENT_REST));
    assert_eq!(drawn.label.right, mirrored(FRAGMENT_REST) as f32 + FRAGMENT_GAP);
    assert_eq!(drawn.gap(), FRAGMENT_GAP);
}

#[test]
fn the_old_layout_aligns_its_parts_by_side_unless_their_fonts_say_otherwise() {
    // Follows Ikemen-GO: each side's alignment is the default of a font that writes none.
    let [first, second] = read_combos(&old_layout(FRAGMENT_REST, ",0", ""));
    let rest = FRAGMENT_REST as f32;
    let drawn = draw(&first, 2, LABEL_GLYPH);
    assert_eq!(drawn.counter.left, rest - WIDE_DIGIT / 2.0, "centred, as written");
    assert_eq!(drawn.label.left, rest + WIDE_DIGIT + FRAGMENT_GAP - LABEL_GLYPH / 2.0);
    let drawn = draw(&second, 2, LABEL_GLYPH);
    let label_middle = mirrored(FRAGMENT_REST) as f32 + FRAGMENT_GAP;
    assert_eq!(
        drawn.label.left,
        label_middle - LABEL_GLYPH / 2.0,
        "centred, as written"
    );
    let counter_middle = mirrored(FRAGMENT_REST) as f32 - LABEL_GLYPH;
    assert_eq!(drawn.counter.left, counter_middle - WIDE_DIGIT / 2.0);
}

#[test]
fn the_team_keys_keep_the_alignment_their_fonts_write() {
    // The stock motif's way: each side's parts aligned toward its own edge.
    let stock = "[Combo]\nteam1.pos = 100,180\nteam1.counter.font = 1,0,1\nteam1.text.font = 1,0,1\n\
                 team1.text.text = R\nteam1.text.offset = 5,0\nteam1.displaytime = 100\n\
                 team2.pos = 219,180\nteam2.counter.font = 1,0,-1\nteam2.text.font = 1,0,-1\n\
                 team2.text.text = R\nteam2.text.offset = 5,0\nteam2.displaytime = 100\n";
    let [first, second] = read_combos(stock);
    assert_eq!(draw(&first, 2, LABEL_GLYPH).gap(), FRAGMENT_GAP);
    assert_eq!(draw(&second, 2, LABEL_GLYPH).gap(), FRAGMENT_GAP);
    // Centred, as written, even left out: each part is centred where it is placed.
    let centred = "[Combo]\nteam1.pos = 100,180\nteam1.counter.font = 1,0,0\nteam1.text.font = 1,0\n\
                   team1.text.text = R\nteam1.text.offset = 5,0\nteam1.displaytime = 100\n";
    let [first, _] = read_combos(centred);
    let first = draw(&first, 2, LABEL_GLYPH);
    let rest = FRAGMENT_REST as f32;
    assert_eq!(first.counter.left, rest - WIDE_DIGIT / 2.0);
    assert_eq!(first.label.left, rest + WIDE_DIGIT + FRAGMENT_GAP - LABEL_GLYPH / 2.0);
}

#[test]
fn a_tenth_hit_keeps_the_room_between_the_parts_on_both_sides() {
    let [first, second] = read_combos(&old_layout(FRAGMENT_REST, "", ""));
    let ten_width = (NARROW_DIGIT_WIDTH + WIDE_DIGIT_WIDTH) as f32;
    let (nine, ten) = (draw(&first, 9, LABEL_GLYPH), draw(&first, 10, LABEL_GLYPH));
    assert_eq!([nine.gap(), ten.gap()], [FRAGMENT_GAP; 2]);
    assert_eq!(ten.counter.left, nine.counter.left, "the number grows rightwards");
    assert_eq!(ten.counter.width(), ten_width);
    let (nine, ten) = (draw(&second, 9, LABEL_GLYPH), draw(&second, 10, LABEL_GLYPH));
    assert_eq!([nine.gap(), ten.gap()], [FRAGMENT_GAP; 2]);
    assert_eq!(ten.label, nine.label, "the label stays put");
    assert_eq!(ten.counter.right, nine.counter.right, "the number grows leftwards");
    assert_eq!(ten.counter.width(), ten_width);
}

/// `counter.offset`'s x in the scaled fragment.
const COUNTER_OFFSET: f32 = 3.0;
/// The scale of both parts across in the scaled fragment: a power of two, so every scaled width
/// is exact.
const PART_SCALE: f32 = 0.5;

#[test]
fn scales_and_offsets_keep_the_room_the_offsets_leave_on_both_sides() {
    let extra =
        format!("counter.scale = {PART_SCALE},1\ncounter.offset = {COUNTER_OFFSET},0\ntext.scale = {PART_SCALE},1\n");
    let [first, second] = read_combos(&old_layout(FRAGMENT_REST, "", &extra));
    let label_glyph = LABEL_GLYPH * PART_SCALE;
    for (side, combo) in [first, second].iter().enumerate() {
        let drawn = draw(combo, 2, label_glyph);
        assert_eq!(drawn.gap(), FRAGMENT_GAP - COUNTER_OFFSET, "side {side}");
        assert_eq!(drawn.counter.width(), WIDE_DIGIT * PART_SCALE, "side {side}");
    }
}

#[test]
fn sliding_moves_both_parts_together_on_both_sides() {
    const SLID: i32 = 20;
    let [first, second] = read_combos(&old_layout(FRAGMENT_REST, "", ""));
    for combo in [first, second] {
        let rest = resting_x(&combo);
        let resting = draw_at(&combo, 2, rest, LABEL_GLYPH);
        let sliding = draw_at(&combo, 2, rest - SLID, LABEL_GLYPH);
        assert_eq!(sliding.counter.left, resting.counter.left - SLID as f32);
        assert_eq!(sliding.label.left, resting.label.left - SLID as f32);
        assert_eq!(sliding.gap(), resting.gap());
    }
}
