//! A combo counter's parts keep to their own `window`, as any fight screen element is clipped:
//! read from a real `[Combo]` section, written with a real font, and looked at in what
//! the engine would draw. A part's window never moves the other part.

use mugen_fight::{ComboState, FightScreenCombo, FightScreenDefinition};
use mugen_geometry::{CoordinateSpace, Size};
use mugen_text::TextFile;

use super::combo_tests::{font, resting_x, NoPictures};
use super::ComboView;
use crate::views::text_tests::Page;

/// How wide each digit and each letter of [`font`] is, in font pixels.
const DIGIT_WIDTH: f32 = 3.0;
const LETTER_WIDTH: f32 = 4.0;

/// What a quad drawn by a combo is, by how wide it is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Counter,
    Text,
}

/// A glyph drawn: which part it is of, its left edge in output pixels, and its clip as x, y,
/// width and height.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Glyph {
    part: Part,
    left: f32,
    clip: Option<[i32; 4]>,
}

/// Both sides' combos as `keys` write them in `[Combo]`.
fn combos(keys: &str) -> [FightScreenCombo; 2] {
    let text = TextFile::parse(&format!("[Combo]\n{keys}"));
    FightScreenDefinition::from_text("fight.def", &text).combos
}

/// Side `side`'s combo of `keys` shown at rest with `hits`, then after each of `then`, at
/// `scale` output pixels per motif pixel: the glyphs drawn each time, left to right.
fn drawn(keys: &str, side: usize, scale: f32, then: &[(i32, i32)]) -> Vec<Vec<Glyph>> {
    let combo = &combos(keys)[side];
    let mut page = Page::new(font());
    let space = CoordinateSpace::fit_width(Size::new(320, 240), (320.0 * scale) as u32);
    let mut view = make_view(&mut page, combo, space);
    then.iter()
        .map(|&(hits, x)| {
            let state = ComboState {
                hits,
                shown_hits: hits,
                timer: combo.display_time,
                shown: true,
                ..Default::default()
            }
            .at_x(x);
            update_view(&mut page, &mut view, combo, &state, space);
            glyphs(&mut page, scale)
        })
        .collect()
}

fn make_view(page: &mut Page, combo: &FightScreenCombo, space: CoordinateSpace) -> ComboView {
    let pictures = NoPictures::new();
    let source = pictures.source(&page.fonts, space);
    ComboView::create(&mut page.renderer, &mut page.images, &mut page.layer, source, combo).unwrap()
}

fn update_view(
    page: &mut Page,
    view: &mut ComboView,
    combo: &FightScreenCombo,
    state: &ComboState,
    space: CoordinateSpace,
) {
    let pictures = NoPictures::new();
    let source = pictures.source(&page.fonts, space);
    view.update(
        &mut page.renderer,
        &mut page.images,
        &mut page.layer,
        source,
        combo,
        state,
    )
    .unwrap();
}

fn glyphs(page: &mut Page, scale: f32) -> Vec<Glyph> {
    page.quads()
        .iter()
        .map(|quad| {
            let width = (quad.positions[1].x - quad.positions[0].x) / scale;
            let part = if width == DIGIT_WIDTH {
                Part::Counter
            } else {
                assert_eq!(width, LETTER_WIDTH, "{quad:?}");
                Part::Text
            };
            Glyph {
                part,
                left: quad.positions[0].x,
                clip: quad
                    .state
                    .clip
                    .map(|clip| [clip.x, clip.y, clip.width as i32, clip.height as i32]),
            }
        })
        .collect()
}

/// The first side laid out from the left at 30, the second from the right at 290: a two-digit
/// counter and a five-letter label, 12 pixels apart, each side's parts with `windows` after.
fn layout(windows: &str) -> String {
    format!(
        "team1.pos = 30,100\nteam1.counter.font = 1,0,1\nteam1.text.font = 1,0,1\nteam1.text.text = COMBO\n\
         team1.text.offset = 12,0\n\
         team2.pos = 290,100\nteam2.counter.font = 1,0,-1\nteam2.text.font = 1,0,-1\nteam2.text.text = COMBO\n\
         team2.text.offset = 12,0\n{windows}"
    )
}

/// The glyphs of side `side` with `windows`, at rest with 12 hits at unit scale.
fn at_rest(windows: &str, side: usize) -> Vec<Glyph> {
    let x = [30, 290][side];
    drawn(&layout(windows), side, 1.0, &[(12, x)]).remove(0)
}

fn parts(glyphs: &[Glyph], part: Part) -> Vec<Glyph> {
    glyphs.iter().copied().filter(|glyph| glyph.part == part).collect()
}

fn lefts(glyphs: &[Glyph]) -> Vec<f32> {
    glyphs.iter().map(|glyph| glyph.left).collect()
}

#[test]
fn each_part_keeps_to_its_own_window_on_both_sides() {
    for (side, team) in [(0, "team1"), (1, "team2")] {
        let windows = format!("{team}.counter.window = 0,0,319,120\n{team}.text.window = 10,20,300,239\n");
        let glyphs = at_rest(&windows, side);
        let unclipped = at_rest("", side);
        assert_eq!(lefts(&glyphs), lefts(&unclipped), "{team}: nothing moves");
        let counter = parts(&glyphs, Part::Counter);
        let text = parts(&glyphs, Part::Text);
        assert_eq!(counter.len(), 2, "{team}: {glyphs:?}");
        assert_eq!(text.len(), 5, "{team}: {glyphs:?}");
        assert!(
            counter.iter().all(|glyph| glyph.clip == Some([0, 0, 319, 120])),
            "{team}: {counter:?}"
        );
        assert!(
            text.iter().all(|glyph| glyph.clip == Some([10, 20, 290, 219])),
            "{team}: {text:?}"
        );
    }
}

