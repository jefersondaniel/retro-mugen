//! Puts what a rehearsal measured into a [`MoveCatalog`], in the place of what its files said.
//!
//! A measurement only ever adds: a state that was entered and seen to hit gets its measured
//! timing and reach, a hit that landed gets what it took, and a move that came out has the
//! ways it was made by proven. A move that wasn't got to, or didn't come out, keeps what the
//! files said and what isn't known of it. No move is taken out.

use crate::{
    AttackKind, AttackMeasurement, AttackProfile, ModeMove, MoveCatalog, MoveMeasurements, MoveProfile, MoveWay,
    RehearsedMove,
};

impl MoveCatalog {
    /// Takes in what a rehearsal measured of the catalog's character. The catalog's digest
    /// changes with it: a fight played with other measurements isn't the same fight.
    pub fn take_measurements(&mut self, measured: MoveMeasurements) {
        // As the rehearsal that found them rehearsed them: after the files' moves, in order.
        self.add_probed(&measured.probed);
        for measurement in &measured.attacks {
            let found = self
                .attacks
                .binary_search_by_key(&measurement.state, |attack| attack.state);
            if let Ok(index) = found {
                refine(&mut self.attacks[index], measurement);
            }
        }
        if measured.life_maximum > 0 {
            // No hit takes more than there is: a number above the whole life bar says no more
            // than the whole life bar, however a state came to write it.
            for attack in &mut self.attacks {
                attack.damage = attack.damage.min(measured.life_maximum);
                attack.guard_damage = attack.guard_damage.min(measured.life_maximum);
            }
        }
        for (index, outcome) in measured.moves.iter().enumerate() {
            let (Some(profile), RehearsedMove::CameOut) = (self.moves.get(index).copied(), outcome) else {
                continue;
            };
            let first = profile.first_way as usize;
            let ways = &mut self.ways[first..first + profile.way_count as usize];
            let standing_free = ways.iter().filter(|way| made_standing_free(way, &profile)).count();
            for way in ways {
                if witness_proves(way, &profile, standing_free) {
                    way.unproven = false;
                }
            }
        }
        let mut only_in_a_mode = vec![0u64; self.moves.len().div_ceil(u64::BITS as usize)];
        let unlocked = measured.modes.iter().flat_map(|mode| &mode.moves);
        for kept in unlocked.filter(|kept| kept.unlocked) {
            if let Some(word) = only_in_a_mode.get_mut(kept.move_index as usize / u64::BITS as usize) {
                *word |= 1 << (kept.move_index as u32 % u64::BITS);
            }
        }
        self.only_in_a_mode = only_in_a_mode;
        self.measurements = measured;
        self.digest = self.hash_of_contents();
        self.ground_pace = self.work_out_ground_pace();
    }

    /// What `profile`'s state hits with as it is made in a mode, where `kept` says it was
    /// seen to come out: what the catalog has of it, with what was measured in the mode in
    /// the place of what was measured, or read, of it otherwise.
    pub fn attack_in_mode(&self, profile: &MoveProfile, kept: &ModeMove) -> Option<AttackProfile> {
        let mut attack = *self.attack_of(profile)?;
        if let Some(seen) = &kept.seen {
            refine(&mut attack, seen);
        }
        Some(attack)
    }

    /// The ways of `profile` a player standing free, in its stance, makes it by: those that name
    /// no state to be made from, don't wait for a move to touch and don't ask for no control.
    pub fn ways_made_standing_free<'a>(&'a self, profile: &'a MoveProfile) -> impl Iterator<Item = &'a MoveWay> {
        self.ways_of(profile)
            .iter()
            .filter(move |way| made_standing_free(way, profile))
    }

    /// Whether `profile` has a way a rehearsal can make it by: from standing free, with nothing
    /// before it.
    pub fn can_be_rehearsed(&self, profile: &MoveProfile) -> bool {
        self.ways_made_standing_free(profile).next().is_some()
    }
}

/// Whether `way` is one a player standing free, in `profile`'s stance, makes the move by: it
/// names no state to be made from, doesn't wait for a move to touch and doesn't ask for no
/// control. When the move came out of a rehearsal, it came out by one of these.
pub(crate) fn made_standing_free(way: &MoveWay, profile: &MoveProfile) -> bool {
    way.control != Some(false)
        && way.allowed_count == 0
        && !way.after_contact
        && way.state_types.contains(profile.stance.state_type())
}

