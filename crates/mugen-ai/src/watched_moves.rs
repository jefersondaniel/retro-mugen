//! [`WatchedMoves`]: what a computer player saw an enemy's moves do, move by move.
//!
//! Each time an enemy is seen setting about an attack, or something of its is seen flying,
//! the sighting is followed until it is over, late as everything of the enemy is read, and
//! what it showed is kept under the move's name ([`MoveKey`]): how long the move took to show
//! what it hits with, where that reached, for how long, how long until its body was seen free
//! again, what it took off the computer's own player when it hit and when it was guarded, and
//! how it met that player. For what flies: where it came out, how fast and which way it went,
//! and how long it lasted.
//!
//! Each field is kept with the number of sightings that showed it ([`Evidence`]). A sighting
//! cut short shows what it showed up to there and no more: one whose enemy was hit, that
//! went into another move or that the round's end stopped teaches nothing of how long the
//! move takes to be over, and nothing of what it does after its attack while that wasn't
//! over. Damage is counted only where nothing else could have dealt it.
//!
//! A move that comes out two ways is kept as two variants of its name, each what some
//! sightings showed together and agreed on within the tolerances below: never the quickest
//! start of one sighting with the reach of another and the damage of a third. A variant
//! says how many sightings support it. There is room for [`MOVES_WATCHED`] variants in all;
//! when a new one needs room, the one seen longest ago goes, and the variants left of its
//! name say that more were seen than are kept.
//!
//! What a computer player takes an enemy's moves to be, under way or to come, is read from it
//! where enough sightings support that; it is folded, and written out for whoever measures.

use crate::NO_ACTION_SHOWN;

/// How many variants of moves are kept for one enemy. Sized into what the budget of a
/// computer player leaves after everything else it keeps and the room set aside for what is
/// to read this: a character's attacks, its specials and what it fires come to about as many
/// as a person uses in a match, with room for some to come out two ways.
pub const MOVES_WATCHED: usize = 16;
/// How many variants one move's name may have: a move that whiffs, hits or is guarded can show
/// three outcomes of its timing, and more than that is more than a match shows of one move.
pub const MOST_VARIANTS: usize = 3;

/// Two timings that differ by no more than this many ticks agree: the screen shows a move
/// tick by tick, and a tick either way is how far apart two sightings of one move begin to
/// be seen and to show their boxes.
pub const TICKS_AGREE: i16 = 2;
/// Two reaches that differ by no more than this many game units agree: about the width of a
/// hand, which is how much two pictures of one move are drawn apart in a stride.
pub const REACH_AGREES: i16 = 6;
/// Two damages that differ by no more than this many thousandths of a life bar agree: about
/// a pixel of a life bar, under which the screen shows no difference.
pub const DAMAGE_AGREES: i16 = 10;
/// Two damages also agree when they differ by no more than this part of the larger: a move that
/// hits several times takes a hit or two more or less from one use to the next, as where its
/// target stands lets them land, and is still the one move. A quarter is a hit in four.
pub const DAMAGE_AGREES_PART: i16 = 4;
/// Two speeds that differ by no more than this many sixteenths of a game unit a tick agree:
/// half a unit a tick, less than a shot is seen to change by on its way.
pub const SPEED_AGREES: i16 = 8;

/// What a watched move is: something an enemy's body does, or something of its that flies.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MoveSource {
    #[default]
    Body,
    Projectile,
    /// A helper of the enemy's, while it attacks.
    Helper,
}

/// The name a watched move is kept under, for one enemy: the state its body was seen in and
/// the action it displayed as it began, or for what flies the state of the move its maker was
/// seen in as it came out and the action it displays itself. [`MoveKey::NO_STATE`] for
/// something that flew with its maker in no move: its maker is known and the move isn't.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MoveKey {
    pub state: i32,
    pub action: i32,
    pub source: MoveSource,
}

