//! The select cache: a file of this engine's that holds what the select and versus screens show
//! of every character, so a game whose characters are far away, on the web, loads those screens
//! with one download.
//!
//! It is only a faster way to load select and versus: the game works the same without it. A
//! motif names it as `[Files] select.cache`, which 1.1 ignores. It is used as a whole
//! only while it matches the game: made from the same `select.def` bytes, for the same language,
//! and from every sprite the motif's portraits name.
//! A stale one is ignored as a whole. A character of `select.def` it doesn't hold, such as one
//! added after it was made, is read from its own files, as without it.
//!
//! - [`SelectCache`]: the file, read, with [`CachedCharacter`] for each character it holds.
//! - [`SelectCacheWriter`]: makes the file, for the tool that writes it.
//! - [`SelectFileHash`]: the SHA-256 of the `select.def` it was made from.
//! - [`make_game_select_cache`]: the select cache of a whole game, from its files, for the tools
//!   that write one.
//!
//! # The file, version 5
//!
//! Text, then a NUL byte, then an SFF v2 sprite file to the end:
//!
//! ```text
//! ; retro-mugen select cache: a faster way to load the select and versus screens. ...
//! [Select Cache]
//! version = 5
//! select.sha256 = 5f2c…   (64 hexadecimal digits, lowercase)
//! language = "en"
//! portraits = 9000,0, 9000,1
//!
//! [Character]
//! definition = "chars/kfm/kfm.def"
//! sprite = "kfm.sff"
//! name = "Kung Fu Man"
//! local.width = 320
//! palette.keymap = 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11
//! palettes = 63
//! palette.defaults = 0, 1, 2, 3
//! intro.storyboard = "intro.def"
//! ending.storyboard = "ending.def"
//! portraits = 9000,0, 9000,1
//! ```
//!
//! The text is read with the `mugen-text` helpers. `[Select Cache]` comes first and holds the
//! version, the SHA-256 of the `select.def` bytes the file was made from, `mugen.cfg`'s language it
//! was made for, and as `portraits` the sprites its motif's portraits name
//! ([`PortraitSprites::read_before_a_fight`](crate::PortraitSprites::read_before_a_fight)). Each
//! `[Character]` holds every field of a [`SelectCharacter`]: `definition` is its `.def` path
//! exactly as `select.def` names it once normalised, which is what a character is found by, case
//! included; `sprite`, `intro.storyboard` and `ending.storyboard` are as written in the `.def`, and
//! absent when it has none; `name` is written between quotes with its escapes; `palettes` has one
//! bit per palette, those its `[Files]` names and those its SFF v2 sprite file lists in group 1;
//! `palette.defaults` lists the character's default palettes as its `.def` writes them, each from
//! 0, and a cache without it reads as the first palette alone. Its `portraits` lists those of the
//! header's that its sprite file has, so one not there is known to be missing.
//!
//! The sprite file holds the portraits, each decoded as the engine decodes it from the
//! character's own sprite file and stored on a palette of its own. The `n`-th sprite `portraits`
//! lists of the `c`-th `[Character]`, both from 0, is sprite `c, n`. Every offset of an SFF v2
//! file counts from the file's start, so it reads from where the NUL byte leaves it.
//!
//! The same characters and sprites, given in the same order, always make the same bytes.

mod cached_character;
mod game_select_cache;
mod index_keys;
mod select_cache_error;
mod select_cache_file;
mod select_cache_writer;
mod select_file_hash;

pub use cached_character::CachedCharacter;
pub use game_select_cache::{make_game_select_cache, GameSelectCache, SELECT_CACHE_FILE_NAME};
pub use select_cache_error::SelectCacheError;
pub use select_cache_file::{SelectCache, SELECT_CACHE_VERSION};
pub use select_cache_writer::{CachedPortrait, SelectCacheWriter};
pub use select_file_hash::SelectFileHash;

#[cfg(test)]
mod tests;
