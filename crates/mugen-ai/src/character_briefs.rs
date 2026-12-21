//! [`CharacterBriefs`]: the brief of each of a fight's characters, prepared once from its
//! catalog when that catalog is final, and [`BriefedCatalog`], a catalog lent with its brief.
//!
//! A brief is worked out from a catalog alone ([`CharacterBrief::of`]), and once a character's
//! rehearsal has put what it measured into its catalog, nothing changes either. So it is worked
//! out then, beside the catalog, and never on a tick: whoever holds a fight's characters holds
//! their briefs too, by the same index, and lends both to its computer players on each tick, as
//! the fight's data is lent. A computer player keeps no brief of its own, only which catalog
//! each one it was lent came from, which is how it notices a character that takes another's
//! place: survival's next opponent, the next member of a team in turns, another training dummy.
//!
//! The briefs are no part of what a rollback saves: like the characters they come from, they
//! are the same whichever tick a fight goes back to.

use mugen_characters::MoveCatalog;
use mugen_fight::FightData;

use crate::CharacterBrief;

/// A character's catalog, as it is final, with the brief prepared from it: what a computer
/// player is lent of a character on a tick.
#[derive(Clone, Copy, Debug)]
pub struct BriefedCatalog<'a> {
    pub moves: &'a MoveCatalog,
    pub brief: &'a CharacterBrief,
}

impl<'a> BriefedCatalog<'a> {
    /// `moves` with `brief`, which was prepared from them: a brief of another catalog is a
    /// mistake of whoever prepared it, which a tick doesn't mend. It is asserted where debug
    /// assertions are on, as in tests: the look at the catalog's digest, made on every tick
    /// for every seat and each catalog it is lent, is a cost the slowest devices would pay
    /// for a mistake made once, where the briefs are prepared.
    pub fn new(moves: &'a MoveCatalog, brief: &'a CharacterBrief) -> Self {
        debug_assert_eq!(
            brief.digest,
            moves.digest(),
            "a brief lent with the catalog it was prepared from"
        );
        Self { moves, brief }
    }
}

/// The briefs of a fight's characters, by the index its players know them by.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CharacterBriefs {
    by_character: Vec<CharacterBrief>,
}

impl CharacterBriefs {
    /// The brief of each of `catalogs`, in their order, which is the characters': each worked
    /// out now, so the catalogs are to be final, their rehearsals' measurements in.
    pub fn of<'a>(catalogs: impl IntoIterator<Item = &'a MoveCatalog>) -> Self {
        Self {
            by_character: catalogs.into_iter().map(CharacterBrief::of).collect(),
        }
    }

    /// The briefs of the characters of `data`, as they are now.
    pub fn of_fight(data: &FightData) -> Self {
        Self::of(data.characters.iter().map(|character| &character.moves))
    }

    /// Takes `brief` for the character at `index`, which another has just taken the place of,
    /// as a member of survival's team does in its seat.
    pub fn put(&mut self, index: usize, brief: CharacterBrief) {
        self.by_character[index] = brief;
    }

    /// The character at `index`, whose catalog is `moves`, lent with its brief.
    pub fn lend<'a>(&'a self, index: usize, moves: &'a MoveCatalog) -> BriefedCatalog<'a> {
        BriefedCatalog::new(moves, &self.by_character[index])
    }

    /// The brief of the catalog whose digest is `digest`, when one of the characters has it.
    pub fn with_digest(&self, digest: u64) -> Option<&CharacterBrief> {
        self.by_character.iter().find(|brief| brief.digest == digest)
    }
}
