//! What a whole computer player keeps of its enemies' moves, on fights written here tick by
//! tick: each move followed late and held against its own player on the tick seen, what is
//! cut short, what can't be put down to the move, and what each enemy committed to.
//!
//! The characters have no catalog: every move here is one its catalog doesn't list, which is
//! how a move is learned by watching it.

use mugen_characters::MoveCatalog;
use mugen_expressions::{MoveType, StateType};

use crate::test_character::Prepared;
use crate::{
    Area, BodySight, BodySize, ComputerPlayer, Difficulty, EnemyBody, EnemyIdentity, EnemySight, Freeze, Hazard,
    HazardIdentity, HazardSource, Met, Motion, MoveKey, MoveSource, OwnSight, Policy, Sight, Spot, HAZARDS_SEEN,
    HIGHEST_LEVEL, MOTION_FRACTION,
};

const THEM: EnemyIdentity = EnemyIdentity::new(1, 0);
const PARTNER: EnemyIdentity = EnemyIdentity::new(3, 0);
/// All the life of each player of these fights.
const LIFE: i32 = 1000;
/// Where the enemy stands: in front of its own player, who stands at 0, facing it.
const THEIR_SPOT: i32 = 50;
/// The state and action of the attack of these fights, and the ticks it is seen in: it shows
/// what it hits with from the fourth tick to the sixth, and is over after ten.
const ATTACK: i32 = 200;
const BEGINS: u32 = 10;
const AREA_FROM: u32 = 13;
const AREA_TO: u32 = 15;
const ENDS: u32 = 20;
/// The tick its own player is hit on, by the attack, and what that takes.
const HIT_ON: u32 = 14;
const HIT_TAKES: i32 = 40;

/// The delay the hardest level reads its enemies at.
fn delay() -> u32 {
    Difficulty::of_level(HIGHEST_LEVEL).observation_delay as u32
}

/// An enemy body in `state`, with `move_type`, as far from its own player as these fights put
/// it, facing it.
fn body(state: i32, move_type: MoveType, state_time: u16) -> EnemyBody {
    EnemyBody {
        body: BodySight {
            spot: Spot { x: THEIR_SPOT, y: 0 },
            facing_left: true,
            move_type,
            state,
            state_time,
            ..BodySight::default()
        },
        area: Area {
            left: THEIR_SPOT as i16 - 15,
            top: -100,
            right: THEIR_SPOT as i16 + 15,
            bottom: 0,
        },
        action: state,
        ..EnemyBody::default()
    }
}

/// The body of the attack of these fights on `tick`, standing still otherwise: in its state
/// from [`BEGINS`] to [`ENDS`], showing what it hits with in front of it from [`AREA_FROM`] to
/// [`AREA_TO`].
fn attacking_on(tick: u32) -> EnemyBody {
    if !(BEGINS..ENDS).contains(&tick) {
        return body(0, MoveType::Idle, tick as u16);
    }
    let mut attacking = body(ATTACK, MoveType::Attack, (tick - BEGINS) as u16);
    if (AREA_FROM..=AREA_TO).contains(&tick) {
        attacking.attack_area = Area {
            left: 10,
            top: -70,
            right: 40,
            bottom: -50,
        };
    }
    attacking
}

/// What reaches its own player on a tick: whether a hit lands on it, and what comes off its
/// bar. What a hit takes comes off on the tick after the one it lands on, as the bar shows it
/// once its being hit goes on.
#[derive(Clone, Copy)]
struct Landing {
    struck: bool,
    taken: i32,
}

impl Landing {
    const NOTHING: Self = Self {
        struck: false,
        taken: 0,
    };

    /// On `tick`, of a hit that lands on `on` and takes `takes`.
    fn of(tick: u32, on: u32, takes: i32) -> Self {
        Self::of_hits(tick, &[HitOn { tick: on, takes }])
    }

    /// On `tick`, of `hits`.
    fn of_hits(tick: u32, hits: &[HitOn]) -> Self {
        Self {
            struck: hits.iter().any(|hit| hit.tick == tick),
            taken: hits
                .iter()
                .filter(|hit| hit.tick + 1 == tick)
                .map(|hit| hit.takes)
                .sum(),
        }
    }
}

/// A hit landing on its own player on `tick` and taking `takes` off its bar.
#[derive(Clone, Copy)]
struct HitOn {
    tick: u32,
    takes: i32,
}

/// A sight of a fight with `enemies`, the first faced, its own player at 0 facing them, with
/// what `landing` says reaches its player on the tick.
fn fight(enemies: [Option<(EnemyIdentity, EnemyBody)>; 2], landing: Landing) -> Sight {
    let enemy = |(identity, shown): (EnemyIdentity, EnemyBody)| EnemySight {
        identity,
        shown,
        size: BodySize { front: 16, height: 60 },
        life_maximum: LIFE,
        // A bar of three levels, as most characters have.
        power_maximum: 3000,
        damage_dealt: 0,
        computer_level: 0,
    };
    Sight {
        me: OwnSight {
            body: BodySight::default(),
            size: BodySize { front: 16, height: 60 },
            area: Area {
                left: -15,
                top: -100,
                right: 15,
                bottom: 0,
            },
            control: true,
            life_maximum: LIFE,
            ..OwnSight::default()
        },
        enemies: enemies.map(|shown| shown.map(enemy)),
        faced: enemies[0].map_or(EnemyIdentity::NOBODY, |(identity, _)| identity),
        left_edge: -300,
        right_edge: 300,
        damage_taken: landing.taken,
        struck: landing.struck,
        ..Sight::default()
    }
}

