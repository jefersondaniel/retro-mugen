//! [`CheckpointExchange`]: how the two peers agree on a tick, digest the state after it, and
//! compare the two digests. Kept apart from the snapshots.
//!
//! One checkpoint is open at a time. The peer that holds the lowest seat chooses it: the state
//! after a tick `T` whose next tick is a multiple of the digest interval, and that no buttons
//! of its own have been recorded for yet. Every datagram from then on names `T`, so the other
//! peer learns of it no later than it receives the chooser's buttons for tick `T`, and so before
//! it can confirm `T`. Neither peer can therefore have confirmed and passed `T` before knowing
//! it is the checkpoint: each takes its digest of `T` when it settles `T`, from the snapshot of
//! `T + 1`, which is still kept then.
//!
//! Each peer then sends its digest of `T` in every datagram, and says which checkpoints it has
//! compared. The chooser opens the next checkpoint only once it has compared `T` and the other
//! peer says it has too. So no digest is retired before it is compared, a checkpoint is always
//! compared however long the trip, and under a long trip checkpoints are only further apart.

use crate::rollback::session_event::SessionEvent;

/// The digest of the state after a tick ran.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TickDigest {
    pub tick: u32,
    pub digest: u64,
}

/// Which peer chooses the checkpoints.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CheckpointRole {
    Chooser,
    Follower,
}

/// What a datagram says of the checkpoints.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CheckpointNote {
    /// The open checkpoint, if any.
    pub(crate) tick: Option<u32>,
    /// The sender's digest of it, once it has settled the tick.
    pub(crate) digest: Option<u64>,
    /// The sender has compared every checkpoint below this tick.
    pub(crate) compared_until: u32,
}

/// What [`CheckpointExchange::receive`] made of a datagram's checkpoint.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct CheckpointReceipt {
    /// The other peer said something about checkpoints that no peer keeping to the protocol
    /// says.
    pub(crate) misbehaved: bool,
    pub(crate) event: Option<SessionEvent>,
}

#[derive(Clone)]
pub(crate) struct CheckpointExchange {
    role: CheckpointRole,
    /// Every checkpoint's next tick is a multiple of this; 0 opens none.
    interval: u32,
    /// The open checkpoint.
    tick: Option<u32>,
    own: Option<u64>,
    theirs: Option<u64>,
    /// This peer has compared every checkpoint below this tick.
    compared_until: u32,
    /// The other peer has compared every checkpoint below this tick.
    peer_compared_until: u32,
    latest_own: Option<TickDigest>,
}

impl CheckpointExchange {
    pub(crate) fn new(role: CheckpointRole, interval: u32) -> Self {
        Self {
            role,
            interval,
            tick: None,
            own: None,
            theirs: None,
            compared_until: 0,
            peer_compared_until: 0,
            latest_own: None,
        }
    }

    /// This peer's newest digest of a checkpoint.
    pub(crate) fn latest_own(&self) -> Option<TickDigest> {
        self.latest_own
    }

    /// What the next datagram says.
    pub(crate) fn note(&self) -> CheckpointNote {
        CheckpointNote {
            tick: self.tick,
            digest: self.own,
            compared_until: self.compared_until,
        }
    }

    /// For the chooser: opens the next checkpoint once both peers have compared the open one.
    /// `recorded_until` is where this peer's own buttons end: the checkpoint is at or past it.
    /// None opens past `last_tick`, the last tick a session runs, which a follower would refuse
    /// as one it can never digest; the follower's other rules hold by construction: the
    /// checkpoint is on the interval, within two intervals of the sender's tick and the delay,
    /// and its snapshot is yet to be made on both sides.
    pub(crate) fn choose(&mut self, recorded_until: u32, last_tick: u32) {
        if self.role != CheckpointRole::Chooser || self.interval == 0 {
            return;
        }
        let earliest = match self.tick {
            Some(tick) if self.compared_until > tick && self.peer_compared_until > tick => u64::from(tick) + 1,
            Some(_) => return,
            None => 0,
        };
        let earliest = earliest.max(u64::from(recorded_until));
        // The first multiple of the interval past the earliest tick is the snapshot after the
        // checkpoint.
        let interval = u64::from(self.interval);
        let snapshot = (earliest / interval + 1) * interval;
        let Ok(tick) = u32::try_from(snapshot - 1) else {
            return;
        };
        if tick > last_tick {
            return;
        }
        self.tick = Some(tick);
        self.own = None;
        self.theirs = None;
    }

