//! The options screen: what the motif says of it, the font it writes with, and the screen
//! itself.
//!
//! - [`OptionScreenDefinition`]: the `[Option Info]` section of a motif. Its background is
//!   `[OptionBGdef]` and `[OptionBG n]`, which [`MotifFile`](crate::MotifFile) reads as it
//!   reads the title's.
//! - [`OPTIONS_FONT_PATH`] and [`options_font_stand_in`]: the screen's own font, which is
//!   the program's `font/options.def` and not one of the motif's.
//! - [`OptionsScreenState`]: the running screen, its [`OptionsPage`]s and their
//!   [`OptionRow`]s, which read and change the game's settings, and the [`KeyConfigState`] the
//!   input page opens to bind keys and pads.
//! - [`MenuSpacing`]: how the pages and the key config are spaced, from `[Option Info]`.
//! - [`PageLayout`] and [`DialogLayout`]: where it is all drawn, in the screen's pixels, with
//!   the font and spacing [`fit_menu_font`] fits to the screen.

mod definition;
mod font;
mod key_config;
mod layout;
mod menu_sound;
mod rows;
mod settings;
mod spacing;
mod state;

pub use definition::{OptionScreenDefinition, OptionsTitle, DEFAULT_OPTION_FADE_TIME};
pub use font::{options_font_height, options_font_stand_in, OPTIONS_FALLBACK_FONT_PATH, OPTIONS_FONT_PATH};
pub use key_config::{
    binding_text, KeyConfigDevice, KeyConfigItem, KeyConfigState, CAPTURE_HELP_SLOT, CAPTURE_PROMPT,
    CAPTURING_CURSOR_GLOW, KEY_CONFIG_COLUMNS, KEY_CONFIG_ROW_SLOTS, NOT_USED,
};
pub use layout::{
    fit_menu_font, ColumnPlace, DialogLayout, MeasureText, MenuMetrics, OptionsFontMetrics, PageLayout, RowPlace,
    TextInk, TrueTypeLineMetrics,
};
pub use rows::{OfferedRows, OptionRow, OptionsPage, PageRows};
pub use settings::{FileAction, OptionSetting, OptionValue};
pub use spacing::{CursorBox, MenuSpacing, OptionsMenu, PageShape};
pub use state::{OptionsMessage, OptionsScreenEvent, OptionsScreenState, SaveStatus, FIXED_JOYSTICK};

#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod state_tests;
#[cfg(test)]
mod tests;
