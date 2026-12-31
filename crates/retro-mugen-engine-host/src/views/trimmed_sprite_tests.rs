//! A true-colour sprite's image holds only what the sprite draws: it lands where the whole
//! sprite's pixels would.

use engine::prelude::*;
use engine::RenderTexture;
use mugen_geometry::IVec2;
use mugen_sprites::SpriteId;

use super::tests::{sprite_file_with_true_color, the_mesh, Running, WrittenTrueColorSprite, SCREEN};

const WIDTH: u16 = 12;
const HEIGHT: u16 = 9;
const CLEAR: [u8; 4] = [0; 4];
/// So faint that it shows nothing, yet it is a pixel that draws.
const FAINT: [u8; 4] = [255, 255, 255, 1];
const SOLID: [u8; 4] = [255, 255, 255, 255];

/// A sprite with two solid pixels off its middle, the rest of it transparent, or, `filled`, with a
/// faint pixel in each corner so that all of it is kept.
fn sprite(filled: bool) -> WrittenTrueColorSprite {
    let corner = |x: u16, y: u16| (x == 0 || x == WIDTH - 1) && (y == 0 || y == HEIGHT - 1);
    let pixels = (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y)));
    WrittenTrueColorSprite {
        id: SpriteId::new(1, 0),
        width: WIDTH,
        height: HEIGHT,
        axis: IVec2::new(4, 7),
        rgba: pixels
            .flat_map(|(x, y)| match (x, y) {
                (6, 2) | (7, 5) => SOLID,
                _ if filled && corner(x, y) => FAINT,
                _ => CLEAR,
            })
            .collect(),
    }
}

/// Where on the screen the middle of each solid pixel `source_text` shows is drawn, and the size of the
/// image they are drawn from.
fn solid_pixels(source_text: &str, filled: bool) -> (Vec<Vec2>, UVec2) {
    let mut running = Running::with_sprites(source_text, sprite_file_with_true_color(&[], &[sprite(filled)]));
    running.step();
    let quads = running.quads();
    let mut points = Vec::new();
    let mut size = UVec2::ZERO;
    for quad in &quads {
        let RenderTexture::Image { snapshot, .. } = &quad.texture else {
            panic!("a true-colour sprite: {:?}", quad.texture);
        };
        let pixels = snapshot.pixels.read();
        let rect = quad.source_rect;
        size = UVec2::new(rect.width, rect.height);
        let [top_left, top_right, bottom_left, _] = quad.positions;
        for row in 0..rect.height {
            for column in 0..rect.width {
                let start = (((rect.y + row) * snapshot.width + rect.x + column) * 4) as usize;
                if pixels[start + 3] != u8::MAX {
                    continue;
                }
                let across = (column as f32 + 0.5) / rect.width as f32;
                let down = (row as f32 + 0.5) / rect.height as f32;
                let point = top_left + (top_right - top_left) * across + (bottom_left - top_left) * down;
                // A copy tiled off the screen is drawn or not by what its image holds.
                if point.x > 0.0 && point.x < SCREEN.width as f32 && point.y > 0.0 && point.y < SCREEN.height as f32 {
                    points.push(point);
                }
            }
        }
    }
    (points, size)
}

#[test]
fn a_background_draws_a_trimmed_sprite_where_the_whole_one_would_be() {
    let animated = |keys: &str, frame: &str| {
        format!(
            "[BGdef]\n[BG sprite]\ntype = anim\nactionno = 7\nstart = 10.25,120.5\n{keys}\
             [Begin Action 7]\n1,0, 5,3, -1{frame}\n"
        )
    };
    let normal = |keys: &str| format!("[BGdef]\n[BG sprite]\ntype = normal\nspriteno = 1,0\nstart = 10,120\n{keys}");
    for source_text in [
        normal(""),
        normal("tile = 3,2\ntilespacing = 5,4\n"),
        normal("tile = 1,1\n"),
        normal("scalestart = 2,1.5\n"),
        animated("", ""),
        animated("", ", H"),
        animated("", ", V"),
        animated("scalestart = 2,3\n", ", HV"),
        animated("tile = 3,0\ntilespacing = 40,0\n", ", H"),
    ] {
        let (whole, whole_size) = solid_pixels(&source_text, true);
        let (trimmed, trimmed_size) = solid_pixels(&source_text, false);
        assert_eq!(whole_size, UVec2::new(WIDTH.into(), HEIGHT.into()), "{source_text}");
        // The two solid pixels' rectangle, and a pixel around it.
        assert_eq!(trimmed_size, UVec2::new(4, 6), "{source_text}");
        assert!(!whole.is_empty(), "{source_text}");
        // Drawn in the same order: copy by copy, and row by row in each.
        assert_eq!(trimmed.len(), whole.len(), "{source_text}");
        for (trimmed, whole) in trimmed.iter().zip(&whole) {
            assert!(
                (*trimmed - *whole).length() < 0.001,
                "{source_text}: {trimmed:?}, expected {whole:?}"
            );
        }
    }
}

#[test]
fn a_parallax_keeps_the_whole_sprite() {
    let mut running = Running::with_sprites(
        "[BGdef]\n[BG floor]\ntype = parallax\nspriteno = 1,0\nstart = 0,100\nwidth = 400,1200\n",
        sprite_file_with_true_color(&[], &[sprite(false)]),
    );
    running.step();
    let mesh = the_mesh(&mut running);
    let RenderTexture::Image { snapshot, .. } = &mesh.texture else {
        panic!("a true-colour sprite: {:?}", mesh.texture);
    };
    let rect = mesh.uv_rect;
    let drawn = Vec2::new(rect.width * snapshot.width as f32, rect.height * snapshot.height as f32);
    assert_eq!(drawn, Vec2::new(WIDTH.into(), HEIGHT.into()));
}
