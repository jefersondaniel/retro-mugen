//! [`HitDefinition`]: what a `HitDef` or `ReversalDef` said when it fired, worked out once.

use mugen_expressions::{ExpressionId, HitAttributes};
use mugen_geometry::GameVector;
use mugen_sounds::SoundId;
use mugen_states::{
    AffectedTeam, CharacterStates, ExpressionPair, HitAnimationType, HitDefinitionParameters, HitFlags, HitType,
    PriorityClass, ShakeParameters, SoundReference, SparkReference,
};

use crate::fight_tick::FightTick;
use crate::palette_effect::PaletteEffect;

/// `priority` when it isn't written.
const DEFAULT_PRIORITY: i32 = 4;
/// What `p1stateno` and `p2stateno` say for no change of state, as when they aren't written.
/// Any value below it says the same.
const NO_STATE_CHANGE: i32 = -1;
/// `p1sprpriority` and `p2sprpriority` when they aren't written, as the docs say.
const DEFAULT_ATTACKER_SPRITE_PRIORITY: i32 = 1;
const DEFAULT_TARGET_SPRITE_PRIORITY: i32 = 0;
/// `numhits` when it isn't written.
const DEFAULT_NUMBER_OF_HITS: i32 = 1;
/// `id` when it isn't written.
const DEFAULT_ID: i32 = 0;
/// The lowest `id` a `HitDef` keeps.
const LEAST_ID: i32 = 0;
/// `air.hittime` and `down.hittime` when they aren't written.
const DEFAULT_AIR_HIT_TIME: i32 = 20;
/// `yaccel` when it isn't written, in units of a game 320 wide.
pub(crate) const DEFAULT_Y_ACCELERATION: f64 = 0.35;
/// `fall.yvelocity` when it isn't written, in units of a game 320 wide.
pub(crate) const DEFAULT_FALL_VELOCITY_Y: f64 = -4.5;
/// `fall.recovertime` when it isn't written, as the docs say. Any value written is taken as it
/// is. Follows Ikemen-GO.
const DEFAULT_FALL_RECOVER_TIME: i32 = 4;
/// What `airguard.velocity` is of `air.velocity` when it isn't written.
const AIR_GUARD_VELOCITY_SHARE: [f64; 2] = [1.5, 0.5];
/// What a corner push is of `guard.velocity` when it isn't written, for attacks not made in the air.
const CORNER_PUSH_SHARE: f64 = 1.3;
/// `mugen.cfg`'s `Default.Attack.LifeToPowerMul` and `Default.GetHit.LifeToPowerMul`: the power
/// a hit gives each side when it doesn't say, per point of its damage.
const ATTACKER_POWER_PER_DAMAGE: f32 = 0.7;
const TARGET_POWER_PER_DAMAGE: f32 = 0.6;
/// What a guard gives of the power of a hit, when it doesn't say: half, as the docs say.
const GUARD_POWER_SHARE: f32 = 0.5;
/// `fall.envshake` when it isn't written.
const DEFAULT_SHAKE_FREQUENCY: f32 = 60.0;
const DEFAULT_SHAKE_AMPLITUDE: i32 = -4;
/// From this frequency, a shake that names no phase starts at a quarter turn.
const QUARTER_PHASE_FROM_FREQUENCY: f32 = 90.0;
const QUARTER_PHASE: f32 = 90.0;
/// What a spark number says when it wants none.
pub(crate) const NO_SPARK: i32 = -1;
/// What `chainid` and `nochainid` say when they name none.
pub(crate) const NO_ID: i32 = -1;
/// The width defaults that are lengths are written for.
pub(crate) const REFERENCE_GAME_WIDTH: f64 = 320.0;

/// A spark: which action, and from whose file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Spark {
    pub from_character: bool,
    /// [`NO_SPARK`] for none.
    pub number: i32,
}

/// A sound a hit plays: one of the fight's, or of the attacker's character.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HitSound {
    pub from_fight: bool,
    pub sound: SoundId,
}

/// A velocity a hit gives, as written: `x` negative is away from the attacker.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct HitVelocity {
    pub x: f64,
    pub y: f64,
}

