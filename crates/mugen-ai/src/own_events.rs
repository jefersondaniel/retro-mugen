//! [`OwnEvents`]: what happens to a computer player's own body without its buttons asking
//! for it, the tick each thing happened on, and from when a choice may go by it.
//!
//! A computer player knows its own body on the tick it changes, and has to: to press nothing
//! that can't be done, to add up what a tick took, to go on with buttons it had begun. But
//! nobody who plays chooses anything because of what happened to their character on the
//! tick it happens. So what happens there that it didn't choose is kept with its tick, and
//! is there for a choice to be made or changed by only some ticks later, as many as its
//! level says ([`Difficulty::own_event_delay`](crate::Difficulty::own_event_delay)).
//!
//! Two kinds of thing are kept:
//!
//! - a *contact*: its move touching the enemy, hit or guarded. A move that follows the one
//!   that touched is weighed once the contact is known, and no sooner; and so is one that
//!   follows the state a contact put its player in, as when it catches an attack. A contact
//!   that ends its move, or gives its player control, before the tick its catalog told the
//!   move would be over on had it touched nothing brings no choice before it is known or that
//!   tick has come, whichever is first: until then its player can't tell the move from one
//!   still going on. A move whose length isn't told, and one made in the air whose player has
//!   landed, hold nothing for their contact.
//! - an *interruption*: a spell of being able to do nothing beginning, as when it is hit,
//!   guards a hit, is thrown or held, which is also how a fall begins; and a hit reaching
//!   it, within such a spell or without one. Nothing is chosen, for getting up or once it
//!   is up, until the oldest interruption no choice has answered yet is known; a choice made
//!   then answers every interruption up to its tick, and one after it begins another wait. A
//!   choice is so never made sooner after the interruption that earned it than its level
//!   could know of that one, and a hit landing before the one before it is answered doesn't
//!   put off what that one earned. A recovery is pressed in a fall only once the beginning of
//!   the spell that led to it is known.
//!
//! A move that is to follow another sooner than its contact can be known is said with the
//! plan, before anything touched, and pressed on the tick set then whatever the move before
//! it did ([`FollowUps`](crate::FollowUps)): that is no choice made because of the contact.
//!
//! What stays as soon as ever: whether something can be done at all, the accounts of what a
//! tick took, buttons that were being pressed when the thing happened, and whatever plain
//! action was being held, which goes on being held. Nothing waits with empty hands for an
//! event to be known: a player goes on with what it held, and what it had chosen before is
//! set about when it can be.
//!
//! How soon a choice follows either is counted for whoever measures ([`Soonest`]).

use crate::OwnSight;

/// The fewest ticks something was seen to take, over all the times it happened: for whoever
/// measures. Nothing, until it happened once.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Soonest {
    /// One more than the fewest ticks, so that 0 is "never".
    ticks_and_one: u32,
}

impl Soonest {
    /// It took `ticks` this time.
    pub fn note(&mut self, ticks: u32) {
        let noted = ticks.saturating_add(1);
        if self.ticks_and_one == 0 || noted < self.ticks_and_one {
            self.ticks_and_one = noted;
        }
    }

    /// The fewest ticks it took. `None` when it never happened.
    pub fn ticks(self) -> Option<u32> {
        self.ticks_and_one.checked_sub(1)
    }

    /// The sooner of this and `other`, as when the counts of two fights are put together.
    pub fn or(self, other: Self) -> Self {
        match (self.ticks(), other.ticks()) {
            (Some(mine), Some(theirs)) if theirs < mine => other,
            (None, _) => other,
            _ => self,
        }
    }
}

/// When the last things happened to its own body that its buttons didn't ask for, in its
/// own ticks. A tick of 0 is "nothing of the kind": its first tick is 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OwnEvents {
    /// The tick the move it is in touched the enemy. 0 while that move has touched nothing,
    /// and while it is in no move.
    touched_at: u32,
    /// The tick a move of its own last touched, kept when that move is over: a contact can
    /// take its player out of the move's state on the tick it happens.
    last_touched_at: u32,
    /// The tick the spell of being able to do nothing that it is in began. 0 outside one.
    spell_began_at: u32,
    /// The tick of the last interruption: a spell beginning, or a hit reaching it.
    interrupted_at: u32,
    /// The tick of the oldest interruption no choice has answered yet. 0 when each one has
    /// been.
    unanswered_since: u32,
    /// Its move had touched, and it could do nothing, on the last tick.
    touching: bool,
    helpless: bool,
}

