//! Reads a `[State]` section's kind and parameters: one function per family of controllers.

use mugen_expressions::parse_expression;
use mugen_text::{starts_with_ignore_case, ValueSource};

use crate::clipboard_controller_reader;
use crate::effect_controller_reader;
use crate::helper_controller_reader;
use crate::hit_controller_reader;
use crate::letters::{move_type_of, physics_of, state_type_of};
use crate::parameter_reader::ParameterReader;
use crate::{
    ActionSource, AnimationChange, Assertion, Assertions, AxisParameters, ControllerKind, PauseParameters,
    PlaySoundParameters, ScreenBoundParameters, SoundPanParameters, StateChange, StateError, StateTypeChange,
    SuperPauseParameters, VariableKind, VariableRangeWrite, VariableWrite, WidthParameters, ZoomParameters,
};

/// How many flags `AssertSpecial` can name: `flag`, `flag2` and `flag3`.
const ASSERTION_KEYS: [&str; 3] = ["flag", "flag2", "flag3"];

/// The index a `VarSet` (and the like) that names no variable is given: one no variable has,
/// so it writes nothing. See [`variable_write`].
const NO_VARIABLE: i32 = -1;
/// The value such a `VarSet` is given, which is never worked out.
const NOTHING_WRITTEN: i32 = 0;

/// The keys that name a variable with `value`, as Ikemen-GO reads them: a later one replaces an
/// earlier one, whatever order they are written in.
const NUMBERED_VARIABLE_KEYS: [(&str, VariableKind); 2] = [("v", VariableKind::Int), ("fv", VariableKind::Float)];

/// Where a sound comes from when it doesn't say.
const PLAY_SOUND_FROM_FIGHT: bool = false;
const SUPER_PAUSE_SOUND_FROM_FIGHT: bool = true;
/// Where a super pause's action comes from when it doesn't say: the fight's own.
const SUPER_PAUSE_ACTION_SOURCE: ActionSource = ActionSource::Fight;

