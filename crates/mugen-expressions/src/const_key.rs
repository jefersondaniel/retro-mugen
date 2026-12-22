//! [`ConstKey`]: the keys `Const(...)` reads, what kind of value each one is, and its unit.

use crate::Unit;

/// One key of a character's constants, by its place in [`CONST_KEYS`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ConstKey(pub u8);

/// What is known about a key.
#[derive(Clone, Copy, Debug)]
pub struct ConstKeyInfo {
    pub name: &'static str,
    pub unit: Unit,
    /// Whether it answers as an int when it has no unit. With one, [`Unit`] says.
    pub is_float: bool,
}

const fn raw_int(name: &'static str) -> ConstKeyInfo {
    ConstKeyInfo {
        name,
        unit: Unit::None,
        is_float: false,
    }
}

const fn raw_float(name: &'static str) -> ConstKeyInfo {
    ConstKeyInfo {
        name,
        unit: Unit::None,
        is_float: true,
    }
}

/// A length a character's file writes as a whole number, answered as an int in the asker's
/// coordinates, cut toward zero, as [`Unit::LocalTruncated`] says.
const fn length_int(name: &'static str) -> ConstKeyInfo {
    ConstKeyInfo {
        name,
        unit: Unit::LocalTruncated,
        is_float: false,
    }
}

const fn length_float(name: &'static str) -> ConstKeyInfo {
    ConstKeyInfo {
        name,
        unit: Unit::Local,
        is_float: true,
    }
}

