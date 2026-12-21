//! [`FallRecovery`]: the reflex that gets a computer player back on its feet out of a fall.
//!
//! A character's catalog says how it gets out of a fall, when its files spell that out
//! ([`RecoveryRoute`](mugen_characters::RecoveryRoute)): by a command, near the ground or in
//! the air. While its own player falls, a computer player presses that command's buttons as
//! a person does, over and over, without knowing whether this fall can be recovered from: the
//! press costs nothing when the fight says no. It decides nothing. It reads its own player's
//! state and nothing of the opponent, and a character with no route is never pressed for.
//!
//! How soon is its level's ([`Difficulty`]), and how often is its level's at most: whoever
//! runs the reflex says in how many falls of a hundred it presses, which a player that
//! learns lowers while recovering costs it more than staying down
//! ([`FallCosts`](crate::FallCosts)). Each fall draws from the player's
//! own random numbers: whether it presses at all, how late it starts, and, for a character
//! that has both ways, whether it presses as soon as it may, which recovers in the air, or
//! waits for the floor, which lands it on its feet.
//!
//! No fall is pressed in before what led to it is there to choose by: whoever runs the reflex
//! says on each tick whether the first hit of the spell its player fell in is known to it by
//! now ([`OwnEvents`](crate::OwnEvents)). Someone knocked off their feet presses once they
//! have taken in that they were hit, and a fall that is over before that is over unpressed.
//! Once it may press, when it does is timed as it always was.
//!
//! For the floor it times one press, as someone does who knows the fall: on the last tick
//! before its player reaches the floor. How near the floor a character lets a fall be
//! recovered from is its files' to say and isn't read; whatever it is, the last tick above
//! the floor is the nearest there is, and a press a few ticks sooner, with the rest that
//! follows a press, is past by the time a fast fall comes within a narrow reach.

use mugen_characters::{RecoveryRoute, RecoveryWay};
use mugen_input::ButtonSet;
use mugen_random::Random;

use crate::fall_costs::{FallChoice, Ways};
use crate::{BodySight, Difficulty, OwnSight, MOTION_FRACTION};

/// How many ticks nothing is held between two presses of a recovery's buttons: with a press
/// of one tick that is ten presses a second, about as fast as a person presses two buttons at
/// once over and over.
const REST_TICKS: u32 = 5;
/// Where a fall that was recovered from was left to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Recovered {
    /// Near the ground, landing on its feet.
    Ground,
    InTheAir,
}

/// What a tick of the reflex came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FallStep {
    /// What to hold for it, with forward and back as its player faces.
    pub held: ButtonSet,
    /// A fall began that its character has a way out of.
    pub began: bool,
    /// The fall's first press went in on this tick.
    pub tried: bool,
    /// Its player is seen out of the fall in a state of recovering.
    pub recovered: Option<Recovered>,
    /// Its player is in a fall its character has a way out of, and what was chosen for the
    /// fall so far: to leave it be, or a press that went in, for the ground or in the air.
    pub falling: bool,
    pub choice: FallChoice,
}

/// The reflex, between two ticks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FallRecovery {
    /// Its player was in a fall its character has a way out of, on the last tick.
    falling: bool,
    /// What was drawn for the fall: whether it presses at all, from which tick of the fall,
    /// and whether it waits for the floor to come near.
    tries: bool,
    starts_at: u16,
    waits_for_the_ground: bool,
    /// Whether a press went in during this fall.
    pressed: bool,
    /// Where it is in a press and the rest after it, in ticks.
    cycle_tick: u16,
    /// How long its player had been falling on the last tick, which is how falling again is
    /// told from falling still.
    fall_time: u16,
    /// How fast its player was coming down on the last tick of the fall, as its own sight
    /// says it: what a fall gathers from one tick to the next is how much farther the next
    /// tick takes it.
    fell_by: i16,
}