/// Reads what the controller written `kind` does.
pub(crate) fn read_kind(kind: &str, reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let kind = kind.to_ascii_lowercase();
    Ok(match kind.as_str() {
        "changestate" => ControllerKind::ChangeState(state_change(reader)?),
        "selfstate" => ControllerKind::SelfState(state_change(reader)?),
        "changeanim" => ControllerKind::ChangeAnimation(animation_change(reader)?),
        "changeanim2" => ControllerKind::ChangeAnimation2(animation_change(reader)?),
        "ctrlset" => ControllerKind::ControlSet {
            value: reader.required("value")?,
        },
        "velset" => ControllerKind::VelocitySet(axes(reader)?),
        "veladd" => ControllerKind::VelocityAdd(axes(reader)?),
        "velmul" => ControllerKind::VelocityMultiply(axes(reader)?),
        "posset" => ControllerKind::PositionSet(axes(reader)?),
        "posadd" => ControllerKind::PositionAdd(axes(reader)?),
        "posfreeze" => ControllerKind::PositionFreeze {
            value: reader.optional("value")?,
        },
        "statetypeset" => ControllerKind::StateTypeSet(state_type_change(reader)?),
        "turn" => ControllerKind::Turn,
        "varset" => ControllerKind::VariableSet(variable_write(reader)?),
        "varadd" => ControllerKind::VariableAdd(variable_write(reader)?),
        "varrandom" => variable_random(reader)?,
        "varrangeset" => ControllerKind::VariableRangeSet(variable_range(reader)?),
        "width" => ControllerKind::Width(width(reader)?),
        "sprpriority" => ControllerKind::SpritePriority {
            value: reader.optional("value")?,
        },
        "assertspecial" => ControllerKind::AssertSpecial(assertions(reader)?),
        "screenbound" => ControllerKind::ScreenBound(screen_bound(reader)?),
        "zoom" => ControllerKind::Zoom(ZoomParameters {
            position: reader.pair("pos")?,
            scale: reader.optional("scale")?,
            lag: reader.optional("lag")?,
        }),
        "playerpush" => ControllerKind::PlayerPush {
            value: reader.required("value")?,
        },
        "gravity" => ControllerKind::Gravity,
        "offset" => ControllerKind::Offset(axes(reader)?),
        "playsnd" => ControllerKind::PlaySound(play_sound(reader)?),
        "stopsnd" => ControllerKind::StopSound {
            channel: reader.required("channel")?,
        },
        "sndpan" => ControllerKind::SoundPan(sound_pan(reader)?),
        "pause" => ControllerKind::Pause(pause(reader)?),
        "superpause" => ControllerKind::SuperPause(super_pause(reader)?),
        "poweradd" => ControllerKind::PowerAdd {
            value: reader.required("value")?,
        },
        "powerset" => ControllerKind::PowerSet {
            value: reader.required("value")?,
        },
        "hitdef" => hit_controller_reader::hit_definition(reader, false)?,
        "reversaldef" => hit_controller_reader::hit_definition(reader, true)?,
        "hitby" => hit_controller_reader::hit_by(reader, false)?,
        "nothitby" => hit_controller_reader::hit_by(reader, true)?,
        "hitoverride" => hit_controller_reader::hit_override(reader)?,
        "hitvelset" => ControllerKind::HitVelocitySet(axes(reader)?),
        "hitfallvel" => ControllerKind::HitFallVelocity,
        "hitfalldamage" => ControllerKind::HitFallDamage,
        "hitfallset" => hit_controller_reader::hit_fall_set(reader)?,
        "attackdist" => ControllerKind::AttackDistance {
            value: reader.required("value")?,
        },
        "attackmulset" => ControllerKind::AttackMultiplierSet {
            value: reader.required("value")?,
        },
        "defencemulset" => ControllerKind::DefenceMultiplierSet {
            value: reader.required("value")?,
        },
        "lifeadd" => ControllerKind::LifeAdd(hit_controller_reader::life_add(reader)?),
        "lifeset" => ControllerKind::LifeSet {
            value: reader.required("value")?,
        },
        "movehitreset" => ControllerKind::MoveHitReset,
        "hitadd" => ControllerKind::HitAdd {
            value: reader.required("value")?,
        },
        "targetbind" => ControllerKind::TargetBind(hit_controller_reader::target_bind(reader)?),
        "bindtotarget" => ControllerKind::BindToTarget(hit_controller_reader::bind_to_target(reader)?),
        "targetstate" => ControllerKind::TargetState {
            value: reader.required("value")?,
            id: reader.optional("id")?,
        },
        "targetlifeadd" => ControllerKind::TargetLifeAdd {
            life: hit_controller_reader::life_add(reader)?,
            id: reader.optional("id")?,
        },
        "targetpoweradd" => ControllerKind::TargetPowerAdd {
            value: reader.required("value")?,
            id: reader.optional("id")?,
        },
        "targetfacing" => ControllerKind::TargetFacing {
            value: reader.required("value")?,
            id: reader.optional("id")?,
        },
        "targetvelset" => {
            let (axes, id) = hit_controller_reader::target_axes(reader)?;
            ControllerKind::TargetVelocitySet { axes, id }
        }
        "targetveladd" => {
            let (axes, id) = hit_controller_reader::target_axes(reader)?;
            ControllerKind::TargetVelocityAdd { axes, id }
        }
        "targetdrop" => hit_controller_reader::target_drop(reader)?,
        "explod" => effect_controller_reader::explod(reader, false)?,
        "modifyexplod" => effect_controller_reader::explod(reader, true)?,
        "removeexplod" => effect_controller_reader::remove_explod(reader)?,
        "explodbindtime" => effect_controller_reader::explod_bind_time(reader)?,
        "palfx" => effect_controller_reader::palette_effect(reader)?,
        "bgpalfx" => effect_controller_reader::background_palette_effect(reader)?,
        "allpalfx" => effect_controller_reader::all_palette_effect(reader)?,
        "envcolor" => effect_controller_reader::environment_color(reader)?,
        "trans" => effect_controller_reader::trans(reader)?,
        "angledraw" => effect_controller_reader::angle_draw(reader)?,
        "angleset" => ControllerKind::AngleSet {
            value: reader.optional("value")?,
        },
        "angleadd" => ControllerKind::AngleAdd {
            value: reader.optional("value")?,
        },
        "anglemul" => ControllerKind::AngleMultiply {
            value: reader.optional("value")?,
        },
        "victoryquote" => ControllerKind::VictoryQuote {
            value: reader.optional("value")?,
        },
        "afterimage" => effect_controller_reader::after_image(reader)?,
        "afterimagetime" => effect_controller_reader::after_image_time(reader)?,
        "envshake" => effect_controller_reader::shake(reader)?,
        "fallenvshake" => ControllerKind::FallEnvironmentShake,
        "makedust" => effect_controller_reader::dust(reader)?,
        "gamemakeanim" => effect_controller_reader::game_animation(reader)?,
        "remappal" => effect_controller_reader::remap_palette(reader)?,
        "forcefeedback" => effect_controller_reader::force_feedback(reader)?,
        "projectile" => effect_controller_reader::projectile(reader)?,
        "helper" => helper_controller_reader::helper(reader)?,
        "destroyself" => helper_controller_reader::destroy_self(reader)?,
        "bindtoparent" => ControllerKind::BindToParent(helper_controller_reader::family_bind(reader)?),
        "bindtoroot" => ControllerKind::BindToRoot(helper_controller_reader::family_bind(reader)?),
        "parentvarset" => ControllerKind::ParentVariableSet(variable_write(reader)?),
        "parentvaradd" => ControllerKind::ParentVariableAdd(variable_write(reader)?),
        "displaytoclipboard" => clipboard_controller_reader::clipboard(reader, false)?,
        "appendtoclipboard" => clipboard_controller_reader::clipboard(reader, true)?,
        "clearclipboard" => ControllerKind::ClearClipboard,
        "null" => ControllerKind::Null,
        other => return Err(reader.error(format!("no controller is called {other}"))),
    })
}

