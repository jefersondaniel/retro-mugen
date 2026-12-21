//! [`CollisionBox`]: the `Clsn1` and `Clsn2` boxes of an element.

use mugen_geometry::IVec2;
use mugen_text::{FromValue, ValueList};

/// A box used for hit detection, relative to the owner's position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CollisionBox {
    pub top_left: IVec2,
    pub bottom_right: IVec2,
}

impl CollisionBox {
    /// The box between two opposite corners, given in any order.
    pub fn between(corner: IVec2, opposite: IVec2) -> Self {
        Self {
            top_left: corner.min(opposite),
            bottom_right: corner.max(opposite),
        }
    }
}

/// The value of a `Clsn2[0] = x1, y1, x2, y2` line. Absent unless all four
/// numbers are there.
impl FromValue for CollisionBox {
    fn from_value(value: &str) -> Option<Self> {
        let corners = ValueList::new(value);
        let corner = IVec2::new(corners.integer(0)?, corners.integer(1)?);
        let opposite = IVec2::new(corners.integer(2)?, corners.integer(3)?);
        Some(Self::between(corner, opposite))
    }
}
