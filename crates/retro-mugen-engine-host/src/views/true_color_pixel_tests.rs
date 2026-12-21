//! True-colour glyphs, pixel by pixel: what the engine would draw for a motif element's text,
//! against what is expected of the same glyph sprite, at fractional positions and scales, flipped
//! either way and cut by a window.
//!
//! The engine's side rasterizes the quads the real renderer extracts as a GPU does: a pixel is
//! drawn when its centre is inside the quad, and samples the glyph's page linearly at the matching
//! texel coordinate, clamped at the page's edge, the page's own way (premultiplied or not). The
//! expected side is worked out apart from the page, from the glyph sprite alone: each colour
//! multiplied by its alpha as Ikemen-GO converts straight colours, the sprite drawn from the pen
//! less its axis, scaled and mirrored about that corner as Ikemen-GO mirrors a glyph, and sampled
//! linearly, clamped at its own edge. Both are compared before blending, so what is left to differ
//! is the page: which pixels it keeps, the ring around them, the mirroring, and how it is sampled.

use std::sync::Arc;

use engine::prelude::*;
use engine::{RenderClipRect, RenderQuad, RenderTexture};
use mugen_geometry::IVec2;
use mugen_sprites::{SpriteFile, SpriteId};

use crate::views::tests::{
    sprite_file_of_every_kind, sprite_file_with_true_color, WrittenOpaqueSprite, WrittenTrueColorSprite,
};
use crate::views::true_color_glyph_tests::drawn_at;

/// Red, green, blue and alpha, each from 0 to 1, colours multiplied by alpha.
type Premultiplied = [f32; 4];

/// The font's line height, from its `Size` (`true_color_glyph_tests`).
const LINE_HEIGHT: f32 = 12.0;
/// The glyph: 6 by 5, its axis 1 right of its left edge and 4 below its top.
const GLYPH_WIDTH: u16 = 6;
const GLYPH_HEIGHT: u16 = 5;
const GLYPH_AXIS: IVec2 = IVec2::new(1, 4);
/// Alpha levels the glyph's inner pixels cycle through.
const ALPHAS: [u8; 6] = [255, 192, 128, 64, 0, 200];
/// What [`compare`] looks at: output pixels around the text, wider than any glyph drawn here
/// whichever way it faces.
const AREA_LOW: IVec2 = IVec2::new(80, 40);
const AREA_HIGH: IVec2 = IVec2::new(130, 120);
/// How far the window cutting a glyph reaches from the glyph's middle, in output pixels: less
/// than half the smallest glyph drawn either way.
const WINDOW_REACH: i32 = 2;
/// How far apart the two sides may be, per channel: float rounding, far below a level.
const TOLERANCE: f32 = 1e-4;

/// The glyph's straight pixels: colours that change at every pixel; a fully transparent first
/// column inside the sprite, which the page must keep as the pixel sampled half of; an opaque
/// last column on the sprite's edge, which sampling clamps to; and partial alpha between.
fn glyph_pixel(column: usize, row: usize) -> [u8; 4] {
    let red = (column * 53 + row * 17) % 256;
    let green = (255 + row * 41 - column * 29) % 256;
    let blue = (column * 97 + row * 7 + 60) % 256;
    let alpha = match column {
        0 => 0,
        last if last == GLYPH_WIDTH as usize - 1 => u8::MAX,
        _ => ALPHAS[(column + row) % ALPHAS.len()],
    };
    [red as u8, green as u8, blue as u8, alpha]
}

fn glyph_size() -> IVec2 {
    IVec2::new(GLYPH_WIDTH.into(), GLYPH_HEIGHT.into())
}

fn glyph_sprite() -> WrittenTrueColorSprite {
    let rgba = (0..GLYPH_HEIGHT as usize)
        .flat_map(|row| (0..GLYPH_WIDTH as usize).flat_map(move |column| glyph_pixel(column, row)))
        .collect();
    WrittenTrueColorSprite {
        id: SpriteId::new(0, 'A' as i32),
        width: GLYPH_WIDTH,
        height: GLYPH_HEIGHT,
        axis: GLYPH_AXIS,
        rgba,
    }
}