impl Default for MoveKey {
    fn default() -> Self {
        Self {
            state: Self::NO_STATE,
            action: NO_ACTION_SHOWN,
            source: MoveSource::Body,
        }
    }
}

impl MoveKey {
    /// No state: a number no state has.
    pub const NO_STATE: i32 = i32::MIN;

    /// A move of an enemy's body.
    pub const fn of_body(state: i32, action: i32) -> Self {
        Self {
            state,
            action,
            source: MoveSource::Body,
        }
    }

    /// Something of the enemy's that flies, out of its maker's move in `state`, or in
    /// [`MoveKey::NO_STATE`] when that move isn't known.
    pub const fn of_flying(source: MoveSource, state: i32, action: i32) -> Self {
        Self { state, action, source }
    }

    pub fn fold(self, mut fold: impl FnMut(u32)) {
        fold(self.state as u32);
        fold(self.action as u32);
        fold(self.source as u32);
    }
}

/// One number a move was seen to show, with how many sightings showed it. The number is what
/// those sightings came to on average, and they agreed on it within its tolerance.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Evidence {
    pub value: i16,
    pub sightings: u8,
}

impl Evidence {
    /// Whether it was seen at all.
    pub const fn is_seen(self) -> bool {
        self.sightings > 0
    }

    /// Whether `seen` agrees with it within `tolerance`, or there is nothing to disagree with.
    fn agrees(self, seen: Option<i16>, tolerance: i16) -> bool {
        match seen {
            Some(seen) if self.is_seen() => (seen as i32 - self.value as i32).abs() <= tolerance as i32,
            _ => true,
        }
    }

    /// Whether `seen`, an amount taken, agrees with it: within [`DAMAGE_AGREES`], or within
    /// [`DAMAGE_AGREES_PART`] of the larger of the two.
    fn agrees_in_amount(self, seen: Option<i16>) -> bool {
        let larger = seen.map_or(0, |seen| seen.max(self.value).max(0));
        self.agrees(seen, DAMAGE_AGREES.max(larger / DAMAGE_AGREES_PART))
    }

    /// Takes in `seen`, when the sighting showed it.
    fn add(&mut self, seen: Option<i16>) {
        let Some(seen) = seen else {
            return;
        };
        let sightings = self.sightings as i32;
        self.value = ((self.value as i32 * sightings + seen as i32) / (sightings + 1)) as i16;
        self.sightings = self.sightings.saturating_add(1);
    }

    fn fold(self, mut fold: impl FnMut(u32)) {
        fold(self.value as u16 as u32 | (self.sightings as u32) << 16);
    }
}

/// Where something reached, relative to the body of the one it is of, as if that body faced
/// right: how far in front of it, and how far above and below where it stands (`y` grows
/// down). All three were seen in the same sightings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Reach {
    pub forward: i16,
    pub top: i16,
    pub bottom: i16,
    pub sightings: u8,
}

/// The same as a sighting showed it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReachSeen {
    pub forward: i16,
    pub top: i16,
    pub bottom: i16,
}

impl Reach {
    fn parts(self) -> [Evidence; 3] {
        let of = |value: i16| Evidence {
            value,
            sightings: self.sightings,
        };
        [of(self.forward), of(self.top), of(self.bottom)]
    }

    fn agrees(self, seen: Option<ReachSeen>) -> bool {
        let Some(seen) = seen else {
            return true;
        };
        let [forward, top, bottom] = self.parts();
        forward.agrees(Some(seen.forward), REACH_AGREES)
            && top.agrees(Some(seen.top), REACH_AGREES)
            && bottom.agrees(Some(seen.bottom), REACH_AGREES)
    }

    fn add(&mut self, seen: Option<ReachSeen>) {
        let Some(seen) = seen else {
            return;
        };
        let [mut forward, mut top, mut bottom] = self.parts();
        forward.add(Some(seen.forward));
        top.add(Some(seen.top));
        bottom.add(Some(seen.bottom));
        *self = Self {
            forward: forward.value,
            top: top.value,
            bottom: bottom.value,
            sightings: forward.sightings,
        };
    }

