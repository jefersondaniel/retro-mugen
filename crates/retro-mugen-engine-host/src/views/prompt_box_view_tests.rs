//! The program's prompts in the title's F1 box on the engine's real renderer, without a GPU: what
//! they show, read back from what the engine would draw.

use engine::prelude::*;
use engine::{RenderPrimitive, RenderQuad, Renderer};
use mugen_geometry::Size;

use crate::images::{blend_mode, engine_color, ScreenImages, SharedFonts};
use crate::views::information_box_view::{panel, shapes};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::prompt_box_layout::prompt_box_size;
use crate::views::prompt_box_view::{PromptBoxView, PromptCard, PROMPT_FOREGROUND};
use crate::views::title_footer_view::{BAND_BLENDING, BAND_COLOR};
use crate::views::view_layers::ViewLayers;
use crate::views::{HostPrompt, SoundGesture};

/// Every screen the prompts must fit, from tiny to full HD.
const SCREENS: [Size; 9] = [
    Size::new(160, 120),
    // So short that the scaled box would leave its letters at their least.
    Size::new(320, 60),
    Size::new(320, 240),
    Size::new(400, 300),
    Size::new(640, 480),
    Size::new(1280, 720),
    Size::new(1920, 1080),
    // Narrower than the box scaled by its height.
    Size::new(480, 480),
    // A phone held upright.
    Size::new(480, 854),
];

/// How many quads the panel and frame of a box `size` pixels big are, before its icon and words.
fn box_shapes(size: Size) -> usize {
    1 + shapes(size).len()
}

/// How far past its place a glyph's picture may reach: a letter's side bearing and the smoothing
/// of its edge.
const GLYPH_BLEED: f32 = 2.0;

/// The screen a prompt's margin and least letter height are given for, whose boxes keep the title.
const REFERENCE_SCREEN: Size = Size::new(320, 240);

/// Whether a box this big is too small for an icon: under 120 pixels tall.
fn too_small_for_an_icon(size: Size) -> bool {
    size.height < 120
}

/// Every prompt the program shows.
fn program_cards() -> Vec<(String, PromptCard<'static>)> {
    [
        HostPrompt::Sound(SoundGesture::TapForFullscreen),
        HostPrompt::Sound(SoundGesture::Tap),
        HostPrompt::ControllerRequired,
    ]
    .into_iter()
    .map(|prompt| (format!("{prompt:?}"), prompt.card()))
    .collect()
}

struct Shown {
    renderer: Renderer,
    view: PromptBoxView,
}

impl Shown {
    fn on(card: PromptCard, screen: Size) -> Self {
        let mut renderer: Renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        renderer
            .set_logical_viewport(ViewportConfig {
                size: uvec2(screen.width, screen.height),
                projection: Projection::Letterbox,
            })
            .unwrap();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default()).unwrap();
        let mut view_layers = ViewLayers::new();
        view_layers.set_visible(&mut renderer, true).unwrap();
        let view = PromptBoxView::create(
            &mut renderer,
            &mut images,
            &mut view_layers,
            &mut LayerPriorities::default(),
            card,
            screen,
        )
        .unwrap();
        Self { renderer, view }
    }

    fn quads(&mut self, shown: bool) -> Vec<RenderQuad> {
        self.view.update(&mut self.renderer, shown).unwrap();
        let mut primitives = Vec::new();
        self.renderer.render_primitives_into(&mut primitives);
        primitives
            .into_iter()
            .filter_map(|primitive| match primitive {
                RenderPrimitive::Quad(quad) => Some(quad),
                RenderPrimitive::Mesh(_) => None,
            })
            .collect()
    }
}

/// A corner of a span of the box, from its top-left corner.
fn span_corner(corner: mugen_geometry::IVec2) -> Vec2 {
    Vec2::new(corner.x as f32, corner.y as f32)
}

