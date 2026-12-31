//! [`turned_corners`]: a sprite placed corner by corner, for what a sprite item can't draw: turned
//! in depth (`xangle` and `yangle`) and seen in perspective or straight on, or leaned and
//! flattened after its turn, as a shadow is.
//!
//! The sprite is placed flat first, then each corner is turned in depth about where the sprite's
//! axis lands. What comes too near the eye, or goes too far from it, is cut off, and what remains
//! is seen from an eye in front of the screen. The engine draws the result as a mesh, each
//! corner with a weight `w` for its depth, so its texture is mapped in perspective.

use engine::prelude::*;
use mugen_fight::SpritePlacement;

use crate::images::SpriteTexture;
use crate::views::sprite_turn::turn_radians;

/// How far the eye is in front of the screen, in pixels of the game's screen. Follows Ikemen-GO's
/// focal length for what turns in depth, 2048.
pub(crate) const EYE_DISTANCE: f32 = 2048.0;
/// How near the eye a turned sprite is still drawn, as a share of the eye's distance from the
/// screen: Ikemen-GO's near plane, one pixel from an eye 2048 away.
const NEAREST_SHARE: f32 = 1.0 / EYE_DISTANCE;
/// How far from the eye a turned sprite is still drawn, as a share of the eye's distance from the
/// screen: Ikemen-GO's far plane, 65535 pixels from an eye 2048 away.
const FARTHEST_SHARE: f32 = 65535.0 / EYE_DISTANCE;
/// A sprite's corners in order around it, as shares of its size: also where they are on its
/// texture.
const SPRITE_CORNERS: [Vec2; 4] = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
/// The fewest corners that cover anything.
const FEWEST_DRAWN_CORNERS: usize = 3;
/// How many corners a turned sprite's mesh has: its four, and one more for each of the two
/// planes that can cut it.
pub(crate) const TURNED_VERTEX_COUNT: usize = 6;
/// A turned sprite's triangles, a fan over its corners in order around it. A sprite with fewer
/// corners repeats its last, so the triangles it doesn't need are empty.
pub(crate) const TURNED_TRIANGLES: [u32; 12] = [0, 1, 2, 0, 2, 3, 0, 3, 4, 0, 4, 5];

/// Where a turned sprite is seen from: the middle of the screen, in the layer's pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Perspective {
    pub(crate) centre: Vec2,
    pub(crate) eye_distance: f32,
}

/// A corner of a turned sprite before it is seen: from where its axis lands, in pixels, with
/// how far it comes towards the eye, and where it is on the texture.
#[derive(Clone, Copy, Default)]
struct TurnedCorner {
    offset: Vec2,
    depth: f32,
    uv: Vec2,
}

impl TurnedCorner {
    /// The point `share` of the way from `self` to `other`.
    fn towards(self, other: Self, share: f32) -> Self {
        Self {
            offset: self.offset.lerp(other.offset, share),
            depth: self.depth + (other.depth - self.depth) * share,
            uv: self.uv.lerp(other.uv, share),
        }
    }
}

/// Corners of a polygon, as many as a turned sprite can have.
#[derive(Clone, Copy, Default)]
struct TurnedPolygon {
    corners: [TurnedCorner; TURNED_VERTEX_COUNT],
    count: usize,
}

impl TurnedPolygon {
    fn push(&mut self, corner: TurnedCorner) {
        self.corners[self.count] = corner;
        self.count += 1;
    }

    /// What of it lies on the kept side of the plane at `depth`: nearer the screen than it when
    /// `keeps_nearer` says so, farther otherwise.
    fn cut(&self, depth: f32, keeps_nearer: bool) -> Self {
        let kept = |corner: &TurnedCorner| corner.depth == depth || (corner.depth < depth) == keeps_nearer;
        let mut cut = Self::default();
        for index in 0..self.count {
            let corner = self.corners[index];
            let next = self.corners[(index + 1) % self.count];
            if kept(&corner) {
                cut.push(corner);
            }
            if kept(&corner) != kept(&next) {
                cut.push(corner.towards(next, (depth - corner.depth) / (next.depth - corner.depth)));
            }
        }
        cut
    }
}

