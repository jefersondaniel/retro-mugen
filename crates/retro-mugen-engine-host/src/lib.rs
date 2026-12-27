//! Runs retro-mugen on retro-game-engine. This is the only crate, with the
//! program, that knows the engine.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

pub mod audio;
pub mod available_memory;
pub mod files;
pub mod images;
pub mod input;
pub mod move_catalogs;
pub mod play_logs;
pub mod rumble;
pub mod saved_settings;
pub mod views;
