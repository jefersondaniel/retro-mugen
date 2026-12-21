//! [`DelayedSights`]: the last ticks of what something looked like, so that the computer
//! reads them as late as a person reacts.
//!
//! A computer player keeps one of these for the body of each enemy, and one for what else
//! can hit ([`Hazard`](crate::Hazard)s), which is its side's and no one enemy's. All of
//! them take something in on every tick, the ticks that showed nothing among them, so that
//! what was kept of one enemy goes on whoever its player faces meanwhile, and a change of
//! whom it faces shows it nothing sooner than its level reads.
//!
//! Each is kept with the tick it was seen on, as its player counts ticks: what was seen of
//! the opponent can then be held against what the player itself was doing on that same tick,
//! and not on the tick it came to be read, and what two of these hold is put together by
//! the tick both were seen on ([`DelayedSights::on_tick`]), never by where each keeps it.

use crate::{
    Area, EnemyBody, EnemyIdentity, Hazard, HazardIdentity, HazardSource, Motion, HAZARDS_SEEN, NO_ACTION_SHOWN,
};

/// How many ticks are kept, which is more than the latest any level sees: a level reads up
/// to [`LATEST_READ`] ticks back, and what was seen that long ago is the one after as many.
pub const SIGHTS_KEPT: usize = 32;
/// The latest any level reads what it kept, in ticks: its easiest level's delay.
pub const LATEST_READ: usize = 30;
const _: () = assert!(SIGHTS_KEPT > LATEST_READ, "the latest read has to be kept");

/// The bodies of one enemy on the last ticks.
pub type DelayedBodies = DelayedSights<EnemyBody>;

/// What something looked like on one tick, read later.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Observation<'a, Seen> {
    /// The tick it was seen on, as the player that kept it counts them.
    pub tick: u32,
    pub sight: &'a Seen,
}

/// Something as seen on each of the last [`SIGHTS_KEPT`] ticks.
///
/// Something is taken in on every tick, so what was seen on a tick is in the place its tick
/// says, and is found by how long ago that was: no tick is kept beside each sight, and a read
/// touches the sight alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DelayedSights<Seen> {
    sights: [Option<Seen>; SIGHTS_KEPT],
    /// The tick of the last one put in.
    last: u32,
    /// How many were put in, up to [`SIGHTS_KEPT`].
    count: u8,
}

impl<Seen: Copy> Default for DelayedSights<Seen> {
    fn default() -> Self {
        Self {
            sights: [None; SIGHTS_KEPT],
            last: 0,
            count: 0,
        }
    }
}

impl<Seen: Copy> DelayedSights<Seen> {
    /// Takes in what there is to see on `tick`, which is the tick after the last one put in:
    /// nothing, on a tick that showed nothing. A tick that isn't forgets what was kept, which
    /// is of ticks that don't follow on: what was kept beside its tick read older instead, so a
    /// tick skipped is a mistake of the caller, asserted where debug assertions are on.
    pub fn push(&mut self, tick: u32, sight: Option<Seen>) {
        debug_assert!(
            follows_on(self.count, self.last, tick),
            "{tick} follows on {}",
            self.last
        );
        if self.count > 0 && tick != self.last.wrapping_add(1) {
            self.count = 0;
        }
        self.sights[tick as usize % SIGHTS_KEPT] = sight;
        self.last = tick;
        self.count = (self.count + 1).min(SIGHTS_KEPT as u8);
    }

    /// What was seen `ticks_ago`, counting from the last one put in. `None` while that tick
    /// hasn't been seen, and when there was nothing to see.
    pub fn seen(&self, ticks_ago: usize) -> Option<&Seen> {
        self.observed(ticks_ago).map(|observed| observed.sight)
    }

    /// The same, with the tick it was seen on.
    pub fn observed(&self, ticks_ago: usize) -> Option<Observation<'_, Seen>> {
        if ticks_ago >= self.count as usize {
            return None;
        }
        let tick = self.last.wrapping_sub(ticks_ago as u32);
        let sight = self.sights[tick as usize % SIGHTS_KEPT].as_ref()?;
        Some(Observation { tick, sight })
    }

    /// What was seen on `tick`. `None` when that tick isn't kept, or showed nothing.
    pub fn on_tick(&self, tick: u32) -> Option<&Seen> {
        if self.last.wrapping_sub(tick) >= self.count as u32 {
            return None;
        }
        self.sights[tick as usize % SIGHTS_KEPT].as_ref()
    }

    /// Forgets everything, as when a new opponent walks in.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Whether `tick` follows on a history that holds `count` ticks, the last of them `last`: any
