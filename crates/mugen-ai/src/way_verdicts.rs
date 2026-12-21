//! [`WayVerdicts`]: what each of its character's ways comes to in a computer player's fight, as
//! [`MoveCatalog::verdict_of`] gives it, kept for its ways' conditions and worked out again only
//! when something they go by changes.
//!
//! A way's condition goes by who plays each side, by the variables its player's character wrote by
//! who plays, and by the state the opponent is seen in ([`FightFacts`]). Those change seldom, the
//! opponent's state on the ticks it is seen to go into another, and nothing else moves a verdict.
//! So each condition's verdict is worked out on a tick its facts changed, two bits of it kept for
//! each of the first [`MOST_KEPT_CONDITIONS`], and every candidate of every decision, on every
//! route to a press, reads it there. A catalog with more conditions has the rest worked out where
//! they are asked, by the same function. Most ways ask nothing of the fight, and are read as
//! holding with no look at anything.

use mugen_characters::{ConditionVerdict, FightFacts, MoveCatalog, MoveWay, WayVerdict};

/// How many of a catalog's way conditions have their verdict kept.
pub const MOST_KEPT_CONDITIONS: usize = 64;
/// How many bits one condition's verdict is kept in: four values.
const BITS_PER_VERDICT: usize = 2;
const VERDICTS_PER_WORD: usize = u64::BITS as usize / BITS_PER_VERDICT;
const KEPT_WORDS: usize = MOST_KEPT_CONDITIONS / VERDICTS_PER_WORD;
const VERDICT_MASK: u64 = (1 << BITS_PER_VERDICT) - 1;

/// What each kept condition comes to, by the facts it was worked out with.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WayVerdicts {
    /// The facts the verdicts were worked out with, and the digest of the catalog whose
    /// conditions they are: none, before any were.
    facts: FightFacts,
    digest: Option<u64>,
    kept: [u64; KEPT_WORDS],
}

impl WayVerdicts {
    /// Verdicts worked out with nothing: every condition holds. For whoever weighs a decision
    /// with no fight, of a catalog whose ways ask nothing of one.
    pub const NONE: Self = Self {
        facts: FightFacts {
            own_level: 0,
            enemies: [None; mugen_characters::MOST_ENEMIES],
            tests_held: mugen_characters::RoleTestsHeld::NONE,
            counts_held: mugen_characters::CountTestsHeld::NONE,
        },
        digest: None,
        kept: [0; KEPT_WORDS],
    };

    /// The verdicts of `catalog`'s conditions in a fight that answers `facts`, worked out again
    /// only where those or the catalog changed.
    pub fn update(&mut self, catalog: &MoveCatalog, facts: FightFacts) {
        let digest = Some(catalog.digest());
        if self.digest == digest && self.facts == facts {
            return;
        }
        self.facts = facts;
        self.digest = digest;
        self.kept = [0; KEPT_WORDS];
        let count = catalog.way_conditions().len().min(MOST_KEPT_CONDITIONS);
        for place in 0..count {
            let code = code_of(catalog.condition_verdict(place as u16, &facts));
            self.kept[place / VERDICTS_PER_WORD] |= code << (place % VERDICTS_PER_WORD * BITS_PER_VERDICT);
        }
    }

    /// The facts the verdicts go by.
    pub fn facts(&self) -> &FightFacts {
        &self.facts
    }

    /// What `way`, of `catalog`, comes to: [`MoveCatalog::verdict_of`] with the facts kept.
    pub fn of(&self, catalog: &MoveCatalog, way: &MoveWay) -> WayVerdict {
        WayVerdict::of(self.condition_of(catalog, way.condition), way.left_unread())
    }

    /// What `condition`, one of `catalog`'s or none, comes to.
    fn condition_of(&self, catalog: &MoveCatalog, condition: Option<u16>) -> ConditionVerdict {
        match condition {
            None => ConditionVerdict::Holds,
            Some(index) if (index as usize) < MOST_KEPT_CONDITIONS => {
                let place = index as usize;
                let word = self.kept[place / VERDICTS_PER_WORD];
                verdict_of_code(word >> (place % VERDICTS_PER_WORD * BITS_PER_VERDICT) & VERDICT_MASK)
            }
            Some(index) => catalog.condition_verdict(index, &self.facts),
        }
    }

    /// Whether its player may press for a way of `catalog` that asks nothing unread but
    /// `condition`, as the way out of a fall its files spell out does.
    pub fn condition_may_press(&self, catalog: &MoveCatalog, condition: Option<u16>) -> bool {
        WayVerdict::of(self.condition_of(catalog, condition), None).may_be_pressed()
    }

    /// Whether its player may press for `way` now.
    pub fn may_press(&self, catalog: &MoveCatalog, way: &MoveWay) -> bool {
        self.of(catalog, way).may_be_pressed()
    }

    /// Whether `way` may come out of buttons pressed now, as far as anything says.
    pub fn may_come_out(&self, catalog: &MoveCatalog, way: &MoveWay) -> bool {
        self.of(catalog, way).may_come_out()
    }
}

/// The two bits a verdict is kept in: holding is none set, so verdicts never worked out hold.
const fn code_of(verdict: ConditionVerdict) -> u64 {
    match verdict {
        ConditionVerdict::Holds => 0,
        ConditionVerdict::NotNow => 1,
        ConditionVerdict::Withheld => 2,
        ConditionVerdict::Impossible => 3,
    }
}

const fn verdict_of_code(code: u64) -> ConditionVerdict {
    match code {
        0 => ConditionVerdict::Holds,
        1 => ConditionVerdict::NotNow,
        2 => ConditionVerdict::Withheld,
        _ => ConditionVerdict::Impossible,
    }
}
