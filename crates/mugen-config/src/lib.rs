//! The game configuration, `data/mugen.cfg`.
//!
//! - [`Config`]: the parts of the file the engine uses.
//! - [`GameSettings`]: what the options screen changes, starting from the file's values.
//! - [`PlayerControls`]: a player's keys and pad inputs, and whether each device is on.
//! - The saved settings: [`GameSettings::saved_text`] writes them in `mugen.cfg`'s sections and
//!   keys, [`GameSettings::read_saved`] reads them back, and [`SettingsKey`] names them for one
//!   game.
//! - [`Volumes`]: the `[Sound]` volumes and the gains they give.
//! - [`Stereo`]: how `[Sound]` pans sounds between the speakers.
//! - [`WindowScaleMode`]: how the game's image is scaled to the window.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod ai_ramp;
mod config;
mod game_settings;
mod player_controls;
mod saved_settings;
mod settings_key;
mod stereo;
mod volumes;
mod window_scale_mode;

pub use ai_ramp::AiRamp;
pub use config::{
    Config, CONFIG_PATH, DEFAULT_GAME_SIZE, DEFAULT_HELPER_MAXIMUM, DEFAULT_LANGUAGE, DEFAULT_SAMPLE_RATE,
    MINIMUM_TICKS_PER_SECOND, MOST_AFTER_IMAGES, MOST_EXPLODS, MOST_LAYERED_SPRITES, MOST_PROJECTILES,
};
pub use game_settings::GameSettings;
pub use player_controls::{PlayerControls, DEFAULT_KEYS, DEFAULT_PAD_LAYOUT};
pub use saved_settings::{SavedSettingsError, SAVED_SETTINGS_VERSION};
pub use settings_key::SettingsKey;
pub use stereo::Stereo;
pub use volumes::Volumes;
pub use window_scale_mode::WindowScaleMode;
