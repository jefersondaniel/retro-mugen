//! The two ways an element's drawing area is written: `window` and
//! `maskwindow`.

use mugen_geometry::{Rectangle, Size, Vec2};
use mugen_text::value::parse_integer;
use mugen_text::{FromValue, ValueList};

/// `x1, y1, x2, y2`: two opposite corners in any order, in whole numbers: a written fraction is
/// cut, so `10.7` is 10, and an item with no number in it is 0. Absent unless all four items are
/// written. Follows Ikemen-GO, which reads both keys as whole numbers and only with four of them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct WindowCorners {
    top_left: Vec2,
    bottom_right: Vec2,
}

impl WindowCorners {
    /// `window`: measured from the top-left, with the far corner included.
    pub(crate) fn measured_from_top_left(self) -> Rectangle {
        let far_edge = self.bottom_right + Vec2::ONE;
        Rectangle::new(self.top_left.x, self.top_left.y, far_edge.x, far_edge.y)
    }

    /// `maskwindow`: `x` measured from the horizontal centre of the
    /// content, with the far corner excluded.
    pub(crate) fn measured_from_top_centre(self, local_size: Size) -> Rectangle {
        let centre = Vec2::new(local_size.width as f32 / 2.0, 0.0);
        let top_left = self.top_left + centre;
        let bottom_right = self.bottom_right + centre;
        Rectangle::new(top_left.x, top_left.y, bottom_right.x, bottom_right.y)
    }
}

impl FromValue for WindowCorners {
    fn from_value(value: &str) -> Option<Self> {
        let numbers = ValueList::new(value);
        let corner = Vec2::new(corner_number(&numbers, 0)?, corner_number(&numbers, 1)?);
        let opposite = Vec2::new(corner_number(&numbers, 2)?, corner_number(&numbers, 3)?);
        Some(Self {
            top_left: corner.min(opposite),
            bottom_right: corner.max(opposite),
        })
    }
}

/// One of a window's four numbers, absent when its item isn't written.
fn corner_number(numbers: &ValueList, index: usize) -> Option<f32> {
    let item = numbers.item(index)?;
    Some(parse_integer(item).unwrap_or(0) as f32)
}
