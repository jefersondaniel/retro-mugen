//! [`BackgroundZoom`]: how a stage's camera zooms its background.

use mugen_geometry::{Rectangle, Vec2};

use crate::{BackgroundElement, ElementLook};

/// The least a window is scaled by: a window that would shrink past nothing is nothing, never
/// turned over. Follows Ikemen-GO.
const LEAST_WINDOW_SCALE: f32 = 0.0;
/// The least of a `zoomdelta` a window follows: one below it follows none of the zoom. Follows
/// Ikemen-GO.
const LEAST_WINDOW_ZOOM_DELTA: f32 = 0.0;

/// How far the camera zooms a background, in the background's coordinates. Each element
/// follows the zoom as far as its `zoomdelta` says: it is scaled about `centre`, and its window
/// with it ([`BackgroundZoom::window`]). A stage's background is zoomed about the middle of the
/// screen across and the floor down. Everything is worked out in single precision, without
/// rounding. Follows Ikemen-GO.
///
/// A character's close-up (`Zoom`) zooms the background as the camera's zoom does. Where the
/// close-up looks is where the camera looks, so the elements and their windows follow it by
/// their `delta` and `windowdelta`, as they follow any move of the camera, and not here.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BackgroundZoom {
    /// The camera's zoom: what an element with a `zoomdelta` of 1 is scaled by.
    pub scale: f32,
    pub centre: Vec2,
}

impl BackgroundZoom {
    /// No zoom: every element is where it is, at its own size.
    pub const NONE: Self = Self {
        scale: 1.0,
        centre: Vec2::ZERO,
    };

    /// Whether it changes nothing.
    pub fn is_none(&self) -> bool {
        self.scale == 1.0
    }

    /// What `element` is scaled by: none of the zoom with a `zoomdelta` of 0, all of it with 1,
    /// and in between in proportion.
    pub fn scale_of(&self, element: &BackgroundElement) -> f32 {
        1.0 + (self.scale - 1.0) * element.zoom_delta
    }

    /// What `element`'s window is scaled by: as [`scale_of`](Self::scale_of), with a negative
    /// `zoomdelta` read as 0 and a scale below nothing as nothing. Follows Ikemen-GO.
    fn window_scale_of(&self, element: &BackgroundElement) -> f32 {
        let zoom_delta = element.zoom_delta.max(LEAST_WINDOW_ZOOM_DELTA);
        (1.0 + (self.scale - 1.0) * zoom_delta).max(LEAST_WINDOW_SCALE)
    }

    /// Where `position` goes for an element scaled by `scale`: as far from `centre` times
    /// `scale`.
    fn place(&self, position: Vec2, scale: f32) -> Vec2 {
        self.centre + (position - self.centre) * scale
    }

    /// `element`'s window, already moved by the camera, under the zoom: scaled about `centre` by
    /// [`window_scale_of`](Self::window_scale_of), so it grows or shrinks with its element on
    /// both axes as far as its `zoomdelta` says, and is never turned over. A window that follows
    /// none of the zoom stays where it is. Follows Ikemen-GO, which scales a window by the
    /// element's `zoomdelta` and places it from the screen's middle across and the floor down,
    /// as it places the element.
    pub fn window(&self, element: &BackgroundElement, window: Rectangle) -> Rectangle {
        if self.is_none() {
            return window;
        }
        let scale = self.window_scale_of(element);
        let top_left = self.place(Vec2::new(window.left, window.top), scale);
        let bottom_right = self.place(Vec2::new(window.right, window.bottom), scale);
        Rectangle::new(top_left.x, top_left.y, bottom_right.x, bottom_right.y)
    }
}

impl ElementLook {
    /// The look of `element` once `zoom` scales it: placed further from the zoom's centre and
    /// drawn larger, or nearer and smaller. With no zoom it is the same look.
    pub fn zoomed(self, element: &BackgroundElement, zoom: &BackgroundZoom) -> Self {
        if zoom.is_none() {
            return self;
        }
        let scale = zoom.scale_of(element);
        let mut look = self;
        look.placement.position = zoom.place(self.placement.position, scale);
        look.placement.element_scale *= scale;
        look.picture.scale *= scale;
        look
    }
}
