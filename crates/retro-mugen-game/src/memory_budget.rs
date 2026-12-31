//! [`MemoryBudget`]: one total the game's own memory is planned from, and the shares of it each
//! of its caches is sized by.
//!
//! The game can't measure its process: the engine's figures cover its own pools. So the budget is
//! an account of what the game holds, not a cap the system enforces. The shares the game controls
//! bound what it keeps beyond what shows now: a fight's sprite images, the images of menu screens
//! that don't show, and a storyboard's scenes. The rest of the total is what the game holds whole
//! and can't let go of while in use: the files it reads, their decoded sounds, and what the screen
//! showing draws.
//!
//! A host that knows how much memory its device has free plans the budget from it
//! ([`MemoryBudget::for_available`]). A device with little then has a smaller total, and a bound on
//! the images the screen showing keeps ready beyond those it draws.
//!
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

/// How much of a device's free memory the game plans to use, in hundredths. The rest is for what
/// the budget doesn't count: the program itself, the engine's and the allocator's own copies, and
/// the files the system keeps read in. Our own choice, checked with community games in 150 MiB.
const PLANNED_SHARE_OF_AVAILABLE: u64 = 75;

/// Of the planned memory the shares above leave, the part the showing screen's images have, in
/// hundredths. The rest is for files and decoded sounds.
const SHOWING_SCREEN_SHARE_OF_REST: u64 = 50;

/// The total the game's memory is planned from, and the shares of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MemoryBudget {
    total: u64,
    showing_screen: u64,
}

impl MemoryBudget {
    /// The budget of [`GAME_MEMORY_BYTES`].
    pub const DEFAULT: Self = Self::of(GAME_MEMORY_BYTES);

    /// A budget of `total` bytes, which doesn't bound the screen showing.
    pub const fn of(total: u64) -> Self {
        Self {
            total,
            showing_screen: u64::MAX,
        }
    }

    /// The budget for a device with `available` bytes of memory free before the game loads
    /// anything: [`GAME_MEMORY_BYTES`], or less on a device that can't spare them. What the screen
    /// showing may keep ready follows all of the free memory, so a device with plenty keeps every
    /// image of its screens.
    pub fn for_available(available: u64) -> Self {
        let planned = available / HUNDREDTHS * PLANNED_SHARE_OF_AVAILABLE;
        let shares = Self::of(planned.min(GAME_MEMORY_BYTES));
        let rest = planned - shares.fight_sprites() - shares.resting_screens() - shares.storyboard_scenes();
        Self {
            showing_screen: rest / HUNDREDTHS * SHOWING_SCREEN_SHARE_OF_REST,
            ..shares
        }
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

    /// What the images of the screen showing may take before those it doesn't draw are left to be
    /// made when they show, and the least lately shown let go of. What it draws may take more.
    /// Unbounded unless the budget was planned for a device.
    pub const fn showing_screen(&self) -> u64 {
        self.showing_screen
    }

    /// What the largest sprites of a fight's characters may take at once for the fight to start:
    /// never less than the default's share. On a device with less memory, a fight that needs more
    /// than its share goes over it while it draws them, rather than not starting.
    pub fn largest_fight_sprites(&self) -> u64 {
        self.fight_sprites().max(Self::DEFAULT.fight_sprites())
    }

    /// What all the images the shares bound may take together. Unbounded with the screen showing.
    pub const fn images(&self) -> u64 {
        self.showing_screen
            .saturating_add(self.fight_sprites() + self.resting_screens() + self.storyboard_scenes())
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
        assert_eq!(MemoryBudget::DEFAULT.images(), u64::MAX);
        let budget = MemoryBudget::DEFAULT;
        assert_eq!(
            budget.fight_sprites() + budget.resting_screens() + budget.storyboard_scenes() + budget.held_whole(),
            budget.total()
        );
    }

    #[test]
    fn a_device_with_little_memory_has_a_smaller_budget_and_bounds_the_screen_showing() {
        let available = 150 * MEBIBYTE;
        let budget = MemoryBudget::for_available(available);
        assert!(budget.total() < available);
        assert!(budget.fight_sprites() < MemoryBudget::DEFAULT.fight_sprites());
        let shares = budget.fight_sprites() + budget.resting_screens() + budget.storyboard_scenes();
        assert!(budget.images() < budget.total(), "room for files");
        assert_eq!(budget.images(), shares + budget.showing_screen());
        assert_eq!(
            budget.largest_fight_sprites(),
            MemoryBudget::DEFAULT.largest_fight_sprites(),
            "the same fights start"
        );
    }

    #[test]
    fn a_device_with_plenty_of_memory_has_the_default_shares_and_keeps_more_of_the_screen_showing() {
        let budget = MemoryBudget::for_available(4096 * MEBIBYTE);
        assert_eq!(budget.total(), GAME_MEMORY_BYTES);
        assert!(budget.showing_screen() > 1024 * MEBIBYTE);
    }

    #[test]
    fn no_memory_free_makes_an_empty_budget() {
        let budget = MemoryBudget::for_available(0);
        assert_eq!((budget.total(), budget.showing_screen()), (0, 0));
    }
}