/// Plays `player` through ticks 1 to `last`, showing what `on_tick` says of each.
fn play_through(player: &mut ComputerPlayer, last: u32, on_tick: impl Fn(u32) -> Sight) {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    for tick in 1..=last {
        player.step(&on_tick(tick), nothing_known.lent(), [nothing_known.lent(); 2], true);
    }
}

fn player() -> ComputerPlayer {
    ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 5)
}

/// Long enough after the attack for it to be read whole.
fn after_the_attack() -> u32 {
    ENDS + delay() + 2
}

#[test]
fn a_move_is_held_against_its_own_player_on_the_tick_it_was_seen_and_not_on_the_tick_read() {
    let mut watching = player();
    let delay = delay();
    // The attack takes what it takes on the tick it lands. On the tick that is read, much later,
    // its own player loses far more to nothing of the attack's.
    play_through(&mut watching, after_the_attack(), |tick| {
        let landing = Landing::of_hits(
            tick,
            &[
                HitOn {
                    tick: HIT_ON,
                    takes: HIT_TAKES,
                },
                HitOn {
                    tick: HIT_ON + delay,
                    takes: 300,
                },
            ],
        );
        fight([Some((THEM, attacking_on(tick))), None], landing)
    });
    let watched = watching.watched_moves_of(THEM).expect("a record");
    let attack = watched
        .profile_of(MoveKey::of_body(ATTACK, ATTACK))
        .expect("a move its catalog doesn't list is watched all the same");
    assert_eq!(attack.damage_on_hit.value as i32, HIT_TAKES, "{attack:?}");
    assert_eq!(attack.hit_sightings(), 1);
    assert!(attack.met.has(Met::HIT_STANDING));
    assert_eq!(attack.startup.value as u32, AREA_FROM - BEGINS);
    assert_eq!(attack.active.value as u32, AREA_TO - AREA_FROM + 1);
    assert_eq!(attack.length.value as u32, ENDS - BEGINS);
    assert_eq!(attack.timing_sightings(), 1);
    assert_eq!(
        (attack.reach.forward, attack.reach.top, attack.reach.bottom),
        (THEIR_SPOT as i16 - 10, -70, -50),
        "in front of it, as it faces"
    );
    assert_eq!(watching.strikes_read().credited, 1);
    let committed = watching.commitments_of(THEM).expect("a record");
    assert_eq!(committed.recorded(), 1);
}

#[test]
fn a_use_guarded_part_of_the_way_or_hit_out_of_shows_no_amount_of_a_whole_use() {
    // Hit, then guarded a tick later: neither what a hit use takes nor what a guarded one does.
    let mut partly_guarded = player();
    play_through(&mut partly_guarded, after_the_attack(), |tick| {
        let landing = Landing::of_hits(
            tick,
            &[
                HitOn {
                    tick: HIT_ON,
                    takes: HIT_TAKES,
                },
                HitOn {
                    tick: HIT_ON + 1,
                    takes: 5,
                },
            ],
        );
        let mut sight = fight([Some((THEM, attacking_on(tick))), None], landing);
        if tick == HIT_ON + 1 {
            // The common state of a hit guarded standing, in its own states.
            sight.me.body.state = 150;
            sight.me.body.in_own_states = true;
        }
        sight
    });
    let watched = partly_guarded.watched_moves_of(THEM).expect("a record");
    let attack = watched.profile_of(MoveKey::of_body(ATTACK, ATTACK)).expect("watched");
    assert!(attack.met.hit_at_all(), "{attack:?}");
    assert!(
        !attack.damage_on_hit.is_seen() && !attack.damage_guarded.is_seen(),
        "{attack:?}"
    );
    // Hit, and then its enemy hit out of it before it was over.
    let mut hit_out_of_it = player();
    play_through(&mut hit_out_of_it, after_the_attack(), |tick| {
        let shown = if (HIT_ON + 2..ENDS).contains(&tick) {
            body(5000, MoveType::BeingHit, (tick - HIT_ON - 2) as u16)
        } else {
            attacking_on(tick)
        };
        fight([Some((THEM, shown)), None], Landing::of(tick, HIT_ON, HIT_TAKES))
    });
    let watched = hit_out_of_it.watched_moves_of(THEM).expect("a record");
    let attack = watched.profile_of(MoveKey::of_body(ATTACK, ATTACK)).expect("watched");
    assert!(attack.met.has(Met::HIT_STANDING), "{attack:?}");
    assert!(!attack.damage_on_hit.is_seen(), "{attack:?}");
}

#[test]
fn a_hit_that_took_nothing_off_the_bar_is_a_sighting_of_the_hit_and_of_no_amount() {
    let mut watching = player();
    // The hit lands, and the bar shows nothing coming off after it: what it took (if it took
    // anything, later or in some state of its own) wasn't seen.
    play_through(&mut watching, after_the_attack(), |tick| {
        fight([Some((THEM, attacking_on(tick))), None], Landing::of(tick, HIT_ON, 0))
    });
    let watched = watching.watched_moves_of(THEM).expect("a record");
    let attack = watched.profile_of(MoveKey::of_body(ATTACK, ATTACK)).expect("watched");
    assert!(attack.met.has(Met::HIT_STANDING), "the hit happened: {attack:?}");
    assert!(attack.met.hit_at_all());
    assert!(!attack.damage_on_hit.is_seen(), "and took no amount seen: {attack:?}");
    assert_eq!(attack.hit_sightings(), 0);
    assert_eq!(
        attack.startup.value as u32,
        AREA_FROM - BEGINS,
        "its timing was seen all the same"
    );
    assert_eq!(watching.strikes_read().credited, 1);
}