    fn fold(self, mut fold: impl FnMut(u32)) {
        fold(self.forward as u16 as u32 | (self.top as u16 as u32) << 16);
        fold(self.bottom as u16 as u32 | (self.sightings as u32) << 16);
    }
}

/// How fast something flew as it came out, in sixteenths of a game unit a tick: forward, as
/// its maker faced, and down.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Speed {
    pub forward: i16,
    pub down: i16,
    pub sightings: u8,
}

/// The same as a sighting showed it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SpeedSeen {
    pub forward: i16,
    pub down: i16,
}

impl Speed {
    fn parts(self) -> [Evidence; 2] {
        let of = |value: i16| Evidence {
            value,
            sightings: self.sightings,
        };
        [of(self.forward), of(self.down)]
    }

    fn agrees(self, seen: Option<SpeedSeen>) -> bool {
        let Some(seen) = seen else {
            return true;
        };
        let [forward, down] = self.parts();
        forward.agrees(Some(seen.forward), SPEED_AGREES) && down.agrees(Some(seen.down), SPEED_AGREES)
    }

    fn add(&mut self, seen: Option<SpeedSeen>) {
        let Some(seen) = seen else {
            return;
        };
        let [mut forward, mut down] = self.parts();
        forward.add(Some(seen.forward));
        down.add(Some(seen.down));
        *self = Self {
            forward: forward.value,
            down: down.value,
            sightings: forward.sightings,
        };
    }

    fn fold(self, mut fold: impl FnMut(u32)) {
        fold(self.forward as u16 as u32 | (self.down as u16 as u32) << 16);
        fold(self.sightings as u32);
    }
}

/// How a move was seen to meet the computer's own player: each a thing seen at least once.
/// Guarded standing or crouching says that guard stopped it. Taken through a guard says less:
/// its player was in a state of guarding on the tick before, which it still is on the tick it
/// lets go of the guard. Taken while not guarding says nothing of guards.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Met {
    bits: u8,
}

impl Met {
    pub const GUARDED_STANDING: Self = Self { bits: 1 };
    pub const GUARDED_CROUCHING: Self = Self { bits: 1 << 1 };
    pub const GUARDED_IN_THE_AIR: Self = Self { bits: 1 << 2 };
    pub const HIT_STANDING: Self = Self { bits: 1 << 3 };
    pub const HIT_CROUCHING: Self = Self { bits: 1 << 4 };
    pub const HIT_IN_THE_AIR: Self = Self { bits: 1 << 5 };
    /// It hit while its player was in a state of guarding standing, or crouching, on the tick
    /// before: a guard held, or one being let go of.
    pub const THROUGH_A_STANDING_GUARD: Self = Self { bits: 1 << 6 };
    pub const THROUGH_A_CROUCHING_GUARD: Self = Self { bits: 1 << 7 };
    pub const NOTHING: Self = Self { bits: 0 };

    pub const fn with(self, other: Self) -> Self {
        Self {
            bits: self.bits | other.bits,
        }
    }

    pub const fn has(self, other: Self) -> bool {
        self.bits & other.bits == other.bits && other.bits != 0
    }

    pub const fn bits(self) -> u8 {
        self.bits
    }

    /// Whether it was seen hitting at all, standing, crouching or in the air: whether or not
    /// what it took was seen.
    pub const fn hit_at_all(self) -> bool {
        self.bits & (Self::HIT_STANDING.bits | Self::HIT_CROUCHING.bits | Self::HIT_IN_THE_AIR.bits) != 0
    }
}

