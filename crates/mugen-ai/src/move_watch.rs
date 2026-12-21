//! [`MoveWatching`]: following each enemy's moves as they are seen, into what is kept of
//! them ([`WatchedMoves`]) and into the ring of what each enemy committed to
//! ([`CommitmentsSeen`]).
//!
//! It reads every enemy as late as the computer's level reads, on every tick, the same tick
//! for all of them: an enemy's body and what else of its side could hit on the tick seen, held
//! against what the computer's own player was on that same tick ([`OwnTicks`]). Its own
//! player as it is now says nothing of that tick.
//!
//! An attack is begun where a body is seen to go into one, on the ground or in the air: out
//! of no attack, into the same state again, or into another state its character's catalog
//! lists as a move's while it attacks. Going into a state no move begins in while it attacks
//! is the same move going on, and displaying another action without leaving its first state
//! refines the move and begins nothing. A move is over when its body is seen where it can
//! act: in a state of the common state file it acts from, or setting about a jump, a guard or
//! another commitment; out of its attack and in a state of its own that is neither, it is
//! still in the move. Something that flies or a helper that attacks begins
//! nothing of its own while its maker's body is in an attack: it is part of that attack.
//!
//! Damage that reached the computer's player is the move's only where nothing else could
//! have dealt it: no other enemy's attack and nothing else that hits was around its player
//! on that tick or the one before, and the computer was shown everything else that could
//! hit on both. What flies is credited with damage under its own name and never the move of
//! its maker's that it came out of, and only where it was seen threatening around the
//! computer's player then: a shot seen ending harmlessly is over, and is credited with
//! nothing after.
//!
//! What a hit takes is seen coming off the bar on the tick after the one it lands on, as its
//! target's being hit goes on: that is the amount it took. A hit that took nothing then (one
//! whose damage comes later, or never) is a sighting of the hit and of how it met the
//! computer's player, and of no amount: a move is never taken to take nothing because what it
//! took wasn't seen.
//!
//! What a use of a move takes is what all its hits took over that use. A use its enemy was hit
//! or held out of, or that was guarded part of the way and hit the rest, didn't show what a
//! whole use takes, hit or guarded: it is a sighting of no amount.
//!
//! How long something that flies lasts is counted in the ticks the fight wasn't frozen on, as
//! the screen showed a pause, and is known only of one that ended by itself as far as the
//! watcher can tell ([`ended_by_itself`]). Seen no more, it may have met someone, been put out,
//! or gone past where the screen or the stage removes it; each is ruled out where the screen
//! shows it, and where it can't be, how long it was out says only how long it lasts at least.

use mugen_characters::MoveCatalog;
use mugen_expressions::{MoveType, StateType};

use crate::commitment::{attack_in, is_guarding};
use crate::commitments_seen::CommittedMove;
use crate::delayed_sights::{DelayedBodies, DelayedHazards, HazardsKept};
use crate::enemy_record::EnemyRecord;
use crate::own_ticks::{OwnTick, OwnTicks};
use crate::watched_moves::{Met, MoveKey, MoveSource, ReachSeen, Sighting, SpeedSeen, WatchedMoves};
use crate::{
    Area, BodySight, Commitment, EnemyBody, EnemyIdentity, Hazard, HazardIdentity, HazardSource, Sight, ENEMIES_SEEN,
};
use crate::{HAZARDS_SEEN, NO_ACTION_SHOWN, SIGHTS_KEPT};

/// How far around its own player's body something is taken to reach it, in game units: a hit
/// lands where the boxes of the tick touch, and the boxes of the tick read and the one before
/// are what is held against it.
const REACH_MARGIN: i16 = 8;
/// How many things that fly are followed at once: as many as the computer is shown.
const FLYING_FOLLOWED: usize = HAZARDS_SEEN;
/// The states of the common state file a body can act from, as 1.1 documents them: standing,
/// crouching and walking. A move is over when its body is seen in one of these.
const STATES_FREE_TO_ACT: [i32; 3] = [0, 11, 20];
/// The states the common state file begins a jump in, on the ground and in the air: a body
/// seen going into one has set about something of its own.
const JUMP_STARTS: [i32; 2] = [40, 45];
/// For how many ticks at the most a move is followed: longer than a match shows any move
/// lasting. A body that long in states of its own that are neither an attack nor one it acts
/// from is in a stance or a mode of its own, and how long its move lasts isn't seen.
const LONGEST_FOLLOWED: u32 = 240;

/// Something that could have dealt a hit to the computer's player on a tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Source {
    /// The body of the enemy whose record is at a place.
    Body(usize),
    /// Something that hits, by its name: [`HazardIdentity::NONE`] for one that had no name.
    Hazard(HazardIdentity),
}

/// What reached the computer's player on a tick read, and what could have dealt it.
#[derive(Clone, Copy, Debug, Default)]
struct Strike {
    /// What it took off, read on the tick after it landed: `None` where that showed nothing a
    /// hit taken could be told by.
    damage: Option<i16>,
    guarded: bool,
    met: Met,
    /// What could have dealt it: the first two found, and how many there were.
    sources: [Option<Source>; 2],
    count: u8,
    /// Something not shown could have dealt it too: what else could hit was more than the
    /// computer is shown on the tick, or the one before.
    beyond_what_was_shown: bool,
}

