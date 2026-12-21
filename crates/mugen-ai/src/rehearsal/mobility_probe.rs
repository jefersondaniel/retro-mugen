//! [`MobilityProbe`]: one of the plain ways a character gets about, tried once: a walk, a
//! crouch, a jump, or a second jump in the air.

use mugen_characters::JumpArc;
use mugen_expressions::StateType;
use mugen_input::{ButtonSet, PlayerButton};

use super::hostile_boxes::Standpoint;
use mugen_fight::Player;

/// A walk is held for this long, and how far it gets is counted from this tick of it on, once
/// the walk is under way.
const WALK_TICKS: i32 = 24;
const WALK_COUNTED_FROM: i32 = 8;
/// What a speed is kept in: sixteenths of a game unit a tick.
const SPEED_FRACTION: f64 = 16.0;
/// How long crouching, and leaving the ground, are waited for.
const MOST_CROUCH_TICKS: i32 = 30;
const MOST_TAKE_OFF_TICKS: i32 = 30;
/// How long a jump is waited on to land.
const MOST_JUMP_TICKS: i32 = 240;
/// How long up is held for a second jump, at the top of the first.
const AIR_JUMP_HELD_TICKS: i32 = 3;

/// What is tried.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MobilityKind {
    WalkForward,
    WalkBack,
    Crouch,
    JumpUp,
    JumpForward,
    JumpBack,
    /// A jump straight up, then up again at its top.
    AirJump,
}

/// What a probe measured.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MobilityEnd {
    /// In sixteenths of a game unit a tick, forward.
    Walk(i32),
    /// Ticks until crouching and free. `None` when it never was.
    Crouch(Option<i32>),
    /// `None` when it never left the ground, or never came down.
    Jump(Option<JumpArc>),
}

/// Something plain being tried.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct MobilityProbe {
    kind: MobilityKind,
    ticks: i32,
    from: Standpoint,
    /// How far forward the player was when a walk's counted ticks began.
    walked_from: f64,
    /// The tick the player was first seen in the air.
    airborne_at: Option<i32>,
    /// The tick up was pressed again in the air, and the tick the player rose again.
    asked_again_at: Option<i32>,
    rose_again_at: Option<i32>,
    peak_height: f64,
    peak_at: i32,
}

impl MobilityProbe {
    pub fn start(kind: MobilityKind, me: &Player) -> Self {
        Self {
            kind,
            ticks: 0,
            from: Standpoint::of(me),
            walked_from: 0.0,
            airborne_at: None,
            asked_again_at: None,
            rose_again_at: None,
            peak_height: 0.0,
            peak_at: 0,
        }
    }

    pub fn kind(&self) -> MobilityKind {
        self.kind
    }

    /// What the player holds on the next tick, as the screen has left and right.
    pub fn held(&mut self, me: &Player) -> ButtonSet {
        let forward = ButtonSet::EMPTY.with(PlayerButton::Right);
        let back = ButtonSet::EMPTY.with(PlayerButton::Left);
        let up = ButtonSet::EMPTY.with(PlayerButton::Up);
        let on_the_ground = self.airborne_at.is_none();
        let held = match self.kind {
            MobilityKind::WalkForward => forward,
            MobilityKind::WalkBack => back,
            MobilityKind::Crouch => ButtonSet::EMPTY.with(PlayerButton::Down),
            MobilityKind::JumpUp if on_the_ground => up,
            MobilityKind::JumpForward if on_the_ground => up.union(forward),
            MobilityKind::JumpBack if on_the_ground => up.union(back),
            MobilityKind::JumpUp | MobilityKind::JumpForward | MobilityKind::JumpBack => ButtonSet::EMPTY,
            MobilityKind::AirJump if on_the_ground => up,
            MobilityKind::AirJump => {
                // At the top of the jump, up again, for a moment.
                let at_the_top = me.velocity.y >= 0.0;
                if self.asked_again_at.is_none() && at_the_top {
                    self.asked_again_at = Some(self.ticks);
                }
                match self.asked_again_at {
                    Some(asked) if self.ticks < asked + AIR_JUMP_HELD_TICKS => up,
                    _ => ButtonSet::EMPTY,
                }
            }
        };
        held.relative_to_facing(me.facing.is_left())
    }