/// What one sighting showed, once it is over: a field it didn't show is `None`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sighting {
    pub key: MoveKey,
    /// The action its body went on to display without leaving the state it began in, which
    /// refines its variant: [`NO_ACTION_SHOWN`] where it showed no other.
    pub then_action: i32,
    pub in_the_air: bool,
    /// The last tick it was seen on.
    pub seen_at: u32,
    /// Ticks from the first tick it was seen on to the first that showed what it hits with.
    /// For something fired, from the first tick of the move it came out of to its own first.
    pub startup: Option<i16>,
    pub reach: Option<ReachSeen>,
    /// Ticks from the first that showed what it hits with to the last, both counted.
    pub active: Option<i16>,
    /// Ticks from the first tick it was seen on until its body was seen free again; for what
    /// flies, until it was seen no more, the ticks a pause froze the fight on left out.
    pub length: Option<i16>,
    /// What flies was seen no more where something else may have ended it: its length says
    /// it lasted at least that long, not that it ends there by itself.
    pub length_ended_otherwise: bool,
    /// What it took off the computer's player, in thousandths of a life bar, where it hit,
    /// nothing else could have dealt it and the bar was seen to lose it; and where it was
    /// guarded.
    pub damage_on_hit: Option<i16>,
    pub damage_guarded: Option<i16>,
    pub speed: Option<SpeedSeen>,
    pub met: Met,
}

/// One variant of a watched move: what the sightings that support it showed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WatchedMove {
    pub key: MoveKey,
    /// What refines it within its key ([`Sighting::then_action`]).
    pub then_action: i32,
    /// The last tick a sighting of it was seen on.
    pub last_seen: u32,
    pub startup: Evidence,
    pub reach: Reach,
    pub active: Evidence,
    /// How long until its body was seen free, counted only from sightings that went from
    /// their first tick to that without being cut short: what timing it is complete in.
    pub length: Evidence,
    pub damage_on_hit: Evidence,
    pub damage_guarded: Evidence,
    pub speed: Speed,
    pub met: Met,
    /// The sightings that agreed with it within the tolerances.
    pub supporting: u8,
    pub in_the_air: bool,
    /// More variants of its key were seen than are kept: some were let go for room, or agreed
    /// with none kept when the key had all it may have. What it shows is less sure for that.
    pub more_variants_seen: bool,
    /// Of the sightings that showed its length, those of something that flies seen no more
    /// where something else may have ended it ([`Sighting::length_ended_otherwise`]).
    pub lengths_ended_otherwise: u8,
}

impl WatchedMove {
    /// Sightings that showed its timing whole, from their first tick to its body seen free.
    pub const fn timing_sightings(&self) -> u8 {
        self.length.sightings
    }

    /// Sightings in which it hit, nothing else could have dealt what was taken, and what it
    /// took was seen: a hit whose amount wasn't seen is in [`WatchedMove::met`] alone.
    pub const fn hit_sightings(&self) -> u8 {
        self.damage_on_hit.sightings
    }

    /// Sightings in which it was guarded, and nothing else could have dealt what was taken.
    pub const fn guarded_sightings(&self) -> u8 {
        self.damage_guarded.sightings
    }

    /// The variant one sighting begins.
    fn of(sighting: &Sighting) -> Self {
        let mut variant = Self {
            key: sighting.key,
            then_action: NO_ACTION_SHOWN,
            in_the_air: sighting.in_the_air,
            ..Self::default()
        };
        variant.take_in(sighting);
        variant
    }

    /// Whether `sighting` agrees with it on everything both have.
    fn agrees(&self, sighting: &Sighting) -> bool {
        let refined_alike = self.then_action == NO_ACTION_SHOWN
            || sighting.then_action == NO_ACTION_SHOWN
            || self.then_action == sighting.then_action;
        self.key == sighting.key
            && refined_alike
            && self.startup.agrees(sighting.startup, TICKS_AGREE)
            && self.reach.agrees(sighting.reach)
            && self.active.agrees(sighting.active, TICKS_AGREE)
            && self.length.agrees(sighting.length, TICKS_AGREE)
            && self.damage_on_hit.agrees_in_amount(sighting.damage_on_hit)
            && self.damage_guarded.agrees_in_amount(sighting.damage_guarded)
            && self.speed.agrees(sighting.speed)
    }

