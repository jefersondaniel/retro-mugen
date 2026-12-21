//! The title's footer line on the engine's real renderer, without a GPU: laid out in the motif's
//! coordinates, it lands and scales with the screen.

use std::sync::Arc;

use engine::prelude::*;
use engine::{RenderPrimitive, RenderQuad, Renderer};
use mugen_fonts::{Font, FontFile, FontVersion2Definition};
use mugen_geometry::{CoordinateSpace, Size};
use mugen_screens::{FooterHint, FooterLook};
use mugen_sprites::SpriteId;

use super::{TitleFooterView, OPEN_HINT};
use crate::images::{ScreenImages, SharedFonts};
use crate::views::fight_screen_view::combo_allocation_tests::allocations;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::tests::sprite_file_of;
use crate::views::view_layers::ViewLayers;

/// How big the font's only letter, `r`, is: the first letter of the version's line.
const LETTER_SIZE: u16 = 3;

fn font() -> Arc<Font> {
    font_of(&['r'])
}

/// A font whose every letter of `letters` is a square [`LETTER_SIZE`] big.
fn font_of(letters: &[char]) -> Arc<Font> {
    let sprites: Vec<_> = letters
        .iter()
        .map(|&letter| (SpriteId::new(0, letter as i32), LETTER_SIZE))
        .collect();
    let sprites = sprite_file_of(&sprites, |_| 0);
    let definition =
        FontVersion2Definition::from_bytes(b"[FNT v2]\n[Def]\nSize = 3,3\nSpacing = 1,1\nFile = font.sff\n").unwrap();
    Arc::new(Font::Bitmap(FontFile::from_version2(&definition, &sprites).unwrap()))
}

/// A quad's top-left corner and size.
fn bounds(quad: &RenderQuad) -> (Vec2, Vec2) {
    let lowest = quad.positions.iter().copied().fold(Vec2::MAX, Vec2::min);
    let highest = quad.positions.iter().copied().fold(Vec2::MIN, Vec2::max);
    (lowest, highest - lowest)
}

/// The footer of a motif `motif` big, drawn `output_width` wide with `font`.
struct Footer {
    renderer: Renderer,
    /// Kept while the footer shows, as the title view keeps its images.
    _images: ScreenImages,
    view: TitleFooterView,
}

