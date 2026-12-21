//! [`ElementWindow`]: where an element may be drawn.

use mugen_geometry::{CoordinateSpace, Rectangle, Vec2};
use mugen_text::ValueList;

/// The value an edge `window` doesn't give takes.
const MISSING_EDGE: i32 = 0;
/// How many edges `window` gives: `x1, y1, x2, y2`.
const EDGE_COUNT: usize = 4;
/// What is added to a window's scaled width and height before they are cut to whole output
/// pixels, so they are rounded to the nearest.
const HALF_PIXEL: f32 = 0.5;

/// `window = x1, y1, x2, y2`: two corners in motif pixels, as written, in either order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ElementWindow {
    pub first_corner: WindowCorner,
    pub second_corner: WindowCorner,
}

/// A corner of an [`ElementWindow`], in whole motif pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WindowCorner {
    pub x: i32,
    pub y: i32,
}

impl ElementWindow {
    /// Reads `x1, y1, x2, y2`. `None` for no window. Follows Ikemen-GO: an edge the value doesn't
    /// give is 0, and a window whose four edges are 0 is none, so the element may be drawn
    /// anywhere.
    pub(crate) fn read(list: &ValueList) -> Option<Self> {
        let [x1, y1, x2, y2]: [i32; EDGE_COUNT] =
            std::array::from_fn(|index| list.integer(index).unwrap_or(MISSING_EDGE));
        if [x1, y1, x2, y2] == [MISSING_EDGE; EDGE_COUNT] {
            return None;
        }
        Some(Self {
            first_corner: WindowCorner { x: x1, y: y1 },
            second_corner: WindowCorner { x: x2, y: y2 },
        })
    }

    /// The window in motif pixels, its edges in order.
    pub fn rectangle(&self) -> Rectangle {
        let [first, second] = [self.first_corner, self.second_corner].map(|corner| corner.as_vec2());
        Rectangle::new(
            first.x.min(second.x),
            first.y.min(second.y),
            first.x.max(second.x),
            first.y.max(second.y),
        )
    }

    /// The window in `space`'s output pixels. `None` for no window, which a window read never is.
    /// Follows Ikemen-GO: with its corners in order, its top-left corner is placed in output
    /// pixels and cut toward zero to a whole one, and its width and height are scaled and rounded
    /// to whole output pixels; its right and bottom edges are where they end.
    pub fn in_output(&self, space: &CoordinateSpace) -> Option<Rectangle> {
        let window = self.rectangle();
        let top_left = space.to_output(window.position()).trunc();
        let size = (window.size() * space.scale_per_axis() + Vec2::splat(HALF_PIXEL)).trunc();
        Some(Rectangle::from_position_and_size(top_left, size))
    }
}

impl WindowCorner {
    fn as_vec2(self) -> Vec2 {
        Vec2::new(self.x as f32, self.y as f32)
    }
}

#[cfg(test)]
mod tests {
    use mugen_geometry::Size;

    use super::*;

    fn window(x1: i32, y1: i32, x2: i32, y2: i32) -> ElementWindow {
        ElementWindow {
            first_corner: WindowCorner { x: x1, y: y1 },
            second_corner: WindowCorner { x: x2, y: y2 },
        }
    }

    fn read(value: &str) -> Option<ElementWindow> {
        ElementWindow::read(&ValueList::new(value))
    }

    #[test]
    fn a_window_of_four_zeros_is_no_window() {
        assert_eq!(read("0,0,0,0"), None);
        assert_eq!(read(""), None, "nothing given: all zeros");
        assert_eq!(read("0"), None);
        assert_eq!(read("10,20"), Some(window(10, 20, 0, 0)), "missing edges are 0");
        assert_eq!(read("5,5,5,5"), Some(window(5, 5, 5, 5)), "an empty window is one");
        assert_eq!(read("0,0,0,-1"), Some(window(0, 0, 0, -1)));
    }

    #[test]
    fn keeps_its_scaled_size_from_its_corner() {
        let at = |scale: f32| CoordinateSpace {
            local: Size::new(320, 240),
            scale,
            vertical_scale: CoordinateSpace::UNIFORM,
            offset: Vec2::new(10.0, 0.0),
        };
        let corners = window(19, 30, 140, 171);
        assert_eq!(
            corners.in_output(&at(1.0)),
            Some(Rectangle::new(29.0, 30.0, 150.0, 171.0)),
            "as written at scale 1"
        );
        assert_eq!(
            corners.in_output(&at(2.0)),
            Some(Rectangle::new(48.0, 60.0, 290.0, 342.0))
        );
        // 19 × 0.75 + 10 is 24.25, cut to 24; the width of 121 is 90.75, rounded to 91.
        assert_eq!(
            corners.in_output(&at(0.75)),
            Some(Rectangle::new(24.0, 22.0, 115.0, 128.0))
        );
    }

    #[test]
    fn corners_in_either_order_are_put_in_order_first() {
        let space = CoordinateSpace {
            local: Size::new(320, 240),
            scale: 1.5,
            vertical_scale: CoordinateSpace::UNIFORM,
            offset: Vec2::ZERO,
        };
        let written = window(140, 171, 19, 30);
        assert_eq!(written.rectangle(), Rectangle::new(19.0, 30.0, 140.0, 171.0));
        assert_eq!(written.in_output(&space), window(19, 30, 140, 171).in_output(&space));
        assert_eq!(written.in_output(&space), window(19, 171, 140, 30).in_output(&space));
    }

    #[test]
    fn a_corner_left_of_the_output_is_cut_toward_zero() {
        let space = CoordinateSpace {
            local: Size::new(320, 240),
            scale: 0.5,
            vertical_scale: CoordinateSpace::UNIFORM,
            offset: Vec2::new(-10.0, 0.0),
        };
        // -10 + 5 × 0.5 is -7.5, cut toward zero to -7; the width of 10 is 5.
        assert_eq!(
            window(5, 3, 15, 13).in_output(&space),
            Some(Rectangle::new(-7.0, 1.0, -2.0, 6.0))
        );
    }
}