    fn take_in(&mut self, sighting: &Sighting) {
        if self.then_action == NO_ACTION_SHOWN {
            self.then_action = sighting.then_action;
        }
        self.last_seen = sighting.seen_at;
        self.startup.add(sighting.startup);
        self.reach.add(sighting.reach);
        self.active.add(sighting.active);
        self.length.add(sighting.length);
        if sighting.length.is_some() && sighting.length_ended_otherwise {
            self.lengths_ended_otherwise = self.lengths_ended_otherwise.saturating_add(1);
        }
        self.damage_on_hit.add(sighting.damage_on_hit);
        self.damage_guarded.add(sighting.damage_guarded);
        self.speed.add(sighting.speed);
        self.met = self.met.with(sighting.met);
        self.supporting = self.supporting.saturating_add(1);
    }

    fn fold(&self, mut fold: impl FnMut(u32)) {
        self.key.fold(&mut fold);
        fold(self.then_action as u32);
        fold(self.last_seen);
        for evidence in [
            self.startup,
            self.active,
            self.length,
            self.damage_on_hit,
            self.damage_guarded,
        ] {
            evidence.fold(&mut fold);
        }
        self.reach.fold(&mut fold);
        self.speed.fold(&mut fold);
        fold(
            self.met.bits() as u32
                | (self.supporting as u32) << 8
                | (self.in_the_air as u32) << 16
                | (self.more_variants_seen as u32) << 17
                | (self.lengths_ended_otherwise as u32) << 24,
        );
    }
}

/// The variants of moves watched of one enemy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WatchedMoves {
    moves: [WatchedMove; MOVES_WATCHED],
    /// How many of `moves` are kept, from the first.
    kept: u8,
    /// Variants let go to make room for another.
    pub evictions: u16,
    /// Sightings that agreed with no variant of their key when the key had all it may have,
    /// and had none supported by one sighting only to take the place of.
    pub sightings_unkept: u16,
    /// Every sighting taken in.
    pub sightings: u32,
}

impl Default for WatchedMoves {
    fn default() -> Self {
        Self {
            moves: [WatchedMove::default(); MOVES_WATCHED],
            kept: 0,
            evictions: 0,
            sightings_unkept: 0,
            sightings: 0,
        }
    }
}

impl WatchedMoves {
    /// Every variant kept.
    pub fn kept(&self) -> &[WatchedMove] {
        &self.moves[..self.kept as usize]
    }

    /// The variants kept of `key`.
    pub fn variants_of(&self, key: MoveKey) -> impl Iterator<Item = &WatchedMove> {
        self.kept().iter().filter(move |watched| watched.key == key)
    }

    /// What was watched of `key`: the variant the most sightings support, the first kept of
    /// those as many support. `None`: not measured.
    pub fn profile_of(&self, key: MoveKey) -> Option<&WatchedMove> {
        self.variants_of(key).reduce(|best, other| {
            if other.supporting > best.supporting {
                other
            } else {
                best
            }
        })
    }

    /// How many ticks what flies under `key` was watched to last, from the tick it was first
    /// seen to the last, the fight not frozen: where every variant kept of it that showed it
    /// ending by itself agrees on that, at least `needed` sightings showed it so in all, none
    /// seen ending otherwise was out longer, and none of it was let go for room. The longest
    /// they show. `None` otherwise: something that lasts longer or shorter from one time to the
    /// next ends by where it gets, a wall or the screen's edge, and not by how long it has been
    /// out; one seen no more where something else may have ended it says only that it lasts at
    /// least as long as it was seen.
    pub fn lasts(&self, key: MoveKey, needed: u8) -> Option<i16> {
        let (mut shortest, mut longest, mut sightings) = (i16::MAX, i16::MIN, 0u32);
        let mut outlasted = i16::MIN;
        for variant in self.variants_of(key) {
            if variant.more_variants_seen {
                return None;
            }
            if !variant.length.is_seen() {
                continue;
            }
            let by_itself = variant.length.sightings.saturating_sub(variant.lengths_ended_otherwise);
            if by_itself == 0 {
                outlasted = outlasted.max(variant.length.value);
                continue;
            }
            shortest = shortest.min(variant.length.value);
            longest = longest.max(variant.length.value);
            sightings += by_itself as u32;
        }
        let agreed = sightings > 0
            && longest as i32 - shortest as i32 <= TICKS_AGREE as i32
            && outlasted as i32 <= longest as i32 + TICKS_AGREE as i32;
        (agreed && sightings >= needed as u32).then_some(longest)
    }

