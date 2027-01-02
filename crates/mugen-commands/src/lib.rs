//! What a character's `.cmd` file says about the buttons: [`CommandList`] is what it names and
//! never changes, [`PlayerCommands`] is what a fight's player has pressed so far, for every list
//! of the fight at once, and [`CommandState`] the same for one list read on its own.
//!
//! As in Ikemen-GO, each tick what a player holds is taken in
//! relative to the way it faces on that tick, forward and back included, so a motion begun
//! before a turn keeps the meaning it was entered with, and a side held through a turn reads
//! as let go of and the other pressed. For each key, the buffer keeps how long it has been
//! held, or let go, which is all a step reads: a key is pressed on the tick it starts being
//! held, let go on the tick it stops, and held on any tick it is. `$` reads a direction among
//! others, and a number after `~` how long the key was held before.
//!
//! Each matched step remembers the first tick of the motion that reached it. Starting another
//! motion doesn't give earlier steps more time. A step is entered on a tick
//! that meets every key of it after the step before was entered, on a later tick unless the
//! two may go on one; a `>` step, with no other key pressed or let go while it waits. The
//! command's `time` runs from its first step; once its last step is entered, its name is true
//! for its `buffer.time`, the longest of what its commands give, and every command of that name
//! starts over, so the same presses never make it true twice. A command whose every step holds
//! (`/`) is true on each tick it is held. A step written blank asks for nothing and is entered
//! on any tick, so `x,` is true on the tick after x. A tick that changes nothing can only take a
//! command further through a step that holds or is blank, so on such a tick nothing else is
//! read. While the buffers are held, by a hit pause or a pause's end, nothing counts down, and
//! what is done then stays true one tick longer.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod command_list;
mod command_progress;
mod command_room;
mod command_state;
mod command_step;
mod input_buffer;
mod input_recipe;
mod lead_in;
mod list_progress;
mod names_made_true;
mod one_step;
mod player_commands;
mod step_key;
mod written_command;

#[cfg(test)]
mod input_recipe_tests;
#[cfg(test)]
mod tests;

pub use command_list::CommandList;
pub use command_room::CommandRoom;
pub use command_state::CommandState;
pub use input_recipe::{CommandNeed, InputRecipe, RecipeFrame};
pub use lead_in::{HeldBefore, LeadIn};
pub use names_made_true::{NamesReading, MOST_NAMES_READ};
pub use one_step::{OneStep, OneStepCommands, MOST_ONE_STEPS};
pub use player_commands::PlayerCommands;
