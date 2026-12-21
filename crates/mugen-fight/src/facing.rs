//! [`Facing`]: which way a player looks.

/// Which way a player looks. Sprites are drawn looking right.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Facing {
    #[default]
    Right,
    Left,
}

impl Facing {
    /// From a stage's `p1facing` or `p2facing`: 1 looks right and -1 left, as `bgs.html` says.
    /// Our own rule for any other value: one below 0 looks left, as -1 does, and any other right,
    /// 0 included.
    pub fn from_stage(written: i32) -> Self {
        if written < 0 {
            Self::Left
        } else {
            Self::Right
        }
    }

    /// What horizontal distances from the player are multiplied by.
    pub fn sign(self) -> f32 {
        match self {
            Self::Right => 1.0,
            Self::Left => -1.0,
        }
    }

    pub fn is_left(self) -> bool {
        self == Self::Left
    }

    /// The other way.
    pub fn turned(self) -> Self {
        match self {
            Self::Right => Self::Left,
            Self::Left => Self::Right,
        }
    }

    /// What `Facing` reads.
    pub fn as_cell(self) -> i32 {
        match self {
            Self::Right => 1,
            Self::Left => -1,
        }
    }
}

crate::digest_variants!(Facing {
    Right => 0,
    Left => 1,
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stage_facing_below_0_looks_left_and_any_other_right() {
        assert_eq!(Facing::from_stage(1), Facing::Right);
        assert_eq!(Facing::from_stage(-1), Facing::Left);
        assert_eq!(Facing::from_stage(0), Facing::Right);
        assert_eq!(Facing::from_stage(2), Facing::Right);
        assert_eq!(Facing::from_stage(-2), Facing::Left);
    }
}