/// A quad's top-left corner and size.
fn bounds(quad: &RenderQuad) -> (Vec2, Vec2) {
    let lowest = quad.positions.iter().copied().fold(Vec2::MAX, Vec2::min);
    let highest = quad.positions.iter().copied().fold(Vec2::MIN, Vec2::max);
    (lowest, highest - lowest)
}

fn non_blank(text: &str) -> usize {
    text.chars().filter(|character| !character.is_whitespace()).count()
}

/// The highest top and lowest bottom of `glyphs`.
fn rows(glyphs: &[(Vec2, Vec2)]) -> (f32, f32) {
    let top = glyphs.iter().map(|(corner, _)| corner.y).fold(f32::MAX, f32::min);
    let bottom = glyphs
        .iter()
        .map(|(corner, size)| corner.y + size.y)
        .fold(f32::MIN, f32::max);
    (top, bottom)
}

/// A prompt's quads, its box in the middle of the screen: the panel and the
/// frame, the icon when there is one, and the glyphs of its title, its text and its closing line,
/// in the order they are drawn.
struct PromptQuads {
    /// The box's top-left corner on the screen, and its size.
    corner: Vec2,
    size: Size,
    shapes: Vec<RenderQuad>,
    icon: Option<RenderQuad>,
    title: Vec<(Vec2, Vec2)>,
    text: Vec<(Vec2, Vec2)>,
    closing: Vec<(Vec2, Vec2)>,
}

impl PromptQuads {
    fn of(card: PromptCard, screen: Size) -> Self {
        let size = prompt_box_size(screen);
        let corner = Vec2::new(
            ((screen.width as i32 - size.width as i32) / 2) as f32,
            ((screen.height as i32 - size.height as i32) / 2) as f32,
        );
        let mut shown = Shown::on(card, screen);
        assert!(shown.quads(false).is_empty(), "nothing until it shows");
        let quads = shown.quads(true);
        let with_icon = !too_small_for_an_icon(size);
        let words = card.words;
        let box_shapes = box_shapes(size);
        let before_glyphs = box_shapes + usize::from(with_icon);
        // Only a box too short for the title, the text and the closing line at the least size
        // leaves the title out.
        let every_letter = non_blank(words.title) + non_blank(words.text) + non_blank(words.closing);
        let title_shown = quads.len() == before_glyphs + every_letter;
        assert!(
            title_shown || screen != REFERENCE_SCREEN,
            "the title left out on {screen:?}"
        );
        let title = if title_shown { words.title } else { "" };
        let counts = [non_blank(title), non_blank(words.text), non_blank(words.closing)];
        assert_eq!(
            quads.len(),
            before_glyphs + counts.iter().sum::<usize>(),
            "the box, the icon where there is room, and every letter on {screen:?}"
        );
        let glyphs: Vec<(Vec2, Vec2)> = quads[before_glyphs..].iter().map(bounds).collect();
        let (title, rest) = glyphs.split_at(counts[0]);
        let (text, closing) = rest.split_at(counts[1]);
        Self {
            corner,
            size,
            shapes: quads[..box_shapes].to_vec(),
            icon: with_icon.then(|| quads[box_shapes].clone()),
            title: title.to_vec(),
            text: text.to_vec(),
            closing: closing.to_vec(),
        }
    }

    fn glyphs(&self) -> impl Iterator<Item = &(Vec2, Vec2)> {
        self.title.iter().chain(&self.text).chain(&self.closing)
    }
}