#[test]
fn a_move_its_enemy_was_hit_out_of_teaches_nothing_of_how_long_it_lasts() {
    let mut watching = player();
    let hit_out_on = AREA_TO + 2;
    play_through(&mut watching, after_the_attack(), |tick| {
        let shown = if (hit_out_on..ENDS).contains(&tick) {
            body(5000, MoveType::BeingHit, 0)
        } else {
            attacking_on(tick)
        };
        fight([Some((THEM, shown)), None], Landing::NOTHING)
    });
    let watched = watching.watched_moves_of(THEM).expect("a record");
    let attack = watched.profile_of(MoveKey::of_body(ATTACK, ATTACK)).expect("watched");
    assert_eq!(attack.timing_sightings(), 0, "{attack:?}");
    assert!(!attack.length.is_seen());
    assert_eq!(
        attack.startup.value as u32,
        AREA_FROM - BEGINS,
        "what it showed up to there counts"
    );
    assert!(attack.reach.sightings > 0, "its attack was over before it was hit");
}

#[test]
fn what_hits_while_something_else_could_have_dealt_it_is_put_down_to_neither() {
    let mut watching = player();
    let shot = Hazard {
        area: Area {
            left: -5,
            top: -60,
            right: 5,
            bottom: -50,
        },
        motion: Motion::default(),
        source: HazardSource::Projectile,
        hits: true,
        action: 1000,
        maker: THEM,
        identity: HazardIdentity::new(7),
    };
    play_through(&mut watching, after_the_attack(), |tick| {
        let mut sight = fight(
            [Some((THEM, attacking_on(tick))), None],
            Landing::of(tick, HIT_ON, HIT_TAKES),
        );
        if (HIT_ON - 1..=HIT_ON).contains(&tick) {
            let mut hazards = [None; HAZARDS_SEEN];
            hazards[0] = Some(shot);
            sight.hazards = hazards;
        }
        sight
    });
    let watched = watching.watched_moves_of(THEM).expect("a record");
    let attack = watched.profile_of(MoveKey::of_body(ATTACK, ATTACK)).expect("watched");
    assert!(!attack.damage_on_hit.is_seen(), "{attack:?}");
    assert_eq!(attack.hit_sightings(), 0);
    assert_eq!(watching.strikes_read().from_more_than_one, 1);
    // The shot came out of the attack and is no commitment of its own; it is kept under its
    // own name, with what came out of which move.
    assert_eq!(watching.commitments_of(THEM).map(|ring| ring.recorded()), Some(1));
    let flew = MoveKey::of_flying(MoveSource::Projectile, ATTACK, 1000);
    let shot_seen = watched.profile_of(flew).expect("what flew is watched");
    assert!(!shot_seen.damage_on_hit.is_seen(), "{shot_seen:?}");
}

#[test]
fn another_action_within_the_state_is_one_commitment_that_refines_its_move() {
    let mut watching = player();
    play_through(&mut watching, after_the_attack(), |tick| {
        let mut shown = attacking_on(tick);
        if (AREA_FROM..ENDS).contains(&tick) {
            shown.action = ATTACK + 1;
        }
        fight([Some((THEM, shown)), None], Landing::NOTHING)
    });
    assert_eq!(watching.commitments_of(THEM).map(|ring| ring.recorded()), Some(1));
    let watched = watching.watched_moves_of(THEM).expect("a record");
    assert_eq!(watched.kept().len(), 1);
    let attack = watched
        .profile_of(MoveKey::of_body(ATTACK, ATTACK))
        .expect("keyed by how it began");
    assert_eq!(attack.then_action, ATTACK + 1);
    assert_eq!(attack.timing_sightings(), 1);
}

#[test]
fn the_next_member_of_a_team_in_turns_starts_with_nothing_watched() {
    let mut watching = player();
    let next = EnemyIdentity::new(1, 1);
    play_through(&mut watching, after_the_attack(), |tick| {
        fight([Some((THEM, attacking_on(tick))), None], Landing::NOTHING)
    });
    assert_eq!(
        watching.watched_moves_of(THEM).map(|watched| watched.kept().len()),
        Some(1)
    );
    play_through(&mut watching, 3, |_| {
        fight([Some((next, body(0, MoveType::Idle, 0))), None], Landing::NOTHING)
    });
    assert!(watching.watched_moves_of(THEM).is_none(), "the one before has left");
    let theirs = watching.watched_moves_of(next).expect("a record");
    assert!(theirs.kept().is_empty());
    assert_eq!(watching.commitments_of(next).map(|ring| ring.recorded()), Some(0));
}

