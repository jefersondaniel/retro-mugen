//! [`CommitmentsSeen`]: the last things an enemy was seen to commit to, as they began.
//!
//! Each attack an enemy is seen to set about, on the ground or in the air, and each thing it
//! fires that came out of no attack of its body, is put in a ring as it begins: what kind of
//! commitment it is, which move ([`MoveKey`]), whether it was begun in the air, and the power
//! its side's bar was seen to show before it, late as everything of the enemy is read. One
//! commitment is one entry: what a body's attack fires is part of that attack, and a move that
//! displays another action without leaving its state is the move it was.
//!
//! The ring holds the last [`COMMITMENTS_KEPT`] and forgets the oldest as each new one comes
//! in, and nothing else: what is counted of it is counted from what it holds, every time.
//! It is what tells, for a kind of commitment in a situation, what this enemy actually uses
//! and how much of what it has it was seen to use once only. How often it fires lately is
//! what starts an [`ApproachPlan`](crate::ApproachPlan): the plan counts what came in since
//! it last looked.

use crate::{Commitment, MoveKey};

/// How many commitments are kept of one enemy: a starting policy, not a measured one. What is
/// told from the ring of moves the enemy has and wasn't seen to use stands on it directly:
/// with all of them of one kind and situation, the least share left for what wasn't seen is
/// one in this many and one more.
pub const COMMITMENTS_KEPT: usize = 32;

/// One thing an enemy was seen to begin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CommittedMove {
    pub identity: MoveKey,
    pub kind: Commitment,
    /// It was begun in the air.
    pub in_the_air: bool,
    /// The power the enemy's side's bar showed on the last tick it was seen before this
    /// began, in the points its character counts power in, at the precision the bar is
    /// drawn with: what was there to spend before the move spent any.
    pub power: u16,
}

impl Default for CommittedMove {
    fn default() -> Self {
        Self {
            identity: MoveKey::default(),
            kind: Commitment::Nothing,
            in_the_air: false,
            power: 0,
        }
    }
}

impl CommittedMove {
    fn is_of(&self, kind: Commitment, class: Opportunity) -> bool {
        self.kind == kind && self.in_the_air == class.in_the_air && self.power >= class.power
    }
}

/// The class of situations a commitment is counted in: begun on the ground or in the air,
/// with at least so much power on the bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Opportunity {
    pub in_the_air: bool,
    pub power: u16,
}

/// What the ring holds of one kind in one class: how many commitments, how many moves among
/// them, and how many of those moves were seen once only.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Usage {
    pub commitments: u8,
    pub identities: u8,
    pub singletons: u8,
}

/// The last commitments of one enemy, oldest forgotten first.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CommitmentsSeen {
    kept: [CommittedMove; COMMITMENTS_KEPT],
    /// Where the next goes.
    next: u8,
    /// How many are held, up to [`COMMITMENTS_KEPT`].
    count: u8,
    /// How many were ever put in, for whoever measures.
    recorded: u32,
}

impl CommitmentsSeen {
    /// Puts `committed` in, forgetting the oldest when the ring is full.
    pub fn note(&mut self, committed: CommittedMove) {
        self.kept[self.next as usize] = committed;
        self.next = ((self.next as usize + 1) % COMMITMENTS_KEPT) as u8;
        self.count = (self.count + 1).min(COMMITMENTS_KEPT as u8);
        self.recorded = self.recorded.wrapping_add(1);
    }

    /// How many were ever put in: what came in since is the newest so many of what is held.
    pub fn recorded(&self) -> u32 {
        self.recorded
    }

    /// What is held, the newest first.
    pub fn newest_first(&self) -> impl Iterator<Item = &CommittedMove> {
        (0..self.count as usize)
            .map(move |ago| &self.kept[(self.next as usize + COMMITMENTS_KEPT - 1 - ago) % COMMITMENTS_KEPT])
    }

    /// The newest, when the ring has put in `recorded` in all: the one put in as the
    /// `recorded`th, while nothing came after it. For marking what a commitment turned out to
    /// be, such as an attack seen to fire: its kind, which is all that is changed in place, and
    /// what expected moves kept aside are checked by ([`ExpectedMoves::are_still_of`]).
    ///
    /// [`ExpectedMoves::are_still_of`]: crate::ExpectedMoves::are_still_of
    pub fn newest_if(&mut self, recorded: u32) -> Option<&mut CommittedMove> {
        if self.recorded != recorded || self.count == 0 {
            return None;
        }
        let place = (self.next as usize + COMMITMENTS_KEPT - 1) % COMMITMENTS_KEPT;
        Some(&mut self.kept[place])
    }