impl FallRecovery {
    /// One tick while its player is fought with: what to hold for the fall `me` is in, if it
    /// is in one `route`, its character's, has a way out of, and what became of the fall of
    /// the tick before. It presses in `tries_percent` falls of a hundred and, with both ways
    /// to choose from, waits for the ground in `ground_percent` of those. It presses nothing
    /// on a tick `may_press` is false for: what led to the fall isn't known to it yet. It
    /// draws from `random` as a fall begins, and never for a character with no route. Of the
    /// route's ways, it presses only for those `usable` says.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        me: &OwnSight,
        route: &RecoveryRoute,
        usable: Ways,
        difficulty: &Difficulty,
        tries_percent: u8,
        ground_percent: u8,
        may_press: bool,
        random: &mut Random,
    ) -> FallStep {
        let body = &me.body;
        let mut step = FallStep::default();
        // In another character's states its own command is asked for by nobody.
        let state = body.in_own_states.then_some(body.state);
        // A way its fight's verdict doesn't let it press for is none.
        let ground = state
            .and_then(|state| route.ground_from(state))
            .filter(|_| usable.ground);
        let air = state.and_then(|state| route.air_from(state)).filter(|_| usable.air);
        if ground.is_none() && air.is_none() {
            if self.falling {
                // A recovery that lands at once is through its state and into the next
                // within the tick: the state before the one seen is then the recovery's.
                let before = state.map(|_| me.previous_state);
                let led_to = |way: &Option<RecoveryWay>| {
                    let to_state = way.as_ref().map(|way| way.to_state);
                    to_state.is_some() && (to_state == state || to_state == before)
                };
                step.recovered = if led_to(&route.ground) {
                    Some(Recovered::Ground)
                } else if led_to(&route.air) {
                    Some(Recovered::InTheAir)
                } else {
                    None
                };
            }
            *self = Self::default();
            return step;
        }
        if !self.falling || body.state_time < self.fall_time {
            *self = Self::default();
            self.falling = true;
            self.fell_by = body.motion.y;
            step.began = true;
            self.tries = random.new_int(1, 100) <= tries_percent as i32;
            if self.tries {
                let delay = difficulty.recovery_delay as i32;
                self.starts_at = (delay + random.new_int(0, delay)) as u16;
                self.waits_for_the_ground = match (ground, air) {
                    (Some(_), Some(_)) => random.new_int(1, 100) <= ground_percent as i32,
                    (Some(_), None) => true,
                    _ => false,
                };
            }
        }
        self.fall_time = body.state_time;
        step.falling = true;
        step.choice = self.choice();
        let reaches_the_floor = reaches_the_floor_next(body, self.fell_by);
        self.fell_by = body.motion.y;
        if !self.tries || !may_press || body.state_time < self.starts_at {
            return step;
        }
        if self.waits_for_the_ground && !self.pressed && !reaches_the_floor {
            return step;
        }
        let way = if self.waits_for_the_ground { ground } else { air };
        let Some(way) = way.or(ground).or(air) else {
            return step;
        };
        step.tried = !self.pressed;
        self.pressed = true;
        step.choice = self.choice();
        step.held = self.press(way);
        step
    }

    /// What was chosen for the fall it is in, as far as it got: a press that went in is a
    /// try, and a fall it meant to press in and hasn't yet is neither that nor declined.
    fn choice(&self) -> FallChoice {
        match (self.tries, self.pressed, self.waits_for_the_ground) {
            (false, ..) => FallChoice::Declined,
            (true, false, _) => FallChoice::Neither,
            (true, true, true) => FallChoice::TriedForTheGround,
            (true, true, false) => FallChoice::TriedInTheAir,
        }
    }

    /// Stops, as between rounds: whatever fall it was in is over.
    pub fn stop(&mut self) {
        *self = Self::default();
    }

    /// What this tick of pressing `way` holds: its command's frames, then nothing for
    /// [`REST_TICKS`], and over again.
    fn press(&mut self, way: &RecoveryWay) -> ButtonSet {
        let press_ticks: u32 = way.frames.iter().map(|frame| frame.ticks.max(1) as u32).sum();
        let cycle = press_ticks + REST_TICKS;
        let at = self.cycle_tick as u32 % cycle;
        self.cycle_tick = ((at + 1) % cycle) as u16;
        let mut frame_ends = 0;
        for frame in &way.frames {
            frame_ends += frame.ticks.max(1) as u32;
            if at < frame_ends {
                return frame.held;
            }
        }
        ButtonSet::EMPTY
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        let flags = self.falling as u32
            | (self.tries as u32) << 1
            | (self.waits_for_the_ground as u32) << 2
            | (self.pressed as u32) << 3;
        fold(flags);
        fold((self.starts_at as u32) << 16 | self.cycle_tick as u32);
        fold((self.fall_time as u32) << 16 | self.fell_by as u16 as u32);
    }
}

