//! Looking into a mode: what a rehearsal does once a move that hits nothing has left its
//! player somewhere it stays, or standing free with a variable changed.
//!
//! The fight is kept as it was when that was seen, and each thing is tried from there. For a
//! mode told by a state: each direction held for a moment, then the moves whose triggers name
//! one of its states, then those that didn't come out before. For one told by a variable:
//! walking forward, the moves that didn't come out before, and a hit of an attack that was
//! already measured, to compare. Last, nothing is held for as long as the mode is watched to
//! last.
//!
//! What was seen decides whether it is a mode at all. A pose and a counter look like one, and
//! a mode that isn't one is worse than a mode missed: it is kept only when something changed
//! for whoever plays the character. A move came out that didn't before, a direction moved its
//! player, a hit took more or less, it walked faster or slower, or its attack or defence
//! multiplier was another.

use mugen_characters::{
    ModeEnding, ModeMove, ModeSign, MoveMode, RehearsedMove, Steering, MODE_DRAIN_TICKS, MODE_SCALE_WHOLE, MOST_MODES,
    MOST_MODE_MOVES,
};
use mugen_expressions::cell;

use super::mobility_probe::{MobilityEnd, MobilityKind, MobilityProbe};
use super::mode_watch::{ModeWatch, WatchEnd};
use super::move_probe::{DummyHolds, MoveProbe, ProbeEnd, ProbeKind, SUBJECT};
use super::steer_probe::{LastingEnd, LastingProbe, SteerDirection, SteerEnd, SteerProbe};
use super::{From, HitTry, Run, Running, MOBILITY_DISTANCE_DIVISOR, MOST_ATTACK_TICKS, MOST_MOVEMENT_TICKS};
use mugen_fight::Player;

/// How many moves that left their player looking as if in a mode are looked into, of one
/// character: each costs some hundreds of ticks, and most characters have none.
const MOST_MODE_CANDIDATES: u32 = 6;
/// The most moves tried in one mode.
const MOST_MODE_TRIES: usize = 16;
/// For how long a mode is watched to last with nothing held, once everything else was tried.
const MODE_LASTING_TICKS: i32 = 120;
/// A player this far above where it stood, in game units, rests off the floor.
const OFF_THE_FLOOR: f64 = 1.0;
/// A hit, or a multiplier, that differs from the plain one by more than this many
/// [`MODE_SCALE_WHOLE`]ths is another: a sixteenth, past what rounding gives.
const SCALE_TOLERANCE: i32 = MODE_SCALE_WHOLE / 16;
/// A walk that differs from the plain one by more than one part in this many is another.
const WALK_TOLERANCE_PARTS: i32 = 8;

/// What is tried next in a mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// Holding the direction at this place of [`SteerDirection::ALL`].
    Steer(u8),
    Walk,
    /// The moves from this place of the catalog on: in the first pass those whose triggers
    /// name the mode, in the second those that didn't come out before.
    Try {
        second_pass: bool,
        next: u16,
    },
    Hit,
    Lasting,
    Over,
}

/// A mode being looked into.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Survey {
    mode: MoveMode,
    step: Step,
    tries: usize,
    /// Whether anything was seen to change for whoever plays the character.
    matters: bool,
    /// For how many ticks its player had been in the mode when it was found, and the power
    /// it had spent since it stood ready.
    ticks_in_it: i32,
    spent_by_then: i32,
    /// What the attack whose hit is compared takes in the plain condition.
    plain_damage: i32,
}

/// `mine` in [`MODE_SCALE_WHOLE`]ths of `plain`.
fn scale_of(mine: f32, plain: f32) -> i32 {
    if plain > 0.0 {
        (mine as f64 / plain as f64 * MODE_SCALE_WHOLE as f64).round() as i32
    } else {
        MODE_SCALE_WHOLE
    }
}

/// Whether `scale` is another than the plain one.
fn is_another(scale: i32) -> bool {
    (scale - MODE_SCALE_WHOLE).abs() > SCALE_TOLERANCE
}

/// Whether `me`, in its own states, shows `sign`.
fn shows(sign: &ModeSign, me: &Player) -> bool {
    let variables = &me.cells[cell::FIRST_VARIABLE..cell::FIRST_VARIABLE + cell::VARIABLE_COUNT];
    me.state_owner == me.character && sign.shows(me.state_number(), variables, &me.float_variables)
}

/// Whether two signs tell the same mode: a state in common, or the same variable.
fn same_mode(one: &ModeSign, other: &ModeSign) -> bool {
    match (one, other) {
        (ModeSign::Variable { index: mine, .. }, ModeSign::Variable { index: theirs, .. }) => mine == theirs,
        (ModeSign::FloatVariable { index: mine, .. }, ModeSign::FloatVariable { index: theirs, .. }) => mine == theirs,
        _ => one.states().iter().any(|state| other.shows_in_state(*state)),
    }
}

