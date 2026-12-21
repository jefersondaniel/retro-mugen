//! [`ShotPath`]: where what a fired move sends out went, tick by tick, as a rehearsal followed
//! it.
//!
//! What a move fires is its character's own, and where it goes can be measured before any
//! fight: the rehearsal follows each thing the move sends out by itself, and keeps where its
//! hitting area was on each tick as a few stretches of time, each with the bounds the area kept
//! within all through it. A stretch never claims less than was seen: two are joined by taking
//! the bounds around both, for all the ticks between. A shot that rises, falls, stops or comes
//! back keeps those passes apart in time, so that what is near at one height early and at
//! another later is not taken for one place.
//!
//! A path says how far it was followed. A thing followed to its own end (its time ran out, it
//! played its ending through, or it left the screen) says where it went; one that touched
//! whoever it was tried on, or was still there when the try ended, says nothing of what came
//! after. And a path is only that move's path where its files say nothing of the fight changes
//! it: what a helper does is its own states', which a catalog doesn't read, and a projectile
//! whose course is worked out as the fight runs may go elsewhere another time.
//!
//! Everything counts from where its player was on the first tick of the move's state, facing
//! right, in game units: forward is positive and up is negative. Ticks count from that first
//! tick as the rehearsal counts a move's, which a pause of the fight doesn't move.

use crate::Extent;

/// The most stretches a path keeps, for all the things it follows: enough for a shot that goes
/// up and then down, or out and back, to keep each part apart, and few enough that a catalog
/// keeps one for every move that fires without weighing much.
pub const MOST_PATH_SEGMENTS: usize = 8;
/// The most things of one move a path follows apart. A move that sends out more has the rest
/// left out, and its path says it wasn't followed whole.
pub const MOST_PATH_THINGS: usize = 4;

/// A stretch of a path: the hitting area of one of the things followed was within `bounds` on
/// every tick from `first_tick` to `last_tick` that it was there.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PathSegment {
    /// Which of the things it is of, in the order they came out.
    pub thing: u8,
    pub first_tick: i32,
    pub last_tick: i32,
    pub bounds: Extent,
}

impl PathSegment {
    /// What it covers in space and time, for choosing the stretches that join with least lost.
    fn volume(&self) -> i64 {
        let width = (self.bounds.front - self.bounds.back + 1).max(1) as i64;
        let height = (self.bounds.bottom - self.bounds.top + 1).max(1) as i64;
        let ticks = (self.last_tick - self.first_tick + 1).max(1) as i64;
        width * height * ticks
    }

    /// The stretch around this one and `later`, of the same thing.
    fn joined_with(&self, later: &Self) -> Self {
        Self {
            thing: self.thing,
            first_tick: self.first_tick.min(later.first_tick),
            last_tick: self.last_tick.max(later.last_tick),
            bounds: self.bounds.around(later.bounds),
        }
    }
}

/// How following one thing ended.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ThingEnd {
    /// It ended by itself, touching nobody: its time ran out, it went past how high or low it
    /// may go, or it played its ending through.
    #[default]
    Ended,
    /// It ended past an edge of the screen. A screen elsewhere may let it go on: nothing is told
    /// of it beyond where it was last followed.
    LeftTheScreen,
    /// It touched the one it was tried on, and what it would have done after is unknown.
    Touched,
    /// It was still there when the try was over.
    StillThere,
}

/// One thing a fired move sent out, as it was followed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PathThing {
    pub end: ThingEnd,
    /// It is a helper, not a projectile.
    pub is_helper: bool,
    /// The tick it was first there, and where it was then, forward of where its player was
    /// and in game units: what tells whether a launch elsewhere puts it past the edge it is
    /// removed at as it comes out.
    pub first_tick: i32,
    pub start_ahead: i32,
    /// How far past the screen's edge a projectile goes before it is removed, and past the
    /// stage's wall going out, in game units. `None` for a helper, which goes where its states
    /// take it.
    pub edge_bound: Option<i32>,
    pub stage_bound: Option<i32>,
    /// On that tick it was going forward: out past the wall ahead, as it came out.
    pub goes_forward: bool,
    /// A projectile that ends at once when it goes past a bound, playing no ending that could
    /// still hit.
    pub ends_at_once_out_of_bounds: bool,
    /// When last followed it was being turned back along the floor: it might come back.
    pub turning_back: bool,
    /// The farthest forward its hitting area was followed to.
    pub farthest_front: i32,
}

