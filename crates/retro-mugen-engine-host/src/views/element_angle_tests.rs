//! A motif element turned by its `angle`, `xangle` and `yangle`, on the engine's real renderer
//! without a GPU: where its picture's corners are drawn.

use engine::prelude::*;
use engine::{RenderPrimitive, RenderQuad};
use mugen_animations::AnimationFile;
use mugen_elements::ElementDefinition;
use mugen_geometry::{CoordinateSpace, Size};
use mugen_sprites::SpriteId;
use mugen_text::TextFile;

use crate::images::ScreenImages;
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::tests::sprite_file_with;
use crate::views::text::{screen_pixel_shift, MotifFonts};

const SCREEN: UVec2 = UVec2::new(320, 240);
/// The sprite is wider than it is tall, so a turn shows.
const SPRITE_WIDTH: u16 = 20;
const SPRITE_HEIGHT: u16 = 10;
/// Corners this close are the same: turning goes through sines and cosines.
const CLOSE: f32 = 0.001;

/// What the element `keys` describe, sprite 1,0 or action 900 written as `frames`, draws.
fn drawn(keys: &str, frames: &str) -> Vec<RenderPrimitive> {
    let mut renderer = engine::host::RuntimeBuilder::new()
        .unwrap()
        .take_renderer(engine::RendererConfig::default())
        .unwrap();
    renderer
        .set_logical_viewport(ViewportConfig {
            size: SCREEN,
            projection: Projection::Letterbox,
        })
        .unwrap();
    let text = TextFile::parse(&format!(
        "[Screen]\nelement.offset = 100,100\n{keys}[Begin Action 900]\n{frames}"
    ));
    let element = ElementDefinition::from_section(text.section("Screen").unwrap(), "element");
    let animations = AnimationFile::from_text(&text);
    let pixels = vec![1; SPRITE_WIDTH as usize * SPRITE_HEIGHT as usize];
    let sprites = sprite_file_with(&[(SpriteId::new(1, 0), SPRITE_WIDTH, SPRITE_HEIGHT, pixels)]);
    let mut images = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
    let layer = renderer.create_layer(LayerConfig { priority: 0 }).unwrap();
    let fonts = MotifFonts::default();
    let space = CoordinateSpace::fit_width(Size::new(SCREEN.x, SCREEN.y), SCREEN.x);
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
    let mut view = ElementView::create_on_layer(
        &mut renderer,
        &mut images,
        &mut DrawLayer::from_layer(layer),
        source,
        &element,
        Vec2::ZERO,
    )
    .unwrap();
    view.set_visible(&mut renderer, true).unwrap();
    let mut primitives = Vec::new();
    renderer.render_primitives_into(&mut primitives);
    primitives
}

/// The one quad drawn.
fn quad(primitives: &[RenderPrimitive]) -> RenderQuad {
    let quads: Vec<_> = primitives
        .iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Quad(quad) => Some(quad.clone()),
            RenderPrimitive::Mesh(_) => None,
        })
        .collect();
    assert_eq!(quads.len(), 1, "{primitives:?}");
    quads[0].clone()
}

/// The quad's corners from its middle, top to bottom then left to right: where it goes doesn't
/// matter, only how it is turned and mirrored.
fn shape(primitives: &[RenderPrimitive]) -> Vec<Vec2> {
    let corners = quad(primitives).positions;
    let middle = corners.iter().copied().sum::<Vec2>() / corners.len() as f32;
    let mut shape: Vec<Vec2> = corners.iter().map(|corner| *corner - middle).collect();
    shape.sort_by(|first, second| first.y.total_cmp(&second.y).then(first.x.total_cmp(&second.x)));
    shape
}

fn same_shape(first: &[Vec2], second: &[Vec2]) -> bool {
    first.len() == second.len()
        && first
            .iter()
            .zip(second)
            .all(|(first, second)| first.distance(*second) < CLOSE)
}

#[test]
fn an_elements_angle_adds_to_its_frames() {
    let still = "1,0, 0,0, -1\n";
    let turned_frame = "1,0, 0,0, -1, , , 1,1, 20\n";
    let element = shape(&drawn("element.anim = 900\nelement.angle = 10\n", turned_frame));
    let frame_only = shape(&drawn("element.anim = 900\n", "1,0, 0,0, -1, , , 1,1, 30\n"));
    assert!(same_shape(&element, &frame_only), "{element:?} {frame_only:?}");
    let upright = shape(&drawn("element.anim = 900\n", still));
    assert!(!same_shape(&element, &upright));
    let sprite = shape(&drawn("element.spr = 1,0\nelement.angle = 30\n", ""));
    assert!(same_shape(&sprite, &frame_only), "a sprite element turns the same");
}

/// The edges from the corner where the picture's first texel is drawn: across its first row and
/// down its first column.
fn picture_edges(primitives: &[RenderPrimitive]) -> (Vec2, Vec2) {
    let [first, across, down, _] = quad(primitives).positions;
    (across - first, down - first)
}

