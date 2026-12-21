//! [`MoveReading`]: what a move an enemy is seen in is taken to be, and from which numbers.
//!
//! Three things are kept apart. *Recognising* a move says it is an attack: its character's
//! catalog says so, or it was watched taking life off the computer's player, being guarded by
//! it, or making something that flies ([`WatchedMoves`]). That is so from its first tick, at
//! every level, from one sighting. A state that only showed what it hits with is no proof of a
//! hit: it is a *possible* attack, read with what was seen of it and weighed less.
//!
//! Which numbers stand for a move recognised is one coherent profile, never fields of one
//! beside fields of another:
//!
//! 1. its catalog's profile, whole, where its files or its rehearsal say for certain when it
//!    first hits and when it is over: what was watched says that only a few ticks late;
//! 2. else the variant watched that the level's number of sightings supports
//!    ([`Difficulty::watched_sightings_needed`](crate::Difficulty)), each of them showing
//!    whole what a reckoning goes by: its timing from its first tick until its body was seen
//!    able to act, where it reached, and what it took when it hit;
//! 3. else its catalog's profile, whole, its timing a stand-in;
//! 4. else a bounded scenario: what was seen of it, and for the rest what an attack nothing is
//!    known of is taken to be, marked as not measured.
//!
//! What was watched says when a move had its player free *by*, not when first: its body was
//! seen able to act, standing or setting about something else, and may have been free before.
//! So an opening read off a watched move is never certain: only a catalog's length says when
//! a move is over. A move begun in the air keeps no length: it is over when it lands.
//!
//! How a move has to be guarded is no number of a reckoning, and sightings that never met a
//! guard say nothing of it. So it is read apart, guard by guard, and what wasn't seen never
//! overwrites what the move's files say ([`GuardsStopping`]).

use mugen_characters::{AttackKind, AttackProfile, MoveCatalog};
use mugen_expressions::{MoveType, StateType};

use crate::character_brief::{sent_lasts, threat_of, unknown_threat};
use crate::commitment::filed_as;
use crate::situation::{UNKNOWN_ATTACK_TICKS, UNKNOWN_RECOVERY_TICKS};
use crate::watched_moves::{Met, MoveKey, MoveSource, WatchedMove, WatchedMoves};
use crate::{BodySight, Commitment, Hazard, HazardSource, ThreatMove, WHOLE_LIFE};

/// Where the numbers a move is read with come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProfileSource {
    /// A variant watched that enough sightings support.
    Watched,
    /// Its character's catalog, whole.
    Catalog,
    /// What was seen of it, and what an attack nothing is known of is taken to be for the
    /// rest.
    Bounded,
}

/// A move an enemy's body is seen in, as it is read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MoveReading {
    pub threat: ThreatMove,
    pub commitment: Commitment,
    /// Ticks from its first until it can hit, until it no longer does, and until its player is
    /// free again.
    pub startup: i32,
    pub active_until: i32,
    pub duration: i32,
    /// How far forward of its player what it hits with first reaches, for what comes forward
    /// before it does.
    pub reach_front: i32,
    /// It fires something: it isn't over for having had the player in reach.
    pub fires: bool,
    pub source: ProfileSource,
    /// Only what it hits with was ever seen of it: it may hit nobody.
    pub possible: bool,
    /// Its player is free when `duration` says, and not before: said by a catalog only, of a
    /// move whose length nothing in the fight changes.
    pub recovery_certain: bool,
    /// It was begun in the air and is over when it lands, which its numbers don't say.
    pub ends_on_landing: bool,
}

/// What was watched of an enemy's moves, for reading the one it is seen in.
#[derive(Clone, Copy, Debug, Default)]
pub struct WatchedOf<'a> {
    pub moves: Option<&'a WatchedMoves>,
    /// The name of the move its body is in, as its watching follows it.
    pub under_way: Option<MoveKey>,
    /// How many sightings it takes for what was watched to stand for a move.
    pub sightings_needed: u8,
    /// All the life the computer's own player has, which what was watched took is counted
    /// in thousandths of.
    pub my_life_maximum: i32,
}

