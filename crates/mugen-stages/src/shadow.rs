//! [`StageShadow`]: a stage's `[Shadow]` section.

use mugen_backgrounds::StageVersion;
use mugen_geometry::IVec2;
use mugen_sprites::Color;
use mugen_text::{TextSection, ValueSource};

/// `intensity` when it isn't given.
const DEFAULT_INTENSITY: i32 = 128;
/// `yscale` when it isn't given.
const DEFAULT_VERTICAL_SCALE: f32 = 0.4;

/// How shadows look on a stage.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct StageShadow {
    pub intensity: i32,
    /// What its shadows subtract from what is under them: the section's `color` on a stage for a
    /// release before 1.1, and black, which subtracts nothing, on one for 1.1, whose documentation
    /// says the key is ignored. Follows Ikemen-GO, but for a stage that doesn't say it is for 1.1
    /// and whose sprites are an SFF 2.01 file: Ikemen-GO counts that one as for 1.1, and here
    /// `mugenversion` alone decides.
    pub color: Color,
    pub vertical_scale: f32,
    pub horizontal_shear: f32,
    /// `fade.range`: the heights between which a shadow fades away.
    pub fade_range: Option<IVec2>,
}

impl StageShadow {
    /// The `[Shadow]` section of a stage for `version`, `None` for one that names none.
    pub fn from_section(section: &TextSection, version: Option<StageVersion>) -> Self {
        let color = if version == Some(StageVersion::V1_1) {
            Color::BLACK
        } else {
            section.get_or("color", Color::BLACK)
        };
        Self {
            intensity: section.get_or("intensity", DEFAULT_INTENSITY),
            color,
            vertical_scale: section.get_or("yscale", DEFAULT_VERTICAL_SCALE),
            horizontal_shear: section.get_or("xshear", 0.0),
            fade_range: section.get("fade.range"),
        }
    }
}
