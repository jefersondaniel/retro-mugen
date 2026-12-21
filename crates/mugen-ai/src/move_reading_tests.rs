//! How a move an enemy is seen in is read: recognised from what was watched of it, under way
//! before it can hit, open after, and read with one coherent profile, on tables written here.

use mugen_characters::MoveCatalog;
use mugen_expressions::{MoveType, StateType};

use crate::character_brief::{threat_of, unknown_threat};
use crate::move_reading::{read_body_move, read_committed, read_flying, read_unreadable, MoveReading};
use crate::planner::SURE;
use crate::planner_tests::sight;
use crate::situation::{POSSIBLE_ATTACK_WEIGHT, UNSURE_OPENING_WEIGHT};
use crate::test_character::{catalog_with_a_low_kick, LOW_KICK_STATE};
use crate::watched_moves::{Met, MoveSource, ReachSeen, Sighting, SpeedSeen, WatchedMoves, TICKS_AGREE};
use crate::{
    Area, BodySight, Commitment, Difficulty, EnemyIdentity, Hazard, HazardSource, MoveKey, ProfileSource, Situation,
    Spot, Threat, ThreatMove, Watched, WatchedOf, HIGHEST_LEVEL, LOWEST_LEVEL, NO_ACTION_SHOWN,
};

/// The state and the action of the move these tests watch: one that takes 39 ticks to show
/// what it hits with, as the slowest move of the traced keep-away fight did.
const LONG_STATE: i32 = 1000;
const LONG_ACTION: i32 = 1000;
const LONG_STARTUP: i16 = 39;
/// How long what it hits with is out, how far forward of its body it reaches, and how long
/// until its body was seen free again.
const LONG_ACTIVE: i16 = 4;
const LONG_REACH: i16 = 90;
const LONG_LENGTH: i16 = 70;
/// What it took off the computer's player when it hit, in thousandths of a life bar.
const LONG_DAMAGE: i16 = 100;
/// Far enough away that it reaches nobody, and near enough that it does.
const FAR: i32 = 250;
const NEAR: i32 = 60;

fn long_key() -> MoveKey {
    MoveKey::of_body(LONG_STATE, LONG_ACTION)
}

/// One sighting of the long move, showing its whole timing, starting up in `startup` ticks,
/// and taking `damage` when it hit, as `met` says it met the player.
fn sighting(startup: i16, damage: Option<i16>, met: Met) -> Sighting {
    Sighting {
        key: long_key(),
        then_action: NO_ACTION_SHOWN,
        in_the_air: false,
        seen_at: 1,
        startup: Some(startup),
        reach: Some(ReachSeen {
            forward: LONG_REACH,
            top: -60,
            bottom: 0,
        }),
        active: Some(LONG_ACTIVE),
        length: Some(LONG_LENGTH),
        length_ended_otherwise: false,
        damage_on_hit: damage,
        damage_guarded: None,
        speed: None,
        met,
    }
}

/// The long move seen once, hitting.
fn hit_once() -> Sighting {
    sighting(LONG_STARTUP, Some(LONG_DAMAGE), Met::HIT_STANDING)
}

fn table_of(sightings: &[Sighting]) -> WatchedMoves {
    let mut table = WatchedMoves::default();
    for seen in sightings {
        table.record(seen);
    }
    table
}

fn watched_of(table: &WatchedMoves, needed: u8) -> WatchedOf<'_> {
    WatchedOf {
        moves: Some(table),
        under_way: Some(long_key()),
        sightings_needed: needed,
        my_life_maximum: 1000,
    }
}

/// The enemy's body `state_time` ticks into the long move.
fn in_the_long_move(state_time: u16) -> BodySight {
    BodySight {
        state: LONG_STATE,
        state_type: StateType::Standing,
        move_type: MoveType::Attack,
        in_own_states: true,
        facing_left: true,
        state_time,
        ..BodySight::default()
    }
}

