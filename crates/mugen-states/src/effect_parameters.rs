//! What the controllers of effects say: explods, palette effects, after-images, shakes, dust,
//! palette remaps, force feedback and projectiles, compiled when a character loads and worked
//! out when they fire.

use mugen_expressions::ExpressionId;

use crate::ExpressionPair;

/// Three values written as one, for red, green and blue, any of which may be left out.
pub type ExpressionTriple = [Option<ExpressionId>; 3];

/// Whose actions an action number names.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ActionSource {
    /// The character's own `.air`.
    #[default]
    Character,
    /// The fight's own effects, `fightfx.air`.
    Fight,
}

/// An action as written: `F60` is one of the fight's, `S100` or `100` one of the character's,
/// or the other way round where a controller says so.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ActionReference {
    pub source: ActionSource,
    /// `None` when it isn't written.
    pub number: Option<ExpressionId>,
}

/// How an effect is blended, as `trans` writes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Transparency {
    /// What the action's own elements say.
    Default,
    None,
    Add,
    /// Added at half strength.
    AddHalf,
    /// Added with the weights `alpha` gives.
    AddAlpha,
    Subtract,
}

impl Transparency {
    pub fn from_text(written: &str) -> Option<Self> {
        Some(match written.trim().to_ascii_lowercase().as_str() {
            "default" => Self::Default,
            "none" => Self::None,
            "add" => Self::Add,
            "add1" => Self::AddHalf,
            "addalpha" => Self::AddAlpha,
            "sub" => Self::Subtract,
            _ => return None,
        })
    }
}

/// `postype`: what a position counts from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PositionType {
    /// The player's axis, forward of where it faces.
    Player,
    /// The opponent's axis.
    Opponent,
    /// The edge of the screen the player faces.
    Front,
    /// The edge of the screen behind the player.
    Back,
    Left,
    Right,
    /// The stage's middle, on the floor.
    None,
}

impl PositionType {
    /// Reads the first letter, and a `p`'s second: what follows doesn't
    /// count, so `p1, front` is `p1`.
    pub fn from_text(written: &str) -> Option<Self> {
        let written = written.trim().to_ascii_lowercase();
        let mut letters = written.bytes();
        Some(match (letters.next()?, letters.next()) {
            (b'p', Some(b'2')) => Self::Opponent,
            (b'p', _) => Self::Player,
            (b'f', _) => Self::Front,
            (b'b', _) => Self::Back,
            (b'l', _) => Self::Left,
            (b'r', _) => Self::Right,
            (b'n', _) => Self::None,
            _ => return None,
        })
    }
}

/// `space` of an explod.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ExplodSpace {
    /// Where players are: it moves with the camera.
    Stage,
    /// The screen, from its top left corner.
    Screen,
}

impl ExplodSpace {
    pub fn from_text(written: &str) -> Option<Self> {
        Some(match written.trim().to_ascii_lowercase().as_str() {
            "stage" => Self::Stage,
            "screen" => Self::Screen,
            _ => return None,
        })
    }
}

/// `PalFX`, and a `HitDef`'s `palfx.*`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PaletteEffectParameters {
    pub time: Option<ExpressionId>,
    pub add: ExpressionTriple,
    pub multiply: ExpressionTriple,
    /// The three amplitudes, then the period.
    pub sine_add: [Option<ExpressionId>; 4],
    pub invert_all: Option<ExpressionId>,
    pub color: Option<ExpressionId>,
}

/// `Trans`: how the player blends for one tick.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TransParameters {
    /// `None` when not written: what the action says, as `default`.
    pub transparency: Option<Transparency>,
    /// `alpha`: the source's and the destination's weights, out of 256.
    pub alpha: [Option<ExpressionId>; 2],
}

/// `AngleDraw`: draws the player turned and scaled for one tick.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AngleDrawParameters {
    /// Sets the angle first, in degrees.
    pub value: Option<ExpressionId>,
    /// `scale`: what the drawing is scaled by.
    pub scale: [Option<ExpressionId>; 2],
}

/// `EnvColor`: the screen filled with one colour for a while.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EnvironmentColorParameters {
    /// `value`: red, green and blue.
    pub color: ExpressionTriple,
    pub time: Option<ExpressionId>,
    /// `under`: whether players and what they show are drawn over it.
    pub under: Option<ExpressionId>,
}

