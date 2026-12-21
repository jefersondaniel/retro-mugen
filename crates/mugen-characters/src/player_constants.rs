//! [`PlayerConstants`]: the `[Data]`, `[Size]`, `[Velocity]` and `[Movement]` of a
//! character's constants, as its states read them.

use mugen_expressions::{ConstKey, CONST_KEYS};
use mugen_geometry::Vec2;
use mugen_text::{TextFile, TextSection, ValueList, ValueSource};

/// The width that a value with [`Fallback::PerLocalWidth`] is written for.
const REFERENCE_LOCAL_WIDTH: f32 = 320.0;
const DATA_SECTION: &str = "Data";
/// `volumescale` when it doesn't say.
const DEFAULT_VOLUME_SCALE: f32 = 100.0;
/// What `fall.defence_up` is turned into a multiplier with.
const PERCENT: f32 = 100.0;

/// What a constant is when its file doesn't say. Every constant has one, so a character
/// loads whatever its constants leave out. Follows Ikemen-GO, and so do the values.
#[derive(Clone, Copy)]
enum Fallback {
    Value(f32),
    /// Worth this at a `localcoord` 320 wide, and more at larger ones.
    PerLocalWidth(f32),
    /// The same as the constant called this, which has to come earlier in [`SOURCES`].
    SameAs(&'static str),
    /// `missing` when its key isn't written, and `blank` when the key is written with no
    /// number.
    MissingOrBlank {
        missing: f32,
        blank: f32,
    },
}

/// How the number under a key is read.
#[derive(Clone, Copy)]
enum Reading {
    /// As written, with its fraction.
    Decimal,
    /// As the whole number it starts with: what follows its point is dropped.
    Whole,
}

/// Where a constant is written.
#[derive(Clone, Copy)]
struct ConstantSource {
    /// Its name in `Const(...)`.
    name: &'static str,
    section: &'static str,
    key: &'static str,
    /// Which of the numbers under that key.
    part: usize,
    reading: Reading,
    fallback: Fallback,
}

/// A constant read with its fraction.
const fn source(
    name: &'static str,
    section: &'static str,
    key: &'static str,
    part: usize,
    fallback: Fallback,
) -> ConstantSource {
    ConstantSource {
        name,
        section,
        key,
        part,
        reading: Reading::Decimal,
        fallback,
    }
}

/// A constant read as a whole number: the counts, percentages and numbers of `[Data]`,
/// `proj.doscale` and `airjump.num`. Every other one, the lengths of `[Size]` included, keeps
/// its fraction. Follows Ikemen-GO.
const fn whole_source(
    name: &'static str,
    section: &'static str,
    key: &'static str,
    part: usize,
    fallback: Fallback,
) -> ConstantSource {
    ConstantSource {
        reading: Reading::Whole,
        ..source(name, section, key, part, fallback)
    }
}

/// A persist index past every variable, so a new round keeps none.
const KEEP_NO_VARIABLES: i32 = i32::MAX;
/// A persist index of the first variable, so a new round keeps them all.
const KEEP_EVERY_VARIABLE: i32 = 0;
/// `IntPersistIndex` and `FloatPersistIndex` when they aren't written: keep nothing. One
/// written with no number keeps everything. Follows Ikemen-GO.
const PERSIST_INDEX_FALLBACK: Fallback = MissingOrBlank {
    missing: KEEP_NO_VARIABLES as f32,
    blank: KEEP_EVERY_VARIABLE as f32,
};

use Fallback::{MissingOrBlank, PerLocalWidth, SameAs, Value};

/// `jump.changeanim.threshold` when it isn't written. Our own rule: 0. The documentation lists
/// the key for `Const(...)` without a default, no stock constants write it, and Ikemen-GO has no
/// such constant.
const JUMP_CHANGE_ANIMATION_THRESHOLD: Fallback = Value(0.0);

/// Every constant, in an order where what another falls back on comes first.
#[rustfmt::skip]
const SOURCES: &[ConstantSource] = &[
    whole_source("data.life", "Data", "life", 0, Value(1000.0)),
    whole_source("data.power", "Data", "power", 0, Value(3000.0)),
    whole_source("data.attack", "Data", "attack", 0, Value(100.0)),
    whole_source("data.defence", "Data", "defence", 0, Value(100.0)),
    whole_source("data.fall.defence_mul", "Data", "fall.defence_up", 0, Value(50.0)),
    whole_source("data.liedown.time", "Data", "liedown.time", 0, Value(60.0)),
    whole_source("data.airjuggle", "Data", "airjuggle", 0, Value(15.0)),
    whole_source("data.sparkno", "Data", "sparkno", 0, Value(2.0)),
    whole_source("data.guard.sparkno", "Data", "guard.sparkno", 0, Value(40.0)),
    whole_source("data.ko.echo", "Data", "ko.echo", 0, Value(0.0)),
    whole_source("data.intpersistindex", "Data", "IntPersistIndex", 0, PERSIST_INDEX_FALLBACK),
    whole_source("data.floatpersistindex", "Data", "FloatPersistIndex", 0, PERSIST_INDEX_FALLBACK),
    source("size.xscale", "Size", "xscale", 0, Value(1.0)),
    source("size.yscale", "Size", "yscale", 0, Value(1.0)),
    source("size.ground.back", "Size", "ground.back", 0, PerLocalWidth(16.0)),
    source("size.ground.front", "Size", "ground.front", 0, PerLocalWidth(16.0)),
    source("size.air.back", "Size", "air.back", 0, PerLocalWidth(12.0)),
    source("size.air.front", "Size", "air.front", 0, PerLocalWidth(12.0)),
    source("size.height", "Size", "height", 0, PerLocalWidth(60.0)),
    source("size.attack.dist", "Size", "attack.dist", 0, PerLocalWidth(160.0)),
    source("size.proj.attack.dist", "Size", "proj.attack.dist", 0, PerLocalWidth(90.0)),
    whole_source("size.proj.doscale", "Size", "proj.doscale", 0, Value(0.0)),
    source("size.head.pos.x", "Size", "head.pos", 0, PerLocalWidth(-5.0)),
    source("size.head.pos.y", "Size", "head.pos", 1, PerLocalWidth(-90.0)),
    source("size.mid.pos.x", "Size", "mid.pos", 0, PerLocalWidth(-5.0)),
    source("size.mid.pos.y", "Size", "mid.pos", 1, PerLocalWidth(-60.0)),
    source("size.shadowoffset", "Size", "shadowoffset", 0, Value(0.0)),
    source("size.draw.offset.x", "Size", "draw.offset", 0, Value(0.0)),
    source("size.draw.offset.y", "Size", "draw.offset", 1, Value(0.0)),
    source("velocity.walk.fwd.x", "Velocity", "walk.fwd", 0, Value(0.0)),
    source("velocity.walk.back.x", "Velocity", "walk.back", 0, Value(0.0)),
    source("velocity.walk.up.x", "Velocity", "walk.up", 0, Value(0.0)),
    source("velocity.walk.up.y", "Velocity", "walk.up", 1, Value(0.0)),
    source("velocity.walk.up.z", "Velocity", "walk.up", 2, Value(0.0)),
    source("velocity.walk.down.x", "Velocity", "walk.down", 0, Value(0.0)),
    source("velocity.walk.down.y", "Velocity", "walk.down", 1, Value(0.0)),
    source("velocity.walk.down.z", "Velocity", "walk.down", 2, Value(0.0)),
    source("velocity.run.fwd.x", "Velocity", "run.fwd", 0, Value(0.0)),
    source("velocity.run.fwd.y", "Velocity", "run.fwd", 1, Value(0.0)),
    source("velocity.run.back.x", "Velocity", "run.back", 0, Value(0.0)),
    source("velocity.run.back.y", "Velocity", "run.back", 1, Value(0.0)),
    source("velocity.run.up.x", "Velocity", "run.up", 0, Value(0.0)),
    source("velocity.run.up.y", "Velocity", "run.up", 1, Value(0.0)),
    source("velocity.run.up.z", "Velocity", "run.up", 2, Value(0.0)),
    source("velocity.run.down.x", "Velocity", "run.down", 0, Value(0.0)),
    source("velocity.run.down.y", "Velocity", "run.down", 1, Value(0.0)),
    source("velocity.run.down.z", "Velocity", "run.down", 2, Value(0.0)),
    source("velocity.jump.y", "Velocity", "jump.neu", 1, Value(0.0)),
    source("velocity.jump.neu.x", "Velocity", "jump.neu", 0, Value(0.0)),
    source("velocity.jump.fwd.x", "Velocity", "jump.fwd", 0, Value(0.0)),
    source("velocity.jump.back.x", "Velocity", "jump.back", 0, Value(0.0)),
    source("velocity.jump.up.x", "Velocity", "jump.up", 0, Value(0.0)),
    source("velocity.jump.up.y", "Velocity", "jump.up", 1, Value(0.0)),
    source("velocity.jump.up.z", "Velocity", "jump.up", 2, Value(0.0)),
    source("velocity.jump.down.x", "Velocity", "jump.down", 0, Value(0.0)),
    source("velocity.jump.down.y", "Velocity", "jump.down", 1, Value(0.0)),
    source("velocity.jump.down.z", "Velocity", "jump.down", 2, Value(0.0)),
    source("velocity.runjump.y", "Velocity", "runjump.fwd", 1, SameAs("velocity.jump.y")),
    source("velocity.runjump.fwd.x", "Velocity", "runjump.fwd", 0, SameAs("velocity.jump.fwd.x")),
    source("velocity.runjump.back.x", "Velocity", "runjump.back", 0, SameAs("velocity.jump.back.x")),
    source("velocity.runjump.up.x", "Velocity", "runjump.up", 0, Value(0.0)),
    source("velocity.runjump.up.y", "Velocity", "runjump.up", 1, Value(0.0)),
    source("velocity.runjump.up.z", "Velocity", "runjump.up", 2, Value(0.0)),
    source("velocity.runjump.down.x", "Velocity", "runjump.down", 0, Value(0.0)),
    source("velocity.runjump.down.y", "Velocity", "runjump.down", 1, Value(0.0)),
    source("velocity.runjump.down.z", "Velocity", "runjump.down", 2, Value(0.0)),
    source("velocity.airjump.y", "Velocity", "airjump.neu", 1, SameAs("velocity.jump.y")),
    source("velocity.airjump.neu.x", "Velocity", "airjump.neu", 0, SameAs("velocity.jump.neu.x")),
    source("velocity.airjump.fwd.x", "Velocity", "airjump.fwd", 0, SameAs("velocity.jump.fwd.x")),
    source("velocity.airjump.back.x", "Velocity", "airjump.back", 0, SameAs("velocity.jump.back.x")),
    source("velocity.airjump.up.x", "Velocity", "airjump.up", 0, Value(0.0)),
    source("velocity.airjump.up.y", "Velocity", "airjump.up", 1, Value(0.0)),
    source("velocity.airjump.up.z", "Velocity", "airjump.up", 2, Value(0.0)),
    source("velocity.airjump.down.x", "Velocity", "airjump.down", 0, Value(0.0)),
    source("velocity.airjump.down.y", "Velocity", "airjump.down", 1, Value(0.0)),
    source("velocity.airjump.down.z", "Velocity", "airjump.down", 2, Value(0.0)),
    source("velocity.air.gethit.groundrecover.x", "Velocity", "air.gethit.groundrecover", 0, PerLocalWidth(-0.15)),
    source("velocity.air.gethit.groundrecover.y", "Velocity", "air.gethit.groundrecover", 1, PerLocalWidth(-3.5)),
    source("velocity.air.gethit.airrecover.mul.x", "Velocity", "air.gethit.airrecover.mul", 0, Value(0.5)),
    source("velocity.air.gethit.airrecover.mul.y", "Velocity", "air.gethit.airrecover.mul", 1, Value(0.2)),
    source("velocity.air.gethit.airrecover.add.x", "Velocity", "air.gethit.airrecover.add", 0, Value(0.0)),
    source("velocity.air.gethit.airrecover.add.y", "Velocity", "air.gethit.airrecover.add", 1, PerLocalWidth(-4.5)),
    source("velocity.air.gethit.airrecover.back", "Velocity", "air.gethit.airrecover.back", 0, PerLocalWidth(-1.0)),
    source("velocity.air.gethit.airrecover.fwd", "Velocity", "air.gethit.airrecover.fwd", 0, Value(0.0)),
    source("velocity.air.gethit.airrecover.up", "Velocity", "air.gethit.airrecover.up", 0, PerLocalWidth(-2.0)),
    source("velocity.air.gethit.airrecover.down", "Velocity", "air.gethit.airrecover.down", 0, PerLocalWidth(1.5)),
    whole_source("movement.airjump.num", "Movement", "airjump.num", 0, Value(0.0)),
    source("movement.airjump.height", "Movement", "airjump.height", 0, Value(0.0)),
    source("movement.yaccel", "Movement", "yaccel", 0, PerLocalWidth(0.44)),
    source("movement.stand.friction", "Movement", "stand.friction", 0, Value(0.85)),
    source("movement.crouch.friction", "Movement", "crouch.friction", 0, Value(0.82)),
    source("movement.stand.friction.threshold", "Movement", "stand.friction.threshold", 0, PerLocalWidth(2.0)),
    source("movement.crouch.friction.threshold", "Movement", "crouch.friction.threshold", 0, Value(0.0)),
    source("movement.jump.changeanim.threshold", "Movement", "jump.changeanim.threshold", 0, JUMP_CHANGE_ANIMATION_THRESHOLD),
    source("movement.air.gethit.groundlevel", "Movement", "air.gethit.groundlevel", 0, PerLocalWidth(25.0)),
    source("movement.air.gethit.groundrecover.ground.threshold", "Movement", "air.gethit.groundrecover.ground.threshold", 0, PerLocalWidth(-20.0)),
    source("movement.air.gethit.groundrecover.groundlevel", "Movement", "air.gethit.groundrecover.groundlevel", 0, PerLocalWidth(10.0)),
    source("movement.air.gethit.airrecover.threshold", "Movement", "air.gethit.airrecover.threshold", 0, PerLocalWidth(-1.0)),
    source("movement.air.gethit.airrecover.yaccel", "Movement", "air.gethit.airrecover.yaccel", 0, PerLocalWidth(0.35)),
    source("movement.air.gethit.trip.groundlevel", "Movement", "air.gethit.trip.groundlevel", 0, PerLocalWidth(15.0)),
    source("movement.down.bounce.offset.x", "Movement", "down.bounce.offset", 0, Value(0.0)),
    source("movement.down.bounce.offset.y", "Movement", "down.bounce.offset", 1, PerLocalWidth(20.0)),
    source("movement.down.bounce.yaccel", "Movement", "down.bounce.yaccel", 0, PerLocalWidth(0.4)),
    source("movement.down.bounce.groundlevel", "Movement", "down.bounce.groundlevel", 0, PerLocalWidth(12.0)),
    source("movement.down.friction.threshold", "Movement", "down.friction.threshold", 0, PerLocalWidth(0.05)),
];

/// What a character's constants say, in its own coordinates and at 32 bits, as written.
///
/// Every value `Const(...)` can ask for is in one flat list, and the few a tick itself needs
/// are fields, so it doesn't look for them by name.
#[derive(Clone, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PlayerConstants {
    /// By the place of each key in [`CONST_KEYS`].
    values: Vec<f32>,
    pub life: i32,
    pub power: i32,
    /// `volumescale`: how loud its sounds are, in percent.
    pub volume_scale: f32,
    pub ground_back: i32,
    pub ground_front: i32,
    pub air_back: i32,
    pub air_front: i32,
    pub height: i32,
    pub air_jump_count: i32,
    pub air_jump_height: i32,
    pub y_acceleration: f32,
    pub stand_friction: f32,
    pub crouch_friction: f32,
    /// `attack`, in percent: how much its hits do.
    pub attack: f32,
    /// `defence`, in percent: how little hits do to it.
    pub defence: f32,
    /// What each fall multiplies its defence by, from `fall.defence_up`.
    pub fall_defence_multiplier: f32,
    /// `liedown.time`.
    pub lie_down_time: i32,
    /// `airjuggle`: the points a juggle of its starts with.
    pub air_juggle: i32,
    /// `sparkno` and `guard.sparkno`: the sparks its hits show when they don't say.
    pub spark_number: i32,
    pub guard_spark_number: i32,
    /// `attack.dist`: how close an opponent starts guarding its attacks.
    pub attack_distance: f32,
    /// `proj.attack.dist`: the same, for its projectiles.
    pub projectile_attack_distance: f32,
    /// `proj.doscale`: whether its projectiles are drawn at its `xscale` and `yscale`.
    pub projectiles_scaled: bool,
    /// `head.pos` and `mid.pos`: where its head and middle are from its feet, facing right, which
    /// `BindToTarget` binds to.
    pub head_position: Vec2,
    pub mid_position: Vec2,
    /// `IntPersistIndex` and `FloatPersistIndex`: the first `Var` and `FVar` a new round keeps,
    /// past every one when they aren't written.
    pub int_persist_index: i32,
    pub float_persist_index: i32,
}

