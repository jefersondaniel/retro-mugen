//! Reads the controllers of hits: what an attack is, what can hit a player, and what a hit leaves
//! to state code.

use mugen_expressions::{parse_expression, HitAttributes};
use mugen_text::ValueSource;

use crate::effect_controller_reader;
use crate::parameter_reader::ParameterReader;
use crate::parameter_tables;
use crate::{
    AffectedTeam, AxisParameters, BindParameters, BindPoint, ControllerKind, HitAnimationType, HitByParameters,
    HitDefinitionParameters, HitFallSetParameters, HitFlags, HitOverrideParameters, HitType, LifeAddParameters,
    PriorityClass, StateError, TargetDropParameters,
};

/// Where `hitsound` and `guardsound` come from without a letter: the fight's sounds.
const HIT_SOUND_FROM_FIGHT: bool = true;

/// `HitDef`, or `ReversalDef` when `reversal` is set.
pub(crate) fn hit_definition(reader: &mut ParameterReader, reversal: bool) -> Result<ControllerKind, StateError> {
    let parameters = hit_definition_parameters(reader, reversal)?;
    let index = parameter_tables::add(&mut reader.tables.hit_definitions, parameters);
    Ok(if reversal {
        ControllerKind::ReversalDefinition(index)
    } else {
        ControllerKind::HitDefinition(index)
    })
}

