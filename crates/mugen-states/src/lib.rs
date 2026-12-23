//! M.U.G.E.N state files: what a character's `[Statedef]` and `[State]` sections say, read
//! once when it loads and never changed by a fight.
//!
//! - [`CharacterStates`] holds a character's states, its controllers and the program their
//!   triggers compiled to. [`StatesBuilder`] makes it from a character's files, a part at a
//!   time, so a slow device keeps its frame rate while it loads.
//! - [`StateDefinition`] is a `[Statedef]`: what entering it does.
//! - [`StateController`] is a `[State]`, whose [`ControllerKind`] says what it does when its
//!   triggers pass. Running it is up to the fight, as this crate holds no state.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod assertions;
mod character_states;
mod clipboard_controller_reader;
mod clipboard_parameters;
mod clipboard_text;
mod controller_kind;
mod controller_reader;
mod count_test;
mod effect_controller_reader;
mod effect_parameters;
mod helper_controller_reader;
mod helper_parameters;
mod hit_controller_reader;
mod hit_definition_parameters;
mod hit_flags;
mod letters;
mod markers;
mod move_analysis;
#[cfg(test)]
mod move_analysis_tests;
mod named_effects;
mod opponent_states;
mod parameter_reader;
mod parameter_tables;
mod persistence;
mod physics;
mod requirements;
mod role_truth;
mod state_controller;
mod state_definition;
mod state_error;
mod variable_test;
mod who_plays;

pub use assertions::{Assertion, Assertions};
pub use character_states::{CharacterStates, StateFileCursor, StatesBuilder, NEGATIVE_STATE_NUMBERS};
pub use clipboard_parameters::ClipboardParameters;
pub use clipboard_text::{ClipboardText, ClipboardValue, MOST_CLIPBOARD_VALUES};
pub use controller_kind::{
    AnimationChange, AxisParameters, BindParameters, BindPoint, ControllerKind, HitByParameters, HitFallSetParameters,
    HitOverrideParameters, LifeAddParameters, PauseParameters, PlaySoundParameters, ScreenBoundParameters,
    SoundPanParameters, SoundReference, StateChange, StateTypeChange, SuperPauseParameters, TargetDropParameters,
    VariableKind, VariableRangeWrite, VariableWrite, WidthParameters, ZoomParameters,
};
pub use count_test::{CountTest, Counted};
pub use effect_parameters::{
    ActionReference, ActionSource, AfterImageParameters, AngleDrawParameters, DustParameters,
    EnvironmentColorParameters, ExplodParameters, ExplodSpace, ExpressionTriple, ForceFeedbackParameters,
    GameAnimationParameters, PaletteEffectParameters, PaletteRemapParameters, PositionType, ProjectileParameters,
    Shadow, ShakeParameters, TransParameters, Transparency, Waveform,
};
pub use helper_parameters::{
    DestroySelfParameters, FamilyBindParameters, HelperParameters, HelperSizeParameters, HelperType,
};
pub use hit_definition_parameters::{
    AffectedTeam, ExpressionPair, HitAnimationType, HitDefinitionParameters, HitType, PriorityClass, SparkReference,
};
pub use hit_flags::{HitFlags, HitTarget};
pub use markers::{MarkerAnalysis, MarkerAtom, MarkerEntry, MarkerEntryWay, MarkerLife, MarkerRule};
pub use move_analysis::{
    Changes, CommandTransition, ControlAfter, HitSummary, MoveAnalysis, NegativeStateController, ProjectileSummary,
    StateExit, StateSummary, Timing, UnreachedEntry,
};
pub use named_effects::NamedEffects;
pub use opponent_states::{
    OpponentStateCondition, OpponentStateReader, OpponentStateUnread, OpponentStates, MOST_RANGES_OF_A_CONDITION,
};
pub use persistence::Persistence;
pub use physics::Physics;
pub use requirements::{DistanceMeasure, OwnVariable, ReadWays, Requirements, StateRange, StateTypes};
pub use role_truth::{RoleTruth, HIGHEST_LEVEL, LEVEL_COUNT};
pub use state_controller::StateController;
pub use state_definition::StateDefinition;
pub use state_error::StateError;
pub use variable_test::{Comparison, VariableTest};
