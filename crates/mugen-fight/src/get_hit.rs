//! [`GetHit`]: what a player keeps about the last hit it took, which `GetHitVar` reads.

use mugen_expressions::{HitAttributes, HitVarKey, StoredValue};
use mugen_geometry::GameVector;
use mugen_states::HitType;

use crate::hit_definition::{Shake, DEFAULT_FALL_VELOCITY_Y, DEFAULT_Y_ACCELERATION, NO_ID};

/// What `fall.xvelocity` keeps when it says to keep the velocity a fall has: `GetHitVar`
/// answers a very low number for it.
pub(crate) const KEEP_FALL_VELOCITY: f64 = -32760.0;
/// `GetHitVar(hittime)` once the stun is over, and before any hit: `HitOver` is true then.
const HIT_TIME_OVER: i32 = -1;
/// What `chainid` and `hitid` answer for a hit with no `id` above 0, and before any hit.
const NO_CHAIN_ID: i32 = 0;

/// What a player keeps of the last hit it took or guarded, until it stops being hit. Lengths
/// and velocities are in game units, velocities as it moves on the screen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GetHit {
    /// The `ID` of who hit it, and with what.
    pub attacker_id: i32,
    pub attributes: HitAttributes,
    /// The hit's `id`, which `chainid` asks about.
    pub hit_id: i32,
    /// Damage taken and not yet off its life, which happens after its next states run.
    pub damage: i32,
    /// Hits taken in this combo.
    pub hit_count: i32,
    pub fall_count: i32,
    /// Ticks more it shakes, then ticks more it is hit for.
    pub shake_time: i32,
    pub hit_time: i32,
    pub slide_time: i32,
    pub control_time: i32,
    /// How long more it lies down.
    pub recover_time: i32,
    /// Where it is moved to on its next tick, from `mindist`, `maxdist` and `snap`.
    pub offset: GameVector,
    pub velocity: GameVector,
    pub y_acceleration: f64,
    pub animation_type: i32,
    pub ground_type: i32,
    pub air_type: i32,
    /// The type of the last hit as it landed: its air type if it found the player in the air,
    /// else its ground type. Follows Ikemen-GO.
    pub hit_type: i32,
    pub guarded: bool,
    pub fall: bool,
    pub fall_damage: i32,
    /// [`KEEP_FALL_VELOCITY`] keeps what it has.
    pub fall_velocity_x: f64,
    pub fall_velocity_y: f64,
    pub fall_recover: bool,
    pub fall_time: i32,
    pub fall_recover_time: i32,
    pub fall_kill: bool,
    pub fall_shake: Shake,
    /// Its facing after a hit says to turn, which happens after its next states run.
    pub next_facing: Option<i32>,
    /// Ticks it can't be hit after a throw or a reversal.
    pub unhittable_time: i32,
    /// What its damage is multiplied by: `defence` and falls. It returns to the player's own
    /// once it stops being hit.
    pub defence_multiplier: f32,
    /// What `DefenceMulSet` last set, kept until it sets another. It multiplies damage only
    /// while the player is being hit. Follows Ikemen-GO.
    pub defence_multiplier_set: f32,
    /// Hits it received in the combo going on: what the attacking side's combo counter goes on
    /// by. It starts again when it guards or stops being hit. Follows Ikemen-GO.
    pub received_hits: i32,
    /// What a knockout added to the velocity a hit gave it. Follows Ikemen-GO.
    pub velocity_added: GameVector,
    /// How many hits and guards started a combo on it, which starts what its life bar shows
    /// again from its life.
    pub combos_started: u32,
    /// How many times a player's attack has reached it, hit, guarded or taken by its
    /// `HitOverride`, a reversal among them, counted on: what tells that another did. No rule of
    /// the fight reads it.
    pub times_reached: u32,
    /// What its attacker is pushed back by if it was hit into a corner.
    pub corner_push: f64,
}

