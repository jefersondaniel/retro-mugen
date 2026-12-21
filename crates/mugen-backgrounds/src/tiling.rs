//! [`Tiling`]: how many copies of an element are drawn, from `tile`.

use mugen_geometry::IVec2;
use mugen_text::FromValue;

/// The copies a negative `tile` count draws: the largest count there is, so copies go from the
/// element one way only, right or down, as far as anything shows. Follows Ikemen-GO, which reads
/// a negative count across as the largest count and one down as a count that never runs out.
pub const ONE_WAY_COPIES: u32 = i32::MAX as u32;

/// How many copies of an element are drawn along one axis: `tile`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TileCount {
    /// `0`: one copy.
    #[default]
    Once,
    /// `1`: copies cover the whole screen.
    Infinite,
    /// `N > 1`: `N` copies, going right or down. A negative count is [`ONE_WAY_COPIES`] of them.
    Repeated(u32),
}

impl TileCount {
    pub fn from_count(count: i32) -> Self {
        match count {
            1 => Self::Infinite,
            count if count > 1 => Self::Repeated(count as u32),
            count if count < 0 => Self::Repeated(ONE_WAY_COPIES),
            _ => Self::Once,
        }
    }
}

/// `tile = x, y`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Tiling {
    pub x: TileCount,
    pub y: TileCount,
}

impl Tiling {
    /// The same tiling without vertical copies, as parallax elements have.
    pub fn horizontal_only(self) -> Self {
        Self {
            x: self.x,
            y: TileCount::Once,
        }
    }
}

/// A missing count is one copy.
impl FromValue for Tiling {
    fn from_value(value: &str) -> Option<Self> {
        let counts = IVec2::from_value_or(value, IVec2::ZERO);
        Some(Self {
            x: TileCount::from_count(counts.x),
            y: TileCount::from_count(counts.y),
        })
    }
}
