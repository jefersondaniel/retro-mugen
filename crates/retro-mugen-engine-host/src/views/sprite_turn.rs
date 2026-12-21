//! [`turn_radians`]: which way a sprite turns by its angle.

/// The engine's rotation, in radians, for a sprite turned by `degrees`: a positive angle turns
/// counter-clockwise on the game's screen, whose y goes down, where the engine
/// turns a positive rotation clockwise. Frames' angles, explods', `AngleDraw`'s and screen
/// elements' all turn this way.
pub(crate) fn turn_radians(degrees: f32) -> f32 {
    -degrees.to_radians()
}

#[cfg(test)]
mod tests {
    use engine::prelude::*;

    use super::*;

    #[test]
    fn a_positive_angle_turns_counter_clockwise_on_a_screen_whose_y_goes_down() {
        // A quarter turn counter-clockwise takes what points right to point up: y less.
        let right = Transform2D::rotation(turn_radians(90.0)).transform_point(Vec2::new(1.0, 0.0));
        assert!(right.x.abs() < 1e-6 && (right.y + 1.0).abs() < 1e-6, "{right:?}");
    }
}