/// tick does on one that holds none, as on one cleared for a new enemy.
fn follows_on(count: u8, last: u32, tick: u32) -> bool {
    count == 0 || tick == last.wrapping_add(1)
}

/// What fills a place of a hazard list that held nothing: it is never read.
const NOTHING_HELD: Hazard = Hazard {
    area: Area {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    },
    motion: Motion { x: 0, y: 0 },
    source: HazardSource::Projectile,
    hits: false,
    action: NO_ACTION_SHOWN,
    maker: EnemyIdentity::NOBODY,
    identity: HazardIdentity::NONE,
};

/// What else could hit on each of the last [`SIGHTS_KEPT`] ticks, read late as the bodies
/// are: one list for all of a player's enemies, as the sight shows it on each tick.
///
/// A list is taken in on every tick, so the one of a tick is where its tick says, as long
/// ago as it was. Of each list only the places that held something are kept, with which
/// those were: on most ticks nothing flies, and a tick of it then writes and reads the byte
/// that says so rather than the whole list. What a place that held nothing keeps is never
/// read, and two histories are the same when what they hold is.
#[derive(Clone, Copy, Debug)]
pub struct DelayedHazards {
    lists: [[Hazard; HAZARDS_SEEN]; SIGHTS_KEPT],
    /// Which places of each list held something, a bit for each place.
    held: [u8; SIGHTS_KEPT],
    /// The tick of the last list taken in.
    last: u32,
    /// How many were taken in, up to [`SIGHTS_KEPT`].
    count: u8,
}

const _: () = assert!(HAZARDS_SEEN <= u8::BITS as usize, "a bit for each place of a list");

/// The hazards a [`DelayedHazards`] kept of one tick, each in the place the sight showed it
/// in.
#[derive(Clone, Copy, Debug)]
pub struct HazardsKept<'a> {
    held: u8,
    list: &'a [Hazard; HAZARDS_SEEN],
}

impl HazardsKept<'static> {
    /// A list that held nothing.
    pub const NONE: Self = Self {
        held: 0,
        list: &[NOTHING_HELD; HAZARDS_SEEN],
    };
}

impl<'a> HazardsKept<'a> {
    /// The hazards, in the order of their places.
    pub fn iter(&self) -> HeldPlaces<'a> {
        HeldPlaces {
            held: self.held,
            list: self.list,
        }
    }

    /// Whether every place of the list held something.
    pub fn is_full(&self) -> bool {
        self.held == (1 << HAZARDS_SEEN) - 1
    }

    /// The list as the sight showed it.
    #[inline]
    pub fn to_list(&self) -> [Option<Hazard>; HAZARDS_SEEN] {
        let mut list = [None; HAZARDS_SEEN];
        let mut held = self.held;
        while held != 0 {
            let place = held.trailing_zeros() as usize;
            list[place] = Some(self.list[place]);
            held &= held - 1;
        }
        list
    }
}

/// The hazards of the places of a list that held something, in the order of their places.
pub struct HeldPlaces<'a> {
    /// The places not gone through yet, a bit for each.
    held: u8,
    list: &'a [Hazard; HAZARDS_SEEN],
}

impl<'a> Iterator for HeldPlaces<'a> {
    type Item = &'a Hazard;

    #[inline]
    fn next(&mut self) -> Option<&'a Hazard> {
        if self.held == 0 {
            return None;
        }
        let place = self.held.trailing_zeros() as usize;
        self.held &= self.held - 1;
        Some(&self.list[place])
    }
}

impl Default for DelayedHazards {
    fn default() -> Self {
        Self {
            lists: [[NOTHING_HELD; HAZARDS_SEEN]; SIGHTS_KEPT],
            held: [0; SIGHTS_KEPT],
            last: 0,
            count: 0,
        }
    }
}

