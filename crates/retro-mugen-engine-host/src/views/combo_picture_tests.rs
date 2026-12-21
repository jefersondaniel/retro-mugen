//! A combo counter's parts that are a sprite or an animation: read from a real
//! `[Combo]` section, drawn from a real sprite file beside a number written with a real font, and
//! looked at in what the engine would draw. A picture lives and plays as any fight screen
//! element's does, and is placed by what is measured, not by how wide it shows.

use std::sync::Arc;

use mugen_fight::{ComboState, FightScreenCombo, FightScreenDefinition};
use mugen_geometry::{CoordinateSpace, Size, Vec2};
use mugen_sprites::{SpriteFile, SpriteId};
use mugen_text::TextFile;

use super::combo_tests::{font, resting_x};
use super::ComboView;
use crate::views::element_view::{fight_flip_pixel, ElementSource, ElementView, FIGHT_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::sprite_file_of;
use crate::views::text::FIGHT_SCREEN_SHIFT;
use crate::views::text_tests::Page;

/// How wide each digit and each letter of [`font`] is.
const DIGIT_WIDTH: f32 = 3.0;
const LETTER_WIDTH: f32 = 4.0;
/// How wide the pictures are, each square, so a quad tells which it is: action 0's two frames,
/// and a sprite numbered as the font the counter writes with.
const FIRST_FRAME_WIDTH: u16 = 20;
const SECOND_FRAME_WIDTH: u16 = 7;
const FONT_GROUP_WIDTH: u16 = 9;

/// What a quad is, by how wide it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Drawn {
    Digit,
    Letter,
    FirstFrame,
    SecondFrame,
    FontGroupSprite,
}

impl Drawn {
    fn of(width: f32) -> Self {
        [
            (DIGIT_WIDTH, Self::Digit),
            (LETTER_WIDTH, Self::Letter),
            (f32::from(FIRST_FRAME_WIDTH), Self::FirstFrame),
            (f32::from(SECOND_FRAME_WIDTH), Self::SecondFrame),
            (f32::from(FONT_GROUP_WIDTH), Self::FontGroupSprite),
        ]
        .into_iter()
        .find(|(drawn_width, _)| *drawn_width == width)
        .map(|(_, drawn)| drawn)
        .unwrap_or_else(|| panic!("nothing drawn is {width} wide"))
    }
}

/// A quad drawn: what it is, and its top-left corner where it is placed (before the paletted
/// shift).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Quad {
    drawn: Drawn,
    corner: Vec2,
}

/// Action 0: the first frame for two ticks, then the second for two.
const ACTION: &str = "[Begin Action 0]\n0,0, 0,0, 2\n0,1, 0,0, 2\n";

/// A fight screen's combos, as `keys` write `[Combo]`, with the sprites and actions they draw.
pub(super) struct Fight {
    page: Page,
    sprites: Arc<SpriteFile>,
    definition: FightScreenDefinition,
    space: CoordinateSpace,
}

impl Fight {
    pub(super) fn new(keys: &str) -> Self {
        let text = TextFile::parse(&format!("[Combo]\n{keys}{ACTION}"));
        Self {
            page: Page::new(font()),
            sprites: sprite_file_of(
                &[
                    (SpriteId::new(0, 0), FIRST_FRAME_WIDTH),
                    (SpriteId::new(0, 1), SECOND_FRAME_WIDTH),
                    (SpriteId::new(1, 0), FONT_GROUP_WIDTH),
                ],
                |_| 0,
            ),
            definition: FightScreenDefinition::from_text("fight.def", &text),
            space: CoordinateSpace::fit_width(Size::new(320, 240), 320),
        }
    }

    /// The same, with its font as font 0 too.
    pub(super) fn with_font_zero(mut self) -> Self {
        self.page.fonts[0] = self.page.fonts[1].clone();
        self
    }

    pub(super) fn combo(&self, side: usize) -> &FightScreenCombo {
        &self.definition.combos[side]
    }

