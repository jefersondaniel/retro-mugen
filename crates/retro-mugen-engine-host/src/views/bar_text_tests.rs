//! A life or power bar's `mid` or `front` written with a font, read from a `fight.def` and drawn
//! on the engine's real renderer without a GPU: where its letters land as its fill moves.
//!
//! A bar's fill is drawn clipped to the stretch it fills.

use engine::prelude::*;
use mugen_animations::AnimationFile;
use mugen_elements::ElementState;
use mugen_expressions::cell;
use mugen_fight::{BarElements, BarSpan, FightScreenDefinition, FightScreenLayout, FightScreenState, Player};
use mugen_fonts::{Font, FontFile, FontVersion2Definition};
use mugen_geometry::{CoordinateSpace, Size};
use mugen_sprites::SpriteId;
use mugen_text::TextFile;

use super::combo_allocation_tests::allocations;
use super::{BarView, ElementMaker, FightScreenLayers};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{fight_flip_pixel, ElementSource, FIGHT_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::sprite_file_of;
use crate::views::text::FIGHT_SCREEN_SHIFT;
use crate::views::text_tests::Page;

/// Every letter of the font is this wide, with no spacing between them.
const LETTER_WIDTH: u16 = 8;
/// From one line to the next: the font's height, with no spacing.
const LINE_HEIGHT: f32 = 8.0;
/// Where the bar is, `p1.pos`: low enough that its first line is on the screen.
const BAR_POSITION: Vec2 = Vec2::new(10.0, 20.0);
/// The screen, as wide as the motif.
const SCREEN: Size = Size::new(320, 240);

fn font() -> Font {
    let letters: Vec<_> = ('A'..='D')
        .map(|letter| (SpriteId::new(0, letter as i32), LETTER_WIDTH))
        .collect();
    let sprites = sprite_file_of(&letters, |_| 0);
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 8,8\nSpacing = 0,0\nFile = font.sff\n").unwrap();
    Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap())
}

fn space() -> CoordinateSpace {
    CoordinateSpace::fit_width(SCREEN, SCREEN.width)
}

/// The first life bar of a `fight.def` whose `[Lifebar]` has `keys` as well as its place.
fn life_bar(keys: &str) -> BarElements {
    let text = format!(
        "[Lifebar]\np1.pos = {},{}\np1.range.x = 0,100\n{keys}",
        BAR_POSITION.x, BAR_POSITION.y
    );
    let definition = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(&text));
    definition.layout(FightScreenLayout::Single).life_bars[0].bar.clone()
}

/// A life bar made as the fight screen makes it, on its page.
struct DrawnBar {
    page: Page,
    layers: FightScreenLayers,
    bar: BarElements,
    view: BarView,
}

impl DrawnBar {
    /// The first life bar of a `fight.def` with `keys`.
    fn new(keys: &str) -> Self {
        Self::of(life_bar(keys))
    }

    fn of(bar: BarElements) -> Self {
        let mut page = Page::new(font());
        let mut layers = {
            let mut layer = || DrawLayer::from_layer(page.renderer.create_layer(LayerConfig { priority: 0 }).unwrap());
            FightScreenLayers {
                under_players: layer(),
                over_players: layer(),
                over_stage: layer(),
                combos: [layer(), layer(), layer()],
            }
        };
        let sprites = sprite_file_of(&[(SpriteId::new(5, 0), 4)], |_| 0);
        let animations = AnimationFile::default();
        let mut maker = ElementMaker {
            renderer: &mut page.renderer,
            images: &mut page.images,
            layers: &mut layers,
            source: ElementSource {
                sprites: &sprites,
                animations: &animations,
                fonts: &page.fonts,
                space: space(),
                perspective: None,
                flip_pixel: fight_flip_pixel(&space()),
                frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
                right_aligned_shift: FIGHT_SCREEN_SHIFT,
            },
        };
        let view = BarView::create(&mut maker, &bar).unwrap();
        Self {
            page,
            layers,
            bar,
            view,
        }
    }