impl Strike {
    fn could_be(&mut self, source: Source) {
        let named = !matches!(source, Source::Hazard(identity) if !identity.is_known());
        if named && self.sources.iter().flatten().any(|kept| *kept == source) {
            return;
        }
        if let Some(free) = self.sources.iter_mut().find(|kept| kept.is_none()) {
            *free = Some(source);
        }
        self.count = self.count.saturating_add(1);
    }

    /// What alone could have dealt it.
    fn only_source(&self) -> Option<Source> {
        (self.count == 1 && !self.beyond_what_was_shown)
            .then_some(self.sources[0])
            .flatten()
    }

    /// Whether `source` is among what could have dealt it.
    fn could_be_of(&self, source: Source) -> bool {
        self.sources.iter().flatten().any(|kept| *kept == source)
    }
}

/// How what was being followed ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ending {
    /// Seen free, or seen no more for what flies: it showed all it had.
    Whole,
    /// Its enemy was hit or held, it went into another move, its enemy was seen no more, or
    /// the round's fighting stopped: it showed what it showed up to there.
    CutShort,
}

/// One enemy's move, followed from the tick it was seen to begin.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BodySighting {
    under_way: bool,
    key: MoveKey,
    then_action: i32,
    /// The action it displayed last while in the state it began in, and whether it is still
    /// in that state.
    action_now: i32,
    in_its_first_state: bool,
    began: u32,
    in_the_air: bool,
    /// Its body has left the attack and wasn't seen where it can act yet: still the move.
    recovering: bool,
    /// The first and last ticks that showed what it hits with, and whether the last tick it
    /// was seen on did. 0 for no tick yet.
    area_first: u32,
    area_last: u32,
    area_on_the_last_tick: bool,
    reach: ReachSeen,
    damage_on_hit: i16,
    damage_guarded: i16,
    hit: bool,
    guarded: bool,
    /// A hit reached the computer's player while it was under way and something else could
    /// have dealt it too, or what it took wasn't seen: what it took isn't known.
    damage_unknown: bool,
    met: Met,
    /// How many commitments its enemy's ring had put in once it had put this one in.
    committed_as: u32,
}

impl BodySighting {
    /// The name of the move being followed, while one is.
    pub fn move_under_way(&self) -> Option<MoveKey> {
        self.under_way.then_some(self.key)
    }

    fn begin(&mut self, tick: u32, now: &EnemyBody, committed_as: u32) {
        *self = Self {
            under_way: true,
            key: MoveKey::of_body(now.body.state, now.action),
            then_action: NO_ACTION_SHOWN,
            action_now: now.action,
            in_its_first_state: true,
            began: tick,
            in_the_air: now.body.state_type == StateType::Air,
            committed_as,
            ..Self::default()
        };
        self.go_on(tick, now);
    }

    /// One more tick of it, `now` being its body then.
    fn go_on(&mut self, tick: u32, now: &EnemyBody) {
        if self.in_its_first_state {
            if now.body.state != self.key.state {
                self.in_its_first_state = false;
            } else if now.action != self.action_now {
                if self.then_action == NO_ACTION_SHOWN {
                    self.then_action = now.action;
                }
                self.action_now = now.action;
            }
        }
        let area = now.attack_area;
        self.area_on_the_last_tick = area.is_shown();
        if !area.is_shown() {
            return;
        }
        if self.area_first == 0 {
            self.area_first = tick;
        }
        self.area_last = tick;
        let seen = reach_of(area, now.body.spot.x, now.body.spot.y, now.body.facing_left);
        self.reach = if self.area_first == tick {
            seen
        } else {
            ReachSeen {
                forward: self.reach.forward.max(seen.forward),
                top: self.reach.top.min(seen.top),
                bottom: self.reach.bottom.max(seen.bottom),
            }
        };
    }

    fn struck(&mut self, strike: &Strike, only: bool) {
        if !only {
            self.damage_unknown = true;
            return;
        }
        // A hit whose amount wasn't seen still happened, and met the player as it did.
        let damage = strike.damage.unwrap_or_default();
        self.damage_unknown |= strike.damage.is_none();
        if strike.guarded {
            self.guarded = true;
            self.damage_guarded = self.damage_guarded.saturating_add(damage);
        } else {
            self.hit = true;
            self.damage_on_hit = self.damage_on_hit.saturating_add(damage);
        }
        self.met = self.met.with(strike.met);
    }

    /// What it showed, ended as `ending` says on `tick`.
    fn sighting(&self, tick: u32, ending: Ending) -> Sighting {
        let whole = ending == Ending::Whole;
        let area_seen = self.area_first != 0;
        // What it hits with was out and was put away before it ended: that much is over.
        let attack_over = area_seen && (whole || !self.area_on_the_last_tick);
        let damage_known = attack_over && !self.damage_unknown;
        let ticks = |from: u32, to: u32| to.saturating_sub(from).min(i16::MAX as u32) as i16;
        Sighting {
            key: self.key,
            then_action: self.then_action,
            in_the_air: self.in_the_air,
            seen_at: tick,
            startup: area_seen.then(|| ticks(self.began, self.area_first)),
            reach: attack_over.then_some(self.reach),
            active: attack_over.then(|| ticks(self.area_first, self.area_last) + 1),
            // How long a move begun in the air lasts is how high it was begun: no length of
            // its own, and none is kept.
            length: (whole && !self.in_the_air).then(|| ticks(self.began, tick)),
            length_ended_otherwise: false,
            damage_on_hit: (damage_known && self.hit && !self.guarded).then_some(self.damage_on_hit),
            damage_guarded: (damage_known && self.guarded && !self.hit).then_some(self.damage_guarded),
            speed: None,
            met: self.met,
        }
    }

