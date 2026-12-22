//! [`HitVarKey`]: the keys `GetHitVar(...)` reads, and the unit of each.

use crate::{Unit, ValueType};

/// What `GetHitVar` answers about the last hit taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum HitVarKey {
    // The kind of hit.
    /// # Reference
    ///
    /// - Names: `type`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The type of the last hit as it landed: its `air.type` when it found the player in the air,
    /// else its `ground.type`. 0 is none, 1 high, 2 low and 3 trip; 0 before any hit. Unlike
    /// `groundtype` and `airtype`, a hit from behind doesn't swap high and low here.
    Type,
    /// # Reference
    ///
    /// - Names: `animtype`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The animation type the last hit or guard shows: 0 light, 1 medium, 2 hard, 3 back, 4 up,
    /// 5 diagonal up; 0 before any hit. It is the hit's `fall.animtype` when it makes the player
    /// fall, its `air.animtype` in the air, and its `animtype` on the ground, where back, up and
    /// diagonal up answer 2 (hard) when the hit doesn't lift the player.
    AnimationType,
    /// # Reference
    ///
    /// - Names: `airtype`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The `air.type` of the last hit: 0 none, 1 high, 2 low, 3 trip; 0 before any hit. A hit
    /// from behind, when the player faces the way it strikes, answers high as low and low as high.
    AirType,
    /// # Reference
    ///
    /// - Names: `groundtype`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The `ground.type` of the last hit: 0 none, 1 high, 2 low, 3 trip; 0 before any hit. A hit
    /// from behind, when the player faces the way it strikes, answers high as low and low as high.
    GroundType,
    // Damage and counts.
    /// # Reference
    ///
    /// - Names: `damage`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The life the hits or guards that just landed take from the player, after its defence. The
    /// player's states read it on the first tick it is hit; the life comes off after they run, and
    /// then it answers 0.
    Damage,
    /// # Reference
    ///
    /// - Names: `hitcount`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The hits the player has taken in the current combo, the last one included: 1 for a hit
    /// that starts a combo, 1 more for each hit while it is still being hit. Guards don't count.
    /// 0 before any hit.
    HitCount,
    /// # Reference
    ///
    /// - Names: `fallcount`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How many times the player has hit the ground in the current combo: 1 more each time it
    /// enters the state of hitting the ground (5100) or of tripping (5070). It is 0 once the player
    /// is no longer being hit.
    FallCount,
    // Times.
    /// # Reference
    ///
    /// - Names: `hitshaketime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The ticks left that the player shakes, frozen, from the last hit or guard: the second value
    /// of the hit's `pausetime`, or of `guard.pausetime` for a guard. It counts down by 1 a tick
    /// to 0, and is 0 once the player is no longer being hit.
    HitShakeTime,
    /// # Reference
    ///
    /// - Names: `hittime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The ticks left before the player stops being stunned by the last hit or guard: the hit's
    /// `ground.hittime`, `air.hittime` (also for a hit on the ground that lifts it),
    /// `down.hittime` or `guard.hittime`. It counts down by 1 a tick once the shake is over, and
    /// stops at -1. It is -1 before any hit. Below 0 is what [HitOver](../hitover/) tells.
    HitTime,
    /// # Reference
    ///
    /// - Names: `slidetime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The ticks the last hit makes the player slide back: its `ground.slidetime`, or
    /// `guard.slidetime` for a guard. It doesn't count down. 0 before any hit.
    SlideTime,
    /// # Reference
    ///
    /// - Names: `ctrltime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// For a guard, the ticks before the player gets control back: the hit's `guard.ctrltime`, or
    /// `airguard.ctrltime` in the air. For a hit, its `ground.hittime`, `air.hittime` or
    /// `down.hittime`, by where it found the player. It doesn't count down. 0 before any hit.
    ControlTime,
    /// # Reference
    ///
    /// - Names: `recovertime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The ticks left before the player gets up from lying down. It starts at the character's
    /// `liedown.time` constant and counts down by 1 a tick in the lying down state (5110).
    /// Pressing buttons there, or while falling after a fall, takes time off it at random, and
    /// hitting the ground again in a combo halves it. It is back to `liedown.time` once the player
    /// is no longer being hit.
    RecoverTime,
    // Offsets, velocities and acceleration.
    /// # Reference
    ///
    /// - Names: `xoff`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How far across the last hit or guard moves the player, from where it is, to meet the
    /// hit's `snap`, `mindist` and `maxdist`. The move is made after the player's states run on
    /// the hit's first tick, and then it answers 0. 0 when nothing moves the player.
    OffsetX,
    /// # Reference
    ///
    /// - Names: `yoff`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How far up or down the last hit or guard moves the player, from where it is, to meet the
    /// hit's `snap`, `mindist` and `maxdist`. The move is made after the player's states run on
    /// the hit's first tick, and then it answers 0. 0 when nothing moves the player.
    OffsetY,
    /// # Reference
    ///
    /// - Names: `zoff`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Always 0: the fight has no depth.
    OffsetZ,
    /// # Reference
    ///
    /// - Names: `xvel`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The x velocity the last hit or guard gives the player, as it moves on the screen: positive
    /// to the right, negative to the left. It is the hit's `ground.velocity`, `air.velocity`,
    /// `down.velocity`, `guard.velocity` or `airguard.velocity`, with what a knockout adds.
    /// [HitVel](../hitvel/) X answers it as the player faces.
    VelocityX,
    /// # Reference
    ///
    /// - Names: `yvel`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The y velocity the last hit or guard gives the player: negative is up. It is the y of the
    /// hit's `ground.velocity`, `air.velocity`, `down.velocity` or `airguard.velocity`, with what
    /// a knockout adds; a guard on the ground gives 0. A hit on the ground that makes the player
    /// fall with no y velocity lifts it a little, by -0.001.
    VelocityY,
    /// # Reference
    ///
    /// - Names: `yaccel`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How fast the player falls while it is being hit: the last hit's `yaccel`. Before any hit,
    /// the `HitDef` default: 0.35 for a character 320 wide, 0.7 for one 640 wide.
    AccelerationY,
    // What a knockout adds to the velocity.
    /// # Reference
    ///
    /// - Names: `xveladd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// What a knockout added to the x velocity of the last hit, which throws the player further,
    /// as it moves on the screen. 0 for a hit that didn't knock out, a guard, a helper, or a
    /// player hit while lying down.
    VelocityAddX,
    /// # Reference
    ///
    /// - Names: `yveladd`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// What a knockout added to the y velocity of the last hit, which throws the player higher:
    /// negative is up. 0 for a hit that didn't knock out, a guard, a helper, or a player hit while
    /// lying down.
    VelocityAddY,
    // Which hit it was, and how it holds the player.
    /// # Reference
    ///
    /// - Names: `chainid`, `hitid`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The `id` of the last hit the player took or guarded, when it is above 0; else 0. It is 0
    /// before any hit and once the player is no longer being hit. Both names answer the same.
    ChainId,
    /// # Reference
    ///
    /// - Names: `guarded`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 when the last hit the player took was guarded, 0 when it landed or before any hit.
    Guarded,
    /// # Reference
    ///
    /// - Names: `isbound`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 while another player holds this one in place as its target, with `TargetBind` or the
    /// time of a hit's `snap`; else 0. A thrown state can read it to leave once nothing holds
    /// the player.
    IsBound,
    // The fall, and the screen shake it ends with.
    /// # Reference
    ///
    /// - Names: `fall`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 while the player falls from a hit, else 0. A hit with `fall` (or `air.fall` in the air)
    /// and a knockout make it 1. A guard, a hit with `forcenofall`, `HitFallSet` and the end of
    /// being hit can make it 0.
    Fall,
    /// # Reference
    ///
    /// - Names: `fall.damage`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The life the player loses when it reaches the ground from the fall: the last hit's
    /// `fall.damage`. Once `HitFallDamage` takes it, it answers 0.
    FallDamage,
    /// # Reference
    ///
    /// - Names: `fall.xvel`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The x velocity the player bounces with off the ground: the last hit's `fall.xvelocity`,
    /// positive forward, the way the player faces. -32760 when the hit doesn't set it, which keeps
    /// the x velocity the player has, and before any hit. Like any speed it is divided by the
    /// asking character's scale, -32760 too: in a 1280-wide game, a 320-wide character reads it as
    /// -8190. `HitFallSet` can change it.
    FallVelocityX,
    /// # Reference
    ///
    /// - Names: `fall.yvel`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The y velocity the player bounces with off the ground: the last hit's `fall.yvelocity`,
    /// negative up. Before any hit, the `HitDef` default: -4.5 for a character 320 wide, -9 for
    /// one 640 wide. `HitFallSet` can change it.
    FallVelocityY,
    /// # Reference
    ///
    /// - Names: `fall.recover`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 when the player can recover from the fall of the last hit, from its `fall.recover`; else
    /// 0, and 0 before any hit.
    FallRecover,
    /// # Reference
    ///
    /// - Names: `fall.time`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The ticks the player has been falling since the last hit or guard: from 0, 1 more each tick
    /// it is being hit and falls. [CanRecover](../canrecover/) is true once it reaches
    /// `fall.recovertime`, when `fall.recover` lets the player recover.
    FallTime,
    /// # Reference
    ///
    /// - Names: `fall.recovertime`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The ticks the player must fall before it can recover: the last hit's `fall.recovertime`,
    /// 4 when the hit doesn't set it. 0 before any hit.
    FallRecoverTime,
    /// # Reference
    ///
    /// - Names: `fall.kill`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// 1 when the damage of the fall can take the player's last life, from the last hit's
    /// `fall.kill`, 1 when the hit doesn't set it; 0 leaves it at least 1 life. 0 before any hit.
    FallKill,
    /// # Reference
    ///
    /// - Names: `fall.envshake.time`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The ticks the screen shakes when the player reaches the ground from the fall: the last
    /// hit's `fall.envshake.time`. Once `FallEnvShake` starts the shake, and once the player is no
    /// longer being hit, it answers 0.
    FallShakeTime,
    /// # Reference
    ///
    /// - Names: `fall.envshake.freq`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How fast the screen shakes at the end of the fall: the last hit's `fall.envshake.freq`, 60
    /// when the hit doesn't set it, and 0 for a negative one. 0 before any hit.
    FallShakeFrequency,
    /// # Reference
    ///
    /// - Names: `fall.envshake.ampl`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// How far the screen shakes at the end of the fall: the last hit's `fall.envshake.ampl`, -4
    /// when the hit doesn't set it. 0 before any hit. It is read as the attacker wrote it, then
    /// divided by the asking character's scale, as a length is: in a 1280-wide game, a 320-wide
    /// character reads -4 as -1.
    FallShakeAmplitude,
    /// # Reference
    ///
    /// - Names: `fall.envshake.phase`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// Where the screen's shake at the end of the fall starts, in degrees: the last hit's
    /// `fall.envshake.phase`. When the hit doesn't set it, 90 for a frequency of 90 or more, else
    /// 0. 0 before any hit.
    FallShakePhase,
    /// # Reference
    ///
    /// - Names: `fall.envshake.dir`
    /// - Origin: Ikemen-GO
    /// - Support: partial
    ///
    /// Always 0. In Ikemen-GO it is the angle, in degrees, the screen shakes at when the player
    /// reaches the ground from the fall, which a `HitDef` sets; no `HitDef` here sets it.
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