#[test]
fn two_enemies_of_one_character_are_watched_apart() {
    let mut watching = player();
    let far = |mut shown: EnemyBody| {
        shown.body.spot.x = -200;
        shown.body.facing_left = false;
        shown
    };
    play_through(&mut watching, after_the_attack() + ENDS, |tick| {
        let mut partner = far(attacking_on(tick.saturating_sub(ENDS)));
        if partner.body.state == ATTACK {
            partner.body.state = ATTACK + 10;
            partner.action = ATTACK + 10;
        }
        fight(
            [Some((THEM, attacking_on(tick))), Some((PARTNER, partner))],
            Landing::NOTHING,
        )
    });
    let theirs = watching.watched_moves_of(THEM).expect("a record");
    let partners = watching.watched_moves_of(PARTNER).expect("a record");
    assert!(theirs.profile_of(MoveKey::of_body(ATTACK, ATTACK)).is_some());
    assert!(theirs.profile_of(MoveKey::of_body(ATTACK + 10, ATTACK + 10)).is_none());
    assert!(partners
        .profile_of(MoveKey::of_body(ATTACK + 10, ATTACK + 10))
        .is_some());
    assert!(partners.profile_of(MoveKey::of_body(ATTACK, ATTACK)).is_none());
}

#[test]
fn an_attack_begun_in_the_air_is_committed_to_in_the_air_and_leaves_the_habits_as_they_were() {
    const JUMP: i32 = 50;
    const AIR_ATTACK: i32 = 600;
    let jumping = |attacks: bool| {
        move |tick: u32| {
            let (state, move_type) = match tick {
                5..=9 | 16..=18 => (JUMP, MoveType::Idle),
                10..=15 if attacks => (AIR_ATTACK, MoveType::Attack),
                10..=15 => (JUMP, MoveType::Idle),
                _ => (0, MoveType::Idle),
            };
            let mut shown = body(state, move_type, 0);
            if state != 0 {
                shown.body.state_type = StateType::Air;
                shown.body.spot.y = -40;
            }
            fight([Some((THEM, shown)), None], Landing::NOTHING)
        }
    };
    let mut attacked = player();
    let mut only_jumped = player();
    let last = 18 + delay() + 2;
    play_through(&mut attacked, last, jumping(true));
    play_through(&mut only_jumped, last, jumping(false));
    let ring = attacked.commitments_of(THEM).expect("a record");
    let committed: Vec<_> = ring.newest_first().collect();
    assert_eq!(committed.len(), 1, "{committed:?}");
    assert_eq!(committed[0].identity, MoveKey::of_body(AIR_ATTACK, AIR_ATTACK));
    assert!(committed[0].in_the_air);
    assert_eq!(only_jumped.commitments_of(THEM).map(|ring| ring.recorded()), Some(0));
    assert_eq!(
        attacked.habits_of(THEM),
        only_jumped.habits_of(THEM),
        "what is begun up there is part of having jumped, for its habits"
    );
}

#[test]
fn a_move_that_spends_the_bar_as_it_begins_is_committed_to_with_the_bar_seen_before_it() {
    const BEFORE: u16 = 2000;
    const AFTER: u16 = 1000;
    let mut watching = player();
    play_through(&mut watching, after_the_attack(), |tick| {
        let mut shown = attacking_on(tick);
        shown.power = if tick < BEGINS { BEFORE } else { AFTER };
        fight([Some((THEM, shown)), None], Landing::NOTHING)
    });
    let ring = watching.commitments_of(THEM).expect("a record");
    let committed = ring.newest_first().next().expect("one commitment");
    assert_eq!(committed.power, BEFORE);
}

#[test]
fn a_hit_on_the_tick_a_move_goes_into_another_is_put_down_to_neither_move() {
    let mut watching = player();
    // The attack goes into itself anew on the tick it lands, while what it hits with is still
    // out, and the second one shows nothing it hits with.
    play_through(&mut watching, after_the_attack() + ENDS, |tick| {
        let shown = if tick >= HIT_ON {
            let mut anew = attacking_on(tick - (HIT_ON - BEGINS));
            anew.attack_area = Area::default();
            anew
        } else {
            attacking_on(tick)
        };
        fight([Some((THEM, shown)), None], Landing::of(tick, HIT_ON, HIT_TAKES))
    });
    assert_eq!(watching.commitments_of(THEM).map(|ring| ring.recorded()), Some(2));
    let watched = watching.watched_moves_of(THEM).expect("a record");
    // The first was cut short with its attack still out, so what it took isn't known whole;
    // the second began on that tick and dealt none of it.
    assert!(
        watched
            .variants_of(MoveKey::of_body(ATTACK, ATTACK))
            .all(|variant| !variant.damage_on_hit.is_seen()),
        "{watched:?}"
    );
    assert_eq!(watched.sightings, 2);
}

#[test]
fn a_move_lasts_until_its_body_is_seen_where_it_can_act() {
    // Out of its attack it is in a state of its own for a while, then stands.
    const RECOVERY: i32 = 201;
    const STANDS_AT: u32 = ENDS + 6;
    let mut watching = player();
    play_through(&mut watching, STANDS_AT + delay() + 2, |tick| {
        let shown = if (ENDS..STANDS_AT).contains(&tick) {
            body(RECOVERY, MoveType::Idle, (tick - ENDS) as u16)
        } else {
            attacking_on(tick)
        };
        fight([Some((THEM, shown)), None], Landing::NOTHING)
    });
    let watched = watching.watched_moves_of(THEM).expect("a record");
    let attack = watched.profile_of(MoveKey::of_body(ATTACK, ATTACK)).expect("watched");
    assert_eq!(attack.length.value as u32, STANDS_AT - BEGINS, "{attack:?}");
    assert_eq!(attack.timing_sightings(), 1);
}