    /// Takes in what `sighting` showed: into the variant of its key it agrees with, the one
    /// the most sightings support of those, or as a new variant.
    pub fn record(&mut self, sighting: &Sighting) {
        self.sightings = self.sightings.saturating_add(1);
        let agreeing = (0..self.kept as usize)
            .filter(|place| self.moves[*place].agrees(sighting))
            .reduce(|best, other| {
                if self.moves[other].supporting > self.moves[best].supporting {
                    other
                } else {
                    best
                }
            });
        if let Some(place) = agreeing {
            self.moves[place].take_in(sighting);
            return;
        }
        let key = sighting.key;
        let variants = self.variants_of(key).count();
        let more_seen = self.variants_of(key).any(|watched| watched.more_variants_seen);
        let place = if variants < MOST_VARIANTS {
            self.room()
        } else {
            // The key has all its variants: a new outcome takes the place of one that only one
            // sighting supports, the one seen longest ago, or is let go. Either way the key now
            // has more variants than it keeps.
            self.mark_more_seen(key);
            let single = (0..self.kept as usize)
                .filter(|place| self.moves[*place].key == key && self.moves[*place].supporting <= 1)
                .min_by_key(|place| (self.moves[*place].last_seen, *place));
            if single.is_none() {
                self.sightings_unkept = self.sightings_unkept.saturating_add(1);
            }
            single
        };
        let Some(place) = place else {
            return;
        };
        self.moves[place] = WatchedMove {
            more_variants_seen: more_seen || variants >= MOST_VARIANTS,
            ..WatchedMove::of(sighting)
        };
    }

    /// A place for a new variant: a free one, or the one seen longest ago, which is let go. Of
    /// those seen as long ago, the one with fewer sightings of its whole timing goes, then the
    /// one fewer support, then the one kept first.
    fn room(&mut self) -> Option<usize> {
        if (self.kept as usize) < MOVES_WATCHED {
            self.kept += 1;
            return Some(self.kept as usize - 1);
        }
        let place = (0..MOVES_WATCHED).min_by_key(|place| {
            let watched = &self.moves[*place];
            (
                watched.last_seen,
                watched.timing_sightings(),
                watched.supporting,
                *place,
            )
        })?;
        let key = self.moves[place].key;
        self.moves[place].key = MoveKey::default();
        self.mark_more_seen(key);
        self.evictions = self.evictions.saturating_add(1);
        Some(place)
    }

    /// Marks every variant kept of `key` as one of a key with more variants seen than kept.
    fn mark_more_seen(&mut self, key: MoveKey) {
        let kept = self.kept as usize;
        for watched in self.moves[..kept].iter_mut().filter(|watched| watched.key == key) {
            watched.more_variants_seen = true;
        }
    }

