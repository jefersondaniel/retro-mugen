use mugen_animations::{AnimationFile, AnimationState};
use mugen_geometry::{Rectangle, Size, Vec2};
use mugen_sprites::{Blending, Color, SpriteId};
use mugen_text::TextFile;

use super::*;

const SOURCE: &str = "\
[Info]
[TitleBGdef]
bgclearcolor = 1,2,3
[TitleBG Floor]
type = parallax
spriteno = 5,1
start = 0,145
width = 400,1200
tile = 1,1
velocity = -1
[TitleBG Light]
type = normal
spriteno = 5,2
trans = sub
window = 0,332,1279,334
[TitleBG Linked]
type = normal
spriteno = 5,3
start = 10, 5
positionlink = 1
[TitleBG Spinner]
type = anim
actionno = 7
layerno = 1
tile = 1, 0
tilespacing = 20
[TitleBGCtrlDef ignored]
[Begin Action 7]
1,0, 0,0, 2
1,1, 0,0, 2
";

fn definition() -> BackgroundDefinition {
    BackgroundDefinition::from_text(&TextFile::parse(SOURCE), "TitleBG", "en", Size::new(320, 240))
}

#[test]
fn reads_elements_in_file_order() {
    let definition = definition();
    assert_eq!(definition.clear_color, Some(Color::new(1, 2, 3)));
    assert_eq!(definition.elements.len(), 4);
    let floor = &definition.elements[0];
    assert!(matches!(
        floor.kind,
        BackgroundKind::Parallax {
            widths: ParallaxWidths::Centered {
                top: 400.0,
                bottom: 1200.0
            },
            ..
        }
    ));
    assert_eq!(
        floor.tiling,
        Tiling {
            x: TileCount::Infinite,
            y: TileCount::Once
        }
    );
    assert_eq!(floor.velocity, Vec2::new(-1.0, 0.0));
    let light = &definition.elements[1];
    assert_eq!(light.blending, Some(Blending::Subtract));
    assert!(light.masked, "sub implies mask");
    assert_eq!(light.window, Some(Rectangle::new(0.0, 332.0, 1280.0, 335.0)));
    let spinner = &definition.elements[3];
    assert_eq!(spinner.layer, BackgroundLayer::Front);
    assert!(matches!(spinner.kind, BackgroundKind::Animated { action: 7 }));
}

/// A root with a velocity and a sine, a linked element that takes its velocity, and one that
/// writes its own.
const LINKED: &str = "\
[BGdef]
[BG Root]
type = normal
spriteno = 0,0
start = 10, 20
velocity = 2, 0
sin.y = 4, 8
[BG Taking]
type = normal
spriteno = 0,1
start = 1, 1
positionlink = 1
[BG Own]
type = normal
spriteno = 0,2
start = 1, 1
positionlink = 1
velocity = , 3
";

/// The definition `source` holds, and its state after `steps` steps, with no actions.
fn stepped(source: &str, steps: usize) -> (BackgroundDefinition, BackgroundState) {
    let definition = read(source);
    let animations = AnimationFile::default();
    let mut state = BackgroundState::new(&definition);
    for _ in 0..steps {
        state.step(&definition, &animations);
    }
    (definition, state)
}

fn positions(state: &BackgroundState) -> Vec<Vec2> {
    state.elements().iter().map(|element| element.position).collect()
}

fn close(found: Vec2, expected: Vec2) -> bool {
    (found - expected).abs().max_element() < 1e-4
}

#[test]
fn velocity_adds_up_every_tick_and_links_follow_their_roots_sine() {
    let (definition, state) = stepped(LINKED, 3);
    assert_eq!(
        definition.elements[1].velocity,
        Vec2::new(2.0, 0.0),
        "taken from the root"
    );
    assert_eq!(definition.elements[2].velocity, Vec2::new(2.0, 3.0), "a part at a time");
    // Three ticks of velocity; the sine shows the time before its last tick, a quarter turn.
    let found = positions(&state);
    let expected = [
        Vec2::new(10.0 + 6.0, 20.0 + 4.0),
        Vec2::new(11.0 + 6.0, 21.0 + 4.0),
        Vec2::new(11.0 + 6.0, 21.0 + 9.0 + 4.0),
    ];
    for (found, expected) in found.iter().zip(expected) {
        assert!(close(*found, expected), "{found} vs {expected}");
    }
}

#[test]
fn a_new_state_shows_where_elements_start_and_a_step_shows_its_tick_of_motion() {
    let (_, new) = stepped(LINKED, 0);
    assert_eq!(
        positions(&new),
        [Vec2::new(10.0, 20.0), Vec2::new(11.0, 21.0), Vec2::new(11.0, 21.0)]
    );
    let (_, first) = stepped(LINKED, 1);
    assert_eq!(
        positions(&first),
        [Vec2::new(12.0, 20.0), Vec2::new(13.0, 21.0), Vec2::new(13.0, 24.0)],
        "velocity on the tick it moves, the sine still at its phase"
    );
}

const SCREEN: Rectangle = Rectangle::new(0.0, 0.0, 320.0, 240.0);

/// The copies of a sprite of `size` drawn unscaled, with its axis at its
/// top-left.
fn unscaled_area(position: Vec2, size: Size, visible: Rectangle) -> TileArea {
    TileArea {
        position,
        copy_bounds: sprite_bounds(size, Vec2::ZERO, Vec2::ONE, 0.0),
        visible,
    }
}

#[test]
fn infinite_tiles_cover_the_visible_area_only() {
    let definition = definition();
    let mut element = definition.elements[1].clone();
    element.tiling.x = TileCount::Infinite;
    let size = Size::new(100, 10);
    let xs: Vec<f32> = tile_positions(
        &element,
        Some(size),
        Vec2::ONE,
        unscaled_area(Vec2::new(35.0, 0.0), size, SCREEN),
    )
    .map(|position| position.x)
    .collect();
    assert_eq!(xs, [-65.0, 35.0, 135.0, 235.0]);
    let window = Rectangle::new(140.0, 0.0, 236.0, 240.0);
    let xs: Vec<f32> = tile_positions(
        &element,
        Some(size),
        Vec2::ONE,
        unscaled_area(Vec2::new(35.0, 0.0), size, window),
    )
    .map(|position| position.x)
    .collect();
    assert_eq!(xs, [135.0, 235.0]);
    let below = Rectangle::new(0.0, 10.0, 320.0, 240.0);
    let positions = tile_positions(
        &element,
        Some(size),
        Vec2::ONE,
        unscaled_area(Vec2::new(35.0, 0.0), size, below),
    );
    assert_eq!(positions.len(), 0, "the only row is above the visible area");
}

#[test]
fn repeated_tiles_go_right_with_spacing() {
    let definition = definition();
    let mut element = definition.elements[1].clone();
    element.tiling.x = TileCount::Repeated(3);
    element.tile_spacing.x = 5.0;
    let area = TileArea {
        position: Vec2::new(10.0, 0.0),
        copy_bounds: sprite_bounds(Size::new(20, 10), Vec2::ZERO, Vec2::splat(2.0), 0.0),
        visible: SCREEN,
    };
    let xs: Vec<f32> = tile_positions(&element, Some(Size::new(20, 10)), Vec2::splat(2.0), area)
        .map(|position| position.x)
        .collect();
    assert_eq!(xs, [10.0, 60.0, 110.0]);
    let area = TileArea {
        visible: Rectangle::new(55.0, 0.0, 100.0, 240.0),
        ..area
    };
    let xs: Vec<f32> = tile_positions(&element, Some(Size::new(20, 10)), Vec2::splat(2.0), area)
        .map(|position| position.x)
        .collect();
    assert_eq!(xs, [60.0]);
}

#[test]
fn tiles_go_row_by_row() {
    let definition = definition();
    let mut element = definition.elements[1].clone();
    element.tiling = Tiling {
        x: TileCount::Repeated(2),
        y: TileCount::Infinite,
    };
    let size = Size::new(200, 100);
    let positions: Vec<Vec2> = tile_positions(
        &element,
        Some(size),
        Vec2::ONE,
        unscaled_area(Vec2::new(0.0, 50.0), size, SCREEN),
    )
    .collect();
    assert_eq!(
        positions,
        [
            Vec2::new(0.0, -50.0),
            Vec2::new(200.0, -50.0),
            Vec2::new(0.0, 50.0),
            Vec2::new(200.0, 50.0),
            Vec2::new(0.0, 150.0),
            Vec2::new(200.0, 150.0),
        ]
    );
}

#[test]
fn an_animation_tiles_along_an_axis_unless_its_spacing_is_zero() {
    let mut animation = element("type = anim\nactionno = 1\ntile = 3, 3\ntilespacing = 2.7").unwrap();
    assert_eq!(
        animation.tile_spacing,
        Vec2::new(2.0, 0.0),
        "whole numbers, a missing part 0"
    );
    let size = Size::new(4, 4);
    let area = unscaled_area(Vec2::new(100.0, 100.0), size, SCREEN);
    let copies =
        |animation: &BackgroundElement| -> Vec<Vec2> { tile_positions(animation, None, Vec2::ONE, area).collect() };
    assert_eq!(
        copies(&animation),
        [
            Vec2::new(100.0, 100.0),
            Vec2::new(102.0, 100.0),
            Vec2::new(104.0, 100.0)
        ],
        "a spacing of 0 leaves the vertical axis untiled"
    );
    animation.tile_spacing = Vec2::new(-5.0, 0.0);
    let xs: Vec<f32> = copies(&animation).iter().map(|copy| copy.x).collect();
    assert_eq!(xs, [100.0, 95.0, 90.0], "a negative spacing tiles the other way");
    animation.tile_spacing = Vec2::ZERO;
    assert_eq!(copies(&animation).len(), 1);
    let parallax = element("type = parallax\nspriteno = 0,0\ntile = 2\ntilespacing = 7").unwrap();
    assert_eq!(parallax.tile_spacing, Vec2::ZERO, "a parallax reads no tilespacing");
}

#[test]
fn sprite_bounds_follow_scale_flip_and_angle() {
    let size = Size::new(10, 20);
    let axis = Vec2::new(4.0, 20.0);
    assert_eq!(
        sprite_bounds(size, axis, Vec2::splat(2.0), 0.0),
        Rectangle::new(-8.0, -40.0, 12.0, 0.0)
    );
    assert_eq!(
        sprite_bounds(size, axis, Vec2::new(-1.0, 1.0), 0.0),
        Rectangle::new(-6.0, -20.0, 4.0, 0.0),
        "a horizontal flip mirrors around the axis"
    );
    let turned = sprite_bounds(size, axis, Vec2::ONE, 30.0);
    let radius = Vec2::new(6.0, 20.0).length();
    assert_eq!(turned, Rectangle::new(-radius, -radius, radius, radius));
}