#[test]
fn a_move_begun_in_the_air_keeps_how_it_hit_and_no_length() {
    const JUMP: i32 = 50;
    const AIR_ATTACK: i32 = 600;
    let mut watching = player();
    play_through(&mut watching, 30 + delay(), |tick| {
        let (state, move_type) = match tick {
            5..=9 | 16..=18 => (JUMP, MoveType::Idle),
            10..=15 => (AIR_ATTACK, MoveType::Attack),
            _ => (0, MoveType::Idle),
        };
        let mut shown = body(state, move_type, 0);
        if state != 0 {
            shown.body.state_type = StateType::Air;
        }
        if (11..=12).contains(&tick) {
            shown.attack_area = Area {
                left: 10,
                top: -70,
                right: 40,
                bottom: -50,
            };
        }
        fight([Some((THEM, shown)), None], Landing::NOTHING)
    });
    let watched = watching.watched_moves_of(THEM).expect("a record");
    let attack = watched
        .profile_of(MoveKey::of_body(AIR_ATTACK, AIR_ATTACK))
        .expect("watched");
    assert!(attack.in_the_air);
    assert_eq!(attack.startup.value, 1);
    assert_eq!(attack.active.value, 2);
    assert!(!attack.length.is_seen(), "{attack:?}");
    assert_eq!(attack.timing_sightings(), 0);
}

/// A shot of an enemy standing free, shown flying from [`BEGINS`], hitting the computer's
/// player on [`HIT_ON`], and from the tick after shown bursting there harmlessly, under the
/// same name and with another action, until [`ENDS`]. On `later_strike` its player loses life
/// again while the burst is still around it.
fn shot_that_bursts(tick: u32, later_strike: u32) -> Sight {
    let mut sight = fight(
        [Some((THEM, body(0, MoveType::Idle, tick as u16))), None],
        Landing::of_hits(
            tick,
            &[
                HitOn {
                    tick: HIT_ON,
                    takes: HIT_TAKES,
                },
                HitOn {
                    tick: later_strike,
                    takes: HIT_TAKES,
                },
            ],
        ),
    );
    if (BEGINS..ENDS).contains(&tick) {
        let bursting = tick > HIT_ON;
        let mut hazards = [None; HAZARDS_SEEN];
        hazards[0] = Some(Hazard {
            area: Area {
                left: -5,
                top: -60,
                right: 5,
                bottom: -50,
            },
            motion: Motion::default(),
            source: HazardSource::Projectile,
            hits: !bursting,
            action: if bursting { 1001 } else { 1000 },
            maker: THEM,
            identity: HazardIdentity::new(9),
        });
        sight.hazards = hazards;
    }
    sight
}

#[test]
fn a_shot_seen_ending_is_no_new_firing_and_what_its_burst_overlaps_is_put_down_to_nothing() {
    let mut watching = player();
    let later_strike = HIT_ON + 3;
    play_through(&mut watching, after_the_attack(), |tick| {
        shot_that_bursts(tick, later_strike)
    });
    assert_eq!(
        watching.commitments_of(THEM).map(|ring| ring.recorded()),
        Some(1),
        "one firing, whatever its ending displays"
    );
    let watched = watching.watched_moves_of(THEM).expect("a record");
    let flew = MoveKey::of_flying(MoveSource::Projectile, MoveKey::NO_STATE, 1000);
    let shot = watched.profile_of(flew).expect("kept under the action it flew with");
    assert_eq!(shot.hit_sightings(), 1, "{shot:?}");
    assert_eq!(shot.damage_on_hit.value, (HIT_TAKES * 1000 / LIFE) as i16);
    let burst = MoveKey::of_flying(MoveSource::Projectile, MoveKey::NO_STATE, 1001);
    assert!(watched.profile_of(burst).is_none(), "its burst is nothing of its own");
    let strikes = watching.strikes_read();
    assert_eq!(strikes.credited, 1, "the hit, to the shot seen threatening on its tick");
    assert_eq!(
        strikes.from_nothing_seen, 1,
        "the later loss, to nothing the burst could deal"
    );
}

#[test]
fn a_list_full_of_threats_never_says_nothing_else_could_have_dealt_a_hit() {
    let mut watching = player();
    let near = Area {
        left: -5,
        top: -60,
        right: 5,
        bottom: -50,
    };
    play_through(&mut watching, after_the_attack(), |tick| {
        let mut sight = fight(
            [Some((THEM, body(0, MoveType::Idle, tick as u16))), None],
            Landing::of(tick, HIT_ON, HIT_TAKES),
        );
        if (BEGINS..ENDS).contains(&tick) {
            // One shot around its player, and as many more far away as fill the list.
            sight.hazards = std::array::from_fn(|place| {
                Some(Hazard {
                    area: if place == 0 {
                        near
                    } else {
                        Area {
                            left: 200,
                            top: -60,
                            right: 210,
                            bottom: -50,
                        }
                    },
                    motion: Motion::default(),
                    source: HazardSource::Projectile,
                    hits: true,
                    action: 1000,
                    maker: THEM,
                    identity: HazardIdentity::new(20 + place as u32),
                })
            });
        }
        sight
    });
    let strikes = watching.strikes_read();
    assert_eq!(strikes.credited, 0, "something left out could have dealt it");
    assert_eq!(strikes.from_more_than_one, 1);
}