/// Everything a `HitDef` or `ReversalDef` said when it fired, with its defaults filled in.
/// Lengths and velocities are in game units. Velocities' and corner pushes' `x` are as written:
/// negative is away from the attacker for whom it hits, and back for the attacker.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct HitDefinition {
    pub attributes: HitAttributes,
    /// What it reverses, for a `ReversalDef`.
    pub reversal_attributes: Option<HitAttributes>,
    pub hit_flags: HitFlags,
    pub guard_flags: HitFlags,
    pub affected_team: AffectedTeam,
    pub animation_type: HitAnimationType,
    pub air_animation_type: HitAnimationType,
    pub fall_animation_type: HitAnimationType,
    pub priority: i32,
    pub priority_class: PriorityClass,
    /// As written: the attacker's attack multiplier and the target's defence scale it when it
    /// lands, together. Follows Ikemen-GO.
    pub damage: i32,
    pub guard_damage: i32,
    /// The attacker's attack multiplier when it fired, which a projectile's hits keep. A
    /// player's own hits take the one it has when they land.
    pub attack_multiplier: f32,
    /// Hit and guard, the attacker's pause and the target's shake.
    pub pause_time: [i32; 2],
    pub guard_pause_time: [i32; 2],
    pub spark: Spark,
    pub guard_spark: Spark,
    pub spark_position: GameVector,
    pub hit_sound: Option<HitSound>,
    pub guard_sound: Option<HitSound>,
    pub ground_type: HitType,
    pub air_type: HitType,
    pub ground_slide_time: i32,
    pub guard_slide_time: i32,
    pub ground_hit_time: i32,
    pub guard_hit_time: i32,
    pub air_hit_time: i32,
    pub down_hit_time: i32,
    pub guard_control_time: i32,
    pub air_guard_control_time: i32,
    /// `guard.dist`, which replaces the attacker's when written.
    pub guard_distance: Option<f64>,
    pub y_acceleration: f64,
    pub ground_velocity: HitVelocity,
    pub guard_velocity: f64,
    pub air_velocity: HitVelocity,
    pub air_guard_velocity: HitVelocity,
    pub down_velocity: HitVelocity,
    pub ground_corner_push: f64,
    pub air_corner_push: f64,
    pub down_corner_push: f64,
    pub guard_corner_push: f64,
    pub air_guard_corner_push: f64,
    /// `snap`, where written, stands for both.
    pub minimum_distance: [Option<f64>; 2],
    pub maximum_distance: [Option<f64>; 2],
    pub snap: [Option<f64>; 2],
    pub snap_time: i32,
    pub attacker_sprite_priority: i32,
    pub target_sprite_priority: i32,
    pub attacker_facing: i32,
    pub attacker_gets_target_facing: i32,
    pub target_facing: i32,
    /// `None` for no change of state, also for a negative number.
    pub attacker_state: Option<i32>,
    pub target_state: Option<i32>,
    pub target_gets_attacker_states: bool,
    /// The character whose states its attacker ran when it fired, which `p2getp1state` puts a
    /// target in: a projectile or a hit that lands later still gives those.
    pub state_owner: usize,
    pub force_stand: bool,
    pub fall: bool,
    pub air_fall: bool,
    /// `None` keeps what it has.
    pub fall_velocity_x: Option<f64>,
    pub fall_velocity_y: f64,
    pub fall_recover: bool,
    pub fall_recover_time: i32,
    pub fall_damage: i32,
    pub force_no_fall: bool,
    pub down_bounce: bool,
    pub id: i32,
    pub chain_id: i32,
    pub no_chain_id: [i32; 2],
    pub hit_once: bool,
    pub kill: bool,
    pub guard_kill: bool,
    pub fall_kill: bool,
    pub number_of_hits: i32,
    /// Hit and guard.
    pub get_power: [i32; 2],
    pub give_power: [i32; 2],
    /// How the screen shakes when it hits.
    pub shake: Shake,
    /// What it does to the colours of whom it hits, when it says anything.
    pub palette_effect: Option<PaletteEffect>,
    pub fall_shake: Shake,
}