impl DelayedHazards {
    /// Takes in what else could hit on `tick`, which is the tick after the last one taken
    /// in: a tick that isn't forgets what was kept, which is of ticks that don't follow on, and
    /// is asserted where debug assertions are on, as the bodies' is.
    pub fn push(&mut self, tick: u32, hazards: &[Option<Hazard>; HAZARDS_SEEN]) {
        debug_assert!(
            follows_on(self.count, self.last, tick),
            "{tick} follows on {}",
            self.last
        );
        if self.count > 0 && tick != self.last.wrapping_add(1) {
            self.count = 0;
        }
        let place = tick as usize % SIGHTS_KEPT;
        let mut held = 0;
        for (kept, (shown, bit)) in self.lists[place].iter_mut().zip(hazards.iter().zip(0..)) {
            if let Some(shown) = shown {
                *kept = *shown;
                held |= 1 << bit;
            }
        }
        self.held[place] = held;
        self.last = tick;
        self.count = (self.count + 1).min(SIGHTS_KEPT as u8);
    }

    /// The tick of what was taken in `ticks_ago`, counting from the last one. `None` while
    /// that tick hasn't been seen.
    pub fn tick_of(&self, ticks_ago: usize) -> Option<u32> {
        (ticks_ago < self.count as usize).then(|| self.last.wrapping_sub(ticks_ago as u32))
    }

    /// What was taken in `ticks_ago`, counting from the last one. `None` while that tick
    /// hasn't been seen.
    pub fn seen(&self, ticks_ago: usize) -> Option<HazardsKept<'_>> {
        self.on_tick(self.tick_of(ticks_ago)?)
    }

    /// What was taken in on `tick`. `None` when that tick isn't kept.
    pub fn on_tick(&self, tick: u32) -> Option<HazardsKept<'_>> {
        let ago = self.last.wrapping_sub(tick);
        if ago >= self.count as u32 {
            return None;
        }
        let place = tick as usize % SIGHTS_KEPT;
        Some(HazardsKept {
            held: self.held[place],
            list: &self.lists[place],
        })
    }
}

impl PartialEq for DelayedHazards {
    fn eq(&self, other: &Self) -> bool {
        let same_ticks = self.count == other.count && (self.count == 0 || self.last == other.last);
        same_ticks
            && (0..self.count as usize).all(|ticks_ago| {
                let (Some(mine), Some(theirs)) = (self.seen(ticks_ago), other.seen(ticks_ago)) else {
                    return false;
                };
                mine.held == theirs.held && mine.iter().eq(theirs.iter())
            })
    }
}