impl PlayerConstants {
    /// Reads them from a character's constants, made for a `localcoord` `local_width` wide, in
    /// `language`: `[<language>.Data]` and the like replace the whole section where the file has
    /// them. What they leave out takes its default, so no character's file fails here: the error
    /// only names a constant this crate reads that `Const(...)` doesn't know.
    pub fn from_text(text: &TextFile, local_width: u32, language: &str) -> Result<Self, String> {
        let mut values = vec![0.0; CONST_KEYS.len()];
        let per_width = local_width as f32 / REFERENCE_LOCAL_WIDTH;
        for source in SOURCES {
            let Some(key) = ConstKey::from_name(source.name) else {
                return Err(format!("no constant is called {}", source.name));
            };
            let section = text.localized_section(source.section, language);
            let written = section.and_then(|section| read_part(section, source));
            let value = match (written, source.fallback) {
                (Some(value), _) => value,
                (None, Value(value)) => value,
                (None, PerLocalWidth(value)) => value * per_width,
                (None, SameAs(other)) => {
                    let other = ConstKey::from_name(other).ok_or_else(|| format!("no constant is called {other}"))?;
                    values[other.0 as usize]
                }
                (None, MissingOrBlank { missing, blank }) => {
                    if section.is_some_and(|section| section.has(source.key)) {
                        blank
                    } else {
                        missing
                    }
                }
            };
            values[key.0 as usize] = if source.name == "data.fall.defence_mul" {
                PERCENT / (value + PERCENT)
            } else {
                value
            };
        }
        let read = |name: &str| ConstKey::from_name(name).map_or(0.0, |key| values[key.0 as usize]);
        let whole = |name: &str| read(name) as i32;
        // Ikemen-GO keeps the fraction of these lengths, which `Const(...)` still reads. Our own
        // rule for the whole number the fight's fields hold: the nearest one, halves away from
        // zero.
        let length = |name: &str| read(name).round() as i32;
        Ok(Self {
            life: whole("data.life"),
            power: whole("data.power"),
            volume_scale: text
                .localized_section_or_empty(DATA_SECTION, language)
                .get_or("volumescale", DEFAULT_VOLUME_SCALE),
            ground_back: length("size.ground.back"),
            ground_front: length("size.ground.front"),
            air_back: length("size.air.back"),
            air_front: length("size.air.front"),
            height: length("size.height"),
            air_jump_count: whole("movement.airjump.num"),
            air_jump_height: length("movement.airjump.height"),
            y_acceleration: read("movement.yaccel"),
            stand_friction: read("movement.stand.friction"),
            crouch_friction: read("movement.crouch.friction"),
            attack: read("data.attack"),
            defence: read("data.defence"),
            fall_defence_multiplier: read("data.fall.defence_mul"),
            lie_down_time: whole("data.liedown.time"),
            air_juggle: whole("data.airjuggle"),
            spark_number: whole("data.sparkno"),
            guard_spark_number: whole("data.guard.sparkno"),
            attack_distance: read("size.attack.dist"),
            projectile_attack_distance: read("size.proj.attack.dist"),
            projectiles_scaled: read("size.proj.doscale") != 0.0,
            head_position: Vec2::new(read("size.head.pos.x"), read("size.head.pos.y")),
            mid_position: Vec2::new(read("size.mid.pos.x"), read("size.mid.pos.y")),
            int_persist_index: whole("data.intpersistindex"),
            float_persist_index: whole("data.floatpersistindex"),
            values,
        })
    }