/// What spreads an 8-bit level over 16 bits, 255 to 65535, and how far a 16-bit level is shifted
/// back to 8 bits.
const SIXTEEN_BIT_SPREAD: u32 = 0x101;
const BACK_TO_EIGHT_BITS: u32 = 8;

/// A true-colour sprite's pixel as it shows: each colour multiplied by its alpha as Ikemen-GO
/// converts straight colours, the colour spread over 16 bits, times alpha out of 255 rounded
/// down, then its low byte dropped.
fn expected_texel([red, green, blue, alpha]: [u8; 4]) -> Premultiplied {
    let level = |value: u32| value as f32 / 255.0;
    let multiplied =
        |channel: u8| level((u32::from(channel) * SIXTEEN_BIT_SPREAD * u32::from(alpha) / 255) >> BACK_TO_EIGHT_BITS);
    [
        multiplied(red),
        multiplied(green),
        multiplied(blue),
        level(alpha.into()),
    ]
}

/// A linear sample at `at`, in texels from the top-left corner, of `size` texels read by `texel`,
/// clamped at their edge, as a GPU samples a texture.
fn linear_sample(texel: impl Fn(IVec2) -> Premultiplied, size: IVec2, at: Vec2) -> Premultiplied {
    let from_centres = at - Vec2::splat(0.5);
    let low = from_centres.floor();
    let weight = from_centres - low;
    let corner = low.as_ivec2();
    let mut sample = [0.0; 4];
    for (step, share) in [
        (IVec2::new(0, 0), (1.0 - weight.x) * (1.0 - weight.y)),
        (IVec2::new(1, 0), weight.x * (1.0 - weight.y)),
        (IVec2::new(0, 1), (1.0 - weight.x) * weight.y),
        (IVec2::new(1, 1), weight.x * weight.y),
    ] {
        let at = (corner + step).clamp(IVec2::ZERO, size - IVec2::ONE);
        for (channel, value) in sample.iter_mut().zip(texel(at)) {
            *channel += value * share;
        }
    }
    sample
}

fn inside(clip: Option<RenderClipRect>, pixel: IVec2) -> bool {
    clip.is_none_or(|clip| pixel.x >= clip.x && pixel.x < clip.right() && pixel.y >= clip.y && pixel.y < clip.bottom())
}

/// What the engine draws at `pixel` from `quads`, the last over the others.
fn engine_pixel(quads: &[RenderQuad], pixel: IVec2) -> Premultiplied {
    let centre = pixel.as_vec2() + Vec2::splat(0.5);
    let mut drawn = [0.0; 4];
    for quad in quads {
        if !inside(quad.state.clip, pixel) {
            continue;
        }
        let [top_left, top_right, bottom_left, _] = quad.positions;
        let (across_edge, down_edge) = (top_right - top_left, bottom_left - top_left);
        let across = (centre - top_left).dot(across_edge) / across_edge.length_squared();
        let down = (centre - top_left).dot(down_edge) / down_edge.length_squared();
        if !(0.0..1.0).contains(&across) || !(0.0..1.0).contains(&down) {
            continue;
        }
        let RenderTexture::BitmapFontPage { page, alpha, .. } = &quad.texture else {
            panic!("not a true-colour glyph: {:?}", quad.texture);
        };
        let rect = quad.source_rect;
        let on_page =
            Vec2::new(rect.x as f32, rect.y as f32) + Vec2::new(across * rect.width as f32, down * rect.height as f32);
        let texel = |at: IVec2| {
            let start = ((at.y as u32 * page.width + at.x as u32) * 4) as usize;
            let level = |byte: u8| f32::from(byte) / 255.0;
            let [red, green, blue, opacity] = [0, 1, 2, 3].map(|channel| level(page.pixels[start + channel]));
            [red, green, blue, opacity]
        };
        let sample = linear_sample(texel, IVec2::new(page.width as i32, page.height as i32), on_page);
        let source = match alpha {
            AlphaMode::Premultiplied => sample,
            AlphaMode::Straight => {
                let [red, green, blue, opacity] = sample;
                [red * opacity, green * opacity, blue * opacity, opacity]
            }
        };
        let left = 1.0 - source[3];
        drawn = [0, 1, 2, 3].map(|channel| source[channel] + drawn[channel] * left);
    }
    drawn
}