    /// Takes this peer's digest of the open checkpoint once it is settled, every tick below
    /// `settled_until` being run with confirmed buttons. `digest_of_snapshot(s)` is the digest
    /// saved with the snapshot of tick `s`.
    pub(crate) fn settle(
        &mut self,
        settled_until: u32,
        digest_of_snapshot: impl FnOnce(u32) -> Option<u64>,
    ) -> Option<SessionEvent> {
        let tick = self.tick?;
        if self.own.is_some() || tick >= settled_until {
            return None;
        }
        // Below `settled_until`, so one more fits.
        let Some(digest) = digest_of_snapshot(tick + 1) else {
            // Only a checkpoint adopted against the checks of `receive` could get here. Closing
            // it lets the next one open rather than wait for a digest that never comes.
            self.tick = None;
            return None;
        };
        self.own = Some(digest);
        self.latest_own = Some(TickDigest { tick, digest });
        self.compare()
    }

    /// Takes what a datagram from the other peer says, which is untrusted.
    /// `settleable(tick)` says whether this peer can still take its own digest of a checkpoint
    /// at `tick`: the snapshot after it is kept or yet to be made, and the sender could have
    /// chosen it.
    ///
    /// A follower is told the chooser's checkpoint. One it has compared, or older, is a datagram
    /// that came late or again, and is passed over. Any other that is not the open one is
    /// adopted if it is on the interval and settleable; a chooser that keeps to the protocol
    /// moves on only once this peer has compared the open one, so a checkpoint that is not
    /// eligible, or one that replaces an open checkpoint not yet compared, is
    /// [`misbehaved`](CheckpointReceipt::misbehaved). An eligible one is adopted even then, so
    /// that comparing goes on once the peer keeps to the protocol again.
    pub(crate) fn receive(&mut self, note: CheckpointNote, settleable: impl FnOnce(u32) -> bool) -> CheckpointReceipt {
        self.peer_compared_until = self.peer_compared_until.max(note.compared_until);
        let Some(tick) = note.tick else {
            return CheckpointReceipt::default();
        };
        let mut misbehaved = false;
        if self.role == CheckpointRole::Follower && tick >= self.compared_until && self.tick != Some(tick) {
            let open_uncompared = self.tick.is_some_and(|open| open >= self.compared_until);
            let on_interval = self.interval != 0 && (u64::from(tick) + 1).is_multiple_of(u64::from(self.interval));
            if on_interval && settleable(tick) {
                misbehaved = open_uncompared;
                self.tick = Some(tick);
                self.own = None;
                self.theirs = None;
            } else {
                misbehaved = true;
            }
        }
        if self.tick != Some(tick) || self.theirs.is_some() {
            return CheckpointReceipt {
                misbehaved,
                event: None,
            };
        }
        self.theirs = note.digest;
        CheckpointReceipt {
            misbehaved,
            event: self.compare(),
        }
    }

