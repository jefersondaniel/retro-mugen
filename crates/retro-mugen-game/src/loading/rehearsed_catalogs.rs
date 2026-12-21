//! [`RehearsedCatalogs`]: the move catalogs of the characters rehearsed so far in a run of the
//! game, with what their rehearsals measured in them.
//!
//! A rehearsal takes a character through its moves in a fight of its own, which is some
//! thousands of ticks. What it measures depends on the character and on nothing else, so it
//! is done once: the next fight the character is read for takes its catalog from here.

use mugen_characters::MoveCatalog;

/// What tells one rehearsed character from every other.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RehearsalKey {
    /// The path of the character's definition file: two characters may share a name.
    pub definition: String,
    /// The digest of the catalog its files give: other files at the same path are another
    /// character.
    pub digest: u64,
    /// The width of the game it was read for, which its catalog counts in.
    pub game_width: u32,
}

/// The catalogs of the characters rehearsed so far.
#[derive(Default)]
pub struct RehearsedCatalogs {
    /// Whether characters go without a rehearsal: their fights start on what their files say.
    off: bool,
    kept: Vec<(RehearsalKey, MoveCatalog)>,
}

impl RehearsedCatalogs {
    /// Whether a character read for a fight is rehearsed before it.
    pub fn rehearses(&self) -> bool {
        !self.off
    }

    /// A host that can't afford rehearsals says so: every fight then starts on what the
    /// characters' files say, and on nothing kept here.
    pub fn set_rehearsing(&mut self, rehearses: bool) {
        self.off = !rehearses;
    }

    /// The rehearsed catalog of the character `key` tells, when it was rehearsed in this run.
    pub fn of(&self, key: &RehearsalKey) -> Option<&MoveCatalog> {
        if self.off {
            return None;
        }
        self.kept
            .iter()
            .find(|(kept, _)| kept == key)
            .map(|(_, catalog)| catalog)
    }

    /// Keeps `catalog`, rehearsed, for the character `key` tells.
    pub fn keep(&mut self, key: RehearsalKey, catalog: MoveCatalog) {
        match self.kept.iter_mut().find(|(kept, _)| *kept == key) {
            Some((_, kept)) => *kept = catalog,
            None => self.kept.push((key, catalog)),
        }
    }

    /// How many characters' catalogs are kept.
    pub fn count(&self) -> usize {
        self.kept.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(definition: &str) -> RehearsalKey {
        RehearsalKey {
            definition: definition.to_string(),
            digest: 1,
            game_width: 320,
        }
    }

    #[test]
    fn a_kept_catalog_is_the_one_of_its_own_character_alone() {
        let mut catalogs = RehearsedCatalogs::default();
        assert!(catalogs.rehearses());
        catalogs.keep(key("chars/one/one.def"), MoveCatalog::default());
        assert!(catalogs.of(&key("chars/one/one.def")).is_some());
        assert!(catalogs.of(&key("chars/two/two.def")).is_none(), "another character");
        let other_files = RehearsalKey {
            digest: 2,
            ..key("chars/one/one.def")
        };
        assert!(catalogs.of(&other_files).is_none(), "other files at the same path");
        let other_width = RehearsalKey {
            game_width: 1280,
            ..key("chars/one/one.def")
        };
        assert!(catalogs.of(&other_width).is_none(), "read for a game of another width");
        catalogs.keep(key("chars/one/one.def"), MoveCatalog::default());
        assert_eq!(catalogs.count(), 1, "kept again, it takes the place of the first");
    }

    #[test]
    fn a_host_that_doesnt_rehearse_is_given_nothing_kept() {
        let mut catalogs = RehearsedCatalogs::default();
        catalogs.keep(key("chars/one/one.def"), MoveCatalog::default());
        catalogs.set_rehearsing(false);
        assert!(!catalogs.rehearses());
        assert!(catalogs.of(&key("chars/one/one.def")).is_none());
    }
}
