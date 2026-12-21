//! [`MemoryBudget`]: one total the game's own memory is planned from, and the shares of it each
//! of its caches is sized by.
//!
//! The game can't measure its process: nothing asks a device how much memory it has, and the
//! engine's figures cover its own pools. So the budget is an account of what the game
//! holds, not a cap the system enforces. The shares the game controls bound what it keeps
//! beyond what shows now: a fight's sprite images, the images of menu screens that don't show,
//! and a storyboard's scenes. The rest of the total is what the game holds whole and can't
//! let go of while in use: the files it reads, their decoded sounds, and the screen showing.
//! A file the host maps isn't in it: the system reads its pages in as they are touched and can
//! drop them again, since the file still holds them.

const MEBIBYTE: u64 = 1024 * 1024;

/// The memory the game plans for by default: about what the 32-bit devices it targets leave a
/// game whose content is large.
pub const GAME_MEMORY_BYTES: u64 = 200 * MEBIBYTE;

/// What a share is counted in: a hundredth of the total.
const HUNDREDTHS: u64 = 100;

/// The shares of [`GAME_MEMORY_BYTES`] the game controls, in hundredths. At the default total each
/// is 32 MiB, which a fight's sprites had before the budget was.
const FIGHT_SPRITES_SHARE: u64 = 16;
const RESTING_SCREENS_SHARE: u64 = 16;
const STORYBOARD_SCENES_SHARE: u64 = 16;

/// The total the game's memory is planned from, and the shares of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MemoryBudget {
    total: u64,
}

impl MemoryBudget {
    /// The budget of [`GAME_MEMORY_BYTES`].
    pub const DEFAULT: Self = Self::of(GAME_MEMORY_BYTES);

    /// A budget of `total` bytes.
    pub const fn of(total: u64) -> Self {
        Self { total }
    }

    pub const fn total(&self) -> u64 {
        self.total
    }

    /// What a fight's sprite images may take at once.
    pub const fn fight_sprites(&self) -> u64 {
        self.share(FIGHT_SPRITES_SHARE)
    }

    /// What the images of the motif's screens that don't show may take: the least lately
    /// shown goes when they take more, and is made again before it next shows.
    pub const fn resting_screens(&self) -> u64 {
        self.share(RESTING_SCREENS_SHARE)
    }

    /// What a storyboard's scenes may take while one plays and the next is made ahead.
    pub const fn storyboard_scenes(&self) -> u64 {
        self.share(STORYBOARD_SCENES_SHARE)
    }

    /// What is left for what the game holds whole: files, decoded sounds, the screen showing.
    pub const fn held_whole(&self) -> u64 {
        self.total - self.fight_sprites() - self.resting_screens() - self.storyboard_scenes()
    }

    const fn share(&self, hundredths: u64) -> u64 {
        self.total / HUNDREDTHS * hundredths
    }
}

impl Default for MemoryBudget {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_keeps_a_fights_sprites_at_what_they_had() {
        assert_eq!(MemoryBudget::DEFAULT.fight_sprites(), 32 * MEBIBYTE);
        let budget = MemoryBudget::DEFAULT;
        assert_eq!(
            budget.fight_sprites() + budget.resting_screens() + budget.storyboard_scenes() + budget.held_whole(),
            budget.total()
        );
    }
}
