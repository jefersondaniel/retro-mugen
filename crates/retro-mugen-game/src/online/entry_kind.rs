//! [`EntryKind`]: what part of a game an entry of its manifest stands for.

/// What part of a game a [`ManifestEntry`](super::ManifestEntry) stands for. Entries are sorted
/// by kind in this order, then by name.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum EntryKind {
    /// `select.def`: the order of its characters and stages is what a match's choices point at.
    Roster,
    /// A character, by the path of its `.def`.
    Character,
    /// A stage, by the path of its `.def`.
    Stage,
    /// `fight.def`, and what else of the fight screen a fight computes with.
    FightScreen,
    /// The settings of `mugen.cfg` a fight reads.
    Rules,
}

impl EntryKind {
    pub const ALL: [EntryKind; 5] = [
        EntryKind::Roster,
        EntryKind::Character,
        EntryKind::Stage,
        EntryKind::FightScreen,
        EntryKind::Rules,
    ];

    /// How the manifest's text writes it.
    pub fn word(self) -> &'static str {
        match self {
            EntryKind::Roster => "roster",
            EntryKind::Character => "character",
            EntryKind::Stage => "stage",
            EntryKind::FightScreen => "fight-screen",
            EntryKind::Rules => "rules",
        }
    }

    /// The kind `word` writes, if any.
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.word() == word)
    }
}
