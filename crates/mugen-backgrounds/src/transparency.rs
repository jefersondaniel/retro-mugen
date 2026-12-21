//! [`Transparency`]: how an element blends, from `trans` and `alpha`.

use mugen_geometry::IVec2;
use mugen_sprites::Blending;
use mugen_text::FromValue;

/// Blend weights are out of 256: this one is full strength.
const FULL_WEIGHT: i32 = 256;
/// Half strength: what `add1` keeps of what is behind the sprite.
const HALF_WEIGHT: i32 = FULL_WEIGHT / 2;
/// No strength at all.
const NO_WEIGHT: i32 = 0;

/// `alpha = source, destination` when it is missing for `addalpha`: the sprite at full
/// strength over nothing of what is behind it.
pub(crate) const DEFAULT_ALPHA: IVec2 = IVec2::new(FULL_WEIGHT, NO_WEIGHT);
/// `add`'s weights: the sprite added whole to all that is behind it.
const ADD_ALPHA: IVec2 = IVec2::new(FULL_WEIGHT, FULL_WEIGHT);
/// `add1`'s weights: the sprite added whole to half of what is behind it.
const ADD_HALF_DESTINATION_ALPHA: IVec2 = IVec2::new(FULL_WEIGHT, HALF_WEIGHT);

/// The `trans` key of an element.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Transparency {
    /// Missing, empty, `default` or `none`: sprites are drawn opaque and animation frames keep
    /// their own blending. Follows Ikemen-GO, which reads `none` as `default` in every
    /// background, whatever its file's version.
    #[default]
    Default,
    /// A word not listed here: drawn opaque, whatever an animation's frames say. Our own rule,
    /// so a stage with a word it doesn't know still loads.
    Unknown,
    /// `add`.
    Add,
    /// `add1`: added over the background at half brightness.
    AddHalfDestination,
    /// `sub`.
    Subtract,
    /// `addalpha`: added with the weights of `alpha`.
    AddAlpha,
}

impl Transparency {
    /// The `alpha` weights an addition has before `alpha` writes over them: `add` adds the
    /// sprite whole to all of what is behind it, `add1` to half of it, and `addalpha` to none of
    /// it. Follows Ikemen-GO.
    pub fn default_alpha(self) -> IVec2 {
        match self {
            Self::Add => ADD_ALPHA,
            Self::AddHalfDestination => ADD_HALF_DESTINATION_ALPHA,
            _ => DEFAULT_ALPHA,
        }
    }

    /// The blending to draw with, given the element's `alpha` weights: `add`, `add1` and
    /// `addalpha` add with them, each limited to 0 to 256 (the documentation's range), and the
    /// other values have no weights to take. `None` keeps each animation frame's own blending.
    /// Follows Ikemen-GO, whose subtraction can take weights that ours has no room for.
    pub fn blending(self, alpha: IVec2) -> Option<Blending> {
        let weight = |weight: i32| weight.clamp(NO_WEIGHT, FULL_WEIGHT) as u16;
        match self {
            Self::Default => None,
            Self::Unknown => Some(Blending::None),
            Self::Add | Self::AddHalfDestination | Self::AddAlpha => Some(Blending::Add {
                source_weight: weight(alpha.x),
                destination_weight: weight(alpha.y),
            }),
            Self::Subtract => Some(Blending::Subtract),
        }
    }
}

/// Words are matched ignoring case.
impl FromValue for Transparency {
    fn from_value(value: &str) -> Option<Self> {
        let is = |word: &str| value.eq_ignore_ascii_case(word);
        Some(if value.is_empty() || is("default") || is("none") {
            Self::Default
        } else if is("add") {
            Self::Add
        } else if is("add1") {
            Self::AddHalfDestination
        } else if is("sub") {
            Self::Subtract
        } else if is("addalpha") {
            Self::AddAlpha
        } else {
            Self::Unknown
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn additions_start_from_their_own_weights_and_alpha_is_limited_to_its_range() {
        let add = |transparency: Transparency, alpha: IVec2| transparency.blending(alpha);
        assert_eq!(
            add(Transparency::Add, Transparency::Add.default_alpha()),
            Some(Blending::ADD)
        );
        assert_eq!(
            add(
                Transparency::AddHalfDestination,
                Transparency::AddHalfDestination.default_alpha()
            ),
            Some(Blending::ADD_HALF_DESTINATION)
        );
        assert_eq!(
            add(Transparency::AddAlpha, Transparency::AddAlpha.default_alpha()),
            Some(Blending::ADD_ALPHA)
        );
        assert_eq!(
            add(Transparency::Add, IVec2::new(300, -5)),
            Some(Blending::Add {
                source_weight: 256,
                destination_weight: 0
            }),
            "limited at both ends"
        );
        assert_eq!(
            add(Transparency::Subtract, IVec2::new(10, 10)),
            Some(Blending::Subtract)
        );
        assert_eq!(add(Transparency::Unknown, IVec2::new(10, 10)), Some(Blending::None));
        assert_eq!(add(Transparency::Default, IVec2::new(10, 10)), None);
    }

    #[test]
    fn none_is_default_and_a_word_nothing_knows_draws_opaque() {
        assert_eq!(Transparency::from_value("NoNe"), Some(Transparency::Default));
        assert_eq!(Transparency::from_value("avg"), Some(Transparency::Unknown));
        assert_eq!(Transparency::Unknown.blending(DEFAULT_ALPHA), Some(Blending::None));
    }
}