    /// Shows the bar's front filled from its left end to `right`, excluded, in output pixels,
    /// and none of it for `None`. Gives how many allocations that took.
    fn fill_front_to(&mut self, right: Option<i32>) -> usize {
        let sprites = sprite_file_of(&[(SpriteId::new(5, 0), 4)], |_| 0);
        let animations = AnimationFile::default();
        let source = ElementSource {
            sprites: &sprites,
            animations: &animations,
            fonts: &self.page.fonts,
            space: space(),
            perspective: None,
            flip_pixel: fight_flip_pixel(&space()),
            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: FIGHT_SCREEN_SHIFT,
        };
        let span = right.map(|right| BarSpan {
            left: BAR_POSITION.x as i32,
            right,
        });
        let before = allocations();
        self.view
            .front
            .update(
                &mut self.page.renderer,
                &mut self.page.images,
                &mut self.layers,
                source,
                &self.bar.front,
                &ElementState::new(),
                span,
            )
            .unwrap();
        allocations() - before
    }

    /// Shows the bar's mid in `span`, and none of it for `None`.
    fn show_mid(&mut self, span: Option<BarSpan>) {
        let sprites = sprite_file_of(&[(SpriteId::new(5, 0), 4)], |_| 0);
        let animations = AnimationFile::default();
        let source = ElementSource {
            sprites: &sprites,
            animations: &animations,
            fonts: &self.page.fonts,
            space: space(),
            perspective: None,
            flip_pixel: fight_flip_pixel(&space()),
            frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: FIGHT_SCREEN_SHIFT,
        };
        self.view
            .mid
            .update(
                &mut self.page.renderer,
                &mut self.page.images,
                &mut self.layers,
                source,
                &self.bar.mid,
                &ElementState::new(),
                span,
            )
            .unwrap();
    }

    /// The left and right edges of what clips each picture it draws, in output pixels.
    fn clips(&mut self) -> Vec<(i32, i32)> {
        self.page
            .quads()
            .iter()
            .map(|quad| {
                let clip = quad.state.clip.expect("a bar's fill is clipped to its span");
                (clip.x, clip.x + clip.width as i32)
            })
            .collect()
    }

    /// The lines it draws, each as the left edges of its letters from where the front is
    /// written, top to bottom.
    fn lines(&mut self) -> Vec<Vec<f32>> {
        let mut lines: Vec<(f32, Vec<f32>)> = Vec::new();
        for quad in self.page.quads() {
            let corner = quad.positions[0];
            match lines.iter_mut().find(|(top, _)| *top == corner.y) {
                Some((_, letters)) => letters.push(corner.x - BAR_POSITION.x),
                None => lines.push((corner.y, vec![corner.x - BAR_POSITION.x])),
            }
        }
        lines.sort_by(|first, second| first.0.total_cmp(&second.0));
        for pair in lines.windows(2) {
            assert_eq!(pair[1].0 - pair[0].0, LINE_HEIGHT, "one line under the other");
        }
        lines.into_iter().map(|(_, letters)| letters).collect()
    }
}

/// A front written `ABCD` with a font, wrapping at any character under `textwrap = c`
/// (Ikemen-GO), and `keys` of its own.
fn written_front(keys: &str) -> DrawnBar {
    DrawnBar::new(&format!(
        "p1.front.font = 1,0,1\np1.front.text = \"ABCD\"\np1.front.textwrap = c\n{keys}"
    ))
}

// Our own rule for the tests below: a fill written with a font that wraps lays its lines out
// again where it ends, as its fill moves; past the screen's edge, at the screen's; and with a
// window, at its window's, however full it is.

#[test]
fn a_fill_written_with_a_font_wraps_at_the_fills_right_edge_as_it_moves() {
    let mut bar = written_front("");
    let start = BAR_POSITION.x as i32;
    bar.fill_front_to(Some(start + 101));
    assert_eq!(bar.lines(), [vec![0.0, 8.0, 16.0, 24.0]], "room for every letter");
    bar.fill_front_to(Some(start + 17));
    assert_eq!(bar.lines(), [vec![0.0, 8.0], vec![0.0, 8.0]], "room for two");
    bar.fill_front_to(Some(start + 9));
    assert_eq!(
        bar.lines(),
        [vec![0.0], vec![0.0], vec![0.0], vec![0.0]],
        "room for one"
    );
    bar.fill_front_to(Some(start + 101));
    assert_eq!(bar.lines(), [vec![0.0, 8.0, 16.0, 24.0]], "and back on one line");
}

#[test]
fn a_fill_past_the_screens_edge_wraps_at_the_screens() {
    // Written 20 pixels short of the screen's right edge: room for two letters there.
    const WRITTEN_AT: f32 = 290.0;
    let mut bar = written_front(&format!("p1.front.offset = {WRITTEN_AT},0\n"));
    let start = BAR_POSITION.x as i32;
    bar.fill_front_to(Some(start + SCREEN.width as i32 * 2));
    let pair = vec![WRITTEN_AT, WRITTEN_AT + f32::from(LETTER_WIDTH)];
    assert_eq!(bar.lines(), [pair.clone(), pair]);
}