/// Whether `body` is coming down and this tick's fall takes it to the floor or past it: it
/// falls by what it is seen to fall by, and by as much more as it gathered since `fell_by`,
/// the tick before, since a fall goes on gathering.
fn reaches_the_floor_next(body: &BodySight, fell_by: i16) -> bool {
    let above_the_floor = -body.spot.y;
    let falls_by = body.motion.y as i32;
    let gathers = (falls_by - fell_by as i32).max(0);
    falls_by > 0 && above_the_floor * MOTION_FRACTION <= falls_by + gathers
}

#[cfg(test)]
mod tests {
    use mugen_commands::RecipeFrame;
    use mugen_expressions::{MoveType, StateType};
    use mugen_input::PlayerButton;

    use super::*;
    use crate::{Motion, Spot, HIGHEST_LEVEL, LOWEST_LEVEL};

    /// The states of a route written here: the fall, and where each way leads.
    const FALL: i32 = 5050;
    const ON_ITS_FEET: i32 = 5200;
    const UP_IN_THE_AIR: i32 = 5210;
    /// A state of lying on the floor, which is no recovery.
    const ON_THE_FLOOR: i32 = 5100;
    /// With both ways, half the falls pressed in wait for the ground.
    const HALF: u8 = 50;
    /// What led to the fall is known: the falls of these tests may be pressed in from their
    /// first tick, but for the test of a fall that isn't.
    const KNOWN: bool = true;
    /// How long the falls of these tests last, in ticks, and how many are played.
    const FALL_TICKS: u16 = 40;
    const FALLS: u32 = 1000;

    fn buttons() -> ButtonSet {
        ButtonSet::EMPTY.with(PlayerButton::X).with(PlayerButton::Y)
    }

    fn way(to_state: i32) -> Option<RecoveryWay> {
        Some(RecoveryWay {
            from_state: FALL,
            to_state,
            frames: vec![RecipeFrame {
                held: buttons(),
                ticks: 1,
            }],
            condition: None,
        })
    }

    fn both_ways() -> RecoveryRoute {
        RecoveryRoute {
            ground: way(ON_ITS_FEET),
            air: way(UP_IN_THE_AIR),
        }
    }

    /// Its own player in `state` for `time` ticks, `height` above the floor and coming down
    /// by `falls_by` sixteenths of a unit a tick.
    fn in_state(state: i32, time: u16, height: i32, falls_by: i16) -> OwnSight {
        OwnSight {
            body: BodySight {
                spot: Spot { x: 0, y: -height },
                motion: Motion { x: 0, y: falls_by },
                state_type: StateType::Air,
                move_type: MoveType::BeingHit,
                state,
                state_time: time,
                ..BodySight::default()
            },
            ..OwnSight::default()
        }
    }

    /// High up and falling slowly: nowhere near the floor.
    fn falling(time: u16) -> OwnSight {
        in_state(FALL, time, 200, 16)
    }