/// `AfterImage`, and a projectile's `afterimage.*`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AfterImageParameters {
    pub time: Option<ExpressionId>,
    pub length: Option<ExpressionId>,
    pub palette_color: Option<ExpressionId>,
    pub palette_invert_all: Option<ExpressionId>,
    pub palette_bright: ExpressionTriple,
    pub palette_contrast: ExpressionTriple,
    pub palette_post_bright: ExpressionTriple,
    pub palette_add: ExpressionTriple,
    pub palette_multiply: ExpressionTriple,
    pub time_gap: Option<ExpressionId>,
    pub frame_gap: Option<ExpressionId>,
    pub transparency: Option<Transparency>,
}

/// `EnvShake`, and a `HitDef`'s `envshake.*` and `fall.envshake.*`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ShakeParameters {
    pub time: Option<ExpressionId>,
    pub frequency: Option<ExpressionId>,
    pub amplitude: Option<ExpressionId>,
    pub phase: Option<ExpressionId>,
}

/// `Explod`, and `ModifyExplod`, for which everything may be left out.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ExplodParameters {
    pub animation: ActionReference,
    pub id: Option<ExpressionId>,
    pub space: Option<ExplodSpace>,
    pub position: ExpressionPair,
    pub position_type: Option<PositionType>,
    pub facing: Option<ExpressionId>,
    pub vertical_facing: Option<ExpressionId>,
    pub bind_id: Option<ExpressionId>,
    pub bind_time: Option<ExpressionId>,
    pub velocity: ExpressionPair,
    pub acceleration: ExpressionPair,
    pub random: ExpressionPair,
    pub remove_time: Option<ExpressionId>,
    pub super_move: Option<ExpressionId>,
    pub super_move_time: Option<ExpressionId>,
    pub pause_move_time: Option<ExpressionId>,
    pub scale: ExpressionPair,
    pub angle: Option<ExpressionId>,
    /// `xangle` and `yangle`: turns about the horizontal and the vertical axis, in degrees.
    pub axis_angles: ExpressionPair,
    pub sprite_priority: Option<ExpressionId>,
    pub on_top: Option<ExpressionId>,
    /// `shadow` (`projshadow` for a projectile): up to three values, red, green and blue, one
    /// left out being 0. The docs give one, and a shadow is drawn when it isn't 0; the three
    /// together are one colour, as [`Shadow::from_values`] reads them.
    pub shadow: ExpressionTriple,
    pub own_palette: Option<ExpressionId>,
    pub remap_palette: ExpressionPair,
    pub remove_on_get_hit: Option<ExpressionId>,
    pub ignore_hit_pause: Option<ExpressionId>,
    pub transparency: Option<Transparency>,
    /// The source and destination weights of `AddAlpha`.
    pub alpha: ExpressionPair,
}

/// What a `Projectile` says beyond its `HitDef`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProjectileParameters {
    pub id: Option<ExpressionId>,
    pub animation: Option<ExpressionId>,
    pub hit_animation: Option<ExpressionId>,
    pub remove_animation: Option<ExpressionId>,
    pub cancel_animation: Option<ExpressionId>,
    pub scale: ExpressionPair,
    pub remove: Option<ExpressionId>,
    pub remove_time: Option<ExpressionId>,
    pub velocity: ExpressionPair,
    pub remove_velocity: ExpressionPair,
    pub acceleration: ExpressionPair,
    pub velocity_multiplier: ExpressionPair,
    pub hits: Option<ExpressionId>,
    pub miss_time: Option<ExpressionId>,
    pub priority: Option<ExpressionId>,
    pub sprite_priority: Option<ExpressionId>,
    pub edge_bound: Option<ExpressionId>,
    pub stage_bound: Option<ExpressionId>,
    pub height_bound: ExpressionPair,
    pub offset: ExpressionPair,
    pub position_type: Option<PositionType>,
    /// `shadow` (`projshadow` for a projectile): up to three values, red, green and blue, one
    /// left out being 0. The docs give one, and a shadow is drawn when it isn't 0; the three
    /// together are one colour, as [`Shadow::from_values`] reads them.
    pub shadow: ExpressionTriple,
    pub super_move_time: Option<ExpressionId>,
    pub pause_move_time: Option<ExpressionId>,
    pub own_palette: Option<ExpressionId>,
    pub remap_palette: ExpressionPair,
    pub after_image: AfterImageParameters,
}

/// What an explod's `shadow` or a projectile's `projshadow` draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shadow {
    None,
    /// A shadow in the stage's shadow colour.
    StageColor,
    /// A shadow in this colour.
    Color {
        red: u8,
        green: u8,
        blue: u8,
    },
}