/// What a player of `level` reads of an enemy seen at `x` in `body`, having watched `table`.
fn read_at(level: i32, body: BodySight, x: i32, table: &WatchedMoves) -> Situation {
    let mut sight = sight();
    for enemy in sight.enemies.iter_mut().flatten() {
        enemy.shown.body = BodySight {
            spot: Spot { x, y: 0 },
            ..body
        };
    }
    let difficulty = Difficulty::of_level(level);
    let watched = Watched {
        moves: watched_of(table, difficulty.watched_sightings_needed),
        ..Watched::default()
    };
    Situation::read(
        &sight,
        sight.faced_enemy(),
        sight.faced_now().as_ref(),
        difficulty.observation_delay as i32,
        &MoveCatalog::empty(),
        &watched,
    )
}

#[test]
fn a_long_start_up_seen_once_to_hit_is_under_way_and_not_open_at_the_lowest_and_the_highest_level() {
    let table = table_of(&[hit_once()]);
    for level in [LOWEST_LEVEL, HIGHEST_LEVEL] {
        let delay = Difficulty::of_level(level).observation_delay as i32;
        // Seen two ticks into it, which is two ticks and the level's delay by now.
        let read = read_at(level, in_the_long_move(2), FAR, &table);
        let left = LONG_STARTUP as i32 - 2 - delay;
        assert!(
            matches!(read.threat, Threat::UnderWay { ticks, .. } if ticks == left),
            "level {level}: {:?}",
            read.threat
        );
        assert_eq!(read.threat_weight, SURE, "level {level}: it hit, so it is an attack");
        // Near enough, the same move is coming.
        let near = read_at(level, in_the_long_move(2), NEAR, &table);
        assert!(
            matches!(near.threat, Threat::Incoming { ticks, .. } if ticks == left),
            "level {level}: {:?}",
            near.threat
        );
    }
}

#[test]
fn after_what_it_hits_with_is_put_away_the_long_move_still_leaves_its_player_open() {
    let table = table_of(&[hit_once()]);
    for level in [LOWEST_LEVEL, HIGHEST_LEVEL] {
        let delay = Difficulty::of_level(level).observation_delay as i32;
        // Seen at 50 ticks by now: past what it hits with, short of its body seen free.
        let state_time = (50 - delay) as u16;
        let read = read_at(level, in_the_long_move(state_time), FAR, &table);
        assert_eq!(
            read.threat,
            Threat::Open {
                ticks: LONG_LENGTH as i32 - 50
            },
            "level {level}"
        );
        // Its body was seen free by then, and may have been sooner: not a sure opening.
        assert_eq!(read.threat_weight, UNSURE_OPENING_WEIGHT, "level {level}");
    }
}

#[test]
fn what_it_hits_with_seen_and_nothing_else_is_a_possible_attack_weighed_less_and_never_a_sure_hit() {
    let table = table_of(&[sighting(LONG_STARTUP, None, Met::NOTHING)]);
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let reading = read_body_move(&in_the_long_move(2), &MoveCatalog::empty(), &watched_of(&table, needed))
        .expect("what it hits with was seen, and where it reached");
    assert!(reading.possible);
    assert_eq!(reading.source, ProfileSource::Bounded);
    assert!(!reading.threat.measured);
    assert_eq!(reading.threat.damage, unknown_threat().damage, "nothing was seen taken");
    let near = read_at(HIGHEST_LEVEL, in_the_long_move(2), NEAR, &table);
    assert!(matches!(near.threat, Threat::Incoming { .. }));
    assert_eq!(near.threat_weight, POSSIBLE_ATTACK_WEIGHT);
    assert!(near.threat_weight < SURE);
}

