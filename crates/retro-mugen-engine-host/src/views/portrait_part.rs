//! [`visible_part`]: the part of a character's sprite a portrait element can show, so that its
//! image needn't hold the rest.
//!
//! A community motif may stack a portrait for each screen in one picture, and show each through a
//! window: the whole is several times what any place shows.

use mugen_elements::ElementDefinition;
use mugen_geometry::{CoordinateSpace, IVec2, Rectangle, Size, Vec2};
use mugen_screens::{CharacterReference, LargePortraitPlace, LargePortraitPlaces, SelectData};
use mugen_sprites::{Sprite, SpritePart};
use retro_mugen_game::{output_size, MotifResources};

use crate::images::PortraitPart;
use crate::views::face_view::portrait_placement;
use crate::views::portrait_item::PortraitPlacement;

/// How far past its window and past the screen a portrait is kept, in output pixels. A window is
/// widened to whole pixels of the output, then to whole pixels of the display, which on a small
/// display are each several of the output's: this is enough down to a seventh of its size.
const KEPT_PAST_THE_WINDOW: f32 = 8.0;
/// How many of the sprite's pixels are kept past those: a pixel sampled linearly blends with the
/// one beside it, and one more for the rounding on the way back from the output.
const KEPT_PAST_THE_SAMPLE: f32 = 2.0;

/// The part of `sprite`, of `character`, each place that shows it can show: the places of
/// `arrived`, which show the same sprite, and any other the motif names it for.
pub(crate) fn large_portrait_parts(
    resources: &MotifResources,
    data: &SelectData,
    character: CharacterReference,
    arrived: LargePortraitPlaces,
    sprite: &Sprite,
) -> Vec<PortraitPart> {
    let motif = &resources.motif;
    let named = arrived.iter().find_map(|place| motif.portrait_sprites.large_in(place));
    let Some(named) = named else {
        return Vec::new();
    };
    let places = motif.portrait_sprites.places_showing(named);
    let part = |place: LargePortraitPlace| {
        let element = match place {
            LargePortraitPlace::Face(player) => &motif.select.players[player].face,
            LargePortraitPlace::Versus(side) => &motif.versus.players[side].portrait,
        };
        PortraitPart {
            place,
            part: element_part(resources, data, character, element, sprite),
        }
    };
    places.iter().map(part).collect()
}

/// The part of `sprite`, of `character`, the victory screen can show.
pub(crate) fn victory_portrait_part(
    resources: &MotifResources,
    data: &SelectData,
    character: CharacterReference,
    sprite: &Sprite,
) -> Option<SpritePart> {
    let element = resources.motif.victory.portrait.as_ref()?;
    element_part(resources, data, character, element, sprite)
}

fn element_part(
    resources: &MotifResources,
    data: &SelectData,
    character: CharacterReference,
    element: &ElementDefinition,
    sprite: &Sprite,
) -> Option<SpritePart> {
    let space: CoordinateSpace = resources.space;
    let motif_width = resources.motif.local_size.width;
    let placement = portrait_placement(space, element, Vec2::ZERO, data, character, motif_width);
    visible_part(element, &placement, output_size(&space), sprite.size, sprite.axis)
}

/// The part of a sprite of `size` with its axis at `axis` that `element` can show, placed by
/// `placement` on a screen of `screen` output pixels, and a little around it. `None` when none of
/// it shows. The size of the display never changes what the output's pixels are, so it holds for
/// as long as the motif does.
///
/// One that is turned is all kept. So is one at a scale [`samples_alike`] doesn't have, where an
/// image that starts elsewhere would change some of its colours by a step.
fn visible_part(
    element: &ElementDefinition,
    placement: &PortraitPlacement,
    screen: Size,
    size: Size,
    axis: IVec2,
) -> Option<SpritePart> {
    let scale = placement.scale;
    if scale.x == 0.0 || scale.y == 0.0 {
        return None;
    }
    let turned = element.angle != 0.0 || element.axis_angles != Vec2::ZERO;
    let followed = placement.position.is_finite() && scale.is_finite() && scale.cmpgt(Vec2::ZERO).all();
    if turned || !followed {
        return Some(SpritePart::whole(size));
    }
    let screen = Rectangle::from_position_and_size(Vec2::ZERO, screen.as_vec2());
    let (mut first, mut last) = (screen.position(), screen.position() + screen.size());
    if let Some(window) = element.window.and_then(|window| window.in_output(&placement.space)) {
        if window.width() <= 0.0 || window.height() <= 0.0 {
            return None;
        }
        first = first.max(window.position());
        last = last.min(window.position() + window.size());
        if first.cmpge(last).any() {
            return None;
        }
    }
    let first = first - Vec2::splat(KEPT_PAST_THE_WINDOW);
    let last = last + Vec2::splat(KEPT_PAST_THE_WINDOW);
    // From the output to the sprite: from its axis, the other way where it is mirrored.
    let mirrored = |flipped: bool| if flipped { -1.0 } else { 1.0 };
    let direction = Vec2::new(mirrored(element.flip.horizontal), mirrored(element.flip.vertical));
    let in_sprite = |output: Vec2| axis.as_vec2() + (output - placement.position) / scale * direction;
    let (one, other) = (in_sprite(first), in_sprite(last));
    let around = Vec2::splat(KEPT_PAST_THE_SAMPLE);
    let first = (one.min(other) - around).floor().max(Vec2::ZERO);
    let last = (one.max(other) + around).ceil().min(size.as_vec2());
    if first.cmpge(last).any() {
        return None;
    }
    if !scale.to_array().into_iter().all(samples_alike) {
        return Some(SpritePart::whole(size));
    }
    let part = (last - first).as_uvec2();
    Some(SpritePart {
        corner: first.as_ivec2(),
        size: Size::new(part.x, part.y),
    })
}

/// Whether a part drawn at `scale` output pixels per sprite pixel samples it at the very places the
/// whole would: at powers of two, such as 1 and a half, each falls on a pixel's centre or a simple
/// fraction of the way to the next. At any other scale, such as 0.7, a GPU rounds what it blends
/// from where in the image it is, so a shorter image gives some pixels a colour one step away.
fn samples_alike(scale: f32) -> bool {
    const FRACTION: u32 = (1 << (f32::MANTISSA_DIGITS - 1)) - 1;
    scale.is_normal() && scale.to_bits() & FRACTION == 0
}

#[cfg(test)]
#[path = "portrait_part_tests.rs"]
mod portrait_part_tests;
