//! A whole storyboard on the engine's real renderer, without a GPU: which scenes' images it
//! holds as it plays, and what it shows when a scene starts before its images are made.

use std::fmt::Write;
use std::sync::Arc;

use engine::prelude::*;
use engine::{RenderPrimitive, RenderQuad, RenderStats, Renderer};
use mugen_geometry::{CoordinateSpace, Size};
use mugen_input::TickInput;
use mugen_screens::{StoryboardDefinition, StoryboardState};
use mugen_sprites::{Color as SpriteColor, SpriteFile, SpriteId};
use mugen_text::TextFile;
use retro_mugen_game::Storyboard;

use crate::images::SharedFonts;
use crate::views::fight_screen_view::combo_allocation_tests::allocations;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::storyboard_view::StoryboardView;
use crate::views::tests::sprite_file_of;

const SCREEN: Size = Size::new(320, 240);
/// The group of the sprites of scene `n`'s animation is this plus `n`.
const FIRST_GROUP: i32 = 10;

/// A storyboard of `scenes`, each `ticks` long, whose scene `n` plays action `n`, of `frames[n]`
/// frames, each a sprite of its own, of side `side`.
struct Fixture {
    storyboard: Storyboard,
}

impl Fixture {
    fn new(ticks: &[u32], frames: &[i32], side: u16) -> Self {
        let mut source = String::from("[SceneDef]\nspr = scenes.sff\n");
        for (scene, ticks) in ticks.iter().enumerate() {
            write!(source, "[Scene {scene}]\nend.time = {ticks}\nlayer0.anim = {scene}\n").unwrap();
        }
        let mut sprites = Vec::new();
        for (scene, &count) in frames.iter().enumerate() {
            writeln!(source, "[Begin Action {scene}]").unwrap();
            for image in 0..count {
                let sprite = SpriteId::new(FIRST_GROUP + scene as i32, image);
                writeln!(source, "{},{}, 0,0, 1", sprite.group, sprite.image).unwrap();
                sprites.push((sprite, side));
            }
        }
        let file: Arc<SpriteFile> = sprite_file_of(&sprites, |_| 0);
        Self {
            storyboard: Storyboard {
                definition: StoryboardDefinition::from_text("scenes.def", &TextFile::parse(&source), "en"),
                sprites: file,
                background_sprites: Vec::new(),
                sounds: None,
                fonts: Default::default(),
            },
        }
    }
}

fn renderer() -> Renderer {
    let mut renderer = engine::host::RuntimeBuilder::new()
        .unwrap()
        .take_renderer(engine::RendererConfig::default())
        .unwrap();
    renderer
        .set_logical_viewport(ViewportConfig {
            size: uvec2(SCREEN.width, SCREEN.height),
            projection: Projection::Letterbox,
        })
        .unwrap();
    renderer
}

/// What a frame did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Frame {
    /// The game waited, the last frame staying.
    Held,
    /// A tick ran and the storyboard showed it.
    Shown,
}

/// Plays one frame as the program does: the warm-up holds the game, or a tick runs, the
/// warm-up is asked again, and the storyboard shows; then a host renders and reports it. Counts
/// the quads drawn, leaving out those that only upload a prewarmed texture, which have no area.
fn frame(
    renderer: &mut Renderer,
    view: &mut StoryboardView,
    storyboard: &Storyboard,
    state: &mut StoryboardState,
) -> (Frame, usize) {
    let mut held = view.warm_up(renderer).unwrap();
    if !held {
        state.tick(&storyboard.definition, &TickInput::default());
        held = view.warm_up(renderer).unwrap();
    }
    if !held {
        view.show(renderer, &mut LayerPriorities::default(), storyboard, state)
            .unwrap();
    }
    let mut primitives = Vec::new();
    renderer.render_primitives_into(&mut primitives);
    renderer.record_render(&RenderStats::default());
    let quads = primitives
        .iter()
        .filter(|primitive| matches!(primitive, RenderPrimitive::Quad(quad) if quad.positions != [Vec2::ZERO; 4]))
        .count();
    (if held { Frame::Held } else { Frame::Shown }, quads)
}

