//! [`PromptBoxView`]: a message of the program's in a box of the title's F1 box's look, its panel
//! and its frame, laid out as a card (`prompt_box_layout.rs`): a big icon beside the words, large
//! enough to read on a phone. The program's messages are not the content's: they are written in
//! the bundled font, which has every letter they need, whatever the motif's fonts.
//!
//! Everything is made once, hidden, in the box's own coordinates, on a layer of its own that puts
//! the box in the middle of the screen.

use anyhow::Context;
use engine::prelude::*;
use engine::Renderer;
use mugen_fonts::{wrap_text_into, Font as MugenFont, FontSelection, PrefixLineMeasure, TextWrap, Tint};
use mugen_geometry::Size;
use mugen_sprites::{Blending, Color as SpriteColor};

use crate::images::{blend_mode, engine_color, Illustration, ScreenImages};
use crate::views::built_in_text::built_in_font;
use crate::views::draw_layer::DrawLayer;
use crate::views::information_box_view::{panel, shapes, Span};
use crate::views::information_text_font::program_text_font;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::prompt_box_layout::{
    lay_out_prompt, prompt_box_size, PromptMeasure, PromptMetrics, PromptWords, Square, WordsPlace,
};
use crate::views::text::{LineWrap, TextLine, WholeUnitLineMeasure, OUTPUT_PIXEL_SHIFT, WHOLE_OUTPUT_PIXELS};
use crate::views::title_footer_view::{BAND_BLENDING, BAND_COLOR};
use crate::views::view_layers::ViewLayers;

/// The panel inside the frame: the title's box's, its band's navy added to the scene.
pub(crate) const PROMPT_PANEL_COLOR: SpriteColor = BAND_COLOR;
/// The one colour of the icon and every word. The illustrations are icons in one colour, which
/// the panel tints with its words' (`illustrations/README.md`), so the two always match.
pub(crate) const PROMPT_FOREGROUND: SpriteColor = SpriteColor::new(0xFF, 0xFF, 0xFF);

/// A message of the program's: its words, and the icon beside them.
#[derive(Clone, Copy)]
pub(crate) struct PromptCard<'a> {
    pub(crate) words: PromptWords<'a>,
    pub(crate) illustration: Illustration,
}

pub(crate) struct PromptBoxView {
    /// The panel, the frame's shapes, then the icon when the box has room for one.
    sprites: Vec<ItemId>,
    /// The title, when the box has room for it, the text and the closing line.
    texts: Vec<TextLine>,
    shown: bool,
}

