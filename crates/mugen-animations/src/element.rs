//! [`AnimationElement`]: one line of an action, a sprite shown for some
//! ticks, with what it carries (boxes, interpolation).

use mugen_geometry::Vec2;
use mugen_sprites::{Blending, SpriteId};

use crate::animation::NEVER_ENDS;
use crate::{CollisionBox, Flip};

/// How long an element is shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ElementDuration {
    Ticks(u32),
    /// A negative time. The animation stays on its last element when that one's time is `-1`. Any
    /// other element with a negative time is passed over, unless no element of the action has a
    /// time above 0.
    Forever,
}

impl ElementDuration {
    pub fn from_ticks(ticks: i32) -> Self {
        u32::try_from(ticks).map_or(Self::Forever, Self::Ticks)
    }
}

/// Which properties change smoothly from the previous element into this
/// one (the `Interpolate` lines).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Interpolation {
    pub offset: bool,
    pub blending: bool,
    pub scale: bool,
    pub angle: bool,
}

impl Interpolation {
    /// Adds the property named on an `Interpolate <property>` line.
    /// Unknown names are ignored.
    pub fn include(&mut self, property: &str) {
        let flag = match property.to_ascii_lowercase().as_str() {
            "offset" => &mut self.offset,
            "blend" => &mut self.blending,
            "scale" => &mut self.scale,
            "angle" => &mut self.angle,
            _ => return,
        };
        *flag = true;
    }
}

/// One line of an action: a sprite shown for some ticks.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AnimationElement {
    pub sprite: SpriteId,
    pub offset: Vec2,
    pub duration: ElementDuration,
    pub flip: Flip,
    pub blending: Blending,
    pub scale: Vec2,
    /// Degrees, around the sprite's axis.
    pub angle: f32,
    /// `Clsn1` boxes.
    pub attack_boxes: Vec<CollisionBox>,
    /// `Clsn2` boxes.
    pub hurt_boxes: Vec<CollisionBox>,
    pub interpolation: Interpolation,
    /// The time as written, any negative one included, which playing the action reads.
    pub(crate) written_time: i32,
    /// Where this element starts, in ticks from the action's start: the written times of the
    /// elements before it added, a time below 0 counting as 0, so no element starts before the
    /// one ahead of it. `AnimElemTime` counts from here, and `ChangeAnim` with an `elem` starts
    /// here. Follows Ikemen-GO.
    pub(crate) start_time: i32,
}

impl AnimationElement {
    /// A sprite shown forever, as it is, from the action's start.
    pub fn still(sprite: SpriteId) -> Self {
        Self {
            sprite,
            offset: Vec2::ZERO,
            duration: ElementDuration::Forever,
            flip: Flip::default(),
            blending: Blending::None,
            scale: Vec2::ONE,
            angle: 0.0,
            attack_boxes: Vec::new(),
            hurt_boxes: Vec::new(),
            interpolation: Interpolation::default(),
            written_time: NEVER_ENDS,
            start_time: 0,
        }
    }
}