impl Run<'_> {
    /// Starts watching what the move at `index`, which hits nothing and has just been tried,
    /// left its player in. `end` is how trying it ended.
    pub(super) fn start_watch(&mut self, index: u16, end: ProbeEnd) {
        let room = self.measurements.modes.len() < MOST_MODES
            && self.measurements.counters.mode_candidates < MOST_MODE_CANDIDATES;
        if room {
            *self.running = Some(Running::Watch(ModeWatch::start(
                index,
                end.move_ticks,
                end.entered_height,
            )));
        }
    }

    /// The watch after a move is over: one that left its player as it was is done with, and
    /// one that didn't is looked into, from the fight as it is now.
    pub(super) fn watch_ended(&mut self, watch: ModeWatch, end: WatchEnd) {
        let WatchEnd::Candidate(sign) = end else {
            return;
        };
        // Another move that leads to a mode already found leads there too, and no more; one
        // that leads to a pose already looked into leads to that pose.
        let found_before = self.measurements.modes.iter().any(|mode| same_mode(&mode.sign, &sign));
        let dismissed_before = sign.states().iter().any(|state| self.dismissed_states.contains(state));
        if found_before || dismissed_before {
            return;
        }
        self.measurements.counters.mode_candidates += 1;
        match self.mode_start.as_mut() {
            Some(mode_start) => mode_start.clone_from(self.sandbox),
            None => *self.mode_start = Some(self.sandbox.clone()),
        }
        let me = &self.sandbox.players[SUBJECT];
        let stood = &self.start.players[SUBJECT];
        let since_the_move = watch.entered_for() + watch.ticks();
        // A state it rests in says how long it has been there, which after the state's first
        // tick is 1 already; standing free again, it has been in the mode since the move gave
        // it back.
        let ticks_in_it = if sign.replaces_moves() {
            (me.time() - 1).clamp(0, since_the_move)
        } else {
            watch.ticks()
        };
        let height = stood.position.y - me.position.y;
        let attack_scale = scale_of(me.attack.attack_multiplier, stood.attack.attack_multiplier);
        let defence_scale = scale_of(me.get_hit.defence_multiplier, stood.get_hit.defence_multiplier);
        *self.survey = Some(Survey {
            mode: MoveMode {
                entered_by: watch.index(),
                sign,
                enter_ticks: since_the_move - ticks_in_it,
                power_spent: 0,
                control: me.has_control(),
                airborne: height >= OFF_THE_FLOOR,
                height: height as i32,
                rise: height as i32 - watch.entered_height(),
                steering: Steering::default(),
                walk_forward: None,
                moves: Vec::new(),
                left_by: None,
                leave_ticks: 0,
                damage_scale: None,
                attack_scale,
                defence_scale,
                ending: ModeEnding::Outlasts { ticks: ticks_in_it },
                power_drain: 0,
            },
            step: Step::Steer(0),
            tries: 0,
            matters: is_another(attack_scale) || is_another(defence_scale),
            ticks_in_it,
            spent_by_then: (stood.power() - me.power()).max(0),
            plain_damage: 0,
        });
    }

    /// Starts on the next thing to try in the mode being looked into. False once there is
    /// nothing left to try, or no allowance for it: the mode is then kept, or dropped.
    pub(super) fn survey_on(&mut self) -> bool {
        loop {
            let Some(survey) = self.survey.as_ref() else {
                return false;
            };
            if !self.has_allowance() {
                self.finish_survey();
                return false;
            }
            let sign = survey.mode.sign;
            let step = survey.step;
            let next_step = |run: &mut Self, step: Step| {
                if let Some(survey) = run.survey.as_mut() {
                    survey.step = step;
                }
            };
            match step {
                Step::Steer(place) if sign.replaces_moves() && (place as usize) < SteerDirection::ALL.len() => {
                    next_step(self, Step::Steer(place + 1));
                    self.put_back_to(From::Mode, None);
                    let me = &self.sandbox.players[SUBJECT];
                    let probe = SteerProbe::start(SteerDirection::ALL[place as usize], sign, me);
                    *self.running = Some(Running::Steer(probe));
                    return true;
                }
                Step::Steer(_) if sign.replaces_moves() => next_step(
                    self,
                    Step::Try {
                        second_pass: false,
                        next: 0,
                    },
                ),
                Step::Steer(_) => next_step(self, Step::Walk),
                Step::Walk => {
                    next_step(
                        self,
                        Step::Try {
                            second_pass: true,
                            next: 0,
                        },
                    );
                    let away = self.data.game_width as f64 / MOBILITY_DISTANCE_DIVISOR;
                    self.put_back_to(From::Mode, Some(away));
                    let probe = MobilityProbe::start(MobilityKind::WalkForward, &self.sandbox.players[SUBJECT]);
                    *self.running = Some(Running::ModeWalk(probe));
                    return true;
                }
                Step::Try { second_pass, next } => match self.next_to_try(second_pass, next) {
                    Some(index) => {
                        next_step(
                            self,
                            Step::Try {
                                second_pass,
                                next: index + 1,
                            },
                        );
                        self.start_try(index, sign);
                        return true;
                    }
                    None if second_pass => next_step(self, Step::Hit),
                    None => next_step(
                        self,
                        Step::Try {
                            second_pass: true,
                            next: 0,
                        },
                    ),
                },
                Step::Hit => {
                    next_step(self, Step::Lasting);
                    if !sign.replaces_moves() && self.start_compared_hit() {
                        return true;
                    }
                }
                // What changed nothing so far is no mode, however long it lasts.
                Step::Lasting if !survey.matters => next_step(self, Step::Over),
                Step::Lasting => {
                    next_step(self, Step::Over);
                    self.put_back_to(From::Mode, None);
                    let probe = LastingProbe::start(sign, &self.sandbox.players[SUBJECT], MODE_LASTING_TICKS);
                    *self.running = Some(Running::Lasting(probe));
                    return true;
                }
                Step::Over => {
                    self.finish_survey();
                    return false;
                }
            }
        }
    }

    /// The next move from `from` on that is worth trying in the mode: in the first pass one
    /// whose triggers name a state the mode is told by, in the second one that didn't come
    /// out in the plain condition and wasn't tried in the first.
    fn next_to_try(&self, second_pass: bool, from: u16) -> Option<u16> {
        let survey = self.survey.as_ref()?;
        if survey.tries >= MOST_MODE_TRIES || survey.mode.moves.len() >= MOST_MODE_MOVES {
            return None;
        }
        let sign = &survey.mode.sign;
        let moves = self.catalog.moves();
        (from..moves.len() as u16).find(|index| {
            let profile = &moves[*index as usize];
            let names_the_mode = self.catalog.ways_of(profile).iter().any(|way| {
                let allows = |state: &i32| self.catalog.way_allows_state(way, *state);
                way.allowed_count > 0 && sign.states().iter().any(allows)
            });
            let did_not_come_out = self.measurements.outcome_of(*index) == RehearsedMove::DidNotComeOut;
            if second_pass {
                did_not_come_out && !names_the_mode
            } else {
                names_the_mode
            }
        })
    }

    /// Starts trying the move at `index` in the mode `sign` tells.
    fn start_try(&mut self, index: u16, sign: ModeSign) {
        if let Some(survey) = self.survey.as_mut() {
            survey.tries += 1;
        }
        let profile = self.catalog.moves()[index as usize];
        let attacks = profile.attack.is_some() && profile.role.attacks();
        let (kind, most_ticks) = if attacks {
            (ProbeKind::Attack, MOST_ATTACK_TICKS)
        } else {
            (ProbeKind::Movement, MOST_MOVEMENT_TICKS)
        };
        let probe = if sign.replaces_moves() {
            self.put_back_to(From::Mode, None);
            MoveProbe::start_in_mode(self.sandbox, self.catalog, index, kind, sign, most_ticks)
        } else {
            // Its player stands free: the move is made as any is, from as near as it asks.
            let distance = self
                .nearness_asked_by(&profile)
                .map(|within| self.touching_distance() + within as f64 / 2.0);
            self.put_back_to(From::Mode, distance);
            MoveProbe::start(self.sandbox, self.catalog, index, kind, DummyHolds::Nothing, most_ticks)
        };
        *self.running = Some(Running::ModeTry(probe));
    }

    /// Starts on a hit to compare with the plain one: the first attack of the catalog whose
    /// hit landed and was measured, from where it landed. False when there is none.
    fn start_compared_hit(&mut self) -> bool {
        let moves = self.catalog.moves();
        let landed = (0..moves.len()).find_map(|index| {
            let HitTry::Landed { distance } = self.hit_tries[index] else {
                return None;
            };
            let damage = self.measurements.attack_in_state(moves[index].state)?.damage?;
            (damage > 0).then_some((index as u16, distance, damage))
        });
        let Some((index, distance, damage)) = landed else {
            return false;
        };
        if let Some(survey) = self.survey.as_mut() {
            survey.plain_damage = damage;
        }
        self.put_back_to(From::Mode, Some(distance.unwrap_or(self.starting_distance())));
        let probe = MoveProbe::start(
            self.sandbox,
            self.catalog,
            index,
            ProbeKind::Attack,
            DummyHolds::Nothing,
            MOST_ATTACK_TICKS,
        );
        *self.running = Some(Running::ModeHit(probe));
        true
    }

    pub(super) fn steer_ended(&mut self, end: SteerEnd) {
        let Some(survey) = self.survey.as_mut() else {
            return;
        };
        let steering = &mut survey.mode.steering;
        match end.direction {
            SteerDirection::Forward => steering.forward = end.speed,
            SteerDirection::Back => steering.back = end.speed,
            SteerDirection::Up => steering.up = end.speed,
            SteerDirection::Down => steering.down = end.speed,
        }
        for state in &end.states[..end.state_count as usize] {
            survey.mode.sign.add_state(*state);
        }
        survey.matters |= end.speed > 0;
    }

    pub(super) fn mode_walk_ended(&mut self, end: MobilityEnd) {
        let (Some(survey), MobilityEnd::Walk(speed)) = (self.survey.as_mut(), end) else {
            return;
        };
        survey.mode.walk_forward = Some(speed);
        let plain = self.measurements.mobility.walk_forward;
        survey.matters |= plain.is_some_and(|plain| (speed - plain).abs() * WALK_TOLERANCE_PARTS > plain.abs());
    }

    /// A move was tried in the mode: one that came out is one of the mode's, and what it was
    /// seen to hit with is kept when the plain condition never showed it.
    pub(super) fn mode_try_ended(&mut self, index: u16, end: ProbeEnd) {
        if !end.came_out {
            return;
        }
        let profile = self.catalog.moves()[index as usize];
        let plain = self.measurements.outcome_of(index);
        let measured_before = self.measurements.attack_in_state(profile.state).is_some();
        let Some(survey) = self.survey.as_mut() else {
            return;
        };
        let still_in_it = shows(&survey.mode.sign, &self.sandbox.players[SUBJECT]);
        // What didn't come out before, or is only made after something a rehearsal doesn't
        // set up, is made by the mode.
        let unlocked = matches!(plain, RehearsedMove::DidNotComeOut | RehearsedMove::FollowsAnother);
        let attacks = profile.attack.is_some() && profile.role.attacks();
        survey.mode.moves.push(ModeMove {
            move_index: index,
            leaves: !still_in_it,
            unlocked,
            seen: attacks.then_some(end.measurement),
        });
        survey.matters |= unlocked || survey.mode.sign.replaces_moves();
        if !still_in_it && !profile.role.attacks() && survey.mode.left_by.is_none() {
            survey.mode.left_by = Some(index);
            survey.mode.leave_ticks = end.measurement.control_back.unwrap_or(end.move_ticks);
        }
        if attacks && !measured_before {
            self.keep_attack(end.measurement);
        }
    }

    pub(super) fn mode_hit_ended(&mut self, _index: u16, end: ProbeEnd) {
        let (Some(survey), Some(damage)) = (self.survey.as_mut(), end.measurement.damage) else {
            return;
        };
        if survey.plain_damage > 0 {
            let scale = damage * MODE_SCALE_WHOLE / survey.plain_damage;
            survey.mode.damage_scale = Some(scale);
            survey.matters |= is_another(scale);
        }
    }

    pub(super) fn lasting_ended(&mut self, end: LastingEnd) {
        let Some(survey) = self.survey.as_mut() else {
            return;
        };
        let mode = &mut survey.mode;
        mode.power_drain = end.power_drain;
        mode.ending = match end.over_after {
            Some(ticks) => ModeEnding::ByItself {
                ticks: survey.ticks_in_it + ticks,
            },
            None => {
                mode.steering.sinks = end.sinks;
                ModeEnding::Outlasts {
                    ticks: survey.ticks_in_it + end.ticks,
                }
            }
        };
    }

    /// Done with the mode being looked into: kept when something was seen to change in it,
    /// and dropped as a pose or a counter when nothing was.
    fn finish_survey(&mut self) {
        let Some(survey) = self.survey.take() else {
            return;
        };
        if !survey.matters {
            // Whatever else leaves the character like this leaves it in no mode either.
            self.restless.dismiss(&survey.mode.sign);
            self.dismissed_states.extend_from_slice(survey.mode.sign.states());
            return;
        }
        if self.measurements.modes.len() >= MOST_MODES {
            return;
        }
        let mut mode = survey.mode;
        // What it took while it lasted isn't what entering it took.
        let drained = mode.power_drain * survey.ticks_in_it / MODE_DRAIN_TICKS;
        mode.power_spent = (survey.spent_by_then - drained).max(0);
        mode.moves.sort_by_key(|kept| kept.move_index);
        self.measurements.modes.push(mode);
    }
}