fn close(first: Vec2, second: Vec2) -> bool {
    first.distance(second) < CLOSE
}

/// Follows Ikemen-GO, which mirrors an element's picture about its axis and then turns it by the
/// element's angle as it is: mirrored either way, an element turns the same way, its picture
/// mirrored inside the turned outline.
#[test]
fn a_mirrored_element_turns_the_same_way_with_its_picture_mirrored() {
    let turned_keys = "element.spr = 1,0\nelement.angle = 30\n";
    let turned = drawn(turned_keys, "");
    let (across, down) = picture_edges(&turned);
    for (facing, mirroring) in [
        ("element.facing = -1\n", Vec2::new(-1.0, 1.0)),
        ("element.vfacing = -1\n", Vec2::new(1.0, -1.0)),
        ("element.facing = -1\nelement.vfacing = -1\n", Vec2::new(-1.0, -1.0)),
    ] {
        let mirrored = drawn(&format!("{turned_keys}{facing}"), "");
        assert!(same_shape(&shape(&mirrored), &shape(&turned)), "{facing}");
        let (mirrored_across, mirrored_down) = picture_edges(&mirrored);
        assert!(
            close(mirrored_across, across * mirroring.x),
            "{facing}: {mirrored_across} {across}"
        );
        assert!(
            close(mirrored_down, down * mirroring.y),
            "{facing}: {mirrored_down} {down}"
        );
    }
}

/// The left, top, right and bottom of the one quad drawn.
fn bounds(primitives: &[RenderPrimitive]) -> [f32; 4] {
    let corners = quad(primitives).positions;
    let least = |values: [f32; 4]| values.into_iter().fold(f32::MAX, f32::min);
    let most = |values: [f32; 4]| values.into_iter().fold(f32::MIN, f32::max);
    let (xs, ys) = (corners.map(|corner| corner.x), corners.map(|corner| corner.y));
    [least(xs), least(ys), most(xs), most(ys)]
}

/// Follows Ikemen-GO: a frame's offset is scaled by the element's scale, not the frame's own,
/// and mirrored by the element's facing. The sprite's axis is at its top-left.
#[test]
fn an_animated_elements_frame_offset_is_scaled_and_mirrored_with_the_element() {
    let doubled = "element.anim = 900\nelement.scale = 2,2\n";
    assert_eq!(
        bounds(&drawn(doubled, "1,0, 5,3, -1\n")),
        [110.0, 106.0, 150.0, 126.0],
        "its axis twice its offset from the element's"
    );
    assert_eq!(
        bounds(&drawn(doubled, "1,0, 5,3, -1, , , 3,1\n")),
        [110.0, 106.0, 230.0, 126.0],
        "the frame's own scale makes it wider and leaves its offset"
    );
    assert_eq!(
        bounds(&drawn(&format!("{doubled}element.facing = -1\n"), "1,0, 5,3, -1\n")),
        [50.0, 106.0, 90.0, 126.0],
        "facing the other way: its axis twice its offset left of the element's, the picture left of it"
    );
}

#[test]
fn only_an_element_turned_in_depth_is_drawn_as_a_mesh() {
    let is_mesh = |primitive: &RenderPrimitive| matches!(primitive, RenderPrimitive::Mesh(_));
    let flat = drawn("element.spr = 1,0\nelement.angle = 30\n", "");
    assert!(!flat.iter().any(is_mesh));
    for keys in ["element.xangle = 30\n", "element.yangle = 30\n"] {
        let turned = drawn(&format!("element.spr = 1,0\n{keys}"), "");
        assert_eq!(
            turned.iter().filter(|primitive| is_mesh(primitive)).count(),
            1,
            "{keys}"
        );
        assert!(!turned
            .iter()
            .any(|primitive| matches!(primitive, RenderPrimitive::Quad(_))));
    }
}

#[test]
fn a_motif_screens_element_turned_in_depth_is_seen_straight_on() {
    let primitives = drawn("element.spr = 1,0\nelement.yangle = 60\n", "");
    let Some(RenderPrimitive::Mesh(mesh)) = primitives
        .iter()
        .find(|primitive| matches!(primitive, RenderPrimitive::Mesh(_)))
    else {
        panic!("{primitives:?}");
    };
    let vertices = mesh.geometry.vertices();
    let left = vertices
        .iter()
        .map(|vertex| vertex.position.x)
        .fold(f32::INFINITY, f32::min);
    let right = vertices
        .iter()
        .map(|vertex| vertex.position.x)
        .fold(f32::NEG_INFINITY, f32::max);
    // Turned 60 degrees about its upright axis, at its left edge, it is half as wide, and every
    // corner is as near as the screen: no eye, no perspective.
    assert!(
        (right - left - f32::from(SPRITE_WIDTH) / 2.0).abs() < CLOSE,
        "{left} {right}"
    );
    assert!(vertices.iter().all(|vertex| vertex.w == 1.0), "{vertices:?}");
}