#[test]
fn a_fill_with_a_window_wraps_at_its_window_however_full() {
    // A window 17 pixels wide from where the front is written: room for two letters.
    let window_right = BAR_POSITION.x as i32 + 17;
    let mut bar = written_front(&format!("p1.front.window = 0,0,{window_right},239\n"));
    let start = BAR_POSITION.x as i32;
    let two_lines = [vec![0.0, 8.0], vec![0.0, 8.0]];
    bar.fill_front_to(Some(start + 101));
    assert_eq!(bar.lines(), two_lines, "full");
    bar.fill_front_to(Some(start + 40));
    assert_eq!(bar.lines(), two_lines, "less full");
}

#[test]
fn a_fill_that_doesnt_wrap_stays_one_line_however_full() {
    let mut bar = DrawnBar::new("p1.front.font = 1,0,1\np1.front.text = \"ABCD\"\n");
    bar.fill_front_to(Some(BAR_POSITION.x as i32 + 101));
    assert_eq!(bar.lines(), [vec![0.0, 8.0, 16.0, 24.0]]);
    bar.fill_front_to(Some(BAR_POSITION.x as i32 + 16));
    assert_eq!(bar.lines(), [vec![0.0, 8.0]], "one line, clipped to the fill");
}

#[test]
fn a_wrapping_fill_allocates_nothing_as_it_moves_and_a_sprite_fill_neither() {
    let mut bar = written_front("");
    let start = BAR_POSITION.x as i32;
    // Its first frame shows it, and wraps it the first time.
    bar.fill_front_to(Some(start + 101));
    for right in [17, 9, 101, 30, 9, 17] {
        assert_eq!(bar.fill_front_to(Some(start + right)), 0, "filled to {right}");
    }
    let mut sprite = DrawnBar::new("p1.front.spr = 5,0\n");
    sprite.fill_front_to(Some(start + 101));
    for right in [17, 9, 101] {
        assert_eq!(
            sprite.fill_front_to(Some(start + right)),
            0,
            "a sprite filled to {right}"
        );
    }
}

/// The first power bar of a `fight.def` whose `[Powerbar]` has `keys` as well as its place.
fn power_bar(keys: &str) -> mugen_fight::PowerBar {
    let text = format!(
        "[Powerbar]\np1.pos = {},{}\np1.range.x = 0,100\n{keys}",
        BAR_POSITION.x, BAR_POSITION.y
    );
    let definition = FightScreenDefinition::from_text("data/fight.def", &TextFile::parse(&text));
    definition.power_bars[0].clone()
}

/// A power bar's mid shows from where its front ends to the power it trails, and shrinks as that
/// power falls toward the front; with nothing to trail, it doesn't show. Follows Ikemen-GO.
#[test]
fn a_power_bars_mid_spans_from_the_fronts_end_to_the_power_it_trails() {
    // A sprite 4 pixels wide, stretched over the whole bar.
    let power = power_bar("p1.mid.spr = 5,0\np1.mid.scale = 30,1\n");
    let mut bar = DrawnBar::of(power.bar.clone());
    let mut player = Player::default();
    player.cells[cell::POWER] = player.power_maximum();
    let opponent = Player {
        side: 1,
        ..Player::default()
    };
    let players = [player, opponent];
    let mut state = FightScreenState::new(&players).power_bars[0];
    let scale = space().scale;
    let mut show = |bar: &mut DrawnBar, shown_power: i32, mid_power: i32| {
        state.shown_power = shown_power;
        state.mid_power = mid_power;
        let front = power.front_span(&players[0], &state, scale);
        bar.show_mid(power.mid_span(&players[0], &state, scale));
        (front, bar.clips())
    };
    // Full: nothing behind the front.
    assert_eq!(show(&mut bar, 3000, 3000).1, []);
    // Half the power gone at once: the front fills 51 of the bar's 101 pixels, and the mid the
    // rest of what was there.
    let (front, clips) = show(&mut bar, 1500, 3000);
    assert_eq!(front.map(|span| span.right), Some(61));
    assert_eq!(clips, [(61, 111)]);
    // The mid falls toward the front, and goes once it reaches it.
    assert_eq!(show(&mut bar, 1500, 2250).1, [(61, 86)]);
    assert_eq!(show(&mut bar, 1500, 1500).1, []);
}
