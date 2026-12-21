//! What two moves begun about the same time come to, worked out from their timelines and the
//! distance: whose boxes cover the other first, who is out of reach, and who is still held by
//! a move that missed when the other's lands.
//!
//! A computer player's own move is a [`Mine`]: it knows when it sets about it. A move the
//! opponent may begin is a [`Theirs`], and when it begins isn't known: any tick of the
//! [`WINDOW`] is as likely as another. So an exchange is counted in those ticks: on how many
//! of them the opponent's move lands first, on how many the player's lands on an opponent
//! already held by its own, and so on. Nothing is drawn, and nothing is divided by a number
//! that isn't written here.

use std::ops::Range;

/// The ticks an exchange is counted over: the opponent begins what it begins on one of them.
/// 24 ticks is what the slowest level takes to see and to decide, and longer than most moves
/// take to land.
pub const WINDOW: i32 = 24;
/// A tick that never comes: when something never reaches.
pub const NEVER: i32 = i32::MAX / 4;

/// A move of the player's, as a timeline counted from now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mine {
    /// Ticks until it can first hit.
    pub lands_in: i32,
    /// Ticks until its player is free again.
    pub free_in: i32,
    /// Ticks until its player is where it attacks from, when it jumps or steers there first.
    pub prepared_in: i32,
    /// How much nearer the opponent that leaves its player, and how much nearer it is when
    /// the move is over, in game units.
    pub advance: i32,
    pub ends_nearer: i32,
    /// Ticks until its player is off the ground, where what only hits along the ground no
    /// longer reaches it. [`NEVER`] for a move made on the ground.
    pub grounded_for: i32,
    /// Ticks until its player touches down, for a jump-in; `None` for anything else.
    pub touchdown: Option<i32>,
}

/// A move the opponent may begin, as it stands toward the player now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Theirs {
    /// Ticks from beginning it until it can first hit the player, and for how many it then
    /// hits.
    pub lands_after: i32,
    pub active: i32,
    /// Ticks from beginning it until its player is free again.
    pub free_after: i32,
    /// How far short of the player's body it is from where the two stand, in game units. 0 or
    /// less when it reaches.
    pub short_by: i32,
    /// The first tick it can begin on and reach a player that stays where it is: 0 when it
    /// reaches now, later when the opponent is walking in, [`NEVER`] when it isn't.
    pub reaches_from: i32,
    /// It only hits someone on the ground: a low attack, a throw.
    pub needs_ground: bool,
    /// On how many ticks before now it may already have been begun, unseen: its one start lies
    /// on any of them or on any tick of the window, each as likely as another
    /// ([`crate::unseen`]).
    pub unseen: i32,
}

/// An exchange, counted in the ticks of the [`WINDOW`] the opponent's move may begin on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Exchange {
    /// Ticks on which the opponent's move lands on the player before the player's can hit.
    pub they_land_first: i32,
    /// Ticks on which the opponent has begun by the time the player's move can hit, and is
    /// held by its own move: it lands, if it reaches.
    pub caught_committed: i32,
    /// Ticks on which the opponent has yet to begin when the player's move can hit, or is
    /// free again by then: it is then hit as someone doing nothing is.
    pub caught_idle: i32,
    /// Ticks on which, the player's move having missed, the opponent's lands while the player
    /// is still held by it.
    pub punished: i32,
}

/// How many ticks of the window there are from `from` up to, and not counting, `until`.
fn ticks_between(from: i32, until: i32) -> i32 {
    (until.clamp(0, WINDOW) - from.clamp(0, WINDOW)).max(0)
}

/// What `mine` and `theirs` come to, when `theirs` begins on any tick of the window, or on any
/// unseen tick before now.
pub fn exchange(mine: &Mine, theirs: &Theirs) -> Exchange {
    exchange_leaving_out(mine, theirs, 0..0)
}

