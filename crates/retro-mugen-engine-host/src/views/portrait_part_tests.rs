//! The part of a sprite a portrait element can show, on a screen of 1280 by 720.

use mugen_animations::Flip;
use mugen_text::TextFile;

use super::*;

const SCREEN: Size = Size::new(1280, 720);
/// Three portraits of 720 rows, one under the other.
const STACKED: Size = Size::new(1280, 2160);

/// A motif's portrait element, `p1` written with `keys`.
fn element(keys: &str) -> ElementDefinition {
    let text = TextFile::parse(&format!("[VS Screen]\n{keys}\n"));
    let versus = mugen_screens::VersusScreenDefinition::from_text(&text, mugen_text::NO_LANGUAGE);
    versus.players[0].portrait.clone()
}

/// The part of a sprite of `size`, its axis at `axis`, that `element` shows in a motif as large
/// as the screen, for a character made for it.
fn part_shown(element: &ElementDefinition, size: Size, axis: IVec2) -> Option<SpritePart> {
    part_shown_in(CoordinateSpace::fit_width(SCREEN, SCREEN.width), element, size, axis)
}

/// [`part_shown`] in a motif placed by `space`.
fn part_shown_in(space: CoordinateSpace, element: &ElementDefinition, size: Size, axis: IVec2) -> Option<SpritePart> {
    let placement = PortraitPlacement {
        position: space.to_output(element.offset),
        scale: Vec2::splat(space.scale) * element.scale,
        space,
    };
    visible_part(element, &placement, SCREEN, size, axis)
}

fn part(left: i32, top: i32, right: i32, bottom: i32) -> Option<SpritePart> {
    Some(SpritePart {
        corner: IVec2::new(left, top),
        size: Size::new((right - left) as u32, (bottom - top) as u32),
    })
}

/// Past the window and past the sample, at a scale of 1.
const AROUND: i32 = 10;

#[test]
fn a_window_on_a_third_of_a_stacked_sprite_keeps_half_of_that_third() {
    // The bottom third, moved left so that its right half shows left of the screen's middle.
    let element = element("p1.offset = -640,-1440\np1.window = 0,0,639,719");
    assert_eq!(
        part_shown(&element, STACKED, IVec2::ZERO),
        part(640 - AROUND, 1440 - AROUND, 1280, 2160)
    );
}

#[test]
fn without_a_window_the_screen_is_the_limit_and_a_small_sprite_is_all_kept() {
    let mut whole = element("");
    whole.window = None;
    assert_eq!(part_shown(&whole, STACKED, IVec2::ZERO), part(0, 0, 1280, 720 + AROUND));
    let small = Size::new(120, 140);
    assert_eq!(part_shown(&whole, small, IVec2::ZERO), Some(SpritePart::whole(small)));
    let wide = element("p1.window = -100,-100,5000,5000");
    assert_eq!(part_shown(&wide, small, IVec2::ZERO), Some(SpritePart::whole(small)));
}

#[test]
fn a_mirrored_portrait_keeps_what_shows_on_the_other_side_of_its_axis() {
    let mut mirrored = element("p1.offset = 1280,0\np1.facing = -1\np1.window = 980,0,1279,719");
    assert!(mirrored.flip.horizontal);
    // 300 columns from the axis, which is at the sprite's left edge, and the window's 719 rows.
    assert_eq!(
        part_shown(&mirrored, STACKED, IVec2::ZERO),
        part(0, 0, 300 + AROUND, 719 + AROUND)
    );
    // Its axis past the part: at the sprite's right edge, nothing left of the screen's edge shows
    // but what is around it.
    assert_eq!(
        part_shown(&mirrored, STACKED, IVec2::new(1280, 0)),
        part(1280 + 1 - AROUND, 0, 1280, 719 + AROUND)
    );
    mirrored.flip = Flip {
        horizontal: false,
        vertical: true,
    };
    mirrored.offset = Vec2::new(0.0, 720.0);
    mirrored.window = None;
    assert_eq!(
        part_shown(&mirrored, STACKED, IVec2::ZERO),
        part(0, 0, 1280, 720 + AROUND)
    );
}

#[test]
fn a_scale_is_followed_back_to_the_sprites_pixels() {
    let half = element("p1.scale = .5,.5\np1.window = 0,0,99,99");
    // The window ends at 99: 107 pixels of the output are 214 of the sprite's, and 2 more are kept.
    assert_eq!(part_shown(&half, STACKED, IVec2::ZERO), part(0, 0, 216, 216));
    // A motif of 320 by 240 on the same screen, cut at its bottom.
    let space = CoordinateSpace::fit_width(Size::new(320, 240), SCREEN.width);
    let mut element = element("");
    element.window = None;
    let size = Size::new(640, 480);
    assert_eq!(part_shown_in(space, &element, size, IVec2::ZERO), part(0, 0, 324, 184));
}

#[test]
fn a_portrait_that_shows_nothing_has_no_part() {
    for keys in [
        "p1.offset = 0,9999",
        "p1.offset = 0,9999\np1.scale = .7,.7",
        "p1.scale = 0,0",
        "p1.offset = 0,-3000",
        "p1.window = 1400,0,1500,700",
    ] {
        assert_eq!(part_shown(&element(keys), STACKED, IVec2::ZERO), None, "{keys}");
    }
}

#[test]
fn a_scale_that_samples_between_the_sprites_pixels_keeps_it_all() {
    for scale in [".7,.7", "1,.75", ".333,1"] {
        let element = element(&format!("p1.scale = {scale}\np1.window = 0,0,99,99"));
        assert_eq!(
            part_shown(&element, STACKED, IVec2::ZERO),
            Some(SpritePart::whole(STACKED)),
            "{scale}"
        );
    }
}

#[test]
fn a_turned_portrait_is_all_kept() {
    let mut turned = element("p1.window = 0,0,99,99");
    turned.angle = 10.0;
    assert_eq!(
        part_shown(&turned, STACKED, IVec2::ZERO),
        Some(SpritePart::whole(STACKED))
    );
    turned.angle = 0.0;
    turned.axis_angles = Vec2::new(0.0, 30.0);
    assert_eq!(
        part_shown(&turned, STACKED, IVec2::ZERO),
        Some(SpritePart::whole(STACKED))
    );
}
