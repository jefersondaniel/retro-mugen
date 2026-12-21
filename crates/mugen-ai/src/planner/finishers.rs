//! A finishing move, weighed as any move is, with what its character's rehearsal measured of it
//! in the place of what is estimated.
//!
//! While the opponent is seen held in a finishing window ([`SeenWindow`](crate::SeenWindow)),
//! a move of its own catalog's that its rehearsal measured to be entered there, from where it
//! stands, and the opponent to die after, is the same candidate as ever: found by the same
//! shortlist, made by a way the same verdict lets it press, priced by the same weighing. Only
//! its numbers are the measurement's: it comes out from within its way's band as surely as it
//! did there, its state is entered as many ticks after its first button as it was, and what it
//! deals is all of the opponent's bar, the round's end, which is the most any outcome deals,
//! whatever the opponent does, since it is held. Its way is held to what any pressed way is
//! held to, from one place ([`Planner::finisher_press`]): the power it asks, the states it is
//! made from, the verdict, its player's control and stance, and its state entered before the
//! window ends. A move with a finisher that can't be set about so isn't set about at all while
//! the window is seen.
//!
//! Where it is priced so is where it was measured to work ([`Planner::works_from_here`]). A way
//! that asks a distance was tried from the middle of the band it asks and, having killed there,
//! from its far edge: it is priced within that band when it killed from the far edge too, or
//! when the far edge wasn't tried, and no farther than the middle when it fell short there. A way that asks none was tried from
//! where the two stood and, when that changed nothing, touching: it is priced no farther than
//! where it was kept from, nearer than that taken to work as well, what reaches farther reaching
//! nearer. One that changed nothing from where they stood and worked touching is a finisher only
//! touching.
//!
//! With none of them pressable from where its player stands for distance alone, the range it
//! would rather be at is the one the nearest was pressed from, in or out: what walking and
//! stepping back are weighed by.

use mugen_characters::{MeasuredFinisher, MoveProfile, MoveWay, Stance};
use mugen_expressions::StateType;
use mugen_states::DistanceMeasure;

use super::{Planner, Prospect, CROUCH_TICKS, SURE};
use crate::contact::ContactGuess;
use crate::exchange::{Mine, NEVER};
use crate::recent_starts::AttackStart;
use crate::{Preparation, SeenWindow, WHOLE_LIFE};

/// How much farther than a finisher was measured to work from it is still taken to work, in game
/// units: what rounding the kept distance and a tick of either body's drift may take.
const MEASURED_REACH_LEEWAY: i32 = 4;

/// A finisher of the window seen that can be set about now, distance apart.
struct FinisherPress<'a> {
    finisher: &'a MeasuredFinisher,
    way: &'a MoveWay,
    preparation: Preparation,
    /// Ticks from now until its state is entered.
    enters_in: i32,
}