/// How a glyph is drawn: where its element is written, its scale and facing.
#[derive(Clone, Copy, Debug)]
struct Look {
    at: Vec2,
    scale: f32,
    horizontal: bool,
    vertical: bool,
}

impl Look {
    /// The pen the glyph is drawn from and how it is mirrored, -1 on a flipped axis. The glyphs
    /// hang from the line's bottom row, the line's height less one row above it scaled as a whole,
    /// below it when the text is upside down (Ikemen-GO).
    fn pen(self) -> (Vec2, Vec2) {
        let mirror = |flipped: bool| if flipped { -1.0 } else { 1.0 };
        let mirroring = Vec2::new(mirror(self.horizontal), mirror(self.vertical));
        let pen = Vec2::new(self.at.x, self.at.y - (LINE_HEIGHT - 1.0) * self.scale * mirroring.y);
        (pen, mirroring)
    }

    /// The output pixel nearest the middle of the glyph drawn.
    fn glyph_middle(self) -> IVec2 {
        let (pen, mirroring) = self.pen();
        let middle = pen + (glyph_size().as_vec2() / 2.0 * mirroring - GLYPH_AXIS.as_vec2()) * self.scale;
        middle.round().as_ivec2()
    }

    fn keys(self) -> String {
        let facing = |flipped: bool| if flipped { -1 } else { 1 };
        format!(
            "glyphs.scale = {0},{0}\nglyphs.facing = {1}\nglyphs.vfacing = {2}\n",
            self.scale,
            facing(self.horizontal),
            facing(self.vertical)
        )
    }
}

/// What is expected at `pixel` for the glyph written left-aligned with `look`, clipped by `clip`,
/// as Ikemen-GO places a glyph of a flipped text: the pen where the unflipped text has it, but
/// hanging above the line's bottom row when the text is upside down; the sprite drawn from the
/// pen less its axis, each texel `scale` output pixels, and mirrored about that corner; sampled
/// linearly from its colours multiplied by alpha.
fn expected_pixel(look: Look, clip: Option<RenderClipRect>, pixel: IVec2) -> Premultiplied {
    if !inside(clip, pixel) {
        return [0.0; 4];
    }
    let (pen, mirroring) = look.pen();
    let centre = pixel.as_vec2() + Vec2::splat(0.5);
    // A texel `at` is drawn at `pen + (at * mirroring - axis) * scale`.
    let at = ((centre - pen) / look.scale + GLYPH_AXIS.as_vec2()) * mirroring;
    let size = glyph_size();
    if at.x < 0.0 || at.y < 0.0 || at.x >= size.x as f32 || at.y >= size.y as f32 {
        return [0.0; 4];
    }
    linear_sample(
        |texel| expected_texel(glyph_pixel(texel.x as usize, texel.y as usize)),
        size,
        at,
    )
}

/// Every pixel of the area where the two sides differ, and how many pixels either draws.
fn compare(quads: &[RenderQuad], look: Look) -> (Vec<String>, usize) {
    let clip = quads.first().and_then(|quad| quad.state.clip);
    let mut differences = Vec::new();
    let mut drawn = 0;
    for y in AREA_LOW.y..AREA_HIGH.y {
        for x in AREA_LOW.x..AREA_HIGH.x {
            let pixel = IVec2::new(x, y);
            let engine = engine_pixel(quads, pixel);
            let original = expected_pixel(look, clip, pixel);
            if engine[3] > 0.0 || original[3] > 0.0 {
                drawn += 1;
            }
            if engine
                .iter()
                .zip(original)
                .any(|(one, other)| (one - other).abs() > TOLERANCE)
            {
                differences.push(format!("{x},{y}: engine {engine:?}, expected {original:?}"));
            }
        }
    }
    (differences, drawn)
}

fn looks() -> Vec<Look> {
    // Quarter pixels, so that no pixel centre falls on a glyph's edge at these scales.
    let places = [Vec2::new(100.25, 80.25), Vec2::new(100.75, 80.75)];
    let mut looks = Vec::new();
    for at in places {
        for scale in [1.0, 1.5, 2.0] {
            for (horizontal, vertical) in [(false, false), (true, false), (false, true), (true, true)] {
                looks.push(Look {
                    at,
                    scale,
                    horizontal,
                    vertical,
                });
            }
        }
    }
    looks
}

