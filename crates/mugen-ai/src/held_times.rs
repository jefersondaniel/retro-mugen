//! How long an enemy stays held, unable to act: being hit, guarding a hit, or down and getting
//! up. Two things say it, each better than a fixed number:
//!
//! - the computer's own hit, whose files say for how long it holds whoever it hits on the
//!   ground ([`mugen_characters::HitHold`]): [`HitLanded`] keeps when its last one landed on
//!   an enemy and that hold;
//! - what was watched of the enemy ([`HeldTimes`]): for each state it was seen held in, how
//!   many ticks it was from entering the state until it was seen free again. A character lies
//!   down, gets up and is held by a guard for as long as its files say each time, and what was
//!   watched is what its files say, measured on the ticks of the sights themselves.
//!
//! What was watched is learned from the late sights, tick by tick as they are read, and only
//! while the round is fought: what follows a knock-out goes on into the next round.

use mugen_expressions::{MoveType, StateType};

use crate::BodySight;

/// How many of an enemy's states of being held are kept, each with how long it held it: those
/// a fight goes through (being hit standing, crouching and in the air, falling, tripped,
/// bouncing, lying down, getting up, guarding a hit standing, crouching and in the air) are
/// about this many. With no room, the one learned longest ago makes room.
pub const HELD_STATES_KEPT: usize = 16;
/// How many of the states one spell of being held went through are followed, the last ones:
/// a fall goes through five, from being hit in the air to getting up.
pub const STEPS_FOLLOWED: usize = 6;
/// What was watched of a state is the mean of this many sightings, the latest weighing as much
/// as all the ones before it once there are more.
const SIGHTINGS_WEIGHED: u8 = 4;

/// A state an enemy was seen held in, and how many ticks it was from entering it until free.
/// Only states numbered from 0 to [`u16::MAX`] are kept: characters number theirs so.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct HeldState {
    state: u16,
    ticks: u16,
    /// How many spells it was seen in, up to [`SIGHTINGS_WEIGHED`].
    sightings: u8,
}

/// A state the spell of being held under way went through, and how many ticks after the first
/// state followed it was entered.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Step {
    state: u16,
    entered_after: u16,
}

/// What was watched of how long an enemy stays held, state by state, and the spell it is seen
/// in now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HeldTimes {
    /// The states learned, the one learned longest ago first.
    held: [HeldState; HELD_STATES_KEPT],
    states_kept: u8,
    /// The last states of the spell under way, the oldest first, and the tick of the sights the
    /// first of them was entered on.
    steps: [Step; STEPS_FOLLOWED],
    steps_taken: u8,
    first_entered_at: u32,
}

impl HeldTimes {
    /// Takes in `body`, the enemy as it was seen on the tick `seen_at`: a state of being held
    /// it entered is followed, and once it is seen free each state followed is learned with the
    /// ticks from entering it until then. Nothing changes while it is in someone else's states,
    /// as when thrown, or isn't seen. A state's time stands still while a hit pauses whoever is
    /// in it: a state is entered on the tick its time said when it was first seen in it, and seen
    /// in it again it is the same state, not entered again.
    pub fn take_in(&mut self, body: Option<&BodySight>, seen_at: u32) {
        let Some(body) = body.filter(|body| body.in_own_states) else {
            return;
        };
        if is_held(body) {
            if self.followed(body.state).is_none() {
                self.follow(body.state, seen_at.saturating_sub(body.state_time as u32));
            }
            return;
        }
        for index in 0..self.steps_taken as usize {
            let step = self.steps[index];
            let entered_at = self.first_entered_at + step.entered_after as u32;
            let ticks = seen_at.saturating_sub(entered_at).min(u16::MAX as u32) as u16;
            self.learn(step.state, ticks);
        }
        self.steps_taken = 0;
    }

    /// How many ticks after the tick `seen_at` `body`, seen held then, stays held, by what was
    /// watched of the state it is in: 0 or less for one free by then. `None` where it was never
    /// seen held in that state.
    pub fn left_after(&self, body: &BodySight, seen_at: u32) -> Option<i32> {
        let entered_at = self
            .followed(body.state)
            .unwrap_or_else(|| seen_at.saturating_sub(body.state_time as u32));
        let spent = seen_at.saturating_sub(entered_at).min(i32::MAX as u32) as i32;
        Some(self.ticks_from_entering(body.state)? - spent)
    }

    /// When the spell under way entered `state`, where that is the last state it was followed in.
    fn followed(&self, state: i32) -> Option<u32> {
        self.steps[..self.steps_taken as usize]
            .last()
            .filter(|step| step.state as i32 == state)
            .map(|step| self.first_entered_at + step.entered_after as u32)
    }

