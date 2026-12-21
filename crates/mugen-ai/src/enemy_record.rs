//! [`EnemyRecord`]: everything a computer player keeps of one enemy.
//!
//! A computer player is shown every enemy on every tick, and keeps a record of each under
//! the enemy's name: how its body looked on the last ticks, what it was seen to begin and in
//! which situations, how likely each thing is taken to be of it, which character's brief tells
//! what is known beforehand of it, and how the player's actions fared against it. A record goes on whoever
//! its player faces meanwhile, so that turning to another enemy forgets nothing and turning
//! back finds everything as it was left; two enemies who play the same character have a
//! record each all the same. The next member of a team that fights in turns is another enemy:
//! its record starts empty, and the one before it is dropped. So do what was watched of its
//! moves and what it was seen to commit to: none of that is kept past the fight.
//!
//! What can hit besides the bodies is no one enemy's and isn't here, and neither is what the
//! player's own moves turned out to do, which is its own character's to know whoever it
//! fights ([`MoveExperiences`](crate::MoveExperiences)).

use crate::commitments_seen::CommitmentsSeen;
use crate::contact::ContactRecord;
use crate::delayed_sights::DelayedBodies;
use crate::landing_rates::LandingRates;
use crate::move_watch::BodySighting;
use crate::watched_moves::WatchedMoves;
use crate::{
    ActionValues, BodySight, CharacterBrief, Difficulty, EnemyIdentity, HeldTimes, HitLanded, OpponentHabits,
    PastSituations, Shares, TacticalContext,
};

/// What is kept of one enemy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EnemyRecord {
    /// Whose record it is. Nobody's, while it is free.
    pub identity: EnemyIdentity,
    /// How often this enemy met the computer's landings. Not handed over between fights.
    pub landing: LandingRates,
    /// Whether the enemy was shown yet: until then only what was handed over of its habits
    /// is here.
    pub met: bool,
    /// Its body on the last ticks.
    pub bodies: DelayedBodies,
    /// Its body on the last tick it was read, late.
    pub last_seen: Option<BodySight>,
    /// When it was last seen committing to something.
    pub last_commitment_at: Option<u32>,
    /// For how many ticks on end it has been seen off the ground and not being hit, as of the
    /// last tick it was read.
    pub air_ticks: u16,
    /// How far off the player's expectations have been against it.
    pub values: ActionValues,
    /// The digest of the catalog of its character, whose brief tells what is known of it
    /// beforehand: the brief is lent with the catalog on each tick, and this is how a character
    /// that takes its place is noticed.
    pub digest: u64,
    /// What it was seen to begin. Nothing, for a player that doesn't learn.
    pub habits: OpponentHabits,
    /// The situations the player was in with it on the last ticks, for counting what a
    /// sight read late shows in the situation it was begun in.
    pub past_situations: PastSituations,
    /// How likely each commitment is taken to be of it in each situation: as its character's
    /// brief says beforehand, moved toward what it was seen to begin by a player that learns.
    /// Got ready when either changes, never by a decision.
    pub shares: [Shares; TacticalContext::COUNT],
    /// What its moves were seen to do, move by move, and the move it is seen in now, followed
    /// until it is over. Nothing decides by these yet.
    pub watched: WatchedMoves,
    pub sighting: BodySighting,
    /// The last things it was seen to commit to, as they began. Nothing decides by it yet.
    pub committed: CommitmentsSeen,
    /// How often its own player's moves touched this enemy, as against what their reach
    /// promised.
    pub contact: ContactRecord,
    /// How long it was watched to stay held in each state of being hit or down, and the spell
    /// it is seen in.
    pub held: HeldTimes,
    /// The computer's own last hit on it, while that is known to hold it.
    pub my_last_hit: Option<HitLanded>,
}

impl Default for EnemyRecord {
    /// A free record: nobody's, holding nothing.
    fn default() -> Self {
        Self {
            identity: EnemyIdentity::NOBODY,
            landing: LandingRates::default(),
            met: false,
            bodies: DelayedBodies::default(),
            last_seen: None,
            last_commitment_at: None,
            air_ticks: 0,
            values: ActionValues::default(),
            digest: 0,
            habits: OpponentHabits::default(),
            past_situations: PastSituations::default(),
            shares: [Shares::default(); TacticalContext::COUNT],
            watched: WatchedMoves::default(),
            sighting: BodySighting::default(),
            committed: CommitmentsSeen::default(),
            held: HeldTimes::default(),
            my_last_hit: None,
            contact: ContactRecord::default(),
        }
    }
}

impl EnemyRecord {
    /// An empty record for `identity`, which wasn't shown yet, knowing `habits` of it.
    pub fn of(identity: EnemyIdentity, habits: OpponentHabits) -> Self {
        Self {
            identity,
            habits,
            ..Self::default()
        }
    }

    /// Whether it is someone's.
    pub fn is_kept(&self) -> bool {
        self.identity.is_someone()
    }

