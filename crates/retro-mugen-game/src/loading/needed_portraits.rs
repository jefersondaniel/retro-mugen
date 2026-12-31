//! [`NeededPortraits`]: whose large portraits the screen shown needs, and in which places.

use mugen_screens::{CharacterReference, LargePortraitPlace, LargePortraitPlaces};

/// Whose large portrait each place shows, or is about to: under the first player's cursor, that
/// is the first player's face and side of the versus screen, and not the second player's, as each
/// place can show another part of the character's sprite.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct NeededPortraits {
    /// By [`LargePortraitPlace::index`].
    characters: [Option<CharacterReference>; LargePortraitPlace::COUNT],
    /// Whether no other will be needed before the match, so that every other can be let go of.
    /// Otherwise a few are kept, for a cursor that comes back.
    pub(super) no_others: bool,
}

impl NeededPortraits {
    /// These, with `character` in `place`.
    pub fn with(mut self, place: LargePortraitPlace, character: Option<CharacterReference>) -> Self {
        self.characters[place.index()] = character;
        self
    }

    /// These, and whether every other portrait can be let go of.
    pub fn with_no_others(self, no_others: bool) -> Self {
        Self { no_others, ..self }
    }

    /// The places that need `character`.
    pub fn places_of(&self, character: CharacterReference) -> LargePortraitPlaces {
        LargePortraitPlace::ALL
            .into_iter()
            .filter(|place| self.characters[place.index()] == Some(character))
            .collect()
    }

    /// Each character needed, once, those on the select screen first.
    pub(super) fn each_character(self) -> impl Iterator<Item = CharacterReference> {
        (0..self.characters.len()).filter_map(move |index| {
            let character = self.characters[index]?;
            let first = !self.characters[..index].contains(&Some(character));
            first.then_some(character)
        })
    }
}
