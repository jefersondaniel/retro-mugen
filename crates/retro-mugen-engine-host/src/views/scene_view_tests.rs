//! A storyboard scene on the engine's real renderer, without a GPU: what its window clips, and
//! which sprite file its background draws from.

use std::sync::Arc;

use engine::prelude::*;
use engine::{RenderPrimitive, RenderQuad, Renderer};
use mugen_geometry::{CoordinateSpace, Size};
use mugen_input::TickInput;
use mugen_screens::{StoryboardDefinition, StoryboardState};
use mugen_sprites::{SpriteFile, SpriteId};
use mugen_text::TextFile;
use retro_mugen_game::Storyboard;

use crate::images::ScreenImages;
use crate::views::background::copy_plan::ANIMATION_MASK;
use crate::views::background_view::viewport;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::scene_view::{SceneContext, SceneView};
use crate::views::screen_clear::ScreenClear;
use crate::views::storyboard_view::scene_clear;
use crate::views::tests::sprite_file_of;

const SCREEN: Size = Size::new(320, 240);
/// The background's sprite and the layer's, told apart by their sizes.
const BACKGROUND_SIZE: u16 = 8;
const LAYER_SIZE: u16 = 16;
/// The size of the background's sprite in a file of its own.
const OWN_BACKGROUND_SIZE: u16 = 24;

/// The first scene writes a window, which the second, with a background and a layer, keeps.
const STORYBOARD: &str = "\
[SceneDef]
spr = scenes.sff
[Scene 0]
end.time = 1
window = 10,10,99,99
[Scene 1]
end.time = 10
bg.name = BG
layerall.pos = 20,20
layer0.anim = 0
[BGdef]
[BG floor]
type = normal
spriteno = 1,0
[Begin Action 0]
1,1, 0,0, -1
";

fn quads(renderer: &mut Renderer) -> Vec<RenderQuad> {
    let mut primitives = Vec::new();
    renderer.render_primitives_into(&mut primitives);
    primitives
        .into_iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Quad(quad) => Some(quad),
            RenderPrimitive::Mesh(_) => None,
        })
        .collect()
}

/// The storyboard's own sprites: the background's and the layer's.
fn storyboard_sprites() -> Arc<SpriteFile> {
    sprite_file_of(
        &[
            (SpriteId::new(1, 0), BACKGROUND_SIZE),
            (SpriteId::new(1, 1), LAYER_SIZE),
        ],
        |_| 0,
    )
}

/// What the second scene of `source` draws, with `background_sprites` for its backgrounds' own
/// files.
fn second_scene_quads(source: &str, background_sprites: Vec<Arc<SpriteFile>>) -> Vec<RenderQuad> {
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
    let definition = StoryboardDefinition::from_text("scenes.def", &TextFile::parse(source), "en");
    let storyboard = Storyboard {
        definition,
        sprites: storyboard_sprites(),
        background_sprites,
        sounds: None,
        fonts: Default::default(),
    };
    let mut state = StoryboardState::new(&storyboard.definition);
    while state.started_scene() != Some(1) {
        state.tick(&storyboard.definition, &TickInput::default());
    }
    let space = CoordinateSpace::fit_width(SCREEN, SCREEN.width);
    let context = SceneContext {
        storyboard: &storyboard,
        space,
        viewport: viewport(&space),
    };
    let scene = &storyboard.definition.scenes[1];
    let mut images = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
    let mut texts = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
    let mut view = SceneView::create(
        &mut renderer,
        &mut images,
        &mut LayerPriorities::default(),
        &context,
        scene,
    )
    .unwrap();
    view.update(&mut renderer, &mut images, &mut texts, &context, scene, &state)
        .unwrap();
    quads(&mut renderer)
}

fn width(quad: &RenderQuad) -> u16 {
    (quad.positions[1].x - quad.positions[0].x).round() as u16
}

