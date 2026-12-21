//! [`TitleFooterView`]: the line along the title's bottom, laid out in the motif's coordinates
//! and scaled with the rest of the screen: a dark band, what powers the game on its left, and in
//! its middle a hint saying how to open the information box, hidden while the box shows, which
//! says itself how to close it. Follows Ikemen-GO, whose footer is placed in the motif's
//! `localcoord`, with its hint centred on the middle.
//!
//! Everything is made once; a frame only shows or hides the hint. A fade darkens the line with the
//! rest of the screen.

use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_fonts::{Font as MugenFont, FontSelection, TextAlignment, Tint};
use mugen_geometry::CoordinateSpace;
use mugen_screens::{FooterHint, FooterLook};
use mugen_sprites::{Blending, Color as SpriteColor, FULL_WEIGHT};

use crate::images::{blend_mode, engine_color, ScreenImages};
use crate::views::built_in_text::built_in_font;
use crate::views::draw_layer::DrawLayer;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::text::{screen_pixel_shift, MotifFonts, TextLine};
use crate::views::view_layers::ViewLayers;

/// What powers the game, written where Ikemen-GO writes its own name and version.
pub(crate) const ENGINE_NAME: &str = "retro-mugen";
pub(crate) const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
/// What the hint says while the information box doesn't show: F1 opens it, and so does the
/// host's pause key. Follows Ikemen-GO's hint, without the menu key it also names, which the host
/// has no counterpart of.
const OPEN_HINT: &str = "Press F1 for info";
/// How to close the box, which the box writes itself while it shows (`information_box_view.rs`):
/// F1, as any key, closes it. Our own words: Ikemen-GO's box has none.
pub(crate) const CLOSE_HINT: &str = "Press F1 to continue";
/// The band's colour.
pub(crate) const BAND_COLOR: SpriteColor = SpriteColor::new(0, 0, 64);
/// How much of the background stays under the band, out of [`FULL_WEIGHT`]: a little over a
/// third. Follows Ikemen-GO, whose footer band keeps 100 of 255.
const BAND_KEPT_BACKGROUND: u16 = 100;
/// How the band blends with what is behind it: added whole over the background, darkened.
/// Follows Ikemen-GO.
pub(crate) const BAND_BLENDING: Blending = Blending::Add {
    source_weight: FULL_WEIGHT,
    destination_weight: BAND_KEPT_BACKGROUND,
};
/// The band's rows, in the motif's pixels, from the line's own row: 5 above it to 1 below, both
/// counted, so the band is the motif's last seven rows when the line rests two rows above its
/// bottom. Follows Ikemen-GO, whose footer band is so.
const BAND_ABOVE_ROW: i32 = 5;
const BAND_HEIGHT: f32 = 7.0;
/// The version is written this far from the motif's left, in its pixels for every this many of
/// its width: two pixels of a motif 320 wide, more on a wider one. Follows Ikemen-GO, which writes
/// the engine's name `2 * width / 320` pixels from the left edge, in whole pixels.
const VERSION_LEFT: u32 = 2;
const WIDTH_PER_VERSION_LEFT: u32 = 320;
/// How far left of the motif's middle the hint is centred: not at all. Follows Ikemen-GO,
/// which centres its hint on the middle.
const HINT_LEFT_OF_MIDDLE: f32 = 0.0;
/// The line's texts' tint, as a motif writes one: a light grey, 191 of 255 on each channel.
/// Follows Ikemen-GO, whose footer texts are tinted so.
const TEXT_TINT: u16 = 191;
/// How tall the bundled font writes the line when the content lacks the footer font
/// ([`FOOTER_FONT_PATH`](mugen_screens::FOOTER_FONT_PATH)): as tall as its letters.
const STAND_IN_HEIGHT: u32 = 6;

/// Where the version is written across, in the motif's pixels: see [`VERSION_LEFT`].
fn version_left(motif_width: u32) -> f32 {
    (VERSION_LEFT * motif_width / WIDTH_PER_VERSION_LEFT) as f32
}

/// The motif's middle across, in its pixels, where the hint is centred.
fn hint_middle(motif_width: u32) -> f32 {
    motif_width as f32 / 2.0 - HINT_LEFT_OF_MIDDLE
}

pub(crate) struct TitleFooterView {
    band: ItemId,
    version: TextLine,
    /// How to open the information box, shown while it doesn't.
    open_hint: TextLine,
    /// The motif's coordinates, which the line is laid out in.
    space: CoordinateSpace,
    applied: Option<FooterLook>,
}

impl TitleFooterView {
    /// `small` is the footer font, when the content has it; the bundled font writes the line
    /// otherwise. Laid out in `space`, the motif's.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        small: Option<&Arc<MugenFont>>,
        space: CoordinateSpace,
    ) -> anyhow::Result<Self> {
        let layer = view_layers.create_layer(renderer, priorities)?;
        let mut layer = DrawLayer::from_layer(layer);
        let white = images.white(renderer)?;
        let band = renderer.create_sprite(
            white.sprite(),
            layer
                .next_sprite()
                .blend(blend_mode(BAND_BLENDING))
                .color_mod(engine_color(BAND_COLOR))
                .scale(Vec2::new(space.local.width as f32, BAND_HEIGHT) * space.scale_per_axis())
                .visible(false),
        )?;
        let mut fonts: MotifFonts = Default::default();
        fonts[0] = Some(small.cloned().unwrap_or_else(|| built_in_font(STAND_IN_HEIGHT)));
        let selection = |alignment: TextAlignment| FontSelection {
            font: 0,
            bank: 0,
            alignment,
            tint: Tint::new(TEXT_TINT.into(), TEXT_TINT.into(), TEXT_TINT.into()),
        };
        let mut line = |renderer: &mut Renderer, alignment, left: f32, text: &str| -> anyhow::Result<TextLine> {
            let mut line = TextLine::new(
                selection(alignment),
                space.to_output(Vec2::new(left, 0.0)),
                space.scale_per_axis(),
                screen_pixel_shift(&space),
            );
            line.set_visible(renderer, false)?;
            line.set_text(renderer, images, &mut layer, &fonts, text)?;
            Ok(line)
        };
        let version = line(
            renderer,
            TextAlignment::Left,
            version_left(space.local.width),
            &format!("{ENGINE_NAME} {ENGINE_VERSION}"),
        )?;
        let open_hint = line(
            renderer,
            TextAlignment::Center,
            hint_middle(space.local.width),
            OPEN_HINT,
        )?;
        Ok(Self {
            band,
            version,
            open_hint,
            space,
            applied: None,
        })
    }

    /// Places the band, the version and the hint at the row `look` gives. The hint shows or hides
    /// as `look` says, in its one place on the row.
    pub(crate) fn update(&mut self, renderer: &mut Renderer, look: FooterLook) -> anyhow::Result<()> {
        let before = self.applied.replace(look);
        if before == Some(look) {
            return Ok(());
        }
        let space = self.space;
        let at = |x: f32, row: i32| space.to_output(Vec2::new(x, row as f32));
        renderer.update_sprite(
            self.band,
            SpriteMutation::new()
                .position(at(0.0, look.row - BAND_ABOVE_ROW))
                .visible(true),
        )?;
        self.version
            .move_to(renderer, at(version_left(space.local.width), look.row))?;
        self.open_hint
            .move_to(renderer, at(hint_middle(space.local.width), look.row))?;
        if before.is_none() {
            self.version.set_visible(renderer, true)?;
        }
        self.open_hint.set_visible(renderer, look.hint == FooterHint::Open)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "title_footer_view_tests.rs"]
mod tests;