fn sprites() -> Arc<SpriteFile> {
    sprite_file_with_true_color(&[], &[glyph_sprite()])
}

#[test]
fn a_glyph_of_partial_alpha_draws_at_fractional_places_scales_and_facings() {
    let sprites = sprites();
    for look in looks() {
        let quads = drawn_at(&sprites, "1,0,1", "A", look.at, &look.keys());
        assert_eq!(quads.len(), 1, "{look:?}: {quads:?}");
        let (differences, drawn) = compare(&quads, look);
        assert!(drawn > 20, "{look:?}: {drawn} pixels drawn");
        assert!(differences.is_empty(), "{look:?}:\n{}", differences.join("\n"));
    }
}

#[test]
fn a_window_cuts_a_glyph_at_fractional_places_scales_and_facings() {
    let sprites = sprites();
    for look in looks() {
        // Around the middle of the glyph drawn, smaller than it, so it cuts it on every side.
        let low = look.glyph_middle() - IVec2::splat(WINDOW_REACH);
        let high = look.glyph_middle() + IVec2::splat(WINDOW_REACH);
        let window = format!("glyphs.window = {},{},{},{}\n", low.x, low.y, high.x, high.y);
        let keys = format!("{}{window}", look.keys());
        let quads = drawn_at(&sprites, "1,0,1", "A", look.at, &keys);
        assert_eq!(quads.len(), 1, "{look:?}: {quads:?}");
        // The window as an element's window clips (its edges have tests of their own); the
        // expected side is cut by the same rectangle.
        let size = (high - low).as_uvec2();
        assert_eq!(
            quads[0].state.clip,
            Some(RenderClipRect {
                x: low.x,
                y: low.y,
                width: size.x,
                height: size.y
            }),
            "{look:?}"
        );
        let (differences, drawn) = compare(&quads, look);
        assert!(drawn > 0, "{look:?}: nothing drawn");
        assert!(differences.is_empty(), "{look:?}:\n{}", differences.join("\n"));
    }
}

#[test]
fn a_png24_glyph_goes_through_the_renderer_opaque_and_sampled_linearly() {
    // An SFF v2 PNG24 glyph has no alpha: every pixel opaque, so premultiplied it keeps its
    // colours, and it is drawn as a true-colour glyph, without the paletted shift.
    let rgb: Vec<u8> = (0..GLYPH_HEIGHT as usize)
        .flat_map(|row| (0..GLYPH_WIDTH as usize).flat_map(move |column| glyph_pixel(column, row)[..3].to_vec()))
        .collect();
    let sprites = sprite_file_of_every_kind(
        &[],
        &[],
        &[WrittenOpaqueSprite {
            id: SpriteId::new(0, 'A' as i32),
            width: GLYPH_WIDTH,
            height: GLYPH_HEIGHT,
            axis: GLYPH_AXIS,
            rgb: rgb.clone(),
        }],
    );
    let at = Vec2::new(100.25, 80.25);
    let quads = drawn_at(&sprites, "1,0,1", "A", at, "");
    assert_eq!(quads.len(), 1, "{quads:?}");
    let RenderTexture::BitmapFontPage { page, filter, alpha } = &quads[0].texture else {
        panic!("not a true-colour glyph: {:?}", quads[0].texture);
    };
    assert_eq!((*filter, *alpha), (TextureFilter::Linear, AlphaMode::Premultiplied));
    // The whole sprite is drawn, from its corner: the axis at the pen, no paletted shift.
    let pen = Vec2::new(at.x, at.y - LINE_HEIGHT + 1.0);
    assert_eq!(quads[0].positions[0], pen - GLYPH_AXIS.as_vec2());
    let rect = quads[0].source_rect;
    assert_eq!((rect.width, rect.height), (GLYPH_WIDTH.into(), GLYPH_HEIGHT.into()));
    for row in 0..rect.height {
        for column in 0..rect.width {
            let start = (((rect.y + row) * page.width + rect.x + column) * 4) as usize;
            let expected = &rgb[((row * rect.width + column) * 3) as usize..][..3];
            assert_eq!(&page.pixels[start..start + 3], expected, "{column},{row}");
            assert_eq!(page.pixels[start + 3], u8::MAX, "{column},{row}");
        }
    }
}