// A window of four zeros is none (Ikemen-GO): any other is a window between its two corners, its
// right and bottom edges left out, so one with no width or height is empty and hides its part.

#[test]
fn an_empty_window_hides_its_part_and_leaves_the_other_where_it_was() {
    for (side, team) in [(0, "team1"), (1, "team2")] {
        let unclipped = at_rest("", side);
        let without_counter = at_rest(&format!("{team}.counter.window = 40,40,90,40\n"), side);
        assert!(
            parts(&without_counter, Part::Counter).is_empty(),
            "{team}: {without_counter:?}"
        );
        assert_eq!(
            lefts(&parts(&without_counter, Part::Text)),
            lefts(&parts(&unclipped, Part::Text)),
            "{team}: the label is placed by the counter's width all the same"
        );
        let without_text = at_rest(&format!("{team}.text.window = 40,40,40,90\n"), side);
        assert!(parts(&without_text, Part::Text).is_empty(), "{team}: {without_text:?}");
        assert_eq!(
            lefts(&parts(&without_text, Part::Counter)),
            lefts(&parts(&unclipped, Part::Counter)),
            "{team}: the counter is placed by the label's width all the same"
        );
    }
}

#[test]
fn a_window_turned_off_clips_nothing() {
    for (side, team) in [(0, "team1"), (1, "team2")] {
        let glyphs = at_rest(
            &format!("{team}.counter.window = 0,0,0,0\n{team}.text.window = 0,0,0,0\n"),
            side,
        );
        assert_eq!(glyphs, at_rest("", side), "{team}");
        assert!(glyphs.iter().all(|glyph| glyph.clip.is_none()), "{team}: {glyphs:?}");
    }
}

#[test]
fn the_old_layout_keeps_both_sides_out_of_a_window_they_are_not_in() {
    // The audit's fragment: both parts at 100,180 or its mirror, both windows the top left corner.
    let keys = "pos = 100,180\nstart.x = -40\ncounter.font = 1,0,0\ncounter.shake = 0\ntext.font = 1,0,0\n\
                text.text = COMBO\ntext.offset = 5,0\ndisplaytime = 100\n";
    let windowed = format!("{keys}counter.window = 0,0,10,10\ntext.window = 0,0,10,10\n");
    let empty = format!("{keys}counter.window = 0,0,0,10\ntext.window = 0,0,0,10\n");
    let off = format!("{keys}counter.window = 0,0,0,0\ntext.window = 0,0,0,0\n");
    for side in 0..2 {
        let x = resting_x(&combos(keys)[side]);
        let shown = |keys: &str| drawn(keys, side, 1.0, &[(2, x)]).remove(0);
        assert_eq!(shown(keys).len(), 1 + 5, "side {side} without windows: the 2 and COMBO");
        assert_eq!(shown(&windowed), [], "side {side}: drawn wholly outside its windows");
        assert_eq!(shown(&empty), [], "side {side}: empty windows");
        assert_eq!(shown(&off), shown(keys), "side {side}: windows turned off");
    }
}

#[test]
fn a_part_cut_by_its_window_stays_cut_there_as_it_slides_and_its_hits_grow() {
    // The label's window ends at 60: as the combo slides in from -40 and grows from 9 hits to 10,
    // the label moves through it and the window stays put.
    let keys = layout("team1.text.window = 0,0,60,239\n");
    let unclipped_keys = layout("");
    let steps: Vec<(i32, i32)> = (-40..=30)
        .step_by(5)
        .map(|x| (9, x))
        .chain([(10, 30), (10, 25)])
        .collect();
    let clipped = drawn(&keys, 0, 1.0, &steps);
    let unclipped = drawn(&unclipped_keys, 0, 1.0, &steps);
    let mut cut = 0;
    for ((step, clipped), unclipped) in steps.iter().zip(&clipped).zip(&unclipped) {
        assert_eq!(
            parts(clipped, Part::Counter),
            parts(unclipped, Part::Counter),
            "{step:?}"
        );
        let text = parts(clipped, Part::Text);
        assert!(
            text.iter().all(|glyph| glyph.clip == Some([0, 0, 60, 239])),
            "{step:?}: {text:?}"
        );
        // What shows is every letter that reaches into the window, where it would be unclipped.
        let reaching: Vec<f32> = parts(unclipped, Part::Text)
            .iter()
            .map(|glyph| glyph.left)
            .filter(|&left| left < 60.0 && left + LETTER_WIDTH > 0.0)
            .collect();
        assert_eq!(lefts(&text), reaching, "{step:?}");
        if !reaching.is_empty() && reaching.len() < 5 {
            cut += 1;
        }
    }
    assert!(cut > 0, "the label is cut by its window on some step");
}

#[test]
fn a_parts_window_scales_with_the_output() {
    // At twice the size, 0, 0, 49, 49 is 2 × 49 wide and tall: its right and bottom edges are
    // left out (Ikemen-GO).
    let keys = "team1.pos = 10,20\nteam1.counter.font = 1,0,1\nteam1.counter.window = 0,0,49,49\n\
                team1.text.font = 1,0,1\nteam1.text.text = CO\nteam1.text.window = 0,0,49,49\n";
    let glyphs = drawn(keys, 0, 2.0, &[(12, 10)]).remove(0);
    assert_eq!(parts(&glyphs, Part::Counter).len(), 2, "{glyphs:?}");
    assert_eq!(parts(&glyphs, Part::Text).len(), 2, "{glyphs:?}");
    assert!(
        glyphs.iter().all(|glyph| glyph.clip == Some([0, 0, 98, 98])),
        "{glyphs:?}"
    );
}