pub(crate) fn hit_definition_parameters(
    reader: &mut ParameterReader,
    reversal: bool,
) -> Result<HitDefinitionParameters, StateError> {
    let section = reader.section;
    let letters = |key: &str| section.text(key);
    // Without `attr`, an attack is of no kind, so nothing can be hit by it.
    let attributes = read_attributes(reader, "attr")?;
    // An empty `reversal.attr`, as KFM writes to stop reversing, reverses nothing. Follows
    // Ikemen-GO and the docs, which list it as required: a `ReversalDef` without the key is
    // left out.
    let reversal_attributes = if reversal {
        if section.raw("reversal.attr").is_none() {
            return Err(reader.error("it needs a reversal.attr"));
        }
        Some(read_attributes(reader, "reversal.attr")?)
    } else {
        None
    };
    let (priority, priority_class) = priority(reader)?;
    let [snap_x, snap_y, snap_time] = reader.values::<3>("snap")?;
    Ok(HitDefinitionParameters {
        attributes,
        reversal_attributes,
        hit_flags: HitFlags::from_hit_flag(section.raw("hitflag")),
        guard_flags: letters("guardflag").map(HitFlags::from_text).unwrap_or_default(),
        // Written blank or as a word these don't know, they leave the controller out, and unwritten
        // they keep their defaults: see `checked_word`.
        affected_team: reader
            .checked_word("affectteam", AffectedTeam::from_text)?
            .unwrap_or_default(),
        animation_type: reader
            .checked_word("animtype", HitAnimationType::from_text)?
            .unwrap_or_default(),
        air_animation_type: reader.checked_word("air.animtype", HitAnimationType::from_text)?,
        fall_animation_type: reader.checked_word("fall.animtype", HitAnimationType::from_text)?,
        priority,
        priority_class,
        damage: reader.pair("damage")?,
        pause_time: reader.pair("pausetime")?,
        guard_pause_time: reader.pair("guard.pausetime")?,
        spark: reader.spark("sparkno")?,
        guard_spark: reader.spark("guard.sparkno")?,
        spark_position: reader.pair("sparkxy")?,
        hit_sound: reader.sound("hitsound", HIT_SOUND_FROM_FIGHT)?,
        guard_sound: reader.sound("guardsound", HIT_SOUND_FROM_FIGHT)?,
        ground_type: reader
            .checked_word("ground.type", HitType::from_text)?
            .unwrap_or_default(),
        air_type: reader.checked_word("air.type", HitType::from_text)?,
        ground_slide_time: reader.optional("ground.slidetime")?,
        guard_slide_time: reader.optional("guard.slidetime")?,
        ground_hit_time: reader.optional("ground.hittime")?,
        guard_hit_time: reader.optional("guard.hittime")?,
        air_hit_time: reader.optional("air.hittime")?,
        guard_control_time: reader.optional("guard.ctrltime")?,
        guard_distance: reader.optional("guard.dist")?,
        y_acceleration: reader.optional("yaccel")?,
        ground_velocity: reader.pair("ground.velocity")?,
        guard_velocity: reader.optional("guard.velocity")?,
        air_velocity: reader.pair("air.velocity")?,
        air_guard_velocity: reader.pair("airguard.velocity")?,
        ground_corner_push: reader.optional("ground.cornerpush.veloff")?,
        air_corner_push: reader.optional("air.cornerpush.veloff")?,
        down_corner_push: reader.optional("down.cornerpush.veloff")?,
        guard_corner_push: reader.optional("guard.cornerpush.veloff")?,
        air_guard_corner_push: reader.optional("airguard.cornerpush.veloff")?,
        air_guard_control_time: reader.optional("airguard.ctrltime")?,
        air_juggle: reader.optional("air.juggle")?,
        minimum_distance: reader.pair("mindist")?,
        maximum_distance: reader.pair("maxdist")?,
        snap: [snap_x, snap_y],
        snap_time,
        attacker_sprite_priority: match reader.optional("p1sprpriority")? {
            Some(value) => Some(value),
            None => reader.optional("sprpriority")?,
        },
        target_sprite_priority: reader.optional("p2sprpriority")?,
        attacker_facing: reader.optional("p1facing")?,
        attacker_gets_target_facing: reader.optional("p1getp2facing")?,
        target_facing: reader.optional("p2facing")?,
        attacker_state: reader.optional("p1stateno")?,
        target_state: reader.optional("p2stateno")?,
        target_gets_attacker_states: reader.optional("p2getp1state")?,
        force_stand: reader.optional("forcestand")?,
        fall: reader.optional("fall")?,
        fall_velocity_x: reader.optional("fall.xvelocity")?,
        fall_velocity_y: reader.optional("fall.yvelocity")?,
        fall_recover: reader.optional("fall.recover")?,
        fall_recover_time: reader.optional("fall.recovertime")?,
        fall_damage: reader.optional("fall.damage")?,
        air_fall: reader.optional("air.fall")?,
        force_no_fall: reader.optional("forcenofall")?,
        down_velocity: reader.pair("down.velocity")?,
        down_hit_time: reader.optional("down.hittime")?,
        down_bounce: reader.optional("down.bounce")?,
        id: reader.optional("id")?,
        chain_id: reader.optional("chainid")?,
        no_chain_id: reader.pair("nochainid")?,
        hit_once: reader.optional("hitonce")?,
        kill: reader.optional("kill")?,
        guard_kill: reader.optional("guard.kill")?,
        fall_kill: reader.optional("fall.kill")?,
        number_of_hits: reader.optional("numhits")?,
        get_power: reader.pair("getpower")?,
        give_power: reader.pair("givepower")?,
        shake: effect_controller_reader::shake_parameters(reader, "envshake.")?,
        fall_shake: effect_controller_reader::shake_parameters(reader, "fall.envshake.")?,
        palette_effect: effect_controller_reader::palette_effect_parameters(reader, "palfx.")?,
    })
}

/// `priority = 4, Hit`: a number, then a class in letters.
///
/// A comma may be a redirection's instead, inside the number, as in
/// `6 - (enemy, time > time)`: what reads whole as one expression is the number, with no class.
/// Else the class is what follows the last comma, read by its first letter, and a hit when
/// nothing follows it. A comma with no number before it, or a class that isn't `Hit`, `Miss`
/// or `Dodge`, leaves the controller out. Follows Ikemen-GO.
fn priority(
    reader: &mut ParameterReader,
) -> Result<(Option<mugen_expressions::ExpressionId>, PriorityClass), StateError> {
    let Some(written) = reader.section.text("priority").map(str::to_string) else {
        return Ok((None, PriorityClass::default()));
    };
    let is_one_expression = parse_expression(&written, reader.names).is_ok();
    let (number, class) = match written.rsplit_once(',') {
        Some((number, class)) if !is_one_expression => (number, class.trim()),
        _ => (written.as_str(), ""),
    };
    let class = if class.is_empty() {
        PriorityClass::default()
    } else {
        PriorityClass::from_text(class)
            .ok_or_else(|| reader.error(format!("{written}: {class} isn't a class of priority")))?
    };
    if number.trim().is_empty() {
        return Err(reader.error(format!("{written}: no priority before its class")));
    }
    Ok((Some(reader.compile(number)?), class))
}

