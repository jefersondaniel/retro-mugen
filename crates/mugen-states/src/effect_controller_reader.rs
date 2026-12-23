//! Reads the controllers of effects: explods, palette effects, after-images, shakes, dust,
//! palette remaps, force feedback and projectiles.

use mugen_text::ValueSource;

use crate::hit_controller_reader::hit_definition_parameters;
use crate::parameter_reader::ParameterReader;
use crate::parameter_tables;
use crate::{
    ActionSource, AfterImageParameters, AngleDrawParameters, ControllerKind, DustParameters,
    EnvironmentColorParameters, ExplodParameters, ExplodSpace, ForceFeedbackParameters, GameAnimationParameters,
    PaletteEffectParameters, PaletteRemapParameters, PositionType, ProjectileParameters, ShakeParameters, StateError,
    TransParameters, Transparency, Waveform,
};

/// What an explod's action is from when it doesn't say: the character's.
const EXPLOD_ACTION_SOURCE: ActionSource = ActionSource::Character;

/// `Explod`, or `ModifyExplod` when `modifies` is set. An `Explod` without an `anim` loads, and
/// plays the character's action 0.
pub(crate) fn explod(reader: &mut ParameterReader, modifies: bool) -> Result<ControllerKind, StateError> {
    let parameters = explod_parameters(reader)?;
    let index = parameter_tables::add(&mut reader.tables.explods, parameters);
    Ok(if modifies {
        ControllerKind::ModifyExplod(index)
    } else {
        ControllerKind::Explod(index)
    })
}

fn explod_parameters(reader: &mut ParameterReader) -> Result<ExplodParameters, StateError> {
    let transparency = reader.word("trans", Transparency::from_text)?;
    let alpha = alpha_with(reader, transparency, |reader| reader.pair("alpha"))?;
    Ok(ExplodParameters {
        animation: reader.action("anim", EXPLOD_ACTION_SOURCE)?,
        id: reader.optional("id")?,
        // Blank, either leaves the controller out. A `postype` it doesn't know does too, and a `space`
        // it doesn't know is as if not written. Follows Ikemen-GO.
        space: reader.known_word_or_unwritten("space", ExplodSpace::from_text)?,
        position: reader.pair("pos")?,
        position_type: reader.checked_word("postype", PositionType::from_text)?,
        facing: reader.optional("facing")?,
        vertical_facing: reader.optional("vfacing")?,
        bind_id: reader.optional("bindid")?,
        bind_time: reader.optional("bindtime")?,
        velocity: if reader.section.has("vel") {
            reader.pair("vel")?
        } else {
            reader.pair("velocity")?
        },
        acceleration: reader.pair("accel")?,
        random: reader.pair("random")?,
        remove_time: reader.optional("removetime")?,
        super_move: reader.optional("supermove")?,
        super_move_time: reader.optional("supermovetime")?,
        pause_move_time: reader.optional("pausemovetime")?,
        scale: reader.pair("scale")?,
        angle: reader.optional("angle")?,
        axis_angles: [reader.optional("xangle")?, reader.optional("yangle")?],
        sprite_priority: reader.optional("sprpriority")?,
        on_top: reader.optional("ontop")?,
        shadow: reader.values::<3>("shadow")?,
        own_palette: reader.optional("ownpal")?,
        remap_palette: reader.pair("remappal")?,
        remove_on_get_hit: reader.optional("removeongethit")?,
        ignore_hit_pause: reader.optional("ignorehitpause")?,
        transparency,
        alpha,
    })
}

/// `alpha`, read by `read` when a `trans` word it knows is written, or when `alpha` isn't.
/// Follows Ikemen-GO: an `alpha` with no `trans`, or with one written blank or as a word it
/// doesn't know, is passed over unread, as the docs give it only to the adding kinds of
/// `trans`; a controller isn't left out for it.
fn alpha_with<T: Default>(
    reader: &mut ParameterReader,
    transparency: Option<Transparency>,
    read: impl FnOnce(&mut ParameterReader) -> Result<T, StateError>,
) -> Result<T, StateError> {
    if transparency.is_some() || !reader.section.has("alpha") {
        return read(reader);
    }
    Ok(T::default())
}

/// `RemoveExplod`.
pub(crate) fn remove_explod(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    Ok(ControllerKind::RemoveExplod {
        id: reader.optional("id")?,
    })
}

/// `ExplodBindTime`, whose time may be written as `value`.
pub(crate) fn explod_bind_time(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let time = match reader.optional("time")? {
        Some(time) => Some(time),
        None => reader.optional("value")?,
    };
    Ok(ControllerKind::ExplodBindTime {
        id: reader.optional("id")?,
        time,
    })
}

