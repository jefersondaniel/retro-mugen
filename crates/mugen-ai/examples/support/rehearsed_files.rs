//! Characters read from disk as a game has them for its computer players: with the move catalog
//! their files give, and with what a rehearsal measured of them in that. A game hands both to a
//! background worker; here they are worked out on the spot.

use std::path::Path;

use mugen_characters::CharacterData;

use crate::fight_files::{CharacterText, DiskFiles};

/// `text` for a game `game_width` wide, with the move catalog its files give and nothing
/// measured: for whoever measures the rehearsal itself.
pub fn cataloged(text: CharacterText, game_width: u32) -> Result<CharacterData, String> {
    let mut data = text.compile(game_width)?;
    data.catalog_moves(game_width);
    Ok(data)
}

/// `text` for a game `game_width` wide, with its move catalog and what a rehearsal measured.
pub fn rehearsed(text: CharacterText, game_width: u32) -> Result<CharacterData, String> {
    let mut data = cataloged(text, game_width)?;
    mugen_ai::rehearse_moves(&mut data, game_width);
    Ok(data)
}

/// The character of `definition` in `game`, rehearsed for a game `game_width` wide.
pub fn read_character(game: &Path, definition: &Path, game_width: u32) -> Result<CharacterData, String> {
    rehearsed(CharacterText::read(&DiskFiles, game, definition)?, game_width)
}