/// `ChangeState` and `SelfState`. `anim` is an expression, as the documentation gives it, which
/// names one of the character's actions.
fn state_change(reader: &mut ParameterReader) -> Result<StateChange, StateError> {
    Ok(StateChange {
        value: reader.required("value")?,
        control: reader.optional("ctrl")?,
        animation: reader.optional("anim")?,
    })
}

fn animation_change(reader: &mut ParameterReader) -> Result<AnimationChange, StateError> {
    Ok(AnimationChange {
        value: reader.required("value")?,
        element: reader.optional("elem")?,
    })
}

fn axes(reader: &mut ParameterReader) -> Result<AxisParameters, StateError> {
    Ok(AxisParameters {
        x: reader.optional("x")?,
        y: reader.optional("y")?,
    })
}

fn state_type_change(reader: &mut ParameterReader) -> Result<StateTypeChange, StateError> {
    let section = reader.section;
    let invalid = |key: &str| reader.error(format!("{key} isn't a letter it knows"));
    let state_type = match section.text("statetype").or_else(|| section.text("value")) {
        Some(written) => Some(state_type_of(written).ok_or_else(|| invalid("statetype"))?),
        None => None,
    };
    let move_type = match section.text("movetype") {
        Some(written) => Some(move_type_of(written).ok_or_else(|| invalid("movetype"))?),
        None => None,
    };
    let physics = match section.text("physics") {
        Some(written) => Some(physics_of(written).ok_or_else(|| invalid("physics"))?),
        None => None,
    };
    Ok(StateTypeChange {
        state_type,
        move_type,
        physics,
    })
}

/// A variable named in a key, as `sysvar(1)`: what kind it is, and the text of its index.
pub(crate) fn named_variable(key: &str) -> Option<(VariableKind, &str)> {
    const FORMS: [(&str, VariableKind); 4] = [
        ("sysfvar", VariableKind::SystemFloat),
        ("sysvar", VariableKind::SystemInt),
        ("fvar", VariableKind::Float),
        ("var", VariableKind::Int),
    ];
    let key = key.trim();
    FORMS.iter().find_map(|(form, kind)| {
        if !starts_with_ignore_case(key, form) {
            return None;
        }
        // Spaces can come before the index: `var (19) = 0`.
        let inside = key[form.len()..].trim_start().strip_prefix('(')?;
        Some((*kind, index_text(inside)?))
    })
}