    /// How many ticks it was watched to stay held from entering `state` until free. `None`
    /// where it was never seen held there.
    pub fn ticks_from_entering(&self, state: i32) -> Option<i32> {
        self.held[..self.states_kept as usize]
            .iter()
            .find(|held| held.state as i32 == state)
            .map(|held| held.ticks as i32)
    }

    /// The spell under way is no longer followed, as between rounds: what was learned is kept.
    pub fn stop(&mut self) {
        self.steps_taken = 0;
    }

    /// Follows `state`, entered on `entered_at`, letting go of the oldest followed when there
    /// is no room. A state no [`HeldState`] keeps isn't followed.
    fn follow(&mut self, state: i32, entered_at: u32) {
        let Ok(state) = u16::try_from(state) else {
            return;
        };
        if self.steps_taken == 0 {
            self.first_entered_at = entered_at;
        }
        if self.steps_taken as usize == STEPS_FOLLOWED {
            self.steps.copy_within(1.., 0);
            self.steps_taken -= 1;
        }
        let after = entered_at.saturating_sub(self.first_entered_at).min(u16::MAX as u32) as u16;
        self.steps[self.steps_taken as usize] = Step {
            state,
            entered_after: after,
        };
        self.steps_taken += 1;
    }

    /// Learns that `state` held it `ticks` from entering it, into the mean of what was seen of
    /// it, which is then the one learned last.
    fn learn(&mut self, state: u16, ticks: u16) {
        let kept = self.states_kept as usize;
        let found = self.held[..kept].iter().position(|held| held.state == state);
        let learned = match found {
            Some(place) => {
                let held = self.held[place];
                let weight = held.sightings as u32;
                // Rounded to the nearest tick.
                let divisor = weight + 1;
                let mean = (held.ticks as u32 * weight + ticks as u32 + divisor / 2) / divisor;
                self.held.copy_within(place + 1..kept, place);
                HeldState {
                    state,
                    ticks: mean as u16,
                    sightings: (held.sightings + 1).min(SIGHTINGS_WEIGHED),
                }
            }
            None if kept == HELD_STATES_KEPT => {
                self.held.copy_within(1.., 0);
                HeldState {
                    state,
                    ticks,
                    sightings: 1,
                }
            }
            None => {
                self.states_kept += 1;
                HeldState {
                    state,
                    ticks,
                    sightings: 1,
                }
            }
        };
        self.held[self.states_kept as usize - 1] = learned;
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.states_kept as u32 | (self.steps_taken as u32) << 8);
        for held in &self.held[..self.states_kept as usize] {
            fold(held.state as u32 | (held.ticks as u32) << 16);
            fold(held.sightings as u32);
        }
        fold(self.first_entered_at);
        for step in &self.steps[..self.steps_taken as usize] {
            fold(step.state as u32 | (step.entered_after as u32) << 16);
        }
    }
}

/// Whether `body` is held: being hit, guarding a hit, or lying down and getting up.
pub fn is_held(body: &BodySight) -> bool {
    body.move_type == MoveType::BeingHit || body.state_type == StateType::LyingDown
}

/// The computer's own last hit on an enemy: the tick it landed and how long its files say it
/// holds whoever it hits on the ground.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HitLanded {
    pub landed_at: u32,
    pub holds_for: i32,
}

impl HitLanded {
    /// The same as of `tick`: how many ticks ago it landed.
    pub fn as_of(self, tick: u32) -> OwnHit {
        OwnHit {
            landed_ago: tick.saturating_sub(self.landed_at).min(i32::MAX as u32) as i32,
            holds_for: self.holds_for,
        }
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.landed_at);
        fold(self.holds_for as u32);
    }
}