impl PromptBoxView {
    /// The prompt saying `card`, in a box made for a screen `screen` pixels big, hidden.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        card: PromptCard,
        screen: Size,
    ) -> anyhow::Result<Self> {
        let size = prompt_box_size(screen);
        let layout = {
            let measuring = built_in_font(size.height.max(1));
            let MugenFont::TrueType(truetype) = measuring.as_ref() else {
                unreachable!("the bundled font is a TrueType font");
            };
            let words = card.words;
            let font = images
                .fonts()
                .truetype_writing(renderer, &measuring, truetype, words.title)?
                .context("the bundled font, to measure a prompt's words")?;
            let metrics = PromptMetrics::for_screen_height(screen.height);
            let mut measure = BundledFontMeasure {
                renderer,
                font,
                wrapped: String::new(),
            };
            lay_out_prompt(metrics, size, words, &mut measure)
        };
        let layer = view_layers.create_layer(renderer, priorities)?;
        renderer.set_layer_transform(layer, Transform2D::translation(centred(size, screen)))?;
        // Everything is clipped to the box, its last row and column included.
        renderer.set_layer_clip(
            layer,
            LayerClip::layer_xywh(0.0, 0.0, (size.width + 1) as f32, (size.height + 1) as f32)?,
        )?;
        let mut draw_layer = DrawLayer::from_layer(layer);
        let white = images.white(renderer)?;
        let mut sprites = Vec::new();
        // The title's box's panel and frame, each blended as the title's box blends it.
        let panel_shape = (panel(size), PROMPT_PANEL_COLOR, BAND_BLENDING);
        let frame = shapes(size)
            .into_iter()
            .map(|(span, color)| (span, color, Blending::None));
        for (span, color, blending) in std::iter::once(panel_shape).chain(frame) {
            let rectangle = renderer.create_sprite(
                white.sprite(),
                draw_layer
                    .next_sprite()
                    .blend(blend_mode(blending))
                    .color_mod(engine_color(color))
                    .position(corner(span))
                    .scale(span.size())
                    .visible(false),
            )?;
            sprites.push(rectangle);
        }
        if let Some(square) = layout.icon {
            sprites.push(icon(renderer, images, &mut draw_layer, card.illustration, square)?);
        }
        let texts = [
            layout.title.map(|place| (place, card.words.title)),
            Some((layout.text, card.words.text)),
            Some((layout.closing, card.words.closing)),
        ]
        .into_iter()
        .flatten()
        .map(|(place, words)| written(renderer, images, &mut draw_layer, place, words))
        .collect::<anyhow::Result<Vec<_>>>()?;
        Ok(Self {
            sprites,
            texts,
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

/// A prompt's words measured in the bundled font `font` as the renderer draws it.
struct BundledFontMeasure<'a> {
    renderer: &'a Renderer,
    font: Font,
    /// What a text is wrapped into, kept from one text to the next.
    wrapped: String,
}

impl PromptMeasure for BundledFontMeasure<'_> {
    /// How many lines `text` takes, `height` pixels tall, wrapped at words in `room` pixels, as a
    /// [`TextLine`] that wraps at words breaks it.
    fn line_count(&mut self, text: &str, height: u32, room: u32) -> usize {
        let (renderer, font) = (self.renderer, self.font);
        let mut measure = |line: &str| {
            renderer
                .measure_text(font, height.max(1), line)
                .ok()
                .flatten()
                .map_or(0.0, |size| size.x)
        };
        // Each line's width rounded to whole output pixels, as the line's text is wrapped.
        let mut whole_pixels = WholeUnitLineMeasure {
            measure: PrefixLineMeasure::new(&mut measure),
            units_per_font_pixel: WHOLE_OUTPUT_PIXELS,
        };
        wrap_text_into(text, room as f32, TextWrap::Words, &mut whole_pixels, &mut self.wrapped);
        self.wrapped.split('\n').count()
    }

    /// The font's descent at `height`, rounded up to whole pixels: a line is written with its
    /// baseline its letters' height below its top, so its lowest letters reach that far below.
    fn depth_below(&mut self, height: u32) -> i32 {
        self.renderer
            .font_metrics(self.font, height.max(1))
            .ok()
            .flatten()
            .map_or(0, |metrics| (-metrics.descent).ceil().max(0.0) as i32)
    }
}

/// The top-left corner of a box `size` pixels big in the middle of a screen `screen` pixels big, in
/// whole pixels.
fn centred(size: Size, screen: Size) -> Vec2 {
    let before = |screen_side: u32, box_side: u32| ((screen_side as i32 - box_side as i32) / 2) as f32;
    Vec2::new(before(screen.width, size.width), before(screen.height, size.height))
}

/// Where `span` starts.
fn corner(span: Span) -> Vec2 {
    Vec2::new(span.top_left.x as f32, span.top_left.y as f32)
}

/// `illustration` drawn over `square`, tinted the words' colour and blended by its alpha, hidden.
fn icon(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    layer: &mut DrawLayer,
    illustration: Illustration,
    square: Square,
) -> anyhow::Result<ItemId> {
    let picture = images.illustration(renderer, illustration, square.side)?;
    renderer.create_sprite(
        picture.source.sprite(),
        layer
            .next_sprite()
            .blend(blend_mode(Blending::None))
            .color_mod(engine_color(PROMPT_FOREGROUND))
            .position(Vec2::new(square.top_left.x as f32, square.top_left.y as f32))
            .scale(Vec2::splat(square.side as f32) / picture.size)
            .visible(false),
    )
}

/// `words` written where `place` says, wrapped at words, in the words' colour, hidden.
fn written(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    layer: &mut DrawLayer,
    place: WordsPlace,
    words: &str,
) -> anyhow::Result<TextLine> {
    let (fonts, selection) = program_text_font(place.height);
    let selection = FontSelection {
        tint: Tint {
            red: PROMPT_FOREGROUND.red.into(),
            green: PROMPT_FOREGROUND.green.into(),
            blue: PROMPT_FOREGROUND.blue.into(),
        },
        ..selection
    };
    // A line is written with its bottom row the font's height below where it is placed.
    let position = Vec2::new(place.top_left.x as f32, (place.top_left.y + place.height as i32) as f32);
    let mut line = TextLine::new(selection, position, Vec2::ONE, OUTPUT_PIXEL_SHIFT).wrapped(Some(LineWrap {
        wrap: TextWrap::Words,
        left: position.x,
        right: place.right as f32,
        units_per_output_pixel: WHOLE_OUTPUT_PIXELS,
    }));
    line.set_visible(renderer, false)?;
    line.set_text(renderer, images, layer, &fonts, words)?;
    Ok(line)
}
