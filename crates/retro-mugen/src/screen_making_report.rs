//! [`ScreenMakingReport`]: tells, for each menu screen made, how many frames making it took, how
//! many of them the game waited, how long the longest of those frames took on this host's clock,
//! and the longest without the game's own update, which may load a fight in the same frame, so
//! that no frame making a screen goes unseen.

use retro_mugen_engine_host::views::MadeScreen;

use crate::host_clock::HostClock;

const MICROSECONDS_PER_MILLISECOND: f64 = 1_000.0;

pub(crate) struct ScreenMakingReport {
    clock: HostClock,
    /// The screen being made, and the longest frame while it was, in microseconds.
    screen: Option<&'static str>,
    longest_frame: u64,
    /// The longest of those frames without the game's update, in microseconds.
    longest_besides_game: u64,
    /// How long the game's update took this frame, in microseconds.
    game_this_frame: u64,
}

impl ScreenMakingReport {
    pub(crate) fn new() -> Self {
        Self {
            clock: HostClock::new(),
            screen: None,
            longest_frame: 0,
            longest_besides_game: 0,
            game_this_frame: 0,
        }
    }

    /// When a frame, or the game's update in it, starts, on this host's clock.
    pub(crate) fn now(&self) -> u64 {
        self.clock.now_microseconds()
    }

    /// The game's update, which started at `started`, has ended.
    pub(crate) fn game_updated(&mut self, started: u64) {
        self.game_this_frame += self.clock.now_microseconds().saturating_sub(started);
    }

    /// Counts the frame that started at `started`, when a screen was being made at its start or
    /// its end, or was finished in it, and tells of a screen `made`.
    pub(crate) fn frame_ended(
        &mut self,
        started: u64,
        at_start: Option<&'static str>,
        at_end: Option<&'static str>,
        made: Option<MadeScreen>,
    ) {
        let game = std::mem::take(&mut self.game_this_frame);
        let Some(screen) = made.map(|made| made.screen).or(at_end).or(at_start) else {
            return;
        };
        if self.screen != Some(screen) {
            self.screen = Some(screen);
            self.longest_frame = 0;
            self.longest_besides_game = 0;
        }
        let took = self.clock.now_microseconds().saturating_sub(started);
        self.longest_frame = self.longest_frame.max(took);
        self.longest_besides_game = self.longest_besides_game.max(took.saturating_sub(game));
        if let Some(made) = made {
            engine::log::info!(
                "the {} screen was made in {} frames, {} of them waited for; its longest frame took {:.1} ms, \
                 {:.1} ms at most without the game's update",
                made.screen,
                made.frames,
                made.waited_frames,
                self.longest_frame as f64 / MICROSECONDS_PER_MILLISECOND,
                self.longest_besides_game as f64 / MICROSECONDS_PER_MILLISECOND,
            );
            self.screen = None;
            self.longest_frame = 0;
            self.longest_besides_game = 0;
        }
    }
}