fn view_of(renderer: &mut Renderer, storyboard: &Storyboard) -> StoryboardView {
    let space = CoordinateSpace::fit_width(SCREEN, SCREEN.width);
    StoryboardView::within(
        renderer,
        &SharedFonts::default(),
        space,
        storyboard,
        retro_mugen_game::MemoryBudget::DEFAULT.storyboard_scenes(),
    )
    .unwrap()
}

#[test]
fn a_storyboard_holds_the_images_of_the_scene_it_shows_and_the_next_and_frees_each_once_the_next_starts() {
    const SCENES: usize = 4;
    const TICKS: u32 = 30;
    let fixture = Fixture::new(&[TICKS; SCENES], &[4; SCENES], 32);
    let storyboard = &fixture.storyboard;
    let mut renderer = renderer();
    let mut view = view_of(&mut renderer, storyboard);
    assert_eq!(
        view.held_scenes(),
        (Some(0), Some(1)),
        "the first scene, and the next to come"
    );
    let one_scene = view.scene_atlas_bytes(&renderer);
    assert!(one_scene > 0, "only the first scene's images are made at first");

    let mut state = StoryboardState::new(&storyboard.definition);
    let mut held_after_start = 0;
    let mut shown = 0;
    let mut most_bytes = 0;
    let mut seen = Vec::new();
    while state.started_scene() != Some(SCENES - 1) || shown < TICKS {
        let (done, _) = frame(&mut renderer, &mut view, storyboard, &mut state);
        match done {
            Frame::Shown => shown += 1,
            Frame::Held if state.started_scene().is_some() => held_after_start += 1,
            Frame::Held => {}
        }
        most_bytes = most_bytes.max(view.scene_atlas_bytes(&renderer));
        if seen.last() != Some(&view.held_scenes()) {
            seen.push(view.held_scenes());
        }
    }
    assert_eq!(
        seen,
        [
            (Some(0), Some(1)),
            (Some(1), Some(2)),
            (Some(2), Some(3)),
            (Some(3), None)
        ],
        "a scene's images go when the one after it starts"
    );
    assert_eq!(held_after_start, 0, "each scene was ready before it started");
    assert!(
        most_bytes <= 2 * one_scene,
        "{most_bytes} bytes held at most, for scenes of {one_scene}"
    );
}

#[test]
fn a_scene_that_starts_before_its_images_are_made_shows_at_once_and_makes_the_rest_as_it_plays() {
    // The second scene has far more sprites than the first's warm-up and one tick can make.
    let fixture = Fixture::new(&[1, 40], &[1, 400], 8);
    let storyboard = &fixture.storyboard;
    let mut renderer = renderer();
    let mut view = view_of(&mut renderer, storyboard);
    let mut state = StoryboardState::new(&storyboard.definition);
    let mut frames = Vec::new();
    while view.shown_scene() != Some(1) {
        frames.push(frame(&mut renderer, &mut view, storyboard, &mut state));
    }
    let first_shown = frames.iter().position(|&(done, _)| done == Frame::Shown).unwrap();
    assert!(
        frames[first_shown..].iter().all(|&(done, _)| done == Frame::Shown),
        "once the storyboard has started, the game never waits: {frames:?}"
    );
    assert!(!view.current_is_made(), "it started before its images were all made");
    let first_frame = *frames.last().unwrap();
    assert_eq!(first_frame.1, 1, "its first frame draws its sprite");
    for _ in 0..30 {
        assert_eq!(
            frame(&mut renderer, &mut view, storyboard, &mut state),
            first_frame,
            "and every frame after, without waiting"
        );
    }
    assert!(view.current_is_made(), "the rest are made as it plays");
    assert_eq!(
        view.held_scenes(),
        (Some(1), None),
        "the first scene's images went once the second started"
    );
}

