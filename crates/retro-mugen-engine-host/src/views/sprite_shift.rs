//! Where a sprite's image goes, against where it is placed.
//!
//! A picture is drawn where it is placed, paletted or true-colour alike, with no shift of a
//! fraction of a pixel. Follows Ikemen-GO.
//!
//! Some pictures are drawn one unit of their screen further along, Ikemen-GO's phantom pixel.
//! Follows Ikemen-GO, which gives it to a fight screen's element, face or text flipped by its
//! `facing` or `vfacing`: it moves along each axis it is flipped on ([`flip_shift`]). A flip moves
//! nothing else: a motif screen's elements, a character's sprites, what it makes and a stage's
//! background are drawn where they are placed.

use mugen_geometry::Vec2;

/// How far a picture that takes the phantom pixel moves, right or down, in units of the screen
/// it is laid out on: a fight screen's picture along each axis it is flipped on. Follows
/// Ikemen-GO: one unit of the screen.
const PHANTOM_PIXEL: f32 = 1.0;

/// What a flip moves a fight screen's element, face or text by, in units of the screen it is laid
/// out on: a [`PHANTOM_PIXEL`] along each axis its `facing` or `vfacing` flips it on. A flipped
/// line of text moves by it once. Multiply by the screen's output pixels to its unit to place it.
/// Nothing on a motif screen moves for a flip.
pub(crate) fn flip_shift(flip_h: bool, flip_v: bool) -> Vec2 {
    let along = |flipped: bool| if flipped { PHANTOM_PIXEL } else { 0.0 };
    Vec2::new(along(flip_h), along(flip_v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_flipped_axis_moves_by_one_unit_of_its_screen() {
        assert_eq!(flip_shift(false, false), Vec2::ZERO);
        assert_eq!(flip_shift(true, false), Vec2::new(1.0, 0.0));
        assert_eq!(flip_shift(false, true), Vec2::new(0.0, 1.0));
        assert_eq!(flip_shift(true, true), Vec2::ONE);
    }

    #[test]
    fn a_screen_drawn_larger_moves_a_flipped_picture_by_its_own_unit() {
        let unit = 3.0;
        assert_eq!(flip_shift(true, false) * unit, Vec2::new(3.0, 0.0));
        assert_eq!(flip_shift(true, true) * unit, Vec2::splat(3.0));
    }
}