#[test]
fn a_kept_window_clips_the_scene_layers_and_not_the_background() {
    let definition = StoryboardDefinition::from_text("scenes.def", &TextFile::parse(STORYBOARD), "en");
    assert!(
        definition.scenes[1].window.is_some(),
        "the second scene keeps the window"
    );
    let quads = second_scene_quads(STORYBOARD, Vec::new());
    let clip_of = |size: u16| {
        let found: Vec<_> = quads.iter().filter(|quad| width(quad) == size).collect();
        assert_eq!(found.len(), 1, "one quad {size} wide: {quads:?}");
        found[0].state.clip
    };
    let window = clip_of(LAYER_SIZE).expect("the window clips the layer");
    // `10,10,99,99` includes both edges: 90 pixels each way, at a scale of 1.
    assert_eq!(
        [window.x, window.y, window.width as i32, window.height as i32],
        [10, 10, 90, 90]
    );
    assert!(clip_of(BACKGROUND_SIZE).is_none(), "the background shows past it");
}

#[test]
fn a_background_naming_a_sprite_file_of_its_own_draws_from_it() {
    let source = STORYBOARD.replace("[BGdef]\n", "[BGdef]\nspr = own.sff\n");
    let own = sprite_file_of(&[(SpriteId::new(1, 0), OWN_BACKGROUND_SIZE)], |_| 0);
    let mut widths: Vec<u16> = second_scene_quads(&source, vec![own]).iter().map(width).collect();
    widths.sort();
    assert_eq!(
        widths,
        [LAYER_SIZE, OWN_BACKGROUND_SIZE],
        "the layer from the storyboard's file, the background from its own"
    );
}

/// The second scene of a storyboard plays an animated background from a sprite file of its own,
/// the scenes after it backgrounds from `unrelated` files of their own. Every file is prepared
/// first, as the storyboard view does; then the scene plays `ticks` ticks. Gives how many times a
/// sprite file was looked for while it played, and the widths of its background's pictures.
fn searches_while_an_animated_background_plays(unrelated: usize, ticks: usize) -> (usize, Vec<u16>) {
    let mut source = String::from(
        "[SceneDef]\nspr = scenes.sff\n[Scene 0]\nend.time = 1\n[Scene 1]\nend.time = 100\nbg.name = Spin\n",
    );
    for extra in 0..unrelated {
        source.push_str(&format!(
            "[Scene {}]\nend.time = 1\nbg.name = Extra{extra}\n",
            extra + 2
        ));
    }
    source.push_str("[SpinDef]\nspr = spin.sff\n[Spin 0]\ntype = anim\nactionno = 7\n");
    for extra in 0..unrelated {
        source.push_str(&format!(
            "[Extra{extra}Def]\nspr = extra{extra}.sff\n[Extra{extra} 0]\ntype = normal\nspriteno = 1,0\n"
        ));
    }
    source.push_str("[Begin Action 7]\n1,0, 0,0, 2\n1,1, 0,0, 2\n");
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
    let definition = StoryboardDefinition::from_text("scenes.def", &TextFile::parse(&source), "en");
    let spin = sprite_file_of(
        &[
            (SpriteId::new(1, 0), OWN_BACKGROUND_SIZE),
            (SpriteId::new(1, 1), LAYER_SIZE),
        ],
        |_| 0,
    );
    let background_sprites = std::iter::once(spin)
        .chain((0..unrelated).map(|_| storyboard_sprites()))
        .collect();
    let storyboard = Storyboard {
        definition,
        sprites: storyboard_sprites(),
        background_sprites,
        sounds: None,
        fonts: Default::default(),
    };
    let mut images = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
    let mut texts = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
    for sprites in &storyboard.background_sprites {
        images
            .sprite(&mut renderer, sprites, SpriteId::new(1, 0), ANIMATION_MASK)
            .unwrap();
    }
    let mut state = StoryboardState::new(&storyboard.definition);
    while state.started_scene() != Some(1) {
        state.tick(&storyboard.definition, &TickInput::default());
    }
    let space = CoordinateSpace::fit_width(SCREEN, SCREEN.width);
    let context = SceneContext {
        storyboard: &storyboard,
        space,
        viewport: viewport(&space),
    };
    let scene = &storyboard.definition.scenes[1];
    let mut view = SceneView::create(
        &mut renderer,
        &mut images,
        &mut LayerPriorities::default(),
        &context,
        scene,
    )
    .unwrap();
    let before = images.file_searches();
    let mut widths = Vec::new();
    for _ in 0..ticks {
        state.tick(&storyboard.definition, &TickInput::default());
        view.update(&mut renderer, &mut images, &mut texts, &context, scene, &state)
            .unwrap();
        widths.extend(quads(&mut renderer).iter().map(width));
    }
    (images.file_searches() - before, widths)
}

