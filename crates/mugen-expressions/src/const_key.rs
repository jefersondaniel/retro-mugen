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