#[test]
fn what_was_watched_stands_for_a_move_only_with_the_levels_number_of_agreeing_sightings() {
    for level in [LOWEST_LEVEL, HIGHEST_LEVEL] {
        let needed = Difficulty::of_level(level).watched_sightings_needed;
        let source = |sightings: &[Sighting]| {
            let table = table_of(sightings);
            read_body_move(&in_the_long_move(2), &MoveCatalog::empty(), &watched_of(&table, needed))
                .map(|reading| (reading.source, reading.startup))
        };
        let agreeing = vec![hit_once(); needed as usize];
        let one_short = &agreeing[1..];
        // One sighting short is a bounded scenario, never what was watched.
        assert_eq!(
            source(one_short).map(|(source, _)| source),
            Some(ProfileSource::Bounded),
            "level {level}"
        );
        assert_eq!(
            source(&agreeing),
            Some((ProfileSource::Watched, LONG_STARTUP as i32)),
            "level {level}"
        );
        // A sighting that started much later shares the move's name and agrees with none of
        // them: it supports nothing, and changes nothing either way.
        let odd = sighting(LONG_STARTUP + 10, Some(LONG_DAMAGE), Met::HIT_STANDING);
        let mut short_and_odd = one_short.to_vec();
        short_and_odd.push(odd);
        assert_eq!(
            source(&short_and_odd).map(|(source, _)| source),
            Some(ProfileSource::Bounded),
            "level {level}"
        );
        let mut agreeing_and_odd = agreeing.clone();
        agreeing_and_odd.push(odd);
        assert_eq!(
            source(&agreeing_and_odd),
            Some((ProfileSource::Watched, LONG_STARTUP as i32)),
            "level {level}"
        );
    }
}

#[test]
fn a_reading_holds_one_profile_and_never_numbers_of_another_beside_it() {
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let body = in_the_long_move(2);
    let nothing_known = MoveCatalog::empty();
    // What was watched stands for it: every number is what was watched.
    let table = table_of(&vec![hit_once(); needed as usize]);
    let watched = read_body_move(&body, &nothing_known, &watched_of(&table, needed)).expect("watched");
    let threat = watched.threat;
    assert_eq!(watched.source, ProfileSource::Watched);
    assert!(threat.measured);
    assert_eq!(
        (
            threat.startup,
            threat.active,
            threat.duration,
            threat.reach,
            threat.damage
        ),
        (
            LONG_STARTUP as i32,
            LONG_ACTIVE as i32,
            LONG_LENGTH as i32,
            LONG_REACH as i32,
            LONG_DAMAGE as i32
        )
    );
    // Never guarded, it lets through what a guard lets through of an attack nothing is
    // known of, which no sighting says otherwise.
    assert_eq!(threat.guard_damage, unknown_threat().guard_damage);
    // Seen once, it is a bounded scenario: what was seen, and for the rest an attack nothing
    // is known of, as not measured.
    let once = table_of(&[sighting(LONG_STARTUP, None, Met::GUARDED_STANDING)]);
    let bounded = read_body_move(&body, &nothing_known, &watched_of(&once, needed)).expect("recognised");
    assert_eq!(bounded.source, ProfileSource::Bounded);
    assert!(!bounded.possible, "it was guarded: it is an attack");
    assert!(!bounded.threat.measured);
    assert_eq!(bounded.threat.startup, LONG_STARTUP as i32);
    assert_eq!(bounded.threat.damage, unknown_threat().damage);
    assert_eq!(bounded.commitment, Commitment::Strike);
}