/// The side of the fading scene's two sprites, and how far right the additive one is of the
/// opaque one, so they overlap by half.
const FADING_SIDE: u16 = 32;
const ADDITIVE_LEFT: f32 = 16.0;
/// A point only the opaque sprite is on, one both are, one only the additive one, and one where
/// nothing is drawn.
const POINTS: [Vec2; 4] = [
    Vec2::new(8.5, 8.5),
    Vec2::new(24.5, 8.5),
    Vec2::new(40.5, 8.5),
    Vec2::new(200.5, 200.5),
];
/// Red, green and blue, each 0 to 1.
type Channels = [f32; 3];
/// What a sprite's pixels are taken to be in [`composed`], before their item's colours: the two
/// sprites add up past full green where they overlap.
const SAMPLE: Channels = [0.2, 0.6, 0.4];
const FADE_TICKS: usize = 4;
/// The fading scene: its fade-in, two ticks unfaded, then its fade-out.
const FADING_SCENE_TICKS: usize = 2 * FADE_TICKS + 2;

/// A scene without `clearcolor`, of an opaque sprite and an additive one over half of it, that
/// fades in from `fade_in` and out to `fade_out`; then a scene of the opaque sprite, unfaded.
fn fading_storyboard(fade_in: &str, fade_out: &str) -> Storyboard {
    let source = format!(
        "[SceneDef]\nspr = scenes.sff\n\
         [Scene 0]\nend.time = {FADING_SCENE_TICKS}\nlayer0.anim = 0\nlayer1.anim = 1\n\
         fadein.time = {FADE_TICKS}\nfadein.col = {fade_in}\n\
         fadeout.time = {FADE_TICKS}\nfadeout.col = {fade_out}\n\
         [Scene 1]\nend.time = 5\nlayer0.anim = 0\n\
         [Begin Action 0]\n1,0, 0,0, -1\n[Begin Action 1]\n1,0, {ADDITIVE_LEFT},0, -1, , A\n"
    );
    Storyboard {
        definition: StoryboardDefinition::from_text("scenes.def", &TextFile::parse(&source), "en"),
        sprites: sprite_file_of(&[(SpriteId::new(1, 0), FADING_SIDE)], |_| 0),
        background_sprites: Vec::new(),
        sounds: None,
        fonts: Default::default(),
    }
}

/// What a tick of a storyboard draws.
struct Drawn {
    clear: Color,
    quads: Vec<RenderQuad>,
    /// How faded it is, out of 256.
    level: u16,
}

/// Every tick of `storyboard` as it draws, the first [`FADING_SCENE_TICKS`] the fading scene's.
fn drawn_ticks(storyboard: &Storyboard) -> Vec<Drawn> {
    let mut renderer = renderer();
    let mut view = view_of(&mut renderer, storyboard);
    let mut state = StoryboardState::new(&storyboard.definition);
    let mut ticks = Vec::new();
    while ticks.len() < FADING_SCENE_TICKS + 2 {
        if frame(&mut renderer, &mut view, storyboard, &mut state).0 == Frame::Held {
            continue;
        }
        let mut primitives = Vec::new();
        renderer.render_primitives_into(&mut primitives);
        let quads = primitives.into_iter().filter_map(|primitive| match primitive {
            RenderPrimitive::Quad(quad) if quad.positions != [Vec2::ZERO; 4] => Some(quad),
            _ => None,
        });
        ticks.push(Drawn {
            clear: renderer.clear_color(),
            quads: quads.collect(),
            level: state.fade().level,
        });
    }
    ticks
}

fn channels(color: Color) -> Channels {
    [color.r, color.g, color.b]
}

