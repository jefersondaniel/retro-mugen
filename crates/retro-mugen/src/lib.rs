//! The retro-mugen program: runs [`RetroMugenGame`](retro_mugen_game::RetroMugenGame) on
//! retro-game-engine.
//!
//! The content folder (the one holding `data/`) is the engine's asset
//! root: `--content <folder>` on desktop, the page's asset base on the web.

mod deferred_preparations;
mod events;
mod held_memory_report;
mod host_clock;
mod host_prompts;
#[cfg(feature = "netplay")]
mod last_second;
#[cfg(feature = "measurement-window")]
mod measurement_window;
mod online_carrier;
#[cfg(feature = "netplay")]
mod online_report;
#[cfg(feature = "netplay")]
mod online_statistics_meter;
mod program;
mod screen_making_report;

pub use program::RetroMugen;

// The entry points each host needs (the web start function, Android's
// `android_main`, the libretro core).
engine::run!(RetroMugen);
