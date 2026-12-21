//! [`SteerProbe`]: one direction held for a moment by a player in a mode, and where that took
//! it; and [`LastingProbe`]: the same player holding nothing, for as long as the mode is
//! watched to last.

use mugen_characters::{ModeSign, MODE_DRAIN_TICKS, MODE_SIGN_STATES};
use mugen_expressions::{cell, MoveType};
use mugen_input::{ButtonSet, PlayerButton};

use super::hostile_boxes::Standpoint;
use mugen_fight::Player;

/// A direction is held for this long, and then let go for this long, after which its player
/// has to be back in the mode for the direction to count as one that steers it.
const STEER_TICKS: i32 = 16;
const STEER_RELEASE_TICKS: i32 = 12;
/// What a speed is kept in: sixteenths of a game unit a tick. Power taken is kept for as
/// many ticks.
const SPEED_FRACTION: f64 = 16.0;

/// A direction to hold, as its player faces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SteerDirection {
    Forward,
    Back,
    Up,
    Down,
}

impl SteerDirection {
    pub const ALL: [Self; 4] = [Self::Forward, Self::Back, Self::Up, Self::Down];

    fn button(self) -> PlayerButton {
        match self {
            Self::Forward => PlayerButton::Right,
            Self::Back => PlayerButton::Left,
            Self::Up => PlayerButton::Up,
            Self::Down => PlayerButton::Down,
        }
    }
}

/// What holding a direction did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SteerEnd {
    pub direction: SteerDirection,
    /// How fast it took its player the way it points, in sixteenths of a game unit a tick. 0
    /// when it took it nowhere, another way, or out of the mode.
    pub speed: i32,
    /// The states its player went through while it was held and on its way back, when it
    /// was back in the mode after: more states the mode is told by.
    pub states: [i32; MODE_SIGN_STATES],
    pub state_count: u8,
}

/// A direction being held by a player in a mode.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct SteerProbe {
    direction: SteerDirection,
    sign: ModeSign,
    ticks: i32,
    from: Standpoint,
    /// How far the way the direction points its player was when it was let go.
    gone: f64,
    states: [i32; MODE_SIGN_STATES],
    state_count: u8,
    /// Whether its player was hit, or left its own states, while it was tried.
    disturbed: bool,
}

impl SteerProbe {
    pub fn start(direction: SteerDirection, sign: ModeSign, me: &Player) -> Self {
        Self {
            direction,
            sign,
            ticks: 0,
            from: Standpoint::of(me),
            gone: 0.0,
            states: [0; MODE_SIGN_STATES],
            state_count: 0,
            disturbed: false,
        }
    }

    /// What the player holds on the next tick, as the screen has left and right.
    pub fn held(&self, me: &Player) -> ButtonSet {
        if self.ticks < STEER_TICKS {
            ButtonSet::EMPTY
                .with(self.direction.button())
                .relative_to_facing(me.facing.is_left())
        } else {
            ButtonSet::EMPTY
        }
    }

    /// Takes in the tick that has just run. Says what the direction did, once that is known.
    pub fn observe(&mut self, me: &Player) -> Option<SteerEnd> {
        self.ticks += 1;
        self.disturbed |= me.state_owner != me.character || me.move_type() == MoveType::BeingHit;
        // The states it goes through while held, and on its way back once let go.
        let state = me.state_number();
        let known = self.states[..self.state_count as usize].contains(&state);
        if !known && (self.state_count as usize) < MODE_SIGN_STATES {
            self.states[self.state_count as usize] = state;
            self.state_count += 1;
        }
        if self.ticks == STEER_TICKS {
            let forward = self.from.forward_to(me.position.x);
            let up = self.from.height_to(me.position.y);
            self.gone = match self.direction {
                SteerDirection::Forward => forward,
                SteerDirection::Back => -forward,
                SteerDirection::Up => up,
                SteerDirection::Down => -up,
            };
        }
        if self.ticks < STEER_TICKS + STEER_RELEASE_TICKS {
            return None;
        }
        // Let go, it has to rest where the mode rests: a direction that lands a flight, or
        // jumps out of a stance, steers nothing.
        let back_in_it = !self.disturbed && self.sign.shows_in_state(me.state_number());
        let speed = (self.gone * SPEED_FRACTION / STEER_TICKS as f64) as i32;
        Some(SteerEnd {
            direction: self.direction,
            speed: if back_in_it { speed.max(0) } else { 0 },
            states: self.states,
            state_count: if back_in_it { self.state_count } else { 0 },
        })
    }
}

/// How watching a mode last ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LastingEnd {
    /// The ticks after which its sign was gone. `None` when it was still there at the end.
    pub over_after: Option<i32>,
    /// For how many ticks it was watched.
    pub ticks: i32,
    /// The power it took for each [`MODE_DRAIN_TICKS`] of those, and how fast its player sank, in
    /// sixteenths of a game unit a tick: 0 for one whose mode was over, as that may be by
    /// landing.
    pub power_drain: i32,
    pub sinks: i32,
}

/// A player in a mode holding nothing, for as long as the mode is watched to last.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct LastingProbe {
    sign: ModeSign,
    ticks: i32,
    most_ticks: i32,
    from: Standpoint,
    power_at_start: i32,
}

impl LastingProbe {
    pub fn start(sign: ModeSign, me: &Player, most_ticks: i32) -> Self {
        Self {
            sign,
            ticks: 0,
            most_ticks,
            from: Standpoint::of(me),
            power_at_start: me.power(),
        }
    }

    /// Takes in the tick that has just run with nothing held. Says how it ended, once it has.
    pub fn observe(&mut self, me: &Player) -> Option<LastingEnd> {
        self.ticks += 1;
        let variables = &me.cells[cell::FIRST_VARIABLE..cell::FIRST_VARIABLE + cell::VARIABLE_COUNT];
        let in_own_states = me.state_owner == me.character;
        let shows = in_own_states && self.sign.shows(me.state_number(), variables, &me.float_variables);
        if shows && self.ticks < self.most_ticks {
            return None;
        }
        let sunk = -self.from.height_to(me.position.y);
        Some(LastingEnd {
            over_after: (!shows).then_some(self.ticks),
            ticks: self.ticks,
            power_drain: (self.power_at_start - me.power()) * MODE_DRAIN_TICKS / self.ticks,
            sinks: if shows {
                (sunk * SPEED_FRACTION / self.ticks as f64) as i32
            } else {
                0
            },
        })
    }
}