    /// Starts again from `theirs`, the brief of its character, when that isn't the catalog's it
    /// knew, which is so the first time its enemy is shown. What was handed over of the enemy's
    /// habits is kept then, by a player that `learns`, when it was learned about the character
    /// met; everything else starts from nothing.
    pub fn know_character(&mut self, theirs: &CharacterBrief, learns: bool, level: u8) {
        if self.met && self.digest == theirs.digest {
            return;
        }
        let handed_over = learns && self.habits.digest() == theirs.digest;
        *self = Self {
            met: true,
            digest: theirs.digest,
            habits: if handed_over {
                self.habits
            } else {
                OpponentHabits::of_character(theirs.digest)
            },
            ..Self::of(self.identity, self.habits)
        };
        self.ready_all_shares(theirs, level);
    }

    /// Gets the shares of `context` ready again, from what is known beforehand of its
    /// character, as `theirs`, its brief, says, and what it was seen to begin, which weighs as
    /// `level` says.
    fn ready_shares(&mut self, context: TacticalContext, theirs: &CharacterBrief, level: u8) {
        let known_beforehand = context.known_beforehand(&theirs.can);
        let influence = Difficulty::of_level(level as i32).learned_influence_percent as i32;
        let expected = self.habits.expected(context, &known_beforehand, influence);
        self.shares[context.index()] = Shares::of(expected);
    }

    /// Gets the shares of every situation ready again, with `theirs`, its character's brief.
    pub fn ready_all_shares(&mut self, theirs: &CharacterBrief, level: u8) {
        debug_assert_eq!(theirs.digest, self.digest, "the brief of its own character");
        for index in 0..TacticalContext::COUNT {
            self.ready_shares(TacticalContext::from_index(index), theirs, level);
        }
    }

    /// Folds what it holds into numbers, for telling two computer players apart.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        self.identity.fold(&mut fold);
        if !self.is_kept() {
            return;
        }
        for ticks_ago in 0..crate::SIGHTS_KEPT {
            if let Some(body) = self.bodies.seen(ticks_ago) {
                body.fold(&mut fold);
            }
        }
        self.habits.fold(&mut fold);
        self.past_situations.fold(&mut fold);
        self.values.fold(&mut fold);
        // How often this enemy met its landings decides what a take-off is priced at.
        self.landing.fold(&mut fold);
        fold(self.air_ticks as u32);
        // What tells that it began something, and for how long it has "just made a move":
        // the body it was last read as, and when it was last seen committing.
        fold(self.met as u32 | (self.last_seen.is_some() as u32) << 1);
        if let Some(body) = &self.last_seen {
            body.fold(&mut fold);
        }
        fold(self.last_commitment_at.map_or(0, |at| at.wrapping_add(1)));
        // Its character's brief and the shares are worked out from the catalog and from what
        // is folded above: which catalog that was is all that is folded of them.
        fold(self.digest as u32);
        fold((self.digest >> 32) as u32);
        // What was watched of its moves and what it committed to, which no decision reads yet.
        self.watched.fold(&mut fold);
        self.sighting.fold(&mut fold);
        self.committed.fold(&mut fold);
        self.contact.fold(&mut fold);
        // How long it stays held is what an opening after a hit, or a rise, is read by.
        self.held.fold(&mut fold);
        fold(self.my_last_hit.is_some() as u32);
        if let Some(hit) = &self.my_last_hit {
            hit.fold(&mut fold);
        }
    }
}

#[cfg(test)]
mod tests {
    use mugen_characters::MoveCatalog;

    use super::*;
    use crate::{Commitment, HIGHEST_LEVEL};

    #[test]
    fn habits_handed_over_are_kept_for_the_character_they_are_of_and_no_other() {
        let enemy = EnemyIdentity::new(1, 0);
        let brief = CharacterBrief::of(&MoveCatalog::empty());
        let mut learned = OpponentHabits::of_character(brief.digest);
        let near = TacticalContext::new(true, false, false);
        learned.watch(near, &BodySight::default(), Some(Commitment::Low), false);
        let mut record = EnemyRecord::of(enemy, learned);
        record.know_character(&brief, true, HIGHEST_LEVEL as u8);
        assert!(record.met);
        assert_eq!(record.habits, learned, "learned about the character met");
        let of_another = OpponentHabits::of_character(brief.digest ^ 1);
        let mut other = EnemyRecord::of(enemy, of_another);
        other.know_character(&brief, true, HIGHEST_LEVEL as u8);
        assert_eq!(other.habits, OpponentHabits::of_character(brief.digest));
        let mut unlearning = EnemyRecord::of(enemy, learned);
        unlearning.know_character(&brief, false, HIGHEST_LEVEL as u8);
        assert_eq!(
            unlearning.habits,
            OpponentHabits::of_character(brief.digest),
            "a player that doesn't learn keeps none"
        );
    }
}