/// Whether a rehearsal that saw the move of `profile` come out proves `way`, one of its ways, of
/// which `standing_free` are [made standing free](made_standing_free). What it saw certifies the
/// recipe pressed and the state it reached, under the conditions it was made in: two people
/// playing, the opponent standing idle, its player standing free. That names `way` only where
/// it is the one way of the move such a press can have come out by, and proves of it only what
/// a fight agrees on with that one: nothing the fight decides, who plays, a flag written by who
/// plays or the state the opponent is in, which its [condition](MoveWay::condition) is. The one
/// rule both a move's ways and what its press meets ([`MoveCatalog::press_makes`]) are proved by.
pub(crate) fn witness_proves(way: &MoveWay, profile: &MoveProfile, standing_free: usize) -> bool {
    made_standing_free(way, profile) && standing_free == 1 && way.condition.is_none() && !way.asks_what_kind_of_fight
}

/// Puts `measurement` in the place of what `attack`'s files said, as far as it goes.
fn refine(attack: &mut AttackProfile, measurement: &AttackMeasurement) {
    // What a strike or a throw hits with is its player's own boxes; what something fired hits
    // with is what it sent out. Each is told by the other when its own was never seen.
    let (span, from_the_body) = match (attack.kind, measurement.body, measurement.sent) {
        (AttackKind::Projectile, _, Some(sent)) => (Some(sent), false),
        (_, Some(body), _) => (Some(body), true),
        (_, None, Some(sent)) => (Some(sent), false),
        (_, None, None) => (None, false),
    };
    if let Some(span) = span {
        attack.startup = span.first_tick;
        attack.known.startup = true;
        // Where it reaches on the tick it first can hit, which is the tick its startup says:
        // from where its player stood, so what the move carried it by then is in it. Where
        // its boxes go after that is kept with the measurement, for whoever reckons with a
        // move's whole sweep; a reach that is only true some ticks later would be taken here
        // for one that is true at once.
        attack.reach = span.reach_at_first;
        attack.farthest_front = span.reach_farthest.front.max(span.reach_at_first.front);
        if from_the_body {
            attack.active = span.ticks();
        } else if measurement.sent_speed > 0 {
            // How long something sent out flies says nothing of how long its player hits.
            attack.projectile_speed = measurement.sent_speed;
        }
        attack.known.reach = true;
        if let Some(ticks) = measurement.control_back {
            attack.duration = ticks.max(attack.active_until());
            attack.known.duration = true;
            attack.ends_forward = measurement.ends_forward;
        }
    }
    if let Some(damage) = measurement.damage {
        attack.damage = damage;
        attack.known.damage = true;
    }
    if !attack.known.guard {
        if let Some(stopped) = measurement.guarded_standing {
            attack.guarded_by.standing = stopped;
        }
        if let Some(stopped) = measurement.guarded_crouching {
            attack.guarded_by.crouching = stopped;
        }
        attack.known.guard = measurement.guarded_standing.is_some() && measurement.guarded_crouching.is_some();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Extent, HostileSpan, Known, MoveCatalogInput};

    fn empty_input() -> MoveCatalogInput {
        MoveCatalogInput {
            commands: Default::default(),
            analysis: Default::default(),
            actions: Vec::new(),
            scale: 1.0,
            game_width: 320,
            body_height: 60,
            body_edges: None,
        }
    }

    fn unknown_strike(state: i32) -> AttackProfile {
        AttackProfile {
            state,
            kind: AttackKind::Strike,
            level: crate::AttackLevel::Normal,
            startup: 10,
            active: 3,
            duration: 40,
            reach: Extent::default(),
            farthest_front: 0,
            ends_forward: 0,
            projectile_speed: 0,
            damage: 80_000,
            guard_damage: 0,
            guarded_by: Default::default(),
            hits: Default::default(),
            knocks_down: false,
            known: Known::default(),
            length_varies: false,
        }
    }

    fn span(first_tick: i32, last_tick: i32, front: i32) -> HostileSpan {
        let reach = Extent {
            back: 0,
            front,
            top: -50,
            bottom: -30,
        };
        HostileSpan {
            first_tick,
            last_tick,
            reach_at_first: reach,
            reach_farthest: Extent {
                front: front + 20,
                ..reach
            },
        }
    }

    /// The pace a catalog keeps is the one its measurements work out to, whatever they
    /// measured of walking, jumping and moving, and whatever was taken in before.
    #[test]
    fn the_ground_pace_kept_is_what_the_measurements_work_out_to() {
        let mut catalog = MoveCatalog::build(&empty_input());
        assert_eq!(catalog.ground_pace(), catalog.work_out_ground_pace());
        let arc = |travel: i32, air_ticks: i32| crate::JumpArc {
            take_off_ticks: 3,
            rise_ticks: air_ticks / 2,
            air_ticks,
            peak_height: 90,
            travel,
        };
        let movement = |travel: i32, ticks: Option<i32>| crate::MoveMovement {
            move_index: 0,
            ticks,
            travel,
            air_ticks: 0,
            shows_attack: false,
            falls_through_the_floor: false,
        };
        for walk_forward in [None, Some(0), Some(38), Some(-12)] {
            for walk_back in [None, Some(-30), Some(5)] {
                for jumps in [
                    (None, None),
                    (Some(arc(160, 36)), None),
                    (Some(arc(90, 0)), Some(arc(-120, 30))),
                ] {
                    for movements in [
                        vec![],
                        vec![movement(200, Some(12)), movement(-150, Some(20))],
                        vec![movement(80, None), movement(-40, Some(0))],
                    ] {
                        let mut measured = MoveMeasurements::default();
                        measured.mobility.walk_forward = walk_forward;
                        measured.mobility.walk_back = walk_back;
                        (measured.mobility.jump_forward, measured.mobility.jump_back) = jumps;
                        measured.movements = movements;
                        catalog.take_measurements(measured);
                        assert_eq!(catalog.ground_pace(), catalog.work_out_ground_pace());
                    }
                }
            }
        }
        assert!(
            catalog.ground_pace().is_some(),
            "the sweep ends on a catalog that walks"
        );
    }

    #[test]
    fn a_measured_strike_takes_its_bodys_timing_and_where_it_first_reached() {
        let mut catalog = MoveCatalog::build(&empty_input());
        catalog.attacks = vec![unknown_strike(200)];
        let before = catalog.digest();
        let measurement = AttackMeasurement {
            body: Some(span(4, 9, 30)),
            control_back: Some(21),
            ends_forward: 12,
            damage: Some(23),
            ..AttackMeasurement::entered(200)
        };
        catalog.take_measurements(MoveMeasurements {
            attacks: vec![measurement],
            life_maximum: 1000,
            ..MoveMeasurements::default()
        });
        let attack = catalog.attack_in_state(200).unwrap();
        assert_eq!((attack.startup, attack.active, attack.duration), (4, 6, 21));
        assert_eq!(attack.reach.front, 30, "where its boxes were when it could first hit");
        assert_eq!(attack.farthest_front, 50, "and the farthest they got");
        assert_eq!(attack.ends_forward, 12, "with where it left its player");
        assert_eq!(attack.damage, 23);
        assert!(attack.known.startup && attack.known.reach && attack.known.duration && attack.known.damage);
        assert_ne!(catalog.digest(), before, "another catalog now");
    }

    #[test]
    fn something_sent_out_is_placed_where_it_starts_and_keeps_how_long_its_player_hits() {
        let mut catalog = MoveCatalog::build(&empty_input());
        catalog.attacks = vec![AttackProfile {
            kind: AttackKind::Projectile,
            ..unknown_strike(1000)
        }];
        let measurement = AttackMeasurement {
            sent: Some(span(12, 70, 40)),
            sent_speed: 48,
            control_back: Some(45),
            ..AttackMeasurement::entered(1000)
        };
        catalog.take_measurements(MoveMeasurements {
            attacks: vec![measurement],
            life_maximum: 1000,
            ..MoveMeasurements::default()
        });
        let attack = catalog.attack_in_state(1000).unwrap();
        assert_eq!((attack.startup, attack.active, attack.duration), (12, 3, 45));
        assert_eq!(attack.reach.front, 40);
        assert_eq!(attack.projectile_speed, 48);
        assert_eq!(attack.damage, 1000, "no more than a whole life bar");
        assert!(!attack.known.damage, "which is still what the files said, cut down");
    }

    #[test]
    fn a_state_that_was_entered_and_showed_nothing_keeps_what_the_files_said() {
        let mut catalog = MoveCatalog::build(&empty_input());
        catalog.attacks = vec![unknown_strike(200)];
        catalog.take_measurements(MoveMeasurements {
            attacks: vec![AttackMeasurement {
                control_back: Some(30),
                ..AttackMeasurement::entered(200)
            }],
            ..MoveMeasurements::default()
        });
        let attack = catalog.attack_in_state(200).unwrap();
        assert_eq!((attack.startup, attack.active, attack.duration), (10, 3, 40));
        assert!(attack.known.nothing());
        assert_eq!(attack.damage, 80_000, "nothing was rehearsed to cut it by");
    }
}