impl GetHit {
    /// What a player starts a fight with, lying down for `lie_down_time` when it falls, in a game
    /// whose units are `reference_scale` of a game 320 wide. Follows Ikemen-GO: before any hit,
    /// its stun is over, so `HitOver` is true; `yaccel` and `fall.yvel` are a `HitDef`'s
    /// defaults, 0.35 and -4.5 in a game 320 wide (so .7 in a character 640 wide, as the docs
    /// say), whatever the character's `localcoord`; and it neither recovers from nor is killed by
    /// a fall.
    pub fn new(lie_down_time: i32, defence_multiplier: f32, reference_scale: f64) -> Self {
        Self {
            attacker_id: NO_ID,
            attributes: HitAttributes::NONE,
            hit_id: NO_ID,
            damage: 0,
            hit_count: 0,
            fall_count: 0,
            shake_time: 0,
            hit_time: HIT_TIME_OVER,
            slide_time: 0,
            control_time: 0,
            recover_time: lie_down_time,
            offset: GameVector::ZERO,
            velocity: GameVector::ZERO,
            y_acceleration: DEFAULT_Y_ACCELERATION * reference_scale,
            animation_type: 0,
            // No type before any hit. Follows Ikemen-GO.
            ground_type: HitType::None.number(),
            air_type: 0,
            hit_type: 0,
            guarded: false,
            fall: false,
            fall_damage: 0,
            fall_velocity_x: KEEP_FALL_VELOCITY,
            fall_velocity_y: DEFAULT_FALL_VELOCITY_Y * reference_scale,
            fall_recover: false,
            fall_time: 0,
            fall_recover_time: 0,
            fall_kill: false,
            fall_shake: Shake::default(),
            next_facing: None,
            unhittable_time: 0,
            defence_multiplier,
            defence_multiplier_set: 1.0,
            received_hits: 0,
            velocity_added: GameVector::ZERO,
            combos_started: 0,
            times_reached: 0,
            corner_push: 0.0,
        }
    }

    /// What `GetHitVar(key)` answers, in game units for lengths, `is_bound` being whether a holder
    /// has the player as a target. Velocities are as it moves on the screen, and `HitVel` turns
    /// them.
    pub fn value(&self, key: HitVarKey, is_bound: bool) -> StoredValue {
        let int = StoredValue::Int;
        let float = StoredValue::Float;
        match key {
            // 0 for none, 1 for high, 2 for low, 3 for trip.
            HitVarKey::Type => int(self.hit_type),
            HitVarKey::AnimationType => int(self.animation_type),
            HitVarKey::AirType => int(self.air_type),
            HitVarKey::GroundType => int(self.ground_type),
            HitVarKey::Damage => int(self.damage),
            HitVarKey::HitCount => int(self.hit_count),
            HitVarKey::FallCount => int(self.fall_count),
            HitVarKey::HitShakeTime => int(self.shake_time),
            HitVarKey::HitTime => int(self.hit_time),
            HitVarKey::SlideTime => int(self.slide_time),
            HitVarKey::ControlTime => int(self.control_time),
            HitVarKey::RecoverTime => int(self.recover_time),
            HitVarKey::OffsetX => float(self.offset.x),
            HitVarKey::OffsetY => float(self.offset.y),
            // Always 0.
            HitVarKey::OffsetZ => int(0),
            HitVarKey::VelocityX => float(self.velocity.x),
            HitVarKey::VelocityY => float(self.velocity.y),
            HitVarKey::AccelerationY => float(self.y_acceleration),
            // What a knockout added to the hit's velocity. Follows Ikemen-GO.
            HitVarKey::VelocityAddX => float(self.velocity_added.x),
            HitVarKey::VelocityAddY => float(self.velocity_added.y),
            HitVarKey::ChainId => int(self.chain_id()),
            HitVarKey::Guarded => int(self.guarded as i32),
            HitVarKey::IsBound => int(is_bound as i32),
            HitVarKey::Fall => int(self.fall as i32),
            HitVarKey::FallDamage => int(self.fall_damage),
            HitVarKey::FallVelocityX => float(self.fall_velocity_x),
            HitVarKey::FallVelocityY => float(self.fall_velocity_y),
            HitVarKey::FallRecover => int(self.fall_recover as i32),
            HitVarKey::FallTime => int(self.fall_time),
            HitVarKey::FallRecoverTime => int(self.fall_recover_time),
            HitVarKey::FallKill => int(self.fall_kill as i32),
            HitVarKey::FallShakeTime => int(self.fall_shake.time),
            HitVarKey::FallShakeFrequency => float(self.fall_shake.frequency as f64),
            HitVarKey::FallShakeAmplitude => int(self.fall_shake.amplitude),
            HitVarKey::FallShakePhase => float(self.fall_shake.phase as f64),
            // Always 0: no `HitDef` sets it.
            HitVarKey::FallShakeDirection => float(0.0),
        }
    }
}

impl GetHit {
    /// What `GetHitVar(chainid)` and `GetHitVar(hitid)` answer: the last hit's `id` when it is
    /// above 0, else 0, so before any hit too. Follows Ikemen-GO.
    fn chain_id(&self) -> i32 {
        if self.hit_id > NO_CHAIN_ID {
            self.hit_id
        } else {
            NO_CHAIN_ID
        }
    }
}