    fn end(&mut self, tick: u32, ending: Ending, watched: &mut WatchedMoves) {
        if !self.under_way {
            return;
        }
        watched.record(&self.sighting(tick, ending));
        self.under_way = false;
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.under_way as u32);
        if !self.under_way {
            return;
        }
        self.key.fold(&mut fold);
        fold(self.then_action as u32);
        fold(self.action_now as u32);
        fold(self.began);
        fold(self.area_first);
        fold(self.area_last);
        fold(self.reach.forward as u16 as u32 | (self.reach.top as u16 as u32) << 16);
        fold(self.reach.bottom as u16 as u32 | (self.met.bits() as u32) << 16);
        fold(self.damage_on_hit as u16 as u32 | (self.damage_guarded as u16 as u32) << 16);
        fold(
            self.in_its_first_state as u32
                | (self.in_the_air as u32) << 1
                | (self.area_on_the_last_tick as u32) << 2
                | (self.hit as u32) << 3
                | (self.guarded as u32) << 4
                | (self.damage_unknown as u32) << 5
                | (self.recovering as u32) << 6,
        );
        fold(self.committed_as);
    }
}

/// Where `area` reaches from a body at `x`, `y`, as if the body faced right.
fn reach_of(area: Area, x: i32, y: i32, facing_left: bool) -> ReachSeen {
    let narrow = |value: i32| value.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    let forward = if facing_left {
        x - area.left as i32
    } else {
        area.right as i32 - x
    };
    ReachSeen {
        forward: narrow(forward),
        top: narrow(area.top as i32 - y),
        bottom: narrow(area.bottom as i32 - y),
    }
}

/// What the screen shows around the fight on a tick, which says whether something seen no
/// more could have been ended by more than its own time: where the screen's edges and the
/// stage's walls are, and whether its own player has a partner in the fight, whom it may have
/// met out of sight of anything the computer is shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Surroundings {
    /// Where the screen's edges are on the stage, and the stage's walls: nowhere, when the
    /// left isn't left of the right.
    pub screen_left: i32,
    pub screen_right: i32,
    pub stage_left: i32,
    pub stage_right: i32,
    pub partnered: bool,
}

impl Surroundings {
    /// What `sight` shows around the fight.
    pub fn of(sight: &Sight) -> Self {
        Self {
            screen_left: sight.screen_left,
            screen_right: sight.screen_right,
            stage_left: sight.stage_left,
            stage_right: sight.stage_right,
            partnered: sight.partner_life.is_some(),
        }
    }
}

/// Something of an enemy's that flies, as its watching follows it: the name it is watched
/// under, and for how many ticks it had been seen, from the first tick to the last read, less
/// those a pause froze the fight on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FlyingFollowed {
    pub key: MoveKey,
    pub seen_for: u32,
}

/// Something of an enemy's that flies, followed from the tick it was first seen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct FlyingSighting {
    identity: HazardIdentity,
    maker: EnemyIdentity,
    key: MoveKey,
    began: u32,
    last: u32,
    /// How many of the ticks it was seen on after the first the screen showed a pause freezing
    /// the fight on: those don't count toward how long it has lasted.
    frozen: u16,
    /// Ticks from the first tick of the move it came out of; `None` for one of no move seen.
    startup: Option<i16>,
    reach: ReachSeen,
    speed: SpeedSeen,
    damage_on_hit: i16,
    damage_guarded: i16,
    hit: bool,
    guarded: bool,
    damage_unknown: bool,
    met: Met,
}

impl FlyingSighting {
    fn is_followed(&self) -> bool {
        self.identity.is_known()
    }

    fn struck(&mut self, strike: &Strike, only: bool) {
        if !only {
            self.damage_unknown = true;
            return;
        }
        // A hit whose amount wasn't seen still happened, and met the player as it did.
        let damage = strike.damage.unwrap_or_default();
        self.damage_unknown |= strike.damage.is_none();
        if strike.guarded {
            self.guarded = true;
            self.damage_guarded = self.damage_guarded.saturating_add(damage);
        } else {
            self.hit = true;
            self.damage_on_hit = self.damage_on_hit.saturating_add(damage);
        }
        self.met = self.met.with(strike.met);
    }

    /// For how many ticks it had been seen when it was last read, less those the fight was
    /// frozen on.
    fn seen_for(&self) -> u32 {
        self.last.saturating_sub(self.began).saturating_sub(self.frozen as u32)
    }

