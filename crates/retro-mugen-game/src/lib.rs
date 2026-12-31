//! The retro-mugen game without its host engine.
//!
//! [`RetroMugenGame`] owns every state; [`GameState`] is the part that decides what happens
//! next. The host:
//! 1. fetches the files in [`RetroMugenGame::files`] that loading asks for;
//! 2. calls [`RetroMugenGame::update`] once per frame, with the frame's duration
//!    and the buttons held;
//! 3. carries out the [`GameEvent`]s it returns;
//! 4. draws what [`RetroMugenGame::shown_screen`] shows.

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod clock;
mod combat_screen;
mod events;
mod fight_requests;
mod fight_tick;
mod followed_sounds;
mod game;
mod game_state;
mod integer_key_hasher;
pub mod loading;
mod memory_budget;
pub mod online;
mod play_log;
mod saved_settings;
mod screen;
mod shown_screen;
mod storyboard_screen;
mod survival_run;
mod victory_screen;

pub use clock::{per_second, TickClock, TickRate, TICK, TICKS_PER_SECOND};
pub use combat_screen::{CombatScene, CombatScreenEvent, CombatScreenState, DemoFight, SceneDefinitions};
pub use events::{FightSoundChannel, FightSoundPlay, GameEvent, PadRumble, SoundBank};
pub use fight_requests::{CarriedOutRequests, FightRequests, SoundRequest, TICKS_A_REQUEST_IS_REMEMBERED};
pub use fight_tick::FightTick;
pub use game::RetroMugenGame;
pub use game_state::{GameData, GameState, SessionChange};
pub use integer_key_hasher::{IntegerKeyHasher, IntegerKeyMap};
pub use loading::{
    first_frame, first_frames, output_size, BackgroundJob, BackgroundResult, BackgroundWork, CharacterShown,
    CharacterSpriteSource, CharacterSprites, DecodedSprite, DeskCounters, FightLoader, FightResources, FightSprites,
    HeldLargePortraits, JobTag, JobUnderWay, LoadError, MotifLoader, MotifResources, MoveCatalogDesk, MoveCatalogWork,
    NeededPortraits, OptionsFonts, PortraitChange, PortraitKind, PortraitLoader, RehearsalKey, RehearsalWork,
    Rehearsed, RehearsedCatalogs, SpriteFootprint, Storyboard, VersusSession, WorkedOut, FIGHT_SPRITE_BYTES,
};
pub use memory_budget::{MemoryBudget, GAME_MEMORY_BYTES};
pub use play_log::PlayLog;
pub use screen::Screen;
pub use shown_screen::ShownScreen;
pub use storyboard_screen::{StoryboardArrival, StoryboardKind, StoryboardScreen};
pub use survival_run::{SeatedMember, SurvivalRun};
pub use victory_screen::{AfterVictory, VictoryScreen};

#[cfg(test)]
mod tests;
