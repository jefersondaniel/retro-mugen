//! Player input, from the keys and pad inputs a player binds to the input of one tick.
//!
//! Input moves through these steps:
//!
//! 1. A player's buttons are bound to [`KeyCode`]s and [`PadInput`]s, held in
//!    [`ButtonBindings`]. Both have readable names; keys also read from the numbers
//!    `mugen.cfg` uses ([`KeyCode::from_config_code`]).
//! 2. Once per display frame, the host fills a [`FrameInput`]: the
//!    [`ButtonSet`] each player holds in a fight, how menus and the select
//!    screen's picks read them otherwise ([`HeldDifference`]), its back and
//!    pause buttons, and the [`FunctionKey`]s the options screens read. Only
//!    the host knows the devices, which may be a keyboard, a gamepad or
//!    anything else; this crate never does.
//! 3. The game runs whole ticks, 60 a second outside fights and at the
//!    options' game speed in them, so a frame can run several ticks or
//!    none. [`InputLatch`] keeps a frame's input until a tick has seen it.
//!    For each tick, [`TickInput::next`] compares the held buttons with the
//!    previous tick's to find which were pressed and released.
//! 4. Screens read only [`TickInput`]. Left and Right stay screen
//!    directions here; turning them into forward and back depends on the
//!    way a character faces, which is the command parser's job.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod button_bindings;
mod button_set;
mod frame_input;
mod function_key;
mod held_difference;
mod input_latch;
mod input_source;
mod key_code;
mod pad_input;
mod player_button;
mod tick_input;

pub use button_bindings::ButtonBindings;
pub use button_set::ButtonSet;
pub use frame_input::FrameInput;
pub use function_key::{FunctionKey, FunctionKeySet, FUNCTION_KEY_COUNT};
pub use held_difference::HeldDifference;
pub use input_latch::InputLatch;
pub use input_source::InputSource;
pub use key_code::KeyCode;
pub use pad_input::PadInput;
pub use player_button::PlayerButton;
pub use tick_input::{PlayerInput, SystemButton, TickInput};