#[test]
fn an_animated_background_looks_for_its_sprite_file_only_once_however_many_files_there_are() {
    const TICKS: usize = 6;
    let (alone, alone_widths) = searches_while_an_animated_background_plays(0, TICKS);
    let (among_others, widths) = searches_while_an_animated_background_plays(8, TICKS);
    assert_eq!(
        (alone, among_others),
        (0, 0),
        "its file was found as the scene was made"
    );
    assert_eq!(widths, alone_widths);
    assert!(
        widths.contains(&OWN_BACKGROUND_SIZE) && widths.contains(&LAYER_SIZE),
        "both frames of its own file show: {widths:?}"
    );
}

/// A scene without `clearcolor`, an explicitly black one, then one of -1 after it.
const CLEARS: &str = "\
[SceneDef]
spr = scenes.sff
[Scene 0]
end.time = 2
[Scene 1]
end.time = 2
clearcolor = 0,0,0
[Scene 2]
end.time = 2
clearcolor = -1
";

/// Every frame of a storyboard is cleared, whatever its scene says: to black where the scene has
/// no clear colour, so nothing of the scene before shows through. Follows Ikemen-GO.
#[test]
fn every_frame_of_a_storyboard_is_cleared_to_black_where_its_scene_has_no_colour() {
    let mut renderer = engine::host::RuntimeBuilder::new()
        .unwrap()
        .take_renderer(engine::RendererConfig::default())
        .unwrap();
    let definition = StoryboardDefinition::from_text("scenes.def", &TextFile::parse(CLEARS), "en");
    let mut state = StoryboardState::new(&definition);
    let mut storyboard = ScreenClear::new();
    for frame in 0..6 {
        state.tick(&definition, &TickInput::default());
        let clear = scene_clear(state.current_scene(&definition));
        storyboard.show(&mut renderer, clear, state.fade());
        assert_eq!(
            (renderer.clear_mode(), renderer.clear_color(), renderer.frame_image()),
            (ClearMode::Always, Color::BLACK, FrameImage::WhenNeeded),
            "frame {frame}"
        );
    }
}

/// A scene clearing to a colour, then one of -1.
const A_COLOUR_THEN_NO_CLEAR: &str = "\
[SceneDef]
spr = scenes.sff
[Scene 0]
end.time = 2
clearcolor = 200,100,50
[Scene 1]
end.time = 3
clearcolor = -1
";

/// The clear mode and colour of each frame of [`A_COLOUR_THEN_NO_CLEAR`].
fn frames_of_a_colour_then_no_clear() -> Vec<(ClearMode, Color, FrameImage)> {
    let mut renderer = engine::host::RuntimeBuilder::new()
        .unwrap()
        .take_renderer(engine::RendererConfig::default())
        .unwrap();
    let definition = StoryboardDefinition::from_text("scenes.def", &TextFile::parse(A_COLOUR_THEN_NO_CLEAR), "en");
    let mut state = StoryboardState::new(&definition);
    let mut storyboard = ScreenClear::new();
    let mut frames = Vec::new();
    for _ in 0..5 {
        state.tick(&definition, &TickInput::default());
        let clear = scene_clear(state.current_scene(&definition));
        storyboard.show(&mut renderer, clear, state.fade());
        frames.push((renderer.clear_mode(), renderer.clear_color(), renderer.frame_image()));
    }
    frames
}

/// One rule whatever `RenderMode` says: every frame clears, to black where the scene has no
/// colour, and no frame is kept for the next. Follows Ikemen-GO; the documentation says of
/// -1 that the screen isn't cleared.
#[test]
fn a_scene_without_a_colour_after_a_coloured_one_shows_black_in_every_render_mode() {
    let patch = Color::rgb(200.0 / 255.0, 100.0 / 255.0, 50.0 / 255.0);
    let frames = frames_of_a_colour_then_no_clear();
    assert_eq!(
        frames.iter().map(|&(mode, color, _)| (mode, color)).collect::<Vec<_>>(),
        [
            (ClearMode::Always, patch),
            (ClearMode::Always, patch),
            (ClearMode::Always, Color::BLACK),
            (ClearMode::Always, Color::BLACK),
            (ClearMode::Always, Color::BLACK),
        ],
        "every frame clears, to black where the scene has no colour"
    );
    assert!(
        frames.iter().all(|&(_, _, image)| image == FrameImage::WhenNeeded),
        "nothing is kept"
    );
}