/// The hit attributes under `key`, which match nothing when it isn't written. One with a state
/// letter that isn't S, C or A leaves the controller out (see [`HitAttributes::from_text`]).
fn read_attributes(reader: &ParameterReader, key: &str) -> Result<HitAttributes, StateError> {
    let written = reader.section.text(key).unwrap_or_default();
    HitAttributes::from_text(written).ok_or_else(|| not_attributes(reader, written))
}

fn not_attributes(reader: &ParameterReader, written: &str) -> StateError {
    reader.error(format!("{written}: an attack's state is S, C or A"))
}

/// `HitBy`, or `NotHitBy` when `negated` is set.
pub(crate) fn hit_by(reader: &mut ParameterReader, negated: bool) -> Result<ControllerKind, StateError> {
    // A key written empty counts, and names nothing: a community character writes `value =`
    // to be hit by nothing for a tick.
    let section = reader.section;
    let (written, slot) = match (section.raw("value"), section.raw("value2")) {
        (Some(written), _) => (written, 0),
        (None, Some(written)) => (written, 1),
        (None, None) => return Err(reader.error("it needs a value or a value2")),
    };
    let named = HitAttributes::from_text(written).ok_or_else(|| not_attributes(reader, written))?;
    Ok(ControllerKind::HitBy(HitByParameters {
        attributes: if negated { named.complement() } else { named },
        slot,
        time: reader.optional("time")?,
    }))
}

pub(crate) fn hit_override(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let attributes = read_attributes(reader, "attr")?;
    Ok(ControllerKind::HitOverride(HitOverrideParameters {
        attributes,
        state: reader.optional("stateno")?,
        slot: reader.optional("slot")?,
        time: reader.optional("time")?,
        force_air: reader.optional("forceair")?,
    }))
}

pub(crate) fn hit_fall_set(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    Ok(ControllerKind::HitFallSet(HitFallSetParameters {
        value: reader.optional("value")?,
        velocity_x: reader.optional("xvel")?,
        velocity_y: reader.optional("yvel")?,
    }))
}

pub(crate) fn life_add(reader: &mut ParameterReader) -> Result<LifeAddParameters, StateError> {
    Ok(LifeAddParameters {
        value: reader.required("value")?,
        kill: reader.optional("kill")?,
        absolute: reader.optional("absolute")?,
    })
}

pub(crate) fn target_bind(reader: &mut ParameterReader) -> Result<BindParameters, StateError> {
    Ok(BindParameters {
        time: reader.optional("time")?,
        id: reader.optional("id")?,
        position: reader.pair("pos")?,
        point: BindPoint::Foot,
    })
}

pub(crate) fn bind_to_target(reader: &mut ParameterReader) -> Result<BindParameters, StateError> {
    let (position, word) = reader.pair_and_word("pos")?;
    let point = match word {
        Some(word) => BindPoint::from_text(&word)
            .ok_or_else(|| reader.error(format!("{word}: a bind position is Foot, Mid or Head")))?,
        None => BindPoint::Foot,
    };
    Ok(BindParameters {
        time: reader.optional("time")?,
        id: reader.optional("id")?,
        position,
        point,
    })
}

pub(crate) fn target_axes(
    reader: &mut ParameterReader,
) -> Result<(AxisParameters, Option<mugen_expressions::ExpressionId>), StateError> {
    Ok((
        AxisParameters {
            x: reader.optional("x")?,
            y: reader.optional("y")?,
        },
        reader.optional("id")?,
    ))
}

pub(crate) fn target_drop(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    Ok(ControllerKind::TargetDrop(TargetDropParameters {
        exclude_id: reader.optional("excludeid")?,
        keep_one: reader.optional("keepone")?,
    }))
}