/// [`exchange`], where the starts begun on the ticks `left_out` (from now on) are left out of
/// what punishes a move that missed: those a take-off's landing is priced for on its own.
pub fn exchange_leaving_out(mine: &Mine, theirs: &Theirs, left_out: Range<i32>) -> Exchange {
    // From when theirs reaches the player: at once, once the player has come to it, or once
    // its own player has walked in.
    let (reaches_from_tick, comes_to_it) = if theirs.short_by <= 0 {
        (0, false)
    } else if theirs.short_by <= mine.advance {
        (mine.prepared_in, true)
    } else {
        (theirs.reaches_from, false)
    };
    // It lands first when it begins early enough to hit before the player's does, and
    // while the player is where it hits: on the ground, for what needs that.
    let exposed_for = if theirs.needs_ground {
        mine.lands_in.min(mine.grounded_for)
    } else {
        mine.lands_in
    };
    // What was begun before now meets the player now when it is active now,
    // and doesn't at all once its active ticks are over; a player that is nowhere it hits from
    // now on isn't met by it.
    let latest = if exposed_for > 0 {
        exposed_for - theirs.lands_after
    } else {
        -theirs.unseen
    };
    // A player that walks into it is hit while it still hits; an opponent that walks in
    // begins it once it reaches.
    let earliest = if comes_to_it {
        reaches_from_tick - theirs.lands_after - theirs.active + 1
    } else if theirs.unseen > 0 && reaches_from_tick == 0 {
        // Begun before now, from the first of the unseen ticks.
        -theirs.unseen
    } else {
        reaches_from_tick
    };
    let earliest = if theirs.unseen > 0 {
        earliest.max(1 - theirs.lands_after - theirs.active)
    } else {
        earliest
    };
    let they_land_first = theirs.starts_between(earliest, latest);
    // By the time the player's move can hit, the opponent is held by one it began before
    // then, unless that was so long before that it is free again.
    let still_held_from = mine.lands_in - theirs.free_after + 1;
    let held_by_then = theirs.starts_between(still_held_from, mine.lands_in);
    // Where the player ends, a move that missed leaves it held until it is free.
    let reaches_at_the_end = theirs.short_by <= mine.ends_nearer || theirs.reaches_from <= mine.lands_in;
    let punished = if reaches_at_the_end && !theirs.needs_ground_past(mine) {
        let (from, until) = (mine.lands_in - theirs.lands_after, mine.free_in - theirs.lands_after);
        // Less the starts a take-off's landing is priced for, where any are left out. Those are
        // all begun now or later; the places before now are never among them.
        let (from_now, until_now) = (from.clamp(0, WINDOW), until.clamp(0, WINDOW));
        let left_out = (until_now.min(left_out.end) - from_now.max(left_out.start)).max(0);
        theirs.starts_between(from, until) - left_out
    } else {
        0
    };
    let landed_while_held = theirs.starts_between(earliest.max(still_held_from), latest.min(mine.lands_in));
    let caught_committed = (held_by_then - landed_while_held).max(0);
    Exchange {
        they_land_first,
        caught_committed,
        caught_idle: (theirs.positions() - they_land_first - caught_committed).max(0),
        punished,
    }
}

impl Theirs {
    /// On how many places its one start may lie: the window's ticks and the unseen ones before
    /// now. What an exchange counts is in these.
    pub fn positions(&self) -> i32 {
        WINDOW + self.unseen
    }

    /// How many of the places its start may lie on there are from `from` up to, and not
    /// counting, `until`: from the first unseen tick before now to the window's last.
    pub fn starts_between(&self, from: i32, until: i32) -> i32 {
        let first = -self.unseen;
        (until.clamp(first, WINDOW) - from.clamp(first, WINDOW)).max(0)
    }

    /// Whether it needs the player on the ground and the player's move has taken it off.
    fn needs_ground_past(&self, mine: &Mine) -> bool {
        self.needs_ground && mine.grounded_for < mine.lands_in
    }

    /// On how many ticks of the window it can begin and reach a player that is `advance`
    /// game units nearer than it stands now, and hit or have yet to. Back is less than 0.
    pub fn reaching_ticks(&self, advance: i32) -> i32 {
        if self.short_by <= advance {
            ticks_between(1 - self.lands_after - self.active, WINDOW)
        } else {
            ticks_between(self.reaches_from, WINDOW)
        }
    }