/// `PalFX`.
pub(crate) fn palette_effect(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let parameters = palette_effect_parameters(reader, "")?;
    let index = parameter_tables::add(&mut reader.tables.palette_effects, parameters);
    Ok(ControllerKind::PaletteEffect(index))
}

/// `BGPalFX`.
pub(crate) fn background_palette_effect(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let parameters = palette_effect_parameters(reader, "")?;
    let index = parameter_tables::add(&mut reader.tables.palette_effects, parameters);
    Ok(ControllerKind::BackgroundPaletteEffect(index))
}

/// `AllPalFX`.
pub(crate) fn all_palette_effect(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let parameters = palette_effect_parameters(reader, "")?;
    let index = parameter_tables::add(&mut reader.tables.palette_effects, parameters);
    Ok(ControllerKind::AllPaletteEffect(index))
}

/// `Trans`.
pub(crate) fn trans(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let transparency = reader.word("trans", Transparency::from_text)?;
    let alpha = alpha_with(reader, transparency, |reader| reader.values::<2>("alpha"))?;
    Ok(ControllerKind::Trans(TransParameters { transparency, alpha }))
}

/// `AngleDraw`.
pub(crate) fn angle_draw(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    Ok(ControllerKind::AngleDraw(AngleDrawParameters {
        value: reader.optional("value")?,
        scale: reader.values::<2>("scale")?,
    }))
}

/// `EnvColor`.
pub(crate) fn environment_color(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let color = reader.values::<3>("value")?;
    // Follows Ikemen-GO: a `value` written needs its three components; one with fewer, or
    // blank, leaves the controller out. Unwritten, it is white, as the docs say.
    if reader.section.has("value") && color.iter().any(Option::is_none) {
        return Err(reader.error("its value needs a red, a green and a blue"));
    }
    Ok(ControllerKind::EnvironmentColor(EnvironmentColorParameters {
        color,
        time: reader.optional("time")?,
        under: reader.optional("under")?,
    }))
}

/// The keys of a palette effect, after `prefix`: `palfx.` in a `HitDef`.
pub(crate) fn palette_effect_parameters(
    reader: &mut ParameterReader,
    prefix: &str,
) -> Result<PaletteEffectParameters, StateError> {
    Ok(PaletteEffectParameters {
        time: reader.optional(&format!("{prefix}time"))?,
        add: reader.values::<3>(&format!("{prefix}add"))?,
        multiply: reader.values::<3>(&format!("{prefix}mul"))?,
        sine_add: reader.values::<4>(&format!("{prefix}sinadd"))?,
        invert_all: reader.optional(&format!("{prefix}invertall"))?,
        color: reader.optional(&format!("{prefix}color"))?,
    })
}

/// `AfterImage`.
pub(crate) fn after_image(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let parameters = after_image_parameters(reader, "")?;
    let index = parameter_tables::add(&mut reader.tables.after_images, parameters);
    Ok(ControllerKind::AfterImage(index))
}

/// The keys of an after-image, after `prefix`: `afterimage.` in a `Projectile`.
fn after_image_parameters(reader: &mut ParameterReader, prefix: &str) -> Result<AfterImageParameters, StateError> {
    Ok(AfterImageParameters {
        time: reader.optional(&format!("{prefix}time"))?,
        length: reader.optional(&format!("{prefix}length"))?,
        palette_color: reader.optional(&format!("{prefix}palcolor"))?,
        palette_invert_all: reader.optional(&format!("{prefix}palinvertall"))?,
        palette_bright: reader.values::<3>(&format!("{prefix}palbright"))?,
        palette_contrast: reader.values::<3>(&format!("{prefix}palcontrast"))?,
        palette_post_bright: reader.values::<3>(&format!("{prefix}palpostbright"))?,
        palette_add: reader.values::<3>(&format!("{prefix}paladd"))?,
        palette_multiply: reader.values::<3>(&format!("{prefix}palmul"))?,
        time_gap: reader.optional(&format!("{prefix}timegap"))?,
        frame_gap: reader.optional(&format!("{prefix}framegap"))?,
        transparency: reader.word(&format!("{prefix}trans"), Transparency::from_text)?,
    })
}

/// `AfterImageTime`, whose time may be written as `value`.
pub(crate) fn after_image_time(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let time = match reader.optional("time")? {
        Some(time) => Some(time),
        None => reader.optional("value")?,
    };
    Ok(ControllerKind::AfterImageTime { time })
}

/// `EnvShake`.
pub(crate) fn shake(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    // Without `time`, it shakes for none.
    Ok(ControllerKind::EnvironmentShake(shake_parameters(reader, "")?))
}

