//! [`BarElements`]: what a life or power bar is made of, and how much of it shows.

use mugen_animations::AnimationFile;
use mugen_elements::{ElementDefinition, ElementState};
use mugen_geometry::{IVec2, Vec2};
use mugen_text::{TextSection, ValueSource};

/// How many elements can go behind a bar: `bg0`, `bg1` and `bg2`.
pub const BACKGROUND_ELEMENT_COUNT: usize = 3;

/// What rounds a length or a place in output pixels to the nearest whole pixel, as Ikemen-GO
/// does: half a pixel is added and the rest cut toward zero.
const HALF_PIXEL: f32 = 0.5;

/// A horizontal stretch of the output a bar's element shows in, in output pixels.
/// `right` is excluded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BarSpan {
    pub left: i32,
    pub right: i32,
}

/// The parts of one bar, as `[Lifebar]` and `[Powerbar]` both write them.
#[derive(Clone, PartialEq, Debug)]
pub struct BarElements {
    /// `pos`, in motif pixels. Every element is drawn from it.
    pub position: IVec2,
    /// `range.x`: where the bar's empty and full ends are, from `position`.
    pub range: IVec2,
    pub backgrounds: [ElementDefinition; BACKGROUND_ELEMENT_COUNT],
    pub mid: ElementDefinition,
    pub front: ElementDefinition,
}

/// The animation state of a bar's elements.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct BarAnimations {
    pub(crate) backgrounds: [ElementState; BACKGROUND_ELEMENT_COUNT],
    pub(crate) mid: ElementState,
    pub(crate) front: ElementState,
}

/// A bar's range on the output. Each share of it is rounded to whole pixels once, from the
/// range's length before rounding, and placed from the end the bar is anchored at.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct BarPixels {
    /// The output pixel the bar is anchored at, rounded on its own: its first pixel when it fills
    /// right, or the pixel just past its last when it fills left.
    anchor: i32,
    /// How many output pixels the range covers, both its ends counted, not rounded.
    length: f32,
    /// Whether the bar fills from its right end toward its left.
    fills_left: bool,
}

impl BarElements {
    /// Reads the keys of `player`, such as `p1`.
    pub(crate) fn from_section(section: &TextSection, player: &str) -> Self {
        let element = |name: &str| ElementDefinition::from_section(section, &format!("{player}.{name}"));
        Self {
            position: section.get_or(&format!("{player}.pos"), IVec2::ZERO),
            range: section.get_or(&format!("{player}.range.x"), IVec2::ZERO),
            backgrounds: [element("bg0"), element("bg1"), element("bg2")],
            mid: element("mid"),
            front: element("front"),
        }
    }

    /// Where its elements are drawn from, in motif pixels.
    pub fn anchor(&self) -> Vec2 {
        self.position.as_vec2()
    }

    /// Every element of the bar, in drawing order.
    pub fn elements(&self) -> impl Iterator<Item = &ElementDefinition> {
        self.backgrounds.iter().chain([&self.mid, &self.front])
    }

    /// The bar's range at `scale` output pixels per motif pixel. Follows Ikemen-GO: the range
    /// counts both its ends; the bar is anchored at the end the first range value names, that
    /// end rounded to whole pixels on its own, and grows toward the second.
    pub(crate) fn pixels(&self, scale: f32) -> BarPixels {
        let first = self.position.x.saturating_add(self.range.x);
        let second = self.position.x.saturating_add(self.range.y);
        let fills_left = second < first;
        let (low, high) = if fills_left { (second, first) } else { (first, second) };
        // Both ends are in the bar: a range of 0 to 99 is 100 pixels long.
        let length = (i64::from(high) - i64::from(low) + 1) as f32 * scale;
        let anchor = if fills_left {
            // Past its high end, so that the last pixel filled is the one the range names.
            whole_pixels((i64::from(high) + 1) as f32 * scale)
        } else {
            whole_pixels(low as f32 * scale)
        };
        BarPixels {
            anchor,
            length,
            fills_left,
        }
    }
}

/// `pixels` rounded to whole pixels, as Ikemen-GO does.
fn whole_pixels(pixels: f32) -> i32 {
    (pixels + HALF_PIXEL) as i32
}

impl BarPixels {
    /// How many whole pixels `value` out of `maximum` covers: its share of the range's length
    /// before rounding, rounded once. Follows Ikemen-GO. A value below 0 covers none and one past
    /// `maximum` the whole bar; a `maximum` of 0 or less covers none.
    fn share(&self, value: i32, maximum: i32) -> i32 {
        if maximum <= 0 {
            return 0;
        }
        let fill = value.clamp(0, maximum) as f32 / maximum as f32;
        whole_pixels(self.length * fill)
    }

    /// The pixels of the bar between the shares of `from` and `to` out of `maximum`, from the end
    /// it is anchored at. Follows Ikemen-GO, which trims the mid by the front: each share is
    /// rounded on its own, and the pixels between them are the span. `None` when that is no
    /// pixel.
    pub(crate) fn span_between(&self, from: i32, to: i32, maximum: i32) -> Option<BarSpan> {
        let near = self.share(from, maximum);
        let far = self.share(to, maximum);
        if far <= near {
            return None;
        }
        Some(if self.fills_left {
            BarSpan {
                left: self.anchor.saturating_sub(far),
                right: self.anchor.saturating_sub(near),
            }
        } else {
            BarSpan {
                left: self.anchor.saturating_add(near),
                right: self.anchor.saturating_add(far),
            }
        })
    }
}

impl BarAnimations {
    /// One tick of the bar's element animations. Follows Ikemen-GO: they move on every tick the
    /// fight screen steps, whether or not `NoBarDisplay` hides it.
    pub(crate) fn step(&mut self, bar: &BarElements, animations: &AnimationFile) {
        for (element, state) in bar.backgrounds.iter().zip(&mut self.backgrounds) {
            element.step_animation(animations, state);
        }
        bar.mid.step_animation(animations, &mut self.mid);
        bar.front.step_animation(animations, &mut self.front);
    }
}

crate::digest_fields!(BarAnimations {
    backgrounds,
    mid,
    front
});