    /// What `Const(...)` reads for a key, as written.
    pub fn value(&self, key: ConstKey) -> f32 {
        self.values[key.0 as usize]
    }

    /// Constants that say nothing, for a character that has none to read.
    pub fn none() -> Self {
        Self {
            values: vec![0.0; CONST_KEYS.len()],
            life: DEFAULT_LIFE,
            power: DEFAULT_POWER,
            volume_scale: DEFAULT_VOLUME_SCALE,
            ground_back: 0,
            ground_front: 0,
            air_back: 0,
            air_front: 0,
            height: 0,
            air_jump_count: 0,
            air_jump_height: 0,
            y_acceleration: 0.0,
            stand_friction: 1.0,
            crouch_friction: 1.0,
            attack: PERCENT,
            defence: PERCENT,
            fall_defence_multiplier: 1.0,
            lie_down_time: 0,
            air_juggle: 0,
            spark_number: 0,
            guard_spark_number: 0,
            attack_distance: 0.0,
            projectile_attack_distance: 0.0,
            projectiles_scaled: false,
            head_position: Vec2::ZERO,
            mid_position: Vec2::ZERO,
            int_persist_index: KEEP_NO_VARIABLES,
            float_persist_index: KEEP_NO_VARIABLES,
        }
    }
}

/// `life` of [`PlayerConstants::none`].
const DEFAULT_LIFE: i32 = 1000;
/// `power` of [`PlayerConstants::none`].
const DEFAULT_POWER: i32 = 3000;