/// Whether `quad` fills the screen.
fn fills_the_screen(quad: &RenderQuad) -> bool {
    let left_top = quad.positions.iter().copied().reduce(Vec2::min).unwrap();
    let right_bottom = quad.positions.iter().copied().reduce(Vec2::max).unwrap();
    left_top == Vec2::ZERO && right_bottom == Vec2::new(SCREEN.width as f32, SCREEN.height as f32)
}

/// The colour of `point` once a tick's quads are blended in their order over its clear colour, as
/// the engine says its blend modes work.
fn composed(drawn: &Drawn, point: Vec2) -> Channels {
    let mut picture = channels(drawn.clear);
    for quad in &drawn.quads {
        let left_top = quad.positions.iter().copied().reduce(Vec2::min).unwrap();
        let right_bottom = quad.positions.iter().copied().reduce(Vec2::max).unwrap();
        if point.cmplt(left_top).any() || point.cmpgt(right_bottom).any() {
            continue;
        }
        // The rectangle that fills the screen is a white image; everything else is a sprite.
        let sample = if fills_the_screen(quad) { [1.0; 3] } else { SAMPLE };
        let multiplied = channels(quad.color_mod);
        let added = channels(quad.color_transform.add_color());
        let alpha = quad.color_mod.a;
        picture = std::array::from_fn(|channel| {
            let source = sample[channel] * multiplied[channel] + added[channel];
            let under = picture[channel];
            let blended = match quad.state.blend {
                BlendMode::Alpha => source * alpha + under * (1.0 - alpha),
                BlendMode::Add => under + source * alpha,
                other => panic!("no item here blends with {other:?}"),
            };
            blended.clamp(0.0, 1.0)
        });
    }
    picture
}

/// The unfaded colours at [`POINTS`].
fn unfaded_picture() -> [Channels; 4] {
    let both = SAMPLE.map(|channel| (2.0 * channel).min(1.0));
    [SAMPLE, both, SAMPLE, [0.0; 3]]
}

/// The levels of the fading scene's ticks, and of two ticks of the scene after.
const FADING_LEVELS: [u16; FADING_SCENE_TICKS + 2] = [0, 64, 128, 192, 256, 256, 192, 128, 64, 0, 256, 256];

/// Follows Ikemen-GO: the fade's colour lies over the whole finished picture at the share the
/// fade covers, over an additive sprite and where nothing is drawn alike.
#[test]
fn a_fade_through_any_colour_mixes_the_whole_picture_with_it() {
    for (written, color) in [
        ("0,128,255", SpriteColor::new(0, 128, 255)),
        ("255,255,255", SpriteColor::WHITE),
    ] {
        let color = [color.red, color.green, color.blue].map(|channel| f32::from(channel) / f32::from(u8::MAX));
        let ticks = drawn_ticks(&fading_storyboard(written, written));
        let levels: Vec<u16> = ticks.iter().map(|drawn| drawn.level).collect();
        assert_eq!(levels, FADING_LEVELS);
        for (tick, drawn) in ticks[..FADING_SCENE_TICKS].iter().enumerate() {
            let kept = f32::from(drawn.level) / 256.0;
            for (point, unfaded) in POINTS.into_iter().zip(unfaded_picture()) {
                let shown = composed(drawn, point);
                for channel in 0..3 {
                    let expected = unfaded[channel] * kept + color[channel] * (1.0 - kept);
                    assert!(
                        (shown[channel] - expected).abs() < 1.0e-5,
                        "{written}, tick {tick}, at {point}, channel {channel}: {shown:?} against {expected}"
                    );
                }
            }
        }
    }
}