/// Every key a character's constants accept, which is more than the docs list.
///
/// # Reference
///
/// | Key | What it answers | Origin | Support |
/// |---|---|---|---|
/// | `data.life` | The character's full life: `life` in the `[Data]` section of its constants, 1000 when it isn't written. | 1.1 | full |
/// | `data.power` | The character's full power: `power` in the `[Data]` section of its constants, 3000 when it isn't written. | 1.1 | full |
/// | `data.attack` | How hard its hits are, in percent: `attack` in `[Data]`, 100 when it isn't written. | 1.1 | full |
/// | `data.defence` | How well it takes hits, in percent: `defence` in `[Data]`, 100 when it isn't written. | 1.1 | full |
/// | `data.fall.defence_mul` | What the damage it takes while falling is multiplied by: 100 / (`fall.defence_up` + 100), with `fall.defence_up` from `[Data]`. `fall.defence_up` is 50 when it isn't written, which answers about 0.667. | 1.1 | full |
/// | `data.liedown.time` | How long it lies on the ground after a fall, in ticks: `liedown.time` in `[Data]`, 60 when it isn't written. | 1.1 | full |
/// | `data.airjuggle` | The juggle points its attacks start with: `airjuggle` in `[Data]`, 15 when it isn't written. | 1.1 | full |
/// | `data.sparkno` | The hit spark its attacks show when their `HitDef` doesn't say: `sparkno` in `[Data]`, 2 when it isn't written. | 1.1 | full |
/// | `data.guard.sparkno` | The spark its attacks show when guarded and their `HitDef` doesn't say: `guard.sparkno` in `[Data]`, 40 when it isn't written. | 1.1 | full |
/// | `data.ko.echo` | Whether its knock-out sound echoes: `ko.echo` in `[Data]`, 0 when it isn't written. | 1.1 | full |
/// | `data.intpersistindex` | The first `var` a new round keeps: `IntPersistIndex` in `[Data]`. When it isn't written, 2147483647, so a round keeps none; written with no number, 0, so a round keeps them all. | 1.1 | full |
/// | `data.floatpersistindex` | The first `fvar` a new round keeps: `FloatPersistIndex` in `[Data]`. When it isn't written, 2147483647, so a round keeps none; written with no number, 0, so a round keeps them all. | 1.1 | full |
/// | `size.xscale` | How much wider or narrower its sprites are drawn: `xscale` in the `[Size]` section, 1 when it isn't written. A helper answers its parent's, or the `size.xscale` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.yscale` | How much taller or shorter its sprites are drawn: `yscale` in `[Size]`, 1 when it isn't written. A helper answers its parent's, or the `size.yscale` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.ground.back` | How far its body reaches behind it on the ground: `ground.back` in `[Size]`, 16 × the `localcoord` width ÷ 320 when it isn't written. A helper answers its parent's, or the `size.ground.back` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.ground.front` | How far its body reaches in front of it on the ground: `ground.front` in `[Size]`, 16 × the `localcoord` width ÷ 320 when it isn't written. A helper answers its parent's, or the `size.ground.front` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.air.back` | How far its body reaches behind it in the air: `air.back` in `[Size]`, 12 × the `localcoord` width ÷ 320 when it isn't written. A helper answers its parent's, or the `size.air.back` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.air.front` | How far its body reaches in front of it in the air: `air.front` in `[Size]`, 12 × the `localcoord` width ÷ 320 when it isn't written. A helper answers its parent's, or the `size.air.front` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.height` | How tall its body is, for others jumping over it: `height` in `[Size]`, 60 × the `localcoord` width ÷ 320 when it isn't written. A helper answers its parent's, or the `size.height` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.attack.dist` | How close an opponent has to be to start guarding its attacks: `attack.dist` in `[Size]`, 160 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `size.proj.attack.dist` | The same as `size.attack.dist`, for its projectiles: `proj.attack.dist` in `[Size]`, 90 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `size.proj.doscale` | 1 when its projectiles are drawn at its `xscale` and `yscale`, else 0: `proj.doscale` in `[Size]`, 0 when it isn't written. A helper answers its parent's, or the `size.proj.doscale` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.head.pos.x` | Where its head is across from its feet, as it faces: the x of `head.pos` in `[Size]`, -5 × the `localcoord` width ÷ 320 when it isn't written. A helper answers its parent's, or the `size.head.pos` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.head.pos.y` | Where its head is up or down from its feet, up being negative: the y of `head.pos` in `[Size]`, -90 × the `localcoord` width ÷ 320 when it isn't written. A helper answers its parent's, or the `size.head.pos` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.mid.pos.x` | Where its middle is across from its feet, as it faces: the x of `mid.pos` in `[Size]`, -5 × the `localcoord` width ÷ 320 when it isn't written. A helper answers its parent's, or the `size.mid.pos` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.mid.pos.y` | Where its middle is up or down from its feet, up being negative: the y of `mid.pos` in `[Size]`, -60 × the `localcoord` width ÷ 320 when it isn't written. A helper answers its parent's, or the `size.mid.pos` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.shadowoffset` | How far its shadow is moved up or down: `shadowoffset` in `[Size]`, with any fraction dropped, 0 when it isn't written. A helper answers its parent's, or the `size.shadowoffset` of its [Helper](../../state-controllers/helper/). | 1.1 | full |
/// | `size.draw.offset.x` | How far across its sprites are drawn from where it stands: the x of `draw.offset` in `[Size]`, 0 when it isn't written. | 1.1 | full |
/// | `size.draw.offset.y` | How far up or down its sprites are drawn from where it stands: the y of `draw.offset` in `[Size]`, 0 when it isn't written. | 1.1 | full |
/// | `velocity.walk.fwd.x` | How fast it walks forward: `walk.fwd` in the `[Velocity]` section, 0 when it isn't written. | 1.1 | full |
/// | `velocity.walk.back.x` | How fast it walks back: `walk.back` in `[Velocity]`, 0 when it isn't written. | 1.1 | full |
/// | `velocity.walk.up.x` | The x of `walk.up` in `[Velocity]`, 0 when it isn't written. Ikemen-GO walks into the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.walk.up.y` | The y of `walk.up` in `[Velocity]`, 0 when it isn't written. Ikemen-GO walks into the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.walk.up.z` | The z of `walk.up` in `[Velocity]`, 0 when it isn't written. Ikemen-GO walks into the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.walk.down.x` | The x of `walk.down` in `[Velocity]`, 0 when it isn't written. Ikemen-GO walks out of the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.walk.down.y` | The y of `walk.down` in `[Velocity]`, 0 when it isn't written. Ikemen-GO walks out of the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.walk.down.z` | The z of `walk.down` in `[Velocity]`, 0 when it isn't written. Ikemen-GO walks out of the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.run.fwd.x` | How fast it runs forward: the x of `run.fwd` in `[Velocity]`, 0 when it isn't written. | 1.1 | full |
/// | `velocity.run.fwd.y` | The y of `run.fwd` in `[Velocity]`, 0 when it isn't written. | 1.1 | full |
/// | `velocity.run.back.x` | How fast it hops back: the x of `run.back` in `[Velocity]`, 0 when it isn't written. | 1.1 | full |
/// | `velocity.run.back.y` | How fast its back hop goes up: the y of `run.back` in `[Velocity]`, 0 when it isn't written. | 1.1 | full |
/// | `velocity.run.up.x` | The x of `run.up` in `[Velocity]`, 0 when it isn't written. Ikemen-GO runs into the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.run.up.y` | The y of `run.up` in `[Velocity]`, 0 when it isn't written. Ikemen-GO runs into the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.run.up.z` | The z of `run.up` in `[Velocity]`, 0 when it isn't written. Ikemen-GO runs into the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.run.down.x` | The x of `run.down` in `[Velocity]`, 0 when it isn't written. Ikemen-GO runs out of the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.run.down.y` | The y of `run.down` in `[Velocity]`, 0 when it isn't written. Ikemen-GO runs out of the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.run.down.z` | The z of `run.down` in `[Velocity]`, 0 when it isn't written. Ikemen-GO runs out of the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.jump.y` | How fast it jumps up: the y of `jump.neu` in `[Velocity]`, 0 when it isn't written. There is no `velocity.jump.neu.y`. | 1.1 | full |
/// | `velocity.jump.neu.x` | How fast it moves across in a jump straight up: the x of `jump.neu` in `[Velocity]`, 0 when it isn't written. | 1.1 | full |
/// | `velocity.jump.fwd.x` | How fast it moves forward in a forward jump: `jump.fwd` in `[Velocity]`, 0 when it isn't written. | 1.1 | full |
/// | `velocity.jump.back.x` | How fast it moves back in a backward jump: `jump.back` in `[Velocity]`, 0 when it isn't written. | 1.1 | full |
/// | `velocity.jump.up.x` | The x of `jump.up` in `[Velocity]`, 0 when it isn't written. Ikemen-GO jumps into the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.jump.up.y` | The y of `jump.up` in `[Velocity]`, 0 when it isn't written. Ikemen-GO jumps into the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.jump.up.z` | The z of `jump.up` in `[Velocity]`, 0 when it isn't written. Ikemen-GO jumps into the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.jump.down.x` | The x of `jump.down` in `[Velocity]`, 0 when it isn't written. Ikemen-GO jumps out of the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.jump.down.y` | The y of `jump.down` in `[Velocity]`, 0 when it isn't written. Ikemen-GO jumps out of the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.jump.down.z` | The z of `jump.down` in `[Velocity]`, 0 when it isn't written. Ikemen-GO jumps out of the screen with it; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.runjump.y` | How fast it jumps up from a run: the y of `runjump.fwd` in `[Velocity]`. When it isn't written, `velocity.jump.y`. | Ikemen-GO | full |
/// | `velocity.runjump.fwd.x` | How fast it moves forward in a jump from a forward run: the x of `runjump.fwd` in `[Velocity]`. When it isn't written, `velocity.jump.fwd.x`. | 1.1 | full |
/// | `velocity.runjump.back.x` | How fast it moves back in a jump from a back hop: the x of `runjump.back` in `[Velocity]`. When it isn't written, `velocity.jump.back.x`. | 1.1 | full |
/// | `velocity.runjump.up.x` | The x of `runjump.up` in `[Velocity]`, 0 when it isn't written (not `jump.up`'s). Ikemen-GO uses it into the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.runjump.up.y` | The y of `runjump.up` in `[Velocity]`, 0 when it isn't written (not `jump.up`'s). Ikemen-GO uses it into the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.runjump.up.z` | The z of `runjump.up` in `[Velocity]`, 0 when it isn't written (not `jump.up`'s). Ikemen-GO uses it into the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.runjump.down.x` | The x of `runjump.down` in `[Velocity]`, 0 when it isn't written (not `jump.down`'s). Ikemen-GO uses it out of the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.runjump.down.y` | The y of `runjump.down` in `[Velocity]`, 0 when it isn't written (not `jump.down`'s). Ikemen-GO uses it out of the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.runjump.down.z` | The z of `runjump.down` in `[Velocity]`, 0 when it isn't written (not `jump.down`'s). Ikemen-GO uses it out of the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.airjump.y` | How fast it jumps up from the air: the y of `airjump.neu` in `[Velocity]`. When it isn't written, `velocity.jump.y`. | 1.1 | full |
/// | `velocity.airjump.neu.x` | How fast it moves across in an air jump straight up: the x of `airjump.neu` in `[Velocity]`. When it isn't written, `velocity.jump.neu.x`. | 1.1 | full |
/// | `velocity.airjump.fwd.x` | How fast it moves forward in a forward air jump: `airjump.fwd` in `[Velocity]`. When it isn't written, `velocity.jump.fwd.x`. | 1.1 | full |
/// | `velocity.airjump.back.x` | How fast it moves back in a backward air jump: `airjump.back` in `[Velocity]`. When it isn't written, `velocity.jump.back.x`. | 1.1 | full |
/// | `velocity.airjump.up.x` | The x of `airjump.up` in `[Velocity]`, 0 when it isn't written (not `jump.up`'s). Ikemen-GO uses it into the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.airjump.up.y` | The y of `airjump.up` in `[Velocity]`, 0 when it isn't written (not `jump.up`'s). Ikemen-GO uses it into the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.airjump.up.z` | The z of `airjump.up` in `[Velocity]`, 0 when it isn't written (not `jump.up`'s). Ikemen-GO uses it into the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.airjump.down.x` | The x of `airjump.down` in `[Velocity]`, 0 when it isn't written (not `jump.down`'s). Ikemen-GO uses it out of the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.airjump.down.y` | The y of `airjump.down` in `[Velocity]`, 0 when it isn't written (not `jump.down`'s). Ikemen-GO uses it out of the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.airjump.down.z` | The z of `airjump.down` in `[Velocity]`, 0 when it isn't written (not `jump.down`'s). Ikemen-GO uses it out of the screen; the fight here has no depth, so only `Const` reads it. | Ikemen-GO | full |
/// | `velocity.air.gethit.groundrecover.x` | Its speed across when it recovers as it lands from a hit: the x of `air.gethit.groundrecover` in `[Velocity]`, -0.15 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `velocity.air.gethit.groundrecover.y` | Its speed up when it recovers as it lands from a hit: the y of `air.gethit.groundrecover` in `[Velocity]`, -3.5 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `velocity.air.gethit.airrecover.mul.x` | What its speed across is multiplied by when it recovers in the air: the x of `air.gethit.airrecover.mul` in `[Velocity]`, 0.5 when it isn't written. | 1.1 | full |
/// | `velocity.air.gethit.airrecover.mul.y` | What its speed up or down is multiplied by when it recovers in the air: the y of `air.gethit.airrecover.mul` in `[Velocity]`, 0.2 when it isn't written. | 1.1 | full |
/// | `velocity.air.gethit.airrecover.add.x` | What is added to its speed across when it recovers in the air: the x of `air.gethit.airrecover.add` in `[Velocity]`, 0 when it isn't written. | 1.1 | full |
/// | `velocity.air.gethit.airrecover.add.y` | What is added to its speed up or down when it recovers in the air: the y of `air.gethit.airrecover.add` in `[Velocity]`, -4.5 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `velocity.air.gethit.airrecover.back` | The speed across added when it recovers in the air holding back: `air.gethit.airrecover.back` in `[Velocity]`, -1 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `velocity.air.gethit.airrecover.fwd` | The speed across added when it recovers in the air holding forward: `air.gethit.airrecover.fwd` in `[Velocity]`, 0 when it isn't written. | 1.1 | full |
/// | `velocity.air.gethit.airrecover.up` | The speed up or down added when it recovers in the air holding up: `air.gethit.airrecover.up` in `[Velocity]`, -2 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `velocity.air.gethit.airrecover.down` | The speed up or down added when it recovers in the air holding down: `air.gethit.airrecover.down` in `[Velocity]`, 1.5 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.airjump.num` | How many jumps it can make in the air: `airjump.num` in the `[Movement]` section, 0 when it isn't written. | 1.1 | full |
/// | `movement.airjump.height` | How high above the ground it has to be to jump in the air: `airjump.height` in `[Movement]`, 0 when it isn't written. | 1.1 | full |
/// | `movement.yaccel` | Its gravity, what its speed down grows by each tick in the air: `yaccel` in `[Movement]`, 0.44 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.stand.friction` | What its speed across is multiplied by each tick while it stands: `stand.friction` in `[Movement]`, 0.85 when it isn't written. | 1.1 | full |
/// | `movement.crouch.friction` | What its speed across is multiplied by each tick while it crouches: `crouch.friction` in `[Movement]`, 0.82 when it isn't written. | 1.1 | full |
/// | `movement.stand.friction.threshold` | The speed across under which a standing player stops: `stand.friction.threshold` in `[Movement]`, 2 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.crouch.friction.threshold` | The speed across under which a crouching player stops: `crouch.friction.threshold` in `[Movement]`, 0 when it isn't written. | 1.1 | full |
/// | `movement.jump.changeanim.threshold` | The speed down past which a jump changes to its falling animation: `jump.changeanim.threshold` in `[Movement]`, 0 when it isn't written. | 1.1 | full |
/// | `movement.air.gethit.groundlevel` | The y position a player falling from a hit has to reach to count as landed (y grows downward from the ground at 0): `air.gethit.groundlevel` in `[Movement]`, 25 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.air.gethit.groundrecover.ground.threshold` | The y position a falling player has to pass on its way down before it can recover as it lands: `air.gethit.groundrecover.ground.threshold` in `[Movement]`, -20 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.air.gethit.groundrecover.groundlevel` | The y position at which a player recovering as it lands counts as on the ground: `air.gethit.groundrecover.groundlevel` in `[Movement]`, 10 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.air.gethit.airrecover.threshold` | The speed down (`Vel Y`) a falling player has to be past to recover in the air: `air.gethit.airrecover.threshold` in `[Movement]`, -1 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.air.gethit.airrecover.yaccel` | Its gravity while it recovers in the air: `air.gethit.airrecover.yaccel` in `[Movement]`, 0.35 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.air.gethit.trip.groundlevel` | The y position at which a tripped player counts as on the ground: `air.gethit.trip.groundlevel` in `[Movement]`, 15 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.down.bounce.offset.x` | How far across it moves as it bounces off the ground: the x of `down.bounce.offset` in `[Movement]`, 0 when it isn't written. | 1.1 | full |
/// | `movement.down.bounce.offset.y` | How far up or down it moves as it bounces off the ground: the y of `down.bounce.offset` in `[Movement]`, 20 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.down.bounce.yaccel` | Its gravity while it bounces off the ground: `down.bounce.yaccel` in `[Movement]`, 0.4 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.down.bounce.groundlevel` | The y position at which a bouncing player counts as back on the ground: `down.bounce.groundlevel` in `[Movement]`, 12 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
/// | `movement.down.friction.threshold` | The speed across under which a player lying down stops sliding: `down.friction.threshold` in `[Movement]`, 0.05 × the `localcoord` width ÷ 320 when it isn't written. | 1.1 | full |
pub const CONST_KEYS: &[ConstKeyInfo] = &[
    raw_int("data.life"),
    raw_int("data.power"),
    raw_int("data.attack"),
    raw_int("data.defence"),
    raw_float("data.fall.defence_mul"),
    raw_int("data.liedown.time"),
    raw_int("data.airjuggle"),
    raw_int("data.sparkno"),
    raw_int("data.guard.sparkno"),
    raw_int("data.ko.echo"),
    raw_int("data.intpersistindex"),
    raw_int("data.floatpersistindex"),
    raw_float("size.xscale"),
    raw_float("size.yscale"),
    length_int("size.ground.back"),
    length_int("size.ground.front"),
    length_int("size.air.back"),
    length_int("size.air.front"),
    length_int("size.height"),
    length_int("size.attack.dist"),
    length_int("size.proj.attack.dist"),
    raw_int("size.proj.doscale"),
    length_int("size.head.pos.x"),
    length_int("size.head.pos.y"),
    length_int("size.mid.pos.x"),
    length_int("size.mid.pos.y"),
    length_int("size.shadowoffset"),
    length_int("size.draw.offset.x"),
    length_int("size.draw.offset.y"),
    length_float("velocity.walk.fwd.x"),
    length_float("velocity.walk.back.x"),
    // Not in the docs: the `up` and `down` keys of `[Velocity]`, for moving into and out of the
    // screen, and `velocity.runjump.y`, the y of `runjump.fwd`. Follows Ikemen-GO, which reads
    // three numbers under each `up` and `down` key and answers x, y and z of each; the fight has
    // no depth, so nothing but `Const` reads them.
    length_float("velocity.walk.up.x"),
    length_float("velocity.walk.up.y"),
    length_float("velocity.walk.up.z"),
    length_float("velocity.walk.down.x"),
    length_float("velocity.walk.down.y"),
    length_float("velocity.walk.down.z"),
    length_float("velocity.run.fwd.x"),
    length_float("velocity.run.fwd.y"),
    length_float("velocity.run.back.x"),
    length_float("velocity.run.back.y"),
    length_float("velocity.run.up.x"),
    length_float("velocity.run.up.y"),
    length_float("velocity.run.up.z"),
    length_float("velocity.run.down.x"),
    length_float("velocity.run.down.y"),
    length_float("velocity.run.down.z"),
    length_float("velocity.jump.y"),
    length_float("velocity.jump.neu.x"),
    length_float("velocity.jump.fwd.x"),
    length_float("velocity.jump.back.x"),
    length_float("velocity.jump.up.x"),
    length_float("velocity.jump.up.y"),
    length_float("velocity.jump.up.z"),
    length_float("velocity.jump.down.x"),
    length_float("velocity.jump.down.y"),
    length_float("velocity.jump.down.z"),
    length_float("velocity.runjump.y"),
    length_float("velocity.runjump.fwd.x"),
    length_float("velocity.runjump.back.x"),
    length_float("velocity.runjump.up.x"),
    length_float("velocity.runjump.up.y"),
    length_float("velocity.runjump.up.z"),
    length_float("velocity.runjump.down.x"),
    length_float("velocity.runjump.down.y"),
    length_float("velocity.runjump.down.z"),
    length_float("velocity.airjump.y"),
    length_float("velocity.airjump.neu.x"),
    length_float("velocity.airjump.fwd.x"),
    length_float("velocity.airjump.back.x"),
    length_float("velocity.airjump.up.x"),
    length_float("velocity.airjump.up.y"),
    length_float("velocity.airjump.up.z"),
    length_float("velocity.airjump.down.x"),
    length_float("velocity.airjump.down.y"),
    length_float("velocity.airjump.down.z"),
    length_float("velocity.air.gethit.groundrecover.x"),
    length_float("velocity.air.gethit.groundrecover.y"),
    raw_float("velocity.air.gethit.airrecover.mul.x"),
    raw_float("velocity.air.gethit.airrecover.mul.y"),
    length_float("velocity.air.gethit.airrecover.add.x"),
    length_float("velocity.air.gethit.airrecover.add.y"),
    length_float("velocity.air.gethit.airrecover.back"),
    length_float("velocity.air.gethit.airrecover.fwd"),
    length_float("velocity.air.gethit.airrecover.up"),
    length_float("velocity.air.gethit.airrecover.down"),
    raw_int("movement.airjump.num"),
    length_int("movement.airjump.height"),
    length_float("movement.yaccel"),
    raw_float("movement.stand.friction"),
    raw_float("movement.crouch.friction"),
    length_float("movement.stand.friction.threshold"),
    length_float("movement.crouch.friction.threshold"),
    length_float("movement.jump.changeanim.threshold"),
    length_float("movement.air.gethit.groundlevel"),
    length_float("movement.air.gethit.groundrecover.ground.threshold"),
    length_float("movement.air.gethit.groundrecover.groundlevel"),
    length_float("movement.air.gethit.airrecover.threshold"),
    length_float("movement.air.gethit.airrecover.yaccel"),
    length_float("movement.air.gethit.trip.groundlevel"),
    length_float("movement.down.bounce.offset.x"),
    length_float("movement.down.bounce.offset.y"),
    length_float("movement.down.bounce.yaccel"),
    length_float("movement.down.bounce.groundlevel"),
    length_float("movement.down.friction.threshold"),
];