    /// What one fall of [`FALL_TICKS`] holds on each tick, and what its steps reported.
    fn one_fall(
        reflex: &mut FallRecovery,
        route: &RecoveryRoute,
        level: i32,
        random: &mut Random,
    ) -> (Vec<ButtonSet>, bool) {
        let difficulty = Difficulty::of_level(level);
        let mut tried = false;
        let held = (0..FALL_TICKS)
            .map(|time| {
                let step = reflex.step(
                    &falling(time),
                    route,
                    Ways::BOTH,
                    difficulty,
                    difficulty.recovery_percent,
                    HALF,
                    KNOWN,
                    random,
                );
                assert_eq!(step.began, time == 0);
                tried |= step.tried;
                step.held
            })
            .collect();
        // It reaches the floor.
        let after = reflex.step(
            &in_state(ON_THE_FLOOR, 0, 0, 0),
            route,
            Ways::BOTH,
            difficulty,
            difficulty.recovery_percent,
            HALF,
            KNOWN,
            random,
        );
        assert_eq!(after, FallStep::default());
        (held, tried)
    }

    #[test]
    fn the_hardest_level_presses_in_nearly_every_fall_and_not_on_the_same_tick_each_time() {
        let route = both_ways();
        let mut random = Random::new(7);
        let mut reflex = FallRecovery::default();
        let delay = Difficulty::of_level(HIGHEST_LEVEL).recovery_delay as usize;
        let mut pressed_in = 0;
        let mut first_presses = Vec::new();
        for _ in 0..FALLS {
            let (held, tried) = one_fall(&mut reflex, &route, HIGHEST_LEVEL, &mut random);
            let first = held.iter().position(|held| !held.is_empty());
            assert_eq!(tried, first.is_some());
            pressed_in += tried as u32;
            // A fall that waits for the floor presses nothing this high up.
            first_presses.extend(first);
            for held in &held {
                assert!(held.is_empty() || *held == buttons(), "only its command's buttons");
            }
        }
        assert!(pressed_in > FALLS * 40 / 100, "{pressed_in} falls pressed in");
        assert!(
            first_presses.iter().all(|first| *first >= delay),
            "never sooner than its level"
        );
        let soonest = first_presses.iter().min().unwrap();
        let latest = first_presses.iter().max().unwrap();
        assert!(latest > soonest, "when it starts is drawn for each fall");
        assert!(*latest <= 2 * delay);
    }

    #[test]
    fn a_press_is_followed_by_a_rest_as_a_persons_is() {
        let route = RecoveryRoute {
            ground: None,
            air: way(UP_IN_THE_AIR),
        };
        let mut random = Random::new(7);
        let mut reflex = FallRecovery::default();
        let (held, tried) = (0..FALLS)
            .map(|_| one_fall(&mut reflex, &route, HIGHEST_LEVEL, &mut random))
            .find(|(_, tried)| *tried)
            .expect("it presses in some fall");
        assert!(tried);
        let presses: Vec<usize> = (0..held.len()).filter(|tick| !held[*tick].is_empty()).collect();
        assert!(presses.len() > 2, "over and over: {presses:?}");
        for pair in presses.windows(2) {
            assert_eq!(pair[1] - pair[0], 1 + REST_TICKS as usize, "{presses:?}");
        }
    }

    #[test]
    fn how_many_falls_it_presses_in_is_its_levels() {
        let route = RecoveryRoute {
            ground: None,
            air: way(UP_IN_THE_AIR),
        };
        let pressed_in = |level: i32| {
            let mut random = Random::new(20_260_062);
            let mut reflex = FallRecovery::default();
            // Long falls, so that the lowest level's late start is inside them.
            let difficulty = Difficulty::of_level(level);
            let mut tried = 0;
            for _ in 0..FALLS {
                for time in 0..200 {
                    tried += reflex
                        .step(
                            &falling(time),
                            &route,
                            Ways::BOTH,
                            difficulty,
                            difficulty.recovery_percent,
                            HALF,
                            KNOWN,
                            &mut random,
                        )
                        .tried as u32;
                }
                reflex.step(
                    &in_state(ON_THE_FLOOR, 0, 0, 0),
                    &route,
                    Ways::BOTH,
                    difficulty,
                    difficulty.recovery_percent,
                    HALF,
                    KNOWN,
                    &mut random,
                );
            }
            tried
        };
        let (easiest, hardest) = (pressed_in(LOWEST_LEVEL), pressed_in(HIGHEST_LEVEL));
        let share = |level: i32| Difficulty::of_level(level).recovery_percent as u32 * FALLS / 100;
        // Within a twentieth of all the falls of what its level says.
        assert!(easiest.abs_diff(share(LOWEST_LEVEL)) <= FALLS / 20, "{easiest}");
        assert!(hardest.abs_diff(share(HIGHEST_LEVEL)) <= FALLS / 20, "{hardest}");
        assert!(hardest < FALLS, "no level recovers every time");
    }