/// How copies were placed before culling: every copy from one step left of
/// the screen to one step past it.
fn unculled_infinite_positions(position: f32, axis_offset: f32, step: f32, screen: f32) -> Vec<f32> {
    let edge = position - axis_offset;
    let mut start = edge - libm::ceilf(edge / step) * step;
    if start > 0.0 {
        start -= step;
    }
    start -= step;
    let mut positions = Vec::new();
    let mut copy = start + axis_offset;
    while copy < screen + axis_offset + step {
        positions.push(copy);
        copy += step;
    }
    positions
}

#[test]
fn culling_keeps_every_copy_that_reaches_the_visible_area() {
    let definition = definition();
    let mut element = definition.elements[1].clone();
    element.tiling.x = TileCount::Infinite;
    let windows = [
        SCREEN,
        Rectangle::new(0.0, 0.0, 1280.0, 240.0),
        Rectangle::new(37.5, 0.0, 41.0, 240.0),
        Rectangle::new(300.0, 0.0, 900.0, 240.0),
    ];
    for scale in [1.0, 1.5, 4.0] {
        for width in [1, 7, 64, 319] {
            for axis_x in [0.0, 3.0, width as f32] {
                for spacing in [0.0, 2.5] {
                    for position_index in -40..40 {
                        let position = position_index as f32 * 13.7;
                        for window in windows {
                            element.tile_spacing.x = spacing;
                            let size = Size::new(width, 10);
                            let axis = Vec2::new(axis_x, 0.0);
                            let bounds = sprite_bounds(size, axis, Vec2::splat(scale), 0.0);
                            let visible = Rectangle::new(window.left, 0.0, window.right.min(1280.0), 240.0);
                            let area = TileArea {
                                position: Vec2::new(position, 0.0),
                                copy_bounds: bounds,
                                visible,
                            };
                            let culled: Vec<f32> = tile_positions(&element, Some(size), Vec2::splat(scale), area)
                                .map(|position| position.x)
                                .collect();
                            let step = (width as f32 + spacing) * scale;
                            let reaches =
                                |copy: f32| copy + bounds.right > visible.left && copy + bounds.left < visible.right;
                            let expected: Vec<f32> =
                                unculled_infinite_positions(position, axis_x * scale, step, 1280.0)
                                    .into_iter()
                                    .filter(|&copy| reaches(copy))
                                    .collect();
                            assert_eq!(culled.len(), expected.len(), "scale {scale}, width {width}, axis {axis_x}, spacing {spacing}, position {position}, window {window:?}");
                            for (culled, expected) in culled.iter().zip(&expected) {
                                assert!((culled - expected).abs() < 1e-3, "{culled} vs {expected}");
                            }
                            assert!(culled.iter().all(|&copy| reaches(copy)));
                        }
                    }
                }
            }
        }
    }
}

/// The rows of a 10 by 4 parallax sprite with its axis at `axis`, drawn unscaled with the
/// element at `position` from the middle of a 320 pixel wide screen.
fn rows_of(widths: ParallaxWidths, axis: Vec2, position: Vec2, flipped: bool) -> Vec<ParallaxRow> {
    parallax_rows(
        widths,
        100.0,
        Size::new(10, 4),
        axis,
        position,
        Vec2::ONE,
        Vec2::new(320.0, 240.0),
        flipped,
    )
    .collect()
}

#[test]
fn parallax_rows_widen_and_move_faster_at_the_bottom() {
    let widths = ParallaxWidths::Centered {
        top: 100.0,
        bottom: 300.0,
    };
    let still = rows_of(widths, Vec2::new(5.0, 0.0), Vec2::ZERO, false);
    let row_widths: Vec<f32> = still.iter().map(|row| row.width).collect();
    assert_eq!(
        row_widths,
        [125.0, 175.0, 225.0, 275.0],
        "each band's width halfway down"
    );
    assert_eq!(
        row_widths.iter().sum::<f32>(),
        4.0 * 200.0,
        "together they cover the trapezoid"
    );
    assert!(still
        .iter()
        .all(|row| row.anchor == 160.0 && row.left == 160.0 - row.width / 2.0));
    let moved = rows_of(widths, Vec2::new(5.0, 0.0), Vec2::new(40.0, 0.0), false);
    let anchors: Vec<f32> = moved.iter().map(|row| row.anchor).collect();
    assert_eq!(anchors, [210.0, 230.0, 250.0, 270.0], "as fast as they are wide");

    let skewed = rows_of(
        ParallaxWidths::Skewed { top: 1.0, bottom: 3.0 },
        Vec2::new(5.0, 0.0),
        Vec2::new(40.0, 0.0),
        false,
    );
    let anchors: Vec<f32> = skewed.iter().map(|row| row.anchor).collect();
    assert_eq!(
        anchors,
        [210.0, 230.0, 250.0, 270.0],
        "only the ratio of the scales counts"
    );
    assert!(skewed
        .iter()
        .all(|row| row.width == 10.0 && row.left == row.anchor - 5.0));
    let unsheared = rows_of(
        ParallaxWidths::Skewed { top: 0.0, bottom: 3.0 },
        Vec2::new(5.0, 0.0),
        Vec2::new(40.0, 0.0),
        false,
    );
    assert!(
        unsheared.iter().all(|row| row.anchor == 200.0),
        "a top scale of 0 shears nothing"
    );
}

#[test]
fn vertically_flipped_rows_go_above_the_axis_and_mirror_the_shear() {
    let widths = ParallaxWidths::Centered {
        top: 100.0,
        bottom: 300.0,
    };
    let position = Vec2::new(40.0, 100.0);
    let upright = rows_of(widths, Vec2::ZERO, position, false);
    let flipped = rows_of(widths, Vec2::ZERO, position, true);
    let tops: Vec<f32> = flipped.iter().map(|row| row.top).collect();
    assert_eq!(tops, [99.0, 98.0, 97.0, 96.0], "mirrored around the axis");
    for (upright, flipped) in upright.iter().zip(&flipped) {
        assert_eq!(
            (upright.width, upright.anchor),
            (flipped.width, flipped.anchor),
            "a width row keeps its sprite row's width and speed"
        );
    }
    let skewed = rows_of(
        ParallaxWidths::Skewed { top: 1.0, bottom: 3.0 },
        Vec2::ZERO,
        position,
        true,
    );
    let anchors: Vec<f32> = skewed.iter().map(|row| row.anchor).collect();
    assert_eq!(anchors, [190.0, 170.0, 150.0, 130.0], "the shear is mirrored too");
}

// Characterization tests: they pin how odd input reads today, so the reader
// can be restructured without changing behaviour.

fn read(source: &str) -> BackgroundDefinition {
    BackgroundDefinition::from_text(&TextFile::parse(source), "BG", "en", Size::new(320, 240))
}

fn element(keys: &str) -> Option<BackgroundElement> {
    let file = TextFile::parse(&format!("[BG test]\n{keys}"));
    BackgroundElement::from_section(&file.sections()[0], Size::new(320, 240))
}

#[test]
fn debugbg_is_read_as_an_integer_and_replaces_bgclearcolor() {
    let clear = |keys: &str| read(&format!("[BGdef]\n{keys}\n")).clear_color;
    assert_eq!(clear("bgclearcolor = 1,2,3"), Some(Color::new(1, 2, 3)));
    assert_eq!(
        clear("bgclearcolor = 5"),
        Some(Color::new(5, 0, 0)),
        "missing parts are 0"
    );
    assert_eq!(clear("bgclearcolor = 256, -1, 0"), Some(Color::new(0, 255, 0)));
    assert_eq!(clear("bgclearcolor = -1, 4, 4"), None);
    assert_eq!(clear("bgclearcolor = -7, 4, 4"), None, "any red below 0");
    assert_eq!(clear("bgclearcolor ="), None);
    assert_eq!(clear(""), None, "nothing written clears nothing");
    let magenta = Some(Color::new(255, 0, 255));
    assert_eq!(clear("debugbg = 1\nbgclearcolor = 1,2,3"), magenta);
    assert_eq!(clear("debugbg = -3"), magenta);
    assert_eq!(clear("debugbg = 0\nbgclearcolor = 1,2,3"), Some(Color::new(1, 2, 3)));
    assert_eq!(clear("debugbg = 0.5\nbgclearcolor = 1,2,3"), Some(Color::new(1, 2, 3)));
    assert_eq!(clear("debugbg = 0"), None);
}

#[test]
fn elements_are_the_sections_named_after_the_background() {
    let definition =
        read("[BGdef]\nspr = \n[BG]\ntype = dummy\n[BGx]\ntype = dummy\n[bg 2]\ntype = dummy\n[BGCtrlDef a]\n");
    let names: Vec<&str> = definition
        .elements
        .iter()
        .map(|element| element.name.as_str())
        .collect();
    assert_eq!(names, ["BG", "bg 2"]);
    assert_eq!(definition.sprite_file, None, "a blank spr means the screen's own file");
    assert_eq!(
        read("[BGdef]\nspr = stage.sff\n").sprite_file.as_deref(),
        Some("stage.sff")
    );
}