impl PathThing {
    /// Whether it was followed to an end of its own, so that where it went after is known: it
    /// ended by itself, or left the screen going on its way and not coming back.
    pub const fn was_followed_to_its_end(&self) -> bool {
        match self.end {
            ThingEnd::Ended => true,
            ThingEnd::LeftTheScreen => !self.turning_back,
            ThingEnd::Touched | ThingEnd::StillThere => false,
        }
    }
}

/// Whether a path is the move's whatever the fight: what the catalog can tell of it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PathUse {
    /// Everything it sent out is a projectile of the move's own states whose files write where
    /// it starts, how it moves, what it shows and when it is fired as numbers from its player.
    #[default]
    TheMovesOwn,
    /// Something it sent out is a helper: what a helper does is its own states', which may
    /// aim, follow the opponent or go by variables, and which a catalog doesn't read.
    SentByAHelper,
    /// A projectile's course or the time it is fired is worked out as the fight runs: from
    /// where the opponent is, from a variable, or from something else no catalog reads.
    WorkedOutInTheFight,
    /// Something came out while its player was in a state that isn't the move's, which may be
    /// another move's.
    FromAnotherState,
}

/// Where what a fired move sends out went, as a rehearsal followed it. See the module's notes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ShotPath {
    /// The attacking state it was measured for.
    pub state: i32,
    /// How high above the floor its player's feet were on the move's first tick, in game units.
    pub launch_height: i32,
    pub segments: [PathSegment; MOST_PATH_SEGMENTS],
    pub segment_count: u8,
    pub things: [PathThing; MOST_PATH_THINGS],
    pub thing_count: u8,
    /// More things came out than a path follows, and the rest weren't.
    pub things_left_out: bool,
    pub applies: PathUse,
}

impl ShotPath {
    /// A path of the move attacking in `state`, begun `launch_height` above the floor, with
    /// nothing followed yet.
    pub const fn begun(state: i32, launch_height: i32) -> Self {
        Self {
            state,
            launch_height,
            segments: [PathSegment {
                thing: 0,
                first_tick: 0,
                last_tick: 0,
                bounds: Extent {
                    back: 0,
                    front: 0,
                    top: 0,
                    bottom: 0,
                },
            }; MOST_PATH_SEGMENTS],
            segment_count: 0,
            things: [PathThing {
                end: ThingEnd::Ended,
                is_helper: false,
                first_tick: 0,
                start_ahead: 0,
                edge_bound: None,
                stage_bound: None,
                goes_forward: false,
                ends_at_once_out_of_bounds: false,
                turning_back: false,
                farthest_front: 0,
            }; MOST_PATH_THINGS],
            thing_count: 0,
            things_left_out: false,
            applies: PathUse::TheMovesOwn,
        }
    }

    pub fn segments(&self) -> &[PathSegment] {
        &self.segments[..self.segment_count as usize]
    }

    pub fn things(&self) -> &[PathThing] {
        &self.things[..self.thing_count as usize]
    }

    /// Whether it is the move's path whatever the fight, as far as the catalog can tell.
    pub fn applies(&self) -> bool {
        self.applies == PathUse::TheMovesOwn
    }

    /// Whether everything the move sent out was followed to an end of its own.
    pub fn is_complete(&self) -> bool {
        self.thing_count > 0 && !self.things_left_out && self.things().iter().all(PathThing::was_followed_to_its_end)
    }

    /// Starts following another thing, first there on `tick`. `None` when the path follows as
    /// many as it can already: that one is left out.
    pub fn add_thing(&mut self, thing: PathThing) -> Option<u8> {
        if self.thing_count as usize >= MOST_PATH_THINGS {
            self.things_left_out = true;
            return None;
        }
        let place = self.thing_count;
        self.things[place as usize] = thing;
        self.thing_count += 1;
        Some(place)
    }