/// What `body`, seen in an attack of its own, is read as: `None` for a move nothing is known
/// of, which is read as one.
pub fn read_body_move(body: &BodySight, catalog: &MoveCatalog, watched: &WatchedOf) -> Option<MoveReading> {
    // What was watched is of the move begun in the state the body is seen in.
    let key = watched.under_way.filter(|key| key.state == body.state);
    let best = key
        .zip(watched.moves)
        .and_then(|(key, table)| table.profile_of(key).map(|variant| (variant, table)));
    let standing = best.filter(|(variant, _)| stands_for_the_move(variant, watched.sightings_needed));
    let filed = catalog.attack_in_state(body.state);
    if let Some(attack) = filed.filter(|attack| knows_its_timing(attack)) {
        let reading = catalog_reading(attack, body, catalog);
        return Some(match standing {
            Some((variant, _)) => with_guards_seen(reading, variant, attack, body),
            None => reading,
        });
    }
    if let Some((variant, table)) = standing {
        return Some(watched_reading(variant, body, table, watched, catalog));
    }
    if let Some(attack) = filed {
        return Some(catalog_reading(attack, body, catalog));
    }
    let (key, (variant, table)) = (key?, best?);
    let recognised = is_recognised(table, key);
    let showed_its_reach = variant.startup.is_seen() && variant.reach.sightings > 0;
    if !recognised && !showed_its_reach {
        return None;
    }
    bounded_reading(variant, body, table, watched.my_life_maximum, !recognised, catalog)
}

/// `attack` of a catalog, as the whole of what `body` is read to be doing.
pub(crate) fn catalog_reading(attack: &AttackProfile, body: &BodySight, catalog: &MoveCatalog) -> MoveReading {
    MoveReading {
        threat: threat_of(attack, catalog),
        commitment: commitment_of_attack(attack.kind, attack.must_be_guarded_low(), body),
        startup: attack.startup,
        active_until: attack.active_until(),
        duration: attack.duration,
        reach_front: attack.reach.front,
        fires: attack.kind == AttackKind::Projectile,
        source: ProfileSource::Catalog,
        possible: false,
        // A length the fight can change is the soonest its files say, and may be longer.
        recovery_certain: !attack.length_varies,
        // Made in the air, it is over when its player lands, as a move watched there is: what
        // its catalog says it lasts is how long it lasted from one height.
        ends_on_landing: body.state_type == StateType::Air,
    }
}

/// Whether `attack`'s files, or its rehearsal, say for certain when it first hits and when it
/// is over, the same whatever happens in the fight: then nothing watched of it says it better.
/// A move whose files leave it sooner on a hit, at a distance or while a variable says
/// ([`AttackProfile::length_varies`]) lasts as long as the fight has it, which what was watched
/// says better than the soonest tick its files name. What was watched says when its player
/// was seen free *by*, a few ticks late and rounded up over sightings; a length its files tell
/// says when.
fn knows_its_timing(attack: &AttackProfile) -> bool {
    attack.known.startup && attack.known.duration && !attack.length_varies
}

/// `reading`, `attack` read whole from its catalog, with the guards that stop it read as they
/// are where `variant` stands for the move ([`GuardsStopping`]): how a move is guarded is read
/// apart from its numbers, and what was seen of that is kept whichever numbers stand.
fn with_guards_seen(
    reading: MoveReading,
    variant: &WatchedMove,
    attack: &AttackProfile,
    body: &BodySight,
) -> MoveReading {
    let guards = GuardsStopping::of(variant.met, Some(attack));
    MoveReading {
        threat: ThreatMove {
            stopped_standing: guards.standing,
            stopped_crouching: guards.crouching,
            stopped_in_the_air: guards.in_the_air,
            ..reading.threat
        },
        commitment: commitment_of_attack(attack.kind, guards.low, body),
        ..reading
    }
}