impl OwnEvents {
    /// Takes in its own player as it is on `tick`. `in_a_new_state` is whether it went into
    /// another state since the last tick, and `struck` whether a hit reached it since then.
    /// Says whether it was interrupted on this tick.
    pub fn take_in(&mut self, tick: u32, me: &OwnSight, in_a_new_state: bool, struck: bool) -> bool {
        // A move that follows another has touched nothing yet, whatever the one before did.
        let touching = me.move_contact;
        if touching && (!self.touching || in_a_new_state) {
            self.touched_at = tick;
            self.last_touched_at = tick;
        } else if !touching {
            self.touched_at = 0;
        }
        self.touching = touching;
        let helpless = me.is_helpless();
        if helpless && !self.helpless {
            self.spell_began_at = tick;
            self.interrupted_at = tick;
        } else if !helpless {
            self.spell_began_at = 0;
        }
        self.helpless = helpless;
        if struck {
            self.interrupted_at = tick;
        }
        let interrupted = self.interrupted_at == tick;
        if interrupted && self.unanswered_since == 0 {
            self.unanswered_since = tick;
        }
        interrupted
    }

    /// A choice is made on this tick: it answers every interruption up to it.
    pub fn answer(&mut self) {
        self.unanswered_since = 0;
    }

    /// Whether, on `tick`, the contact of the move it is in is there to choose by, for a
    /// level that knows of what happens to its own body `delay` ticks late. Never, while
    /// that move has touched nothing.
    pub fn contact_is_known(&self, tick: u32, delay: u8) -> bool {
        self.ticks_since_contact(tick)
            .is_some_and(|ticks| ticks >= delay as u32)
    }

    /// Whether a move of its own touched too lately for that to be there to choose by on
    /// `tick`, whether or not it is still in that move: a contact may itself put its player
    /// in another state, as a throw's does and a caught attack's, and what follows from
    /// there follows the contact as much as what follows the move.
    pub fn a_contact_is_unknown(&self, tick: u32, delay: u8) -> bool {
        self.last_touched_at != 0 && tick.saturating_sub(self.last_touched_at) < delay as u32
    }

    /// Whether a move of its own touched on `since` or later, too lately for that to be there
    /// to choose by on `tick`: the move set about since then, when `since` is the tick before
    /// its state began.
    pub fn a_contact_since_is_unknown(&self, since: u32, tick: u32, delay: u8) -> bool {
        self.last_touched_at >= since && self.a_contact_is_unknown(tick, delay)
    }

    /// How many ticks before `tick` a move of its own last touched, when that was on `since`
    /// or later. `None` when nothing touched since then.
    pub fn ticks_since_a_contact_since(&self, since: u32, tick: u32) -> Option<u32> {
        (self.last_touched_at != 0 && self.last_touched_at >= since).then(|| tick.saturating_sub(self.last_touched_at))
    }

    /// Whether the oldest interruption no choice has answered is there to choose by on
    /// `tick`: always, when every one has been answered.
    pub fn interruption_is_known(&self, tick: u32, delay: u8) -> bool {
        self.ticks_since_unanswered(tick)
            .is_none_or(|ticks| ticks >= delay as u32)
    }

    /// Whether the beginning of the spell it is in is there to choose by on `tick`. Never,
    /// outside one.
    pub fn spell_is_known(&self, tick: u32, delay: u8) -> bool {
        self.ticks_since_spell_began(tick)
            .is_some_and(|ticks| ticks >= delay as u32)
    }

