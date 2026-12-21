//! The landings of a character's plain jumps and air moves. Run after the rest of a rehearsal,
//! from the fight as both stood ready, with an allowance of its own; it changes nothing the rest
//! measured.

use mugen_characters::landing_facts::{
    AirMoveLanding, JumpLanding, LandingFacts, LandingSource, JUMP_DIRECTIONS, LANDING_TICKS_PRIOR, MOST_LANDING_TICKS,
};
use mugen_characters::{MoveCatalog, Stance};
use mugen_expressions::StateType;
use mugen_input::{ButtonSet, PlayerButton};

use super::move_probe::{DUMMY, SUBJECT};
use mugen_fight::{FightData, FightState, PERSON_COUNT};

use crate::MoveEntry;

/// How long taking off is waited for, and a jump to come down: the mobility probe's numbers.
const MOST_TAKE_OFF_TICKS: i32 = 30;
const MOST_JUMP_TICKS: i32 = 240;
/// The allowance of the landing rehearsal, in player-ticks: far more than any character takes,
/// so that nothing is cut short here.
pub(crate) const LANDING_PLAYER_TICKS: u32 = 2_000_000;

/// What a run does.
#[derive(Clone, Copy, Default)]
struct RunPlan {
    /// 0 up, 1 forward, 2 back.
    direction: usize,
    /// An air move pressed on a jump up, by its place, instead of a plain jump.
    air_move: Option<u16>,
    /// The dummy is put this far in front of where the subject started.
    dummy_ahead: f64,
}

/// What a run saw, update by update (update 1 is the first run).
#[derive(Clone, Copy, Default)]
struct RunSeen {
    airborne: Option<i32>,
    touchdown: Option<i32>,
    control_after_touchdown: Option<i32>,
    landing_state: i32,
    landing_type: u8,
    control_aloft: bool,
    came_out_at: Option<i32>,
}

struct Prober<'a, 'b> {
    start: &'a FightState,
    data: &'a FightData<'b>,
    catalog: &'a MoveCatalog,
    player_ticks: u32,
    runs: u32,
}

fn type_code(state_type: StateType) -> u8 {
    match state_type {
        StateType::Standing => 0,
        StateType::Crouching => 1,
        StateType::Air => 2,
        StateType::LyingDown => 3,
    }
}

impl Prober<'_, '_> {
    /// One jump, or one air move pressed on a jump up, until its landing gives control back (or
    /// no control is seen for [`MOST_LANDING_TICKS`]), it never leaves the ground, or never comes down.
    fn run(&mut self, plan: RunPlan) -> RunSeen {
        self.runs += 1;
        let mut sandbox = self.start.clone();
        let facing_left = sandbox.players[SUBJECT].facing.is_left();
        let subject_x = sandbox.players[SUBJECT].position.x;
        sandbox.players[DUMMY].position.x = if facing_left {
            subject_x - plan.dummy_ahead
        } else {
            subject_x + plan.dummy_ahead
        };
        let mut entry = MoveEntry::default();
        if let Some(index) = plan.air_move {
            entry.start(index);
        }
        let mut entering = plan.air_move.is_some();
        let mut seen = RunSeen {
            landing_state: i32::MIN,
            ..RunSeen::default()
        };
        let mut update = 0;
        let air_state = plan.air_move.map(|index| self.catalog.moves()[index as usize].state);
        loop {
            update += 1;
            let me = &sandbox.players[SUBJECT];
            let mut mine = ButtonSet::EMPTY;
            if entering {
                match entry.step(me, self.catalog) {
                    Some(held) => mine = held,
                    None => entering = false,
                }
            } else if plan.air_move.is_none() && seen.airborne.is_none() {
                let up = ButtonSet::EMPTY.with(PlayerButton::Up);
                let held = match plan.direction {
                    1 => up.with(PlayerButton::Right),
                    2 => up.with(PlayerButton::Left),
                    _ => up,
                };
                mine = held.relative_to_facing(me.facing.is_left());
            }
            let held: [ButtonSet; PERSON_COUNT] = [mine, ButtonSet::EMPTY];
            sandbox.tick(self.data, held);
            self.player_ticks += sandbox.players.in_use().count() as u32;
            let me = &sandbox.players[SUBJECT];
            let in_the_air = me.state_type() == StateType::Air;
            if in_the_air && seen.airborne.is_none() {
                seen.airborne = Some(update);
            }
            if let Some(state) = air_state {
                if me.state_number() == state && seen.came_out_at.is_none() {
                    seen.came_out_at = Some(update);
                }
            }
            if in_the_air {
                seen.control_aloft |= me.has_control();
            }
            if seen.airborne.is_some() && !in_the_air && seen.touchdown.is_none() {
                seen.touchdown = Some(update);
                seen.landing_state = me.state_number();
                seen.landing_type = type_code(me.state_type());
            }
            if let Some(touchdown) = seen.touchdown {
                if seen.control_after_touchdown.is_none() && me.has_control() {
                    seen.control_after_touchdown = Some(update + 1 - touchdown);
                }
            }
            let landed_and_free = seen.control_after_touchdown.is_some()
                || seen.touchdown.is_some_and(|t| update - t >= MOST_LANDING_TICKS);
            let never_up = seen.airborne.is_none() && update >= MOST_TAKE_OFF_TICKS + 20;
            let never_down = seen.airborne.is_some_and(|a| update - a >= MOST_JUMP_TICKS);
            if landed_and_free || never_up || never_down || update >= MOST_JUMP_TICKS + 2 * MOST_LANDING_TICKS {
                break;
            }
        }
        seen
    }
}