/// Whether the table holds `key` as having taken life off the computer's player, been guarded
/// by it, or made something that flies.
fn is_recognised(table: &WatchedMoves, key: MoveKey) -> bool {
    let met = table
        .variants_of(key)
        .any(|variant| variant.hit_sightings() > 0 || variant.guarded_sightings() > 0 || variant.met != Met::NOTHING);
    met || fired_out_of(table, key.state)
}

/// Whether something that flies was watched coming out of the move begun in `state`.
fn fired_out_of(table: &WatchedMoves, state: i32) -> bool {
    table
        .kept()
        .iter()
        .any(|variant| variant.key.source != MoveSource::Body && variant.key.state == state)
}

/// How long the longest of what flew out of a move in `state` was watched to stay, where
/// `needed` sightings of it showed that.
fn lasting_out_of(table: &WatchedMoves, state: i32, needed: u8) -> Option<i32> {
    table
        .kept()
        .iter()
        .filter(|variant| variant.key.source != MoveSource::Body && variant.key.state == state)
        .filter(|variant| variant.length.sightings >= needed)
        .map(|variant| variant.length.value as i32)
        .max()
}

/// Whether enough sightings of `variant`, each agreeing with it, showed whole what reading it
/// goes by: where it reached and when, until when its body was seen able to act (but for one
/// begun in the air, which is over when it lands), and what it took when it hit.
fn stands_for_the_move(variant: &WatchedMove, needed: u8) -> bool {
    let enough = |sightings: u8| sightings >= needed.max(1);
    let timing = enough(variant.startup.sightings)
        && enough(variant.active.sightings)
        && (variant.in_the_air || enough(variant.timing_sightings()));
    enough(variant.supporting) && timing && enough(variant.reach.sightings) && enough(variant.hit_sightings())
}

/// Thousandths of the computer's own life bar, as points of it.
fn points_of(thousandths: i16, life_maximum: i32) -> i32 {
    thousandths as i32 * life_maximum.max(1) / WHOLE_LIFE
}

/// Which guards stop a move read from what was watched of it, and whether that makes it low:
/// only a crouching guard stops it on the ground.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct GuardsStopping {
    standing: bool,
    crouching: bool,
    in_the_air: bool,
    low: bool,
}

impl GuardsStopping {
    /// What guards stop a move whose variant met the computer's player as `met`, `filed` being
    /// what its character's files say the move hits with, where they say how it is guarded.
    /// What wasn't seen never overwrites what the files say. At each height a guard seen
    /// stopping it stops it, whatever the files say; else the files say; and of a move they say
    /// nothing of, any guard stops it but one it was seen to get through, and it is low when it
    /// got through a standing guard or only a crouching one was seen to stop it. Getting through
    /// a guard in the air isn't kept, so of such a move a guard in the air is taken to stop it.
    ///
    /// Getting through a guard isn't held against the files: what a sighting keeps is that its
    /// player was in a state of guarding on the tick before the hit, which it still is on the
    /// tick it lets go of the guard and while a guard ends, so it doesn't tell a guard held that
    /// the move got through from one let go. A hit taken while not in a state of guarding, back
    /// held or not, says nothing of guards at all.
    fn of(met: Met, filed: Option<&AttackProfile>) -> Self {
        match filed.filter(|attack| attack.known.guard) {
            Some(attack) => {
                let standing = met.has(Met::GUARDED_STANDING) || attack.guarded_by.standing;
                let crouching = met.has(Met::GUARDED_CROUCHING) || attack.guarded_by.crouching;
                Self {
                    standing,
                    crouching,
                    in_the_air: met.has(Met::GUARDED_IN_THE_AIR) || attack.guarded_by.air,
                    low: crouching && !standing,
                }
            }
            None => Self {
                standing: !met.has(Met::THROUGH_A_STANDING_GUARD),
                crouching: !met.has(Met::THROUGH_A_CROUCHING_GUARD),
                in_the_air: true,
                low: met.has(Met::THROUGH_A_STANDING_GUARD)
                    || (met.has(Met::GUARDED_CROUCHING) && !met.has(Met::GUARDED_STANDING)),
            },
        }
    }