    #[test]
    fn the_lowest_level_starts_too_late_for_a_short_fall() {
        let route = both_ways();
        let mut random = Random::new(7);
        let mut reflex = FallRecovery::default();
        let delay = Difficulty::of_level(LOWEST_LEVEL).recovery_delay;
        let short = delay - 1;
        for _ in 0..FALLS {
            for time in 0..short as u16 {
                let step = reflex.step(
                    &falling(time),
                    &route,
                    Ways::BOTH,
                    Difficulty::of_level(LOWEST_LEVEL),
                    Difficulty::of_level(LOWEST_LEVEL).recovery_percent,
                    HALF,
                    KNOWN,
                    &mut random,
                );
                assert!(step.held.is_empty() && !step.tried);
            }
        }
    }

    #[test]
    fn with_the_ground_as_its_only_way_it_waits_for_the_floor_to_come_near() {
        let route = RecoveryRoute {
            ground: way(ON_ITS_FEET),
            air: None,
        };
        let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
        let mut random = Random::new(7);
        let mut reflex = FallRecovery::default();
        let mut pressed_near = 0;
        for _ in 0..FALLS {
            // Forty ticks high up, then two ticks from the floor at the speed it falls, then
            // one: ten units a tick, twenty-five units up and fifteen.
            for time in 0..FALL_TICKS {
                let step = reflex.step(
                    &falling(time),
                    &route,
                    Ways::BOTH,
                    difficulty,
                    difficulty.recovery_percent,
                    HALF,
                    KNOWN,
                    &mut random,
                );
                assert!(step.held.is_empty(), "nothing is pressed for the ground up there");
            }
            let coming = in_state(FALL, FALL_TICKS, 25, 160);
            let step = reflex.step(
                &coming,
                &route,
                Ways::BOTH,
                difficulty,
                difficulty.recovery_percent,
                HALF,
                KNOWN,
                &mut random,
            );
            assert!(step.held.is_empty(), "nor with a tick to spare: the press is timed");
            let near = in_state(FALL, FALL_TICKS + 1, 10, 160);
            let step = reflex.step(
                &near,
                &route,
                Ways::BOTH,
                difficulty,
                difficulty.recovery_percent,
                HALF,
                KNOWN,
                &mut random,
            );
            pressed_near += (step.held == buttons() && step.tried) as u32;
            reflex.step(
                &in_state(ON_THE_FLOOR, 0, 0, 0),
                &route,
                Ways::BOTH,
                difficulty,
                difficulty.recovery_percent,
                HALF,
                KNOWN,
                &mut random,
            );
        }
        assert!(pressed_near > FALLS * 9 / 10, "{pressed_near}");
    }

    #[test]
    fn what_a_fall_gathers_counts_in_when_it_reaches_the_floor() {
        let route = RecoveryRoute {
            ground: way(ON_ITS_FEET),
            air: None,
        };
        let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
        let mut random = Random::new(7);
        // A fall that gathers two units a tick: at ten a tick and eleven units up, the next
        // tick takes it twelve, to the floor.
        let pressed_at_the_end = |random: &mut Random, gathers: i16| {
            let mut reflex = FallRecovery::default();
            let mut pressed = 0;
            for _ in 0..FALLS {
                let mut speed = 160 - gathers * FALL_TICKS as i16;
                for time in 0..FALL_TICKS {
                    let step = reflex.step(
                        &in_state(FALL, time, 200, speed),
                        &route,
                        Ways::BOTH,
                        difficulty,
                        difficulty.recovery_percent,
                        HALF,
                        KNOWN,
                        random,
                    );
                    assert!(step.held.is_empty());
                    speed += gathers;
                }
                let last = in_state(FALL, FALL_TICKS, 11, 160);
                pressed += reflex
                    .step(
                        &last,
                        &route,
                        Ways::BOTH,
                        difficulty,
                        difficulty.recovery_percent,
                        HALF,
                        KNOWN,
                        random,
                    )
                    .tried as u32;
                reflex.step(
                    &in_state(ON_THE_FLOOR, 0, 0, 0),
                    &route,
                    Ways::BOTH,
                    difficulty,
                    difficulty.recovery_percent,
                    HALF,
                    KNOWN,
                    random,
                );
            }
            pressed
        };
        assert!(pressed_at_the_end(&mut random, 32) > FALLS * 9 / 10);
        // At a steady ten a tick the floor is still a tick away.
        assert_eq!(pressed_at_the_end(&mut random, 0), 0);
    }