crate::digest_fields!(GetHit {
    attacker_id,
    attributes,
    hit_id,
    damage,
    hit_count,
    fall_count,
    shake_time,
    hit_time,
    slide_time,
    control_time,
    recover_time,
    offset,
    velocity,
    y_acceleration,
    animation_type,
    ground_type,
    air_type,
    hit_type,
    guarded,
    fall,
    fall_damage,
    fall_velocity_x,
    fall_velocity_y,
    fall_recover,
    fall_time,
    fall_recover_time,
    fall_kill,
    fall_shake,
    next_facing,
    unhittable_time,
    defence_multiplier,
    defence_multiplier_set,
    received_hits,
    velocity_added,
    combos_started,
    times_reached,
    corner_push,
});

impl GetHit {
    /// What damage it takes is multiplied by now: its defence, and what `DefenceMulSet` set
    /// while it is being hit. Follows Ikemen-GO.
    pub(crate) fn damage_multiplier(&self, being_hit: bool) -> f32 {
        if being_hit {
            self.defence_multiplier * self.defence_multiplier_set
        } else {
            self.defence_multiplier
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_type_and_velocity_a_knockout_added_are_answered() {
        let mut get_hit = GetHit::new(60, 1.0, 1.0);
        get_hit.hit_type = HitType::Low.number();
        get_hit.velocity_added = GameVector::new(-2.5, -3.0);
        assert_eq!(
            get_hit.value(HitVarKey::Type, false),
            StoredValue::Int(HitType::Low.number())
        );
        assert_eq!(get_hit.value(HitVarKey::VelocityAddX, false), StoredValue::Float(-2.5));
        assert_eq!(get_hit.value(HitVarKey::VelocityAddY, false), StoredValue::Float(-3.0));
    }

    #[test]
    fn before_any_hit_its_stun_is_over_and_a_hit_defs_defaults_are_read() {
        let get_hit = GetHit::new(60, 1.0, 1.0);
        assert_eq!(
            get_hit.value(HitVarKey::HitTime, false),
            StoredValue::Int(-1),
            "HitOver"
        );
        assert_eq!(get_hit.value(HitVarKey::AccelerationY, false), StoredValue::Float(0.35));
        assert_eq!(get_hit.value(HitVarKey::FallVelocityY, false), StoredValue::Float(-4.5));
        assert_eq!(get_hit.value(HitVarKey::FallRecover, false), StoredValue::Int(0));
        assert_eq!(get_hit.value(HitVarKey::FallKill, false), StoredValue::Int(0));
        assert_eq!(get_hit.value(HitVarKey::RecoverTime, false), StoredValue::Int(60));
        assert_eq!(
            get_hit.value(HitVarKey::FallShakeDirection, false),
            StoredValue::Float(0.0)
        );
        assert_eq!(
            get_hit.value(HitVarKey::FallVelocityX, false),
            StoredValue::Float(KEEP_FALL_VELOCITY)
        );
        // In a game twice as wide, twice as many game units.
        let wider = GetHit::new(60, 1.0, 2.0);
        assert_eq!(wider.value(HitVarKey::AccelerationY, false), StoredValue::Float(0.7));
        assert_eq!(wider.value(HitVarKey::FallVelocityY, false), StoredValue::Float(-9.0));
    }

    #[test]
    fn chain_id_is_the_last_hits_id_above_0_and_else_0() {
        let mut get_hit = GetHit::new(60, 1.0, 1.0);
        assert_eq!(
            get_hit.value(HitVarKey::ChainId, false),
            StoredValue::Int(0),
            "before any hit"
        );
        get_hit.hit_id = 5;
        assert_eq!(get_hit.value(HitVarKey::ChainId, false), StoredValue::Int(5));
        get_hit.hit_id = NO_ID;
        assert_eq!(
            get_hit.value(HitVarKey::ChainId, false),
            StoredValue::Int(0),
            "a hit with no id"
        );
        get_hit.hit_id = 0;
        assert_eq!(get_hit.value(HitVarKey::ChainId, false), StoredValue::Int(0));
    }

    #[test]
    fn defence_mul_set_counts_only_while_being_hit() {
        let mut get_hit = GetHit::new(60, 1.0, 1.0);
        get_hit.defence_multiplier_set = 0.5;
        assert_eq!(get_hit.damage_multiplier(true), 0.5);
        assert_eq!(get_hit.damage_multiplier(false), 1.0);
    }
}