#[test]
fn the_type_is_read_from_its_first_letter_and_falls_back_on_what_is_given() {
    let kind = |keys: &str| element(keys).map(|element| element.kind);
    let sprite = SpriteId::new(5, 1);
    assert_eq!(
        kind("type = Nothing\nspriteno = 5,1"),
        Some(BackgroundKind::Normal { sprite })
    );
    assert_eq!(
        kind("type = ANIMATED\nactionno = 4"),
        Some(BackgroundKind::Animated { action: 4 })
    );
    assert_eq!(kind("type = d\nspriteno = 5,1"), Some(BackgroundKind::Dummy));
    let section_kind = |written: &str| {
        let file = TextFile::parse(&format!("[BG test]\ntype = {written}\nspriteno = 5,1"));
        BackgroundKind::from_section(&file.sections()[0])
    };
    for unknown in ["height", "h", "H", "video"] {
        assert_eq!(section_kind(unknown), None, "{unknown}: no type starts with its letter");
    }
    assert_eq!(
        kind("type = height\nspriteno = 5,1"),
        None,
        "so the section is no element"
    );
    assert_eq!(kind("type = video\nspriteno = 5,1"), None, "no type starts with v");
    assert_eq!(kind("spriteno = 5,1"), None, "no type at all");
    assert_eq!(kind("type =\nspriteno = 5,1"), None, "a blank type");
    assert_eq!(
        kind("type = normal\nspriteno = 5,1\nactionno = 4"),
        Some(BackgroundKind::Normal { sprite }),
        "a normal element's sprite wins"
    );
    assert_eq!(
        kind("type = normal\nactionno = 4"),
        Some(BackgroundKind::Animated { action: 4 })
    );
    assert_eq!(
        kind("type = anim\nspriteno = 5,1\nactionno ="),
        Some(BackgroundKind::Normal { sprite }),
        "a blank action is not written"
    );
    assert_eq!(
        kind("type = anim\nspriteno = 5,1\nactionno = -1"),
        Some(BackgroundKind::Normal { sprite }),
        "nor is a negative one"
    );
    assert_eq!(kind("type = anim\nactionno = -4"), Some(BackgroundKind::Dummy));
    assert_eq!(kind("type = normal"), Some(BackgroundKind::Dummy));
}

#[test]
fn a_section_with_no_type_it_knows_keeps_a_blank_element_in_its_place() {
    for written in ["type = video\n", "type = height\n", "type = h\n", "", "type =\n"] {
        let definition = read(&format!(
            "[BGdef]\n[BG first]\ntype = normal\nspriteno = 0,0\nid = 1\n\
             [BG gone]\n{written}spriteno = 5,1\nid = 5\nstart = 30, 40\nvelocity = 2, 0\npositionlink = 1\n\
             [BG last]\ntype = normal\nspriteno = 0,0\nid = 2\n"
        ));
        let names: Vec<&str> = definition
            .elements
            .iter()
            .map(|element| element.name.as_str())
            .collect();
        assert_eq!(names, ["BG first", "BG gone", "BG last"], "{written:?}");
        let blank = &definition.elements[1];
        assert_eq!(*blank, BackgroundElement::blank("BG gone"), "none of its keys is read");
        assert_eq!(blank.kind, BackgroundKind::Dummy, "it shows nothing");
        assert_eq!(blank.id, 0);
        assert!(!blank.position_link);
    }
}

#[test]
fn a_blank_element_counts_for_links_and_controller_targets() {
    let (definition, state) = stepped(
        "[BGdef]\n[BG root]\ntype = normal\nspriteno = 0,0\nstart = 100, 50\nvelocity = 1, 0\nid = 1\n\
         [BG unknown]\ntype = video\nid = 7\n\
         [BG linked]\ntype = normal\nspriteno = 0,0\npositionlink = 1\nstart = 1, 1\nid = 2\n\
         [BGCtrlDef]\nctrlid = 2\n[BGCtrl]\ntype = null\n\
         [BGCtrl own]\ntype = null\nctrlid = 7\n\
         [BGCtrl zero]\ntype = null\nctrlid = 0\n",
        1,
    );
    assert_eq!(
        positions(&state)[2],
        Vec2::new(1.0, 1.0),
        "placed from the blank element before it, which starts at 0, 0"
    );
    assert_eq!(definition.elements[2].velocity, Vec2::ZERO, "the blank one's velocity");
    let targets: Vec<Vec<usize>> = (definition.controllers.iter())
        .map(|controller| controller.targets.clone())
        .collect();
    assert_eq!(
        targets,
        [vec![2], vec![], vec![1]],
        "the linked element is third; the blank one has id 0, not its written 7"
    );
}

#[test]
fn trans_none_keeps_an_animations_frames_whatever_the_files_version() {
    let keeps_frames = None;
    let animated = "type = anim\nactionno = 1\ntrans = none\n";
    let title = |info: &str| {
        let source = format!("[Info]\n{info}\n[TitleBGdef]\n[TitleBG smoke]\n{animated}");
        BackgroundDefinition::from_text(&TextFile::parse(&source), "TitleBG", "en", Size::new(320, 240)).elements[0]
            .blending
    };
    assert_eq!(title("mugenversion = 1.0"), keeps_frames, "a motif of 1.0");
    assert_eq!(title("mugenversion = 1.1"), keeps_frames);
    assert_eq!(title("mugenversion = 0.9"), keeps_frames, "older than 1.0");
    assert_eq!(title("name = \"A motif\""), keeps_frames, "no version at all");
    // A storyboard writes no version.
    let storyboard = format!("[Info]\nlocalcoord = 320, 240\n[Scene 0]\n[Scene 0BGdef]\n[Scene 0BG smoke]\n{animated}");
    let scene = BackgroundDefinition::from_text(&TextFile::parse(&storyboard), "Scene 0BG", "en", Size::new(320, 240));
    assert_eq!(scene.elements[0].blending, keeps_frames);
}

#[test]
fn a_stages_rules_come_from_the_first_two_parts_of_its_version() {
    let info =
        |info: &str| BackgroundRules::of_info(TextFile::parse(&format!("[Info]\n{info}\n")).section_or_empty("Info"));
    assert_eq!(
        info("mugenversion = 1.1.2"),
        BackgroundRules::Current,
        "parts after the second are left"
    );
    assert_eq!(info("mugenversion = 1"), BackgroundRules::Current);
    assert_eq!(info("mugenversion = 2002,02,14"), BackgroundRules::Older);
}

#[test]
fn controllers_before_any_definition_change_only_what_their_own_ctrlid_names() {
    let definition = read(
        "[BGdef]\n[BG a]\ntype = dummy\nid = 1\n[BG b]\ntype = dummy\nid = 2\n\
         [BGCtrl none]\ntype = null\ntime = 0, 5\n\
         [BGCtrl own]\ntype = null\nctrlid = 2\ntime = 0, 5\n\
         [BGCtrl looping]\ntype = null\nctrlid = 1\ntime = 0, 5, 9\n\
         [BGCtrlDef d]\nlooptime = 20\n[BGCtrl after]\ntype = null\ntime = 0, 5\n",
    );
    let found: Vec<(Vec<usize>, i32)> = (definition.controllers.iter())
        .map(|controller| (controller.targets.clone(), controller.loop_time))
        .collect();
    assert_eq!(
        found,
        [
            (vec![], NEVER_LOOPS),
            (vec![1], NEVER_LOOPS),
            (vec![0], 9),
            (vec![0, 1], 20),
        ],
        "no element and no loop of their own before a definition; a definition's after it"
    );
}

#[test]
fn an_animated_parallax_is_always_masked() {
    for mask in ["mask = 0\n", "mask = 1\n", ""] {
        for trans in ["", "trans = add\n"] {
            let parallax = element(&format!("type = parallax\nactionno = 1\nwidth = 10, 20\n{mask}{trans}")).unwrap();
            assert!(parallax.masked, "{mask:?} {trans:?}");
        }
    }
    let sprite = |keys: &str| element(&format!("type = parallax\nspriteno = 0,0\nwidth = 10, 20\n{keys}")).unwrap();
    assert!(!sprite("mask = 0").masked, "a sprite parallax reads mask");
    assert!(sprite("mask = 1").masked);
    assert!(!sprite("").masked);
    assert!(sprite("trans = add").masked, "and is masked when it blends");
}

#[test]
fn a_parallax_with_no_vertical_percent_draws_rows_of_no_height() {
    assert_eq!(parallax_row_height(0.0, 2.0), 0.0);
    assert_eq!(parallax_row_height(50.0, 2.0), 4.0);
    let rows: Vec<ParallaxRow> = parallax_rows(
        ParallaxWidths::UNSKEWED,
        0.0,
        Size::new(10, 4),
        Vec2::ZERO,
        Vec2::new(0.0, 50.0),
        Vec2::ONE,
        Vec2::new(320.0, 240.0),
        false,
    )
    .collect();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row.height == 0.0 && row.top == 50.0));
    // A percent that the camera brings to 0.
    let file = TextFile::parse(
        "[BGdef]\n[BG floor]\ntype = parallax\nspriteno = 0,0\nxscale = 1,2\nyscalestart = 100\nyscaledelta = 1\n",
    );
    let definition = BackgroundDefinition::from_text(&file, "BG", "en", Size::new(320, 240));
    let percent = definition.elements[0].parallax_vertical_scale(-100.0).unwrap();
    assert_eq!(percent, 0.0);
    assert_eq!(parallax_row_height(percent, 1.0), 0.0);
}

#[test]
fn copies_no_distance_apart_are_one_copy_and_a_negative_step_tiles_the_other_way() {
    let definition = definition();
    let mut element = definition.elements[1].clone();
    let size = Size::new(20, 10);
    let area = unscaled_area(Vec2::new(100.0, 0.0), size, SCREEN);
    let xs = |element: &BackgroundElement| -> Vec<f32> {
        tile_positions(element, Some(size), Vec2::ONE, area)
            .map(|position| position.x)
            .collect()
    };
    let grid = |element: &BackgroundElement| tile_grid(element, Some(size), Vec2::ONE, area);
    // A spacing that takes back the sprite's width: every copy at one place.
    element.tile_spacing.x = -20.0;
    for count in [TileCount::Infinite, TileCount::Repeated(5)] {
        element.tiling.x = count;
        assert_eq!(xs(&element), [100.0], "{count:?}: one copy, not a stack of them");
        let one = grid(&element);
        assert_eq!((one.columns, one.first.x), (1, 100.0), "{count:?}");
    }
    // Past it, the copies go the other way.
    element.tile_spacing.x = -40.0;
    element.tiling.x = TileCount::Repeated(3);
    assert_eq!(xs(&element), [100.0, 80.0, 60.0], "a counted run goes left");
    element.tiling.x = TileCount::Infinite;
    let endless = xs(&element);
    assert_eq!(endless.len(), 16, "an endless run still covers the screen: {endless:?}");
    assert!(endless.contains(&0.0) && endless.contains(&100.0) && endless.contains(&300.0));
    let covering = grid(&element);
    assert_eq!(covering.step.x, -20.0);
    let grid_xs: Vec<f32> = (0..covering.count())
        .map(|index| covering.first.x + covering.offset(index).x)
        .collect();
    assert!(
        endless.iter().all(|x| grid_xs.contains(x)),
        "{grid_xs:?} holds {endless:?}"
    );
}