#[test]
fn the_prompt_is_in_the_f1_boxs_frame_on_its_panel_with_a_white_icon() {
    let screen = Size::new(1280, 720);
    let (_, card) = &program_cards()[0];
    let quads = PromptQuads::of(*card, screen);
    // The title's box scaled by 720 / 480 is 900 by 600, from 190 across and 60 down.
    assert_eq!(
        (quads.corner, quads.size),
        (Vec2::new(190.0, 60.0), Size::new(900, 600))
    );
    let inside = panel(quads.size);
    let panel = &quads.shapes[0];
    assert_eq!(
        bounds(panel),
        (quads.corner + span_corner(inside.top_left), inside.size()),
        "the title's box's panel"
    );
    assert_eq!(panel.color_mod, engine_color(BAND_COLOR), "the title's band's navy");
    assert_eq!(
        panel.state.blend,
        blend_mode(BAND_BLENDING),
        "added to the scene as the title's box's panel is"
    );
    // The frame is the title's box's, shape by shape.
    for (quad, (span, color)) in quads.shapes[1..].iter().zip(shapes(quads.size)) {
        let corner = Vec2::new(span.top_left.x as f32, span.top_left.y as f32);
        assert_eq!(bounds(quad), (quads.corner + corner, span.size()));
        assert_eq!(quad.color_mod, engine_color(color));
    }
    assert_eq!(
        quads.icon.unwrap().color_mod,
        engine_color(PROMPT_FOREGROUND),
        "the icon tinted white"
    );
}

#[test]
fn the_prompts_words_fit_its_box_from_tiny_screens_to_full_hd() {
    for screen in SCREENS {
        for (name, card) in program_cards() {
            let context = format!("{name} on {}x{}", screen.width, screen.height);
            let quads = PromptQuads::of(card, screen);
            // The panel, inside the frame.
            let inside = panel(quads.size);
            let near = quads.corner + span_corner(inside.top_left);
            let far = quads.corner + span_corner(inside.bottom_right);
            for (corner, size) in quads.glyphs() {
                let glyph_far = *corner + *size;
                assert!(
                    corner.x >= near.x - GLYPH_BLEED && glyph_far.x <= far.x + GLYPH_BLEED,
                    "a letter outside the panel across, {context}: {corner} {glyph_far}"
                );
                assert!(
                    corner.y >= near.y && glyph_far.y <= far.y,
                    "a letter outside the panel down, {context}: {corner} {glyph_far}"
                );
            }
            if let Some(icon) = &quads.icon {
                let (corner, size) = bounds(icon);
                assert_eq!(size.x, size.y, "a square icon, {context}");
                assert!(
                    corner.cmpge(near).all() && (corner + size).cmple(far).all(),
                    "{context}"
                );
                let icon_far = corner + size;
                let over_the_icon = |(glyph_corner, glyph_size): &&(Vec2, Vec2)| {
                    let glyph_far = *glyph_corner + *glyph_size;
                    glyph_corner.x < icon_far.x
                        && glyph_far.x > corner.x
                        && glyph_corner.y < icon_far.y
                        && glyph_far.y > corner.y
                };
                assert!(
                    !quads.glyphs().any(|glyph| over_the_icon(&glyph)),
                    "a letter over the icon, {context}"
                );
            }
            let (text_top, text_bottom) = rows(&quads.text);
            let (closing_top, _) = rows(&quads.closing);
            if !quads.title.is_empty() {
                let (_, title_bottom) = rows(&quads.title);
                assert!(
                    title_bottom <= text_top,
                    "the title runs into the text, {context}: {title_bottom} > {text_top}"
                );
            }
            assert!(
                text_bottom <= closing_top,
                "the text runs into the closing line, {context}: {text_bottom} > {closing_top}"
            );
        }
    }
}

#[test]
fn the_icon_is_left_of_the_words_in_the_middle_of_the_box() {
    let (_, card) = &program_cards()[2];
    let quads = PromptQuads::of(*card, Size::new(1280, 720));
    let (corner, size) = bounds(quads.icon.as_ref().unwrap());
    let icon_right = corner.x + size.x;
    assert!(quads.glyphs().all(|(glyph, _)| glyph.x >= icon_right));
    let box_middle = quads.corner.y + quads.size.height as f32 / 2.0;
    assert!((corner.y + size.y / 2.0 - box_middle).abs() <= 1.0);
    let (_, closing_bottom) = rows(&quads.closing);
    let box_bottom = quads.corner.y + quads.size.height as f32;
    assert!(
        box_bottom - closing_bottom < 40.0,
        "the closing line at the bottom of the box, where F1's is: {closing_bottom}"
    );
}
