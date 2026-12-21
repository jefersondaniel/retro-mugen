//! What the opponent may already have begun in the ticks since the newest sight of him.
//!
//! Each kind of thing he may begin is placed at one start, on any tick of the window from the
//! decision on, or on any tick since he could last have begun something without being seen:
//! since the newest sight, when it showed him free, or since the release that sight lets be
//! worked out, when it showed him held and that release is past. Still one start, and still as
//! likely on one place as on another: the places the window had share their weight with the
//! unseen ones, so that what the kind is expected to come to keeps its total, and some of it moves
//! into the past. That is an approximation, a single start spread over the ticks it could have
//! come on, and not a rate of starts: with one start, nothing stands for a second thing begun
//! after a first one already over.
//!
//! A start in the past is at its own point of its timeline now: still starting, it makes its
//! contact when it would; active, it meets the player on the first of its active ticks left on
//! which the player is where it reaches and can be hit by it there; over, it touches nothing more,
//! and leaves him recovering while its recovery lasts, and free after that. Nothing the player
//! has received rules out a past start: its own contacts are known as late as its sight of the
//! opponent is (its level's own-event delay is its observation delay), so a contact of a start
//! made after the newest sight wouldn't be known yet. Every history is kept.
//!
//! His place and his timing are one history: a walk seen carried through the whole delay is no
//! place for a start made during it. Where the sight shows him moving and that motion is carried
//! past the earliest start, nothing is placed in the past.

use crate::situation::{Situation, Threat};

/// What each start of one move begun before now comes to, asked of the starts in the order they
/// were begun, the earliest first: the tick it meets the player on, `None` when it meets him on
/// none. The move lands `lands_after` ticks after it begins and stays active for `active`.
/// `reaches_at(tick)`: whether the player, as the action takes him, is where it reaches on that
/// tick; `hittable_at(tick)`: whether it can hit him there, `None` where nothing says where he
/// is. A start meets him on the first of its active ticks left on which it reaches him and can
/// hit him; where some tick of them has nothing saying, on its first active tick from now, if it
/// reaches him there.
///
/// A later start's active ticks left begin no sooner than an earlier one's, and what is asked of
/// a tick is the same for every start: the ticks are looked at once for all the starts, not once
/// a start.
///
/// The planner works the same out in closed form for a plain action, whose motion goes one way
/// only (`planner::plain_ticks`): this is what that is held to.
#[cfg(test)]
pub(crate) struct PastContacts<Reaches, Hittable> {
    lands_after: i32,
    active: i32,
    reaches_at: Reaches,
    hittable_at: Hittable,
    /// The first tick nothing says where he is on, and the first a start meets him on.
    unknown: FirstTick,
    meets: FirstTick,
}

#[cfg(test)]
impl<Reaches: Fn(i32) -> bool, Hittable: Fn(i32) -> Option<bool>> PastContacts<Reaches, Hittable> {
    pub(crate) fn new(lands_after: i32, active: i32, reaches_at: Reaches, hittable_at: Hittable) -> Self {
        Self {
            lands_after,
            active,
            reaches_at,
            hittable_at,
            unknown: FirstTick::NOTHING_LOOKED_AT,
            meets: FirstTick::NOTHING_LOOKED_AT,
        }
    }

    /// What the start made `-begun` ticks before now comes to; `begun` is no earlier than the
    /// start asked about before.
    pub(crate) fn of(&mut self, begun: i32) -> Option<i32> {
        let first = begun + self.lands_after;
        let (from, until) = (first.max(0), first + self.active.max(1));
        let hittable_at = &self.hittable_at;
        if self
            .unknown
            .first(from, until, |tick| hittable_at(tick).is_none())
            .is_some()
        {
            return contact_tick(begun, self.lands_after, self.active).filter(|lands| (self.reaches_at)(*lands));
        }
        let reaches_at = &self.reaches_at;
        self.meets
            .first(from, until, |tick| reaches_at(tick) && hittable_at(tick) == Some(true))
    }
}