    /// What it showed, ended as `ending` says, `by_itself` when nothing seen could have ended
    /// it ([`ended_by_itself`]). What reached the computer's player ends its flight there, so how
    /// long it was out is kept only of one that touched nothing of it, and as how long it
    /// lasts at least where it may have been ended otherwise.
    fn sighting(&self, ending: Ending, by_itself: bool) -> Sighting {
        let touched = self.hit || self.guarded || self.damage_unknown;
        let lasted = (ending == Ending::Whole && !touched).then(|| (self.seen_for() + 1).min(i16::MAX as u32) as i16);
        let damage_known = ending == Ending::Whole && !self.damage_unknown;
        Sighting {
            key: self.key,
            then_action: NO_ACTION_SHOWN,
            in_the_air: false,
            seen_at: self.last,
            startup: self.startup,
            reach: Some(self.reach),
            active: None,
            length: lasted,
            length_ended_otherwise: !by_itself,
            damage_on_hit: (damage_known && self.hit && !self.guarded).then_some(self.damage_on_hit),
            damage_guarded: (damage_known && self.guarded && !self.hit).then_some(self.damage_guarded),
            speed: Some(self.speed),
            met: self.met,
        }
    }

    fn fold(&self, mut fold: impl FnMut(u32)) {
        self.identity.fold(&mut fold);
        if !self.is_followed() {
            return;
        }
        self.maker.fold(&mut fold);
        self.key.fold(&mut fold);
        fold(self.began);
        fold(self.last);
        fold(self.frozen as u32);
        fold(self.startup.map_or(0, |ticks| ticks as u16 as u32 + 1));
        fold(self.reach.forward as u16 as u32 | (self.reach.top as u16 as u32) << 16);
        fold(self.reach.bottom as u16 as u32 | (self.met.bits() as u32) << 16);
        fold(self.speed.forward as u16 as u32 | (self.speed.down as u16 as u32) << 16);
        fold(self.damage_on_hit as u16 as u32 | (self.damage_guarded as u16 as u32) << 16);
        fold(self.hit as u32 | (self.guarded as u32) << 1 | (self.damage_unknown as u32) << 2);
    }
}

/// What the strikes on the computer's player read so far came to, for whoever measures.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StrikesRead {
    /// Strikes put down to the one thing that could have dealt them.
    pub credited: u32,
    /// Strikes nothing seen could have dealt, and those more than one thing could have.
    pub from_nothing_seen: u32,
    pub from_more_than_one: u32,
}

/// What dealt a strike on the computer's player, as far as what was seen tells.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StrikeBy {
    /// Nothing was read yet.
    #[default]
    Nothing,
    /// Something an enemy fired, alone: the enemy, and the tick the firing was seen to begin
    /// on, the beginning of the attack it came out of or, out of none, its own first tick.
    Fired { maker: EnemyIdentity, began: u32 },
    /// An enemy's body, alone.
    Body,
    /// Nothing seen could have, more than one thing could have, or something not shown could
    /// have.
    Unattributed,
}

/// The last strike on the computer's player that was read: the tick it reached its player on,
/// what dealt it, and whether it was guarded.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StrikeNote {
    pub at: u32,
    pub by: StrikeBy,
    pub guarded: bool,
}

/// What a computer player keeps for following its enemies' moves: its own player's last ticks,
/// what flies that it follows, and up to which tick it has read.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MoveWatching {
    pub own: OwnTicks,
    flying: [FlyingSighting; FLYING_FOLLOWED],
    /// The last tick read.
    read_to: u32,
    pub strikes: StrikesRead,
    /// The last strike read, for coming in on an enemy that keeps firing
    /// ([`ApproachPlan`](crate::ApproachPlan)): a hit by what that enemy fired holds the plan
    /// up, and any other ends it.
    pub last_strike: StrikeNote,
}

/// What a tick read shows of one enemy: its body then and on the tick before, and its
/// character's catalog.
struct EnemySeen<'a> {
    now: Option<EnemyBody>,
    before: Option<EnemyBody>,
    /// Whether its body goes into an attack on the tick read, and the power its bar showed on
    /// the last tick it was seen before that one, which is looked for only then.
    begins: bool,
    power_before: Option<u16>,
    catalog: &'a MoveCatalog,
}

impl MoveWatching {
    /// The last tick read: what was seen of the enemies up to it is taken in, as late as the
    /// level reads it.
    pub fn read_to(&self) -> u32 {
        self.read_to
    }

    /// What dealt `strike`, read on `read`, as far as it can be put down to one thing.
    fn dealt_by(&self, strike: &Strike, read: u32, flying_now: HazardsKept, flying_before: HazardsKept) -> StrikeBy {
        match strike.only_source() {
            Some(Source::Body(_)) => StrikeBy::Body,
            Some(Source::Hazard(identity)) => {
                let maker = flying_now
                    .iter()
                    .chain(flying_before.iter())
                    .find(|hazard| hazard.identity.is_the_same_as(identity))
                    .map(|hazard| hazard.maker);
                let followed = self
                    .flying
                    .iter()
                    .find(|followed| followed.is_followed() && followed.identity.is_the_same_as(identity));
                // A firing out of an attack began with the attack, `startup` ticks before what it
                // fired was first seen; one seen from its first tick on began there.
                let began = followed.map_or(read, |followed| {
                    followed
                        .began
                        .saturating_sub(followed.startup.map_or(0, |startup| startup.max(0) as u32))
                });
                match maker {
                    Some(maker) if maker.is_someone() => StrikeBy::Fired { maker, began },
                    _ => StrikeBy::Unattributed,
                }
            }
            None => StrikeBy::Unattributed,
        }
    }