#[test]
fn a_slow_weak_shot_is_read_by_what_it_did_and_not_as_the_hardest_its_maker_fires() {
    const SHOT_ACTION: i32 = 1100;
    const SHOT_DAMAGE: i16 = 20;
    const SHOT_SPEED: i16 = 16;
    let key = MoveKey::of_flying(MoveSource::Projectile, LONG_STATE, SHOT_ACTION);
    let shot = Sighting {
        key,
        then_action: NO_ACTION_SHOWN,
        seen_at: 1,
        startup: Some(12),
        reach: Some(ReachSeen {
            forward: 40,
            top: -50,
            bottom: -30,
        }),
        length: Some(90),
        damage_on_hit: Some(SHOT_DAMAGE),
        speed: Some(SpeedSeen {
            forward: SHOT_SPEED,
            down: 0,
        }),
        met: Met::HIT_STANDING,
        ..Sighting::default()
    };
    let hazard = Hazard {
        area: Area::default(),
        motion: Default::default(),
        source: HazardSource::Projectile,
        hits: true,
        action: SHOT_ACTION,
        maker: EnemyIdentity::new(1, 0),
        identity: Default::default(),
    };
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let nothing_known = MoveCatalog::empty();
    let read = |sightings: &[Sighting], followed: Option<MoveKey>| {
        let table = table_of(sightings);
        read_flying(&hazard, followed, &nothing_known, &watched_of(&table, needed))
    };
    let watched = read(&vec![shot; needed as usize], Some(key)).expect("watched hitting");
    assert_eq!((watched.damage, watched.speed), (SHOT_DAMAGE as i32, SHOT_SPEED));
    assert!(watched.measured);
    // Its maker known and the move it came out of not: what its maker fired that looks the
    // same.
    let by_its_look = read(&vec![shot; needed as usize], None).expect("its maker's");
    assert_eq!(by_its_look.damage, SHOT_DAMAGE as i32);
    // Seen once, what it took is what it is read to take, not measured.
    let once = read(&[shot], Some(key)).expect("seen to take something");
    assert_eq!(once.damage, SHOT_DAMAGE as i32);
    assert!(!once.measured);
    // Nothing watched: as before, its maker's catalog says.
    assert_eq!(read(&[], Some(key)), None);
}

#[test]
fn a_shot_seen_hitting_with_no_amount_seen_is_never_read_as_taking_nothing() {
    const SHOT_ACTION: i32 = 1100;
    let key = MoveKey::of_flying(MoveSource::Projectile, LONG_STATE, SHOT_ACTION);
    let hit_with_no_amount = Sighting {
        key,
        then_action: NO_ACTION_SHOWN,
        seen_at: 1,
        startup: Some(12),
        reach: Some(ReachSeen {
            forward: 40,
            top: -50,
            bottom: -30,
        }),
        damage_on_hit: None,
        speed: Some(SpeedSeen { forward: 0, down: 0 }),
        met: Met::HIT_STANDING,
        ..Sighting::default()
    };
    let hazard = Hazard {
        area: Area::default(),
        motion: Default::default(),
        source: HazardSource::Projectile,
        hits: true,
        action: SHOT_ACTION,
        maker: EnemyIdentity::new(1, 0),
        identity: Default::default(),
    };
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let nothing_known = MoveCatalog::empty();
    let table = table_of(&vec![hit_with_no_amount; needed as usize + 1]);
    let shot = table.profile_of(key).expect("watched");
    assert_eq!(shot.hit_sightings(), 0, "no sighting of an amount");
    assert!(shot.met.hit_at_all(), "but of hits");
    // With nothing in its catalog, what flies is what its maker fires that hits hardest, and
    // what was fired out of the move is read as an attack nothing is known of: never as 0.
    assert_eq!(
        read_flying(&hazard, Some(key), &nothing_known, &watched_of(&table, needed)),
        None
    );
    let identity = MoveKey::of_body(LONG_STATE, LONG_ACTION);
    let watched = watched_of(&table, needed);
    assert_eq!(
        read_committed(identity, Commitment::Ranged, false, &nothing_known, &watched),
        None,
        "nothing reads it whole"
    );
    // Priced as what was seen of what flew out of it, and the rest as an attack nothing is
    // known of.
    let committed = read_unreadable(identity, Commitment::Ranged, None, &watched);
    assert_eq!(committed.damage, unknown_threat().damage);
    assert!(committed.damage > 0);
    assert_eq!(committed.reach, 40, "where it was seen to come out");
    assert_eq!(committed.startup, 12);
}