/// The text of a variable's index in a key, out of what follows its opening parenthesis.
/// Follows Ikemen-GO: the index ends at the parenthesis that closes the opening one, counting
/// those inside it (`fvar(var(0))`, `var((1)+2)`), and what follows that up to the `=` is passed
/// over (`var(1) (x) = 2` sets `var(1)`). Without a closing one the key names no variable.
fn index_text(inside: &str) -> Option<&str> {
    let mut depth = 1_usize;
    for (offset, byte) in inside.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&inside[..offset]);
                }
            }
            _ => {}
        }
    }
    None
}

/// The variable a `VarSet`, `VarAdd` (and the like) writes, and its value: named in a key
/// (`var(1) = 3`, see [`named_variable`]), or by `v` or `fv` with `value`. The docs allow one
/// variable a controller. Follows Ikemen-GO where more are named:
///
/// - With `value` written, `v` or `fv` names the variable, `fv` when both are, and every key
///   that names one is passed over. `value` with neither names none: the controller loads and
///   writes nothing.
/// - Without `value`, the first key that names a variable is the one written. Ikemen-GO takes
///   whichever it happens on first; our own rule takes the first in the file.
/// - The index of every key that names a variable has to read, used or not.
/// - With neither form, the controller is left out.
fn variable_write(reader: &mut ParameterReader) -> Result<VariableWrite, StateError> {
    let section = reader.section;
    let mut named_in_keys = None;
    for entry in section.entries() {
        let Some((kind, index)) = named_variable(entry.key) else {
            continue;
        };
        parse_expression(index, reader.names).map_err(|error| reader.error(format!("{}: {error}", entry.key)))?;
        named_in_keys.get_or_insert((kind, index, entry.value));
    }
    if section.has("value") {
        let numbered = NUMBERED_VARIABLE_KEYS.iter().rev().find(|(key, _)| section.has(key));
        let Some((key, kind)) = numbered else {
            return Ok(VariableWrite {
                kind: VariableKind::Int,
                index: reader.compile(&NO_VARIABLE.to_string())?,
                value: reader.compile(&NOTHING_WRITTEN.to_string())?,
            });
        };
        return Ok(VariableWrite {
            kind: *kind,
            index: reader.required(key)?,
            value: reader.required("value")?,
        });
    }
    let Some((kind, index, value)) = named_in_keys else {
        return Err(reader.error("it needs a variable and a value"));
    };
    Ok(VariableWrite {
        kind,
        index: reader.compile(index)?,
        value: reader.compile(value)?,
    })
}

fn variable_random(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let index = reader.required("v")?;
    let [first, second] = reader.pair("range")?;
    // One number is the top of a range from 0.
    let (range_low, range_high) = match (first, second) {
        (Some(high), None) => (None, Some(high)),
        (low, high) => (low, high),
    };
    Ok(ControllerKind::VariableRandom {
        index,
        range_low,
        range_high,
    })
}

fn variable_range(reader: &mut ParameterReader) -> Result<VariableRangeWrite, StateError> {
    let (kind, value) = if let Some(value) = reader.optional("value")? {
        (VariableKind::Int, value)
    } else if let Some(value) = reader.optional("fvalue")? {
        (VariableKind::Float, value)
    } else {
        return Err(reader.error("it needs a value or an fvalue"));
    };
    Ok(VariableRangeWrite {
        kind,
        value,
        first: reader.optional("first")?,
        last: reader.optional("last")?,
    })
}

fn width(reader: &mut ParameterReader) -> Result<WidthParameters, StateError> {
    let [edge_front, edge_back] = reader.pair("edge")?;
    let [player_front, player_back] = reader.pair("player")?;
    if reader.section.has("edge") || reader.section.has("player") {
        return Ok(WidthParameters {
            edge_front,
            edge_back,
            player_front,
            player_back,
        });
    }
    if !reader.section.has("value") {
        return Err(reader.error("it needs an edge, a player or a value"));
    }
    let [front, back] = reader.pair("value")?;
    Ok(WidthParameters {
        edge_front: front,
        edge_back: back,
        player_front: front,
        player_back: back,
    })
}