    /// Side `side`'s combo view, made as the fight screen makes it.
    pub(super) fn view(&mut self, side: usize) -> ComboView {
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

    /// Shows side `side`'s combo as `state` has it, and says what is drawn, left to right.
    fn show(&mut self, view: &mut ComboView, side: usize, state: &ComboState) -> Vec<Quad> {
        self.update(view, side, state);
        self.quads()
    }

    /// Shows side `side`'s combo as `state` has it.
    pub(super) fn update(&mut self, view: &mut ComboView, side: usize, state: &ComboState) {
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
        view.update(
            &mut self.page.renderer,
            &mut self.page.images,
            &mut self.page.layer,
            source,
            combo,
            state,
        )
        .unwrap();
    }

    fn quads(&mut self) -> Vec<Quad> {
        self.page
            .quads()
            .iter()
            .map(|quad| Quad {
                drawn: Drawn::of(quad.positions[1].x - quad.positions[0].x),
                corner: quad.positions[0],
            })
            .collect()
    }
}

/// Side `side`'s combo shown with `hits` at `x`, its pictures as a fight just made them.
fn at(combo: &FightScreenCombo, hits: i32, x: i32) -> ComboState {
    ComboState {
        hits,
        shown_hits: hits,
        timer: combo.display_time,
        shown: true,
        ..Default::default()
    }
    .at_x(x)
}

/// Moves on, one tick, the pictures of a combo `shown` or not, as the fight does.
pub(super) fn step_pictures(fight: &Fight, side: usize, state: &mut ComboState, shown: bool) {
    let combo = fight.combo(side);
    let animations = &fight.definition.animations;
    state.shown = shown;
    combo.counter.step(animations, &mut state.counter_picture, shown);
    combo.text.step(animations, &mut state.text_picture, shown);
}

fn kinds(quads: &[Quad]) -> Vec<Drawn> {
    quads.iter().map(|quad| quad.drawn).collect()
}

#[test]
fn both_sides_draw_a_counter_and_a_label_that_are_sprites() {
    // The audit's fragment: both parts sprite 0,0, at 100,180 and its mirror.
    let mut fight = Fight::new("pos = 100,180\ncounter.spr = 0,0\ntext.spr = 0,0\n");
    for side in 0..2 {
        let mut view = fight.view(side);
        let x = resting_x(fight.combo(side));
        let state = at(fight.combo(side), 2, x);
        let quads = fight.show(&mut view, side, &state);
        assert_eq!(kinds(&quads), [Drawn::FirstFrame; 2], "side {side}: {quads:?}");
        // Nothing measures either: both have their axis where the combo is.
        let corner = Vec2::new(x as f32, 180.0);
        assert!(quads.iter().all(|quad| quad.corner == corner), "side {side}: {quads:?}");
        let hidden = fight.show(&mut view, side, &ComboState::default());
        assert_eq!(hidden, [], "side {side}: hidden with the combo");
    }
}

#[test]
fn a_number_beside_a_label_that_is_a_sprite_keeps_its_place_and_places_the_label() {
    let keys = "team1.pos = 30,100\nteam1.counter.font = 1,0,1\nteam1.text.spr = 0,0\nteam1.text.offset = 12,3\n\
                team2.pos = 290,100\nteam2.counter.font = 1,0,-1\nteam2.text.spr = 0,0\nteam2.text.offset = -12,3\n";
    let mut fight = Fight::new(keys);
    // From the left: 12 at 30 and 34, 7 pixels wide, then the label's axis 12 past them.
    let mut view = fight.view(0);
    let state = at(fight.combo(0), 12, 30);
    let quads = fight.show(&mut view, 0, &state);
    assert_eq!(
        kinds(&quads),
        [Drawn::Digit, Drawn::Digit, Drawn::FirstFrame],
        "{quads:?}"
    );
    assert_eq!(quads[0].corner.x, 30.0);
    assert_eq!(quads[1].corner.x, 34.0);
    assert_eq!(quads[2].corner, Vec2::new(30.0 + 7.0 + 12.0, 103.0));
    // The generic element view draws the same parsed element at the same place: the control.
    let label = fight.combo(0).text.clone();
    let source = ElementSource {
        sprites: &fight.sprites,
        animations: &fight.definition.animations,
        fonts: &fight.page.fonts,
        space: fight.space,
        perspective: None,
        flip_pixel: fight_flip_pixel(&fight.space),
        frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: FIGHT_SCREEN_SHIFT,
    };
    let mut control = ElementView::create_on_layer(
        &mut fight.page.renderer,
        &mut fight.page.images,
        &mut fight.page.layer,
        source,
        &label,
        Vec2::new(37.0, 100.0),
    )
    .unwrap();
    control.set_visible(&mut fight.page.renderer, true).unwrap();
    let with_control = fight.quads();
    assert_eq!(
        with_control
            .iter()
            .filter(|quad| quad.drawn == Drawn::FirstFrame)
            .map(|quad| quad.corner)
            .collect::<Vec<_>>(),
        [quads[2].corner; 2]
    );
    // From the right: a label that is a picture writes nothing, so it measures nothing, and the
    // number ends where the combo is; the label's axis is at its offset from there.
    let mut fight = Fight::new(keys);
    let mut view = fight.view(1);
    let state = at(fight.combo(1), 12, 290);
    let quads = fight.show(&mut view, 1, &state);
    assert_eq!(
        kinds(&quads),
        [Drawn::FirstFrame, Drawn::Digit, Drawn::Digit],
        "{quads:?}"
    );
    assert_eq!(quads[0].corner, Vec2::new(290.0 - 12.0, 103.0));
    // The number is where it is beside a label that writes nothing: the control.
    let mut control = Fight::new(&keys.replace("team2.text.spr = 0,0", "team2.text.font = 1,0,-1"));
    let mut view = control.view(1);
    let digits = control.show(&mut view, 1, &state);
    assert_eq!(kinds(&digits), [Drawn::Digit, Drawn::Digit], "{digits:?}");
    assert_eq!(digits, quads[1..], "the number ends where the combo is");
}

#[test]
fn a_counter_that_is_a_picture_measures_nothing() {
    // Follows Ikemen-GO, where only a part written with a font is measured: a counter from the
    // left that is a picture moves its label by nothing, however wide its picture is.
    let label = "team1.pos = 30,100\nteam1.text.font = 1,0,1\nteam1.text.text = COMBO\nteam1.text.offset = 12,0\n";
    for (counter, picture) in [
        ("team1.counter.spr = 1,0\n", Drawn::FontGroupSprite),
        ("team1.counter.spr = 0,0\n", Drawn::FirstFrame),
        ("team1.counter.anim = 0\n", Drawn::FirstFrame),
    ] {
        let mut fight = Fight::new(&format!("{label}{counter}"));
        let mut view = fight.view(0);
        let state = at(fight.combo(0), 12, 30);
        let quads = fight.show(&mut view, 0, &state);
        let pictures: Vec<_> = quads.iter().filter(|quad| quad.drawn == picture).collect();
        assert_eq!(pictures.len(), 1, "{counter}: {quads:?}");
        assert_eq!(pictures[0].corner.x, 30.0, "{counter}");
        let letters: Vec<f32> = quads
            .iter()
            .filter(|quad| quad.drawn == Drawn::Letter)
            .map(|quad| quad.corner.x)
            .collect();
        assert_eq!(letters.len(), 5, "{counter}: {quads:?}");
        assert_eq!(letters[0], 30.0 + 12.0, "{counter}");
    }
}

/// What side `side`'s combo of `keys` draws on each tick, its pictures moved on as a fight moves
/// them, the combo shown on the ticks `shown` says, with `hits` and at `x` on each.
fn trace(keys: &str, side: usize, ticks: &[(bool, i32, i32)]) -> Vec<Vec<Drawn>> {
    let mut fight = Fight::new(keys);
    let mut view = fight.view(side);
    let mut state = ComboState::default();
    ticks
        .iter()
        .map(|&(shown, hits, x)| {
            step_pictures(&fight, side, &mut state, shown);
            state.hits = hits;
            state.shown_hits = hits;
            state = state.at_x(x);
            state.timer = fight.combo(side).display_time;
            fight
                .show(&mut view, side, &state)
                .iter()
                .map(|quad| quad.drawn)
                .filter(|drawn| !matches!(drawn, Drawn::Digit | Drawn::Letter))
                .collect()
        })
        .collect()
}

pub(super) const ANIMATED_LABEL: &str = "team1.pos = 30,100\nteam1.counter.font = 1,0,1\nteam1.text.anim = 0\n\
                              team1.text.offset = 12,0\nteam1.text.displaytime = -1\n\
                              team2.pos = 290,100\nteam2.counter.font = 1,0,-1\nteam2.text.anim = 0\n\
                              team2.text.offset = -12,0\nteam2.text.displaytime = -1\n";

#[test]
fn an_animated_label_plays_on_as_its_hits_grow_and_it_slides() {
    use Drawn::{FirstFrame as A, SecondFrame as B};
    for (side, start) in [(0, 10), (1, 300)] {
        // 9 hits, then 10 on the fourth tick, sliding all the while, then at rest: the label
        // plays its action through, from its LoopStart (its first frame) once it ends.
        let ticks: Vec<(bool, i32, i32)> = (0..8)
            .map(|tick| {
                let hits = if tick < 3 { 9 } else { 10 };
                let x = if side == 0 { start + tick * 9 } else { start - tick * 9 };
                (true, hits, x)
            })
            .collect();
        assert_eq!(
            trace(ANIMATED_LABEL, side, &ticks),
            [[A], [A], [B], [B], [A], [A], [B], [B]],
            "side {side}"
        );
        // Placed again and again where it already is, and written again with the same hits, it
        // plays on all the same.
        let still: Vec<_> = (0..6).map(|_| (true, 10, [30, 290][side])).collect();
        assert_eq!(
            trace(ANIMATED_LABEL, side, &still),
            [[A], [A], [B], [B], [A], [A]],
            "side {side}"
        );
    }
}

#[test]
fn a_pictures_life_and_its_return_are_any_elements() {
    use Drawn::{FirstFrame as A, SecondFrame as B};
    let none = Vec::new;
    // `displaytime` 3: the picture is drawn three ticks, then hidden while it isn't started again.
    let ending = ANIMATED_LABEL.replace("team1.text.displaytime = -1", "team1.text.displaytime = 3");
    let shown: Vec<_> = (0..7).map(|_| (true, 10, 30)).collect();
    assert_eq!(
        trace(&ending, 0, &shown),
        [vec![A], vec![A], vec![B], none(), none(), none(), none()]
    );
    // Not given, or -1, it lives on. Shown on the third tick, it is made then; hidden with the
    // combo from the fifth to the seventh, it plays on; shown again on the eighth, it comes back
    // where it had got to. Follows Ikemen-GO, whose default `displaytime` never ends a picture.
    let not_given = ANIMATED_LABEL.replace("team1.text.displaytime = -1\n", "");
    let hidden_then_back: Vec<_> = [false, false, true, true, false, false, false, true, true]
        .into_iter()
        .map(|shown| (shown, 10, 30))
        .collect();
    for label in [not_given.as_str(), ANIMATED_LABEL] {
        assert_eq!(
            trace(label, 0, &hidden_then_back),
            [
                none(),
                none(),
                vec![A],
                vec![A],
                none(),
                none(),
                none(),
                vec![A],
                vec![B]
            ],
            "{label}"
        );
    }
}

/// Follows Ikemen-GO: the second side's number is drawn as the first side's is, beside a label
/// that draws nothing too.
#[test]
fn the_second_sides_number_is_drawn_whatever_its_label_is() {
    let digits = |label: &str| {
        let mut fight = Fight::new(&format!("team2.pos = 290,100\nteam2.counter.font = 1,0,-1\n{label}"));
        let mut view = fight.view(1);
        let state = at(fight.combo(1), 12, 290);
        let mut quads = fight.show(&mut view, 1, &state);
        quads.retain(|quad| quad.drawn == Drawn::Digit);
        quads
    };
    let alone = digits("");
    assert_eq!(alone.len(), 2);
    for label in [
        "team2.text.font = -1,0\nteam2.text.text = COMBO\n",
        "team2.text.spr = -1,0\n",
        "team2.text.anim = -1\n",
        "team2.text.spr = 0,0\n",
    ] {
        assert_eq!(digits(label), alone, "{label}");
    }
}