    #[test]
    fn with_both_ways_some_falls_wait_for_the_ground_and_some_do_not() {
        let route = both_ways();
        let mut random = Random::new(7);
        let mut reflex = FallRecovery::default();
        let mut pressed_up_there = 0;
        for _ in 0..FALLS {
            pressed_up_there += one_fall(&mut reflex, &route, HIGHEST_LEVEL, &mut random).1 as u32;
        }
        // About half press as soon as they may, and the others wait for a floor that these
        // falls never come near.
        assert!(pressed_up_there > FALLS * 35 / 100, "{pressed_up_there}");
        assert!(pressed_up_there < FALLS * 65 / 100, "{pressed_up_there}");
    }

    #[test]
    fn a_fall_left_by_a_way_out_is_told_as_recovered_and_one_that_reaches_the_floor_is_not() {
        let route = both_ways();
        let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
        let mut random = Random::new(7);
        let mut reflex = FallRecovery::default();
        let mut after_a_fall_to = |state: i32| {
            reflex.step(
                &falling(0),
                &route,
                Ways::BOTH,
                difficulty,
                difficulty.recovery_percent,
                HALF,
                KNOWN,
                &mut random,
            );
            reflex.step(
                &falling(1),
                &route,
                Ways::BOTH,
                difficulty,
                difficulty.recovery_percent,
                HALF,
                KNOWN,
                &mut random,
            );
            let first = reflex.step(
                &in_state(state, 0, 0, 0),
                &route,
                Ways::BOTH,
                difficulty,
                difficulty.recovery_percent,
                HALF,
                KNOWN,
                &mut random,
            );
            let then = reflex.step(
                &in_state(state, 1, 0, 0),
                &route,
                Ways::BOTH,
                difficulty,
                difficulty.recovery_percent,
                HALF,
                KNOWN,
                &mut random,
            );
            assert_eq!(then, FallStep::default(), "told once");
            first.recovered
        };
        assert_eq!(after_a_fall_to(ON_ITS_FEET), Some(Recovered::Ground));
        assert_eq!(after_a_fall_to(UP_IN_THE_AIR), Some(Recovered::InTheAir));
        assert_eq!(after_a_fall_to(ON_THE_FLOOR), None);
        // Low enough to land within the tick, it is seen past the state of recovering, in
        // the one that follows: the state before says where it has been.
        reflex.step(
            &falling(0),
            &route,
            Ways::BOTH,
            difficulty,
            difficulty.recovery_percent,
            HALF,
            KNOWN,
            &mut random,
        );
        let landed = OwnSight {
            previous_state: ON_ITS_FEET,
            ..in_state(ON_ITS_FEET + 1, 0, 0, 0)
        };
        let step = reflex.step(
            &landed,
            &route,
            Ways::BOTH,
            difficulty,
            difficulty.recovery_percent,
            HALF,
            KNOWN,
            &mut random,
        );
        assert_eq!(step.recovered, Some(Recovered::Ground));
    }

