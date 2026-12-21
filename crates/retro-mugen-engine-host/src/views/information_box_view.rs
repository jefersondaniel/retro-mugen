//! [`InformationBoxView`]: the box F1 opens over the title, drawn in the screen's own pixels:
//! the motif's `[Infobox Text]`, or what powers the game when it has none, and how to close it.
//!
//! Follows Ikemen-GO's model: a see-through overlay over the title, and the box's text over it.
//! The overlay is the box's panel, the footer band's navy added over the title, which keeps a
//! little over a third of its light, so the title shows behind it as it does behind Ikemen-GO's
//! half see-through black overlay; one light frame goes round it. The text is one block, its
//! lines as written, wrapped at words to fit, never drawn outside the panel nor over the closing
//! line. The closing line, at the bottom, says how to close the box in the footer's words, the
//! footer hiding its own hint meanwhile. Our own design for the panel, the frame and the closing
//! line, which the program's prompts share (`prompt_box_view.rs`).
//!
//! The box covers the screen, as Ikemen-GO's does. Everything is made once, hidden, on two layers
//! of its own: one for the panel, the frame and the closing line, and one over it for the text,
//! clipped to its room.

use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_fonts::{Font as MugenFont, FontSelection, TextAlignment, TextWrap};
use mugen_geometry::{IVec2, Size};
use mugen_screens::TitleScreenDefinition;
use mugen_sprites::{Blending, Color as SpriteColor};

use crate::images::{blend_mode, engine_color, ScreenImages};
use crate::views::draw_layer::DrawLayer;
use crate::views::information_text_font::information_text_font;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::text::{font_named, LineWrap, MotifFonts, TextLine, OUTPUT_PIXEL_SHIFT, WHOLE_OUTPUT_PIXELS};
use crate::views::title_footer_view::{BAND_BLENDING, BAND_COLOR, CLOSE_HINT, ENGINE_NAME, ENGINE_VERSION};
use crate::views::view_layers::ViewLayers;

/// The least room between the box's edges and its texts, across, in the box's pixels. Prompt
/// boxes keep the same margin, grown with the screen (`prompt_box_layout.rs`).
pub(crate) const TEXT_LEFT: i32 = 6;

/// The panel's colour and how it blends with the title under it: the footer band's.
const PANEL_COLOR: SpriteColor = BAND_COLOR;
const PANEL_BLENDING: Blending = BAND_BLENDING;
/// The frame's colour, drawn over what is under it: a light grey, as the options dialog's
/// outline.
const FRAME_COLOR: SpriteColor = SpriteColor::new(0xC0, 0xC0, 0xC0);
const FRAME_BLENDING: Blending = Blending::None;
/// The frame is a pixel thick for every this many rows of the box's height, a pixel at least:
/// one on a 240-line screen, three on a 720-line one.
const BOX_ROWS_PER_FRAME_PIXEL: u32 = 240;
/// The box's text is written as large as whole pixels allow while the screen still holds this
/// many of its font's lines, a font pixel to an output pixel at least: 24 lines, as a 240-line
/// screen holds of a font with 10-pixel lines. Our own rule, so the box reads the same at every
/// resolution whatever its font.
const LINES_PER_SCREEN: f32 = 24.0;
/// The text keeps this share of its lines' height above the closing line: half a line, as the
/// prompts keep their text from theirs (`prompt_box_layout.rs`).
const CLOSING_ROOM_DIVISOR: i32 = 2;

/// How far the line telling how to close the box ends above the box's bottom edge, for a font
/// whose lines are `line_height` pixels apart: the room left under its line, one line, as the
/// text keeps one line from the frame on every side. Our own rule. Prompt boxes keep their
/// closing line as far up (`prompt_box_layout.rs`).
pub(crate) fn closing_gap_below(line_height: i32) -> i32 {
    line_height.max(0)
}

/// A rectangle of the box, from its top-left corner to its bottom-right one, both counted, in
/// the box's pixels.
#[derive(Clone, Copy)]
pub(crate) struct Span {
    pub(crate) top_left: IVec2,
    pub(crate) bottom_right: IVec2,
}

impl Span {
    pub(crate) const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            top_left: IVec2::new(left, top),
            bottom_right: IVec2::new(right, bottom),
        }
    }

    pub(crate) fn size(self) -> Vec2 {
        let size = self.bottom_right - self.top_left + IVec2::ONE;
        Vec2::new(size.x as f32, size.y as f32)
    }
}

