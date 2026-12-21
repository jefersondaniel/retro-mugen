//! The select screen: players choose characters and a stage, and the computer chooses what
//! no one does ([`SelectMode`]).
//!
//! - [`SelectFile`]: `select.def` as read. [`SelectCharacter`] and [`SelectStage`]:
//!   what each character's and stage's `.def` adds. [`SelectData`]: those put
//!   together into a grid and a stage list.
//! - [`SelectScreenDefinition`]: the motif's `[Select Info]`.
//! - [`SelectScreenState`]: the running screen. It depends only on these and on
//!   its input, never on which files or portraits have arrived.
//! - [`TeamMenuDefinition`] and [`TeamMenuState`]: the team menu a side chooses Single, Simul
//!   or Turns on, before picking that many characters.
//! - [`GameParameters`]: what the screen hands on, with every choice settled: each side's
//!   [`SelectedTeam`].
//! - [`SelectMemory`]: what a visit leaves for the next, until the title, with the
//!   [`StageBag`] its random stages are drawn from.

mod cursor;
mod definition;
mod demo_picking;
mod game_parameters;
mod look;
mod palette_reservation;
mod random_pick;
mod select_character;
mod select_data;
mod select_file;
mod select_memory;
mod select_mode;
mod select_stage;
mod selected_team;
mod stage_bag;
mod stage_select;
mod state;
mod team_menu;

pub use cursor::{CellPosition, CharacterCursor};
pub(crate) use definition::{read_portrait, read_sound};
pub use definition::{PlayerSelectDefinition, SelectScreenDefinition, LARGE_PORTRAIT, SMALL_PORTRAIT};
pub use game_parameters::{GameParameters, SelectedCharacter};
pub use look::{CellFrames, CursorLook, StageFont, StageLook};
pub use palette_reservation::{PaletteReservations, SELECTABLE_PALETTES};
pub use select_character::SelectCharacter;
pub(crate) use select_character::PALETTE_BUTTON_COUNT;
pub use select_data::{ArcadeLine, CharacterReference, SelectCell, SelectData, StageReference};
pub use select_file::{
    CharacterLine, SelectFile, SelectFileEntry, SelectFileLine, SelectFileSection, StageLine, DEFAULT_ORDER, LAST_ORDER,
};
pub use select_memory::SelectMemory;
pub use select_mode::{ComputerSettings, SelectMode};
pub use select_stage::SelectStage;
pub use selected_team::{
    PlayedBy, SelectedMember, SelectedTeam, TeamMode, FEWEST_TURNS_MEMBERS, MOST_TEAM_MEMBERS, SIMUL_MEMBERS,
};
pub use stage_bag::StageBag;
pub use stage_select::{StageChoice, StageSelectState};
pub use state::{Pick, PlayerSelectionState, SelectScreenEvent, SelectScreenState, StageChooser};
pub use team_menu::{
    team_menu_item_name, team_menu_item_values, team_menu_value_places, TeamChoice, TeamItemFont, TeamMenuDefinition,
    TeamMenuFrames, TeamMenuLook, TeamMenuState, TeamMenuTitle, TEAM_MENU_ITEMS,
};

pub(crate) use select_mode::PERSON_AI_LEVEL;
pub(crate) use state::random_palette;

#[cfg(test)]
mod tests;
