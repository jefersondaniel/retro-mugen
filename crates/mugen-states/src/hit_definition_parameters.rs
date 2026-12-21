//! [`HitDefinitionParameters`]: what a `HitDef` or `ReversalDef` says, compiled when it loads
//! and worked out when it fires.

use mugen_expressions::{ExpressionId, HitAttributes};

use crate::{HitFlags, PaletteEffectParameters, ShakeParameters, SoundReference};

/// How a hit shows on whom it hits: `animtype` and its like.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum HitAnimationType {
    #[default]
    Light,
    Medium,
    Hard,
    Back,
    Up,
    DiagonalUp,
}

impl HitAnimationType {
    /// The value `GetHitVar(animtype)` answers.
    pub fn number(self) -> i32 {
        self as i32
    }

    /// Reads the first letter: `Med` is medium.
    pub fn from_text(written: &str) -> Option<Self> {
        Some(match written.trim().bytes().next()?.to_ascii_lowercase() {
            b'l' => Self::Light,
            b'm' => Self::Medium,
            b'h' => Self::Hard,
            b'b' => Self::Back,
            b'u' => Self::Up,
            b'd' => Self::DiagonalUp,
            _ => return None,
        })
    }
}

/// `ground.type` and `air.type`: where a hit lands on whom it hits.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum HitType {
    None,
    #[default]
    High,
    Low,
    Trip,
}

impl HitType {
    /// The value `GetHitVar(groundtype)` answers.
    pub fn number(self) -> i32 {
        self as i32
    }

    pub fn from_text(written: &str) -> Option<Self> {
        Some(match written.trim().bytes().next()?.to_ascii_lowercase() {
            b'n' => Self::None,
            b'h' => Self::High,
            b'l' => Self::Low,
            b't' => Self::Trip,
            _ => return None,
        })
    }
}

/// The second value of `priority`: what happens when two attacks of the same priority meet.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PriorityClass {
    #[default]
    Hit,
    Miss,
    Dodge,
}

impl PriorityClass {
    pub fn from_text(written: &str) -> Option<Self> {
        Some(match written.trim().bytes().next()?.to_ascii_lowercase() {
            b'h' => Self::Hit,
            b'm' => Self::Miss,
            b'd' => Self::Dodge,
            _ => return None,
        })
    }
}

/// `affectteam`: whose players an attack reaches.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AffectedTeam {
    #[default]
    Enemy,
    Friend,
    Both,
}

impl AffectedTeam {
    pub fn from_text(written: &str) -> Option<Self> {
        Some(match written.trim().bytes().next()?.to_ascii_lowercase() {
            b'e' => Self::Enemy,
            b'f' => Self::Friend,
            b'b' => Self::Both,
            _ => return None,
        })
    }
}

/// A spark as written: `S2` is one of the character's own actions, `2` one of the fight's.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SparkReference {
    pub from_character: bool,
    /// `None` when it isn't written, for the character's `sparkno` or `guard.sparkno`.
    pub number: Option<ExpressionId>,
}

/// Two values written as one, either of which may be left out.
pub type ExpressionPair = [Option<ExpressionId>; 2];

/// Everything a `HitDef` can say, as the expressions to work out when it fires: every parameter
/// is worked out then, once. What is written in letters is read now.
/// A `ReversalDef` says the same, with what it reverses.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HitDefinitionParameters {
    pub attributes: HitAttributes,
    /// `ReversalDef`'s `reversal.attr`: what attacks it reverses. `None` for a `HitDef`.
    pub reversal_attributes: Option<HitAttributes>,
    pub hit_flags: HitFlags,
    pub guard_flags: HitFlags,
    pub affected_team: AffectedTeam,
    pub animation_type: HitAnimationType,
    pub air_animation_type: Option<HitAnimationType>,
    pub fall_animation_type: Option<HitAnimationType>,
    pub priority: Option<ExpressionId>,
    pub priority_class: PriorityClass,
    /// Hit and guard damage.
    pub damage: ExpressionPair,
    /// The attacker's pause and the shake of whom it hits.
    pub pause_time: ExpressionPair,
    pub guard_pause_time: ExpressionPair,
    pub spark: SparkReference,
    pub guard_spark: SparkReference,
    pub spark_position: ExpressionPair,
    pub hit_sound: SoundReference,
    pub guard_sound: SoundReference,
    pub ground_type: HitType,
    pub air_type: Option<HitType>,
    pub ground_slide_time: Option<ExpressionId>,
    pub guard_slide_time: Option<ExpressionId>,
    pub ground_hit_time: Option<ExpressionId>,
    pub guard_hit_time: Option<ExpressionId>,
    pub air_hit_time: Option<ExpressionId>,
    pub guard_control_time: Option<ExpressionId>,
    pub guard_distance: Option<ExpressionId>,
    pub y_acceleration: Option<ExpressionId>,
    pub ground_velocity: ExpressionPair,
    pub guard_velocity: Option<ExpressionId>,
    pub air_velocity: ExpressionPair,
    pub air_guard_velocity: ExpressionPair,
    pub ground_corner_push: Option<ExpressionId>,
    pub air_corner_push: Option<ExpressionId>,
    pub down_corner_push: Option<ExpressionId>,
    pub guard_corner_push: Option<ExpressionId>,
    pub air_guard_corner_push: Option<ExpressionId>,
    pub air_guard_control_time: Option<ExpressionId>,
    pub air_juggle: Option<ExpressionId>,
    pub minimum_distance: ExpressionPair,
    pub maximum_distance: ExpressionPair,
    /// `snap`'s position.
    pub snap: ExpressionPair,
    /// `snap`'s third value: how long whom it hits stays bound there.
    pub snap_time: Option<ExpressionId>,
    pub attacker_sprite_priority: Option<ExpressionId>,
    pub target_sprite_priority: Option<ExpressionId>,
    pub attacker_facing: Option<ExpressionId>,
    pub attacker_gets_target_facing: Option<ExpressionId>,
    pub target_facing: Option<ExpressionId>,
    pub attacker_state: Option<ExpressionId>,
    pub target_state: Option<ExpressionId>,
    pub target_gets_attacker_states: Option<ExpressionId>,
    pub force_stand: Option<ExpressionId>,
    pub fall: Option<ExpressionId>,
    pub fall_velocity_x: Option<ExpressionId>,
    pub fall_velocity_y: Option<ExpressionId>,
    pub fall_recover: Option<ExpressionId>,
    pub fall_recover_time: Option<ExpressionId>,
    pub fall_damage: Option<ExpressionId>,
    pub air_fall: Option<ExpressionId>,
    pub force_no_fall: Option<ExpressionId>,
    pub down_velocity: ExpressionPair,
    pub down_hit_time: Option<ExpressionId>,
    pub down_bounce: Option<ExpressionId>,
    pub id: Option<ExpressionId>,
    pub chain_id: Option<ExpressionId>,
    pub no_chain_id: ExpressionPair,
    pub hit_once: Option<ExpressionId>,
    pub kill: Option<ExpressionId>,
    pub guard_kill: Option<ExpressionId>,
    pub fall_kill: Option<ExpressionId>,
    pub number_of_hits: Option<ExpressionId>,
    pub get_power: ExpressionPair,
    pub give_power: ExpressionPair,
    /// `envshake.*`: how the screen shakes when it hits.
    pub shake: ShakeParameters,
    /// `fall.envshake.*`: how it shakes when whom it hits lands.
    pub fall_shake: ShakeParameters,
    /// `palfx.*`: what happens to the colours of whom it hits.
    pub palette_effect: PaletteEffectParameters,
}
