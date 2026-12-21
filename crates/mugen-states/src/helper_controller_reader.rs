//! Reads the controllers of helpers: `Helper`, `DestroySelf`, `BindToParent` and `BindToRoot`.

use crate::parameter_reader::ParameterReader;
use crate::parameter_tables;
use crate::{
    ControllerKind, DestroySelfParameters, FamilyBindParameters, HelperParameters, HelperSizeParameters, HelperType,
    PositionType, StateError,
};

/// `Helper`. Its `name` only names it in 1.1's debug display, so it isn't kept.
pub(crate) fn helper(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    let parameters = HelperParameters {
        // A `helpertype` or `postype` written blank, or as a word it doesn't know (`helpertype`
        // knows `normal`, `player` and what starts with `proj`), leaves the controller out: see
        // `checked_word`. Follows Ikemen-GO.
        helper_type: reader.checked_word("helpertype", HelperType::from_text)?,
        id: reader.optional("id")?,
        position: reader.pair("pos")?,
        position_type: reader.checked_word("postype", PositionType::from_text)?,
        facing: reader.optional("facing")?,
        state: reader.optional("stateno")?,
        key_control: reader.optional("keyctrl")?,
        own_palette: reader.optional("ownpal")?,
        remap_palette: reader.pair("remappal")?,
        super_move_time: reader.optional("supermovetime")?,
        pause_move_time: reader.optional("pausemovetime")?,
        size: HelperSizeParameters {
            scale: [reader.optional("size.xscale")?, reader.optional("size.yscale")?],
            ground_back: reader.optional("size.ground.back")?,
            ground_front: reader.optional("size.ground.front")?,
            air_back: reader.optional("size.air.back")?,
            air_front: reader.optional("size.air.front")?,
            height: reader.optional("size.height")?,
            projectiles_scaled: reader.optional("size.proj.doscale")?,
            head_position: reader.pair("size.head.pos")?,
            mid_position: reader.pair("size.mid.pos")?,
            shadow_offset: reader.optional("size.shadowoffset")?,
        },
    };
    Ok(ControllerKind::Helper(parameter_tables::add(
        &mut reader.tables.helpers,
        parameters,
    )))
}

pub(crate) fn destroy_self(reader: &mut ParameterReader) -> Result<ControllerKind, StateError> {
    Ok(ControllerKind::DestroySelf(DestroySelfParameters {
        recursive: reader.optional("recursive")?,
        remove_explods: reader.optional("removeexplods")?,
    }))
}

/// `BindToParent` and `BindToRoot`.
pub(crate) fn family_bind(reader: &mut ParameterReader) -> Result<FamilyBindParameters, StateError> {
    Ok(FamilyBindParameters {
        time: reader.optional("time")?,
        facing: reader.optional("facing")?,
        position: reader.pair("pos")?,
    })
}
