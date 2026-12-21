//! [`ItemColors`]: a palette effect as the engine draws it on one item.

use engine::prelude::*;
use mugen_fight::{PaletteColors, FULL_CHANNEL};
use mugen_sprites::Color as SpriteColor;

use crate::images::{engine_color, MAXIMUM_CHANNEL_VALUE};

/// How much each channel counts in the grey a palette effect's `color` goes towards: the three
/// channels count alike, the grey being their average. Follows Ikemen-GO.
const GREY_CHANNEL_WEIGHT: f32 = 1.0 / 3.0;

/// The grey a palette effect's `color` goes towards, made once.
pub(crate) fn grey_weights() -> anyhow::Result<GrayscaleWeights> {
    GrayscaleWeights::new(GREY_CHANNEL_WEIGHT, GREY_CHANNEL_WEIGHT, GREY_CHANNEL_WEIGHT)
}

/// The colours a sprite is drawn in.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum SpriteColors {
    /// Its own, through a palette effect.
    Palette(PaletteColors),
    /// One colour wherever it isn't see-through, as a shadow is drawn.
    Flat(SpriteColor),
}

impl From<PaletteColors> for SpriteColors {
    fn from(colors: PaletteColors) -> Self {
        Self::Palette(colors)
    }
}

/// What an item is drawn with for a palette effect: a multiply, and the rest of it when there
/// is more. An effect that only multiplies keeps an identity transform, so its item draws with
/// the plain shader, as items without effects do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct ItemColors {
    pub(crate) color_mod: Color,
    pub(crate) transform: ColorTransform,
}

impl ItemColors {
    /// What an item is drawn with for `colors`: a palette effect as [`ItemColors::new`] makes it,
    /// or a flat colour as nothing of the sprite's own times black, with the colour added. A
    /// black one is a multiply alone, and draws with the plain shader.
    pub(crate) fn of(colors: SpriteColors, grey: GrayscaleWeights) -> Self {
        match colors {
            SpriteColors::Palette(colors) => Self::new(colors, grey),
            SpriteColors::Flat(color) => Self {
                color_mod: Color::BLACK,
                transform: ColorTransform::identity().add(engine_color(color)),
            },
        }
    }

    /// A palette effect greys each channel by `color`, inverts it, adds `add` and multiplies by
    /// `multiply`, clamping once at the end. The engine greys, inverts, multiplies by `color_mod`
    /// and then adds, so what is added goes in multiplied.
    pub(crate) fn new(colors: PaletteColors, grey: GrayscaleWeights) -> Self {
        let full = FULL_CHANNEL as f32;
        let multiply = colors.multiply.map(|channel| channel as f32 / full);
        let add: [f32; 3] =
            std::array::from_fn(|channel| colors.add[channel] as f32 / MAXIMUM_CHANNEL_VALUE * multiply[channel]);
        let [red, green, blue] = multiply;
        let mut transform = ColorTransform::identity().add(Color::rgb(add[0], add[1], add[2]));
        if colors.color < FULL_CHANNEL {
            let kept = colors.color.max(0) as f32 / full;
            transform = transform.desaturate(1.0 - kept).with_grayscale_weights(grey);
        }
        if colors.invert {
            transform = transform.with_invert();
        }
        Self {
            color_mod: Color::rgb(red, green, blue),
            transform,
        }
    }
}

/// A palette effect on a whole layer, which the engine folds into each item as it draws: the
/// grey and inversion before the item's own colours, then a multiply and an add.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct LayerEffect {
    pub(crate) desaturate: f32,
    pub(crate) invert: bool,
    pub(crate) multiply: Color,
    /// Added after the multiply, so already multiplied by it.
    pub(crate) add: Color,
}

impl LayerEffect {
    pub(crate) const NONE: Self = Self {
        desaturate: 0.0,
        invert: false,
        multiply: Color::WHITE,
        add: Color::rgb(0.0, 0.0, 0.0),
    };

    /// `colors` as they apply: grey, inverted, added to, then multiplied.
    pub(crate) fn new(colors: PaletteColors) -> Self {
        let item = ItemColors::new(colors, GrayscaleWeights::REC_601);
        let add = item.transform.add_color();
        Self {
            desaturate: item.transform.desaturate_amount(),
            invert: item.transform.is_inverted(),
            multiply: item.color_mod,
            add: Color::rgb(add.r, add.g, add.b),
        }
    }

