//! [`HitVarKey`]: the keys `GetHitVar(...)` reads, and the unit of each.

use crate::{Unit, ValueType};

/// What `GetHitVar` answers about the last hit taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum HitVarKey {
    // The kind of hit.
    Type,
    AnimationType,
    AirType,
    GroundType,
    // Damage and counts.
    Damage,
    HitCount,
    FallCount,
    // Times.
    HitShakeTime,
    HitTime,
    SlideTime,
    ControlTime,
    RecoverTime,
    // Offsets, velocities and acceleration.
    OffsetX,
    OffsetY,
    OffsetZ,
    VelocityX,
    VelocityY,
    AccelerationY,
    // What a knockout adds to the velocity.
    VelocityAddX,
    VelocityAddY,
    // Which hit it was, and how it holds the player.
    ChainId,
    /// # Reference
    ///
    /// - Names: `guarded`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 when the last hit the player took was guarded, 0 when it landed or before any hit.
    Guarded,
    IsBound,
    // The fall, and the screen shake it ends with.
    Fall,
    FallDamage,
    FallVelocityX,
    FallVelocityY,
    FallRecover,
    FallTime,
    FallRecoverTime,
    FallKill,
    FallShakeTime,
    FallShakeFrequency,
    FallShakeAmplitude,
    FallShakePhase,
    FallShakeDirection,
}

impl HitVarKey {
    /// The key written as `name`, in lower case.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "type" => Self::Type,
            "animtype" => Self::AnimationType,
            "airtype" => Self::AirType,
            "groundtype" => Self::GroundType,
            "damage" => Self::Damage,
            "hitcount" => Self::HitCount,
            "fallcount" => Self::FallCount,
            "hitshaketime" => Self::HitShakeTime,
            "hittime" => Self::HitTime,
            "slidetime" => Self::SlideTime,
            "ctrltime" => Self::ControlTime,
            "recovertime" => Self::RecoverTime,
            "xoff" => Self::OffsetX,
            "yoff" => Self::OffsetY,
            "zoff" => Self::OffsetZ,
            "xvel" => Self::VelocityX,
            "yvel" => Self::VelocityY,
            "yaccel" => Self::AccelerationY,
            "xveladd" => Self::VelocityAddX,
            "yveladd" => Self::VelocityAddY,
            // The docs' list names `hitid`, and only `chainid` is explained.
            "chainid" | "hitid" => Self::ChainId,
            "guarded" => Self::Guarded,
            "isbound" => Self::IsBound,
            "fall" => Self::Fall,
            "fall.damage" => Self::FallDamage,
            "fall.xvel" => Self::FallVelocityX,
            "fall.yvel" => Self::FallVelocityY,
            "fall.recover" => Self::FallRecover,
            "fall.time" => Self::FallTime,
            "fall.recovertime" => Self::FallRecoverTime,
            "fall.kill" => Self::FallKill,
            "fall.envshake.time" => Self::FallShakeTime,
            "fall.envshake.freq" => Self::FallShakeFrequency,
            "fall.envshake.ampl" => Self::FallShakeAmplitude,
            "fall.envshake.phase" => Self::FallShakePhase,
            // Follows Ikemen-GO, where it is the angle a fall's screen shake runs at, in degrees.
            // The docs list neither it nor a `HitDef` parameter that sets it, so it answers 0.
            "fall.envshake.dir" => Self::FallShakeDirection,
            _ => return None,
        })
    }

    /// The unit of its answer. Follows Ikemen-GO: lengths, velocities and accelerations,
    /// `xveladd` and `yveladd` among them, are in the asker's coordinates, and the screen
    /// shake's frequency, phase and angle mean the same at any size.
    pub fn unit(self) -> Unit {
        match self {
            Self::OffsetX
            | Self::OffsetY
            | Self::OffsetZ
            | Self::VelocityX
            | Self::VelocityY
            | Self::AccelerationY
            | Self::FallVelocityX
            | Self::FallVelocityY
            | Self::VelocityAddX
            | Self::VelocityAddY => Unit::Local,
            Self::FallShakeAmplitude => Unit::LocalTruncated,
            _ => Unit::None,
        }
    }

    /// What it answers as. Follows Ikemen-GO, and the docs, which give `xveladd`, `yveladd` and
    /// the screen shake's frequency and phase as floats: what has a [`Unit::Local`] answers as a
    /// float, and so do the screen shake's frequency, phase and angle.
    pub fn value_type(self) -> ValueType {
        match self {
            Self::FallShakeFrequency | Self::FallShakePhase | Self::FallShakeDirection => ValueType::Float,
            other if other.unit() == Unit::Local => ValueType::Float,
            _ => ValueType::Int,
        }
    }
}
