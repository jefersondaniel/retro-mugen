//! [`FightCharacters`]: every character a fight holds, by the index players know them by.

use std::ops::Index;

use mugen_characters::CharacterData;

use crate::MOST_CHARACTERS;

/// Every character of a fight, both teams', in a table of fixed room, so that making it for a
/// tick allocates nothing. A player knows its character, and the one whose states or actions it
/// runs, by their index here. The same character on two sides can be twice in it.
#[derive(Clone, Copy)]
pub struct FightCharacters<'a> {
    /// Past the last character, nothing.
    characters: [Option<&'a CharacterData>; MOST_CHARACTERS],
    /// How many there are, from the first.
    count: usize,
}

impl<'a> FightCharacters<'a> {
    /// `characters`, by their order: the first has index 0. There can be up to
    /// [`MOST_CHARACTERS`].
    pub fn new(characters: impl IntoIterator<Item = &'a CharacterData>) -> Self {
        let mut table = [None; MOST_CHARACTERS];
        let mut count = 0;
        for (index, character) in characters.into_iter().enumerate() {
            assert!(index < MOST_CHARACTERS, "at most {MOST_CHARACTERS} characters");
            table[index] = Some(character);
            count += 1;
        }
        Self {
            characters: table,
            count,
        }
    }

    /// The character at `index`, which a player of the fight points at.
    pub fn get(&self, index: usize) -> &'a CharacterData {
        self.characters[index].expect("a character at each index a player points at")
    }

    /// Every character, in index order. It goes through as many as there are rather than the
    /// whole table, so that the compiler doesn't unroll a pass for each of the table's places
    /// into a tick's code.
    pub fn iter(&self) -> impl Iterator<Item = &'a CharacterData> + '_ {
        self.characters[..self.count].iter().flatten().copied()
    }

    /// How many cells a player needs to run the states of any of them: a state another
    /// character gives keeps its persistence where that character's layout puts it.
    pub fn most_cells(&self) -> usize {
        self.iter()
            .map(|character| character.states.cell_count())
            .max()
            .unwrap_or_default()
    }
}

impl Index<usize> for FightCharacters<'_> {
    type Output = CharacterData;

    fn index(&self, index: usize) -> &CharacterData {
        self.get(index)
    }
}