/// How the screen shakes: `EnvShake`, and a hit's `envshake` and `fall.envshake`. The
/// amplitude is in the units of the character that asked.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Shake {
    pub time: i32,
    pub frequency: f32,
    pub amplitude: i32,
    pub phase: f32,
    /// Game units per unit of `amplitude`: those of the states that asked for it, which a fall's
    /// shake keeps from the attack that left it.
    pub units: f64,
}

impl FightTick<'_> {
    /// What `parameters` say, with the defaults of what isn't written. No time is no shake.
    pub(crate) fn evaluate_shake(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: &ShakeParameters,
    ) -> Shake {
        // A negative frequency is none. Follows Ikemen-GO.
        let frequency = self
            .optional_float(slot, states, parameters.frequency)
            .map_or(DEFAULT_SHAKE_FREQUENCY, |value| (value as f32).max(0.0));
        let default_phase = if frequency >= QUARTER_PHASE_FROM_FREQUENCY {
            QUARTER_PHASE
        } else {
            0.0
        };
        Shake {
            time: self.optional_int(slot, states, parameters.time).unwrap_or(0),
            frequency,
            amplitude: self
                .optional_int(slot, states, parameters.amplitude)
                .unwrap_or(DEFAULT_SHAKE_AMPLITUDE),
            phase: self
                .optional_float(slot, states, parameters.phase)
                .map_or(default_phase, |value| value as f32),
            units: self.world.running_scale(slot),
        }
    }

    fn optional_int(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>) -> Option<i32> {
        id.map(|id| self.evaluate_int(slot, states, id))
    }

    fn optional_float(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>) -> Option<f64> {
        id.map(|id| self.evaluate_float(slot, states, id))
    }

    fn hit_sound(&mut self, slot: usize, states: &CharacterStates, sound: SoundReference) -> Option<HitSound> {
        let group = self.optional_int(slot, states, sound.group)?;
        let number = self.optional_int(slot, states, sound.number).unwrap_or(0);
        (group >= 0 && number >= 0).then_some(HitSound {
            from_fight: sound.from_fight,
            sound: SoundId::new(group, number),
        })
    }

    fn spark(&mut self, slot: usize, states: &CharacterStates, spark: SparkReference, or: i32) -> Spark {
        Spark {
            from_character: spark.from_character,
            number: self.optional_int(slot, states, spark.number).unwrap_or(or),
        }
    }

    fn optional_pair_float(&mut self, slot: usize, states: &CharacterStates, pair: ExpressionPair) -> [Option<f64>; 2] {
        pair.map(|id| self.optional_float(slot, states, id))
    }

    fn optional_pair_int(&mut self, slot: usize, states: &CharacterStates, pair: ExpressionPair) -> [Option<i32>; 2] {
        pair.map(|id| self.optional_int(slot, states, id))
    }

    fn flag(&mut self, slot: usize, states: &CharacterStates, id: Option<ExpressionId>, default: bool) -> bool {
        self.optional_int(slot, states, id).map_or(default, |value| value != 0)
    }

    /// Works out what a `HitDef` or `ReversalDef` says when it fires. Lengths are in the
    /// coordinates of the state that runs it.
    ///
    /// Each parameter written is worked out once, in a fixed order, damage first. One that isn't
    /// written and defaults to another takes the value that one came to, without working its
    /// expression out again. Follows Ikemen-GO, as do the defaults below where the docs say
    /// nothing or differ.
    pub(crate) fn evaluate_hit_definition(
        &mut self,
        slot: usize,
        states: &CharacterStates,
        parameters: &HitDefinitionParameters,
    ) -> HitDefinition {
        let scale = self.world.running_scale(slot);
        let reference = self.world.data.game_width as f64 / REFERENCE_GAME_WIDTH;
        let constants = &self.world.character_of(slot).constants;
        let (spark_number, guard_spark_number) = (constants.spark_number, constants.guard_spark_number);
        let attacker = &self.world.players[slot];
        let (attack_multiplier, state_owner) = (attacker.attack.attack_multiplier, attacker.state_owner);
        let lengths = |values: [Option<f64>; 2]| values.map(|value| value.map(|value| value * scale));

        let [damage, guard_damage] = self.optional_pair_int(slot, states, parameters.damage);
        let (damage, guard_damage) = (damage.unwrap_or(0), guard_damage.unwrap_or(0));
        // Not clamped: a priority out of the documented range is taken as it is.
        let priority = self
            .optional_int(slot, states, parameters.priority)
            .unwrap_or(DEFAULT_PRIORITY);
        let [pause, shake] = self.optional_pair_int(slot, states, parameters.pause_time);
        let pause_time = [pause.unwrap_or(0), shake.unwrap_or(0)];
        let [guard_pause, guard_shake] = self.optional_pair_int(slot, states, parameters.guard_pause_time);
        let guard_pause_time = [
            guard_pause.unwrap_or(pause_time[0]),
            guard_shake.unwrap_or(pause_time[1]),
        ];
        let spark = self.spark(slot, states, parameters.spark, spark_number);
        let guard_spark = self.spark(slot, states, parameters.guard_spark, guard_spark_number);
        let [spark_x, spark_y] = lengths(self.optional_pair_float(slot, states, parameters.spark_position));
        let spark_position = GameVector::new(spark_x.unwrap_or(0.0), spark_y.unwrap_or(0.0));
        let hit_sound = self.hit_sound(slot, states, parameters.hit_sound);
        let guard_sound = self.hit_sound(slot, states, parameters.guard_sound);
        let ground_type = parameters.ground_type;
        let air_type = parameters.air_type.unwrap_or(ground_type);
        let ground_slide_time = self
            .optional_int(slot, states, parameters.ground_slide_time)
            .unwrap_or(0);
        // The sources disagree on what a guard's times default to. Both default to the ground's own
        // here. For the hit time that is the documentation and the MUGEN Dictionary, where Ikemen-GO
        // takes `ground.slidetime`. For the slide time the documentation and Ikemen-GO name
        // `guard.hittime`, and authors `ground.slidetime`:
        // - https://w.atwiki.jp/mugencns/pages/237.html
        // - https://carloswiki.com/MUGEN%20Dictionary/sctrls/HitDef.html
        // - https://mugenguild.com/forum/topics/trying-apply-proper-hit-stun-and-guard-stun-get-proper-frame-advantages-178274.msg2324902.html#msg2324902
        let guard_slide_time = self
            .optional_int(slot, states, parameters.guard_slide_time)
            .unwrap_or(ground_slide_time);
        let ground_hit_time = self.optional_int(slot, states, parameters.ground_hit_time).unwrap_or(0);
        let guard_hit_time = self
            .optional_int(slot, states, parameters.guard_hit_time)
            .unwrap_or(ground_hit_time);
        let air_hit_time = self
            .optional_int(slot, states, parameters.air_hit_time)
            .unwrap_or(DEFAULT_AIR_HIT_TIME);
        let guard_control_time = self
            .optional_int(slot, states, parameters.guard_control_time)
            .unwrap_or(guard_slide_time);
        // A negative distance is left out, keeping the attacker's.
        let guard_distance = self
            .optional_float(slot, states, parameters.guard_distance)
            .filter(|distance| *distance >= 0.0)
            .map(|distance| distance * scale);
        let y_acceleration = self
            .optional_float(slot, states, parameters.y_acceleration)
            .map_or(DEFAULT_Y_ACCELERATION * reference, |value| value * scale);
        let [ground_x, ground_y] = lengths(self.optional_pair_float(slot, states, parameters.ground_velocity));
        let ground_velocity = HitVelocity {
            x: ground_x.unwrap_or(0.0),
            y: ground_y.unwrap_or(0.0),
        };
        let guard_velocity = self
            .optional_float(slot, states, parameters.guard_velocity)
            .map_or(ground_velocity.x, |value| value * scale);
        let [air_x, air_y] = lengths(self.optional_pair_float(slot, states, parameters.air_velocity));
        let air_velocity = HitVelocity {
            x: air_x.unwrap_or(0.0),
            y: air_y.unwrap_or(0.0),
        };
        let [air_guard_x, air_guard_y] = lengths(self.optional_pair_float(slot, states, parameters.air_guard_velocity));
        let air_guard_velocity = HitVelocity {
            x: air_guard_x.unwrap_or(air_velocity.x * AIR_GUARD_VELOCITY_SHARE[0]),
            y: air_guard_y.unwrap_or(air_velocity.y * AIR_GUARD_VELOCITY_SHARE[1]),
        };
        let [ground_push, air_push, down_push, guard_push, air_guard_push] = [
            parameters.ground_corner_push,
            parameters.air_corner_push,
            parameters.down_corner_push,
            parameters.guard_corner_push,
            parameters.air_guard_corner_push,
        ]
        .map(|id| self.optional_float(slot, states, id).map(|value| value * scale));
        let made_in_the_air = parameters.attributes.states & HitAttributes::AIR != 0;
        let ground_corner_push = ground_push.unwrap_or(if made_in_the_air {
            0.0
        } else {
            guard_velocity * CORNER_PUSH_SHARE
        });
        let air_guard_control_time = self
            .optional_int(slot, states, parameters.air_guard_control_time)
            .unwrap_or(guard_control_time);
        let minimum_distance = lengths(self.optional_pair_float(slot, states, parameters.minimum_distance));
        let maximum_distance = lengths(self.optional_pair_float(slot, states, parameters.maximum_distance));
        let snap = lengths(self.optional_pair_float(slot, states, parameters.snap));
        // Taken as it is: a negative time holds as long as the target is being hit.
        let snap_time = self.optional_int(slot, states, parameters.snap_time).unwrap_or(0);
        let attacker_sprite_priority = self
            .optional_int(slot, states, parameters.attacker_sprite_priority)
            .unwrap_or(DEFAULT_ATTACKER_SPRITE_PRIORITY);
        let target_sprite_priority = self
            .optional_int(slot, states, parameters.target_sprite_priority)
            .unwrap_or(DEFAULT_TARGET_SPRITE_PRIORITY);
        let attacker_facing = self.optional_int(slot, states, parameters.attacker_facing).unwrap_or(0);
        let attacker_gets_target_facing = self
            .optional_int(slot, states, parameters.attacker_gets_target_facing)
            .unwrap_or(0);
        let target_facing = self.optional_int(slot, states, parameters.target_facing).unwrap_or(0);
        let attacker_state = self
            .optional_int(slot, states, parameters.attacker_state)
            .filter(|state| *state > NO_STATE_CHANGE);
        let target_state = self
            .optional_int(slot, states, parameters.target_state)
            .filter(|state| *state > NO_STATE_CHANGE);
        // On when `p2stateno` is written, as the docs say.
        let target_gets_attacker_states = self.flag(
            slot,
            states,
            parameters.target_gets_attacker_states,
            parameters.target_state.is_some(),
        );
        let force_stand = self.flag(slot, states, parameters.force_stand, ground_velocity.y != 0.0);
        let fall = self.flag(slot, states, parameters.fall, false);
        let fall_velocity_x = self
            .optional_float(slot, states, parameters.fall_velocity_x)
            .map(|value| value * scale);
        let fall_velocity_y = self
            .optional_float(slot, states, parameters.fall_velocity_y)
            .map_or(DEFAULT_FALL_VELOCITY_Y * reference, |value| value * scale);
        let fall_recover = self.flag(slot, states, parameters.fall_recover, true);
        let fall_recover_time = self
            .optional_int(slot, states, parameters.fall_recover_time)
            .unwrap_or(DEFAULT_FALL_RECOVER_TIME);
        let fall_damage = self.optional_int(slot, states, parameters.fall_damage).unwrap_or(0);
        let air_fall = self.flag(slot, states, parameters.air_fall, fall);
        let force_no_fall = self.flag(slot, states, parameters.force_no_fall, false);
        let [down_x, down_y] = lengths(self.optional_pair_float(slot, states, parameters.down_velocity));
        let down_velocity = HitVelocity {
            x: down_x.unwrap_or(air_velocity.x),
            y: down_y.unwrap_or(air_velocity.y),
        };
        let down_hit_time = self
            .optional_int(slot, states, parameters.down_hit_time)
            .unwrap_or(DEFAULT_AIR_HIT_TIME);
        let down_bounce = self.flag(slot, states, parameters.down_bounce, false);
        // Follows Ikemen-GO: an `id` below 0 is 0.
        let id = self
            .optional_int(slot, states, parameters.id)
            .unwrap_or(DEFAULT_ID)
            .max(LEAST_ID);
        // A `chainID` equal to a `nochainID` is kept with it.
        let chain_id = self.optional_int(slot, states, parameters.chain_id).unwrap_or(NO_ID);
        let no_chain_id = self
            .optional_pair_int(slot, states, parameters.no_chain_id)
            .map(|id| id.unwrap_or(NO_ID));
        let hit_once = self.flag(slot, states, parameters.hit_once, parameters.attributes.is_throw());
        let kill = self.flag(slot, states, parameters.kill, true);
        let guard_kill = self.flag(slot, states, parameters.guard_kill, true);
        let fall_kill = self.flag(slot, states, parameters.fall_kill, true);
        let number_of_hits = self
            .optional_int(slot, states, parameters.number_of_hits)
            .unwrap_or(DEFAULT_NUMBER_OF_HITS);
        let [get_power, guard_get_power] = self.optional_pair_int(slot, states, parameters.get_power);
        let get_power = get_power.unwrap_or_else(|| share_of_damage(damage, ATTACKER_POWER_PER_DAMAGE));
        let get_power = [get_power, guard_get_power.unwrap_or_else(|| guard_power(get_power))];
        let [give_power, guard_give_power] = self.optional_pair_int(slot, states, parameters.give_power);
        let give_power = give_power.unwrap_or_else(|| share_of_damage(damage, TARGET_POWER_PER_DAMAGE));
        let give_power = [give_power, guard_give_power.unwrap_or_else(|| guard_power(give_power))];
        let shake = self.evaluate_shake(slot, states, &parameters.shake);
        let fall_shake = self.evaluate_shake(slot, states, &parameters.fall_shake);
        let palette = &parameters.palette_effect;
        let says_palette_effect = palette.time.is_some()
            || palette.add.iter().any(Option::is_some)
            || palette.multiply.iter().any(Option::is_some)
            || palette.sine_add.iter().any(Option::is_some)
            || palette.invert_all.is_some()
            || palette.color.is_some();
        // Only an effect with time to last is given. Follows Ikemen-GO.
        let palette_effect = if says_palette_effect {
            Some(self.evaluate_palette_effect(slot, states, palette)).filter(|effect| effect.time > 0)
        } else {
            None
        };

        let air_animation_type = parameters.air_animation_type.unwrap_or(parameters.animation_type);
        let fall_animation_type = parameters.fall_animation_type.unwrap_or(match air_animation_type {
            HitAnimationType::Up | HitAnimationType::DiagonalUp => air_animation_type,
            _ => HitAnimationType::Back,
        });
        // `snap` stands for both distances on the axes it names.
        let minimum_distance = [0, 1].map(|axis| snap[axis].or(minimum_distance[axis]));
        let maximum_distance = [0, 1].map(|axis| snap[axis].or(maximum_distance[axis]));
        HitDefinition {
            attributes: parameters.attributes,
            reversal_attributes: parameters.reversal_attributes,
            hit_flags: parameters.hit_flags,
            guard_flags: parameters.guard_flags,
            affected_team: parameters.affected_team,
            animation_type: parameters.animation_type,
            air_animation_type,
            fall_animation_type,
            priority,
            priority_class: parameters.priority_class,
            damage,
            guard_damage,
            attack_multiplier,
            pause_time,
            guard_pause_time,
            spark,
            guard_spark,
            spark_position,
            hit_sound,
            guard_sound,
            ground_type,
            air_type,
            ground_slide_time,
            guard_slide_time,
            ground_hit_time,
            guard_hit_time,
            air_hit_time,
            down_hit_time,
            guard_control_time,
            air_guard_control_time,
            guard_distance,
            y_acceleration,
            ground_velocity,
            guard_velocity,
            air_velocity,
            air_guard_velocity,
            down_velocity,
            ground_corner_push,
            air_corner_push: air_push.unwrap_or(ground_corner_push),
            down_corner_push: down_push.unwrap_or(ground_corner_push),
            guard_corner_push: guard_push.unwrap_or(ground_corner_push),
            air_guard_corner_push: air_guard_push.unwrap_or(ground_corner_push),
            minimum_distance,
            maximum_distance,
            snap,
            snap_time,
            attacker_sprite_priority,
            target_sprite_priority,
            attacker_facing,
            attacker_gets_target_facing,
            target_facing,
            attacker_state,
            target_state,
            target_gets_attacker_states,
            state_owner,
            force_stand,
            fall,
            air_fall,
            fall_velocity_x,
            fall_velocity_y,
            fall_recover,
            fall_recover_time,
            fall_damage,
            force_no_fall,
            down_bounce,
            id,
            chain_id,
            no_chain_id,
            hit_once,
            kill,
            guard_kill,
            fall_kill,
            number_of_hits,
            get_power,
            give_power,
            shake,
            palette_effect,
            fall_shake,
        }
    }
}