#[test]
fn a_negative_tile_count_goes_one_way_without_end() {
    let tiling = |value: &str| <Tiling as mugen_text::FromValue>::from_value(value).unwrap();
    assert_eq!(
        tiling("-1, 0"),
        Tiling {
            x: TileCount::Repeated(ONE_WAY_COPIES),
            y: TileCount::Once
        }
    );
    assert_eq!(tiling("0, -1").y, TileCount::Repeated(ONE_WAY_COPIES));
    assert_eq!(
        tiling("-3, -3"),
        Tiling {
            x: TileCount::Repeated(ONE_WAY_COPIES),
            y: TileCount::Repeated(ONE_WAY_COPIES)
        }
    );
    let definition = definition();
    let mut element = definition.elements[1].clone();
    element.tile_spacing = Vec2::ZERO;
    let size = Size::new(100, 100);
    let copies = |tile: &str| -> Vec<Vec2> {
        let mut tiled = element.clone();
        tiled.tiling = tiling(tile);
        tile_positions(
            &tiled,
            Some(size),
            Vec2::ONE,
            unscaled_area(Vec2::new(50.0, 40.0), size, SCREEN),
        )
        .collect()
    };
    assert_eq!(
        copies("-1, 0"),
        [Vec2::new(50.0, 40.0), Vec2::new(150.0, 40.0), Vec2::new(250.0, 40.0)],
        "right of the element only, to the screen's edge"
    );
    assert_eq!(
        copies("0, -1"),
        [Vec2::new(50.0, 40.0), Vec2::new(50.0, 140.0)],
        "down only"
    );
    assert_eq!(copies("-3, -3").len(), 6, "right and down: three columns of two rows");
    assert!(copies("-3, -3").iter().all(|copy| copy.x >= 50.0 && copy.y >= 40.0));
}

#[test]
fn window_corners_are_whole_numbers_and_need_all_four() {
    let window = |value: &str| element(&format!("type = dummy\nwindow = {value}")).unwrap().window;
    assert_eq!(
        window("10.7, 20.2, 30.9, 40.5"),
        Some(Rectangle::new(10.0, 20.0, 31.0, 41.0)),
        "a fraction is cut"
    );
    assert_eq!(window("-2.5, 0, 9, 9"), Some(Rectangle::new(-2.0, 0.0, 10.0, 10.0)));
    assert_eq!(
        window("a, 0, 9, 9"),
        Some(Rectangle::new(0.0, 0.0, 10.0, 10.0)),
        "no number in it is 0"
    );
    assert_eq!(window("1, 2, 3"), None, "three numbers");
    assert_eq!(window("1, , 3, 4"), None, "a blank one");
    let mask = element("type = dummy\nmaskwindow = -10.9, 5.5, 10, 0").unwrap().window;
    assert_eq!(mask, Some(Rectangle::new(150.0, 0.0, 170.0, 5.0)));
}

#[test]
fn a_parallax_without_widths_is_unskewed_and_one_without_a_picture_shows_nothing() {
    let kind = |keys: &str| element(&format!("type = parallax\n{keys}")).unwrap().kind;
    assert!(matches!(
        kind("spriteno = 5,1"),
        BackgroundKind::Parallax {
            picture: ParallaxPicture::Sprite(_),
            widths,
            ..
        } if widths == ParallaxWidths::UNSKEWED
    ));
    assert!(matches!(
        kind("spriteno = 5,1\nactionno = -3\nwidth = 10, 20"),
        BackgroundKind::Parallax {
            picture: ParallaxPicture::Sprite(_),
            ..
        }
    ));
    assert_eq!(kind("width = 10, 20"), BackgroundKind::Dummy);
}

#[test]
fn a_parallax_takes_width_then_xscale() {
    let widths = |keys: &str| {
        let source = format!("[BG Floor]\ntype = parallax\nspriteno = 0,0\n{keys}");
        let file = TextFile::parse(&source);
        ParallaxWidths::from_section(file.section("BG Floor").unwrap())
    };
    assert_eq!(
        widths("paralwidth = 40,80\nwidth = 64,128"),
        Some(ParallaxWidths::Centered {
            top: 64.0,
            bottom: 128.0
        }),
        "a key that is neither width nor xscale is ignored"
    );
    assert_eq!(widths("paralwidth = 40,80"), None, "and alone it gives no widths");
    assert_eq!(
        widths("width = 64.7,128\nxscale = 1,2"),
        Some(ParallaxWidths::Centered {
            top: 64.0,
            bottom: 128.0
        }),
        "width wins, in whole numbers"
    );
    assert_eq!(
        widths("width = 64"),
        Some(ParallaxWidths::Centered { top: 64.0, bottom: 0.0 }),
        "a missing width reads as 0"
    );
    assert_eq!(
        widths("width = 0,0\nxscale = 1,2"),
        Some(ParallaxWidths::Skewed { top: 1.0, bottom: 1.0 }),
        "a width of 0, 0 is no width"
    );
    assert_eq!(
        widths("width =\nxscale = 1.5"),
        Some(ParallaxWidths::Skewed { top: 1.5, bottom: 1.0 }),
        "a blank width counts as missing, and a missing scale reads as 1"
    );
    assert_eq!(widths(""), None, "no widths at all");
}

#[test]
fn transparency_alpha_and_mask() {
    let read = |keys: &str| {
        let element = element(&format!("type = normal\nspriteno = 0,0\n{keys}")).unwrap();
        (element.blending, element.masked)
    };
    assert_eq!(read(""), (None, false));
    assert_eq!(read("trans = default"), (None, false));
    assert_eq!(read("trans ="), (None, false));
    assert_eq!(
        read("trans = none"),
        (None, false),
        "as default: the sprite drawn opaque"
    );
    assert_eq!(
        read("trans = avg"),
        (Some(Blending::None), false),
        "a word nothing knows"
    );
    assert_eq!(read("trans = ADD"), (Some(Blending::ADD), true));
    assert_eq!(
        read("trans = add1\nmask = 0"),
        (Some(Blending::ADD_HALF_DESTINATION), false)
    );
    assert_eq!(
        read("trans = addalpha"),
        (
            Some(Blending::Add {
                source_weight: 256,
                destination_weight: 0
            }),
            true
        )
    );
    assert_eq!(
        read("trans = addalpha\nalpha = 300, -20"),
        (
            Some(Blending::Add {
                source_weight: 256,
                destination_weight: 0
            }),
            true
        ),
        "weights are limited to 0 to 256"
    );
    assert_eq!(
        read("trans = add\nalpha = 128").0,
        Some(Blending::Add {
            source_weight: 128,
            destination_weight: 256
        }),
        "add takes alpha, keeping its own weight for a part left out"
    );
    assert_eq!(
        read("trans = add1\nalpha = 100, 50").0,
        Some(Blending::Add {
            source_weight: 100,
            destination_weight: 50
        })
    );
    assert_eq!(read("trans = sub\nalpha = 100, 50").0, Some(Blending::Subtract));
    assert_eq!(read("mask = 1"), (None, true));
    let animated = element("type = anim\nactionno = 1\nmask = 0").unwrap();
    assert!(animated.masked, "animations are always masked");
}

#[test]
fn trans_none_leaves_every_animations_frames_their_own_blending() {
    let blending = |keys: &str| element(keys).unwrap().blending;
    let keeps_frames = None;
    for (keys, expected) in [
        ("type = anim\nactionno = 1\ntrans = none", keeps_frames),
        (
            "type = parallax\nactionno = 1\nwidth = 10, 20\ntrans = none",
            keeps_frames,
        ),
        (
            "type = parallax\nspriteno = 0,0\nwidth = 10, 20\ntrans = none",
            keeps_frames,
        ),
        ("type = normal\nspriteno = 0,0\ntrans = none", keeps_frames),
        ("type = anim\nactionno = 1", keeps_frames),
        ("type = anim\nactionno = 1\ntrans = avg", Some(Blending::None)),
    ] {
        assert_eq!(blending(keys), expected, "{keys}");
    }
}

#[test]
fn pairs_layers_tiles_windows_and_sines() {
    let element = element(
        "type = normal\nspriteno = 0,0\nstart = 10\ndelta = , 0.5\nlayerno = 3\nid = 4x\ntile = 1\n\
         tilespacing = 2\nwindow = 10, 20, 0, 0\nsin.x = 2, 30\nscalestart = 2\npositionlink = 1",
    )
    .unwrap();
    assert_eq!(element.start, Vec2::new(10.0, 0.0));
    assert_eq!(element.delta, Vec2::new(1.0, 0.5));
    assert_eq!(element.velocity, Vec2::ZERO);
    assert_eq!(element.layer, BackgroundLayer::Hidden);
    assert_eq!(element.id, 4);
    assert_eq!(
        element.tiling,
        Tiling {
            x: TileCount::Infinite,
            y: TileCount::Once
        }
    );
    assert_eq!(element.tile_spacing, Vec2::new(2.0, 0.0));
    assert_eq!(element.window, Some(Rectangle::new(0.0, 0.0, 11.0, 21.0)));
    assert_eq!(
        element.sine_x,
        Sine {
            amplitude: 2.0,
            period: 30.0,
            phase: 0.0
        }
    );
    assert_eq!(element.sine_y, Sine::default());
    assert_eq!(element.scale_start, Vec2::new(2.0, 1.0));
    assert_eq!(element.scale_delta, Vec2::ZERO);
    assert!(element.position_link);
}

#[test]
fn mask_windows_are_measured_from_the_centre_and_need_four_corners() {
    let window = |keys: &str| element(&format!("type = dummy\n{keys}")).unwrap().window;
    assert_eq!(
        window("maskwindow = -10, 5, 10, 0\nwindow = 0,0,1,1"),
        Some(Rectangle::new(150.0, 0.0, 170.0, 5.0))
    );
    assert_eq!(window("window = 0, 0, 5"), None);
    assert_eq!(window("tile = 3, 2"), None);
    let tiled = element("type = normal\nspriteno = 0,0\ntile = 3, 2").unwrap();
    assert_eq!(
        tiled.tiling,
        Tiling {
            x: TileCount::Repeated(3),
            y: TileCount::Repeated(2)
        }
    );
}