    /// The same of `variant`, a move of an enemy's body, by what its character's `catalog` says
    /// its state hits with.
    fn of_body_move(variant: &WatchedMove, catalog: &MoveCatalog) -> Self {
        Self::of(variant.met, catalog.attack_in_state(variant.key.state))
    }
}

/// What a move watched hitting is committed to: from the air, fired when something flew out of
/// it, low when only a crouching guard stops it ([`GuardsStopping`]).
fn commitment_watched(
    variant: &WatchedMove,
    body: &BodySight,
    table: &WatchedMoves,
    guards: GuardsStopping,
) -> Commitment {
    if body.state_type == StateType::Air {
        Commitment::Jump
    } else if fired_out_of(table, variant.key.state) {
        Commitment::Ranged
    } else if guards.low {
        Commitment::Low
    } else {
        Commitment::Strike
    }
}

/// A move read by the variant that stands for it.
fn watched_reading(
    variant: &WatchedMove,
    body: &BodySight,
    table: &WatchedMoves,
    watched: &WatchedOf,
    catalog: &MoveCatalog,
) -> MoveReading {
    let life = watched.my_life_maximum;
    let startup = variant.startup.value as i32;
    // A move that fires hits for as long as what it fired was watched to stay, where enough
    // sightings showed that.
    let fired_lasts = lasting_out_of(table, variant.key.state, watched.sightings_needed.max(1));
    let active = (variant.active.value as i32).max(fired_lasts.unwrap_or(0)).max(1);
    let ends_on_landing = variant.in_the_air;
    let duration = if ends_on_landing {
        startup + active
    } else {
        (variant.length.value as i32).max(startup + active)
    };
    let guards = GuardsStopping::of_body_move(variant, catalog);
    let threat = ThreatMove {
        state: variant.key.state,
        startup,
        active,
        duration,
        reach: variant.reach.forward as i32,
        nearest: 0,
        sweep: 0,
        damage: points_of(variant.damage_on_hit.value, life),
        // Guarded too few times for that to stand, what a guard lets through is what it lets
        // through of an attack nothing is known of.
        guard_damage: if variant.guarded_sightings() >= watched.sightings_needed.max(1) {
            points_of(variant.damage_guarded.value, life)
        } else {
            unknown_threat().guard_damage
        },
        speed: 0,
        stopped_standing: guards.standing,
        stopped_crouching: guards.crouching,
        stopped_in_the_air: guards.in_the_air,
        measured: true,
    };
    let fires = fired_out_of(table, variant.key.state);
    MoveReading {
        threat,
        commitment: commitment_watched(variant, body, table, guards),
        startup,
        active_until: startup + active,
        duration,
        reach_front: threat.reach,
        fires,
        source: ProfileSource::Watched,
        possible: false,
        recovery_certain: false,
        ends_on_landing,
    }
}