    fn compare(&mut self) -> Option<SessionEvent> {
        let (Some(tick), Some(ours), Some(theirs)) = (self.tick, self.own, self.theirs) else {
            return None;
        };
        if self.compared_until > tick {
            return None;
        }
        // `own` is known, so the tick is below what is settled and one more fits.
        self.compared_until = tick + 1;
        (ours != theirs).then_some(SessionEvent::OutOfSync { tick, ours, theirs })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTERVAL: u32 = 30;

    fn digests(value: u64) -> impl Fn(u32) -> Option<u64> {
        move |_| Some(value)
    }

    /// Hands what `from` would send to `to`.
    fn send(from: &CheckpointExchange, to: &mut CheckpointExchange) -> Option<SessionEvent> {
        to.receive(from.note(), |_| true).event
    }

    #[test]
    fn the_chooser_picks_past_its_own_buttons() {
        let mut chooser = CheckpointExchange::new(CheckpointRole::Chooser, INTERVAL);
        chooser.choose(2, u32::MAX);
        assert_eq!(chooser.note().tick, Some(INTERVAL - 1));
        let mut chooser = CheckpointExchange::new(CheckpointRole::Chooser, INTERVAL);
        chooser.choose(INTERVAL, u32::MAX);
        assert_eq!(chooser.note().tick, Some(2 * INTERVAL - 1));
    }

    #[test]
    fn a_checkpoint_stays_open_until_both_compared_it() {
        let mut chooser = CheckpointExchange::new(CheckpointRole::Chooser, INTERVAL);
        let mut follower = CheckpointExchange::new(CheckpointRole::Follower, INTERVAL);
        chooser.choose(0, u32::MAX);
        send(&chooser, &mut follower);
        assert_eq!(follower.note().tick, Some(INTERVAL - 1));
        assert_eq!(chooser.settle(INTERVAL, digests(5)), None);
        // The follower settles much later: the chooser keeps the checkpoint open meanwhile.
        for recorded_until in 0..10 * INTERVAL {
            chooser.choose(recorded_until, u32::MAX);
            assert_eq!(chooser.note().tick, Some(INTERVAL - 1));
        }
        assert_eq!(follower.settle(INTERVAL, digests(5)), None);
        assert_eq!(send(&chooser, &mut follower), None);
        assert_eq!(send(&follower, &mut chooser), None);
        chooser.choose(10 * INTERVAL, u32::MAX);
        assert_eq!(chooser.note().tick, Some(11 * INTERVAL - 1));
    }

    #[test]
    fn a_difference_is_reported_once_on_each_side() {
        let mut chooser = CheckpointExchange::new(CheckpointRole::Chooser, INTERVAL);
        let mut follower = CheckpointExchange::new(CheckpointRole::Follower, INTERVAL);
        chooser.choose(0, u32::MAX);
        send(&chooser, &mut follower);
        chooser.settle(INTERVAL, digests(1));
        follower.settle(INTERVAL, digests(2));
        let difference = send(&chooser, &mut follower);
        assert_eq!(
            difference,
            Some(SessionEvent::OutOfSync {
                tick: INTERVAL - 1,
                ours: 2,
                theirs: 1
            })
        );
        assert_eq!(send(&chooser, &mut follower), None);
        assert!(send(&follower, &mut chooser).is_some());
        assert_eq!(send(&follower, &mut chooser), None);
    }

    #[test]
    fn a_follower_adopts_only_eligible_checkpoints() {
        let note = |tick, digest| CheckpointNote {
            tick: Some(tick),
            digest: Some(digest),
            compared_until: 0,
        };
        let mut follower = CheckpointExchange::new(CheckpointRole::Follower, INTERVAL);
        let off_interval = follower.receive(note(INTERVAL, 1), |_| true);
        assert!(off_interval.misbehaved);
        let unsettleable = follower.receive(note(INTERVAL - 1, 1), |_| false);
        assert!(unsettleable.misbehaved);
        assert_eq!(follower.note().tick, None);

        let adopted = follower.receive(note(INTERVAL - 1, 1), |_| true);
        assert!(!adopted.misbehaved);
        assert_eq!(follower.note().tick, Some(INTERVAL - 1));
        let replaced = follower.receive(note(3 * INTERVAL - 1, 1), |_| true);
        assert!(replaced.misbehaved, "the open one was not compared");
        assert_eq!(follower.note().tick, Some(3 * INTERVAL - 1));

        follower.settle(3 * INTERVAL, digests(1));
        assert_eq!(follower.note().compared_until, 3 * INTERVAL);
        let late = follower.receive(note(INTERVAL - 1, 9), |_| false);
        assert_eq!(late, CheckpointReceipt::default(), "a late datagram is no fault");
        let again = follower.receive(note(3 * INTERVAL - 1, 9), |_| false);
        assert_eq!(again, CheckpointReceipt::default(), "nor is one repeated");
    }

    #[test]
    fn a_checkpoint_whose_snapshot_is_gone_closes() {
        let mut chooser = CheckpointExchange::new(CheckpointRole::Chooser, INTERVAL);
        chooser.choose(0, u32::MAX);
        assert_eq!(chooser.settle(INTERVAL, |_| None), None);
        assert_eq!(chooser.note().tick, None);
        chooser.choose(INTERVAL, u32::MAX);
        assert_eq!(chooser.note().tick, Some(2 * INTERVAL - 1));
    }
}