/// The keys of a shake, after `prefix`: `envshake.` or `fall.envshake.` in a `HitDef`.
pub(crate) fn shake_parameters(reader: &mut ParameterReader, prefix: &str) -> Result<ShakeParameters, StateError> {
    Ok(ShakeParameters {
        time: reader.optional(&format!("{prefix}time"))?,
        frequency: reader.optional(&format!("{prefix}freq"))?,
        amplitude: reader.optional(&format!("{prefix}ampl"))?,
        phase: reader.optional(&format!("{prefix}phase"))?,
    })
}

/// `MakeDust`.
pub(crate) fn dust(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    Ok(ControllerKind::MakeDust(DustParameters {
        position: reader.pair("pos")?,
        second_position: reader.pair("pos2")?,
        spacing: reader.optional("spacing")?,
    }))
}

/// `GameMakeAnim`.
pub(crate) fn game_animation(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let action = reader.optional_effect("value")?;
    if action.is_none() {
        reader.effects.name_game_animation_default();
    }
    Ok(ControllerKind::GameMakeAnim(GameAnimationParameters {
        action,
        under: reader.optional("under")?,
        position: reader.pair("pos")?,
        random: reader.optional("random")?,
    }))
}

/// `RemapPal`.
pub(crate) fn remap_palette(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    Ok(ControllerKind::RemapPalette(PaletteRemapParameters {
        source: reader.pair("source")?,
        destination: reader.pair("dest")?,
    }))
}

/// `ForceFeedback`.
pub(crate) fn force_feedback(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let parameters = ForceFeedbackParameters {
        // An unwritten waveform is the default, sine. Follows Ikemen-GO: one written blank, or as
        // a word other than those the docs list, leaves the controller out.
        waveform: reader
            .checked_word("waveform", Waveform::from_text)?
            .unwrap_or_default(),
        time: reader.optional("time")?,
        frequency: reader.values::<4>("freq")?,
        amplitude: reader.values::<4>("ampl")?,
        own_pad: reader.optional("self")?,
    };
    let index = parameter_tables::add(&mut reader.tables.force_feedbacks, parameters);
    Ok(ControllerKind::ForceFeedback(index))
}

/// `Projectile`: a `HitDef`, and what it says of the projectile.
pub(crate) fn projectile(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let hit_definition = hit_definition_parameters(reader, false)?;
    let hit_definition = parameter_tables::add(&mut reader.tables.hit_definitions, hit_definition);
    let parameters = ProjectileParameters {
        id: reader.optional("projid")?,
        animation: reader.optional("projanim")?,
        hit_animation: reader.optional("projhitanim")?,
        remove_animation: reader.optional("projremanim")?,
        cancel_animation: reader.optional("projcancelanim")?,
        scale: reader.pair("projscale")?,
        remove: reader.optional("projremove")?,
        remove_time: reader.optional("projremovetime")?,
        velocity: reader.pair("velocity")?,
        remove_velocity: reader.pair("remvelocity")?,
        acceleration: reader.pair("accel")?,
        velocity_multiplier: reader.pair("velmul")?,
        hits: reader.optional("projhits")?,
        miss_time: reader.optional("projmisstime")?,
        priority: reader.optional("projpriority")?,
        sprite_priority: reader.optional("projsprpriority")?,
        edge_bound: reader.optional("projedgebound")?,
        stage_bound: reader.optional("projstagebound")?,
        height_bound: reader.pair("projheightbound")?,
        offset: reader.pair("offset")?,
        // Blank or a word it doesn't know, it leaves the controller out: see `checked_word`.
        position_type: reader.checked_word("postype", PositionType::from_text)?,
        shadow: reader.values::<3>("projshadow")?,
        super_move_time: reader.optional("supermovetime")?,
        pause_move_time: reader.optional("pausemovetime")?,
        own_palette: reader.optional("ownpal")?,
        remap_palette: reader.pair("remappal")?,
        after_image: after_image_parameters(reader, "afterimage.")?,
    };
    let projectile = parameter_tables::add(&mut reader.tables.projectiles, parameters);
    Ok(ControllerKind::Projectile {
        hit_definition,
        projectile,
    })
}

#[cfg(test)]
mod tests {
    use mugen_commands::CommandList;
    use mugen_text::TextFile;

    use crate::{
        ActionSource, ControllerKind, ExplodParameters, ExplodSpace, PositionType, StateError, StateFileCursor,
        StatesBuilder, Transparency, Waveform,
    };

    fn controllers(controllers: &str) -> crate::CharacterStates {
        read(controllers).unwrap()
    }