/// A move read by what was seen of `variant` and, for the rest, by what an attack nothing is
/// known of is taken to be. `None` where where it reaches wasn't seen: it is read as such an
/// attack whole.
fn bounded_reading(
    variant: &WatchedMove,
    body: &BodySight,
    table: &WatchedMoves,
    life: i32,
    possible: bool,
    catalog: &MoveCatalog,
) -> Option<MoveReading> {
    if variant.reach.sightings == 0 {
        return None;
    }
    let unknown = unknown_threat();
    let seen = |evidence: crate::Evidence, otherwise: i32| {
        if evidence.is_seen() {
            evidence.value as i32
        } else {
            otherwise
        }
    };
    let startup = seen(variant.startup, unknown.startup);
    let active = seen(variant.active, UNKNOWN_ATTACK_TICKS).max(1);
    let ends_on_landing = variant.in_the_air;
    let duration = if ends_on_landing {
        startup + active
    } else {
        seen(variant.length, startup + active + UNKNOWN_RECOVERY_TICKS).max(startup + active)
    };
    let guards = GuardsStopping::of_body_move(variant, catalog);
    let damage = if variant.damage_on_hit.is_seen() {
        points_of(variant.damage_on_hit.value, life)
    } else {
        unknown.damage
    };
    let guard_damage = if variant.damage_guarded.is_seen() {
        points_of(variant.damage_guarded.value, life)
    } else {
        unknown.guard_damage
    };
    let threat = ThreatMove {
        state: variant.key.state,
        startup,
        active,
        duration,
        reach: variant.reach.forward as i32,
        nearest: 0,
        sweep: 0,
        damage,
        guard_damage,
        speed: 0,
        stopped_standing: guards.standing,
        stopped_crouching: guards.crouching,
        stopped_in_the_air: guards.in_the_air,
        measured: false,
    };
    Some(MoveReading {
        threat,
        commitment: commitment_watched(variant, body, table, guards),
        startup,
        active_until: startup + active,
        duration,
        reach_front: threat.reach,
        fires: fired_out_of(table, variant.key.state),
        source: ProfileSource::Bounded,
        possible,
        recovery_certain: false,
        ends_on_landing,
    })
}

/// What `kind` of attack made by `body` is committed to ([`filed_as`]).
pub fn commitment_of_attack(kind: AttackKind, low: bool, body: &BodySight) -> Commitment {
    filed_as(kind, low, body.state_type == StateType::Air)
}

/// What `hazard`, something of an enemy's that flies, is taken to be by what it did, `key`
/// being the name it is watched under when its watching follows it: the variant the level's
/// number of sightings supports, each having shown what it took when it hit; else the catalog's
/// profile of the move it came out of; else what it was seen to take, with the rest as an
/// attack nothing is known of. Out of no move known, or not followed, the same of the things
/// its maker was watched firing that display its action. `None` when nothing was watched of it:
/// it is then what its maker's catalog fires that hits hardest.
pub fn read_flying(
    hazard: &Hazard,
    key: Option<MoveKey>,
    catalog: &MoveCatalog,
    watched: &WatchedOf,
) -> Option<ThreatMove> {
    let source = match hazard.source {
        HazardSource::Helper => MoveSource::Helper,
        _ => MoveSource::Projectile,
    };
    read_flying_as(source, hazard.action, key, catalog, watched)
}

/// What something of an enemy's that flies, out of `source` and displaying `action`, is taken
/// to be ([`read_flying`]).
fn read_flying_as(
    source: MoveSource,
    action: i32,
    key: Option<MoveKey>,
    catalog: &MoveCatalog,
    watched: &WatchedOf,
) -> Option<ThreatMove> {
    let table = watched.moves?;
    let of_a_move = key.filter(|key| key.state != MoveKey::NO_STATE);
    let best = match of_a_move {
        Some(key) => table.profile_of(key),
        // Its maker is known and the move isn't: what its maker fired that looks the same.
        None => table
            .kept()
            .iter()
            .filter(|variant| variant.key.source == source && variant.key.action == action)
            .reduce(|best, other| {
                if other.supporting > best.supporting {
                    other
                } else {
                    best
                }
            }),
    };
    let needed = watched.sightings_needed.max(1);
    let life = watched.my_life_maximum;
    let catalogued = of_a_move
        .and_then(|key| catalog.attack_in_state(key.state))
        .filter(|attack| attack.kind == AttackKind::Projectile);
    // How long it stays where it can hit: as long as it was watched to, where enough sightings
    // of it showed that; as its maker's catalog says otherwise; and where neither tells, as
    // long as an attack nothing is known of, rather than gone.
    let lasts = |variant: &WatchedMove| {
        if variant.length.sightings >= needed {
            variant.length.value as i32
        } else {
            catalogued.map_or(UNKNOWN_ATTACK_TICKS, |attack| sent_lasts(attack, catalog))
        }
    };
    if let Some(variant) = best.filter(|variant| variant.supporting >= needed && variant.hit_sightings() >= needed) {
        return Some(flying_threat(variant, catalogued, life, needed, true, lasts(variant)));
    }
    if let Some(attack) = catalogued {
        let mut threat = threat_of(attack, catalog);
        if let Some(variant) = best.filter(|variant| variant.length.sightings >= needed) {
            threat.active = lasts(variant);
        }
        return Some(threat);
    }
    best.filter(|variant| variant.damage_on_hit.is_seen())
        .map(|variant| flying_threat(variant, None, life, needed, false, lasts(variant)))
}

