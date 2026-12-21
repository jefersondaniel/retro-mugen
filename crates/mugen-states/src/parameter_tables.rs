//! [`ParameterTables`]: what controllers with many parameters say, kept beside them so that a
//! controller stays small.

use crate::{
    AfterImageParameters, ClipboardParameters, ExplodParameters, ForceFeedbackParameters, HelperParameters,
    HitDefinitionParameters, PaletteEffectParameters, ProjectileParameters,
};

/// What the controllers with many parameters say, each by the index its controller holds.
#[derive(Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct ParameterTables {
    /// `HitDef`, `ReversalDef`, and the `HitDef` of a `Projectile`.
    pub hit_definitions: Vec<HitDefinitionParameters>,
    /// `Explod` and `ModifyExplod`.
    pub explods: Vec<ExplodParameters>,
    pub projectiles: Vec<ProjectileParameters>,
    pub palette_effects: Vec<PaletteEffectParameters>,
    pub after_images: Vec<AfterImageParameters>,
    pub force_feedbacks: Vec<ForceFeedbackParameters>,
    pub helpers: Vec<HelperParameters>,
    /// `DisplayToClipboard` and `AppendToClipboard`.
    pub clipboards: Vec<ClipboardParameters>,
}

/// Adds `parameters` to `table`, giving where it went.
pub(crate) fn add<T>(table: &mut Vec<T>, parameters: T) -> u32 {
    table.push(parameters);
    (table.len() - 1) as u32
}