    /// The states of `controllers`, or the first thing of them that couldn't be read.
    fn read(controllers: &str) -> Result<crate::CharacterStates, StateError> {
        let text = format!("[Statedef 0]\n{controllers}");
        let commands = CommandList::default();
        let mut builder = StatesBuilder::new(&commands);
        let mut cursor = StateFileCursor::new(TextFile::parse(&text), true);
        builder.advance(&mut cursor, usize::MAX)?;
        match builder.problems() {
            [] => Ok(builder.finish()),
            [first, ..] => Err(first.clone()),
        }
    }

    /// An `Explod` with `parameters`, or why it doesn't load.
    fn explod(parameters: &str) -> Result<ExplodParameters, StateError> {
        let states = read(&format!(
            "[State 0, 1]\ntype = Explod\ntrigger1 = 1\nanim = 1\n{parameters}\n"
        ))?;
        let ControllerKind::Explod(index) = states.controller(0).kind else {
            panic!("{:?}", states.controller(0).kind);
        };
        Ok(*states.explod(index))
    }

    /// Follows Ikemen-GO: an `alpha` is read only after a `trans` word it knows, and is otherwise
    /// passed over, unread, without leaving the controller out.
    #[test]
    fn an_alpha_without_a_known_trans_is_passed_over() {
        let alpha_read = |parameters: &str| explod(parameters).unwrap().alpha.map(|weight| weight.is_some());
        assert_eq!(alpha_read("alpha = 128, 128"), [false, false]);
        assert_eq!(alpha_read("trans = sideways\nalpha = 128, 128"), [false, false]);
        assert_eq!(alpha_read("trans =\nalpha = 128, 128"), [false, false]);
        assert_eq!(alpha_read("alpha = )("), [false, false], "not even compiled");
        assert_eq!(alpha_read("trans = addalpha\nalpha = 128, 128"), [true, true]);
        assert!(explod("trans = addalpha\nalpha = )(").is_err());
        let trans = |parameters: &str| match read(&format!("[State 0, 1]\ntype = Trans\ntrigger1 = 1\n{parameters}\n"))
            .unwrap()
            .controller(0)
            .kind
        {
            ControllerKind::Trans(trans) => trans.alpha.map(|weight| weight.is_some()),
            other => panic!("{other:?}"),
        };
        assert_eq!(trans("alpha = 10, 20"), [false, false]);
        assert_eq!(trans("trans = add\nalpha = 10, 20"), [true, true]);
    }

    /// Follows Ikemen-GO: `value` written needs its three components.
    #[test]
    fn an_environment_colour_needs_three_components() {
        let color = |parameters: &str| {
            read(&format!("[State 0, 1]\ntype = EnvColor\ntrigger1 = 1\n{parameters}\n")).map(|states| {
                match states.controller(0).kind {
                    ControllerKind::EnvironmentColor(color) => color.color.map(|part| part.is_some()),
                    other => panic!("{other:?}"),
                }
            })
        };
        assert_eq!(color("value = 255, 0, 0"), Ok([true; 3]));
        assert_eq!(color("time = 5"), Ok([false; 3]), "white, as unwritten");
        for value in ["value = 255", "value = 255, 0", "value = 255, , 0", "value ="] {
            assert!(color(value).is_err(), "{value}");
        }
    }

    /// Follows Ikemen-GO: a waveform written blank or as a word the docs don't list leaves the
    /// controller out; unwritten, it is sine.
    #[test]
    fn a_waveform_is_one_of_the_listed_words() {
        let waveform = |parameters: &str| {
            read(&format!(
                "[State 0, 1]\ntype = ForceFeedback\ntrigger1 = 1\n{parameters}\n"
            ))
            .map(|states| match states.controller(0).kind {
                ControllerKind::ForceFeedback(index) => states.force_feedback(index).waveform,
                other => panic!("{other:?}"),
            })
        };
        assert_eq!(waveform("waveform = sine"), Ok(Waveform::Sine));
        assert_eq!(waveform("waveform = Square"), Ok(Waveform::Square));
        assert_eq!(waveform("waveform = sinesquare"), Ok(Waveform::Both));
        assert_eq!(waveform("waveform = off"), Ok(Waveform::Off));
        assert_eq!(waveform("time = 5"), Ok(Waveform::Sine));
        assert!(waveform("waveform =").is_err());
        assert!(waveform("waveform = triangle").is_err());
    }

