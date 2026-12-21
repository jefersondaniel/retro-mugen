//! [`FadeColors`]: how a fade through black changes what a screen draws.

use engine::prelude::*;
use mugen_screens::{ScreenFade, UNFADED_LEVEL};
use mugen_sprites::Color as SpriteColor;

use crate::images::MAXIMUM_CHANNEL_VALUE;

/// How much of the picture a frame faded to `level` keeps: 0 fully faded, 1 not faded.
pub(crate) fn kept_share(level: u16) -> f32 {
    f32::from(level.min(UNFADED_LEVEL)) / f32::from(UNFADED_LEVEL)
}

/// What a fade multiplies every colour drawn by.
///
/// Follows Ikemen-GO, which lays the fade colour over the finished picture at the share the fade
/// covers. Through black, that is every colour multiplied by the share left, so it is done as each
/// item draws, under additive and subtractive sprites too, without another blend of the whole
/// screen, which low-end devices would pay for on every frame of a fade. It is the same picture but
/// where additive sprites add up past full brightness, which stays a little brighter until the
/// fade is full. A fade through any other colour leaves the items and the clear colour as they are: a
/// [`FadeCoverView`](crate::views::fade_cover_view::FadeCoverView) lays it over them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct FadeColors {
    multiplier: f32,
}

impl FadeColors {
    pub(crate) const UNFADED: Self = Self { multiplier: 1.0 };

    pub(crate) fn new(fade: ScreenFade) -> Self {
        if fade.color != SpriteColor::BLACK {
            return Self::UNFADED;
        }
        Self {
            multiplier: kept_share(fade.level),
        }
    }

    /// What the fade does to a layer's items, as they draw.
    pub(crate) fn layer_color(&self) -> LayerColor {
        LayerColor::tint(Color::rgb(self.multiplier, self.multiplier, self.multiplier))
    }

    /// The colour a frame clears to under the fade: as the fade changes any drawn colour, left
    /// for the GPU to round as it rounds drawn pixels.
    pub(crate) fn clear_color(&self, color: SpriteColor) -> Color {
        let channel = |value: u8| f32::from(value) / MAXIMUM_CHANNEL_VALUE * self.multiplier;
        Color::rgb(channel(color.red), channel(color.green), channel(color.blue))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF_LEVEL: u16 = UNFADED_LEVEL / 2;

    fn fade(level: u16, color: SpriteColor) -> FadeColors {
        FadeColors::new(ScreenFade { level, color })
    }

    #[test]
    fn an_unfaded_screen_keeps_its_colours() {
        assert_eq!(fade(UNFADED_LEVEL, SpriteColor::BLACK), FadeColors::UNFADED);
        assert_eq!(FadeColors::UNFADED.layer_color(), LayerColor::identity());
    }

    #[test]
    fn a_fade_to_black_multiplies_every_colour_by_its_level() {
        let colors = fade(HALF_LEVEL, SpriteColor::BLACK);
        assert_eq!(colors.layer_color(), LayerColor::tint(Color::rgb(0.5, 0.5, 0.5)));
        assert_eq!(
            colors.clear_color(SpriteColor::new(255, 128, 0)),
            Color::rgb(0.5, 128.0 / 255.0 / 2.0, 0.0)
        );
        assert_eq!(
            fade(0, SpriteColor::BLACK).clear_color(SpriteColor::WHITE),
            Color::rgb(0.0, 0.0, 0.0)
        );
    }

    #[test]
    fn a_fade_to_any_other_colour_changes_nothing_as_it_draws() {
        for color in [
            SpriteColor::WHITE,
            SpriteColor::new(240, 240, 240),
            SpriteColor::new(0, 0, 1),
        ] {
            for level in [0, HALF_LEVEL, UNFADED_LEVEL] {
                assert_eq!(fade(level, color), FadeColors::UNFADED, "{color:?} at {level}");
            }
        }
    }
}