    #[test]
    fn a_character_with_no_route_is_never_pressed_for_and_draws_nothing() {
        let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
        let mut random = Random::new(7);
        let mut reflex = FallRecovery::default();
        for time in 0..FALL_TICKS {
            let step = reflex.step(
                &falling(time),
                &RecoveryRoute::default(),
                Ways::BOTH,
                difficulty,
                difficulty.recovery_percent,
                HALF,
                KNOWN,
                &mut random,
            );
            assert_eq!(step, FallStep::default());
        }
        assert_eq!(random, Random::new(7));
        assert_eq!(reflex, FallRecovery::default());
    }

    #[test]
    fn in_another_characters_states_nothing_is_pressed() {
        // Held by a throw whose states happen to have the fall's number.
        let route = both_ways();
        let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
        let mut random = Random::new(7);
        let mut reflex = FallRecovery::default();
        for time in 0..FALL_TICKS {
            let mut held = falling(time);
            held.body.in_own_states = false;
            assert_eq!(
                reflex.step(
                    &held,
                    &route,
                    Ways::BOTH,
                    difficulty,
                    difficulty.recovery_percent,
                    HALF,
                    KNOWN,
                    &mut random
                ),
                FallStep::default()
            );
        }
        assert_eq!(random, Random::new(7));
    }

    #[test]
    fn a_fall_is_not_pressed_in_before_what_led_to_it_is_known_and_is_from_then_on() {
        let route = RecoveryRoute {
            ground: None,
            air: way(UP_IN_THE_AIR),
        };
        let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
        // Known from this tick of the fall on: past the latest tick this level starts at.
        const KNOWN_FROM: u16 = 20;
        let mut random = Random::new(7);
        let mut reflex = FallRecovery::default();
        let (mut pressed_in, mut over_unpressed) = (0, 0);
        for fall in 0..FALLS {
            // Every other fall is over before what led to it is known.
            let ticks = if fall % 2 == 0 { KNOWN_FROM } else { FALL_TICKS };
            let mut first = None;
            for time in 0..ticks {
                let step = reflex.step(
                    &falling(time),
                    &route,
                    Ways::BOTH,
                    difficulty,
                    difficulty.recovery_percent,
                    HALF,
                    time >= KNOWN_FROM,
                    &mut random,
                );
                if step.tried {
                    first = Some(time);
                }
                assert!(time >= KNOWN_FROM || step.held.is_empty(), "pressed on tick {time}");
            }
            reflex.step(
                &in_state(ON_THE_FLOOR, 0, 0, 0),
                &route,
                Ways::BOTH,
                difficulty,
                difficulty.recovery_percent,
                HALF,
                KNOWN,
                &mut random,
            );
            match (ticks == KNOWN_FROM, first) {
                (true, first) => {
                    assert_eq!(first, None, "a fall over before it was known");
                    over_unpressed += 1;
                }
                // What it had drawn to start at is long past: it presses as soon as it may.
                (false, Some(first)) => {
                    assert_eq!(first, KNOWN_FROM);
                    pressed_in += 1;
                }
                (false, None) => {}
            }
        }
        assert_eq!(over_unpressed, FALLS / 2);
        assert!(pressed_in > FALLS * 45 / 100, "{pressed_in} of the long falls");
    }

    #[test]
    fn falling_again_is_another_fall() {
        let route = both_ways();
        let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
        let mut random = Random::new(7);
        let mut reflex = FallRecovery::default();
        assert!(
            reflex
                .step(
                    &falling(0),
                    &route,
                    Ways::BOTH,
                    difficulty,
                    difficulty.recovery_percent,
                    HALF,
                    KNOWN,
                    &mut random
                )
                .began
        );
        assert!(
            !reflex
                .step(
                    &falling(1),
                    &route,
                    Ways::BOTH,
                    difficulty,
                    difficulty.recovery_percent,
                    HALF,
                    KNOWN,
                    &mut random
                )
                .began
        );
        // Hit again in the air and falling anew: the state's time starts over.
        assert!(
            reflex
                .step(
                    &falling(0),
                    &route,
                    Ways::BOTH,
                    difficulty,
                    difficulty.recovery_percent,
                    HALF,
                    KNOWN,
                    &mut random
                )
                .began
        );
    }
}
