//! [`IntegerRange`]: one form for every comparison of an int with fixed numbers.

/// The ints from `low` up to `span` further on, wrapping round past the largest int. So
/// `= 5`, `> 5` and `= [1, 5)` are ranges, and so is `!= 5`, which starts at 6 and wraps
/// round to 4. Testing one takes a single unsigned compare, with no branch on which
/// comparison it was, and that is what makes a character's many small tests cheap on a CPU
/// that mispredicts every indirect branch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IntegerRange {
    pub low: i32,
    pub span: u32,
    /// A range that holds nothing, as `= (1, 2)` does. No `low` and `span` can say that.
    pub is_empty: bool,
}

impl IntegerRange {
    const EVERYTHING: Self = Self {
        low: 0,
        span: u32::MAX,
        is_empty: false,
    };
    const NOTHING: Self = Self {
        low: 0,
        span: 0,
        is_empty: true,
    };

    /// From `low` to `high`, both included. Empty if `high` is below `low`.
    pub const fn between(low: i32, high: i32) -> Self {
        if high < low {
            Self::NOTHING
        } else {
            Self {
                low,
                span: high.wrapping_sub(low) as u32,
                is_empty: false,
            }
        }
    }

    pub const fn equal(value: i32) -> Self {
        Self::between(value, value)
    }

    pub const fn not_equal(value: i32) -> Self {
        Self::equal(value).negated()
    }

    pub const fn less(value: i32) -> Self {
        match value.checked_sub(1) {
            Some(high) => Self::between(i32::MIN, high),
            None => Self::NOTHING,
        }
    }

    pub const fn less_or_equal(value: i32) -> Self {
        Self::between(i32::MIN, value)
    }

    pub const fn greater(value: i32) -> Self {
        match value.checked_add(1) {
            Some(low) => Self::between(low, i32::MAX),
            None => Self::NOTHING,
        }
    }

    pub const fn greater_or_equal(value: i32) -> Self {
        Self::between(value, i32::MAX)
    }

    /// `[low, high]`, with open ends moved in.
    pub const fn interval(low: i32, high: i32, low_open: bool, high_open: bool) -> Self {
        let first = if low_open { low.checked_add(1) } else { Some(low) };
        let last = if high_open { high.checked_sub(1) } else { Some(high) };
        match (first, last) {
            (Some(first), Some(last)) => Self::between(first, last),
            _ => Self::NOTHING,
        }
    }

    /// Every int this one doesn't hold.
    pub const fn negated(self) -> Self {
        if self.is_empty {
            Self::EVERYTHING
        } else if self.span == u32::MAX {
            Self::NOTHING
        } else {
            Self {
                low: self.low.wrapping_add(self.span as i32).wrapping_add(1),
                span: u32::MAX - self.span - 1,
                is_empty: false,
            }
        }
    }

    #[inline(always)]
    pub fn contains(self, value: i32) -> bool {
        !self.is_empty && (value.wrapping_sub(self.low) as u32) <= self.span
    }
}
