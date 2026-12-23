//! M.U.G.E.N characters: what their files say about how they look.
//!
//! - [`CharacterDefinition`] is a character's `.def` file: which files it is made of.
//! - [`CharacterSize`] is the `[Size]` section of its constants.
//! - [`CharacterPalettes`] says which palette a sprite shows with, given the one
//!   chosen and its player's remaps.
//! - [`CharacterData`] is what a fight reads of a character.
//! - [`VictoryQuotes`] are what it says when it wins.
//! - [`MoveCatalog`] is every move buttons can enter, worked out from its files, for whoever
//!   plans moves for it. [`MoveMeasurements`] are what the character was then seen to do when
//!   its moves were tried, which the catalog takes in, and a [`MoveMode`] is a lasting
//!   condition one of them leaves it in: flying, transformed, in a stance. A [`RecoveryRoute`]
//!   is how it gets back on its feet out of a fall, when its files spell that out. A
//!   [`ShotPath`] is where what a fired move sends out was followed to go. What a move's
//!   buttons come out as, by the order of the command file's entries, is
//!   [`MoveCatalog::press_makes`]. Moves no buttons could be read for, a rehearsal finds by
//!   pressing some, and [`MoveCatalog::add_probed`] makes moves of what it found. The states its
//!   commands ask the opponent to be in are measured as [`FinishingWindows`].

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod button_columns;
mod character_data;
mod definition;
mod finishing_windows;
pub mod jump_in_facts;
pub mod landing_facts;
mod move_catalog;
mod move_catalog_builder;
mod move_catalog_input;
mod move_measurement;
mod move_mode;
mod move_profile;
mod move_refinement;
mod own_markers;
mod palettes;
mod player_constants;
mod press_entries;
#[cfg(test)]
mod press_entries_tests;
mod probed_moves;
#[cfg(test)]
mod probed_moves_tests;
mod recovery_route;
mod shot_path;
mod size;
mod stable_hasher;
mod victory_quotes;
mod way_columns;
mod way_conditions;

pub use button_columns::ButtonColumns;
pub use character_data::{CharacterData, FIRST_CURRENT_RULES_VERSION, IDLE_ACTION};
pub use definition::{CharacterDefinition, CharacterFiles, PALETTE_COUNT};
pub use finishing_windows::{
    FinishingWindows, MeasuredFinisher, MeasuredWindow, NamingWay, MOST_STATES_OF_A_RANGE, MOST_WINDOW_CANDIDATES,
};
pub use move_catalog::{CatalogCoverage, MoveCatalog, NamesOfMove};
pub use move_catalog_input::{ActionSummary, ElementSummary, MoveCatalogInput, ELEMENT_NEVER_ENDS};
pub use move_measurement::{
    AttackMeasurement, HostileSpan, JumpArc, Mobility, MoveMeasurements, MoveMovement, ProbeReport, ProbedEntry,
    ProbedFrom, ProbedMove, RehearsalCounters, RehearsedMove,
};
pub use move_mode::{
    ModeEnding, ModeMove, ModeSign, MoveMode, Steering, MODE_DRAIN_TICKS, MODE_SCALE_WHOLE, MODE_SIGN_STATES,
    MOST_MODES, MOST_MODE_MOVES,
};
pub use move_profile::{
    AttackKind, AttackLevel, AttackProfile, Extent, GuardHold, HitHold, Known, MoveProfile, MoveRole, MoveWay,
    Postures, Stance,
};
pub use own_markers::{OwnMarkerCoverage, OwnMarkers, PressMarkerFeed, MOST_OTHER_MARKERS};
pub use palettes::{CharacterPalettes, ChosenPalette, RemapSource, FIRST_PALETTE_SPRITES};
pub use player_constants::PlayerConstants;
pub use press_entries::{
    BodyEdges, DistanceSpan, FallThrough, FallThroughs, GroundPace, LastPressAlone, PressEntry, PressOutcome,
    PressSlice, PressedFrom, StanceAtTheButton, WaysRead, BOUND_ROUNDING, MOST_FALL_THROUGHS,
};
pub use probed_moves::{EnteredFrom, UnreachedMove, PROBED_QUIET_TICKS};
pub use recovery_route::{RecoveryRoute, RecoveryWay};
pub use shot_path::{PathSegment, PathThing, PathUse, ShotPath, ThingEnd, MOST_PATH_SEGMENTS, MOST_PATH_THINGS};
pub use size::CharacterSize;
pub use victory_quotes::{VictoryQuotes, QUOTE_COUNT};
pub use way_columns::{way_kinds, WayColumns, WayQuestion, COLUMN_RUN};
pub use way_conditions::{
    ConditionVerdict, CountTestsHeld, EnemyFacts, FightFacts, OpponentCondition, RoleTestsHeld, Unread, WayCondition,
    WayVerdict, MOST_COUNT_TESTS, MOST_ENEMIES, MOST_ROLE_TESTS,
};