    /// The name what flies under `identity` is watched under, while it is followed.
    pub fn key_of_flying(&self, identity: HazardIdentity) -> Option<MoveKey> {
        self.flying
            .iter()
            .find(|followed| followed.is_followed() && followed.identity.is_the_same_as(identity))
            .map(|followed| followed.key)
    }

    /// What flies under `identity`, while it is followed: the name it is watched under, and for
    /// how many ticks it had been seen when it was last read, the fight not frozen.
    pub fn following(&self, identity: HazardIdentity) -> Option<FlyingFollowed> {
        self.flying
            .iter()
            .find(|followed| followed.is_followed() && followed.identity.is_the_same_as(identity))
            .map(|followed| FlyingFollowed {
                key: followed.key,
                seen_for: followed.seen_for(),
            })
    }

    /// One tick: takes in its own player as `own` shows it on `tick`, with what is `around` the
    /// fight then, and reads every enemy whose record is in `records` as `delay` ticks late,
    /// with `catalogs` by the place of each record (`None` where no enemy is shown). While the
    /// round isn't `fought` whatever is followed is cut short there, and nothing is begun.
    #[allow(clippy::too_many_arguments)]
    pub fn watch(
        &mut self,
        tick: u32,
        own: OwnTick,
        around: Surroundings,
        records: &mut [EnemyRecord; ENEMIES_SEEN],
        hazards: &DelayedHazards,
        catalogs: [Option<&MoveCatalog>; ENEMIES_SEEN],
        delay: usize,
        fought: bool,
    ) {
        self.own.push(tick, own, around.screen_left);
        let Some(read) = hazards.tick_of(delay) else {
            return;
        };
        if read <= self.read_to {
            return;
        }
        self.read_to = read;
        if !fought {
            self.cut_everything_short(read, records);
            return;
        }
        let flying_now = hazards.on_tick(read).unwrap_or(HazardsKept::NONE);
        let flying_before = hazards.on_tick(read.wrapping_sub(1)).unwrap_or(HazardsKept::NONE);
        let seen: [Option<EnemySeen>; ENEMIES_SEEN] = std::array::from_fn(|place| {
            let record = &records[place];
            let catalog = catalogs[place]?;
            if !record.is_kept() {
                return None;
            }
            let now = record.bodies.on_tick(read).copied();
            let before = record.bodies.on_tick(read.wrapping_sub(1)).copied();
            let begins = now.is_some_and(|now| begins_an_attack(before.as_ref(), &now, catalog));
            Some(EnemySeen {
                now,
                before,
                begins,
                power_before: if begins {
                    power_before(&record.bodies, read)
                } else {
                    None
                },
                catalog,
            })
        });
        let strike = self.strike_on(read, &seen, flying_now, flying_before);
        if let Some(strike) = &strike {
            self.last_strike = StrikeNote {
                at: read,
                by: self.dealt_by(strike, read, flying_now, flying_before),
                guarded: strike.guarded,
            };
            match strike.only_source() {
                Some(_) => self.strikes.credited += 1,
                None if strike.count == 0 => self.strikes.from_nothing_seen += 1,
                None => self.strikes.from_more_than_one += 1,
            }
        }
        for (place, seen) in seen.iter().enumerate() {
            let Some(seen) = seen else {
                continue;
            };
            follow_the_body(
                read,
                &mut records[place],
                seen,
                strike.as_ref().map(|strike| (strike, place)),
            );
        }
        self.follow_what_flies(read, records, [flying_now, flying_before], strike.as_ref(), &around);
    }

    /// What reached its own player on `read`, when something did, and what could have dealt
    /// it: an enemy's body whose attack was around its player then or on the tick before, or
    /// something else that hits.
    fn strike_on(
        &self,
        read: u32,
        seen: &[Option<EnemySeen>; ENEMIES_SEEN],
        flying_now: HazardsKept,
        flying_before: HazardsKept,
    ) -> Option<Strike> {
        let now = self.own.on_tick(read)?;
        if !now.struck() {
            return None;
        }
        let before = self.own.on_tick(read.wrapping_sub(1)).copied().unwrap_or(*now);
        let damage = self.taken_by_the_hit_on(read, now.guarding());
        let mine = around(now.area, before.area);
        if !mine.is_shown() {
            return Some(Strike {
                damage,
                guarded: now.guarding(),
                ..Strike::default()
            });
        }
        let mut strike = Strike {
            damage,
            guarded: now.guarding(),
            met: met_by(now, &before),
            ..Strike::default()
        };
        for (place, seen) in seen.iter().enumerate() {
            let Some(seen) = seen else {
                continue;
            };
            let reaches = [seen.now, seen.before]
                .iter()
                .flatten()
                .any(|body| body.attack_area.is_shown() && touches(body.attack_area, mine));
            if reaches {
                strike.could_be(Source::Body(place));
            }
        }
        // What flies is seen where it was after the tick; a fast one that hit was a tick's flight
        // on from where it was seen on the tick before, and may be gone from the tick read.
        for hazard in flying_now.iter() {
            if hazard.hits && touches(hazard.area, mine) {
                strike.could_be(Source::Hazard(hazard.identity));
            }
        }
        for hazard in flying_before.iter() {
            let flown_on = hazard.area.after(hazard.motion, 1);
            if hazard.hits && (touches(hazard.area, mine) || touches(flown_on, mine)) {
                strike.could_be(Source::Hazard(hazard.identity));
            }
        }
        strike.beyond_what_was_shown = is_full_of_threats(flying_now) || is_full_of_threats(flying_before);
        Some(strike)
    }