impl Planner<'_> {
    /// The move at `index`, of `profile`, as a finisher of the window seen: `None` when it is no
    /// finisher of it, `Some(None)` when it is one that can't be set about from here now.
    pub(super) fn finishing(&self, index: u16, profile: &MoveProfile) -> Option<Option<Prospect>> {
        let window = self.situation.window?;
        let finisher = self.finisher_of(window.state, index)?;
        let Some(press) = self.finisher_press(window, finisher, profile) else {
            return Some(None);
        };
        if !self.works_from_here(press.finisher, press.way) {
            return Some(None);
        }
        let FinisherPress {
            finisher,
            preparation,
            enters_in,
            ..
        } = press;
        let crouch = enters_in - finisher.entered_after as i32;
        let prospect = Prospect {
            index,
            preparation,
            mine: Mine {
                lands_in: enters_in,
                free_in: enters_in,
                prepared_in: crouch,
                grounded_for: NEVER,
                ..Mine::default()
            },
            reaches: SURE,
            // No guess of its touching is made: a window's knockout is no lesson in how its
            // reach fares, which may take the opponent's life without touching it at all.
            guess: ContactGuess::default(),
            damage: WHOLE_LIFE,
            guard_damage: WHOLE_LIFE,
            startup: finisher.entered_after as i32,
            after_startup: 0,
            recovery: 0,
            low: false,
            from_the_air: false,
            throw: false,
            fired: false,
            reaches_up: false,
            power_cost: profile.power_cost,
            uncertainty: 0,
            complex: profile.frame_count > 1,
            untried: false,
            measured: true,
            travel: 0,
            moving: None,
            start: Some(AttackStart {
                state: profile.state,
                ranged: false,
            }),
            landing_priced_apart: None,
            touch_given: None,
            finishing: true,
        };
        Some(Some(prospect))
    }

    /// The finisher of the window `state` the move at `index` was measured to be: entered there,
    /// and the opponent dying after.
    fn finisher_of(&self, state: i32, index: u16) -> Option<&MeasuredFinisher> {
        let finisher = self.mine.finishing_windows().finisher(state, index)?;
        finisher.opponent_died_after.is_some().then_some(finisher)
    }

    /// `finisher`, of the move `profile`, as it can be set about now in `window`, distance
    /// apart: by the way that names the window, which has to pass what any way pressed passes
    /// (the power it asks, the state its player is in, the verdict on its conditions, control),
    /// pressed on the ground as it was measured, its state entered before the window ends.
    /// `None` when it can't be.
    fn finisher_press<'a>(
        &self,
        window: SeenWindow,
        finisher: &'a MeasuredFinisher,
        profile: &MoveProfile,
    ) -> Option<FinisherPress<'a>>
    where
        Self: 'a,
    {
        let me = &self.situation.me;
        let way = self.mine.ways_of(profile).get(finisher.way as usize)?;
        let may_press = me.power >= way.least_power
            && self.mine.way_allows_state(way, me.body.state)
            && self.verdicts.may_press(self.mine, way)
            && me.control
            && way.control != Some(false);
        let in_the_air = me.body.state_type == StateType::Air;
        if !may_press || in_the_air || profile.stance == Stance::Air {
            return None;
        }
        let preparation =
            if way.state_types.contains(me.body.state_type) || way.state_types.contains(StateType::Standing) {
                Preparation::None
            } else if way.state_types.contains(StateType::Crouching) {
                Preparation::Crouch
            } else {
                return None;
            };
        let crouch = if preparation == Preparation::Crouch {
            self.mine.mobility().crouch_ticks.unwrap_or(CROUCH_TICKS)
        } else {
            0
        };
        let enters_in = crouch + finisher.entered_after as i32;
        (enters_in < window.ticks_left).then_some(FinisherPress {
            finisher,
            way,
            preparation,
            enters_in,
        })
    }

    /// Whether the opponent's body is as far as `way` asks, from here: between the least and the
    /// most it asks, as a body's front is from the other's, or as an axis is from the other's.
    fn within_the_band_of(&self, way: &MoveWay) -> bool {
        let distance = match way.distance_measure {
            DistanceMeasure::BetweenBodies => self.body_distance_from_here(),
            DistanceMeasure::BetweenAxes => self.situation.gap,
        };
        way.opponent_beyond.is_none_or(|least| distance > least)
            && way.opponent_within.is_none_or(|most| distance < most)
    }

    /// Whether `finisher`, made by `way`, works from where the two stand: within the band `way`
    /// asks when it asks one, and no farther than it was pressed from when it was found to fall
    /// short of that band; with no band, no farther than it was measured to work from. Each
    /// distance as it was kept.
    fn works_from_here(&self, finisher: &MeasuredFinisher, way: &MoveWay) -> bool {
        let near_enough = |from_here: i32| from_here <= finisher.pressed_at as i32 + MEASURED_REACH_LEEWAY;
        if !Self::asks_a_distance(way) {
            return near_enough(self.body_distance_from_here());
        }
        let from_here = match way.distance_measure {
            DistanceMeasure::BetweenBodies => self.body_distance_from_here(),
            DistanceMeasure::BetweenAxes => self.situation.gap,
        };
        self.within_the_band_of(way) && (!finisher.falls_short_of_its_band || near_enough(from_here))
    }

    fn asks_a_distance(way: &MoveWay) -> bool {
        way.opponent_beyond.is_some() || way.opponent_within.is_some()
    }

    /// How the distance a finisher of `way` was pressed from was kept: as the way's own condition
    /// reads distance when it asks one, between the bodies' fronts when it asks none.
    fn measure_of(way: &MoveWay) -> DistanceMeasure {
        if Self::asks_a_distance(way) {
            way.distance_measure
        } else {
            DistanceMeasure::BetweenBodies
        }
    }

    /// How far apart the two bodies' fronts are, as a way's distance counts them.
    fn body_distance_from_here(&self) -> i32 {
        let situation = self.situation;
        situation.gap - situation.me.size.front as i32 - situation.their_front
    }

    /// The gap between axes the player would rather be at for a finisher of the window seen,
    /// when none can be pressed from here: the one the nearest of those that could be set about
    /// but for the distance was pressed from, its distance read as its way reads it. `None` with
    /// no window seen, with a finisher pressable from here, or with none that could be.
    pub(super) fn finishing_gap(&self) -> Option<i32> {
        let window = self.situation.window?;
        let windows = self.mine.finishing_windows();
        let measured = windows.window(window.state)?;
        let situation = self.situation;
        let mut nearest: Option<i32> = None;
        for finisher in windows.finishers_of(measured) {
            if finisher.opponent_died_after.is_none() {
                continue;
            }
            let Some(profile) = self.mine.moves().get(finisher.move_index as usize) else {
                continue;
            };
            let Some(press) = self.finisher_press(window, finisher, profile) else {
                continue;
            };
            if self.works_from_here(finisher, press.way) {
                return None;
            }
            let axes = match Self::measure_of(press.way) {
                DistanceMeasure::BetweenBodies => {
                    finisher.pressed_at as i32 + situation.me.size.front as i32 + situation.their_front
                }
                DistanceMeasure::BetweenAxes => finisher.pressed_at as i32,
            };
            let nearer = nearest.is_none_or(|kept| (axes - situation.gap).abs() < (kept - situation.gap).abs());
            if nearer {
                nearest = Some(axes);
            }
        }
        nearest
    }
}