/// What a helper that never hit was seen doing stands for it: never something that reaches
/// nowhere and lasts no time, as an attack nothing is known of with no size once was.
#[test]
fn a_helper_seen_but_never_read_is_priced_as_uncertain_never_as_nothing() {
    const HELPER_ACTION: i32 = 6081;
    let key = MoveKey::of_flying(MoveSource::Helper, MoveKey::NO_STATE, HELPER_ACTION);
    let seen_never_hitting = Sighting {
        key,
        then_action: NO_ACTION_SHOWN,
        seen_at: 1,
        startup: Some(20),
        reach: Some(ReachSeen {
            forward: 150,
            top: -80,
            bottom: 0,
        }),
        length: Some(30),
        speed: Some(SpeedSeen { forward: 6, down: 0 }),
        met: Met::default(),
        ..Sighting::default()
    };
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let nothing_known = MoveCatalog::empty();
    let table = table_of(&vec![seen_never_hitting; needed as usize + 1]);
    let watched = watched_of(&table, needed);
    assert_eq!(
        read_committed(key, Commitment::Ranged, false, &nothing_known, &watched),
        None
    );
    let threat = read_unreadable(key, Commitment::Ranged, None, &watched);
    assert_eq!(threat.reach, 150);
    assert_eq!(threat.speed, 6);
    assert_eq!(threat.active, 30, "as long as it was seen to stay");
    assert!(threat.duration >= threat.startup + threat.active);
    assert_eq!(threat.damage, unknown_threat().damage);
    // Nothing watched of it at all: an attack nothing is known of, which hits for a while.
    let unwatched = read_unreadable(key, Commitment::Ranged, None, &WatchedOf::default());
    assert!(unwatched.active > 0 && unwatched.duration > unwatched.active);
    assert!(unwatched.damage > 0);
}

/// How soon the low kick of [`catalog_with_a_low_kick`] was seen to hit, and what a guard let
/// through of it, in thousandths of a life bar.
const KICK_STARTUP: i16 = 9;
const KICK_GUARDED_DAMAGE: i16 = 5;

fn low_kick_key() -> MoveKey {
    MoveKey::of_body(LOW_KICK_STATE, LOW_KICK_STATE)
}

/// One sighting of the low kick, whole, starting up in `startup` ticks and meeting the
/// computer's player as `met` says: guarded where a guard stopped it, and hitting otherwise.
fn low_kick(startup: i16, met: Met) -> Sighting {
    let guarded = met.has(Met::GUARDED_STANDING) || met.has(Met::GUARDED_CROUCHING) || met.has(Met::GUARDED_IN_THE_AIR);
    Sighting {
        key: low_kick_key(),
        damage_guarded: guarded.then_some(KICK_GUARDED_DAMAGE),
        ..sighting(startup, (!guarded).then_some(LONG_DAMAGE), met)
    }
}

/// The enemy's body two ticks into the low kick.
fn kicking() -> BodySight {
    BodySight {
        state: LOW_KICK_STATE,
        state_type: StateType::Crouching,
        ..in_the_long_move(2)
    }
}

/// What the hardest level reads the low kick as, under way or to come, having watched `table`.
fn low_kick_read(table: &WatchedMoves, catalog: &MoveCatalog) -> (MoveReading, ThreatMove) {
    let watched = WatchedOf {
        under_way: Some(low_kick_key()),
        ..watched_of(table, Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed)
    };
    let under_way = read_body_move(&kicking(), catalog, &watched).expect("a move watched");
    let to_come = read_committed(low_kick_key(), Commitment::Low, false, catalog, &watched).expect("readable");
    (under_way, to_come)
}

/// What stops a threat: a standing guard, a crouching one.
fn stopped_by(threat: &ThreatMove) -> (bool, bool) {
    (threat.stopped_standing, threat.stopped_crouching)
}