/// How thick the frame of a box `size` pixels big is: see [`BOX_ROWS_PER_FRAME_PIXEL`]. None in
/// a box too small to keep a pixel of panel inside it.
fn frame_thickness(size: Size) -> i32 {
    let thickness = (size.height / BOX_ROWS_PER_FRAME_PIXEL).max(1) as i32;
    let fits = |side: u32| side as i32 > 2 * thickness;
    if fits(size.width) && fits(size.height) {
        thickness
    } else {
        0
    }
}

/// The panel of a box `size` pixels big, inside its frame: where its texts may go. Prompt boxes
/// draw the same panel (`prompt_box_view.rs`).
pub(crate) fn panel(size: Size) -> Span {
    let thickness = frame_thickness(size);
    let (right, bottom) = (size.width.max(1) as i32 - 1, size.height.max(1) as i32 - 1);
    Span::new(thickness, thickness, right - thickness, bottom - thickness)
}

/// The box's frame, the shapes drawn after its panel, in the order they are drawn, each with its
/// colour: one ring round the panel, its top and bottom across the whole box and its sides
/// between them. Prompt boxes draw the same frame (`prompt_box_view.rs`).
pub(crate) fn shapes(size: Size) -> Vec<(Span, SpriteColor)> {
    let thickness = frame_thickness(size);
    if thickness == 0 {
        return Vec::new();
    }
    let (right, bottom) = (size.width as i32 - 1, size.height as i32 - 1);
    [
        Span::new(0, 0, right, thickness - 1),
        Span::new(0, bottom - thickness + 1, right, bottom),
        Span::new(0, thickness, thickness - 1, bottom - thickness),
        Span::new(right - thickness + 1, thickness, right, bottom - thickness),
    ]
    .into_iter()
    .map(|span| (span, FRAME_COLOR))
    .collect()
}

/// What the box's text block says: the motif's `[Infobox Text]` as written, its first and last
/// blank lines left out, as Ikemen-GO trims its box's text; without the section, what powers the
/// game, as Ikemen-GO's own text names its engine and version.
fn information_text(title: &TitleScreenDefinition) -> String {
    match &title.information_box.text {
        Some(text) => text.trim().to_string(),
        None => format!("{ENGINE_NAME} {ENGINE_VERSION}"),
    }
}

/// How the box's texts are written: how many output pixels to a font pixel, and the room their
/// lines take, in output pixels, for letters of a font `letter_height` font pixels tall with
/// lines `line_height` apart, on a screen `screen_height` pixels tall. See
/// [`LINES_PER_SCREEN`].
#[derive(Clone, Copy, PartialEq, Debug)]
struct TextMeasures {
    scale: f32,
    /// One line's room, which is also the margin the texts keep from the frame.
    line: i32,
    /// How tall the letters are.
    letters: i32,
}

impl TextMeasures {
    fn new(letter_height: u32, line_height: f32, screen_height: u32) -> Self {
        let line_height = line_height.max(1.0);
        let scale = (screen_height as f32 / (line_height * LINES_PER_SCREEN))
            .round()
            .max(1.0);
        Self {
            scale,
            line: (line_height * scale).round().max(TEXT_LEFT as f32) as i32,
            letters: (letter_height as f32 * scale).round() as i32,
        }
    }
}

/// What the box is made from.
pub(crate) struct InformationBoxSource<'a> {
    pub(crate) title: &'a TitleScreenDefinition,
    pub(crate) motif_fonts: &'a MotifFonts,
    /// `font/f-6x9.def`, when the content has it.
    pub(crate) medium: Option<&'a Arc<MugenFont>>,
    pub(crate) screen: Size,
}

pub(crate) struct InformationBoxView {
    /// The panel and the frame's shapes.
    sprites: Vec<ItemId>,
    texts: Vec<TextLine>,
    shown: bool,
}

