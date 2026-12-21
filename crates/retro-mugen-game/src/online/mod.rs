//! What online play matches people on: the same engine version and the same game data.
//!
//! - [`engine_version`]: the build, release and commit, unknown when the build can't tell its
//!   commit; and [`match_key`], the key a match is looked for with.
//! - [`GameManifest`]: one [`ManifestEntry`] per character, per stage, for the roster, the fight
//!   screen and the rules, each the SHA-256 of the files a fight is parsed from; its
//!   [`GameManifest::digest`] is the game data digest. Sprites, sounds, fonts and the motif's
//!   other screens are not in it.
//! - [`GameManifestLoader`]: the manifest from `data/online.manifest`, or worked out from the
//!   game's files through the file cache, a few files a poll.
//! - [`MatchEntriesLoader`]: the entries of one match's characters, stage, fight screen and
//!   rules, worked out by the same code from what the cache gives now, to check before tick 0.
//! - [`OnlineFight`]: the fight under a rollback session, each tick, new or run again, through
//!   the one path offline play takes; [`FightSimulation`] is the fight as the session sees it,
//!   and [`OnlineCombat`] what the combat screen holds of it. The match is over once the tick it
//!   ended on is settled ([`MatchEnd`]).
//! - Online play in the game's flow: the title's Online item, the online menu, a room or the
//!   queue, the select screen in its online arrangement, loading, the fight under its session,
//!   the result and what comes after. Its screens are [`OnlineScreen`]s, each drawn from its
//!   [`OnlineView`]; the select, versus, fight and win screens are the game's own, with
//!   [`OnlineSeating`] in its state.
//! - [`OnlineStatisticsReading`]: what the line along the bottom of an online fight says when the
//!   options' Online Statistics is on, from two [`OnlineStatisticsSample`]s a program took.
//! - [`OnlineClock`]: a host's clock, finer than a frame, which online play's clock follows when
//!   the host gives one, so that the time a datagram waits inside the program counts as held in
//!   the round trip the peer measures.
//! - What a program without screens builds a match from, as the game does: [`OnlineRules`],
//!   [`describe_match`], [`match_parameters`], [`starting_fight`], [`starting_digest`],
//!   [`loaded_digests`], [`pick_of`] and [`character_of`].

mod engine_version;
mod entry_digest;
mod entry_hasher;
mod entry_kind;
mod entry_step;
mod fight_simulation;
mod game_layout;
mod game_manifest;
mod game_manifest_loader;
mod hashing_allowance;
mod manifest_entry;
mod match_entries_loader;
mod online_combat;
mod online_fight;
mod online_match;
mod online_messages;
mod online_play;
mod online_rules;
mod online_screen;
mod online_seating;
mod online_statistics_reading;
mod online_texts;
mod online_view;
mod out_of_sync_report;
mod play_clock;
mod room_code_entry;
mod shipped_manifest;

pub use engine_version::{engine_version, match_key};
pub use entry_digest::{EntryDigest, MalformedEntryDigest, ENTRY_DIGEST_LENGTH};
pub use entry_kind::EntryKind;
pub use fight_simulation::{state_digest, FightSaved, FightSimulation, FightTimeline, MatchEnd};
pub use game_layout::{rules_text, GameLayout};
pub use game_manifest::GameManifest;
pub use game_manifest_loader::GameManifestLoader;
pub use hashing_allowance::BYTES_HASHED_PER_POLL;
pub use manifest_entry::{EntryContents, ManifestEntry, FIGHT_SCREEN_ENTRY_NAME, ROSTER_ENTRY_NAME, RULES_ENTRY_NAME};
pub use match_entries_loader::{MatchEntries, MatchEntriesLoader, SEAT_ORDERED_ENTRIES};
pub use online_combat::OnlineCombat;
pub use online_fight::OnlineFight;
pub use online_match::{
    character_of, describe_match, fight_seed, loaded_digests, match_parameters, match_paths, match_result, palette_of,
    pick_of, quick_match_stage, resolve_palettes, starting_digest, starting_fight,
};
pub use online_messages::{end_lines, failure_lines, out_of_sync_lines, refusal_lines};
pub(crate) use online_play::OnlinePlay;
pub use online_rules::OnlineRules;
pub use online_screen::{
    OnlinePage, OnlineScreen, OnlineScreenAction, AFTER_ITEMS, LEAVE_MATCH_ITEMS, MENU_ITEMS, NOTICE_ITEMS,
};
pub use online_seating::{OnlineChange, OnlineSeating, LOCAL_DEVICE};
pub use online_statistics_reading::{OnlineStatisticsReading, OnlineStatisticsSample, StatisticsLines};
pub use online_texts::PLAYER_NAME;
pub use online_view::{CodeEntryView, OnlineView, ROOM_CODE_DIGITS};
pub use out_of_sync_report::out_of_sync_report;
pub use play_clock::OnlineClock;
pub use room_code_entry::RoomCodeEntry;
pub use shipped_manifest::SHIPPED_MANIFEST_PATH;

#[cfg(test)]
mod tests;