impl Eq for DelayedHazards {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BodySight, Spot};

    fn at(x: i32) -> Option<EnemyBody> {
        Some(EnemyBody {
            body: BodySight {
                spot: Spot { x, y: 0 },
                ..BodySight::default()
            },
            ..EnemyBody::default()
        })
    }

    #[test]
    fn a_tick_is_read_as_late_as_asked() {
        let mut sights = DelayedBodies::default();
        for x in 0..100 {
            sights.push(x as u32, at(x));
        }
        assert_eq!(sights.seen(0).map(|sight| sight.body.spot.x), Some(99));
        assert_eq!(sights.seen(15).map(|sight| sight.body.spot.x), Some(84));
        assert_eq!(sights.seen(31).map(|sight| sight.body.spot.x), Some(68));
    }

    #[test]
    fn what_was_never_seen_is_not_made_up() {
        let mut sights = DelayedBodies::default();
        assert!(sights.seen(0).is_none());
        sights.push(1, at(7));
        assert!(sights.seen(0).is_some());
        assert!(sights.seen(1).is_none());
        assert!(sights.seen(SIGHTS_KEPT).is_none());
    }

    #[test]
    fn every_sight_kept_says_the_tick_it_was_seen_on() {
        let mut sights = DelayedBodies::default();
        // The ticks are its player's, which needn't start at 0, and a tick may show no one.
        for tick in 500..600_u32 {
            let nobody = tick == 590;
            sights.push(tick, if nobody { None } else { at(tick as i32) });
        }
        for ticks_ago in [0, 1, 15, SIGHTS_KEPT - 1] {
            let observed = sights.observed(ticks_ago).expect("kept");
            assert_eq!(observed.tick, 599 - ticks_ago as u32);
            assert_eq!(
                observed.sight.body.spot.x, observed.tick as i32,
                "the sight of that tick"
            );
        }
        assert!(sights.observed(9).is_none(), "the tick that showed no one");
        assert_eq!(sights.on_tick(585).map(|sight| sight.body.spot.x), Some(585));
        assert!(sights.on_tick(590).is_none(), "no one was there");
        assert!(sights.on_tick(599 - SIGHTS_KEPT as u32).is_none(), "no longer kept");
        assert!(sights.on_tick(600).is_none(), "not seen yet");
        sights.clear();
        assert!(sights.on_tick(599).is_none(), "forgotten");
    }

    #[test]
    fn two_histories_are_put_together_by_the_tick_and_not_by_where_each_keeps_it() {
        // One took something in on every tick; the other was begun later, as the history
        // of an enemy that walked in is, so the same tick is kept in other places.
        let mut early = DelayedBodies::default();
        let mut late = DelayedBodies::default();
        for tick in 1..=50_u32 {
            early.push(tick, at(tick as i32));
            if tick > 40 {
                late.push(tick, at(-(tick as i32)));
            }
        }
        let read = early.observed(5).expect("kept");
        assert_eq!(read.tick, 45);
        let joined = late.on_tick(read.tick).expect("the same tick, in the other");
        assert_eq!(joined.body.spot.x, -45);
        // A tick one of them never saw is no tick to join on.
        let older = early.observed(15).expect("kept");
        assert!(late.on_tick(older.tick).is_none(), "tick 35 was before it began");
    }

    /// The history as it was first kept: every sight beside its tick, found by looking
    /// through them. What is kept by the place of its tick has to read back exactly the same
    /// of ticks that follow on.
    struct EveryTickKept<Seen> {
        sights: [Option<Seen>; SIGHTS_KEPT],
        ticks: [u32; SIGHTS_KEPT],
        next: usize,
        count: usize,
    }

    impl<Seen: Copy> EveryTickKept<Seen> {
        fn new() -> Self {
            Self {
                sights: [None; SIGHTS_KEPT],
                ticks: [0; SIGHTS_KEPT],
                next: 0,
                count: 0,
            }
        }

        fn push(&mut self, tick: u32, sight: Option<Seen>) {
            self.sights[self.next] = sight;
            self.ticks[self.next] = tick;
            self.next = (self.next + 1) % SIGHTS_KEPT;
            self.count = (self.count + 1).min(SIGHTS_KEPT);
        }

        fn place(&self, ticks_ago: usize) -> usize {
            (self.next + SIGHTS_KEPT - 1 - ticks_ago) % SIGHTS_KEPT
        }

        fn observed(&self, ticks_ago: usize) -> Option<(u32, Seen)> {
            if ticks_ago >= self.count {
                return None;
            }
            let place = self.place(ticks_ago);
            self.sights[place].map(|sight| (self.ticks[place], sight))
        }

        fn on_tick(&self, tick: u32) -> Option<Seen> {
            (0..self.count)
                .map(|ticks_ago| self.place(ticks_ago))
                .find(|place| self.ticks[*place] == tick)
                .and_then(|place| self.sights[place])
        }
    }

    #[test]
    fn sights_kept_by_the_place_of_their_tick_read_back_what_every_tick_kept_does() {
        for first in [0, 7, 500, u32::MAX - 40] {
            let mut kept = DelayedBodies::default();
            let mut every = EveryTickKept::new();
            for tick in (0..200_u32).map(|step| first.wrapping_add(step)) {
                // Some ticks show nobody.
                let shown = (tick % 7 != 3).then(|| at(tick as i32)).flatten();
                kept.push(tick, shown);
                every.push(tick, shown);
                for ticks_ago in 0..SIGHTS_KEPT + 3 {
                    let found = kept
                        .observed(ticks_ago)
                        .map(|observed| (observed.tick, *observed.sight));
                    assert_eq!(found, every.observed(ticks_ago), "{ticks_ago} ago on tick {tick}");
                    assert_eq!(
                        kept.seen(ticks_ago).copied(),
                        every.observed(ticks_ago).map(|(_, sight)| sight)
                    );
                }
                for asked in (0..SIGHTS_KEPT as u32 + 4).map(|back| tick.wrapping_add(2).wrapping_sub(back)) {
                    assert_eq!(
                        kept.on_tick(asked).copied(),
                        every.on_tick(asked),
                        "tick {asked} on {tick}"
                    );
                }
            }
        }
    }

    /// A tick skipped is asserted where debug assertions are on; without them, what was kept
    /// is forgotten rather than read as of other ticks.
    #[test]
    #[cfg_attr(debug_assertions, should_panic(expected = "follows on"))]
    fn a_sight_that_does_not_follow_on_forgets_the_rest() {
        let mut sights = DelayedBodies::default();
        sights.push(5, at(5));
        sights.push(6, at(6));
        sights.push(9, at(9));
        assert!(sights.on_tick(6).is_none());
        assert_eq!(sights.on_tick(9).map(|sight| sight.body.spot.x), Some(9));
        assert!(sights.observed(1).is_none());
    }

    /// A hazard as only `name` tells it from others.
    fn hazard(name: u32) -> Hazard {
        Hazard {
            area: Area {
                left: name as i16,
                top: -(name as i16),
                right: name as i16 + 3,
                bottom: 0,
            },
            action: name as i32,
            identity: HazardIdentity::new(name),
            hits: !name.is_multiple_of(3),
            source: [HazardSource::Projectile, HazardSource::Helper, HazardSource::Player][name as usize % 3],
            ..NOTHING_HELD
        }
    }

    /// A list for `tick` with something in the places `held` says, any of them.
    fn list(tick: u32, held: u32) -> [Option<Hazard>; HAZARDS_SEEN] {
        std::array::from_fn(|place| (held & 1 << place != 0).then(|| hazard(tick * 8 + place as u32 + 1)))
    }

    #[test]
    fn hazards_kept_by_places_read_back_what_a_history_of_whole_lists_does() {
        let mut kept = DelayedHazards::default();
        let mut whole = EveryTickKept::new();
        // Lists of every shape, some empty, some full, some with gaps, which no sight makes
        // but nothing here relies on that.
        let mut shape = 0x2545_f491_u32;
        for tick in 1..400_u32 {
            shape = shape.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let held = match tick % 5 {
                0 => 0,
                1 => (1 << HAZARDS_SEEN) - 1,
                _ => shape >> 16,
            };
            let shown = list(tick, held);
            kept.push(tick, &shown);
            whole.push(tick, Some(shown));
            for ticks_ago in 0..SIGHTS_KEPT + 3 {
                let expected = whole.observed(ticks_ago);
                assert_eq!(kept.tick_of(ticks_ago), expected.map(|(tick, _)| tick));
                assert_eq!(
                    kept.seen(ticks_ago).map(|seen| seen.to_list()),
                    expected.map(|(_, list)| list)
                );
            }
            for asked in tick.saturating_sub(SIGHTS_KEPT as u32 + 2)..tick + 2 {
                let expected = whole.on_tick(asked);
                let found = kept.on_tick(asked);
                assert_eq!(found.map(|found| found.to_list()), expected, "tick {asked} on {tick}");
                let listed: Option<Vec<Hazard>> = found.map(|found| found.iter().copied().collect());
                assert_eq!(listed, expected.map(|list| list.iter().flatten().copied().collect()));
                assert_eq!(
                    found.map(|found| found.is_full()),
                    expected.map(|list| list.iter().all(Option::is_some))
                );
            }
        }
    }

    #[test]
    fn two_hazard_histories_are_the_same_when_what_they_hold_is() {
        let mut one = DelayedHazards::default();
        let mut other = DelayedHazards::default();
        // The same ticks, after one of them kept something in places the other never held.
        one.push(1, &list(1, 0b11_1111));
        other.push(1, &list(1, 0));
        assert_ne!(one, other);
        for tick in 2..=SIGHTS_KEPT as u32 + 1 {
            one.push(tick, &list(tick, 0b10_0101));
            other.push(tick, &list(tick, 0b10_0101));
        }
        assert_eq!(one, other, "what is left of the first tick is never read");
        other.push(SIGHTS_KEPT as u32 + 2, &list(0, 0));
        assert_ne!(one, other);
    }

    /// A tick skipped is asserted where debug assertions are on; without them, what was kept
    /// is forgotten rather than read as of other ticks.
    #[test]
    #[cfg_attr(debug_assertions, should_panic(expected = "follows on"))]
    fn a_hazard_list_that_does_not_follow_on_forgets_the_rest() {
        let mut kept = DelayedHazards::default();
        kept.push(5, &list(5, 1));
        kept.push(6, &list(6, 1));
        kept.push(9, &list(9, 1));
        assert!(kept.on_tick(6).is_none());
        assert_eq!(kept.on_tick(9).map(|found| found.to_list()), Some(list(9, 1)));
        assert_eq!(kept.tick_of(1), None);
    }
}