    /// Takes in the tick that has just run. Says what was measured, once it is.
    pub fn observe(&mut self, me: &Player) -> Option<MobilityEnd> {
        self.ticks += 1;
        match self.kind {
            MobilityKind::WalkForward | MobilityKind::WalkBack => {
                let forward = self.from.forward_to(me.position.x);
                if self.ticks == WALK_COUNTED_FROM {
                    self.walked_from = forward;
                }
                (self.ticks >= WALK_TICKS).then(|| {
                    let ticks = (WALK_TICKS - WALK_COUNTED_FROM) as f64;
                    MobilityEnd::Walk(((forward - self.walked_from) * SPEED_FRACTION / ticks) as i32)
                })
            }
            MobilityKind::Crouch => {
                if me.state_type() == StateType::Crouching && me.has_control() {
                    return Some(MobilityEnd::Crouch(Some(self.ticks)));
                }
                (self.ticks >= MOST_CROUCH_TICKS).then_some(MobilityEnd::Crouch(None))
            }
            MobilityKind::JumpUp | MobilityKind::JumpForward | MobilityKind::JumpBack => self.observe_jump(me),
            MobilityKind::AirJump => self.observe_air_jump(me),
        }
    }

    /// Takes in where the player is in the air. Says whether it is there.
    fn follow_in_the_air(&mut self, me: &Player) -> bool {
        let in_the_air = me.state_type() == StateType::Air;
        if in_the_air && self.airborne_at.is_none() {
            self.airborne_at = Some(self.ticks);
        }
        let height = self.from.height_to(me.position.y);
        if in_the_air && height > self.peak_height {
            self.peak_height = height;
            self.peak_at = self.ticks;
        }
        in_the_air
    }

    fn observe_jump(&mut self, me: &Player) -> Option<MobilityEnd> {
        let in_the_air = self.follow_in_the_air(me);
        let Some(airborne_at) = self.airborne_at else {
            return (self.ticks >= MOST_TAKE_OFF_TICKS).then_some(MobilityEnd::Jump(None));
        };
        if in_the_air {
            return (self.ticks >= MOST_JUMP_TICKS).then_some(MobilityEnd::Jump(None));
        }
        Some(MobilityEnd::Jump(Some(JumpArc {
            take_off_ticks: airborne_at,
            rise_ticks: (self.peak_at - airborne_at).max(0),
            air_ticks: self.ticks - airborne_at,
            peak_height: self.peak_height as i32,
            travel: self.from.forward_to(me.position.x) as i32,
        })))
    }

    fn observe_air_jump(&mut self, me: &Player) -> Option<MobilityEnd> {
        let in_the_air = self.follow_in_the_air(me);
        if self.airborne_at.is_none() {
            return (self.ticks >= MOST_TAKE_OFF_TICKS).then_some(MobilityEnd::Jump(None));
        }
        if let (Some(asked), None) = (self.asked_again_at, self.rose_again_at) {
            // It was at its top when up went in: rising after that is the second jump.
            if self.ticks > asked && in_the_air && me.velocity.y < 0.0 {
                self.rose_again_at = Some(self.ticks);
            }
        }
        if in_the_air {
            return (self.ticks >= MOST_JUMP_TICKS).then_some(MobilityEnd::Jump(None));
        }
        let (Some(asked), Some(rose)) = (self.asked_again_at, self.rose_again_at) else {
            return Some(MobilityEnd::Jump(None));
        };
        Some(MobilityEnd::Jump(Some(JumpArc {
            take_off_ticks: rose - asked,
            rise_ticks: (self.peak_at - rose).max(0),
            air_ticks: self.ticks - rose,
            peak_height: self.peak_height as i32,
            travel: self.from.forward_to(me.position.x) as i32,
        })))
    }
}