/// A low kick watched enough times to stand for itself, never once guarded, is still what its
/// files say: only a crouching guard stops it, and it is low. Sightings that never met a guard
/// said nothing of guards.
#[test]
fn a_low_kick_watched_but_never_guarded_is_still_stopped_only_crouching_and_low() {
    let catalog = catalog_with_a_low_kick();
    let filed = catalog.attack_in_state(LOW_KICK_STATE).expect("its files list it");
    assert!(filed.must_be_guarded_low(), "its file's guard flag says crouching only");
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let table = table_of(&vec![low_kick(KICK_STARTUP, Met::HIT_STANDING); needed as usize]);
    let (under_way, to_come) = low_kick_read(&table, &catalog);
    assert_eq!(
        under_way.source,
        ProfileSource::Watched,
        "what was watched stands for it"
    );
    assert_eq!(under_way.threat.startup, KICK_STARTUP as i32);
    assert_eq!(stopped_by(&under_way.threat), (false, true));
    assert_eq!(under_way.commitment, Commitment::Low);
    assert!(to_come.measured, "to come, it is read by what was watched too");
    assert_eq!(stopped_by(&to_come), (false, true));
}

/// A clean standing guard seen against the low kick stops it, whatever its files say; a
/// crouching guard it once got through, which may have been a guard let go of, doesn't overwrite
/// what the files say of crouching.
#[test]
fn a_clean_standing_guard_seen_stops_the_low_kick_whatever_its_files_say() {
    let catalog = catalog_with_a_low_kick();
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let mut seen = vec![low_kick(KICK_STARTUP, Met::HIT_STANDING); needed as usize];
    seen.push(low_kick(KICK_STARTUP, Met::GUARDED_STANDING));
    let table = table_of(&seen);
    assert_eq!(
        table.variants_of(low_kick_key()).count(),
        1,
        "the guard is of the variant read"
    );
    let (under_way, to_come) = low_kick_read(&table, &catalog);
    assert_eq!(stopped_by(&under_way.threat), (true, true));
    assert_eq!(
        under_way.commitment,
        Commitment::Strike,
        "a standing guard stops it: not low"
    );
    assert_eq!(stopped_by(&to_come), (true, true));
    seen.push(low_kick(
        KICK_STARTUP,
        Met::HIT_CROUCHING.with(Met::THROUGH_A_CROUCHING_GUARD),
    ));
    let table = table_of(&seen);
    let (under_way, _) = low_kick_read(&table, &catalog);
    assert_eq!(stopped_by(&under_way.threat), (true, true));
}

/// Hits taken while not guarding, standing and crouching, say nothing of how the low kick is
/// guarded: it is read as its files say, as the catalog reads it when nothing was watched.
#[test]
fn a_hit_taken_while_not_guarding_changes_nothing_of_how_the_low_kick_is_guarded() {
    let catalog = catalog_with_a_low_kick();
    let filed = threat_of(catalog.attack_in_state(LOW_KICK_STATE).expect("listed"), &catalog);
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let mut seen = vec![low_kick(KICK_STARTUP, Met::HIT_STANDING); needed as usize];
    seen.push(low_kick(KICK_STARTUP, Met::HIT_CROUCHING));
    seen.push(low_kick(KICK_STARTUP, Met::HIT_IN_THE_AIR));
    let table = table_of(&seen);
    let (under_way, to_come) = low_kick_read(&table, &catalog);
    let (unwatched, _) = low_kick_read(&WatchedMoves::default(), &catalog);
    assert_eq!(unwatched.source, ProfileSource::Catalog);
    assert_eq!(stopped_by(&under_way.threat), stopped_by(&filed));
    assert_eq!(stopped_by(&to_come), stopped_by(&filed));
    assert_eq!(under_way.commitment, unwatched.commitment);
    assert_eq!(under_way.commitment, Commitment::Low);
}