    /// What the hit that landed on its player on `read` took off it: what the bar lost on the
    /// tick after. A hit taken that took nothing then, or a tick after not taken in yet, shows
    /// no amount; a guard that let nothing through shows that it let nothing through.
    fn taken_by_the_hit_on(&self, read: u32, guarded: bool) -> Option<i16> {
        let taken = self.own.on_tick(read.wrapping_add(1))?.damage;
        (guarded || taken > 0).then_some(taken)
    }

    /// Follows what flies on `read`, as `flying` shows it then and on the tick before: each
    /// followed is seen on, or is over; each new one of an enemy's is followed from here, and is
    /// a commitment of its maker's when its maker's body was in no attack.
    fn follow_what_flies(
        &mut self,
        read: u32,
        records: &mut [EnemyRecord; ENEMIES_SEEN],
        flying: [HazardsKept; 2],
        strike: Option<&Strike>,
        around: &Surroundings,
    ) {
        let flying_now = flying[0];
        // A tick the fight was frozen on, as the screen showed it, ages nothing that flies.
        let frozen = self.own.on_tick(read).is_some_and(|own| own.freeze().is_frozen());
        let own = &self.own;
        for followed in self.flying.iter_mut().filter(|followed| followed.is_followed()) {
            // Seen ending on what it hit, it threatens no more: it is over there.
            let seen_on = flying_now
                .iter()
                .any(|hazard| hazard.identity.is_the_same_as(followed.identity) && !hazard.is_a_harmless_ending());
            if let Some(strike) = strike.filter(|strike| strike.could_be_of(Source::Hazard(followed.identity))) {
                followed.struck(strike, strike.only_source().is_some());
            }
            if seen_on {
                followed.last = read;
                followed.frozen = followed.frozen.saturating_add(frozen as u16);
                continue;
            }
            if let Some(record) = records
                .iter_mut()
                .find(|record| record.is_kept() && record.identity == followed.maker)
            {
                let by_itself = ended_by_itself(followed, read, flying, own, around);
                record.watched.record(&followed.sighting(Ending::Whole, by_itself));
            }
            *followed = FlyingSighting::default();
        }
        for hazard in flying_now.iter() {
            // An ending is the end of a firing, never another one.
            let fires = matches!(hazard.source, HazardSource::Projectile | HazardSource::Helper)
                && !hazard.is_a_harmless_ending();
            let followed = self
                .flying
                .iter()
                .any(|followed| followed.identity.is_the_same_as(hazard.identity));
            if !fires || !hazard.identity.is_known() || followed {
                continue;
            }
            let Some(record) = records
                .iter_mut()
                .find(|record| record.is_kept() && hazard.maker.is_someone() && record.identity == hazard.maker)
            else {
                continue;
            };
            let Some(free) = self.flying.iter_mut().find(|followed| !followed.is_followed()) else {
                continue;
            };
            *free = begin_flying(read, hazard, record);
        }
    }

    /// The round isn't being fought on `read`: whatever is followed is cut short there.
    fn cut_everything_short(&mut self, read: u32, records: &mut [EnemyRecord; ENEMIES_SEEN]) {
        for record in records.iter_mut().filter(|record| record.is_kept()) {
            let EnemyRecord { sighting, watched, .. } = record;
            sighting.end(read, Ending::CutShort, watched);
        }
        for followed in self.flying.iter_mut().filter(|followed| followed.is_followed()) {
            if let Some(record) = records
                .iter_mut()
                .find(|record| record.is_kept() && record.identity == followed.maker)
            {
                record.watched.record(&followed.sighting(Ending::CutShort, false));
            }
            *followed = FlyingSighting::default();
        }
    }

    /// Folds what it holds into numbers, for telling two computer players apart.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        self.own.fold(&mut fold);
        fold(self.read_to);
        for followed in &self.flying {
            followed.fold(&mut fold);
        }
        fold(self.strikes.credited);
        fold(self.strikes.from_nothing_seen);
        fold(self.strikes.from_more_than_one);
        let note = &self.last_strike;
        let (kind, maker, began) = match note.by {
            StrikeBy::Nothing => (0, EnemyIdentity::NOBODY, 0),
            StrikeBy::Fired { maker, began } => (1, maker, began),
            StrikeBy::Body => (2, EnemyIdentity::NOBODY, 0),
            StrikeBy::Unattributed => (3, EnemyIdentity::NOBODY, 0),
        };
        fold(note.at);
        fold(kind | (note.guarded as u32) << 2);
        maker.fold(&mut fold);
        fold(began);
    }
}