/// The number a source asks for, when it is written.
fn read_part(section: &TextSection, source: &ConstantSource) -> Option<f32> {
    let raw = section.raw(source.key)?;
    let written = ValueList::new(raw).float(source.part)?;
    Some(match source.reading {
        Reading::Decimal => written,
        Reading::Whole => written.trunc(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONSTANTS: &str = "\
[Data]
life = 900
attack = 100
defence = 100
fall.defence_up = 50
liedown.time = 60
airjuggle = 15
[Size]
ground.back = 15
ground.front = 16
air.back = 12
air.front = 13
[Velocity]
walk.fwd = 2.4
run.back = -4.5, -3.8
jump.neu = 1, -8.4
jump.fwd = 2.5
[Movement]
airjump.num = 1
yaccel = .44
stand.friction = .85
crouch.friction = .82
";

    fn read(text: &str, width: u32) -> Result<PlayerConstants, String> {
        PlayerConstants::from_text(&TextFile::parse(text), width, mugen_text::NO_LANGUAGE)
    }

    fn value(constants: &PlayerConstants, name: &str) -> f32 {
        constants.value(ConstKey::from_name(name).unwrap())
    }

    #[test]
    fn data_numbers_drop_their_fraction_and_lengths_keep_it() {
        let written = CONSTANTS
            .replace("life = 900", "life = 900.7")
            .replace("airjuggle = 15", "airjuggle = -2.5")
            .replace("ground.front = 16", "ground.front = 15.6")
            .replace("air.front = 13\n", "air.front = 13\nhead.pos = -5.5, -90.25\n")
            .replace("airjump.num = 1", "airjump.num = 1.9\nairjump.height = 35.5");
        let constants = read(&written, 320).unwrap();
        assert_eq!((constants.life, value(&constants, "data.life")), (900, 900.0));
        assert_eq!(value(&constants, "data.airjuggle"), -2.0, "toward zero");
        assert_eq!(constants.air_jump_count, 1);
        assert_eq!(value(&constants, "size.ground.front"), 15.6);
        assert_eq!(constants.ground_front, 16, "the nearest whole number");
        assert_eq!(constants.head_position, Vec2::new(-5.5, -90.25));
        assert_eq!(value(&constants, "size.head.pos.y"), -90.25);
        assert_eq!(value(&constants, "movement.airjump.height"), 35.5);
        assert_eq!(constants.air_jump_height, 36, "a half goes away from zero");
    }

    #[test]
    fn every_key_const_can_ask_for_has_a_source() {
        for key in CONST_KEYS {
            assert!(
                SOURCES.iter().any(|source| source.name == key.name),
                "{} has no source",
                key.name
            );
        }
        assert_eq!(SOURCES.len(), CONST_KEYS.len());
    }

    #[test]
    fn it_reads_what_a_tick_needs_and_what_triggers_ask_for() {
        let constants = read(CONSTANTS, 320).unwrap();
        assert_eq!(constants.life, 900);
        assert_eq!(constants.power, 3000, "its default");
        assert_eq!((constants.ground_back, constants.ground_front), (15, 16));
        assert_eq!(constants.y_acceleration, 0.44);
        assert_eq!(value(&constants, "velocity.walk.fwd.x"), 2.4);
        assert_eq!(value(&constants, "velocity.run.back.y"), -3.8);
        assert_eq!(value(&constants, "velocity.jump.y"), -8.4);
        assert_eq!(value(&constants, "velocity.jump.neu.x"), 1.0);
        assert_eq!(value(&constants, "data.fall.defence_mul"), 100.0 / 150.0);
    }

    #[test]
    fn some_defaults_come_from_other_constants_and_some_from_the_width() {
        let constants = read(CONSTANTS, 1280).unwrap();
        assert_eq!(value(&constants, "velocity.airjump.y"), -8.4);
        assert_eq!(value(&constants, "velocity.airjump.fwd.x"), 2.5);
        assert_eq!(value(&constants, "velocity.runjump.fwd.x"), 2.5);
        assert_eq!(
            value(&constants, "velocity.runjump.y"),
            -8.4,
            "runjump.fwd writes no y: the standing jump's"
        );
        assert_eq!(value(&constants, "velocity.runjump.up.x"), 0.0, "not jump.up's");
        assert_eq!(constants.height, 240);
        assert_eq!(value(&constants, "movement.stand.friction.threshold"), 8.0);
    }

    #[test]
    fn the_running_jump_reads_its_y_from_runjump_fwd() {
        let constants = read(
            &CONSTANTS.replace("jump.fwd = 2.5", "jump.fwd = 2.5\nrunjump.fwd = 4, -9"),
            320,
        )
        .unwrap();
        assert_eq!(value(&constants, "velocity.runjump.y"), -9.0);
        assert_eq!(value(&constants, "velocity.runjump.fwd.x"), 4.0);
    }

    /// The undocumented `up` and `down` keys hold three numbers each, x, y and z, every one of
    /// which `Const` reads; what isn't written is 0.
    #[test]
    fn each_part_of_an_up_or_down_velocity_is_read() {
        let written = CONSTANTS.replace(
            "jump.fwd = 2.5",
            "jump.fwd = 2.5\nwalk.up = 1, 2, 3\nrun.down = -4, -5\nairjump.up = 7, 8, 9",
        );
        let constants = read(&written, 320).unwrap();
        let parts = |key: &str| ["x", "y", "z"].map(|axis| value(&constants, &format!("velocity.{key}.{axis}")));
        assert_eq!(parts("walk.up"), [1.0, 2.0, 3.0]);
        assert_eq!(parts("run.down"), [-4.0, -5.0, 0.0]);
        assert_eq!(parts("airjump.up"), [7.0, 8.0, 9.0]);
        assert_eq!(parts("jump.down"), [0.0; 3]);
    }

    #[test]
    fn what_a_character_leaves_out_takes_its_default() {
        let empty = read("", 320).unwrap();
        assert_eq!((empty.life, empty.power), (1000, 3000));
        assert_eq!((empty.attack, empty.defence), (100.0, 100.0));
        assert_eq!(value(&empty, "data.fall.defence_mul"), 100.0 / 150.0);
        assert_eq!((empty.lie_down_time, empty.air_juggle), (60, 15));
        assert_eq!((empty.spark_number, empty.guard_spark_number), (2, 40));
        assert_eq!(value(&empty, "data.ko.echo"), 0.0);
        assert_eq!(
            (
                empty.ground_back,
                empty.ground_front,
                empty.air_back,
                empty.air_front,
                empty.height
            ),
            (16, 16, 12, 12, 60)
        );
        assert_eq!(
            (empty.y_acceleration, empty.stand_friction, empty.crouch_friction),
            (0.44, 0.85, 0.82)
        );
        assert_eq!(value(&empty, "movement.air.gethit.groundlevel"), 25.0);
        let wide = read("", 640).unwrap();
        assert_eq!((wide.ground_back, wide.air_front, wide.height), (32, 24, 120));
        assert_eq!(wide.y_acceleration, 0.88, "lengths follow the localcoord");
        assert_eq!(wide.stand_friction, 0.85, "frictions don't");
        assert_eq!(value(&wide, "movement.air.gethit.groundlevel"), 50.0);
        let without = read(
            &CONSTANTS
                .replace("life = 900\n", "")
                .replace("ground.back = 15\n", "")
                .replace("yaccel = .44\n", ""),
            320,
        )
        .unwrap();
        assert_eq!((without.life, without.ground_back), (1000, 16));
        assert_eq!(without.ground_front, 16, "what it writes is still read");
    }

    #[test]
    fn the_jump_change_animation_threshold_is_read_as_written_and_0_when_it_isnt() {
        let written = read("[Movement]\njump.changeanim.threshold = 2.5\n", 640).unwrap();
        assert_eq!(value(&written, "movement.jump.changeanim.threshold"), 2.5);
        let unwritten = read(CONSTANTS, 640).unwrap();
        assert_eq!(value(&unwritten, "movement.jump.changeanim.threshold"), 0.0);
    }

    #[test]
    fn a_persist_index_keeps_nothing_unless_written() {
        let unwritten = read("", 320).unwrap();
        assert_eq!(unwritten.int_persist_index, i32::MAX);
        assert_eq!(unwritten.float_persist_index, i32::MAX);
        assert_eq!(PlayerConstants::none().int_persist_index, i32::MAX);
        let written = read("[Data]\nIntPersistIndex =\nFloatPersistIndex = 30\n", 320).unwrap();
        assert_eq!(
            written.int_persist_index, 0,
            "written with no number: keep every variable"
        );
        assert_eq!(written.float_persist_index, 30);
        assert_eq!(value(&written, "data.intpersistindex"), 0.0);
    }

    #[test]
    fn a_language_section_replaces_the_whole_section_it_names() {
        let localized = format!(
            "{CONSTANTS}[ja.Data]\nlife = 500\nattack = 100\ndefence = 100\nfall.defence_up = 50\n\
             liedown.time = 60\nairjuggle = 15\n"
        )
        .replace("[Data]\n", "[Data]\npower = 1000\n");
        let japanese = PlayerConstants::from_text(&TextFile::parse(&localized), 320, "ja").unwrap();
        assert_eq!(japanese.life, 500);
        assert_eq!(japanese.power, 3000, "[ja.Data] has none: its default, not [Data]'s");
        assert_eq!(
            japanese.ground_front, 16,
            "[Size] is still read: the file has no [ja.Size]"
        );
        let english = PlayerConstants::from_text(&TextFile::parse(&localized), 320, "en").unwrap();
        assert_eq!((english.life, english.power), (900, 1000));
        let sized = format!("{localized}[ja.Size]\nground.front = 20\n");
        let japanese = PlayerConstants::from_text(&TextFile::parse(&sized), 320, "ja").unwrap();
        assert_eq!(
            (japanese.ground_back, japanese.ground_front),
            (16, 20),
            "[ja.Size] leaves out ground.back: its default, not [Size]'s"
        );
    }
}
