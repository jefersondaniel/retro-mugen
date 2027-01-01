//! M.U.G.E.N motif screens.
//!
//! - [`MotifFile`]: a motif's `system.def`, with the parts the screens use.
//! - [`Fade`]: fading a screen in from black and out to black.
//! - [`StoryboardDefinition`] and [`StoryboardState`]: storyboards, such as
//!   the logo shown at startup.
//! - [`TitleScreenDefinition`] and [`TitleScreenState`]: the title screen
//!   and its menu.
//! - [`SelectScreenDefinition`] and [`SelectScreenState`]: choosing teams, characters and a
//!   stage, from [`SelectData`], into [`GameParameters`].
//! - [`VersusScreenDefinition`] and [`VersusScreenState`]: the versus screen.
//! - [`PortraitSprites`]: which of a character's sprites each portrait shows, and
//!   [`LargePortraitPlace`]: where the large ones show.
//! - [`SelectCache`] and [`SelectCacheWriter`]: the select cache, a file of this engine's
//!   holding what the select and versus screens show of every character, so they load faster.
//! - [`OptionScreenDefinition`] and [`OptionsScreenState`]: the options screen, which changes
//!   the game's settings, and the font it writes with, [`OPTIONS_FONT_PATH`].
//! - [`SurvivalResultsDefinition`] and [`SurvivalResultsState`]: what follows a survival run, and
//!   [`draw_survival_member`], who the computer fights it with.
//!
//! Screen states never play sounds or music themselves. Their `tick`
//! methods return events that the host carries out.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod arcade;
mod choose_buttons;
mod demo;
mod fade;
mod large_portrait_place;
mod local_size;
mod motif;
mod options;
mod pads_going_back;
mod portrait_sprites;
mod pose_screen;
mod select;
mod select_cache;
mod storyboard;
mod survival;
mod title;
mod versus;
mod victory;

pub use arcade::{
    ArcadeMatch, ArcadeRoster, ArcadeRun, ArcadeStoryboards, ContinueChoice, ContinueScreenDefinition,
    ContinueScreenEvent, ContinueScreenState, WinScreenDefinition, WinScreenState, BUILT_IN_NO, BUILT_IN_QUESTION,
    BUILT_IN_YES,
};
pub use demo::{anyone_pressed, demo_parameters, DemoModeDefinition, DEMO_FADE_TIME};
pub use fade::{Fade, ScreenFade, UNFADED_LEVEL};
pub use large_portrait_place::{LargePortraitPlace, LargePortraitPlaces};
pub use local_size::DEFAULT_LOCAL_SIZE;
pub use motif::{MotifFile, MotifFiles};
pub use mugen_fonts::FONT_COUNT;
pub use options::{
    binding_text, fit_menu_font, options_font_height, options_font_stand_in, ColumnPlace, CursorBox, DialogLayout,
    FileAction, KeyConfigDevice, KeyConfigItem, KeyConfigState, MeasureText, MenuMetrics, MenuSpacing, OfferedRows,
    OptionRow, OptionScreenDefinition, OptionSetting, OptionValue, OptionsFontMetrics, OptionsMenu, OptionsMessage,
    OptionsPage, OptionsScreenEvent, OptionsScreenState, OptionsTitle, PageLayout, PageRows, PageShape, RowPlace,
    SaveStatus, TextInk, TrueTypeLineMetrics, CAPTURE_HELP_SLOT, CAPTURE_PROMPT, CAPTURING_CURSOR_GLOW,
    DEFAULT_OPTION_FADE_TIME, FIXED_JOYSTICK, KEY_CONFIG_COLUMNS, KEY_CONFIG_ROW_SLOTS, NOT_USED,
    OPTIONS_FALLBACK_FONT_PATH, OPTIONS_FONT_PATH,
};
pub use pads_going_back::PadsGoingBack;
pub use portrait_sprites::PortraitSprites;
pub use select::{
    team_menu_item_name, team_menu_item_values, team_menu_value_places, ArcadeLine, CellFrames, CellPosition,
    CharacterCursor, CharacterLine, CharacterReference, ComputerSettings, CursorLook, GameParameters,
    PaletteReservations, Pick, PlayedBy, PlayerSelectDefinition, PlayerSelectionState, SelectCell, SelectCharacter,
    SelectData, SelectFile, SelectFileEntry, SelectFileLine, SelectFileSection, SelectMemory, SelectMode,
    SelectScreenDefinition, SelectScreenEvent, SelectScreenState, SelectStage, SelectedCharacter, SelectedMember,
    SelectedTeam, StageBag, StageChoice, StageChooser, StageFont, StageLine, StageLook, StageReference,
    StageSelectState, TeamChoice, TeamItemFont, TeamMenuDefinition, TeamMenuFrames, TeamMenuLook, TeamMenuState,
    TeamMenuTitle, TeamMode, DEFAULT_ORDER, FEWEST_TURNS_MEMBERS, LARGE_PORTRAIT, LAST_ORDER, MOST_TEAM_MEMBERS,
    SELECTABLE_PALETTES, SIMUL_MEMBERS, SMALL_PORTRAIT, TEAM_MENU_ITEMS,
};
pub use select_cache::{
    make_game_select_cache, CachedCharacter, CachedPortrait, GameSelectCache, SelectCache, SelectCacheError,
    SelectCacheWriter, SelectFileHash, SELECT_CACHE_FILE_NAME, SELECT_CACHE_VERSION,
};
pub use storyboard::{
    LayerState, MusicChange, SceneDefinition, SceneFade, SceneLayer, SceneLayerContent, SceneSound, SceneText,
    StoryboardDefinition, StoryboardEvent, StoryboardState, LAYER_COUNT, SOUND_COUNT,
};
pub use survival::{
    draw_survival_member, SurvivalMember, SurvivalResultsDefinition, SurvivalResultsState, SurvivalRoster,
};
pub use title::{
    BoxCursor, BoxCursorLook, FooterHint, FooterLook, InformationBoxDefinition, MainMenuOption, MenuChoice,
    MenuDefinition, MenuItem, MenuLook, MenuMargins, MenuWindow, TitleScreenDefinition, TitleScreenEvent,
    TitleScreenState, FOOTER_FONT_PATH,
};
pub use versus::{match_text, PlayerVersusDefinition, VersusScreenDefinition, VersusScreenEvent, VersusScreenState};
pub use victory::{
    VictoryScreenDefinition, VictoryScreenEvent, VictoryScreenState, VictoryWinner, FALLBACK_VICTORY_PORTRAIT,
};