    /// On how many ticks of the window it can begin and land before a player that takes
    /// `ticks` to leave the ground has left it.
    pub fn catching_ticks(&self, ticks: i32) -> i32 {
        if self.short_by > 0 {
            return 0;
        }
        ticks_between(0, ticks - self.lands_after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A move that lands in `lands_in` from where its player stands, and holds it 20 more.
    fn from_here(lands_in: i32) -> Mine {
        Mine {
            lands_in,
            free_in: lands_in + 20,
            grounded_for: NEVER,
            ..Mine::default()
        }
    }

    fn in_reach(lands_after: i32) -> Theirs {
        Theirs {
            lands_after,
            active: 3,
            free_after: 2 * WINDOW,
            ..Theirs::default()
        }
    }

    #[test]
    fn the_quicker_of_two_moves_in_reach_lands_on_the_one_that_began() {
        // Mine lands in 4, theirs 8 after it begins: whenever it begins, mine is first.
        let quick = exchange(&from_here(4), &in_reach(8));
        assert_eq!(quick.they_land_first, 0);
        assert_eq!(quick.caught_committed, 4, "begun on the four ticks before mine lands");
        assert_eq!(quick.caught_idle, WINDOW - 4);
        // Mine lands in 20, theirs 5 after it begins: begun on any of the first 15 ticks, it
        // is first.
        let slow = exchange(&from_here(20), &in_reach(5));
        assert_eq!(slow.they_land_first, 15);
        assert_eq!(slow.caught_committed, 5);
        assert_eq!(slow.caught_idle, WINDOW - 20);
    }

    #[test]
    fn what_is_out_of_reach_lands_on_nobody_unless_the_player_comes_to_it() {
        let far = Theirs {
            short_by: 40,
            reaches_from: NEVER,
            ..in_reach(5)
        };
        let staying = exchange(&from_here(20), &far);
        assert_eq!(staying.they_land_first, 0);
        assert_eq!(staying.punished, 0);
        // Walking 60 nearer over 12 ticks, then a move that lands 8 later.
        let walking_in = Mine {
            prepared_in: 12,
            advance: 60,
            ends_nearer: 60,
            ..from_here(20)
        };
        let met = exchange(&walking_in, &far);
        // It hits the player from when it arrives, on tick 12, if it began no later than 14
        // (to land before tick 20) and is still out then (begun no earlier than tick 5).
        assert_eq!(met.they_land_first, 15 - 5);
        // And a move of mine that missed is punished by one begun in time to land before
        // the player is free.
        assert!(met.punished > 0);
    }

    #[test]
    fn an_opponent_walking_in_reaches_from_when_it_gets_there() {
        let walking_in = Theirs {
            short_by: 30,
            reaches_from: 10,
            ..in_reach(5)
        };
        let found = exchange(&from_here(40), &walking_in);
        assert_eq!(found.they_land_first, WINDOW - 10);
        assert_eq!(walking_in.reaching_ticks(0), WINDOW - 10);
        assert_eq!(
            walking_in.reaching_ticks(30),
            WINDOW,
            "a player that steps in is in reach"
        );
        assert_eq!(walking_in.reaching_ticks(-30), WINDOW - 10);
    }

    #[test]
    fn what_needs_the_ground_misses_a_player_that_has_left_it() {
        let low = Theirs {
            needs_ground: true,
            ..in_reach(6)
        };
        let jumping_in = Mine {
            grounded_for: 5,
            ..from_here(30)
        };
        assert_eq!(exchange(&jumping_in, &low).they_land_first, 0, "up before it can land");
        assert_eq!(exchange(&jumping_in, &low).punished, 0);
        let slow_to_leave = Mine {
            grounded_for: 12,
            ..from_here(30)
        };
        assert_eq!(exchange(&slow_to_leave, &low).they_land_first, 6);
        assert_eq!(low.catching_ticks(12), 6);
        assert_eq!(low.catching_ticks(4), 0);
    }
}