/// Where an enemy stands that sends something out at its player from across the screen.
const FAR_SPOT: i32 = 250;
/// Every this many ticks it sends out a helper that attacks, which flies at its player from
/// its own front, 190 units from its player's, this many game units a tick, and is gone after
/// so many ticks: one that lasts [`SHORT_LIVED`] is gone 80 units on, well short of its
/// player; one that lasts [`LONG_LIVED`] gets there.
const SENDS_EVERY: u32 = 15;
const UNITS_A_TICK: i32 = 4;
const FLIES_AT: i16 = -(UNITS_A_TICK * MOTION_FRACTION) as i16;
const SHORT_LIVED: u32 = 20;
const LONG_LIVED: u32 = 80;
/// How wide what it sends is, in game units.
const SENT_WIDTH: i32 = 30;

/// The fight on `tick` with the enemy at [`FAR_SPOT`] standing free, and what it sent out that
/// is still there, each lasting `lasts` ticks: the newest first.
fn sending(tick: u32, lasts: u32) -> Sight {
    let mut standing = body(0, MoveType::Idle, tick as u16);
    standing.body.spot.x = FAR_SPOT;
    standing.area = Area {
        left: (FAR_SPOT - 15) as i16,
        top: -100,
        right: (FAR_SPOT + 15) as i16,
        bottom: 0,
    };
    let mut sight = fight([Some((THEM, standing)), None], Landing::NOTHING);
    let out = (1..=tick / SENDS_EVERY)
        .rev()
        .filter(|sent| tick - sent * SENDS_EVERY < lasts);
    for (place, sent) in out.take(HAZARDS_SEEN).enumerate() {
        let age = (tick - sent * SENDS_EVERY) as i32;
        let left = FAR_SPOT - 15 - SENT_WIDTH - age * UNITS_A_TICK;
        sight.hazards[place] = Some(Hazard {
            area: Area {
                left: left as i16,
                top: -60,
                right: (left + SENT_WIDTH) as i16,
                bottom: -20,
            },
            motion: Motion { x: FLIES_AT, y: 0 },
            source: HazardSource::Helper,
            hits: true,
            action: 6000,
            maker: THEM,
            identity: HazardIdentity::new(100 + sent),
        });
    }
    sight
}

/// Of the decisions a player at the hardest level would make from tick `from` to `to`, with
/// the enemy sending out what lasts `lasts` ticks all along, how many there were, and at how
/// many of them something was taken to be flying at its player.
fn decisions_seeing_something_come(lasts: u32, from: u32, to: u32) -> (u32, u32) {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut watching = player();
    play_through(&mut watching, from - 1, |tick| sending(tick, lasts));
    let (mut decisions, mut coming) = (0, 0);
    for tick in from..=to {
        let sight = sending(tick, lasts);
        if let Some(ahead) = watching.decision_ahead(&sight, nothing_known.lent(), [nothing_known.lent(); 2], true) {
            decisions += 1;
            coming += matches!(
                ahead.threat,
                crate::Threat::Incoming {
                    commitment: crate::Commitment::Ranged,
                    ..
                }
            ) as u32;
        }
        watching.step(&sight, nothing_known.lent(), [nothing_known.lent(); 2], true);
    }
    (decisions, coming)
}

#[test]
fn what_was_watched_to_be_gone_before_it_gets_to_the_player_is_not_coming() {
    // Seen late, the first ones are taken to fly on: how long they last isn't known yet.
    let first = SENDS_EVERY + delay();
    let (decisions, coming) = decisions_seeing_something_come(SHORT_LIVED, first + 1, first + SENDS_EVERY);
    assert!(decisions > 0 && coming > 0, "{coming} of {decisions}");
    // Once they were all seen to be gone after as many ticks, none is coming.
    let later = first + 10 * SENDS_EVERY;
    let (decisions, coming) = decisions_seeing_something_come(SHORT_LIVED, later, later + 4 * SENDS_EVERY);
    assert!(decisions > 0, "no decision");
    assert_eq!(coming, 0, "of {decisions}");
    // What was watched to last long enough to get there is still coming.
    let (decisions, coming) = decisions_seeing_something_come(LONG_LIVED, later, later + 4 * SENDS_EVERY);
    assert!(coming > 0, "{coming} of {decisions}");
}

/// What flies of the enemy at [`FAR_SPOT`] in the fights of how long things last: one sent out
/// every [`SENDS_EVERY`] ticks the fight isn't frozen, from its front at its player, going
/// `speed` game units a tick, in the lane and lasting what `lane_of` and `lasts_of` say of when
/// it was sent, counted, as how long it lasts, in ticks the fight isn't frozen.
#[derive(Clone, Copy)]
struct Sent<'a> {
    speed: i32,
    lane_of: &'a dyn Fn(u32) -> Lane,
    lasts_of: &'a dyn Fn(u32) -> u32,
    source: HazardSource,
}

/// Where what is sent flies: at its player's height, which it meets, or over its head.
#[derive(Clone, Copy, PartialEq)]
enum Lane {
    AtTheBody,
    Overhead,
}

/// What is around the fights of how long things last, and which ticks are frozen.
#[derive(Clone, Copy, Default)]
struct Around {
    /// The screen's left edge on tick 0, how far it moves a tick, and how wide it is: no
    /// screen when that is 0.
    screen_left: i32,
    screen_moves: i32,
    screen_width: i32,
    stage_left: i32,
    stage_right: i32,
    partnered: bool,
    /// The ticks from the first, to before the second, the fight is frozen on.
    frozen: (u32, u32),
}

