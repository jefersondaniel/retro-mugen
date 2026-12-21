//! Which character the bot picks: the one asked for, else the first of the roster its game has.

use mugen_screens::{CharacterReference, SelectData, SelectedCharacter};
use netplay::Pick;
use retro_mugen_game::online::{pick_of, GameManifest};

/// The palette the bot picks its character in: the first, what the A button gives.
const FIRST_PALETTE: u8 = 0;

/// The pick the bot sends: the character at `requested` in the roster, or the first the
/// game has when nothing was asked for. A character the game has is one the manifest has the
/// files of, as only those can be picked online.
pub fn own_pick(requested: Option<usize>, data: &SelectData, manifest: &GameManifest) -> Result<Pick, String> {
    let pick_at = |index: usize| {
        let character = SelectedCharacter {
            reference: CharacterReference(index),
            palette: FIRST_PALETTE,
        };
        pick_of(character, data, manifest)
    };
    let index = chosen_index(requested, data.characters.len(), |index| pick_at(index).is_some())?;
    Ok(pick_at(index).expect("the chosen character can be picked"))
}

/// The place in a roster of `length` characters to pick: `requested`, when the game has it, else
/// the first it has. `has` says whether the game has the character at a place.
pub fn chosen_index(requested: Option<usize>, length: usize, has: impl Fn(usize) -> bool) -> Result<usize, String> {
    match requested {
        Some(index) if index >= length => Err(format!("the roster has {length} characters; there's none at {index}")),
        Some(index) if !has(index) => Err(format!("the character at {index} of the roster can't be read")),
        Some(index) => Ok(index),
        None => (0..length)
            .find(|&index| has(index))
            .ok_or_else(|| "the roster has no character this game can read".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_character_asked_for_is_picked_when_the_game_has_it() {
        assert_eq!(chosen_index(Some(2), 3, |_| true), Ok(2));
        assert!(chosen_index(Some(1), 3, |index| index != 1).is_err());
        assert!(chosen_index(Some(3), 3, |_| true).is_err());
    }

    #[test]
    fn else_the_first_the_game_has() {
        assert_eq!(chosen_index(None, 3, |_| true), Ok(0));
        assert_eq!(chosen_index(None, 3, |index| index == 2), Ok(2));
        assert!(chosen_index(None, 3, |_| false).is_err());
        assert!(chosen_index(None, 0, |_| true).is_err());
    }
}
