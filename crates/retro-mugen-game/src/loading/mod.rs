//! Loads what the first screens need, a little more each frame, through
//! the [`FileCache`](mugen_file_system::FileCache). Only the files these
//! screens use are requested.
//!
//! Loading is a tree of [`LoadStep`]s. A step never blocks: each frame it
//! is polled, uses the files that have arrived, requests the ones it lacks
//! and answers [`Progress::Waiting`] or [`Progress::Done`]. Steps that
//! depend on each other run one after the other; steps that don't are
//! polled in the same frame, so their files travel together.
//!
//! ```text
//! MotifLoader
//! ├─ ConfigStep          data/mugen.cfg (defaults when missing)
//! ├─ MotifStep           the motif it names, else data/system.def
//! ├─ StoryboardStep      logo .def, then its sprite + sound files   ┐ side
//! └─ TitleStep           sprites + sounds + the screens' fonts      ┘ by side
//!    └─ OptionsFontStep  the options screen's fonts
//! ```
//!
//! Choosing versus mode starts two more, which live as long as the versus session
//! does:
//!
//! ```text
//! SessionLoader          select.def, then every .def it names       before select
//! PortraitLoader         the portraits, a part of each file at a time  during select
//! ```
//!
//! When the motif names a select cache, the session loader fetches it beside
//! `select.def`. While it matches, the characters it holds are read from it, with no `.def`
//! fetched, and the portrait loader decodes their portraits from it, with no sprite file read.
//!
//! The versus screen starts one more, whose result lives until the fight ends:
//!
//! ```text
//! FightLoader            the stage's .def and fight.def, side by side, then
//!                        their sprite files and the fonts the fight screen uses
//! ├─ CharacterLoader     each chosen character's .def, .air and .cns, its sprite
//! │                      file, the sprites read before the fight, and
//! │                      its palettes
//! └─ MoveCatalogStep     each character's move catalog, then its rehearsal
//!                        unless the run already rehearsed it, both asked of
//!                        the MoveCatalogDesk and worked out on the host's
//!                        background workers: the fight waits for all of them
//! ```
//!
//! In survival, a member of the computer's team drawn during the fight is read into its seat of
//! the fight's characters while the fight goes on:
//!
//! ```text
//! SeatLoader             the member's characters, each through a CharacterLoader
//! ```
//!
//! Three questions are answered in three separate places:
//! - **What** a screen needs: [`TitleNeeds`] and [`LogoNeeds`] read it from
//!   the motif before anything is requested.
//! - **Where** a file may be: each [`FileNeed`] carries its candidate paths,
//!   worked out once from the search paths (motif folder, content root,
//!   `data/`, and `font/` for fonts).
//! - **How** its bytes become data: a [`FileFormat`] strategy per kind of
//!   file. Its `KEEPS_BYTES` says whether the data still needs the bytes;
//!   text files and fonts are released from the cache once read.
//!
//! What happens when a file can't be used is the need's [`WhenMissing`]
//! policy: `Fail` stops loading, `Skip` leaves the file out, and `Fallback`
//! leaves it to its owner's stand-in. A fetch that failed (as opposed to a
//! file that is not there) always stops loading.
//!
//! A search's places are optional requests, so the host warns of none it
//! passes; the search tells of a file found nowhere once, with every place
//! it looked in, as its error or as a file left out.
//!
//! Each step lives in a [`Slot`] (not started, loading, loaded); when
//! loading ends every result moves out of its slot into
//! [`MotifResources`], and the loader is dropped.

mod background_job;
mod background_work;
mod cached_portrait_reader;
mod character_loader;
mod character_sprite_source;
mod fight_loader;
mod fight_sprite_allowance;
mod file_format;
mod file_step;
mod font_step;
mod listed_palettes_read;
mod load_error;
mod motif_loader;
mod move_catalog_desk;
mod move_catalog_step;
mod move_catalog_work;
mod needed_portraits;
mod needs;
mod options_font_step;
mod output;
mod portrait_loader;
mod rehearsal_work;
mod rehearsed_catalogs;
mod seat_loader;
mod select_cache_outcome;
mod select_outcomes;
mod session_loader;
mod sprite_file_read;
mod step;
mod storyboard_step;
mod title_step;

pub use background_job::{BackgroundJob, BackgroundResult, JobTag, JobUnderWay};
pub use background_work::{BackgroundWork, Rehearsed, WorkedOut};
pub(crate) use character_loader::common_states_candidates;
pub use character_loader::{
    first_frame, first_frames, CharacterLoader, CharacterShown, CharacterSprites, LoadedCharacter,
};
pub use character_sprite_source::{CharacterSpriteSource, DecodedSprite, SpriteFootprint};
pub use fight_loader::{fight_members, FightLoader, FightResources, FightSprites, LoadedFight};
pub use fight_sprite_allowance::FIGHT_SPRITE_BYTES;
pub use file_format::{
    ActionsFormat, CharacterDefinitionFormat, ConfigFormat, FightScreenFormat, FileFormat, FontFileContents,
    FontFormat, FontSpritesFormat, LoadedConfig, MotifFormat, PaletteFormat, SoundFormat, SpriteFormat, StageFormat,
    StoryboardFormat, TextFormat, TrueTypeFormat,
};
pub use file_step::{FileNeed, FileStep, WhenMissing};
pub use font_step::{FontNeed, FontStep};
pub use load_error::LoadError;
pub use motif_loader::{MotifLoader, MotifResources};
pub use move_catalog_desk::{DeskCounters, MoveCatalogDesk};
pub use move_catalog_step::MoveCatalogStep;
pub use move_catalog_work::MoveCatalogWork;
pub use needed_portraits::NeededPortraits;
pub use needs::{LogoNeeds, OptionsFontNeeds, TitleNeeds};
pub use options_font_step::{OptionsFontStep, OptionsFonts};
pub(crate) use output::motif_space;
pub use output::output_size;
pub use portrait_loader::{HeldLargePortraits, PortraitChange, PortraitKind, PortraitLoader};
pub use rehearsal_work::RehearsalWork;
pub use rehearsed_catalogs::{RehearsalKey, RehearsedCatalogs};
pub use seat_loader::{LoadedSeat, SeatCharacter, SeatLoader};
pub use select_cache_outcome::SelectCacheOutcome;
pub use select_outcomes::{NamedAs, NamingLines, ReportedSelectOutcomes, SelectOutcome, SelectProblem};
pub use session_loader::{SessionLoader, VersusSession};
pub use step::{LoadStep, Progress, Slot};
pub use storyboard_step::{Storyboard, StoryboardStep};
pub use title_step::{TitleFiles, TitleStep};