impl ConstKey {
    /// The key called `name`, exactly, for naming one in a constant. A name that isn't a key
    /// fails to compile.
    pub const fn named(name: &str) -> Self {
        let mut index = 0;
        while index < CONST_KEYS.len() {
            if same_bytes(CONST_KEYS[index].name.as_bytes(), name.as_bytes()) {
                return Self(index as u8);
            }
            index += 1;
        }
        panic!("not a Const key");
    }

    /// The key written as `name`, whatever its case.
    pub fn from_name(name: &str) -> Option<Self> {
        CONST_KEYS
            .iter()
            .position(|key| key.name.eq_ignore_ascii_case(name))
            .map(|index| Self(index as u8))
    }

    pub fn info(self) -> &'static ConstKeyInfo {
        &CONST_KEYS[self.0 as usize]
    }
}

/// Whether two names are the same, in a `const fn`, where `==` on slices isn't allowed.
const fn same_bytes(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_of_an_up_or_down_velocity_is_a_length() {
        for movement in ["walk", "run", "jump", "runjump", "airjump"] {
            for direction in ["up", "down"] {
                for axis in ["x", "y", "z"] {
                    let name = format!("velocity.{movement}.{direction}.{axis}");
                    let key = ConstKey::from_name(&name).unwrap_or_else(|| panic!("{name} isn't a name"));
                    assert_eq!(key.info().unit, Unit::Local, "{name}");
                }
                let name = format!("velocity.{movement}.{direction}.w");
                assert!(ConstKey::from_name(&name).is_none(), "{name}");
            }
        }
        assert!(ConstKey::from_name("velocity.runjump.y").is_some());
    }

    #[test]
    fn every_name_is_there_once() {
        for (index, key) in CONST_KEYS.iter().enumerate() {
            assert_eq!(
                ConstKey::from_name(key.name),
                Some(ConstKey(index as u8)),
                "{}",
                key.name
            );
        }
        assert!(
            CONST_KEYS.len() <= usize::from(u8::MAX) + 1,
            "a key's place fits in a byte"
        );
    }
}