/// Follows the body of the enemy of `record` on `read`, as `seen` shows it, with what reached
/// the computer's player then and the record's place.
fn follow_the_body(read: u32, record: &mut EnemyRecord, seen: &EnemySeen, strike: Option<(&Strike, usize)>) {
    let EnemyRecord {
        sighting,
        watched,
        committed,
        ..
    } = record;
    let credit = |sighting: &mut BodySighting| {
        if let Some((strike, place)) = strike {
            if strike.could_be_of(Source::Body(place)) && sighting.under_way {
                sighting.struck(strike, strike.only_source() == Some(Source::Body(place)));
            }
        }
    };
    // What reached its player then was dealt by what was under way up to then.
    credit(sighting);
    let Some(now) = &seen.now else {
        sighting.end(read, Ending::CutShort, watched);
        return;
    };
    if seen.begins {
        // A move under way that this one cuts short was credited above; one that begins out of
        // no move is credited with what reached its player on its first tick.
        let was_under_way = sighting.under_way;
        // Out of its attack, setting about another is acting: the move before was over. Still
        // in it, the move before was cut short.
        let ending = if sighting.recovering {
            Ending::Whole
        } else {
            Ending::CutShort
        };
        sighting.end(read, ending, watched);
        let power = seen.power_before.unwrap_or(now.power);
        committed.note(CommittedMove {
            identity: MoveKey::of_body(now.body.state, now.action),
            kind: attack_in(now.body.state, seen.catalog),
            in_the_air: now.body.state_type == StateType::Air,
            power,
        });
        sighting.begin(read, now, committed.recorded());
        if !was_under_way {
            credit(sighting);
        }
        return;
    }
    if !sighting.under_way {
        return;
    }
    let held = now.body.move_type == MoveType::BeingHit || !now.body.in_own_states;
    let too_long = read.saturating_sub(sighting.began) > LONGEST_FOLLOWED;
    if held || too_long {
        // Hit or held out of it, it didn't show what a whole use of it takes.
        sighting.damage_unknown |= held;
        sighting.end(read, Ending::CutShort, watched);
    } else if can_act(&now.body) {
        sighting.end(read, Ending::Whole, watched);
    } else if sighting.recovering || now.body.move_type != MoveType::Attack {
        // Out of the attack in a state of its own it doesn't act from: the move goes on.
        sighting.recovering = true;
        sighting.area_on_the_last_tick = false;
    } else {
        sighting.go_on(read, now);
    }
}

/// Whether `body` is seen where it can act: in a state of the common state file it acts from,
/// or setting about a jump or a guard of its own.
fn can_act(body: &BodySight) -> bool {
    let common = STATES_FREE_TO_ACT.contains(&body.state) || JUMP_STARTS.contains(&body.state);
    body.in_own_states && (common || is_guarding(body))
}

/// Whether `now` is a body going into an attack, `before` being it on the tick before: out of
/// no attack, into its state anew, or into another state that `catalog` lists a move in. One
/// first seen in an attack goes into it where its state shows it just began.
fn begins_an_attack(before: Option<&EnemyBody>, now: &EnemyBody, catalog: &MoveCatalog) -> bool {
    let body = &now.body;
    if !body.in_own_states || body.move_type != MoveType::Attack {
        return false;
    }
    let Some(before) = before.map(|before| &before.body) else {
        return body.state_time == 0;
    };
    if before.move_type != MoveType::Attack || !before.in_own_states {
        return true;
    }
    if before.state == body.state {
        return body.state_time < before.state_time;
    }
    catalog.moves().iter().any(|profile| profile.state == body.state)
}

/// The power the bar of the enemy whose bodies are `bodies` showed on the last tick it was seen
/// before `read`: what it had before anything it began on `read` spent any.
fn power_before(bodies: &DelayedBodies, read: u32) -> Option<u16> {
    (0..SIGHTS_KEPT)
        .filter_map(|ago| bodies.observed(ago))
        .find(|observed| observed.tick < read)
        .map(|observed| observed.sight.power)
}

/// The first tick of `hazard`, an enemy's that flies, whose maker's record is `record`.
fn begin_flying(read: u32, hazard: &Hazard, record: &mut EnemyRecord) -> FlyingSighting {
    let source = match hazard.source {
        HazardSource::Helper => MoveSource::Helper,
        _ => MoveSource::Projectile,
    };
    let maker = record.bodies.on_tick(read);
    let sighting = &record.sighting;
    let of_a_move = sighting.under_way;
    let key = MoveKey::of_flying(
        source,
        if of_a_move {
            sighting.key.state
        } else {
            MoveKey::NO_STATE
        },
        hazard.action,
    );
    if of_a_move {
        // The attack it came out of fired it: that attack is a ranged one.
        if let Some(committed) = record.committed.newest_if(sighting.committed_as) {
            committed.kind = Commitment::Ranged;
        }
    } else {
        let power = power_before(&record.bodies, read)
            .or(maker.map(|body| body.power))
            .unwrap_or(0);
        record.committed.note(CommittedMove {
            identity: key,
            kind: Commitment::Ranged,
            in_the_air: maker.is_some_and(|body| body.body.state_type == StateType::Air),
            power,
        });
    }
    let (x, y, facing_left) = maker.map_or((0, 0, false), |body| {
        (body.body.spot.x, body.body.spot.y, body.body.facing_left)
    });
    let forward = if facing_left { -hazard.motion.x } else { hazard.motion.x };
    FlyingSighting {
        identity: hazard.identity,
        maker: record.identity,
        key,
        began: read,
        last: read,
        startup: of_a_move.then(|| read.saturating_sub(sighting.began).min(i16::MAX as u32) as i16),
        reach: reach_of(hazard.area, x, y, facing_left),
        speed: SpeedSeen {
            forward,
            down: hazard.motion.y,
        },
        ..FlyingSighting::default()
    }
}