/// The first tick from some tick on that passes a test, asked from ticks that never go back: a
/// tick looked at for one is not looked at again for the next.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct FirstTick {
    /// Every tick from the one last asked from up to this one, left out, was looked at.
    looked_until: i32,
    /// The first of them that passed, the last looked at; `None` when none did.
    found: Option<i32>,
}

#[cfg(test)]
impl FirstTick {
    const NOTHING_LOOKED_AT: Self = Self {
        looked_until: i32::MIN,
        found: None,
    };

    /// The first tick of `from..until` that passes `test`, `from` no earlier than the last asked.
    fn first(&mut self, from: i32, until: i32, test: impl Fn(i32) -> bool) -> Option<i32> {
        if let Some(found) = self.found {
            if found >= from {
                return (found < until).then_some(found);
            }
            self.found = None;
        }
        let mut tick = self.looked_until.max(from);
        while tick < until {
            if test(tick) {
                self.found = Some(tick);
                self.looked_until = tick + 1;
                return Some(tick);
            }
            tick += 1;
        }
        self.looked_until = tick;
        None
    }
}

/// What one start made `-begun` ticks before now comes to, by itself: what [`PastContacts`]
/// tells of it among others, for the tests to hold it to.
#[cfg(test)]
pub(crate) fn past_contact(
    begun: i32,
    lands_after: i32,
    active: i32,
    reaches_at: impl Fn(i32) -> bool,
    hittable_at: impl Fn(i32) -> Option<bool>,
) -> Option<i32> {
    let first = begun + lands_after;
    let left = first.max(0)..first + active.max(1);
    if left.clone().any(|tick| hittable_at(tick).is_none()) {
        return contact_tick(begun, lands_after, active).filter(|lands| reaches_at(*lands));
    }
    left.clone()
        .find(|tick| reaches_at(*tick) && hittable_at(*tick) == Some(true))
}

/// The first tick from now a start begun `begun` ticks from now (before now, less than 0) makes
/// its contact on, for a move that lands `lands_after` ticks after it begins and stays active
/// for `active`: when it would, if that is still to come; now, if it is active now; `None` once
/// its active ticks are over. The player's body is open to it from now on, its buttons read
/// before contacts are on each tick: what can't reach it now (it is up in the air, as for what
/// only hits along the ground) is for whoever weighs the contact to say, at that tick.
#[cfg(test)]
pub(crate) fn contact_tick(begun: i32, lands_after: i32, active: i32) -> Option<i32> {
    let first = begun + lands_after;
    if begun >= 0 || first >= 0 {
        return Some(first);
    }
    (first + active.max(1) > 0).then_some(0)
}

/// What a decision makes of the unseen ticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Unseen {
    /// How many ticks before now his one start may lie.
    pub ticks: i32,
    /// He was seen moving, and his motion is carried past the earliest such tick: nothing was
    /// placed in the past.
    pub moving: bool,
}

/// What `situation` makes of the ticks since the newest sight of him.
pub(crate) fn unseen_of(situation: &Situation) -> Unseen {
    if !situation.opponent_seen {
        return Unseen::default();
    }
    let age = situation.seen_ago.max(0);
    // Free when seen, he may have begun on any tick since; held, from his release on, when it
    // is past. What stays up is free up there.
    let aloft_free = situation.they_are_aloft && situation.threat == Threat::None;
    let free_since = if aloft_free { age } else { -situation.their_free_in };
    let ticks = free_since.clamp(0, age);
    if ticks == 0 {
        return Unseen::default();
    }
    // His seen motion is carried for so many ticks after the sight: past the earliest start,
    // the place he is taken to be in is no place of a history with that start.
    if situation.their_carried_ticks > age - ticks {
        return Unseen { ticks: 0, moving: true };
    }
    Unseen { ticks, moving: false }
}