/// The computer's own last hit on the enemy read, as of now ([`HitLanded::as_of`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OwnHit {
    pub landed_ago: i32,
    pub holds_for: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    const HIT_STANDING: i32 = 5000;
    const LYING: i32 = 5110;
    const GETTING_UP: i32 = 5120;

    fn body(state: i32, state_type: StateType, move_type: MoveType, state_time: u16) -> BodySight {
        BodySight {
            state,
            state_type,
            move_type,
            state_time,
            in_own_states: true,
            ..BodySight::default()
        }
    }

    fn standing() -> BodySight {
        body(0, StateType::Standing, MoveType::Idle, 0)
    }

    /// Lying down from the tick `from` for 60 ticks, getting up for 20, free 80 ticks after it:
    /// seen on each of those ticks.
    fn a_rise(held: &mut HeldTimes, from: u32) {
        for tick in from..from + 60 {
            held.take_in(
                Some(&body(LYING, StateType::LyingDown, MoveType::Idle, (tick - from) as u16)),
                tick,
            );
        }
        for tick in from + 60..from + 80 {
            let state_time = (tick - from - 60) as u16;
            held.take_in(
                Some(&body(GETTING_UP, StateType::LyingDown, MoveType::Idle, state_time)),
                tick,
            );
        }
        held.take_in(Some(&standing()), from + 80);
    }

    #[test]
    fn each_state_a_spell_went_through_is_learned_with_the_ticks_from_entering_it_until_free() {
        let mut held = HeldTimes::default();
        assert_eq!(held.ticks_from_entering(LYING), None);
        a_rise(&mut held, 100);
        assert_eq!(held.ticks_from_entering(LYING), Some(80));
        assert_eq!(held.ticks_from_entering(GETTING_UP), Some(20));
        // Seen only now and then, it is the same: a state is entered when its time says.
        let mut seldom = HeldTimes::default();
        seldom.take_in(Some(&body(LYING, StateType::LyingDown, MoveType::Idle, 30)), 130);
        seldom.take_in(Some(&body(GETTING_UP, StateType::LyingDown, MoveType::Idle, 5)), 165);
        seldom.take_in(Some(&standing()), 185);
        assert_eq!(seldom.ticks_from_entering(LYING), Some(85));
        assert_eq!(seldom.ticks_from_entering(GETTING_UP), Some(25));
    }

    #[test]
    fn what_was_watched_is_a_mean_and_a_spell_cut_off_teaches_nothing() {
        let mut held = HeldTimes::default();
        for (from, hit_for) in [(0, 10), (100, 20)] {
            for tick in from..from + hit_for {
                held.take_in(
                    Some(&body(
                        HIT_STANDING,
                        StateType::Standing,
                        MoveType::BeingHit,
                        (tick - from) as u16,
                    )),
                    tick,
                );
            }
            held.take_in(Some(&standing()), from + hit_for);
        }
        assert_eq!(held.ticks_from_entering(HIT_STANDING), Some(15));
        // A round ends with it down: the spell is let go of, and the next round's first tick
        // free says nothing of it.
        held.take_in(Some(&body(LYING, StateType::LyingDown, MoveType::Idle, 0)), 300);
        held.stop();
        held.take_in(Some(&standing()), 900);
        assert_eq!(held.ticks_from_entering(LYING), None);
    }

    /// A hit pauses whoever it hits: the time of the state it is in stands still, and the state
    /// is the one entered when first seen in it.
    #[test]
    fn a_state_whose_time_stands_still_in_a_pause_is_entered_once() {
        let mut held = HeldTimes::default();
        let hit = |state_time| body(HIT_STANDING, StateType::Standing, MoveType::BeingHit, state_time);
        // Paused for 8 ticks on its first, then 12 more.
        for tick in 0..8 {
            held.take_in(Some(&hit(0)), tick);
        }
        for tick in 8..20 {
            held.take_in(Some(&hit((tick - 7) as u16)), tick);
        }
        assert_eq!(held.left_after(&hit(5), 12), None, "not watched to its end yet");
        held.take_in(Some(&standing()), 20);
        assert_eq!(held.ticks_from_entering(HIT_STANDING), Some(20));
        // Seen again 10 ticks into the next, 4 of them paused: 10 more after the tick seen.
        held.take_in(Some(&hit(0)), 100);
        held.take_in(Some(&hit(6)), 110);
        assert_eq!(held.left_after(&hit(6), 110), Some(10));
    }

    #[test]
    fn the_state_learned_longest_ago_makes_room_for_a_new_one() {
        let mut held = HeldTimes::default();
        let once = |held: &mut HeldTimes, state: i32, from: u32| {
            held.take_in(Some(&body(state, StateType::Standing, MoveType::BeingHit, 0)), from);
            held.take_in(Some(&standing()), from + 10);
        };
        for state in 1..=HELD_STATES_KEPT as i32 {
            once(&mut held, state, state as u32 * 100);
        }
        // The first is learned again: the second is now the one learned longest ago.
        once(&mut held, 1, 5000);
        once(&mut held, HELD_STATES_KEPT as i32 + 1, 6000);
        assert_eq!(held.ticks_from_entering(HELD_STATES_KEPT as i32 + 1), Some(10));
        assert_eq!(held.ticks_from_entering(1), Some(10));
        assert_eq!(held.ticks_from_entering(2), None);
        let kept = (1..=HELD_STATES_KEPT as i32 + 1)
            .filter(|state| held.ticks_from_entering(*state).is_some())
            .count();
        assert_eq!(kept, HELD_STATES_KEPT);
    }
}