fn assertions(reader: &mut ParameterReader) -> Result<Assertions, StateError> {
    let section = reader.section;
    if section.text(ASSERTION_KEYS[0]).is_none() {
        return Err(reader.error("it needs a flag"));
    }
    let mut assertions = Assertions::NONE;
    for key in ASSERTION_KEYS {
        if let Some(name) = section.text(key) {
            let assertion =
                Assertion::from_name(name.trim()).ok_or_else(|| reader.error(format!("no flag is called {name}")))?;
            assertions.insert(assertion);
        } else if section.has(key) {
            // Follows Ikemen-GO, which reads every written flag key the same way: blank is no
            // flag it knows.
            return Err(reader.error(format!("{key} is written blank")));
        }
    }
    Ok(assertions)
}

fn screen_bound(reader: &mut ParameterReader) -> Result<ScreenBoundParameters, StateError> {
    let [move_camera_x, move_camera_y] = reader.pair("movecamera")?;
    Ok(ScreenBoundParameters {
        value: reader.optional("value")?,
        move_camera_x,
        move_camera_y,
    })
}

/// `PlaySnd`. Follows Ikemen-GO and the documentation, which lists `value` as required: one
/// without it, or with it blank, leaves the controller out.
fn play_sound(reader: &mut ParameterReader) -> Result<PlaySoundParameters, StateError> {
    if reader.section.text("value").is_none() {
        return Err(reader.error("it needs a value"));
    }
    let absolute_pan = reader.optional("abspan")?;
    let pan = match absolute_pan {
        Some(pan) => Some(pan),
        None => reader.optional("pan")?,
    };
    Ok(PlaySoundParameters {
        sound: reader.sound("value", PLAY_SOUND_FROM_FIGHT)?,
        volume_scale: reader.optional("volumescale")?,
        channel: reader.optional("channel")?,
        low_priority: reader.optional("lowpriority")?,
        frequency_multiplier: reader.optional("freqmul")?,
        looping: reader.optional("loop")?,
        pan,
        pan_is_absolute: absolute_pan.is_some(),
    })
}

/// `SndPan`. Follows Ikemen-GO: `abspan` is applied after `pan`, so when both are written it
/// gives the value and counts from the middle of the screen. With neither, the sound pans to
/// where the player is.
fn sound_pan(reader: &mut ParameterReader) -> Result<SoundPanParameters, StateError> {
    let channel = reader.required("channel")?;
    let relative_pan = reader.optional("pan")?;
    let absolute_pan = reader.optional("abspan")?;
    Ok(SoundPanParameters {
        channel,
        pan: absolute_pan.or(relative_pan),
        pan_is_absolute: absolute_pan.is_some(),
    })
}

fn pause(reader: &mut ParameterReader) -> Result<PauseParameters, StateError> {
    Ok(PauseParameters {
        time: reader.optional("time")?,
        move_time: reader.optional("movetime")?,
        end_command_buffer_time: reader.optional("endcmdbuftime")?,
        pause_background: reader.optional("pausebg")?,
    })
}

/// `movetime`, `pausebg` and `endcmdbuftime` are read so that one that doesn't compile keeps its
/// default, where a `Pause` is left out. Follows Ikemen-GO. Characters write notes there, such as
/// `pausebg = 1 (winmugen only)`.
fn super_pause(reader: &mut ParameterReader) -> Result<SuperPauseParameters, StateError> {
    let animation = reader.action("anim", SUPER_PAUSE_ACTION_SOURCE)?;
    if animation.number.is_none() && animation.source == ActionSource::Fight {
        reader.effects.name_super_pause_default();
    }
    Ok(SuperPauseParameters {
        pause: PauseParameters {
            time: reader.optional("time")?,
            move_time: reader.optional_or_ignored("movetime"),
            end_command_buffer_time: reader.optional_or_ignored("endcmdbuftime"),
            pause_background: reader.optional_or_ignored("pausebg"),
        },
        power_add: reader.optional("poweradd")?,
        sound: reader.sound("sound", SUPER_PAUSE_SOUND_FROM_FIGHT)?,
        animation,
        position: reader.pair("pos")?,
        darken: reader.optional("darken")?,
        target_defence_multiplier: reader.optional("p2defmul")?,
        unhittable: reader.optional("unhittable")?,
    })
}