    /// The commitments of `kind` held that were made in `class`.
    pub fn of_class(&self, kind: Commitment, class: Opportunity) -> impl Iterator<Item = &CommittedMove> {
        self.newest_first()
            .filter(move |committed| committed.is_of(kind, class))
    }

    /// How many of those were `identity`.
    pub fn count_of(&self, identity: MoveKey, kind: Commitment, class: Opportunity) -> u8 {
        self.of_class(kind, class)
            .filter(|committed| committed.identity == identity)
            .count() as u8
    }

    /// How many commitments of `kind` made in `class` are held, of how many moves, and how
    /// many of those moves were seen once only among them.
    pub fn usage(&self, kind: Commitment, class: Opportunity) -> Usage {
        let mut usage = Usage::default();
        for (place, committed) in self.of_class(kind, class).enumerate() {
            usage.commitments += 1;
            // A move is counted at its newest commitment of the class.
            let seen_newer = self
                .of_class(kind, class)
                .take(place)
                .any(|newer| newer.identity == committed.identity);
            if seen_newer {
                continue;
            }
            usage.identities += 1;
            let times = self.count_of(committed.identity, kind, class);
            usage.singletons += (times == 1) as u8;
        }
        usage
    }

    /// Folds what it holds into numbers, for telling two computer players apart.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.next as u32 | (self.count as u32) << 8);
        fold(self.recorded);
        for committed in self.newest_first() {
            committed.identity.fold(&mut fold);
            fold(committed.kind as u32 | (committed.in_the_air as u32) << 8 | (committed.power as u32) << 16);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strike(state: i32, power: u16) -> CommittedMove {
        CommittedMove {
            identity: MoveKey::of_body(state, state),
            kind: Commitment::Strike,
            in_the_air: false,
            power,
        }
    }

    #[test]
    fn counts_and_singletons_are_of_what_the_ring_holds_after_it_forgets() {
        let mut ring = CommitmentsSeen::default();
        let ground = Opportunity::default();
        // One move seen early, then two others taking turns until the first is forgotten.
        ring.note(strike(200, 0));
        let usage = ring.usage(Commitment::Strike, ground);
        assert_eq!((usage.commitments, usage.identities, usage.singletons), (1, 1, 1));
        for turn in 0..COMMITMENTS_KEPT - 1 {
            ring.note(strike(210 + (turn % 2) as i32, 0));
        }
        let usage = ring.usage(Commitment::Strike, ground);
        assert_eq!(usage.commitments as usize, COMMITMENTS_KEPT);
        assert_eq!((usage.identities, usage.singletons), (3, 1));
        ring.note(strike(210, 0));
        let usage = ring.usage(Commitment::Strike, ground);
        assert_eq!((usage.identities, usage.singletons), (2, 0), "the first was forgotten");
        assert_eq!(ring.count_of(MoveKey::of_body(200, 200), Commitment::Strike, ground), 0);
        assert_eq!(ring.recorded() as usize, COMMITMENTS_KEPT + 1);
        // A new one of its own.
        ring.note(strike(220, 0));
        assert_eq!(ring.usage(Commitment::Strike, ground).singletons, 1);
    }

    #[test]
    fn a_class_is_its_stance_and_at_least_its_power() {
        let mut ring = CommitmentsSeen::default();
        ring.note(strike(200, 0));
        ring.note(strike(200, 1000));
        ring.note(CommittedMove {
            in_the_air: true,
            ..strike(600, 3000)
        });
        let with_a_level = Opportunity {
            in_the_air: false,
            power: 1000,
        };
        assert_eq!(ring.usage(Commitment::Strike, with_a_level).commitments, 1);
        assert_eq!(ring.usage(Commitment::Strike, Opportunity::default()).commitments, 2);
        let up = Opportunity {
            in_the_air: true,
            power: 0,
        };
        assert_eq!(ring.usage(Commitment::Strike, up).commitments, 1);
        assert_eq!(ring.usage(Commitment::Ranged, up).commitments, 0);
    }
}