    /// Whether it was interrupted after `tick`.
    pub fn interrupted_after(&self, tick: u32) -> bool {
        self.interrupted_at > tick
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.touched_at);
        fold(self.last_touched_at);
        fold(self.spell_began_at);
        fold(self.interrupted_at);
        fold(self.unanswered_since);
        fold((self.touching as u32) << 1 | self.helpless as u32);
    }

    /// How many ticks before `tick` the move it is in touched. `None` when it hasn't.
    pub fn ticks_since_contact(&self, tick: u32) -> Option<u32> {
        (self.touched_at != 0).then(|| tick.saturating_sub(self.touched_at))
    }

    /// How many ticks before `tick` it was last interrupted. `None` when it never was.
    pub fn ticks_since_interruption(&self, tick: u32) -> Option<u32> {
        (self.interrupted_at != 0).then(|| tick.saturating_sub(self.interrupted_at))
    }

    /// How many ticks before `tick` the oldest interruption no choice has answered came.
    /// `None` when every one has been answered.
    pub fn ticks_since_unanswered(&self, tick: u32) -> Option<u32> {
        (self.unanswered_since != 0).then(|| tick.saturating_sub(self.unanswered_since))
    }

    /// How many ticks before `tick` the spell it is in began. `None` outside one.
    pub fn ticks_since_spell_began(&self, tick: u32) -> Option<u32> {
        (self.spell_began_at != 0).then(|| tick.saturating_sub(self.spell_began_at))
    }

    /// Forgets everything, as between rounds.
    pub fn stop(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use mugen_expressions::MoveType;

    use super::*;
    use crate::BodySight;

    fn free() -> OwnSight {
        OwnSight {
            control: true,
            ..OwnSight::default()
        }
    }

    fn being_hit() -> OwnSight {
        OwnSight {
            body: BodySight {
                move_type: MoveType::BeingHit,
                ..BodySight::default()
            },
            ..OwnSight::default()
        }
    }

    fn touching() -> OwnSight {
        OwnSight {
            body: BodySight {
                move_type: MoveType::Attack,
                ..BodySight::default()
            },
            move_contact: true,
            ..OwnSight::default()
        }
    }

    #[test]
    fn the_soonest_is_the_fewest_ticks_and_nothing_until_something_happened() {
        let mut soonest = Soonest::default();
        assert_eq!(soonest.ticks(), None);
        soonest.note(12);
        soonest.note(30);
        assert_eq!(soonest.ticks(), Some(12));
        soonest.note(0);
        assert_eq!(soonest.ticks(), Some(0));
        let mut later = Soonest::default();
        later.note(7);
        assert_eq!(later.or(Soonest::default()).ticks(), Some(7));
        assert_eq!(Soonest::default().or(later).ticks(), Some(7));
        assert_eq!(later.or(soonest).ticks(), Some(0));
        assert_eq!(soonest.or(later).ticks(), Some(0));
    }

    #[test]
    fn a_contact_is_dated_by_the_tick_the_move_first_touched() {
        let mut events = OwnEvents::default();
        events.take_in(1, &free(), false, false);
        assert_eq!(events.ticks_since_contact(1), None);
        events.take_in(2, &touching(), true, false);
        events.take_in(3, &touching(), false, false);
        assert_eq!(events.ticks_since_contact(3), Some(1));
        // The move that follows it touches on its first tick: that is another contact.
        events.take_in(4, &touching(), true, false);
        assert_eq!(events.ticks_since_contact(4), Some(0));
        events.take_in(5, &free(), true, false);
        assert_eq!(events.ticks_since_contact(5), None);
    }

    #[test]
    fn a_contact_stays_unknown_for_its_delay_when_the_move_that_touched_is_over() {
        const DELAY: u8 = 15;
        let mut events = OwnEvents::default();
        events.take_in(1, &free(), false, false);
        assert!(!events.a_contact_is_unknown(1, DELAY), "nothing touched yet");
        events.take_in(2, &touching(), true, false);
        // The contact took it out of its move: no move of its own has touched now.
        events.take_in(3, &free(), true, false);
        assert_eq!(events.ticks_since_contact(3), None);
        for tick in 2..2 + DELAY as u32 {
            assert!(events.a_contact_is_unknown(tick, DELAY), "tick {tick}");
        }
        assert!(!events.a_contact_is_unknown(2 + DELAY as u32, DELAY));
        events.stop();
        assert!(!events.a_contact_is_unknown(3, DELAY));
    }

    #[test]
    fn a_contact_since_a_move_began_is_told_apart_from_one_of_a_move_before() {
        const DELAY: u8 = 15;
        let mut events = OwnEvents::default();
        events.take_in(1, &free(), false, false);
        events.take_in(2, &touching(), true, false);
        events.take_in(3, &free(), true, false);
        // A move that began on tick 2 touched then; one that began after it didn't.
        assert!(events.a_contact_since_is_unknown(1, 3, DELAY));
        assert!(events.a_contact_since_is_unknown(2, 3, DELAY));
        assert!(!events.a_contact_since_is_unknown(3, 3, DELAY));
        assert_eq!(events.ticks_since_a_contact_since(1, 10), Some(8));
        assert_eq!(events.ticks_since_a_contact_since(3, 10), None);
        // Known, it is no longer unknown, and still dated.
        assert!(!events.a_contact_since_is_unknown(1, 2 + DELAY as u32, DELAY));
        assert_eq!(
            events.ticks_since_a_contact_since(1, 2 + DELAY as u32),
            Some(DELAY as u32)
        );
        events.stop();
        assert_eq!(events.ticks_since_a_contact_since(0, 10), None);
    }

    #[test]
    fn an_interruption_is_a_spell_beginning_or_a_hit_and_the_spell_keeps_its_first_tick() {
        let mut events = OwnEvents::default();
        events.take_in(1, &free(), false, false);
        assert_eq!(events.ticks_since_interruption(1), None);
        assert_eq!(events.ticks_since_spell_began(1), None);
        events.take_in(2, &being_hit(), true, true);
        events.take_in(3, &being_hit(), false, false);
        assert_eq!(events.ticks_since_interruption(3), Some(1));
        assert_eq!(events.ticks_since_spell_began(3), Some(1));
        // Hit again within the spell: the interruption is the new hit, the spell the same.
        events.take_in(10, &being_hit(), true, true);
        assert_eq!(events.ticks_since_interruption(10), Some(0));
        assert_eq!(events.ticks_since_spell_began(10), Some(8));
        // Free again: the spell is over, and when it was last interrupted stays known.
        events.take_in(20, &free(), true, false);
        assert_eq!(events.ticks_since_spell_began(20), None);
        assert_eq!(events.ticks_since_interruption(20), Some(10));
        // A hit that leaves it able to act is an interruption all the same.
        events.take_in(30, &free(), false, true);
        assert_eq!(events.ticks_since_interruption(30), Some(0));
        events.stop();
        assert_eq!(events, OwnEvents::default());
    }

    #[test]
    fn what_happened_is_there_to_choose_by_only_as_many_ticks_later_as_the_level_says() {
        const DELAY: u8 = 15;
        let mut events = OwnEvents::default();
        events.take_in(1, &free(), false, false);
        assert!(events.interruption_is_known(1, DELAY), "nothing happened yet");
        assert!(!events.contact_is_known(1, DELAY), "and nothing touched");
        assert!(!events.spell_is_known(1, DELAY));
        assert!(!events.take_in(2, &touching(), true, false));
        for tick in 2..2 + DELAY as u32 {
            assert!(!events.contact_is_known(tick, DELAY), "tick {tick}");
        }
        assert!(events.contact_is_known(2 + DELAY as u32, DELAY));
        assert!(events.take_in(40, &being_hit(), true, true), "interrupted on that tick");
        assert!(!events.take_in(41, &being_hit(), false, false));
        for tick in 40..40 + DELAY as u32 {
            assert!(!events.interruption_is_known(tick, DELAY), "tick {tick}");
            assert!(!events.spell_is_known(tick, DELAY), "tick {tick}");
        }
        assert!(events.interruption_is_known(40 + DELAY as u32, DELAY));
        assert!(events.spell_is_known(40 + DELAY as u32, DELAY));
        // A choice is made then, which answers it.
        events.answer();
        // A hit within the spell: the spell's beginning stays known, the hit isn't yet.
        assert!(events.take_in(60, &being_hit(), true, true));
        assert!(events.spell_is_known(60, DELAY));
        assert!(!events.interruption_is_known(60, DELAY));
        assert!(events.interrupted_after(59) && !events.interrupted_after(60));
        assert!(events.interruption_is_known(60 + DELAY as u32, DELAY));
    }

    /// The wait is counted from the oldest hit no choice has answered: hits that land before it
    /// is known don't put it off, the choice made once it is answers them all, and a hit after
    /// that choice begins a wait of its own.
    #[test]
    fn a_choice_waits_for_the_oldest_interruption_it_has_not_answered_and_answers_all_up_to_it() {
        const DELAY: u8 = 24;
        const RHYTHM: u32 = 20;
        let mut events = OwnEvents::default();
        events.take_in(1, &free(), false, false);
        // Hit every RHYTHM ticks, quicker than the delay, from tick 10.
        let mut answered_on = Vec::new();
        for tick in 10..200 {
            let struck = (tick - 10) % RHYTHM == 0;
            events.take_in(tick, &free(), false, struck);
            if events.interruption_is_known(tick, DELAY) && events.ticks_since_unanswered(tick).is_some() {
                assert_eq!(events.ticks_since_unanswered(tick), Some(DELAY as u32), "tick {tick}");
                events.answer();
                answered_on.push(tick);
            }
        }
        // The first hit, on 10, is answered on 34, with the one on 30; the one on 50 on 74,
        // with the one on 70; and so on: a choice every two hits, each the delay after the
        // hit that earned it.
        assert_eq!(answered_on, [34, 74, 114, 154, 194]);
        assert!(events.interruption_is_known(194, DELAY) && events.ticks_since_unanswered(194).is_none());
    }
}