/// Runs everything: each plain jump, then each air attack pressed on a jump up. `mobility_distance`
/// is how far in front the dummy stands; `arcs` the catalog's jumps' take-off and air ticks.
pub(crate) fn rehearse_landings(
    start: &FightState,
    data: &FightData,
    catalog: &MoveCatalog,
    mobility_distance: f64,
    arcs: [Option<(i32, i32)>; JUMP_DIRECTIONS],
) -> LandingFacts {
    let mut prober = Prober {
        start,
        data,
        catalog,
        player_ticks: 0,
        runs: 0,
    };
    let mut facts = LandingFacts {
        rehearsed: true,
        ..LandingFacts::default()
    };
    for (direction, arc) in arcs.iter().enumerate() {
        let dry = prober.run(RunPlan {
            direction,
            dummy_ahead: mobility_distance,
            ..RunPlan::default()
        });
        let mut jump = JumpLanding {
            arc_air_ticks: arc.map_or(-1, |(_, air)| air),
            ..JumpLanding::default()
        };
        let (Some(airborne), touchdown) = (dry.airborne, dry.touchdown) else {
            jump.source = LandingSource::Prior;
            jump.landing_ticks = LANDING_TICKS_PRIOR;
            facts.jumps[direction] = jump;
            continue;
        };
        jump.take_off_ticks = airborne;
        jump.control_aloft = dry.control_aloft;
        let Some(touchdown) = touchdown else {
            jump.source = LandingSource::LeftOut;
            facts.jumps[direction] = jump;
            continue;
        };
        jump.air_ticks = touchdown - airborne;
        jump.landing_state = dry.landing_state;
        jump.landing_state_type = dry.landing_type;
        match dry.control_after_touchdown {
            Some(ticks) if ticks <= MOST_LANDING_TICKS => {
                jump.source = LandingSource::Measured;
                jump.landing_ticks = ticks;
            }
            _ => {
                jump.source = LandingSource::NoControlSeen;
                jump.landing_ticks = MOST_LANDING_TICKS;
            }
        }
        facts.jumps[direction] = jump;
    }
    // Air moves pressed on a jump up, as the attack probe presses them.
    let arc_up = facts.jumps[0];
    for (index, profile) in catalog.moves().iter().enumerate() {
        if profile.stance != Stance::Air || !profile.role.attacks() || catalog.attack_of(profile).is_none() {
            continue;
        }
        let seen = prober.run(RunPlan {
            air_move: Some(index as u16),
            dummy_ahead: mobility_distance,
            ..RunPlan::default()
        });
        let mut landing = AirMoveLanding {
            move_index: index as u16,
            came_out: seen.came_out_at.is_some(),
            arc_air_ticks: arc_up.air_ticks,
            landing_state: i32::MIN,
            ..AirMoveLanding::default()
        };
        let Some(airborne) = seen.airborne else {
            landing.source = LandingSource::Prior;
            facts.air_moves.push(landing);
            continue;
        };
        landing.came_out_at = seen.came_out_at.map_or(i32::MIN, |update| update - airborne);
        landing.control_aloft = seen.control_aloft;
        match seen.touchdown {
            None => landing.source = LandingSource::LeftOut,
            Some(t) => {
                landing.touchdown = t - airborne;
                landing.landing_state = seen.landing_state;
                landing.rides_the_arc =
                    arc_up.source != LandingSource::Prior && landing.touchdown == arc_up.air_ticks && landing.came_out;
                match seen.control_after_touchdown {
                    Some(ticks) if ticks <= MOST_LANDING_TICKS => {
                        landing.source = LandingSource::Measured;
                        landing.landing_ticks = ticks;
                    }
                    _ => {
                        landing.source = LandingSource::NoControlSeen;
                        landing.landing_ticks = MOST_LANDING_TICKS;
                    }
                }
            }
        }
        facts.air_moves.push(landing);
        if prober.player_ticks > LANDING_PLAYER_TICKS {
            break;
        }
    }
    facts.player_ticks = prober.player_ticks;
    facts.runs = prober.runs;
    facts
}