/// The power a hit gives for `damage` when none is written: `per_damage` of it, cut to a whole
/// number, in single precision. Follows Ikemen-GO.
fn share_of_damage(damage: i32, per_damage: f32) -> i32 {
    (per_damage * damage as f32) as i32
}

/// The power a guard gives when none is written: [`GUARD_POWER_SHARE`] of what the hit gives,
/// cut to a whole number. Follows Ikemen-GO.
fn guard_power(hit_power: i32) -> i32 {
    (hit_power as f32 * GUARD_POWER_SHARE) as i32
}

crate::digest_fields!(Spark { from_character, number });
crate::digest_fields!(HitSound { from_fight, sound });
crate::digest_fields!(HitVelocity { x, y });
crate::digest_fields!(Shake {
    time,
    frequency,
    amplitude,
    phase,
    units
});
crate::digest_fields!(HitDefinition {
    attributes,
    reversal_attributes,
    hit_flags,
    guard_flags,
    affected_team,
    animation_type,
    air_animation_type,
    fall_animation_type,
    priority,
    priority_class,
    damage,
    guard_damage,
    attack_multiplier,
    pause_time,
    guard_pause_time,
    spark,
    guard_spark,
    spark_position,
    hit_sound,
    guard_sound,
    ground_type,
    air_type,
    ground_slide_time,
    guard_slide_time,
    ground_hit_time,
    guard_hit_time,
    air_hit_time,
    down_hit_time,
    guard_control_time,
    air_guard_control_time,
    guard_distance,
    y_acceleration,
    ground_velocity,
    guard_velocity,
    air_velocity,
    air_guard_velocity,
    down_velocity,
    ground_corner_push,
    air_corner_push,
    down_corner_push,
    guard_corner_push,
    air_guard_corner_push,
    minimum_distance,
    maximum_distance,
    snap,
    snap_time,
    attacker_sprite_priority,
    target_sprite_priority,
    attacker_facing,
    attacker_gets_target_facing,
    target_facing,
    attacker_state,
    target_state,
    target_gets_attacker_states,
    state_owner,
    force_stand,
    fall,
    air_fall,
    fall_velocity_x,
    fall_velocity_y,
    fall_recover,
    fall_recover_time,
    fall_damage,
    force_no_fall,
    down_bounce,
    id,
    chain_id,
    no_chain_id,
    hit_once,
    kill,
    guard_kill,
    fall_kill,
    number_of_hits,
    get_power,
    give_power,
    shake,
    palette_effect,
    fall_shake,
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_not_written_is_a_share_of_the_damage_cut_to_a_whole_number() {
        assert_eq!(share_of_damage(10, ATTACKER_POWER_PER_DAMAGE), 7);
        assert_eq!(share_of_damage(10, TARGET_POWER_PER_DAMAGE), 6);
        // 0.7 × 15 is 10.5: cut, not rounded.
        assert_eq!(share_of_damage(15, ATTACKER_POWER_PER_DAMAGE), 10);
        assert_eq!(share_of_damage(-10, ATTACKER_POWER_PER_DAMAGE), -7, "cut toward zero");
    }

    #[test]
    fn a_guard_gives_half_the_power_of_the_hit_cut_to_a_whole_number() {
        assert_eq!(guard_power(7), 3);
        assert_eq!(guard_power(6), 3);
        assert_eq!(guard_power(1), 0);
    }
}