    /// Follows Ikemen-GO: a `postype` is read by its first letter, and its first two for `p2`;
    /// blank or another letter leaves the controller out. A `space` it doesn't know is as if not
    /// written, and a blank one leaves the controller out.
    #[test]
    fn a_position_type_and_a_space_are_words_they_know() {
        let read_explod = |parameters: &str| explod(parameters).map(|explod| (explod.position_type, explod.space));
        assert_eq!(read_explod("postype = p2"), Ok((Some(PositionType::Opponent), None)));
        assert_eq!(read_explod("postype = P1"), Ok((Some(PositionType::Player), None)));
        assert_eq!(read_explod("postype = front"), Ok((Some(PositionType::Front), None)));
        assert_eq!(read_explod("postype = l"), Ok((Some(PositionType::Left), None)));
        assert_eq!(read_explod("postype = none"), Ok((Some(PositionType::None), None)));
        assert!(read_explod("postype =").is_err());
        assert!(read_explod("postype = middle").is_err());
        assert_eq!(read_explod("space = screen"), Ok((None, Some(ExplodSpace::Screen))));
        assert_eq!(read_explod("space = Stage"), Ok((None, Some(ExplodSpace::Stage))));
        assert_eq!(read_explod("space = sky"), Ok((None, None)));
        assert!(read_explod("space =").is_err());
        let projectile = |parameters: &str| {
            read(&format!(
                "[State 0, 1]\ntype = Projectile\ntrigger1 = 1\nattr = S, SP\n{parameters}\n"
            ))
            .map(|states| match states.controller(0).kind {
                ControllerKind::Projectile { projectile, .. } => states.projectile(projectile).position_type,
                other => panic!("{other:?}"),
            })
        };
        assert_eq!(projectile("postype = back"), Ok(Some(PositionType::Back)));
        assert_eq!(projectile("offset = 1, 2"), Ok(None));
        assert!(projectile("postype =").is_err());
        assert!(projectile("postype = x").is_err());
    }

    #[test]
    fn an_explod_from_the_fight_says_so_and_keeps_its_words() {
        let states =
            controllers("[State 0, 1]\ntype = Explod\ntrigger1 = 1\nanim = F60 + 1\npostype = back\ntrans = add1\nvelocity = -4.2, -7\n");
        let ControllerKind::Explod(index) = states.controller(0).kind else {
            panic!("{:?}", states.controller(0).kind);
        };
        let explod = states.explod(index);
        assert_eq!(explod.animation.source, ActionSource::Fight);
        assert!(explod.animation.number.is_some());
        assert_eq!(explod.position_type, Some(PositionType::Back));
        assert_eq!(explod.transparency, Some(Transparency::AddHalf));
        assert!(explod.velocity.iter().all(Option::is_some), "`velocity` is `vel`");
    }

    #[test]
    fn a_modification_names_what_it_changes() {
        let states = controllers("[State 0, 1]\ntype = ModifyExplod\ntrigger1 = 1\nid = 3\n");
        let ControllerKind::ModifyExplod(index) = states.controller(0).kind else {
            panic!("{:?}", states.controller(0).kind);
        };
        assert!(states.explod(index).id.is_some());
        assert!(states.explod(index).animation.number.is_none());
    }

    #[test]
    fn a_projectile_has_a_hit_definition_and_its_own_keys() {
        let states = controllers(
            "[State 0, 1]\ntype = Projectile\ntrigger1 = 1\nprojid = 7\nattr = S, SP\ndamage = 30\nafterimage.length = 5\n",
        );
        let ControllerKind::Projectile {
            hit_definition,
            projectile,
        } = states.controller(0).kind
        else {
            panic!("{:?}", states.controller(0).kind);
        };
        assert!(states.hit_definition(hit_definition).damage[0].is_some());
        let projectile = states.projectile(projectile);
        assert!(projectile.id.is_some());
        assert!(projectile.after_image.length.is_some());
    }

    #[test]
    fn what_games_write_loosely_still_loads() {
        let states = controllers(
            "[State 0, 1]\ntype = Explod\ntrigger1 = 1\nanim = 1\npostype = p1, front\nshadow = 0, 0, 1\ntrans = sideways\n\
             [State 0, 2]\ntype = EnvShake\ntrigger1 = 1\nampl = 3\n",
        );
        let ControllerKind::Explod(index) = states.controller(0).kind else {
            panic!("{:?}", states.controller(0).kind);
        };
        let explod = states.explod(index);
        assert_eq!(explod.position_type, Some(PositionType::Player), "only `p1` counts");
        assert!(
            explod.shadow.iter().all(Option::is_some),
            "a colour, red, green and blue"
        );
        assert_eq!(explod.transparency, None, "an unknown word is as if not written");
        assert!(
            matches!(states.controller(1).kind, ControllerKind::EnvironmentShake(_)),
            "time can be left out"
        );
    }
}