#[test]
fn sines_complete_a_turn_every_period_from_their_phase() {
    let horizontal_offsets = |sine: &str, steps: usize| -> Vec<f32> {
        let definition = read(&format!("[BGdef]\n[BG a]\ntype = dummy\nsin.x = {sine}\n"));
        let animations = AnimationFile::default();
        let mut state = BackgroundState::new(&definition);
        (0..steps)
            .map(|_| {
                state.step(&definition, &animations);
                state.elements()[0].position.x
            })
            .collect()
    };
    let offsets = horizontal_offsets("4, 4", 6);
    let expected = [0.0, 4.0, 0.0, -4.0, 0.0, 4.0];
    for (found, expected) in offsets.iter().zip(expected) {
        assert!((found - expected).abs() < 1e-4, "{offsets:?}");
    }
    let shifted = horizontal_offsets("4, 4, 90", 2);
    assert!((shifted[0] - 4.0).abs() < 1e-4, "a quarter turn in: {shifted:?}");
    assert!(shifted[1].abs() < 1e-4, "{shifted:?}");
}

/// The motions of the elements of `elements`, a list of `[BG …]` sections,
/// with the actions in `actions`.
fn motions(elements: &str, actions: &str) -> Vec<ElementMotion> {
    let source = format!("[BGdef]\n{elements}\n{actions}");
    let text = TextFile::parse(&source);
    let definition = BackgroundDefinition::from_text(&text, "BG", "en", Size::new(320, 240));
    definition.motions(&AnimationFile::from_text(&text), CameraMotion::STILL)
}

const STILL: ElementMotion = ElementMotion {
    moves: false,
    scales: false,
    animates: false,
    clips_move: false,
};
const MOVES: ElementMotion = ElementMotion { moves: true, ..STILL };

#[test]
fn velocity_or_a_sine_moves_an_element() {
    let found = motions(
        "[BG a]\ntype = normal\n\
         [BG b]\ntype = normal\nvelocity = 0, 1\n\
         [BG c]\ntype = normal\nsin.x = 4, 60\n\
         [BG d]\ntype = normal\nsin.x = 0, 60\nsin.y = 4, 0\n",
        "",
    );
    assert_eq!(
        found,
        vec![STILL, MOVES, MOVES, STILL],
        "a sine needs an amplitude and a period"
    );
    assert!(found[0].is_still());
}

#[test]
fn linked_elements_move_with_their_links_sine_and_their_own_velocity() {
    let found = motions(
        "[BG wave]\ntype = normal\nsin.x = 4, 60\n\
         [BG riding]\ntype = normal\npositionlink = 1\n\
         [BG walking]\ntype = normal\nvelocity = 1, 0\n\
         [BG stopped]\ntype = normal\npositionlink = 1\nvelocity = 0, 0\n\
         [BG following]\ntype = normal\npositionlink = 1\n\
         [BG still]\ntype = normal\n\
         [BG resting]\ntype = normal\npositionlink = 1\n",
        "",
    );
    assert_eq!(found, vec![MOVES, MOVES, MOVES, STILL, MOVES, STILL, STILL]);
    let swung = motions(
        "[BG still]\ntype = normal\nid = 1\n\
         [BG resting]\ntype = normal\npositionlink = 1\n\
         [BGCtrlDef]\nctrlid = 1\n[BGCtrl]\ntype = SinX\ntime = 0\nvalue = 4, 60\n",
        "",
    );
    assert_eq!(swung, vec![MOVES, MOVES], "a SinX on the link moves what follows it");
}

#[test]
fn the_first_element_has_nothing_to_link_to_and_places_itself() {
    let (definition, state) = stepped(
        "[BGdef]\n[BG first]\ntype = dummy\npositionlink = 1\ndelta = .5, .5\nstart = 5, 5\nvelocity = 1, 0\n\
         [BG next]\ntype = dummy\npositionlink = 1\nstart = 1, 1\n",
        2,
    );
    assert_eq!(definition.elements[0].delta, Vec2::ONE, "its own delta isn't read");
    assert_eq!(definition.elements[1].delta, Vec2::ONE);
    assert_eq!(
        definition.elements[1].velocity,
        Vec2::ZERO,
        "nothing to take a velocity from"
    );
    assert_eq!(positions(&state), [Vec2::new(7.0, 5.0), Vec2::new(6.0, 6.0)]);
}

#[test]
fn scale_changes_only_with_the_camera_or_the_zoom() {
    let text = TextFile::parse(
        "[BGdef]\n\
         [BG walking]\ntype = normal\nvelocity = 1, 1\nsin.x = 4, 60\nscaledelta = .1, .1\nzoomdelta = 0\n\
         [BG scrolled]\ntype = normal\nscaledelta = .1, 0\nzoomdelta = 0\n\
         [BG level]\ntype = normal\ndelta = 0, 1\nscaledelta = .1, 0\nzoomdelta = 0\n\
         [BG linked]\ntype = normal\npositionlink = 1\nscaledelta = 0, .1\nzoomdelta = 0\n",
    );
    let definition = BackgroundDefinition::from_text(&text, "BG", "en", Size::new(320, 240));
    let scales = |camera: CameraMotion| -> Vec<bool> {
        definition
            .motions(&AnimationFile::default(), camera)
            .iter()
            .map(|motion| motion.scales)
            .collect()
    };
    assert_eq!(scales(CameraMotion::STILL), [false, false, false, false]);
    let moving = CameraMotion {
        moves: true,
        ..CameraMotion::STILL
    };
    assert_eq!(
        scales(moving),
        [true, true, false, true],
        "a delta and a scaledelta on one axis"
    );
}

#[test]
fn a_parallax_with_a_yscaledelta_scales_whenever_the_camera_moves_or_zooms() {
    // Its rows' height follows the camera's height, zoomed as the view is, whatever its `delta`
    // and `zoomdelta` say.
    let text = TextFile::parse(
        "[BGdef]\n\
         [BG floor]\ntype = parallax\nspriteno = 0,0\nxscale = 1,2\ndelta = 0,0\nzoomdelta = 0\n\
         yscalestart = 100\nyscaledelta = 2\n\
         [BG flat]\ntype = parallax\nspriteno = 0,0\nxscale = 1,2\ndelta = 0,0\nzoomdelta = 0\n",
    );
    let definition = BackgroundDefinition::from_text(&text, "BG", "en", Size::new(320, 240));
    let scales = |camera: CameraMotion| -> Vec<bool> {
        definition
            .motions(&AnimationFile::default(), camera)
            .iter()
            .map(|motion| motion.scales)
            .collect()
    };
    assert_eq!(scales(CameraMotion::STILL), [false, false]);
    let moving = CameraMotion {
        moves: true,
        zooms: false,
    };
    assert_eq!(scales(moving), [true, false]);
    let zooming = CameraMotion {
        moves: false,
        zooms: true,
    };
    assert_eq!(scales(zooming), [true, false]);
}

#[test]
fn only_animations_with_several_frames_animate() {
    let found = motions(
        "[BG one]\ntype = anim\nactionno = 1\n\
         [BG two]\ntype = anim\nactionno = 2\n\
         [BG missing]\ntype = anim\nactionno = 3\n",
        "[Begin Action 1]\n1,0, 0,0, 5\n[Begin Action 2]\n1,0, 0,0, 5\n1,1, 0,0, 5\n",
    );
    let animated = ElementMotion {
        animates: true,
        ..STILL
    };
    assert_eq!(found, vec![STILL, animated, STILL]);
}

/// The looks of every element after each of `steps` steps.
fn looks_over(steps: usize) -> Vec<Vec<Option<ElementLook>>> {
    let definition = definition();
    let animations = AnimationFile::from_text(&TextFile::parse(SOURCE));
    let mut state = BackgroundState::new(&definition);
    (0..steps)
        .map(|_| {
            state.step(&definition, &animations);
            definition
                .elements
                .iter()
                .zip(state.elements())
                .map(|(element, element_state)| element_state.look(element, &animations, Vec2::ZERO))
                .collect()
        })
        .collect()
}

#[test]
fn still_elements_keep_the_same_look() {
    let looks = looks_over(100);
    let light = looks[0][1].expect("Light shows");
    assert!(looks.iter().all(|step| step[1] == Some(light)));
    assert!(light.shown);
    assert_eq!(light.picture.sprite, SpriteId::new(5, 2));
    assert_eq!(light.picture.blending, Blending::Subtract);
}

#[test]
fn velocity_changes_only_the_placement() {
    let looks = looks_over(3);
    let floor: Vec<ElementLook> = looks.iter().map(|step| step[0].expect("Floor shows")).collect();
    assert!(floor.windows(2).all(|pair| pair[0].picture == pair[1].picture));
    assert_eq!(floor[1].placement.position.x - floor[0].placement.position.x, -1.0);
}

#[test]
fn an_animation_changes_the_picture_when_its_frame_changes() {
    let sprites: Vec<SpriteId> = looks_over(5)
        .iter()
        .map(|step| step[3].expect("Spinner shows").picture.sprite)
        .collect();
    let (first, second) = (SpriteId::new(1, 0), SpriteId::new(1, 1));
    assert_eq!(sprites, [first, first, second, second, first]);
}

#[test]
fn elements_that_never_show_have_no_look() {
    let text = TextFile::parse(
        "[BGdef]\n[BG dummy]\ntype = dummy\n[BG hidden]\ntype = normal\nlayerno = 2\n\
         [BG missing]\ntype = anim\nactionno = 9\n",
    );
    let definition = BackgroundDefinition::from_text(&text, "BG", "en", Size::new(320, 240));
    let animations = AnimationFile::from_text(&text);
    let state = BackgroundState::new(&definition);
    for (element, element_state) in definition.elements.iter().zip(state.elements()) {
        assert_eq!(
            element_state.look(element, &animations, Vec2::ZERO),
            None,
            "{}",
            element.name
        );
    }
}

