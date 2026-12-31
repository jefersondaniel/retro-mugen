//! [`HeldMemoryReport`]: tells what the game holds against each share of its memory budget, when
//! the screen changes and every few seconds on the same screen.
//!
//! The budget is an account of what the game holds, not a measure of the process: the engine's
//! own copies, the GPU's and the allocator's are not in it (`retro_mugen_game::MemoryBudget`).

use retro_mugen_engine_host::views::HeldImages;
use retro_mugen_game::{MemoryBudget, ShownScreen};

/// How many frames go between two reports on the same screen: ten seconds at 60 frames a second.
const FRAMES_BETWEEN_REPORTS: u32 = 600;
const BYTES_PER_MEBIBYTE: f64 = 1024.0 * 1024.0;

/// What the game holds besides the views' images.
pub(crate) struct HeldBesideImages {
    /// Whole files and parts of files the file cache holds in memory.
    pub(crate) cached_files: u64,
    /// Whole files the file cache holds as mappings, which the system reads in as they are
    /// touched and can drop again: outside what the game holds.
    pub(crate) mapped_files: u64,
    /// The sounds played so far, decoded.
    pub(crate) decoded_sounds: u64,
}

#[derive(Default)]
pub(crate) struct HeldMemoryReport {
    last_screen: Option<&'static str>,
    frames_on_screen: u32,
}

impl HeldMemoryReport {
    /// Whether to report this frame, showing `screen`: it changed, or has shown a while.
    pub(crate) fn is_due(&mut self, screen: &ShownScreen) -> bool {
        let name = screen_name(screen);
        self.frames_on_screen += 1;
        if self.last_screen == Some(name) && self.frames_on_screen < FRAMES_BETWEEN_REPORTS {
            return false;
        }
        self.last_screen = Some(name);
        self.frames_on_screen = 0;
        true
    }

    /// Tells what is held against each share of `budget`.
    pub(crate) fn tell(&self, budget: MemoryBudget, images: HeldImages, beside: HeldBesideImages) {
        let whole = images.shown_screen
            + images.other_screens
            + images.fight_files
            + beside.cached_files
            + beside.decoded_sounds;
        let total = whole + images.resting_screens + images.storyboards + images.fight_sprites;
        engine::log::info!(
            "held on the {} screen: {:.1} MiB of a {:.0} MiB budget; screens not showing {:.1} of {:.1}, \
             a storyboard's next scene {:.1} of {:.1}, fight sprites {:.1} of {:.1}; held whole {:.1} of \
             {:.1}: the screen showing {:.1}, other screens {:.1}, files in the cache {:.1}, the fight's \
             character files {:.1}, decoded sounds {:.1}; mapped, outside the budget: files in the cache \
             {:.1}, the fight's character files {:.1}; outside the budget: large portraits {:.1}",
            self.last_screen.unwrap_or("first"),
            mebibytes(total),
            mebibytes(budget.total()),
            mebibytes(images.resting_screens),
            mebibytes(budget.resting_screens()),
            mebibytes(images.storyboards),
            mebibytes(budget.storyboard_scenes()),
            mebibytes(images.fight_sprites),
            mebibytes(budget.fight_sprites()),
            mebibytes(whole),
            mebibytes(budget.held_whole()),
            mebibytes(images.shown_screen),
            mebibytes(images.other_screens),
            mebibytes(beside.cached_files),
            mebibytes(images.fight_files),
            mebibytes(beside.decoded_sounds),
            mebibytes(beside.mapped_files),
            mebibytes(images.fight_mapped_files),
            mebibytes(images.large_portraits),
        );
    }
}

fn mebibytes(bytes: u64) -> f64 {
    bytes as f64 / BYTES_PER_MEBIBYTE
}

fn screen_name(screen: &ShownScreen) -> &'static str {
    match screen {
        ShownScreen::Loading => "loading",
        ShownScreen::Logo { .. } => "logo",
        ShownScreen::Title { .. } => "title",
        ShownScreen::Options { .. } => "options",
        ShownScreen::WaitingForSelect { .. } => "waiting",
        ShownScreen::Select { .. } => "select",
        ShownScreen::Versus { .. } => "versus",
        ShownScreen::Fight { .. } => "fight",
        ShownScreen::Victory { .. } => "victory",
        ShownScreen::Storyboard { .. } => "storyboard",
        ShownScreen::Online { .. } => "online",
        ShownScreen::Blank => "blank",
        ShownScreen::Quit => "quit",
    }
}