/// What a move an enemy committed to, `identity` in the ring of what it committed to, is taken
/// to be the next time it begins it, by the same rule as a move seen under way: its catalog's
/// profile where that knows its timing, else what was watched of it where the level's number of
/// sightings supports that, else its catalog's profile, else what was seen of it with the rest
/// as an attack nothing is known of. What is
/// fired is read as what flew out of it. `None` where nothing of it can be read: no move its
/// catalog lists, and nothing watched of it to go by. Whoever prices it then prices it as
/// something uncertain ([`read_unreadable`]), never as nothing.
pub fn read_committed(
    identity: MoveKey,
    kind: Commitment,
    in_the_air: bool,
    catalog: &MoveCatalog,
    watched: &WatchedOf,
) -> Option<ThreatMove> {
    if kind == Commitment::Ranged {
        // What flew out of it and hit, watched under its own name, the one most sightings
        // support: a move may send out more than what hits, and what never hit is no number
        // to price it by. One seen hitting whose amount wasn't seen is read by the rule of
        // what flies, which prices it by its catalog where its sightings don't say.
        let flying = watched.moves.and_then(|table| {
            table
                .kept()
                .iter()
                .filter(|variant| match identity.source {
                    MoveSource::Body => variant.key.source != MoveSource::Body && variant.key.state == identity.state,
                    _ => variant.key == identity,
                })
                .filter(|variant| variant.hit_sightings() > 0 || variant.met.hit_at_all())
                .reduce(|best, other| {
                    if other.supporting > best.supporting {
                        other
                    } else {
                        best
                    }
                })
        });
        let read = flying.and_then(|variant| {
            read_flying_as(
                variant.key.source,
                variant.key.action,
                Some(variant.key),
                catalog,
                watched,
            )
        });
        let catalogued = || {
            catalog
                .attack_in_state(identity.state)
                .filter(|_| identity.state != MoveKey::NO_STATE)
                .map(|attack| threat_of(attack, catalog))
        };
        return read.or_else(catalogued);
    }
    let body = BodySight {
        state: identity.state,
        state_type: if in_the_air {
            StateType::Air
        } else {
            StateType::Standing
        },
        move_type: MoveType::Attack,
        ..BodySight::default()
    };
    let watched = WatchedOf {
        under_way: Some(identity),
        ..*watched
    };
    read_body_move(&body, catalog, &watched).map(|reading| reading.threat)
}