/// The rectangle is the last thing drawn, only while the fade covers something, and neither the
/// items under it nor the clear colour change.
#[test]
fn a_fade_through_a_colour_is_one_rectangle_over_untouched_items() {
    for written in ["0,128,255", "255,255,255"] {
        for (tick, drawn) in drawn_ticks(&fading_storyboard(written, written)).iter().enumerate() {
            let items = if tick < FADING_SCENE_TICKS { 2 } else { 1 };
            let covered = drawn.level < 256;
            assert_eq!(
                drawn.quads.len(),
                items + usize::from(covered),
                "{written}, tick {tick}"
            );
            assert_eq!(drawn.clear, Color::BLACK, "{written}, tick {tick}");
            for item in &drawn.quads[..items] {
                assert!(!fills_the_screen(item));
                assert_eq!(item.color_mod, Color::WHITE, "{written}, tick {tick}");
                assert!(!item.color_transform.add_color().r.is_normal());
            }
            if let Some(cover) = drawn.quads.get(items) {
                assert!(fills_the_screen(cover), "{written}, tick {tick}");
                assert_eq!(cover.state.blend, BlendMode::Alpha);
                assert_eq!(cover.color_mod.a, 1.0 - f32::from(drawn.level) / 256.0);
            }
        }
    }
}

/// A fade through black draws no rectangle: the items are multiplied, as low-end devices need,
/// and where they overlap they add up, to full brightness at most, once multiplied.
#[test]
fn a_fade_through_black_multiplies_the_items_and_draws_nothing_more() {
    let ticks = drawn_ticks(&fading_storyboard("0,0,0", "0,0,0"));
    for (tick, drawn) in ticks.iter().enumerate() {
        let items = if tick < FADING_SCENE_TICKS { 2 } else { 1 };
        assert_eq!(drawn.quads.len(), items, "tick {tick}");
        let kept = f32::from(drawn.level) / 256.0;
        for item in &drawn.quads {
            assert_eq!(item.color_mod, Color::rgb(kept, kept, kept), "tick {tick}");
        }
        if tick < FADING_SCENE_TICKS {
            let alone = SAMPLE.map(|channel| channel * kept);
            let both = SAMPLE.map(|channel| (2.0 * channel * kept).min(1.0));
            for (point, expected) in POINTS.into_iter().zip([alone, both, alone, [0.0; 3]]) {
                let shown = composed(drawn, point);
                for channel in 0..3 {
                    assert!(
                        (shown[channel] - expected[channel]).abs() < 1.0e-5,
                        "tick {tick}, at {point}: {shown:?} against {expected:?}"
                    );
                }
            }
        }
    }
}

/// A scene that fades in from a colour and out to black draws the rectangle for the first alone.
#[test]
fn a_scene_can_fade_in_from_a_colour_and_out_to_black() {
    let ticks = drawn_ticks(&fading_storyboard("255,255,255", "0,0,0"));
    for (tick, drawn) in ticks[..FADING_SCENE_TICKS].iter().enumerate() {
        let fading_in = tick < FADE_TICKS;
        assert_eq!(drawn.quads.len(), 2 + usize::from(fading_in), "tick {tick}");
        let kept = if fading_in { 1.0 } else { f32::from(drawn.level) / 256.0 };
        for item in &drawn.quads[..2] {
            assert_eq!(item.color_mod, Color::rgb(kept, kept, kept), "tick {tick}");
        }
    }
}

#[test]
fn a_fade_through_a_colour_allocates_nothing_once_its_scene_shows() {
    let storyboard = fading_storyboard("0,128,255", "255,255,255");
    let mut renderer = renderer();
    let mut view = view_of(&mut renderer, &storyboard);
    let mut state = StoryboardState::new(&storyboard.definition);
    while frame(&mut renderer, &mut view, &storyboard, &mut state).0 == Frame::Held {}
    for tick in 1..FADING_SCENE_TICKS {
        state.tick(&storyboard.definition, &TickInput::default());
        let before = allocations();
        view.show(&mut renderer, &mut LayerPriorities::default(), &storyboard, &state)
            .unwrap();
        assert_eq!(allocations() - before, 0, "tick {tick}");
        let mut primitives = Vec::new();
        renderer.render_primitives_into(&mut primitives);
        renderer.record_render(&RenderStats::default());
    }
}