/// A move its character's files don't list is read as it was before the files were asked:
/// never seen guarded, any guard stops it; got through a standing guard, it is low; seen
/// stopped only crouching, it is low and any guard is still taken to stop it.
#[test]
fn a_move_its_files_dont_list_is_read_by_what_was_watched_alone() {
    let nothing_known = MoveCatalog::empty();
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let body = in_the_long_move(2);
    let read_with = |also: Option<Met>| {
        let mut seen = vec![hit_once(); needed as usize];
        seen.extend(also.map(|met| sighting(LONG_STARTUP, None, met)));
        let table = table_of(&seen);
        let read = read_body_move(&body, &nothing_known, &watched_of(&table, needed)).expect("watched");
        (stopped_by(&read.threat), read.commitment)
    };
    assert_eq!(read_with(None), ((true, true), Commitment::Strike));
    let through_standing = Met::HIT_STANDING.with(Met::THROUGH_A_STANDING_GUARD);
    assert_eq!(read_with(Some(through_standing)), ((false, true), Commitment::Low));
    assert_eq!(read_with(Some(Met::GUARDED_CROUCHING)), ((true, true), Commitment::Low));
    let through_crouching = Met::HIT_CROUCHING.with(Met::THROUGH_A_CROUCHING_GUARD);
    assert_eq!(read_with(Some(through_crouching)), ((true, false), Commitment::Strike));
}

/// A guard in the air stops what its files say it does, and what one was seen stopping: the
/// low kick, which its files say only a crouching guard stops, until a guard in the air is seen
/// stopping it. Of a move its files don't list, a guard in the air is taken to stop it, as any
/// guard is: getting through one isn't kept.
#[test]
fn a_guard_in_the_air_stops_what_its_files_say_or_one_was_seen_stopping() {
    let catalog = catalog_with_a_low_kick();
    let filed = catalog.attack_in_state(LOW_KICK_STATE).expect("its files list it");
    assert!(
        !threat_of(filed, &catalog).stopped_in_the_air,
        "its file's guard flag says crouching only"
    );
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let mut seen = vec![low_kick(KICK_STARTUP, Met::HIT_STANDING); needed as usize];
    seen.push(low_kick(KICK_STARTUP, Met::HIT_IN_THE_AIR));
    let (under_way, to_come) = low_kick_read(&table_of(&seen), &catalog);
    assert!(!under_way.threat.stopped_in_the_air && !to_come.stopped_in_the_air);
    seen.push(low_kick(KICK_STARTUP, Met::GUARDED_IN_THE_AIR));
    let (under_way, to_come) = low_kick_read(&table_of(&seen), &catalog);
    assert!(under_way.threat.stopped_in_the_air && to_come.stopped_in_the_air);
    assert_eq!(
        stopped_by(&under_way.threat),
        (false, true),
        "and nothing else of it changed"
    );
    let nothing_known = MoveCatalog::empty();
    let table = table_of(&vec![hit_once(); needed as usize]);
    let read = read_body_move(&in_the_long_move(2), &nothing_known, &watched_of(&table, needed)).expect("watched");
    assert!(read.threat.stopped_in_the_air);
}

/// A standing guard seen stopping another variant of the low kick, one that starts up later
/// than sightings of one variant agree within, says nothing of the variant read.
#[test]
fn a_guard_seen_of_one_variant_never_speaks_for_another() {
    let catalog = catalog_with_a_low_kick();
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let mut seen = vec![low_kick(KICK_STARTUP, Met::HIT_STANDING); needed as usize];
    let later = KICK_STARTUP + TICKS_AGREE + 1;
    seen.push(low_kick(later, Met::GUARDED_STANDING));
    let table = table_of(&seen);
    assert_eq!(table.variants_of(low_kick_key()).count(), 2);
    let (under_way, to_come) = low_kick_read(&table, &catalog);
    assert_eq!(
        under_way.threat.startup, KICK_STARTUP as i32,
        "the variant most sightings support"
    );
    assert_eq!(stopped_by(&under_way.threat), (false, true));
    assert_eq!(under_way.commitment, Commitment::Low);
    assert_eq!(stopped_by(&to_come), (false, true));
}