/// Scene 0 draws a square; scene 1 has no clear colour, draws its own layer and fades out.
const FADING_AFTER_A_SQUARE: &str = "\
[SceneDef]
spr = scenes.sff
[Scene 0]
end.time = 1
clearcolor = 0,0,0
layer0.anim = 0
[Scene 1]
end.time = 4
clearcolor = -1
fadeout.time = 4
layer0.anim = 0
layer0.offset = 100,0
[Begin Action 0]
1,1, 0,0, -1
";

#[test]
fn a_fade_reaches_what_the_frame_draws_over_a_cleared_frame() {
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
    let definition = StoryboardDefinition::from_text("scenes.def", &TextFile::parse(FADING_AFTER_A_SQUARE), "en");
    let storyboard = Storyboard {
        definition,
        sprites: storyboard_sprites(),
        background_sprites: Vec::new(),
        sounds: None,
        fonts: Default::default(),
    };
    let mut state = StoryboardState::new(&storyboard.definition);
    while state.started_scene() != Some(1) {
        state.tick(&storyboard.definition, &TickInput::default());
    }
    let space = CoordinateSpace::fit_width(SCREEN, SCREEN.width);
    let context = SceneContext {
        storyboard: &storyboard,
        space,
        viewport: viewport(&space),
    };
    let scene = &storyboard.definition.scenes[1];
    let mut images = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
    let mut texts = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
    let mut view = SceneView::create(
        &mut renderer,
        &mut images,
        &mut LayerPriorities::default(),
        &context,
        scene,
    )
    .unwrap();
    let mut screen = ScreenClear::new();
    let mut shown = Vec::new();
    for _ in 0..3 {
        state.tick(&storyboard.definition, &TickInput::default());
        let fade = state.fade();
        screen.show(
            &mut renderer,
            scene_clear(state.current_scene(&storyboard.definition)),
            fade,
        );
        view.set_fade(&mut renderer, fade).unwrap();
        view.update(&mut renderer, &mut images, &mut texts, &context, scene, &state)
            .unwrap();
        let quads = quads(&mut renderer);
        assert_eq!(
            quads.len(),
            1,
            "only the scene's own layer: no picture over the whole screen"
        );
        shown.push((fade.level, quads[0].color_mod.r, renderer.clear_mode()));
    }
    // A fade changes the colours each frame draws with, and every frame is cleared first, so
    // nothing of scene 0's square stays. Levels are 256 × the ticks left over 4.
    assert_eq!(
        shown,
        [
            (128, 0.5, ClearMode::Always),
            (64, 0.25, ClearMode::Always),
            (0, 0.0, ClearMode::Always),
        ]
    );
}

/// A scene that doesn't clear and one that clears to blue, each over a background that clears to
/// red.
const SCENES_OVER_A_RED_BACKGROUND: &str = "\
[SceneDef]
spr = scenes.sff
[Scene 0]
end.time = 2
clearcolor = -1
bg.name = BG
[Scene 1]
end.time = 2
clearcolor = 0,0,255
bg.name = BG
[BGdef]
bgclearcolor = 255,0,0
[BG floor]
type = normal
spriteno = 1,0
";

#[test]
fn a_scene_clears_to_its_own_clearcolor_and_never_to_its_backgrounds() {
    let definition =
        StoryboardDefinition::from_text("scenes.def", &TextFile::parse(SCENES_OVER_A_RED_BACKGROUND), "en");
    assert_eq!(
        scene_clear(Some(&definition.scenes[0])),
        None,
        "no clear, red or otherwise"
    );
    assert_eq!(
        scene_clear(Some(&definition.scenes[1])),
        Some(mugen_sprites::Color::new(0, 0, 255)),
        "its own blue"
    );
}