impl Around {
    fn is_frozen(&self, tick: u32) -> bool {
        (self.frozen.0..self.frozen.1).contains(&tick)
    }

    /// The ticks up to `tick` the fight wasn't frozen on: what was sent goes by them.
    fn clock(&self, tick: u32) -> u32 {
        (1..=tick).filter(|tick| !self.is_frozen(*tick)).count() as u32
    }
}

/// The fight on `tick`: the enemy at [`FAR_SPOT`] standing free, and what `sent` says of what
/// it sent that is still there, the newest first; what is `around` the fight. One that ends
/// as a projectile shows, on its last tick, that it burst.
fn flying(tick: u32, sent: Sent, around: Around) -> Sight {
    let mut sight = sending(tick, 0);
    let clock = around.clock(tick);
    let out = (1..=clock / SENDS_EVERY).rev().filter(|count| {
        let age = clock - count * SENDS_EVERY;
        age < (sent.lasts_of)(count * SENDS_EVERY)
    });
    for (place, count) in out.take(HAZARDS_SEEN).enumerate() {
        let age = clock - count * SENDS_EVERY;
        let left = FAR_SPOT - 15 - SENT_WIDTH - age as i32 * sent.speed;
        let (top, bottom) = match (sent.lane_of)(count * SENDS_EVERY) {
            Lane::AtTheBody => (-60, -20),
            Lane::Overhead => (-160, -120),
        };
        let bursts = sent.source == HazardSource::Projectile && age + 1 == (sent.lasts_of)(count * SENDS_EVERY);
        sight.hazards[place] = Some(Hazard {
            area: Area {
                left: left as i16,
                top,
                right: (left + SENT_WIDTH) as i16,
                bottom,
            },
            motion: Motion {
                x: -(sent.speed * MOTION_FRACTION) as i16,
                y: 0,
            },
            source: sent.source,
            hits: !bursts,
            action: 6000,
            maker: THEM,
            identity: HazardIdentity::new(100 + count),
        });
    }
    if around.screen_width > 0 {
        sight.screen_left = around.screen_left + around.screen_moves * tick as i32;
        sight.screen_right = sight.screen_left + around.screen_width;
    }
    (sight.stage_left, sight.stage_right) = (around.stage_left, around.stage_right);
    sight.partner_life = around.partnered.then_some(crate::WHOLE_LIFE as u16);
    if around.is_frozen(tick) {
        sight.freeze = Freeze::Held;
    }
    sight
}

/// How long the hardest level watched what `sent` sends to last, after `ticks` of it with what
/// is `around` the fight.
fn watched_to_last(sent: Sent, around: Around, ticks: u32) -> Option<i16> {
    let mut watching = player();
    play_through(&mut watching, ticks, |tick| flying(tick, sent, around));
    let key = MoveKey::of_flying(
        match sent.source {
            HazardSource::Helper => MoveSource::Helper,
            _ => MoveSource::Projectile,
        },
        MoveKey::NO_STATE,
        6000,
    );
    let needed = Difficulty::of_level(HIGHEST_LEVEL).watched_sightings_needed;
    watching
        .watched_moves_of(THEM)
        .and_then(|watched| watched.lasts(key, needed))
}

/// What is sent out short of its player, lasting [`SHORT_LIVED`]: gone 80 units on.
fn short_lived(_: u32) -> u32 {
    SHORT_LIVED
}

fn at_the_body(_: u32) -> Lane {
    Lane::AtTheBody
}

const GOES_SHORT: Sent = Sent {
    speed: UNITS_A_TICK,
    lane_of: &at_the_body,
    lasts_of: &short_lived,
    source: HazardSource::Helper,
};

/// Long enough for many of what is sent to have been watched whole.
const WATCHED_FOR: u32 = 12 * SENDS_EVERY;

/// Where what lasts [`SHORT_LIVED`] is last seen: its left side, going left.
const GONE_AT: i32 = FAR_SPOT - 15 - SENT_WIDTH - (SHORT_LIVED as i32 - 1) * UNITS_A_TICK;

/// How long something lasts is learned only of what ended by itself as far as the screen
/// shows: not of what was on its way out of the screen as the screen was then, past the
/// stage's wall, shown bursting, or what may have met a partner, whose body isn't shown.
#[test]
fn what_may_have_been_ended_otherwise_teaches_no_lasting() {
    let wide_screen = Around {
        screen_left: GONE_AT - 100,
        screen_width: 400,
        ..Around::default()
    };
    assert_eq!(
        watched_to_last(GOES_SHORT, wide_screen, WATCHED_FOR),
        Some(SHORT_LIVED as i16)
    );
    let at_the_screens_edge = Around {
        screen_left: GONE_AT - 2,
        ..wide_screen
    };
    assert_eq!(watched_to_last(GOES_SHORT, at_the_screens_edge, WATCHED_FOR), None);
    // The screen has since moved on past where it was gone, which was well inside it then.
    let moved_on = Around {
        screen_left: GONE_AT - 100 - 3 * GONE_AT.abs(),
        screen_moves: 3,
        ..wide_screen
    };
    assert!(
        moved_on.screen_left + 3 * WATCHED_FOR as i32 > GONE_AT,
        "the screen moved past"
    );
    assert_eq!(
        watched_to_last(GOES_SHORT, moved_on, WATCHED_FOR),
        Some(SHORT_LIVED as i16)
    );
    let at_the_wall = Around {
        stage_left: GONE_AT - 2,
        stage_right: 1000,
        ..wide_screen
    };
    assert_eq!(watched_to_last(GOES_SHORT, at_the_wall, WATCHED_FOR), None);
    let partnered = Around {
        partnered: true,
        ..wide_screen
    };
    assert_eq!(watched_to_last(GOES_SHORT, partnered, WATCHED_FOR), None);
    let bursting = Sent {
        source: HazardSource::Projectile,
        ..GOES_SHORT
    };
    assert_eq!(watched_to_last(bursting, wide_screen, WATCHED_FOR), None);
}