impl InformationBoxView {
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        source: InformationBoxSource,
    ) -> anyhow::Result<Self> {
        let size = source.screen;
        let inside = panel(size);
        let (fonts, selection) = information_text_font(source.title, source.motif_fonts, source.medium);
        let font = font_named(&fonts, selection);
        let measures = TextMeasures::new(
            font.map_or(0, |font| font.height()),
            font.map_or(0.0, |font| font.line_height()),
            source.screen.height,
        );
        // The panel, the frame and the closing line, clipped to the box.
        let layer = view_layers.create_layer(renderer, priorities)?;
        renderer.set_layer_clip(layer, clip(0, 0, size.width as i32, size.height as i32)?)?;
        let mut box_layer = DrawLayer::from_layer(layer);
        let white = images.white(renderer)?;
        let mut sprites = Vec::new();
        let panel_shape = (inside, PANEL_COLOR, PANEL_BLENDING);
        let frame = shapes(size)
            .into_iter()
            .map(|(span, color)| (span, color, FRAME_BLENDING));
        for (span, color, blending) in std::iter::once(panel_shape).chain(frame) {
            sprites.push(
                renderer.create_sprite(
                    white.sprite(),
                    box_layer
                        .next_sprite()
                        .blend(blend_mode(blending))
                        .color_mod(engine_color(color))
                        .position(Vec2::new(span.top_left.x as f32, span.top_left.y as f32))
                        .scale(span.size())
                        .visible(false),
                )?,
            );
        }
        // The closing line, centred on the box, its line ending its gap above the bottom edge.
        let closing_baseline = size.height as i32 - closing_gap_below(measures.line);
        let closing = written(
            renderer,
            images,
            &mut box_layer,
            &fonts,
            FontSelection {
                alignment: TextAlignment::Center,
                ..selection
            },
            Vec2::new(size.width as f32 / 2.0, closing_baseline as f32),
            measures.scale,
            None,
            CLOSE_HINT,
        )?;
        // The text block, over the panel, a line in from the frame, wrapped between its margins and
        // clipped to the panel down to half a line above the closing line.
        let text_left = inside.top_left.x + measures.line;
        let text_right = inside.bottom_right.x + 1 - measures.line;
        let text_top = inside.top_left.y + measures.line;
        let text_bottom = closing_baseline - measures.letters - measures.line / CLOSING_ROOM_DIVISOR;
        let text_layer = view_layers.create_layer(renderer, priorities)?;
        renderer.set_layer_clip(
            text_layer,
            clip(
                inside.top_left.x,
                inside.top_left.y,
                inside.bottom_right.x + 1,
                text_bottom.min(inside.bottom_right.y + 1),
            )?,
        )?;
        let anchor = match selection.alignment {
            TextAlignment::Left => text_left as f32,
            TextAlignment::Center => size.width as f32 / 2.0,
            TextAlignment::Right => text_right as f32,
        };
        let text = written(
            renderer,
            images,
            &mut DrawLayer::from_layer(text_layer),
            &fonts,
            selection,
            Vec2::new(anchor, (text_top + measures.letters) as f32),
            measures.scale,
            Some(LineWrap {
                wrap: TextWrap::Words,
                left: text_left as f32,
                right: text_right as f32,
                units_per_output_pixel: WHOLE_OUTPUT_PIXELS,
            }),
            &information_text(source.title),
        )?;
        Ok(Self {
            sprites,
            texts: vec![text, closing],
            shown: false,
        })
    }

    /// Shows the box, or hides it.
    pub(crate) fn update(&mut self, renderer: &mut Renderer, shown: bool) -> anyhow::Result<()> {
        if shown == self.shown {
            return Ok(());
        }
        self.shown = shown;
        for &sprite in &self.sprites {
            renderer.update_sprite(sprite, SpriteMutation::new().visible(shown))?;
        }
        for text in &mut self.texts {
            text.set_visible(renderer, shown)?;
        }
        Ok(())
    }
}

/// A layer clip from `left`, `top` to `right`, `bottom`, in the layer's own pixels: nothing when
/// they leave no room.
fn clip(left: i32, top: i32, right: i32, bottom: i32) -> anyhow::Result<LayerClip> {
    let width = (right - left).max(0) as f32;
    let height = (bottom - top).max(0) as f32;
    LayerClip::layer_xywh(left as f32, top as f32, width, height)
}

/// `text` written on `layer` as `selection` says from `position`, where its first line's bottom
/// row is, `scale` output pixels to a font pixel, wrapped as `wrap` says, hidden.
#[allow(clippy::too_many_arguments)]
fn written(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    layer: &mut DrawLayer,
    fonts: &MotifFonts,
    selection: FontSelection,
    position: Vec2,
    scale: f32,
    wrap: Option<LineWrap>,
    text: &str,
) -> anyhow::Result<TextLine> {
    let mut line = TextLine::new(selection, position, Vec2::splat(scale), OUTPUT_PIXEL_SHIFT).wrapped(wrap);
    line.set_visible(renderer, false)?;
    line.set_text(renderer, images, layer, fonts, text)?;
    Ok(line)
}