/// What a move an enemy committed to, `identity`, that nothing can read ([`read_committed`]) is
/// taken to be: uncertain, never harmless. What was watched flying with the same source and the
/// same action stands for it with what it showed (where it came out, how fast it went, how long
/// it stayed, what it took), and `typical`, a move like those of its kind its catalog has, for
/// what that didn't show; with nothing watched, `typical` itself; and with neither, an attack
/// nothing is known of.
pub fn read_unreadable(
    identity: MoveKey,
    kind: Commitment,
    typical: Option<ThreatMove>,
    watched: &WatchedOf,
) -> ThreatMove {
    let fallback = typical.unwrap_or_else(unknown_threat);
    // What flies is what a body's move is read by only where the move fires.
    let looks_the_same = |variant: &&WatchedMove| match identity.source {
        MoveSource::Body => {
            kind == Commitment::Ranged && variant.key.source != MoveSource::Body && variant.key.state == identity.state
        }
        source => variant.key.source == source && variant.key.action == identity.action,
    };
    let flying = watched.moves.and_then(|table| {
        table.kept().iter().filter(looks_the_same).reduce(|best, other| {
            if other.supporting > best.supporting {
                other
            } else {
                best
            }
        })
    });
    let Some(variant) = flying else {
        return fallback;
    };
    let life = watched.my_life_maximum;
    let seen = |evidence: crate::Evidence, otherwise: i32| {
        if evidence.is_seen() {
            evidence.value as i32
        } else {
            otherwise
        }
    };
    let reach_seen = variant.reach.sightings > 0;
    // Nothing its catalog has reads the move: no file says how it is guarded.
    let guards = GuardsStopping::of(variant.met, None);
    let startup = seen(variant.startup, fallback.startup);
    let active = seen(variant.length, fallback.active).max(1);
    ThreatMove {
        state: variant.key.state,
        startup,
        active,
        duration: fallback.duration.max(startup + active),
        reach: if reach_seen {
            variant.reach.forward as i32
        } else {
            fallback.reach
        },
        nearest: if reach_seen {
            variant.reach.forward as i32
        } else {
            fallback.nearest
        },
        sweep: if reach_seen { 0 } else { fallback.sweep },
        damage: if variant.damage_on_hit.is_seen() {
            points_of(variant.damage_on_hit.value, life)
        } else {
            fallback.damage
        },
        guard_damage: if variant.damage_guarded.is_seen() {
            points_of(variant.damage_guarded.value, life)
        } else {
            fallback.guard_damage
        },
        speed: if variant.speed.sightings > 0 {
            variant.speed.forward.max(0)
        } else {
            fallback.speed
        },
        stopped_standing: guards.standing,
        stopped_crouching: guards.crouching,
        stopped_in_the_air: guards.in_the_air,
        measured: false,
    }
}

/// `variant` of something that flies as a threat: what it took when it hit, how fast it went
/// and where it came out, stopped by the guards [`GuardsStopping`] reads beside `filed`, what
/// its maker's catalog says the move it came out of fires. What a guard lets through is what it
/// was seen to where `needed` sightings of it guarded showed that, and otherwise what a guard
/// lets through of an attack nothing is known of.
fn flying_threat(
    variant: &WatchedMove,
    filed: Option<&AttackProfile>,
    life: i32,
    needed: u8,
    measured: bool,
    lasts: i32,
) -> ThreatMove {
    let guards = GuardsStopping::of(variant.met, filed);
    ThreatMove {
        state: variant.key.state,
        startup: variant.startup.value as i32,
        active: lasts.max(1),
        // Where how long it stayed wasn't seen, it is taken to stay as long as it hits, never
        // for no time.
        duration: if variant.length.is_seen() {
            variant.length.value as i32
        } else {
            variant.startup.value as i32 + lasts.max(1)
        },
        reach: variant.reach.forward as i32,
        nearest: variant.reach.forward as i32,
        sweep: 0,
        damage: points_of(variant.damage_on_hit.value, life),
        guard_damage: if variant.guarded_sightings() >= needed {
            points_of(variant.damage_guarded.value, life)
        } else {
            unknown_threat().guard_damage
        },
        speed: variant.speed.forward.max(0),
        stopped_standing: guards.standing,
        stopped_crouching: guards.crouching,
        stopped_in_the_air: guards.in_the_air,
        measured,
    }
}