#[test]
fn a_tile_grid_holds_every_copy_that_shows_and_only_moves_by_less_than_a_step() {
    let definition = definition();
    let mut element = definition.elements[1].clone();
    let windows = [SCREEN, Rectangle::new(37.5, 20.0, 41.0, 90.0)];
    let tilings = [
        Tiling {
            x: TileCount::Infinite,
            y: TileCount::Infinite,
        },
        Tiling {
            x: TileCount::Repeated(3),
            y: TileCount::Once,
        },
        Tiling {
            x: TileCount::Once,
            y: TileCount::Infinite,
        },
        Tiling {
            x: TileCount::Repeated(500),
            y: TileCount::Repeated(40),
        },
    ];
    for tiling in tilings {
        for scale in [1.0, 1.5] {
            for spacing in [0.0, 2.5] {
                for window in windows {
                    let size = Size::new(23, 17);
                    let bounds = sprite_bounds(size, Vec2::new(4.0, 3.0), Vec2::splat(scale), 0.0);
                    let mut counts = Vec::new();
                    for position_index in -60..60 {
                        let position = Vec2::new(position_index as f32 * 7.3, position_index as f32 * 3.1);
                        element.tiling = tiling;
                        element.tile_spacing = Vec2::splat(spacing);
                        let area = TileArea {
                            position,
                            copy_bounds: bounds,
                            visible: window,
                        };
                        let grid = tile_grid(&element, Some(size), Vec2::splat(scale), area);
                        counts.push(grid.count());
                        let in_grid: Vec<Vec2> =
                            (0..grid.count()).map(|index| grid.first + grid.offset(index)).collect();
                        let context = format!("{tiling:?}, scale {scale}, spacing {spacing}, {window:?}, {position}");
                        for shown in tile_positions(&element, Some(size), Vec2::splat(scale), area) {
                            assert!(
                                in_grid.iter().any(|copy| (*copy - shown).abs().max_element() < 1e-3),
                                "{shown} missing from the grid: {context}"
                            );
                        }
                        if tiling.x == TileCount::Infinite {
                            let step = (size.width as f32 + spacing) * scale;
                            assert!(
                                (grid.first.x - (window.left - bounds.right)).abs() <= step + 1e-3,
                                "first copy wraps near the edge: {context}"
                            );
                        }
                    }
                    assert!(
                        counts.windows(2).all(|pair| pair[0] == pair[1]),
                        "moving never changes the count: {counts:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_tile_grid_tiled_many_times_holds_only_the_copies_that_can_show() {
    let definition = definition();
    let mut element = definition.elements[1].clone();
    element.tiling.x = TileCount::Repeated(1000);
    let size = Size::new(32, 32);
    let bounds = sprite_bounds(size, Vec2::ZERO, Vec2::ONE, 0.0);
    let visible = Rectangle::new(0.0, 0.0, 320.0, 240.0);
    let grid_of = |element: &BackgroundElement, x: f32| {
        let area = TileArea {
            position: Vec2::new(x, 0.0),
            copy_bounds: bounds,
            visible,
        };
        tile_grid(element, Some(size), Vec2::ONE, area)
    };
    let grid_at = |x: f32| grid_of(&element, x);
    // 320 pixels of screen reached by 32 pixel copies: 11 at most at once.
    for x in [0.0, -10.0, -5000.0, -31_700.0, -32_000.0, -40_000.0, 300.0, 5000.0] {
        let grid = grid_at(x);
        assert_eq!((grid.columns, grid.rows), (11, 1), "at {x}");
    }
    // The window starts at the first copy that shows, and stops at the run's ends.
    assert_eq!(grid_at(-5000.0).first.x, -5000.0 + 156.0 * 32.0);
    assert_eq!(grid_at(100.0).first.x, 100.0, "the first copy is the run's first");
    assert_eq!(
        grid_at(-40_000.0).first.x,
        -40_000.0 + 989.0 * 32.0,
        "the last 11 copies"
    );
    let mut short = element.clone();
    short.tiling.x = TileCount::Repeated(4);
    assert_eq!(grid_of(&short, -10.0).columns, 4, "a short run keeps every copy");
}

#[test]
fn the_camera_moves_elements_by_their_delta_and_linked_ones_by_their_link() {
    let file = TextFile::parse(
        "[BGdef]\n[BG a]\ntype = normal\nspriteno = 0,0\nstart = 10,20\ndelta = .5,.25\nscaledelta = .1,.1\n\
         [BG b]\ntype = normal\nspriteno = 0,0\nstart = 1,1\ndelta = 2,2\npositionlink = 1\nscaledelta = .1,.1\n",
    );
    let definition = BackgroundDefinition::from_text(&file, "BG", "en", Size::new(320, 240));
    let state = BackgroundState::new(&definition);
    let animations = AnimationFile::default();
    let camera = Vec2::new(100.0, 40.0);
    let look = |index: usize| {
        state.elements()[index]
            .look(&definition.elements[index], &animations, camera)
            .unwrap()
    };
    assert_eq!(look(0).placement.position, Vec2::new(10.0 - 50.0, 20.0 - 10.0));
    assert_eq!(
        look(1).placement.position,
        Vec2::new(11.0 - 50.0, 21.0 - 10.0),
        "follows the link's delta"
    );
    let scaled = Vec2::new(1.0 + 0.1 * 50.0, 1.0 + 0.1 * 10.0);
    assert_eq!(
        look(0).picture.scale,
        scaled,
        "scaledelta for each unit the camera scrolls it"
    );
    assert_eq!(look(0).placement.element_scale, scaled);
    assert_eq!(look(1).picture.scale, scaled, "by the delta it takes from its link");
    assert_eq!(state.elements()[1].scale, Vec2::ONE, "its start leaves its scale alone");
}

#[test]
fn the_camera_changes_a_parallaxs_vertical_scale_without_flipping_it() {
    let file = TextFile::parse(
        "[BGdef]\n[BG floor]\ntype = parallax\nspriteno = 0,0\nxscale = 1,2\nyscalestart = 100\nyscaledelta = 1.5\n\
         [BG sky]\ntype = normal\nspriteno = 0,0\n",
    );
    let definition = BackgroundDefinition::from_text(&file, "BG", "en", Size::new(320, 240));
    let floor = &definition.elements[0];
    assert_eq!(floor.parallax_vertical_scale(0.0), Some(100.0));
    assert_eq!(floor.parallax_vertical_scale(-20.0), Some(70.0));
    assert_eq!(
        floor.parallax_vertical_scale(-100.0),
        Some(50.0),
        "past zero it keeps its sign"
    );
    assert_eq!(definition.elements[1].parallax_vertical_scale(0.0), None);
}

#[test]
fn saving_over_a_copy_keeps_its_list() {
    let definition = definition();
    let animations = AnimationFile::default();
    let mut state = BackgroundState::new(&definition);
    let mut saved = state.clone();
    let list = saved.elements().as_ptr();
    state.step(&definition, &animations);
    saved.clone_from(&state);
    assert_eq!(saved, state);
    assert_eq!(saved.elements().as_ptr(), list);
}

#[test]
fn motion_works_against_no_scaledelta() {
    let (definition, state) = stepped(
        "[BGdef]\n[BG a]\ntype = normal\nspriteno = 0,0\nvelocity = 3, 3\nsin.y = 4, 8\n\
         scalestart = 2, 2\nscaledelta = .5, .5\n",
        5,
    );
    let look = state.elements()[0]
        .look(&definition.elements[0], &AnimationFile::default(), Vec2::ZERO)
        .unwrap();
    assert_eq!(look.picture.scale, Vec2::splat(2.0), "only the camera adds scaledelta");
}

#[test]
fn a_ticks_motion_shows_on_that_tick() {
    let definition = read(LINKED);
    let animations = AnimationFile::default();
    let mut state = BackgroundState::new(&definition);
    for tick in 1..=4 {
        state.step(&definition, &animations);
        assert_eq!(state.elements()[0].position.x, 10.0 + tick as f32 * 2.0);
    }
}

#[test]
fn tile_copies_are_apart_by_the_elements_own_scale() {
    let mut element = definition().elements[0].clone();
    element.tiling.x = TileCount::Repeated(2);
    let size = Size::new(10, 10);
    let area = unscaled_area(Vec2::ZERO, size, SCREEN);
    let xs: Vec<f32> = tile_positions(&element, Some(size), Vec2::new(3.0, 1.0), area)
        .map(|position| position.x)
        .collect();
    assert_eq!(xs, [0.0, 30.0]);
}

#[test]
fn a_parallaxs_rows_follow_its_own_scale() {
    let rows: Vec<ParallaxRow> = parallax_rows(
        ParallaxWidths::Skewed { top: 1.0, bottom: 1.0 },
        100.0,
        Size::new(10, 2),
        Vec2::new(5.0, 0.0),
        Vec2::ZERO,
        Vec2::new(2.0, 3.0),
        Vec2::new(320.0, 240.0),
        false,
    )
    .collect();
    assert_eq!(rows[0].width, 20.0);
    assert_eq!(rows[0].left, 160.0 - 10.0);
    assert_eq!(rows[1].top, 3.0);
    assert_eq!(rows[1].height, 3.0);
}

/// A stage's background with controllers: one element that `id = 1` names, one `id = 2`, and an
/// animated one.
const CONTROLLED: &str = "\
[BGdef]
[BG Moved]
type = normal
spriteno = 0,0
id = 1
start = 10, 20
velocity = 1, 0
[BG Other]
type = normal
spriteno = 0,1
id = 2
[BG Spinner]
type = anim
actionno = 7
id = 3
sin.x = 0, 0, 0
[BGCtrlDef Loop]
looptime = 10
ctrlid = 1
[BGCtrl Push]
type = VelSet
time = 2
x = 3
[BGCtrl Place]
type = PosSet
time = 5
y = -4
[BGCtrl Hide]
type = Visible
time = 3, 4
ctrlid = 2
value = 0
[BGCtrl Show]
type = Visible
time = 5
ctrlid = 2
value = 1
[BGCtrlDef Once]
ctrlid = 3
[BGCtrl Swing]
type = SinX
time = -1
value = 4, 8, 0
[BGCtrl Play]
type = Anim
time = 6
value = 8
[Begin Action 7]
1,0, 0,0, 2
1,1, 0,0, 2
[Begin Action 8]
2,0, 0,0, 5
";

fn controlled() -> (BackgroundDefinition, AnimationFile) {
    let file = TextFile::parse(CONTROLLED);
    (
        BackgroundDefinition::from_text(&file, "BG", "en", Size::new(320, 240)),
        AnimationFile::from_text(&file),
    )
}

#[test]
fn controllers_are_read_in_file_order_with_their_definitions_defaults() {
    let (definition, _) = controlled();
    assert_eq!(definition.elements.len(), 3, "controllers aren't elements");
    let controllers = &definition.controllers;
    assert_eq!(controllers.len(), 6);
    assert_eq!(
        controllers[0].kind,
        BackgroundControllerKind::VelocitySet(Axes { x: Some(3.0), y: None })
    );
    assert_eq!(
        (controllers[0].start, controllers[0].end, controllers[0].loop_time),
        (2, 2, 10)
    );
    assert_eq!(controllers[0].targets, vec![0]);
    assert_eq!(controllers[2].targets, vec![1], "its own ctrlid wins");
    assert_eq!((controllers[2].start, controllers[2].end), (3, 4));
    assert_eq!(controllers[4].start, -1, "a negative start is kept as written");
    assert!(
        (0..100).all(|time| !controllers[4].acts_at(time, time as u32)),
        "and never acts"
    );
    assert_eq!(
        controllers[4].loop_time, NEVER_LOOPS,
        "a definition without looptime never loops"
    );
    assert_eq!(controllers[4].targets, vec![2]);
}

#[test]
fn a_controller_that_enables_is_typed_enable_and_not_enabled_as_the_docs_write_it() {
    // `Enable` reads, and `Enabled` is refused as a made-up type is, as in Ikemen-GO.
    let kinds = |written: &str| -> Vec<BackgroundControllerKind> {
        let source = format!(
            "[BGdef]\n[BG A]\ntype = normal\nspriteno = 0,0\n[BGCtrlDef]\n[BGCtrl]\ntype = {written}\nvalue = 0\ntime = 0\n"
        );
        let definition = BackgroundDefinition::from_text(&TextFile::parse(&source), "BG", "en", Size::new(320, 240));
        definition
            .controllers
            .iter()
            .map(|controller| controller.kind)
            .collect()
    };
    assert_eq!(kinds("Enable"), vec![BackgroundControllerKind::Enable(false)]);
    assert_eq!(kinds("Enabled"), vec![], "left out, as a type nothing knows is");
    assert_eq!(kinds("Bogus"), vec![]);
    for dummy in ["Dummy", "dummy", "DUMMY"] {
        assert_eq!(kinds(dummy), vec![], "{dummy}: a type the docs give elements only");
    }
}

#[test]
fn a_controller_of_an_unknown_type_leaves_its_neighbours_and_the_elements_alone() {
    let definition = read(
        "[BGdef]\n[BG a]\ntype = dummy\nid = 1\n[BG b]\ntype = dummy\nid = 2\n\
         [BG c]\ntype = dummy\nid = 3\n\
         [BGCtrlDef]\nctrlid = 1, 3\n\
         [BGCtrl before]\ntype = VelSet\nx = 1\n\
         [BGCtrl stray]\ntype = Dummy\nctrlid = 2\nvalue = 1\n\
         [BGCtrl own]\ntype = PosAdd\ny = 2\nctrlid = 2\n\
         [BGCtrl after]\ntype = Visible\nvalue = 0\n",
    );
    assert_eq!(definition.elements.len(), 3, "the elements load as usual");
    let kinds: Vec<BackgroundControllerKind> = (definition.controllers.iter())
        .map(|controller| controller.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            BackgroundControllerKind::VelocitySet(Axes { x: Some(1.0), y: None }),
            BackgroundControllerKind::PositionAdd(Axes { x: None, y: Some(2.0) }),
            BackgroundControllerKind::Visible(false),
        ],
        "only the unknown one is left out"
    );
    let found: Vec<Vec<usize>> = (definition.controllers.iter())
        .map(|controller| controller.targets.clone())
        .collect();
    let expected: [&[usize]; 3] = [&[0, 2], &[1], &[0, 2]];
    assert_eq!(found, expected, "and the others keep their targets");
}

/// The targets of each controller in `controllers`, a list of `[BGCtrlDef]` and `[BGCtrl]`
/// sections, over three elements with ids 1, 2 and 3.
fn targets(controllers: &str) -> Vec<Vec<usize>> {
    let definition = read(&format!(
        "[BGdef]\n[BG a]\ntype = dummy\nid = 1\n[BG b]\ntype = dummy\nid = 2\n\
         [BG c]\ntype = dummy\nid = 3\n{controllers}"
    ));
    definition
        .controllers
        .iter()
        .map(|controller| controller.targets.clone())
        .collect()
}

#[test]
fn a_ctrlid_of_minus_one_alone_targets_everything_and_a_blank_one_falls_back_to_its_definitions() {
    let found = targets(
        "[BGCtrlDef d]\nctrlid = 2\n\
         [BGCtrl own]\ntype = null\nctrlid = 1, 3\n\
         [BGCtrl missing]\ntype = null\n\
         [BGCtrl blank]\ntype = null\nctrlid = , \n\
         [BGCtrl every]\ntype = null\nctrlid = -1\n\
         [BGCtrl among]\ntype = null\nctrlid = -1, 3\n\
         [BGCtrl negative]\ntype = null\nctrlid = -2\n\
         [BGCtrl twice]\ntype = null\nctrlid = 3, 3, 1\n\
         [BGCtrl eleven]\ntype = null\nctrlid = 9,9,9,9,9,9,9,9,9,9,3\n",
    );
    let expected: [&[usize]; 8] = [&[0, 2], &[1], &[1], &[0, 1, 2], &[2], &[], &[0, 2], &[2]];
    assert_eq!(found, expected, "ids past the tenth still count");
}

#[test]
fn a_definitions_ctrlid_that_names_no_element_targets_nothing() {
    let found = targets(
        "[BGCtrlDef none]\nctrlid = 7\n[BGCtrl]\ntype = null\n\
         [BGCtrlDef every]\nctrlid = -1\n[BGCtrl]\ntype = null\n\
         [BGCtrlDef blank]\nctrlid =\n[BGCtrl]\ntype = null\n\
         [BGCtrlDef missing]\n[BGCtrl]\ntype = null\n",
    );
    let expected: [&[usize]; 4] = [&[], &[0, 1, 2], &[0, 1, 2], &[0, 1, 2]];
    assert_eq!(found, expected);
}

#[test]
fn a_controller_acts_on_its_window_of_each_loop() {
    let controller = |start: i32, end: i32, loop_time: i32| BackgroundController {
        kind: BackgroundControllerKind::Null,
        start,
        end,
        loop_time,
        targets: Vec::new(),
    };
    // The ticks of the background's first 12 it acts on, its time going on as a step takes it.
    let acting = |controller: BackgroundController| -> Vec<u32> {
        let mut time = FIRST_TICK;
        (0..12)
            .filter(|tick| {
                let acts = controller.acts_at(time, *tick);
                time = controller.next_time(time);
                acts
            })
            .collect()
    };
    assert_eq!(acting(controller(2, 3, NEVER_LOOPS)), [2, 3]);
    assert_eq!(
        acting(controller(2, 3, -7)),
        [2, 3],
        "any negative loop time never loops"
    );
    assert_eq!(acting(controller(2, 3, 5)), [2, 3, 7, 8]);
    assert_eq!(
        acting(controller(2, 9, 5)),
        [2, 3, 4, 5, 7, 8, 9, 10],
        "its end is its loop time"
    );
    assert_eq!(acting(controller(0, 0, 0)), [], "a loop time of 0 never acts");
    assert_eq!(
        acting(controller(5, 6, 5)),
        [],
        "nor does one that loops before it starts"
    );
    assert_eq!(acting(controller(-1, 4, NEVER_LOOPS)), []);
    assert_eq!(acting(controller(3, 1, NEVER_LOOPS)), [], "an end before the start");
}

/// A parallax floor, `widths` its width key, drawing action 10, which alternates two sprites.
fn animated_parallax(widths: &str, sprite: &str) -> (BackgroundDefinition, AnimationFile) {
    let source = format!(
        "[BGdef]\n[BG Floor]\ntype = parallax\nactionno = 10\n{sprite}{widths}\n\
         [Begin Action 10]\n7,0, 0,0, 2\n7,1, 3,4, 2\n"
    );
    let file = TextFile::parse(&source);
    (
        BackgroundDefinition::from_text(&file, "BG", "en", Size::new(320, 240)),
        AnimationFile::from_text(&file),
    )
}

#[test]
fn an_animated_parallax_draws_each_frame_of_its_action() {
    let (definition, animations) = animated_parallax("width = 64,128", "");
    let mut state = BackgroundState::new(&definition);
    let looks: Vec<ElementLook> = (0..4)
        .map(|_| {
            state.step(&definition, &animations);
            state.elements()[0]
                .look(&definition.elements[0], &animations, Vec2::ZERO)
                .expect("the floor shows")
        })
        .collect();
    let sprites: Vec<SpriteId> = looks.iter().map(|look| look.picture.sprite).collect();
    let (first, second) = (SpriteId::new(7, 0), SpriteId::new(7, 1));
    assert_eq!(sprites, [first, first, second, second]);
    assert_eq!(looks[2].placement.frame_offset, Vec2::new(3.0, 4.0));
}

#[test]
fn a_parallax_action_wins_over_its_sprite() {
    let (definition, animations) = animated_parallax("width = 64,128", "spriteno = 5,5\n");
    assert_eq!(definition.elements[0].kind.action(), Some(10));
    assert_eq!(definition.sprites().count(), 0);
    assert!(definition.motions(&animations, CameraMotion::STILL)[0].animates);
    for sprite in ["spriteno = 5,5\n", ""] {
        let (definition, _) = animated_parallax("xscale = 1,2", sprite);
        assert!(
            matches!(
                definition.elements[0].kind,
                BackgroundKind::Parallax {
                    picture: ParallaxPicture::Action(10),
                    widths: ParallaxWidths::Skewed { top: 1.0, bottom: 2.0 },
                    ..
                }
            ),
            "an animated parallax with xscale animates, sheared, {sprite:?}"
        );
    }
}

#[test]
fn controllers_move_show_and_play_on_their_ticks_and_loop() {
    let (definition, animations) = controlled();
    let mut state = BackgroundState::new(&definition);
    let mut moved = Vec::new();
    let mut other_shown = Vec::new();
    let mut spinner = Vec::new();
    for _ in 0..16 {
        state.step(&definition, &animations);
        moved.push(state.elements()[0].position);
        let look = |index: usize| {
            state.elements()[index]
                .look(&definition.elements[index], &animations, Vec2::ZERO)
                .unwrap()
        };
        other_shown.push(look(1).shown);
        spinner.push(look(2).picture.sprite);
    }
    // A velocity of 1, then of 3 from the third step on; PosSet at the sixth puts it 4 up from
    // where it starts, and every tenth tick it acts again.
    let xs: Vec<f32> = moved.iter().map(|position| position.x).collect();
    assert_eq!(
        xs,
        [11.0, 12.0, 15.0, 18.0, 21.0, 24.0, 27.0, 30.0, 33.0, 36.0, 39.0, 42.0, 45.0, 48.0, 51.0, 54.0]
    );
    assert_eq!(moved[4].y, 20.0);
    assert_eq!(moved[5].y, 16.0, "PosSet puts it where it says from its start");
    let hidden: Vec<usize> = (0..16).filter(|step| !other_shown[*step]).collect();
    assert_eq!(hidden, [3, 4, 13, 14], "hidden on ticks 3 and 4 of each loop");
    assert_eq!(spinner[3], SpriteId::new(1, 1), "its own action before");
    assert!(
        spinner[6..].iter().all(|sprite| *sprite == SpriteId::new(2, 0)),
        "Anim on tick 6"
    );
    assert_eq!(
        state.elements()[2].sine_x,
        definition.elements[2].sine_x,
        "SinX never acts"
    );
}

#[test]
fn a_new_round_starts_everything_again_but_the_action_an_anim_gave() {
    // The spinner is given action 8 by an `Anim` controller on tick 6; an element after it plays
    // its own action 7, which no controller touches.
    let source = format!("{CONTROLLED}[BGCtrl Sway]\ntype = SinY\ntime = 0, 20\nvalue = 4, 8, 0\n").replace(
        "[BGCtrlDef Loop]",
        "[BG Untouched]\ntype = anim\nactionno = 7\n[BGCtrlDef Loop]",
    );
    let file = TextFile::parse(&source);
    let definition = BackgroundDefinition::from_text(&file, "BG", "en", Size::new(320, 240));
    let animations = AnimationFile::from_text(&file);
    let mut state = BackgroundState::new(&definition);
    for _ in 0..8 {
        state.step(&definition, &animations);
    }
    assert_eq!(state.elements()[2].action, 8);
    assert_eq!(state.elements()[2].sine_y.amplitude, 4.0);
    assert_eq!(state.elements()[3].action, 7);
    assert_ne!(state.elements()[3].animation, AnimationState::new(), "it played on");
    let list = state.elements().as_ptr();
    state.start_again(&definition);
    let fresh = BackgroundState::new(&definition);
    assert_eq!(state.tick(), 0);
    let mut given = fresh.elements()[2];
    given.action = 8;
    assert_eq!(
        state.elements()[2],
        given,
        "the action the controller gave it, from its first frame; its sines are its own"
    );
    assert_eq!(state.elements()[2].animation, AnimationState::new());
    for index in [0, 1, 3] {
        assert_eq!(state.elements()[index], fresh.elements()[index], "element {index}");
    }
    assert_eq!(state.elements()[3].action, 7, "its own action");
    assert_eq!(state.elements().as_ptr(), list, "keeping its list");
    // Every controller's time starts again: the first element is pushed and placed as it was
    // the first time.
    let mut again = BackgroundState::new(&definition);
    for _ in 0..8 {
        state.step(&definition, &animations);
        again.step(&definition, &animations);
        assert_eq!(state.elements()[0], again.elements()[0]);
    }
}

/// Three stage elements at the same place that follow the zoom fully, by half and not at
/// all, the second in a window.
const ZOOMED: &str = "[BGdef]\n\
    [BG full]\ntype = normal\nspriteno = 0,0\nstart = 10,50\n\
    [BG half]\ntype = normal\nspriteno = 0,0\nstart = 10,50\nzoomdelta = .5\nwindow = 0,0, 100,100\n\
    [BG none]\ntype = normal\nspriteno = 0,0\nstart = 10,50\nzoomdelta = 0\n";

#[test]
fn a_zoom_scales_each_element_about_its_centre_as_far_as_its_zoomdelta_says() {
    let text = TextFile::parse(ZOOMED);
    let definition = BackgroundDefinition::from_text(&text, "BG", "en", Size::new(320, 240));
    let animations = AnimationFile::from_text(&text);
    let state = BackgroundState::new(&definition);
    let zoom = BackgroundZoom {
        scale: 2.0,
        centre: Vec2::new(0.0, 100.0),
    };
    let look = |index: usize, zoom: &BackgroundZoom| {
        let element = &definition.elements[index];
        state.elements()[index]
            .look(element, &animations, Vec2::ZERO)
            .unwrap()
            .zoomed(element, zoom)
    };
    let full = look(0, &zoom);
    assert_eq!(full.picture.scale, Vec2::splat(2.0));
    let half = look(1, &zoom);
    assert_eq!(half.picture.scale, Vec2::splat(1.5));
    assert_eq!(full.placement.position, Vec2::new(10.0 * 2.0, 100.0 - 50.0 * 2.0));
    assert_eq!(half.placement.position, Vec2::new(10.0 * 1.5, 100.0 - 50.0 * 1.5));
    // Its window, 0 to 101 each way, grows by half as its element does, about the same centre.
    let half_element = &definition.elements[1];
    assert_eq!(
        zoom.window(half_element, half_element.window.unwrap()),
        Rectangle::new(0.0, -50.0, 151.5, 101.5)
    );
    let none = look(2, &zoom);
    assert_eq!(none.picture.scale, Vec2::ONE);
    assert_eq!(none.placement.position, Vec2::new(10.0, 50.0), "it doesn't zoom");
    let window = Rectangle::new(0.0, 0.0, 101.0, 101.0);
    assert_eq!(
        zoom.window(&definition.elements[2], window),
        window,
        "nor does its window"
    );
    assert_eq!(BackgroundZoom::NONE.window(half_element, window), window);
    let unzoomed = state.elements()[0].look(&definition.elements[0], &animations, Vec2::ZERO);
    assert_eq!(Some(look(0, &BackgroundZoom::NONE)), unzoomed);
}

/// Three stage elements at the same place that follow the camera and its zoom fully, by half
/// and not at all.
const FOLLOWING_THE_CAMERA: &str = "[BGdef]\n\
    [BG full]\ntype = normal\nspriteno = 0,0\nstart = 10,50\n\
    [BG half]\ntype = normal\nspriteno = 0,0\nstart = 10,50\ndelta = .5,.5\nzoomdelta = .5\n\
    [BG fixed]\ntype = normal\nspriteno = 0,0\nstart = 10,50\ndelta = 0,0\nzoomdelta = 0\n";

#[test]
fn a_close_up_moves_each_element_as_far_as_its_delta_says() {
    let text = TextFile::parse(FOLLOWING_THE_CAMERA);
    let definition = BackgroundDefinition::from_text(&text, "BG", "en", Size::new(320, 240));
    let animations = AnimationFile::from_text(&text);
    let state = BackgroundState::new(&definition);
    // A close-up of twice the size, looking 6 right and 4 up from where the camera looks: the
    // camera the background scrolls by looks there, as it does for any move of the camera.
    let looked_at = Vec2::new(6.0, -4.0);
    let zoom = BackgroundZoom {
        scale: 2.0,
        centre: Vec2::new(0.0, 100.0),
    };
    let position = |index: usize| {
        let element = &definition.elements[index];
        state.elements()[index]
            .look(element, &animations, looked_at)
            .unwrap()
            .zoomed(element, &zoom)
            .placement
            .position
    };
    assert_eq!(
        position(0),
        Vec2::new((10.0 - 6.0) * 2.0, 100.0 + (50.0 + 4.0 - 100.0) * 2.0),
        "moved all the way, then zoomed fully"
    );
    assert_eq!(
        position(1),
        Vec2::new((10.0 - 3.0) * 1.5, 100.0 + (50.0 + 2.0 - 100.0) * 1.5),
        "moved half of the way, then zoomed by half"
    );
    assert_eq!(
        position(2),
        Vec2::new(10.0, 50.0),
        "a backdrop that follows nothing stays"
    );
}

#[test]
fn a_window_follows_none_of_a_zoom_below_nothing() {
    let with_zoom_delta =
        |zoom_delta: &str| element(&format!("type = normal\nspriteno = 0,0\nzoomdelta = {zoom_delta}")).unwrap();
    let window = Rectangle::new(0.0, 0.0, 100.0, 100.0);
    let centre = Vec2::new(0.0, 100.0);
    let zoomed_out = BackgroundZoom { scale: 0.4, centre };
    // Twice a zoom out to 0.4 is a scale below nothing: the window shrinks to nothing about
    // the centre, and isn't turned over.
    assert_eq!(
        zoomed_out.window(&with_zoom_delta("2"), window),
        Rectangle::new(0.0, 100.0, 0.0, 100.0)
    );
    let zoomed_in = BackgroundZoom { scale: 2.0, centre };
    assert_eq!(
        zoomed_in.window(&with_zoom_delta("-2"), window),
        window,
        "a negative zoomdelta follows none of the zoom"
    );
}

/// Which of `motions` are still.
fn still_ones(motions: &[ElementMotion]) -> Vec<bool> {
    motions.iter().map(|motion| motion.is_still()).collect()
}

#[test]
fn what_the_camera_can_do_decides_which_elements_change() {
    let elements = "[BG zooms]\ntype = normal\nspriteno = 0,0\ndelta = 0,0\n\
         [BG stays]\ntype = normal\nspriteno = 0,0\ndelta = 0,0\nzoomdelta = 0\n\
         [BG window]\ntype = normal\nspriteno = 0,0\ndelta = 0,0\nzoomdelta = 0\n\
         window = 0,0, 9,9\nwindowdelta = 1,0\n";
    let text = TextFile::parse(&format!("[BGdef]\n{elements}"));
    let definition = BackgroundDefinition::from_text(&text, "BG", "en", Size::new(320, 240));
    let animations = AnimationFile::from_text(&text);
    let with = |camera: CameraMotion| definition.motions(&animations, camera);
    assert_eq!(still_ones(&with(CameraMotion::STILL)), [true, true, true]);
    let moving = CameraMotion {
        moves: true,
        ..CameraMotion::STILL
    };
    assert_eq!(
        still_ones(&with(moving)),
        [true, true, false],
        "the window follows the camera"
    );
    assert!(with(moving)[2].clips_move);
    let zooming = CameraMotion {
        zooms: true,
        ..CameraMotion::STILL
    };
    let zoomed = with(zooming);
    assert!(zoomed[0].moves && zoomed[0].scales);
    assert_eq!(still_ones(&zoomed), [false, true, true], "a zoomdelta of 0 stays");
    // A close-up moves the camera and zooms: an element tied to neither stays.
    let fighting = CameraMotion {
        moves: true,
        zooms: true,
    };
    assert_eq!(still_ones(&with(fighting)), [false, true, false]);
}
