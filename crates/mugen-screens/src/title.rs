//! The title screen: `[Title Info]`, its menu and the box cursor behind
//! the selected item, and the information box F1 opens.
//!
//! - [`TitleScreenDefinition`] and [`MenuDefinition`]: the motif's keys as
//!   read.
//! - [`TitleScreenState`]: the running screen, which asks the host to play
//!   sounds and leave through [`TitleScreenEvent`]s.

mod box_cursor;
mod definition;
mod held_directions;
mod information_box;
mod look;
mod menu;
mod state;

pub use box_cursor::BoxCursor;
pub use definition::TitleScreenDefinition;
pub use information_box::{InformationBoxDefinition, FOOTER_FONT_PATH};
pub use look::{BoxCursorLook, FooterHint, FooterLook, MenuLook};
pub use menu::{MainMenuOption, MenuChoice, MenuDefinition, MenuItem, MenuMargins, MenuWindow};
pub use state::{TitleScreenEvent, TitleScreenState};

#[cfg(test)]
mod tests;