/// What the hardest level reads the low kick as under way, the sweep's catalog
/// ([`crate::test_character::catalog_with_a_sweep`]) knowing when it first hits and when it is
/// over, having watched `table`.
fn sweep_read(table: &WatchedMoves) -> MoveReading {
    let catalog = crate::test_character::catalog_with_a_sweep();
    let watched = WatchedOf {
        under_way: Some(low_kick_key()),
        ..watched_of(table, Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed)
    };
    read_body_move(&kicking(), &catalog, &watched).expect("a move its files list")
}

/// A move whose files leave it sooner on a hit lasts as the fight goes: what was watched of it
/// is read before the soonest its files say, as it is of a move whose files say nothing of its
/// length, and its files' length is no certain one where nothing was watched.
#[test]
fn a_move_its_files_leave_sooner_on_a_hit_is_read_by_what_was_watched() {
    let catalog = crate::test_character::catalog_with_a_sweep_left_sooner_on_a_hit();
    let filed = *catalog.attack_in_state(LOW_KICK_STATE).expect("its files list it");
    assert!(filed.known.startup && filed.known.duration && filed.length_varies);
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let seen = vec![low_kick(filed.startup as i16, Met::HIT_STANDING); needed as usize];
    let read = |table: &WatchedMoves| {
        let watched = WatchedOf {
            under_way: Some(low_kick_key()),
            ..watched_of(table, needed)
        };
        read_body_move(&kicking(), &catalog, &watched).expect("a move its files list")
    };
    let watched = read(&table_of(&seen));
    assert_eq!(watched.source, ProfileSource::Watched);
    assert_eq!(watched.duration, LONG_LENGTH as i32);
    let unwatched = read(&WatchedMoves::default());
    assert_eq!(unwatched.source, ProfileSource::Catalog);
    assert_eq!(unwatched.duration, filed.duration);
    assert!(!unwatched.recovery_certain, "it may last longer");
}

/// A move whose files say when it first hits and when it is over is read by them, however
/// often it was watched: what was watched says when its player was seen free by, which is
/// later. Where the files don't say when it first hits, what was watched stands for it, as
/// before. How it is guarded is still what was seen of that beside what the files say.
#[test]
fn a_move_its_files_time_is_read_by_their_length_and_not_by_the_one_watched() {
    let catalog = crate::test_character::catalog_with_a_sweep();
    let filed = *catalog.attack_in_state(LOW_KICK_STATE).expect("its files list it");
    assert!(
        filed.known.startup && filed.known.duration,
        "its action and its state time it"
    );
    assert!(
        (LONG_LENGTH as i32) > filed.duration,
        "watched, it was seen free later than it is"
    );
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    let mut seen = vec![low_kick(filed.startup as i16, Met::HIT_STANDING); needed as usize];
    let unwatched = sweep_read(&WatchedMoves::default());
    let watched = sweep_read(&table_of(&seen));
    assert_eq!(watched.source, ProfileSource::Catalog);
    assert!(watched.recovery_certain);
    assert_eq!(watched.duration, filed.duration);
    assert_eq!(
        watched, unwatched,
        "nothing seen of its guards: the catalog's reading whole"
    );
    // A clean standing guard seen stopping it stops it, as it does where what was watched
    // stands for the move.
    seen.push(low_kick(filed.startup as i16, Met::GUARDED_STANDING));
    let guarded = sweep_read(&table_of(&seen));
    assert_eq!(stopped_by(&guarded.threat), (true, true));
    assert_eq!(
        guarded.commitment,
        Commitment::Strike,
        "a standing guard stops it: not low"
    );
    assert_eq!(guarded.duration, filed.duration);
    // The low kick's files don't say when it first hits: what was watched stands for it.
    let untimed = crate::test_character::catalog_with_a_low_kick();
    assert!(!untimed.attack_in_state(LOW_KICK_STATE).expect("listed").known.startup);
    let (under_way, _) = low_kick_read(&table_of(&seen), &untimed);
    assert_eq!(under_way.source, ProfileSource::Watched);
    assert_eq!(under_way.duration, LONG_LENGTH as i32);
}