/// The corners of a sprite of `size` pixels drawn by `flat` (a sprite item's transform), turned
/// by `depth_angles` about `pivot`, where its axis lands, then scaled about it by
/// `scale_after_turn`, cut where drawing stops, and seen in `perspective`, or straight on
/// without one. In order around it, with their `uv`s; a sprite with fewer than
/// [`TURNED_VERTEX_COUNT`] corners repeats its last. `None` when nothing of it is drawn.
pub(crate) fn turned_corners(
    flat: Transform2D,
    size: Vec2,
    pivot: Vec2,
    depth_angles: Vec2,
    scale_after_turn: Vec2,
    perspective: Option<Perspective>,
) -> Option<[MeshVertex; TURNED_VERTEX_COUNT]> {
    let turn = DepthTurn::new(depth_angles);
    let mut polygon = TurnedPolygon::default();
    for share in SPRITE_CORNERS {
        let (offset, depth) = turn.apply(flat.transform_point(share * size) - pivot);
        polygon.push(TurnedCorner {
            offset: offset * scale_after_turn,
            depth,
            uv: share,
        });
    }
    let seen = |corner: &TurnedCorner| match perspective {
        Some(perspective) => perspective.see(pivot + corner.offset, corner.depth, corner.uv),
        None => MeshVertex::new(pivot + corner.offset, corner.uv, Color::WHITE),
    };
    if let Some(perspective) = perspective {
        let eye = perspective.eye_distance;
        polygon = polygon
            .cut(eye * (1.0 - NEAREST_SHARE), true)
            .cut(eye * (1.0 - FARTHEST_SHARE), false);
    }
    if polygon.count < FEWEST_DRAWN_CORNERS {
        return None;
    }
    let last = polygon.count - 1;
    Some(std::array::from_fn(|index| seen(&polygon.corners[index.min(last)])))
}

/// A turn in depth, as Ikemen-GO turns what has an `xangle` and a `yangle`: about the upright
/// axis by `yangle`, which takes a positive angle's right side away from the eye, then about the
/// horizontal one by `xangle`, which brings a positive angle's lower side towards it.
struct DepthTurn {
    upright: (f32, f32),
    horizontal: (f32, f32),
}

impl DepthTurn {
    fn new(depth_angles: Vec2) -> Self {
        Self {
            upright: depth_angles.y.to_radians().sin_cos(),
            horizontal: depth_angles.x.to_radians().sin_cos(),
        }
    }

    /// Where a point `offset` from the pivot on the screen goes, and how far towards the eye.
    fn apply(&self, offset: Vec2) -> (Vec2, f32) {
        let (upright_sin, upright_cos) = self.upright;
        let (horizontal_sin, horizontal_cos) = self.horizontal;
        let across = offset.x * upright_cos;
        let depth = -offset.x * upright_sin;
        let down = offset.y * horizontal_cos - depth * horizontal_sin;
        let depth = offset.y * horizontal_sin + depth * horizontal_cos;
        (Vec2::new(across, down), depth)
    }
}

impl Perspective {
    /// The vertex of a point at `position` on the screen, `depth` pixels towards the eye: moved
    /// away from the centre as it comes nearer, weighted by how far it is from the eye against
    /// the screen.
    fn see(&self, position: Vec2, depth: f32, uv: Vec2) -> MeshVertex {
        let weight = (self.eye_distance - depth) / self.eye_distance;
        let position = self.centre + (position - self.centre) / weight;
        MeshVertex {
            w: weight,
            ..MeshVertex::new(position, uv, Color::WHITE)
        }
    }
}