/// Of the decisions the hardest level would make from tick `from` to `to` in the fight
/// `sight_of` shows, how many there were, and at how many of them something was taken to be
/// flying at its player.
fn decisions_seeing_it_come(sight_of: impl Fn(u32) -> Sight, from: u32, to: u32) -> (u32, u32) {
    let nothing_known = Prepared::of(MoveCatalog::empty());
    let mut watching = player();
    play_through(&mut watching, from - 1, &sight_of);
    let (mut decisions, mut coming) = (0, 0);
    for tick in from..=to {
        let sight = sight_of(tick);
        if let Some(ahead) = watching.decision_ahead(&sight, nothing_known.lent(), [nothing_known.lent(); 2], true) {
            decisions += 1;
            coming += matches!(
                ahead.threat,
                crate::Threat::Incoming {
                    commitment: crate::Commitment::Ranged,
                    ..
                }
            ) as u32;
        }
        watching.step(&sight, nothing_known.lent(), [nothing_known.lent(); 2], true);
    }
    (decisions, coming)
}

/// Something seen still there older than what its kind was watched to last is there: what was
/// watched no longer says when it is gone, and it is taken to come on, at once, without
/// waiting for it to end.
#[test]
fn something_seen_out_longer_than_it_was_watched_to_last_is_still_coming() {
    let changes_at = WATCHED_FOR;
    let lasts_of = |sent: u32| if sent < changes_at { SHORT_LIVED } else { LONG_LIVED };
    let sent = Sent {
        lasts_of: &lasts_of,
        ..GOES_SHORT
    };
    let fight = |tick: u32| flying(tick, sent, Around::default());
    let delay = delay();
    // The first that lasts longer, seen older than those before it lasted, and short of its
    // player yet: it gets there at 47 ticks old.
    let (from, to) = (changes_at + SHORT_LIVED + delay + 2, changes_at + 40 + delay);
    let (decisions, coming) = decisions_seeing_it_come(fight, from, to);
    assert!(decisions > 0, "no decision");
    assert_eq!(coming, decisions, "seen there, it comes on");
}

/// What flies lasting [`PAUSED_LASTS`], sent over its player's head while what it lasts is
/// learned, then at its player, which it gets to [`PAUSED_GETS_THERE`] ticks out: from 205
/// units off to 15, at [`PAUSED_SPEED`] a tick.
const PAUSED_SPEED: i32 = 6;
const PAUSED_LASTS: u32 = 40;
const PAUSED_GETS_THERE: u32 = 31;

/// A pause freezes the fight, and what flies with it: the ticks it lasts aren't counted toward
/// how long it has been out, in what is learned of how long it lasts or in how long the one
/// seen has left.
#[test]
fn a_pause_ages_nothing_that_flies() {
    // Learned with pauses in the middle of their flights, they last as long as the others.
    let some_frozen = Around {
        frozen: (5 * SENDS_EVERY + 4, 5 * SENDS_EVERY + 12),
        ..Around::default()
    };
    assert_eq!(
        watched_to_last(GOES_SHORT, some_frozen, WATCHED_FOR),
        Some(SHORT_LIVED as i16)
    );
    // Learned overhead, all gone before what comes next; then one sent at its player is frozen
    // three ticks out, for long enough that, counting the pause, it would be gone before it
    // got there: it is coming all the same.
    let learned_until = WATCHED_FOR;
    let sent_at_the_body = learned_until + 3 * SENDS_EVERY;
    let lasts_of = |sent: u32| {
        if sent <= learned_until || sent == sent_at_the_body {
            PAUSED_LASTS
        } else {
            0
        }
    };
    let lane_of = |sent: u32| {
        if sent == sent_at_the_body {
            Lane::AtTheBody
        } else {
            Lane::Overhead
        }
    };
    let sent = Sent {
        speed: PAUSED_SPEED,
        lane_of: &lane_of,
        lasts_of: &lasts_of,
        source: HazardSource::Helper,
    };
    assert!(
        learned_until + PAUSED_LASTS < sent_at_the_body,
        "none overhead in the pause"
    );
    assert_eq!(
        watched_to_last(sent, Around::default(), sent_at_the_body),
        Some(PAUSED_LASTS as i16),
        "learned overhead"
    );
    let pause = 20;
    let around = Around {
        frozen: (sent_at_the_body + 3, sent_at_the_body + 3 + pause),
        ..Around::default()
    };
    let delay = delay();
    // Seen after the pause, while it has more left than it takes to get there.
    let (from, to) = (
        sent_at_the_body + 3 + pause + delay + 3,
        sent_at_the_body + pause + delay + 10,
    );
    assert!(10 + delay < PAUSED_GETS_THERE, "short of its player when seen");
    let (decisions, coming) = decisions_seeing_it_come(|tick| flying(tick, sent, around), from, to);
    assert!(decisions > 0, "no decision");
    assert_eq!(coming, decisions, "it is coming");
}