    /// Takes in where the hitting area of the thing at `thing` was on `tick`, joining two
    /// stretches of one thing where that leaves more than the path keeps: the two that cover
    /// least more joined than apart.
    pub fn see(&mut self, thing: u8, tick: i32, extent: Extent) {
        if let Some(kept) = self.things.get_mut(thing as usize) {
            kept.farthest_front = kept.farthest_front.max(extent.front);
        }
        let count = self.segment_count as usize;
        // The thing's stretches stay together, in order of time: a new one goes after its
        // thing's last, or after those of the things before it.
        let place = self.segments[..count]
            .iter()
            .rposition(|segment| segment.thing <= thing)
            .map_or(0, |last| last + 1);
        let seen = PathSegment {
            thing,
            first_tick: tick,
            last_tick: tick,
            bounds: extent,
        };
        // Seen again on the tick it was last seen, as a pause lets it, it joins that stretch.
        if place > 0 {
            let last = &mut self.segments[place - 1];
            if last.thing == thing && last.last_tick == tick {
                *last = last.joined_with(&seen);
                return;
            }
        }
        if count < MOST_PATH_SEGMENTS {
            self.segments.copy_within(place..count, place + 1);
            self.segments[place] = seen;
            self.segment_count += 1;
            return;
        }
        // Full: of the stretches and the new one, the two neighbours of one thing that cover
        // least more joined than apart are joined.
        let mut all = [seen; MOST_PATH_SEGMENTS + 1];
        all[..place].copy_from_slice(&self.segments[..place]);
        all[place + 1..].copy_from_slice(&self.segments[place..]);
        let cost = |first: &PathSegment, second: &PathSegment| {
            first.joined_with(second).volume() - first.volume() - second.volume()
        };
        let cheapest = (0..MOST_PATH_SEGMENTS)
            .filter(|at| all[*at].thing == all[at + 1].thing)
            .min_by_key(|at| (cost(&all[*at], &all[at + 1]), *at));
        let Some(at) = cheapest else {
            // No two stretches of one thing, which fewer things than stretches never leave:
            // what can't be kept leaves the path not followed whole.
            self.things_left_out = true;
            return;
        };
        all[at] = all[at].joined_with(&all[at + 1]);
        all.copy_within(at + 2.., at + 1);
        self.segments.copy_from_slice(&all[..MOST_PATH_SEGMENTS]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(front: i32, top: i32) -> Extent {
        Extent {
            back: front - 20,
            front,
            top,
            bottom: top + 20,
        }
    }

    #[test]
    fn a_long_flight_is_kept_in_few_stretches_that_hold_every_tick_of_it() {
        let mut path = ShotPath::begun(1000, 0);
        let thing = path.add_thing(PathThing::default()).unwrap();
        // Out and up, then back down.
        let at = |tick: i32| area(tick * 6, -60 - 3 * (30 - (tick - 30).abs()));
        for tick in 0..60 {
            path.see(thing, tick, at(tick));
        }
        assert_eq!(path.segments().len(), MOST_PATH_SEGMENTS);
        for tick in 0..60 {
            let seen = at(tick);
            let holding = path.segments().iter().find(|segment| {
                (segment.first_tick..=segment.last_tick).contains(&tick)
                    && segment.bounds.back <= seen.back
                    && segment.bounds.front >= seen.front
                    && segment.bounds.top <= seen.top
                    && segment.bounds.bottom >= seen.bottom
            });
            assert!(holding.is_some(), "tick {tick} is held");
        }
        let first = path.segments()[0];
        let last = path.segments()[MOST_PATH_SEGMENTS - 1];
        assert!(first.last_tick < last.first_tick, "in order of time");
    }

    #[test]
    fn two_things_keep_their_own_stretches() {
        let mut path = ShotPath::begun(1000, 0);
        let low = path.add_thing(PathThing::default()).unwrap();
        let high = path.add_thing(PathThing::default()).unwrap();
        for tick in 0..40 {
            path.see(low, tick, area(tick * 4, -30));
            path.see(high, tick, area(tick * 4, -120));
        }
        let of = |thing: u8| path.segments().iter().filter(move |segment| segment.thing == thing);
        assert!(of(low).all(|segment| segment.bounds.top == -30));
        assert!(of(high).all(|segment| segment.bounds.bottom == -100));
        assert!(of(low).count() >= 1 && of(high).count() >= 1);
    }

    #[test]
    fn a_path_is_complete_only_when_everything_was_followed_to_its_own_end() {
        let mut path = ShotPath::begun(1000, 0);
        assert!(!path.is_complete(), "nothing followed");
        path.add_thing(PathThing::default());
        assert!(path.is_complete());
        path.things[0].end = ThingEnd::Touched;
        assert!(!path.is_complete());
        path.things[0].end = ThingEnd::LeftTheScreen;
        assert!(path.is_complete());
        path.things[0].turning_back = true;
        assert!(!path.is_complete(), "it might come back");
    }
}