impl Footer {
    fn new(motif: Size, output_width: u32, font: Arc<Font>) -> Self {
        let space = CoordinateSpace::fit_width(motif, output_width);
        let output = space.size();
        let mut renderer: Renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        renderer
            .set_logical_viewport(ViewportConfig {
                size: uvec2(output.x as u32, output.y as u32),
                projection: Projection::Letterbox,
            })
            .unwrap();
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default()).unwrap();
        let mut view_layers = ViewLayers::new();
        view_layers.set_visible(&mut renderer, true).unwrap();
        let view = TitleFooterView::create(
            &mut renderer,
            &mut images,
            &mut view_layers,
            &mut LayerPriorities::default(),
            Some(&font),
            space,
        )
        .unwrap();
        Self {
            renderer,
            _images: images,
            view,
        }
    }

    /// Every quad drawn after showing `look`.
    fn quads(&mut self, look: FooterLook) -> Vec<RenderQuad> {
        self.view.update(&mut self.renderer, look).unwrap();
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

/// The line's row on a motif `motif` big, resting two of its rows above its bottom.
fn resting_row(motif: Size) -> i32 {
    motif.height as i32 - 2
}

/// What the footer of a motif `motif` big draws `output_width` wide, resting on the line's row,
/// two of the motif's rows above its bottom: every quad's bounds.
fn drawn(motif: Size, output_width: u32) -> Vec<(Vec2, Vec2)> {
    let mut footer = Footer::new(motif, output_width, font());
    let look = FooterLook {
        row: resting_row(motif),
        hint: FooterHint::Open,
    };
    footer.quads(look).iter().map(bounds).collect()
}

/// Follows Ikemen-GO: the band is the motif's last seven rows, across its whole width, and the
/// version is written `2 * width / 320` of its pixels in, its letters at the motif's scale, two
/// rows above its bottom: everything scales as the screen does.
#[test]
fn the_line_is_laid_out_in_the_motifs_coordinates_and_scales_with_the_screen() {
    for (motif, output_width) in [
        (Size::new(320, 240), 320),
        (Size::new(320, 240), 960),
        (Size::new(640, 480), 640),
        (Size::new(640, 480), 1280),
    ] {
        let scale = output_width as f32 / motif.width as f32;
        let quads = drawn(motif, output_width);
        let (width, height) = (motif.width as f32, motif.height as f32);
        assert_eq!(
            quads[0],
            (Vec2::new(0.0, (height - 7.0) * scale), Vec2::new(width, 7.0) * scale),
            "the band, {motif:?} at {output_width}"
        );
        let letter = Vec2::splat(f32::from(LETTER_SIZE) * scale);
        let version = quads[1..]
            .iter()
            .filter(|(_, size)| *size == letter)
            .map(|(corner, _)| *corner)
            .fold(Vec2::MAX, Vec2::min);
        // Written with its bottom row two rows above the motif's bottom, its letters hang from
        // there: their tops at (height - 2) + (0 - 3 + 1).
        let left = (2 * motif.width / 320) as f32;
        assert_eq!(
            version,
            Vec2::new(left, height - 4.0) * scale,
            "the version's first letter, {motif:?} at {output_width}"
        );
    }
}

/// Every quad of `with` whose item `without` doesn't draw.
fn only_in(with: &[RenderQuad], without: &[RenderQuad]) -> Vec<(Vec2, Vec2)> {
    with.iter()
        .filter(|quad| without.iter().all(|other| other.item != quad.item))
        .map(bounds)
        .collect()
}

/// Follows Ikemen-GO: one hint, centred on the motif's middle on the line's row, its letters at
/// the motif's scale, as the version's are. It says how to open the information box, and hides
/// while the box shows, which says itself how to close it; opened and closed, it comes back in
/// the same place.
#[test]
fn one_hint_is_centred_on_the_motifs_middle_on_the_lines_row_and_hides_while_the_box_is_out() {
    let letters: Vec<char> = OPEN_HINT.chars().filter(|letter| !letter.is_whitespace()).collect();
    for (motif, output_width) in [
        (Size::new(320, 240), 320),
        (Size::new(320, 240), 960),
        (Size::new(640, 480), 1280),
    ] {
        let scale = output_width as f32 / motif.width as f32;
        let mut footer = Footer::new(motif, output_width, font_of(&letters));
        let row = resting_row(motif);
        let open = footer.quads(FooterLook {
            row,
            hint: FooterHint::Open,
        });
        let hidden = footer.quads(FooterLook {
            row,
            hint: FooterHint::Hidden,
        });
        let hint = only_in(&open, &hidden);
        assert_eq!(
            hint.len(),
            letters.len(),
            "the open hint's letters, {motif:?} at {output_width}"
        );
        assert_eq!(open.len() - hidden.len(), hint.len(), "nothing else hides");
        let letter = Vec2::splat(f32::from(LETTER_SIZE) * scale);
        assert!(hint.iter().all(|(_, size)| *size == letter), "scaled as the screen is");
        let left = hint.iter().map(|(corner, _)| corner.x).fold(f32::MAX, f32::min);
        let right = hint
            .iter()
            .map(|(corner, size)| corner.x + size.x)
            .fold(f32::MIN, f32::max);
        let middle = motif.width as f32 / 2.0 * scale;
        assert!(
            ((left + right) / 2.0 - middle).abs() <= letter.x,
            "centred on the middle, {motif:?} at {output_width}: {left} to {right}"
        );
        // Written on the line's row, its letters hanging from it as the version's do.
        assert!(hint.iter().all(|(corner, _)| corner.y == (row as f32 - 2.0) * scale));
        let reopened = footer.quads(FooterLook {
            row,
            hint: FooterHint::Open,
        });
        assert_eq!(
            only_in(&reopened, &hidden),
            hint,
            "the same place after a drop and a lift"
        );
    }
}

#[test]
fn dropping_and_lifting_the_box_allocates_nothing_in_the_footer() {
    let motif = Size::new(320, 240);
    let mut footer = Footer::new(motif, 640, font());
    let row = resting_row(motif);
    footer.quads(FooterLook {
        row,
        hint: FooterHint::Open,
    });
    for hint in [
        FooterHint::Hidden,
        FooterHint::Open,
        FooterHint::Hidden,
        FooterHint::Open,
    ] {
        let before = allocations();
        footer
            .view
            .update(&mut footer.renderer, FooterLook { row, hint })
            .unwrap();
        assert_eq!(allocations() - before, 0, "{hint:?}");
    }
}