/// How a strike on the computer's player met it, `now` being its player on the tick read and
/// `before` on the tick before: guarded in the stance it guarded in, or taken in the stance
/// it was in, and through the guard it held then.
fn met_by(now: &OwnTick, before: &OwnTick) -> Met {
    if now.guarding() {
        return match now.state_type() {
            StateType::Crouching => Met::GUARDED_CROUCHING,
            StateType::Air => Met::GUARDED_IN_THE_AIR,
            _ => Met::GUARDED_STANDING,
        };
    }
    let taken = match before.state_type() {
        StateType::Crouching => Met::HIT_CROUCHING,
        StateType::Air => Met::HIT_IN_THE_AIR,
        _ => Met::HIT_STANDING,
    };
    let through = match (before.guarding(), before.state_type()) {
        (true, StateType::Crouching) => Met::THROUGH_A_CROUCHING_GUARD,
        (true, StateType::Standing) => Met::THROUGH_A_STANDING_GUARD,
        _ => Met::NOTHING,
    };
    taken.with(through)
}

/// Around both areas, and [`REACH_MARGIN`] more: what of its own player could have been
/// reached on a tick and the one before.
fn around(now: Area, before: Area) -> Area {
    let shown = [now, before].into_iter().filter(|area| area.is_shown());
    let joined = shown.reduce(|one, other| Area {
        left: one.left.min(other.left),
        top: one.top.min(other.top),
        right: one.right.max(other.right),
        bottom: one.bottom.max(other.bottom),
    });
    let Some(joined) = joined else {
        return Area::default();
    };
    Area {
        left: joined.left.saturating_sub(REACH_MARGIN),
        top: joined.top.saturating_sub(REACH_MARGIN),
        right: joined.right.saturating_add(REACH_MARGIN),
        bottom: joined.bottom.saturating_add(REACH_MARGIN),
    }
}

/// Whether `followed`, seen no more on `read`, ended by itself as far as the watcher can tell,
/// `flying` being what was shown flying then and on the tick before, `own` its own ticks and
/// `around` what is around the fight: by its own time, which is then what it lasts.
///
/// What the watcher can tell, and what rules that out:
/// - Seen ending on what it hit or put out by something else, as the screen draws it.
/// - Possibly only left out of what it is shown, its list being full of threats.
/// - On its way out of the screen, as the screen was where it was last seen, or past the
///   stage's wall: its area there, a tick's flight on, reaching either. Where the screen was
///   then isn't known (it moved farther on a tick than is kept), it may have.
/// - Rising when it was last seen: where the screen's top is isn't shown, so it may have left
///   that way.
/// - Its own player having a partner in the fight, whose body isn't shown: it may have met that.
/// - Not seen on the tick before, so not where it was last.
///
/// What it can't tell: something of the computer's own that put it out with nothing drawn,
/// its own player's attack meeting a helper, a helper its maker took away for reasons of its
/// own, and a bound of its own it was made with nearer than the screen's edge. One that met
/// its own player is known to have, and how long it was out isn't kept
/// ([`FlyingSighting::sighting`]). One that may have been ended otherwise is kept as how long it
/// lasts at least ([`WatchedMoves::lasts`]).
fn ended_by_itself(
    followed: &FlyingSighting,
    read: u32,
    flying: [HazardsKept; 2],
    own: &OwnTicks,
    around: &Surroundings,
) -> bool {
    let [flying_now, flying_before] = flying;
    let same = |hazard: &&Hazard| hazard.identity.is_the_same_as(followed.identity);
    // Still shown, it is shown ending, and seen no more as a threat.
    if around.partnered || flying_now.iter().any(|hazard| same(&hazard)) || is_full_of_threats(flying_now) {
        return false;
    }
    let Some(last) = flying_before
        .iter()
        .find(same)
        .filter(|_| followed.last.wrapping_add(1) == read)
    else {
        return false;
    };
    if last.motion.y < 0 {
        return false;
    }
    let next = last.area.after(last.motion, 1);
    let inside = |left: i32, right: i32| left >= right || (next.left as i32 > left && (next.right as i32) < right);
    let on_the_screen = if around.screen_left < around.screen_right {
        let width = around.screen_right - around.screen_left;
        own.screen_left_on(followed.last)
            .is_some_and(|left| inside(left, left + width))
    } else {
        true
    };
    on_the_screen && inside(around.stage_left, around.stage_right)
}

/// Whether `hazards` holds as many threats as the computer is shown: more may have been left
/// out. One that holds a harmless ending held every threat, since an ending is given only a
/// place no threat took.
fn is_full_of_threats(hazards: HazardsKept) -> bool {
    hazards.is_full() && hazards.iter().all(|hazard| !hazard.is_a_harmless_ending())
}

/// Whether two areas overlap, a point among them.
fn touches(one: Area, other: Area) -> bool {
    one.left <= other.right && other.left <= one.right && one.top <= other.bottom && other.top <= one.bottom
}