/// The corners of `texture` placed by `placement`, as [`turned_corners`] gives them.
///
/// It turns about where it is placed: a flip moves no character's sprite, and a screen's picture
/// that one moves has its
/// [`flip_shift`](crate::views::sprite_shift::flip_shift) in `placement`'s position already.
pub(crate) fn placed_turned_corners(
    placement: &SpritePlacement,
    texture: &SpriteTexture,
    perspective: Option<Perspective>,
) -> Option<[MeshVertex; TURNED_VERTEX_COUNT]> {
    let flip = placement.flip;
    let sign = |flipped: bool| if flipped { -1.0 } else { 1.0 };
    let pivot = placement.position;
    // As a sprite item is drawn, with its shear between its turn and its scale.
    let flat = Transform2D::translation(pivot)
        * Transform2D::rotation(turn_radians(placement.angle))
        * Transform2D::skew(Vec2::new(placement.shear, 0.0))
        * Transform2D::scale(placement.scale * Vec2::new(sign(flip.horizontal), sign(flip.vertical)))
        * Transform2D::translation(-texture.origin());
    turned_corners(
        flat,
        texture.drawn_size(),
        pivot,
        placement.depth_angles,
        placement.scale_after_turn,
        perspective,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An eye 100 pixels in front of the origin.
    const PERSPECTIVE: Perspective = Perspective {
        centre: Vec2::ZERO,
        eye_distance: 100.0,
    };
    /// Corners this close are the same: turning goes through sines and cosines.
    const CLOSE: f32 = 0.001;

    /// The corners of a sprite of `size` with its axis at `axis`, its axis at the origin, turned
    /// by `depth_angles`.
    fn turned(size: Vec2, axis: Vec2, depth_angles: Vec2) -> Option<[MeshVertex; TURNED_VERTEX_COUNT]> {
        turned_corners(
            Transform2D::translation(-axis),
            size,
            Vec2::ZERO,
            depth_angles,
            Vec2::ONE,
            Some(PERSPECTIVE),
        )
    }

    fn middle_axis(size: Vec2) -> Vec2 {
        size / 2.0
    }

    #[test]
    fn a_sprite_turned_by_nothing_lands_where_its_flat_corners_do() {
        let flat = Transform2D::translation(Vec2::new(30.0, 40.0)) * Transform2D::scale(Vec2::new(2.0, 3.0));
        let size = Vec2::new(8.0, 4.0);
        let corners = turned_corners(
            flat,
            size,
            Vec2::new(30.0, 40.0),
            Vec2::ZERO,
            Vec2::ONE,
            Some(PERSPECTIVE),
        )
        .unwrap();
        for (corner, share) in corners.iter().zip(SPRITE_CORNERS) {
            assert_eq!(corner.position, flat.transform_point(share * size));
            assert_eq!((corner.uv, corner.w), (share, 1.0));
        }
        assert_eq!(
            corners[4].position, corners[3].position,
            "a quad repeats its last corner"
        );
    }

    #[test]
    fn a_turn_about_the_upright_axis_takes_its_right_side_away_and_brings_its_left_near() {
        let size = Vec2::new(20.0, 10.0);
        let corners = turned(size, middle_axis(size), Vec2::new(0.0, 60.0)).unwrap();
        let [top_left, top_right, bottom_right, bottom_left] = [corners[0], corners[1], corners[2], corners[3]];
        assert!(top_right.w > 1.0 && bottom_right.w > 1.0, "{corners:?}");
        assert!(top_left.w < 1.0 && bottom_left.w < 1.0, "{corners:?}");
        // The near side is drawn taller than the far one, both narrower than flat.
        assert!(bottom_left.position.y - top_left.position.y > bottom_right.position.y - top_right.position.y);
        assert!(top_right.position.x < size.x / 2.0 && top_left.position.x > -size.x / 2.0);
    }

    #[test]
    fn a_turn_about_the_horizontal_axis_brings_its_lower_side_near() {
        let size = Vec2::new(20.0, 10.0);
        let corners = turned(size, middle_axis(size), Vec2::new(60.0, 0.0)).unwrap();
        let [top_left, top_right, bottom_right, bottom_left] = [corners[0], corners[1], corners[2], corners[3]];
        assert!(bottom_left.w < 1.0 && bottom_right.w < 1.0, "{corners:?}");
        assert!(top_left.w > 1.0 && top_right.w > 1.0, "{corners:?}");
        assert!(bottom_right.position.x - bottom_left.position.x > top_right.position.x - top_left.position.x);
    }

    #[test]
    fn what_crosses_the_near_limit_is_cut_there() {
        let size = Vec2::new(400.0, 10.0);
        let corners = turned(size, middle_axis(size), Vec2::new(0.0, 60.0)).unwrap();
        let nearest = corners.iter().map(|corner| corner.w).fold(f32::INFINITY, f32::min);
        assert!((nearest - NEAREST_SHARE).abs() < CLOSE, "{corners:?}");
        // Cut on both edges, a quad keeps four corners.
        assert_eq!(corners[4].position, corners[3].position);
    }

    #[test]
    fn what_crosses_the_far_limit_is_cut_there() {
        let size = Vec2::new(8000.0, 10.0);
        let corners = turned(size, middle_axis(size), Vec2::new(0.0, 60.0)).unwrap();
        let farthest = corners.iter().map(|corner| corner.w).fold(f32::NEG_INFINITY, f32::max);
        assert!((farthest - FARTHEST_SHARE).abs() < CLOSE, "{corners:?}");
    }

    #[test]
    fn an_edge_on_sprite_in_front_of_the_eye_has_no_width() {
        let size = Vec2::new(20.0, 10.0);
        let corners = turned(size, middle_axis(size), Vec2::new(0.0, 90.0)).expect("still drawn");
        assert!(
            corners.iter().all(|corner| corner.position.x.abs() < CLOSE),
            "{corners:?}"
        );
    }

    #[test]
    fn a_sprite_wholly_too_near_is_not_drawn() {
        // Its axis far to its left, so a quarter turn brings all of it past the eye.
        assert!(turned(Vec2::new(10.0, 10.0), Vec2::new(-500.0, 5.0), Vec2::new(0.0, -90.0)).is_none());
    }

    #[test]
    fn seen_straight_on_a_turned_sprite_is_only_narrower() {
        let size = Vec2::new(20.0, 10.0);
        let corners = turned_corners(
            Transform2D::translation(-middle_axis(size)),
            size,
            Vec2::ZERO,
            Vec2::new(0.0, 60.0),
            Vec2::ONE,
            None,
        )
        .unwrap();
        assert!(corners.iter().all(|corner| corner.w == 1.0));
        assert!((corners[1].position.x - size.x / 4.0).abs() < CLOSE, "{corners:?}");
        assert_eq!(corners[1].position.y, -size.y / 2.0);
    }

    #[test]
    fn a_turned_shape_is_scaled_about_its_axis_once_turned() {
        let size = Vec2::new(20.0, 10.0);
        let corners = turned_corners(
            Transform2D::translation(-middle_axis(size)),
            size,
            Vec2::ZERO,
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, -0.5),
            None,
        )
        .unwrap();
        assert_eq!(corners[0].position, Vec2::new(-10.0, 2.5), "mirrored and flattened");
    }
}
