//! Axis-aligned rectangles, such as clipping windows.

use glam::Vec2;

/// An axis-aligned rectangle. `left` and `top` are inclusive, `right` and
/// `bottom` exclusive.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rectangle {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rectangle {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn from_position_and_size(position: Vec2, size: Vec2) -> Self {
        Self::new(position.x, position.y, position.x + size.x, position.y + size.y)
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    pub fn position(&self) -> Vec2 {
        Vec2::new(self.left, self.top)
    }

    pub fn size(&self) -> Vec2 {
        Vec2::new(self.width(), self.height())
    }

    pub fn translated(&self, offset: Vec2) -> Self {
        Self::new(
            self.left + offset.x,
            self.top + offset.y,
            self.right + offset.x,
            self.bottom + offset.y,
        )
    }

    pub fn scaled(&self, scale: Vec2) -> Self {
        Self::new(
            self.left * scale.x,
            self.top * scale.y,
            self.right * scale.x,
            self.bottom * scale.y,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangle_size_and_translation() {
        let rectangle = Rectangle::new(1.0, 2.0, 11.0, 7.0);
        assert_eq!(rectangle.size(), Vec2::new(10.0, 5.0));
        assert_eq!(
            rectangle.translated(Vec2::new(1.0, 1.0)),
            Rectangle::new(2.0, 3.0, 12.0, 8.0)
        );
    }
}