    /// Folds what it holds into numbers, for telling two computer players apart.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.kept as u32 | (self.evictions as u32) << 16);
        fold(self.sightings_unkept as u32);
        fold(self.sightings);
        for watched in self.kept() {
            watched.fold(&mut fold);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sighting(state: i32, startup: i16, damage: Option<i16>, seen_at: u32) -> Sighting {
        Sighting {
            key: MoveKey::of_body(state, state),
            then_action: NO_ACTION_SHOWN,
            seen_at,
            startup: Some(startup),
            reach: Some(ReachSeen {
                forward: 60,
                top: -70,
                bottom: -40,
            }),
            active: Some(3),
            length: Some(startup + 20),
            damage_on_hit: damage,
            ..Sighting::default()
        }
    }

    #[test]
    fn two_outcomes_of_one_key_are_two_variants_and_neither_is_a_mix() {
        let mut watched = WatchedMoves::default();
        // Quick and weak, three times; slow and strong, twice.
        for tick in 0..3 {
            watched.record(&sighting(200, 4, Some(40), tick));
        }
        for tick in 3..5 {
            watched.record(&sighting(200, 12, Some(120), tick));
        }
        let key = MoveKey::of_body(200, 200);
        let variants: Vec<_> = watched.variants_of(key).collect();
        assert_eq!(variants.len(), 2);
        let quick = variants
            .iter()
            .find(|variant| variant.startup.value == 4)
            .expect("quick");
        let slow = variants
            .iter()
            .find(|variant| variant.startup.value == 12)
            .expect("slow");
        assert_eq!((quick.damage_on_hit.value, quick.supporting), (40, 3));
        assert_eq!((slow.damage_on_hit.value, slow.supporting), (120, 2));
        assert_eq!(watched.profile_of(key).map(|best| best.startup.value), Some(4));
        assert!(watched.profile_of(MoveKey::of_body(210, 210)).is_none(), "not measured");
    }

    #[test]
    fn uses_of_a_move_that_hits_several_times_agree_on_what_they_take_within_a_part_of_it() {
        let mut watched = WatchedMoves::default();
        // Seven hits of five, then eight, then six: one move.
        for (tick, taken) in [35, 40, 30].into_iter().enumerate() {
            watched.record(&sighting(300, 10, Some(taken), tick as u32));
        }
        let key = MoveKey::of_body(300, 300);
        assert_eq!(watched.variants_of(key).count(), 1);
        assert_eq!(watched.profile_of(key).map(|variant| variant.hit_sightings()), Some(3));
        // Small amounts still agree only within the absolute tolerance.
        watched.record(&sighting(310, 10, Some(10), 3));
        watched.record(&sighting(310, 10, Some(22), 4));
        assert_eq!(watched.variants_of(MoveKey::of_body(310, 310)).count(), 2);
    }

    #[test]
    fn a_sighting_that_showed_less_supports_the_variant_it_agrees_with() {
        let mut watched = WatchedMoves::default();
        watched.record(&sighting(200, 4, Some(40), 0));
        // Interrupted after it showed its start: nothing else of it.
        watched.record(&Sighting {
            key: MoveKey::of_body(200, 200),
            then_action: NO_ACTION_SHOWN,
            startup: Some(5),
            seen_at: 1,
            ..Sighting::default()
        });
        let variant = watched.profile_of(MoveKey::of_body(200, 200)).expect("watched");
        assert_eq!(watched.kept().len(), 1);
        assert_eq!(variant.supporting, 2);
        assert_eq!(variant.startup.sightings, 2);
        assert_eq!(variant.timing_sightings(), 1, "the second showed no whole timing");
        assert_eq!(variant.hit_sightings(), 1);
    }

    #[test]
    fn a_full_table_lets_the_one_seen_longest_ago_go_and_marks_what_is_left_of_its_key() {
        let mut watched = WatchedMoves::default();
        // Two variants of one move seen first and long ago, then a move each tick after.
        watched.record(&sighting(100, 4, Some(40), 0));
        watched.record(&sighting(100, 14, Some(140), 1));
        for state in 0..MOVES_WATCHED as i32 - 2 {
            watched.record(&sighting(1000 + state, 4, None, 10 + state as u32));
        }
        assert_eq!(watched.kept().len(), MOVES_WATCHED);
        watched.record(&sighting(5000, 4, None, 100));
        assert_eq!(watched.evictions, 1);
        let left: Vec<_> = watched.variants_of(MoveKey::of_body(100, 100)).collect();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].startup.value, 14, "the one seen first went");
        assert!(left[0].more_variants_seen);
        assert!(watched.profile_of(MoveKey::of_body(5000, 5000)).is_some());
    }

    #[test]
    fn a_key_with_all_its_variants_takes_no_more_without_saying_so() {
        let mut watched = WatchedMoves::default();
        for (tick, startup) in [4, 10, 16].into_iter().enumerate() {
            watched.record(&sighting(200, startup, None, tick as u32));
            watched.record(&sighting(200, startup, None, tick as u32));
        }
        watched.record(&sighting(200, 22, None, 9));
        let key = MoveKey::of_body(200, 200);
        assert_eq!(watched.variants_of(key).count(), MOST_VARIANTS);
        assert!(watched.variants_of(key).all(|variant| variant.more_variants_seen));
        assert_eq!(watched.sightings_unkept, 1);
    }

    /// Something that flew under `key`, out for `length` ticks, seen last on `seen_at`, coming
    /// out just in front of its maker.
    fn flown(key: MoveKey, length: i16, seen_at: u32) -> Sighting {
        Sighting {
            key,
            then_action: NO_ACTION_SHOWN,
            seen_at,
            reach: Some(ReachSeen {
                forward: 20,
                top: -60,
                bottom: -20,
            }),
            length: Some(length),
            ..Sighting::default()
        }
    }

    #[test]
    fn what_flies_lasts_as_long_as_every_time_it_was_watched_agrees_on() {
        let alike = MoveKey::of_flying(MoveSource::Helper, MoveKey::NO_STATE, 6000);
        let unlike = MoveKey::of_flying(MoveSource::Projectile, MoveKey::NO_STATE, 1000);
        let mut watched = WatchedMoves::default();
        watched.record(&flown(alike, 20, 1));
        assert_eq!(watched.lasts(alike, 2), None, "one sighting of two needed");
        // Seen coming out further on, as long.
        watched.record(&Sighting {
            reach: Some(ReachSeen {
                forward: 80,
                top: -60,
                bottom: -20,
            }),
            ..flown(alike, 20, 2)
        });
        assert_eq!(watched.variants_of(alike).count(), 2);
        assert_eq!(watched.lasts(alike, 2), Some(20), "two variants that agree on it");
        // Out for as long as it took to get to the screen's edge, from wherever it was fired.
        watched.record(&flown(unlike, 20, 3));
        watched.record(&flown(unlike, 20, 4));
        watched.record(&flown(unlike, 45, 5));
        assert_eq!(watched.lasts(unlike, 2), None);
    }

    /// What was seen no more where something else may have ended it says how long it lasted at
    /// least, never that it ends there: however often the same, it is no lasting, and once one
    /// was out longer than those that ended by themselves, they say nothing either.
    #[test]
    fn what_may_have_been_ended_otherwise_says_only_how_long_it_lasted_at_least() {
        let key = MoveKey::of_flying(MoveSource::Projectile, MoveKey::NO_STATE, 1000);
        let ended_otherwise = |length: i16, seen_at: u32| Sighting {
            length_ended_otherwise: true,
            ..flown(key, length, seen_at)
        };
        let mut watched = WatchedMoves::default();
        for tick in 0..4 {
            watched.record(&ended_otherwise(30, tick));
        }
        assert_eq!(watched.lasts(key, 2), None, "all at an edge, at the same age");
        watched.record(&flown(key, 30, 5));
        watched.record(&flown(key, 30, 6));
        assert_eq!(watched.lasts(key, 2), Some(30), "and two by themselves, as long");
        watched.record(&ended_otherwise(12, 7));
        assert_eq!(watched.lasts(key, 2), Some(30), "one met something sooner");
        watched.record(&ended_otherwise(45, 8));
        assert_eq!(watched.lasts(key, 2), None, "one was out longer than they last");
    }
}
