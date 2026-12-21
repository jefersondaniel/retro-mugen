//! [`FightScreenLayer`]: where in a fight's drawing an element goes.

use mugen_elements::ElementDefinition;
use mugen_text::{TextSection, ValueSource};

/// The `layerno` of each layer.
const UNDER_PLAYERS_NUMBER: i32 = 0;
const OVER_PLAYERS_NUMBER: i32 = 1;
const OVER_STAGE_NUMBER: i32 = 2;

/// An element's `layerno`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FightScreenLayer {
    /// `0`: over the stage's back layer, under the players.
    UnderPlayers,
    /// `1`: over the players, under the stage's front layer.
    OverPlayers,
    /// `2`: over everything.
    OverStage,
}

impl FightScreenLayer {
    /// The layer of an element, if it has one.
    /// Follows Ikemen-GO: a `layerno` past 2 draws over everything, as 2 does, and one below 0
    /// is on no layer, so the element is never drawn.
    pub fn of(element: &ElementDefinition) -> Option<Self> {
        match element.layer {
            UNDER_PLAYERS_NUMBER => Some(Self::UnderPlayers),
            OVER_PLAYERS_NUMBER => Some(Self::OverPlayers),
            number if number >= OVER_STAGE_NUMBER => Some(Self::OverStage),
            _ => None,
        }
    }

    /// Its `layerno`.
    pub(crate) const fn number(self) -> i32 {
        match self {
            Self::UnderPlayers => UNDER_PLAYERS_NUMBER,
            Self::OverPlayers => OVER_PLAYERS_NUMBER,
            Self::OverStage => OVER_STAGE_NUMBER,
        }
    }
}

/// Reads the element of the keys starting with `prefix` and a dot, on `layer` when it writes no
/// `layerno` of its own: for the fight screen's parts that aren't under the players unless they
/// say.
pub(crate) fn read_element_on_layer(section: &TextSection, prefix: &str, layer: FightScreenLayer) -> ElementDefinition {
    let mut element = ElementDefinition::from_section(section, prefix);
    if section.key_group(prefix).integer("layerno").is_none() {
        element.layer = layer.number();
    }
    element
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(layer: i32) -> Option<FightScreenLayer> {
        FightScreenLayer::of(&ElementDefinition {
            layer,
            ..ElementDefinition::default()
        })
    }

    #[test]
    fn each_layerno_has_its_layer_and_one_past_the_last_draws_over_everything() {
        assert_eq!(on(0), Some(FightScreenLayer::UnderPlayers));
        assert_eq!(on(1), Some(FightScreenLayer::OverPlayers));
        assert_eq!(on(2), Some(FightScreenLayer::OverStage));
        assert_eq!(on(3), Some(FightScreenLayer::OverStage));
        assert_eq!(on(i32::MAX), Some(FightScreenLayer::OverStage));
    }

    #[test]
    fn a_layerno_below_0_is_never_drawn() {
        assert_eq!(on(-1), None);
        assert_eq!(on(i32::MIN), None);
    }

    #[test]
    fn each_layer_gives_its_layerno_back() {
        for number in [0, 1, 2] {
            assert_eq!(on(number).map(FightScreenLayer::number), Some(number));
        }
    }
}