impl Shadow {
    /// Reads the three values, worked out, as Ikemen-GO does: they are packed into one colour,
    /// red into the high byte whole and green and blue cut to their low byte each. A colour of 0
    /// draws no shadow, as the docs' 0 does; one below 0, which a negative red makes, draws the
    /// stage's shadow colour; any other draws a shadow in that colour.
    pub fn from_values([red, green, blue]: [i32; 3]) -> Self {
        const BYTE: i32 = 0xff;
        const RED_SHIFT: u32 = 16;
        const GREEN_SHIFT: u32 = 8;
        let packed = (red << RED_SHIFT) | ((green & BYTE) << GREEN_SHIFT) | (blue & BYTE);
        let byte = |shift: u32| ((packed >> shift) & BYTE) as u8;
        match packed {
            0 => Self::None,
            negative if negative < 0 => Self::StageColor,
            _ => Self::Color {
                red: byte(RED_SHIFT),
                green: byte(GREEN_SHIFT),
                blue: byte(0),
            },
        }
    }

    /// Whether anything is drawn.
    pub fn is_drawn(self) -> bool {
        self != Self::None
    }
}

/// `MakeDust`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DustParameters {
    pub position: ExpressionPair,
    /// Where a second cloud shows, when written.
    pub second_position: ExpressionPair,
    pub spacing: Option<ExpressionId>,
}

/// `GameMakeAnim`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GameAnimationParameters {
    /// The fight's action it plays.
    pub action: Option<ExpressionId>,
    /// Whether it shows under the players rather than over everything.
    pub under: Option<ExpressionId>,
    pub position: ExpressionPair,
    /// How far it lands off `pos` at random, each way together.
    pub random: Option<ExpressionId>,
}

/// `RemapPal`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PaletteRemapParameters {
    pub source: ExpressionPair,
    pub destination: ExpressionPair,
}

/// `ForceFeedback`'s `waveform`: which of a pad's motors it runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Waveform {
    /// The large, slow motor.
    #[default]
    Sine,
    /// The small, fast one.
    Square,
    Both,
    /// Stops what runs.
    Off,
}

impl Waveform {
    pub fn from_text(written: &str) -> Option<Self> {
        Some(match written.trim().to_ascii_lowercase().as_str() {
            "sine" => Self::Sine,
            "square" => Self::Square,
            "sinesquare" => Self::Both,
            "off" => Self::Off,
            _ => return None,
        })
    }
}

/// `ForceFeedback`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ForceFeedbackParameters {
    pub waveform: Waveform,
    pub time: Option<ExpressionId>,
    /// A start, then how it changes with each tick, its square and its cube.
    pub frequency: [Option<ExpressionId>; 4],
    pub amplitude: [Option<ExpressionId>; 4],
    /// Whether it is the player's own pad, rather than its opponent's.
    pub own_pad: Option<ExpressionId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shadow_is_drawn_when_its_packed_colour_isnt_0() {
        assert_eq!(Shadow::from_values([0, 0, 0]), Shadow::None);
        assert!(!Shadow::from_values([0, 0, 0]).is_drawn());
        assert_eq!(
            Shadow::from_values([1, 0, 0]),
            Shadow::Color {
                red: 1,
                green: 0,
                blue: 0
            }
        );
        assert_eq!(
            Shadow::from_values([0, 0, 7]),
            Shadow::Color {
                red: 0,
                green: 0,
                blue: 7
            }
        );
        assert_eq!(
            Shadow::from_values([10, 20, 30]),
            Shadow::Color {
                red: 10,
                green: 20,
                blue: 30
            }
        );
    }

    #[test]
    fn a_negative_red_draws_the_stages_shadow_colour() {
        assert_eq!(Shadow::from_values([-1, 0, 0]), Shadow::StageColor);
        assert_eq!(Shadow::from_values([-1, -1, -1]), Shadow::StageColor);
        assert!(Shadow::from_values([-5, 0, 0]).is_drawn());
    }

    #[test]
    fn green_and_blue_keep_their_low_byte_and_red_counts_whole() {
        assert_eq!(
            Shadow::from_values([0, -1, 0]),
            Shadow::Color {
                red: 0,
                green: 255,
                blue: 0
            }
        );
        assert_eq!(
            Shadow::from_values([0, 256, 512]),
            Shadow::None,
            "only bits a byte holds"
        );
        assert_eq!(
            Shadow::from_values([256, 0, 0]),
            Shadow::Color {
                red: 0,
                green: 0,
                blue: 0
            },
            "drawn, in black"
        );
    }
}
