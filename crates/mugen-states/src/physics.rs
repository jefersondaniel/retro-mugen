//! [`Physics`]: what happens to a player's velocity on each tick.

/// `physics` of a state: what a tick does to a player's velocity after moving it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Physics {
    /// Slows it with `stand.friction`.
    Standing,
    /// Slows it with `crouch.friction`.
    Crouching,
    /// Pulls it down with `yaccel`, and lands it on the floor.
    Air,
    /// Leaves it alone.
    None,
}
