//! A motif screen's elements drawn by their `layerno`, among layers standing for its backgrounds,
//! made in the order a screen makes them.

use engine::prelude::*;
use engine::{RenderPrimitive, Renderer};
use mugen_animations::AnimationFile;
use mugen_elements::ElementDefinition;
use mugen_geometry::{CoordinateSpace, Size};
use mugen_sprites::SpriteId;
use mugen_text::TextFile;

use super::*;
use crate::images::ScreenImages;
use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::sprite_file_of;
use crate::views::text::{screen_pixel_shift, MotifFonts};

const SCREEN: Size = Size::new(320, 240);

/// Sprite `5, 0` at `x`, on `layerno`.
fn element_at(x: i32, layer: i32) -> ElementDefinition {
    let text = TextFile::parse(&format!(
        "[Screen]\nelement.spr = 5,0\nelement.offset = {x},0\nelement.layerno = {layer}\n"
    ));
    ElementDefinition::from_section(text.section("Screen").unwrap(), "element")
}

/// The left edges of what is drawn, in the order it is drawn.
fn drawn_in_order(renderer: &mut Renderer) -> Vec<f32> {
    let mut primitives = Vec::new();
    renderer.render_primitives_into(&mut primitives);
    primitives
        .into_iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Quad(quad) => Some(quad.positions[0].x),
            RenderPrimitive::Mesh(_) => None,
        })
        .collect()
}

#[test]
fn elements_draw_in_the_pass_of_their_layer_each_in_the_order_made() {
    let mut renderer = engine::host::RuntimeBuilder::new()
        .unwrap()
        .take_renderer(engine::RendererConfig::default())
        .unwrap();
    let mut images = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
    let mut view_layers = ViewLayers::new();
    let mut priorities = LayerPriorities::default();
    // As a screen makes them: the band under everything, the back background, the priorities set
    // aside for the screen's own layers, the front background, then the bands over it.
    let under = ElementLayers::create_under(&mut renderer, &mut view_layers, &mut priorities).unwrap();
    let mut back = DrawLayer::create(&mut renderer, &mut view_layers, &mut priorities).unwrap();
    let mut screen_priorities = priorities.set_aside(SCREEN_LAYER_ROOM);
    let mut front = DrawLayer::create(&mut renderer, &mut view_layers, &mut priorities).unwrap();
    let mut element_layers = ElementLayers::create(&mut renderer, &mut view_layers, &mut priorities, under).unwrap();
    let mut own = DrawLayer::create(&mut renderer, &mut view_layers, &mut screen_priorities).unwrap();
    view_layers.set_visible(&mut renderer, true).unwrap();
    let sprites = sprite_file_of(&[(SpriteId::new(5, 0), 4)], |_| 0);
    let animations = AnimationFile::default();
    let fonts = MotifFonts::default();
    let space = CoordinateSpace::fit_width(SCREEN, SCREEN.width);
    let source = ElementSource {
        sprites: &sprites,
        animations: &animations,
        fonts: &fonts,
        space,
        perspective: None,
        flip_pixel: MOTIF_FLIP_PIXEL,
        frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: screen_pixel_shift(&space),
    };
    let mut views = Vec::new();
    let mut make = |renderer: &mut Renderer, layer: &mut DrawLayer, element: &ElementDefinition| {
        let mut view = ElementView::create_on_layer(renderer, &mut images, layer, source, element, Vec2::ZERO).unwrap();
        view.set_visible(renderer, true).unwrap();
        views.push(view);
    };
    // The backgrounds' own elements, made first, as a screen makes its backgrounds.
    make(&mut renderer, &mut back, &element_at(0, 0));
    make(&mut renderer, &mut front, &element_at(10, 0));
    // The screen's elements, in the order it makes them: a layer-2 one before a layer-1 one.
    for (x, layer) in [(20, 0), (30, 1), (40, 2), (35, 1), (50, -1)] {
        let element = element_at(x, layer);
        make(&mut renderer, element_layers.layer_for(&element, &mut own), &element);
    }
    // A moving element of its own on layer 1, over what its band holds so far.
    let moving = element_at(60, 1);
    let mut moving_layer = element_layers
        .own_layer_for(&mut renderer, &mut view_layers, &mut screen_priorities, &moving)
        .unwrap();
    view_layers.set_visible(&mut renderer, true).unwrap();
    make(&mut renderer, &mut moving_layer, &moving);
    assert_eq!(
        drawn_in_order(&mut renderer),
        [50.0, 0.0, 20.0, 10.0, 30.0, 35.0, 60.0, 40.0],
        "under everything, the back, layer 0, the front, layer 1 in the order made, then layer 2"
    );
}