    /// This, then `darkening` multiplied, then `fade`: what a layer's items are drawn with.
    pub(crate) fn under(self, darkening: Color, fade: LayerColor, grey: GrayscaleWeights) -> LayerColor {
        let fade_multiply = fade.multiply_color();
        let fade_add = fade.add_color();
        let multiply = self.multiply.modulate(darkening).modulate(fade_multiply);
        let add = Color::rgb(
            self.add.r * darkening.r * fade_multiply.r + fade_add.r,
            self.add.g * darkening.g * fade_multiply.g + fade_add.g,
            self.add.b * darkening.b * fade_multiply.b + fade_add.b,
        );
        let mut color = LayerColor::identity().multiply(multiply).add(add);
        if self.desaturate > 0.0 {
            color = color.desaturate(self.desaturate).with_grayscale_weights(grey);
        }
        if self.invert {
            color = color.with_invert();
        }
        color
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colors(colors: PaletteColors) -> ItemColors {
        ItemColors::new(colors, grey_weights().unwrap())
    }

    #[test]
    fn no_effect_draws_plain() {
        let plain = colors(PaletteColors::IDENTITY);
        assert_eq!(plain.color_mod, Color::WHITE);
        assert!(plain.transform.is_identity());
    }

    #[test]
    fn a_multiply_alone_stays_on_the_plain_shader() {
        let darkened = colors(PaletteColors::IDENTITY.multiplied([64, 128, 192]));
        assert_eq!(darkened.color_mod, Color::rgb(0.25, 0.5, 0.75));
        assert!(darkened.transform.is_identity());
    }

    #[test]
    fn what_is_added_goes_in_multiplied_and_grey_and_invert_carry_over() {
        let effect = colors(PaletteColors {
            add: [255, 0, -51],
            multiply: [128, 256, 256],
            color: 64,
            invert: true,
        });
        assert_eq!(effect.color_mod, Color::rgb(0.5, 1.0, 1.0));
        assert_eq!(effect.transform.add_color(), Color::rgb(0.5, 0.0, -0.2));
        assert_eq!(effect.transform.desaturate_amount(), 0.75);
        assert!(effect.transform.is_inverted());
        assert_eq!(effect.transform.grayscale_weights(), grey_weights().unwrap());
    }

    #[test]
    fn a_flat_colour_replaces_the_sprites_own_and_black_draws_plain() {
        let grey = grey_weights().unwrap();
        let red = ItemColors::of(SpriteColors::Flat(SpriteColor::new(255, 0, 0)), grey);
        assert_eq!(red.color_mod, Color::BLACK);
        assert_eq!(red.transform.add_color(), Color::rgb(1.0, 0.0, 0.0));
        let black = ItemColors::of(SpriteColors::Flat(SpriteColor::BLACK), grey);
        assert_eq!(black.color_mod, Color::BLACK);
        assert!(black.transform.is_identity());
        assert_eq!(
            ItemColors::of(PaletteColors::IDENTITY.into(), grey),
            colors(PaletteColors::IDENTITY)
        );
    }

    #[test]
    fn the_grey_is_the_average_of_the_three_channels() {
        let grey = grey_weights().unwrap();
        assert_eq!(grey.red(), GREY_CHANNEL_WEIGHT);
        assert_eq!(grey.green(), GREY_CHANNEL_WEIGHT);
        assert!((grey.blue() - GREY_CHANNEL_WEIGHT).abs() < 1e-6);
    }

    #[test]
    fn no_layer_effect_leaves_the_darkening_and_fade_as_they_were() {
        let fade = LayerColor::tint(Color::rgb(0.5, 0.5, 0.5)).add(Color::rgb(0.25, 0.25, 0.25));
        let darkening = Color::rgb(0.25, 0.5, 0.75);
        let color = LayerEffect::NONE.under(darkening, fade, GrayscaleWeights::REC_601);
        assert_eq!(color.multiply_color(), Color::rgb(0.125, 0.25, 0.375));
        assert_eq!(color.add_color(), Color::rgb(0.25, 0.25, 0.25));
        assert!(!color.is_inverted() && color.desaturate_amount() == 0.0);
    }

    #[test]
    fn a_layer_effect_greys_inverts_and_adds_under_the_fade() {
        let effect = LayerEffect::new(PaletteColors {
            add: [255, 0, 0],
            multiply: [FULL_CHANNEL / 2; 3],
            color: 0,
            invert: true,
        });
        let color = effect.under(Color::WHITE, LayerColor::identity(), GrayscaleWeights::REC_601);
        assert!(color.is_inverted());
        assert_eq!(color.desaturate_amount(), 1.0);
        assert_eq!(color.multiply_color(), Color::rgb(0.5, 0.5, 0.5));
        assert_eq!(color.add_color(), Color::rgb(0.5, 0.0, 0.0));
    }
}
