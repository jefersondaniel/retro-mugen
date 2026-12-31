//! View tests on the engine's real renderer, without a GPU: what a view
//! changes is read back from what the engine would draw.

use std::collections::HashSet;
use std::sync::Arc;

use engine::prelude::*;
use engine::{RenderPrimitive, RenderQuad, RenderTexture, Renderer};
use mugen_animations::AnimationFile;
use mugen_backgrounds::{
    sprite_bounds, tile_positions, BackgroundDefinition, BackgroundLayer, BackgroundState, TileArea,
};
use mugen_geometry::{CoordinateSpace, IVec2, Rectangle, Size};
use mugen_screens::ScreenFade;
use mugen_sprites::{Color as SpriteColor, SpriteFile, SpriteId};
use mugen_stages::StageDefinition;
use mugen_text::TextFile;

use crate::images::ScreenImages;
use crate::views::background::copy_plan::{element_mask, element_window, ANIMATION_MASK};
use crate::views::background_view::{background_pictures, viewport, BackgroundSource, BackgroundView};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::view_layers::ViewLayers;

/// Where the fields of a version 2 sprite file are, from its format.
mod sprite_file_layout {
    pub const HEADER_LENGTH: usize = 512;
    pub const SIGNATURE: &[u8] = b"ElecbyteSpr\0";
    pub const MAJOR_VERSION: usize = 15;
    pub const SPRITE_TABLE: usize = 36;
    pub const SPRITE_COUNT: usize = 40;
    pub const PALETTE_TABLE: usize = 44;
    pub const PALETTE_COUNT: usize = 48;
    pub const LITERAL_DATA: usize = 52;
    pub const SPRITE_NODE_LENGTH: usize = 28;
    pub const SPRITE_IMAGE: usize = 2;
    pub const SPRITE_WIDTH: usize = 4;
    pub const SPRITE_HEIGHT: usize = 6;
    pub const SPRITE_AXIS_X: usize = 8;
    pub const SPRITE_AXIS_Y: usize = 10;
    pub const SPRITE_FORMAT: usize = 14;
    pub const SPRITE_COLOR_DEPTH: usize = 15;
    /// Bits per pixel the stock tools write for an indexed sprite of 256 colours, a PNG24 and a
    /// PNG32 image.
    pub const INDEXED_DEPTH: u8 = 8;
    pub const PNG24_DEPTH: u8 = 24;
    pub const PNG32_DEPTH: u8 = 32;
    /// Formats a sprite's data can be in: uncompressed indices, a PNG24 and a PNG32 image.
    pub const RAW_FORMAT: u8 = 0;
    pub const PNG24_FORMAT: u8 = 11;
    pub const PNG32_FORMAT: u8 = 12;
    pub const SPRITE_DATA_OFFSET: usize = 16;
    pub const SPRITE_DATA_LENGTH: usize = 20;
    pub const PALETTE_NODE_LENGTH: usize = 16;
    pub const PALETTE_COLOR_COUNT: usize = 4;
    pub const PALETTE_DATA_LENGTH: usize = 12;
    pub const COLOR_COUNT: usize = 256;
    pub const COLOR_STRIDE: usize = 4;
}

/// A sprite file with sprites `1,0`, `1,1`, … of the given square sizes,
/// uncompressed, every pixel colour 1, with their axis at their top-left.
fn sprite_file(sizes: &[u16]) -> Arc<SpriteFile> {
    sprite_file_with_axis(sizes, |_| 0)
}

/// The same, with each sprite's horizontal axis given by `axis_x`, from its
/// size.
fn sprite_file_with_axis(sizes: &[u16], axis_x: impl Fn(u16) -> u16) -> Arc<SpriteFile> {
    let sprites: Vec<_> = sizes
        .iter()
        .enumerate()
        .map(|(image, &size)| (SpriteId::new(1, image as i32), size))
        .collect();
    sprite_file_of(&sprites, axis_x)
}

/// A sprite file with the given sprites, square, uncompressed, every pixel colour 1, with
/// their horizontal axis given by `axis_x`, from their size.
pub(crate) fn sprite_file_of(sprites: &[(SpriteId, u16)], axis_x: impl Fn(u16) -> u16) -> Arc<SpriteFile> {
    let sprites: Vec<_> = sprites
        .iter()
        .map(|&(id, size)| (id, size, size, vec![1; size as usize * size as usize]))
        .collect();
    sprite_file_with_axes(&sprites, axis_x)
}

/// A sprite file with the given sprites, `(id, width, height, indices)`, uncompressed, with
/// their axis at their top-left.
pub(crate) fn sprite_file_with(sprites: &[(SpriteId, u16, u16, Vec<u8>)]) -> Arc<SpriteFile> {
    sprite_file_with_axes(sprites, |_| 0)
}

fn sprite_file_with_axes(sprites: &[(SpriteId, u16, u16, Vec<u8>)], axis_x: impl Fn(u16) -> u16) -> Arc<SpriteFile> {
    let sprites: Vec<_> = sprites
        .iter()
        .map(|(id, width, height, indices)| WrittenSprite {
            id: *id,
            width: *width,
            height: *height,
            axis: IVec2::new(axis_x(*width).into(), 0),
            indices: indices.clone(),
        })
        .collect();
    sprite_file_written(&sprites)
}

/// A sprite of a sprite file a test writes: uncompressed, on the file's one palette.
pub(crate) struct WrittenSprite {
    pub(crate) id: SpriteId,
    pub(crate) width: u16,
    pub(crate) height: u16,
    /// From its top-left corner, either way.
    pub(crate) axis: IVec2,
    /// Palette indices, row by row.
    pub(crate) indices: Vec<u8>,
}

/// A version 2 sprite file holding `sprites`, read back by the sprite file reader.
pub(crate) fn sprite_file_written(sprites: &[WrittenSprite]) -> Arc<SpriteFile> {
    sprite_file_with_true_color(sprites, &[])
}

/// A true-colour sprite of a sprite file a test writes: a PNG32 image, as an SFF v2 sprite of
/// format 12 holds it.
pub(crate) struct WrittenTrueColorSprite {
    pub(crate) id: SpriteId,
    pub(crate) width: u16,
    pub(crate) height: u16,
    /// From its top-left corner, either way.
    pub(crate) axis: IVec2,
    /// Red, green, blue and alpha bytes, row by row.
    pub(crate) rgba: Vec<u8>,
}

/// A true-colour sprite without alpha: a PNG24 image, as an SFF v2 sprite of format 11 holds it.
pub(crate) struct WrittenOpaqueSprite {
    pub(crate) id: SpriteId,
    pub(crate) width: u16,
    pub(crate) height: u16,
    /// From its top-left corner, either way.
    pub(crate) axis: IVec2,
    /// Red, green and blue bytes, row by row.
    pub(crate) rgb: Vec<u8>,
}

/// A sprite as the file holds it: its node's fields and its data.
struct EncodedSprite {
    id: SpriteId,
    width: u16,
    height: u16,
    axis: IVec2,
    format: u8,
    color_depth: u8,
    data: Vec<u8>,
}

/// A version 2 sprite file holding `indexed`, uncompressed on the file's one palette, then
/// `true_color` as PNG32, read back by the sprite file reader.
pub(crate) fn sprite_file_with_true_color(
    indexed: &[WrittenSprite],
    true_color: &[WrittenTrueColorSprite],
) -> Arc<SpriteFile> {
    sprite_file_of_every_kind(indexed, true_color, &[])
}

/// [`sprite_file_with_true_color`], then `opaque` as PNG24.
pub(crate) fn sprite_file_of_every_kind(
    indexed: &[WrittenSprite],
    true_color: &[WrittenTrueColorSprite],
    opaque: &[WrittenOpaqueSprite],
) -> Arc<SpriteFile> {
    Arc::new(SpriteFile::parse(sprite_file_bytes_of_every_kind(indexed, true_color, opaque).into()).unwrap())
}

/// [`sprite_file_written`], its one palette's header saying it has `color_count` colours.
pub(crate) fn sprite_file_with_palette_colors(sprites: &[WrittenSprite], color_count: usize) -> Arc<SpriteFile> {
    use sprite_file_layout::*;
    let mut bytes = sprite_file_bytes_of_every_kind(sprites, &[], &[]);
    let palette_node = HEADER_LENGTH + sprites.len() * SPRITE_NODE_LENGTH;
    bytes[palette_node + PALETTE_COLOR_COUNT..][..2].copy_from_slice(&(color_count as u16).to_le_bytes());
    Arc::new(SpriteFile::parse(bytes.into()).unwrap())
}

/// The bytes of an SFF v2 file of indexed sprites of these ids, widths and heights, every pixel
/// index 1.
pub(crate) fn sprite_file_bytes_of_sizes(sprites: &[(SpriteId, u16, u16)]) -> Vec<u8> {
    let sprites: Vec<_> = sprites
        .iter()
        .map(|&(id, width, height)| WrittenSprite {
            id,
            width,
            height,
            axis: IVec2::ZERO,
            indices: vec![1; usize::from(width) * usize::from(height)],
        })
        .collect();
    sprite_file_bytes_of_every_kind(&sprites, &[], &[])
}

/// The bytes of [`sprite_file_of_every_kind`]'s file.
fn sprite_file_bytes_of_every_kind(
    indexed: &[WrittenSprite],
    true_color: &[WrittenTrueColorSprite],
    opaque: &[WrittenOpaqueSprite],
) -> Vec<u8> {
    use sprite_file_layout::*;
    let indexed = indexed.iter().map(|sprite| EncodedSprite {
        id: sprite.id,
        width: sprite.width,
        height: sprite.height,
        axis: sprite.axis,
        format: RAW_FORMAT,
        color_depth: INDEXED_DEPTH,
        data: sprite.indices.clone(),
    });
    let true_color = true_color.iter().map(|sprite| {
        let png = png_rgba(sprite.width, sprite.height, &sprite.rgba);
        // Every format but raw starts with its decoded length.
        let mut data = (sprite.rgba.len() as u32).to_le_bytes().to_vec();
        data.extend_from_slice(&png);
        EncodedSprite {
            id: sprite.id,
            width: sprite.width,
            height: sprite.height,
            axis: sprite.axis,
            format: PNG32_FORMAT,
            color_depth: PNG32_DEPTH,
            data,
        }
    });
    let opaque = opaque.iter().map(|sprite| {
        let png = png_of(sprite.width, sprite.height, png::ColorType::Rgb, &sprite.rgb);
        let mut data = (sprite.rgb.len() as u32).to_le_bytes().to_vec();
        data.extend_from_slice(&png);
        EncodedSprite {
            id: sprite.id,
            width: sprite.width,
            height: sprite.height,
            axis: sprite.axis,
            format: PNG24_FORMAT,
            color_depth: PNG24_DEPTH,
            data,
        }
    });
    let sprites: Vec<EncodedSprite> = indexed.chain(true_color).chain(opaque).collect();
    // The file writes an axis as a signed 16-bit number.
    let put_i16 = |bytes: &mut [u8], offset: usize, value: i32| {
        bytes[offset..offset + 2].copy_from_slice(&(value as i16).to_le_bytes())
    };
    let put_u16 = |bytes: &mut [u8], offset: usize, value: usize| {
        bytes[offset..offset + 2].copy_from_slice(&(value as u16).to_le_bytes())
    };
    let put_u32 = |bytes: &mut [u8], offset: usize, value: usize| {
        bytes[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes())
    };
    let mut bytes = vec![0u8; HEADER_LENGTH];
    bytes[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
    bytes[MAJOR_VERSION] = 2;
    let palette_table = HEADER_LENGTH + sprites.len() * SPRITE_NODE_LENGTH;
    let palette_length = COLOR_COUNT * COLOR_STRIDE;
    put_u32(&mut bytes, SPRITE_TABLE, HEADER_LENGTH);
    put_u32(&mut bytes, SPRITE_COUNT, sprites.len());
    put_u32(&mut bytes, PALETTE_TABLE, palette_table);
    put_u32(&mut bytes, PALETTE_COUNT, 1);
    put_u32(&mut bytes, LITERAL_DATA, palette_table + PALETTE_NODE_LENGTH);
    let mut data_offset = palette_length;
    for sprite in &sprites {
        let mut node = vec![0u8; SPRITE_NODE_LENGTH];
        put_u16(&mut node, 0, sprite.id.group as usize);
        put_u16(&mut node, SPRITE_IMAGE, sprite.id.image as usize);
        put_u16(&mut node, SPRITE_WIDTH, sprite.width as usize);
        put_u16(&mut node, SPRITE_HEIGHT, sprite.height as usize);
        put_i16(&mut node, SPRITE_AXIS_X, sprite.axis.x);
        put_i16(&mut node, SPRITE_AXIS_Y, sprite.axis.y);
        node[SPRITE_FORMAT] = sprite.format;
        node[SPRITE_COLOR_DEPTH] = sprite.color_depth;
        put_u32(&mut node, SPRITE_DATA_OFFSET, data_offset);
        put_u32(&mut node, SPRITE_DATA_LENGTH, sprite.data.len());
        bytes.extend_from_slice(&node);
        data_offset += sprite.data.len();
    }
    let mut palette = vec![0u8; PALETTE_NODE_LENGTH];
    put_u16(&mut palette, PALETTE_COLOR_COUNT, COLOR_COUNT);
    put_u32(&mut palette, PALETTE_DATA_LENGTH, palette_length);
    bytes.extend_from_slice(&palette);
    bytes.extend(std::iter::repeat_n(u8::MAX, palette_length));
    for sprite in &sprites {
        bytes.extend_from_slice(&sprite.data);
    }
    bytes
}

/// `rgba`, `width` by `height`, as a PNG of 8-bit red, green, blue and alpha.
fn png_rgba(width: u16, height: u16, rgba: &[u8]) -> Vec<u8> {
    png_of(width, height, png::ColorType::Rgba, rgba)
}

/// `pixels`, `width` by `height`, as a PNG of 8-bit channels of `color`.
fn png_of(width: u16, height: u16, color: png::ColorType, pixels: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width.into(), height.into());
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
    writer.finish().unwrap();
    bytes
}

pub(super) const SCREEN: Size = Size::new(320, 240);

/// A background running on the real renderer.
pub(super) struct Running {
    renderer: Renderer,
    images: ScreenImages,
    view_layers: ViewLayers,
    view: BackgroundView,
    definition: BackgroundDefinition,
    animations: AnimationFile,
    sprites: Arc<SpriteFile>,
    state: BackgroundState,
    space: CoordinateSpace,
    /// Where the camera is, what it can do and how far it zooms, as a stage's would be.
    camera: Vec2,
    parallax_camera_height: f32,
    camera_motion: mugen_backgrounds::CameraMotion,
    zoom: mugen_backgrounds::BackgroundZoom,
}

impl Running {
    fn new(source_text: &str, sizes: &[u16]) -> Self {
        Self::with_sprites(source_text, sprite_file(sizes))
    }

    pub(super) fn with_sprites(source_text: &str, sprites: Arc<SpriteFile>) -> Self {
        Self::with_camera(source_text, sprites, mugen_backgrounds::CameraMotion::STILL)
    }

    /// A background whose camera can do what `camera_motion` says, starting at zero.
    fn with_camera(
        source_text: &str,
        sprites: Arc<SpriteFile>,
        camera_motion: mugen_backgrounds::CameraMotion,
    ) -> Self {
        let text = TextFile::parse(source_text);
        let definition = BackgroundDefinition::from_text(&text, "BG", "en", SCREEN);
        let animations = AnimationFile::from_text(&text);
        let space = CoordinateSpace::fit_width(SCREEN, SCREEN.width);
        Self::in_space(definition, animations, sprites, space, camera_motion)
    }

    /// The background of the stage `stage_text`, placed as the stage places it on the screen.
    fn of_stage(stage_text: &str, sprites: Arc<SpriteFile>) -> Self {
        let stage = StageDefinition::from_text("a.def", &TextFile::parse(stage_text), mugen_text::NO_LANGUAGE);
        let space = stage.space(SCREEN);
        Self::in_space(
            stage.background,
            stage.animations,
            sprites,
            space,
            mugen_backgrounds::CameraMotion::STILL,
        )
    }

    /// `definition` drawn in `space`, whose camera can do what `camera_motion` says, starting at
    /// zero.
    fn in_space(
        definition: BackgroundDefinition,
        animations: AnimationFile,
        sprites: Arc<SpriteFile>,
        space: CoordinateSpace,
        camera_motion: mugen_backgrounds::CameraMotion,
    ) -> Self {
        let mut renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        renderer
            .set_logical_viewport(ViewportConfig {
                size: uvec2(SCREEN.width, SCREEN.height),
                projection: Projection::Letterbox,
            })
            .unwrap();
        let mut images = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
        let mut view_layers = ViewLayers::new();
        view_layers.set_visible(&mut renderer, true).unwrap();
        let view = {
            let source = BackgroundSource {
                definition: &definition,
                sprites: &sprites,
                animations: &animations,
                space,
                viewport: viewport(&space),
                camera: Vec2::ZERO,
                parallax_camera_height: 0.0,
                camera_motion,
                zoom: mugen_backgrounds::BackgroundZoom::NONE,
            };
            BackgroundView::create(
                &mut renderer,
                &mut images,
                &mut view_layers,
                &mut LayerPriorities::default(),
                &source,
                BackgroundLayer::Back,
            )
            .unwrap()
        };
        let state = BackgroundState::new(&definition);
        Self {
            renderer,
            images,
            view_layers,
            view,
            definition,
            animations,
            sprites,
            state,
            space,
            camera: Vec2::ZERO,
            parallax_camera_height: 0.0,
            camera_motion,
            zoom: mugen_backgrounds::BackgroundZoom::NONE,
        }
    }

    /// Runs a tick and updates the view.
    pub(super) fn step(&mut self) {
        self.state.step(&self.definition, &self.animations);
        let source = BackgroundSource {
            definition: &self.definition,
            sprites: &self.sprites,
            animations: &self.animations,
            space: self.space,
            viewport: viewport(&self.space),
            camera: self.camera,
            parallax_camera_height: self.parallax_camera_height,
            camera_motion: self.camera_motion,
            zoom: self.zoom,
        };
        self.view
            .update(&mut self.renderer, &mut self.images, &source, &self.state)
            .unwrap();
    }

    /// What the engine would draw now.
    pub(super) fn quads(&mut self) -> Vec<RenderQuad> {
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

    /// The top-left corners of the quads that show on screen.
    fn shown_corners(&mut self) -> Vec<Vec2> {
        let screen = Rectangle::new(0.0, 0.0, SCREEN.width as f32, SCREEN.height as f32);
        let mut corners: Vec<Vec2> = self
            .quads()
            .iter()
            .filter(|quad| {
                let lowest = quad.positions.iter().copied().fold(Vec2::MAX, Vec2::min);
                let highest = quad.positions.iter().copied().fold(Vec2::MIN, Vec2::max);
                highest.x > screen.left && lowest.x < screen.right && highest.y > screen.top && lowest.y < screen.bottom
            })
            .map(|quad| quad.positions[0])
            .collect();
        corners.sort_by(|left, right| left.x.total_cmp(&right.x).then(left.y.total_cmp(&right.y)));
        corners
    }

    /// The corners [`tile_positions`] says an element's copies have now.
    fn expected_corners(&self, index: usize, size: u32) -> Vec<Vec2> {
        self.expected_corners_shifted(index, size, Vec2::ZERO)
    }

    /// The corners [`tile_positions`] says an element's copies have now, the whole background
    /// moved by `shift` as a shake moves it.
    fn expected_corners_shifted(&self, index: usize, size: u32, shift: Vec2) -> Vec<Vec2> {
        let element = &self.definition.elements[index];
        let position = self.space.centered_to_output(self.state.elements()[index].position);
        let area = TileArea {
            position,
            // Planned where the copies show.
            copy_bounds: sprite_bounds(Size::new(size, size), Vec2::ZERO, Vec2::ONE, 0.0),
            visible: viewport(&self.space).translated(-shift),
        };
        let mut corners: Vec<Vec2> = tile_positions(element, Some(Size::new(size, size)), Vec2::ONE, area)
            .map(|corner| corner + shift)
            .collect();
        corners.sort_by(|left, right| left.x.total_cmp(&right.x).then(left.y.total_cmp(&right.y)));
        corners
    }
}

fn assert_same_corners(actual: &[Vec2], expected: &[Vec2]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
    for (actual, expected) in actual.iter().zip(expected) {
        assert!(
            (*actual - *expected).abs().max_element() < 1e-3,
            "{actual} vs {expected}"
        );
    }
}

#[test]
fn a_still_element_is_drawn_once_and_stays() {
    let mut running = Running::new(
        "[BGdef]\n[BG still]\ntype = normal\nspriteno = 1,0\nstart = 10,20\n",
        &[8],
    );
    let first = running.shown_corners();
    assert_eq!(first, vec![Vec2::new(170.0, 20.0)], "x is from the screen's centre");
    for _ in 0..10 {
        running.step();
    }
    assert_eq!(running.shown_corners(), first);
}

#[test]
fn a_moving_tiled_element_shows_the_copies_tile_positions_lists() {
    let mut running = Running::new(
        "[BGdef]\n[BG moving]\ntype = normal\nspriteno = 1,0\ntile = 1,1\nvelocity = -3,2\n",
        &[32],
    );
    for _ in 0..100 {
        running.step();
        let expected = running.expected_corners(0, 32);
        let actual = running.shown_corners();
        assert_same_corners(&actual, &expected);
    }
}

#[test]
fn moving_an_element_does_not_touch_its_items() {
    let mut running = Running::new(
        "[BGdef]\n[BG moving]\ntype = normal\nspriteno = 1,0\ntile = 1,0\nvelocity = -1,0\n",
        &[32],
    );
    let mut items: HashSet<ItemId> = HashSet::new();
    for _ in 0..200 {
        running.step();
        items.extend(running.quads().iter().map(|quad| quad.item));
    }
    // A 320 pixel wide screen, reached by 32 pixel copies: 11 at most.
    assert_eq!(items.len(), 11, "the same items wrap around: none is made or destroyed");
}

#[test]
fn a_moving_element_tiled_many_times_makes_only_the_copies_that_can_show() {
    // 40 copies of 32 pixels, 1280 pixels in all, moved 8 pixels a tick
    // until the whole run has gone past the screen.
    let mut running = Running::new(
        "[BGdef]\n[BG moving]\ntype = normal\nspriteno = 1,0\ntile = 40,0\nvelocity = -8,0\n",
        &[32],
    );
    let mut items: HashSet<ItemId> = HashSet::new();
    for _ in 0..220 {
        running.step();
        items.extend(running.quads().iter().map(|quad| quad.item));
        let expected = running.expected_corners(0, 32);
        assert_same_corners(&running.shown_corners(), &expected);
    }
    assert!(running.shown_corners().is_empty(), "the run has gone past the screen");
    // A 320 pixel wide screen, reached by 32 pixel copies: 11 at most.
    assert_eq!(items.len(), 11, "copies are made for what can show, not for all 40");
}

#[test]
fn a_shake_shows_the_copies_of_a_run_that_it_brings_into_view() {
    // 60 copies of 8 pixels down a 480 pixel run, moving up 2 pixels a tick until its end has
    // passed the screen's bottom, while a shake moves the stage 16 pixels up every other tick:
    // more than the step the copies that can show leave to spare.
    let mut running = Running::new(
        "[BGdef]\n[BG moving]\ntype = normal\nspriteno = 1,0\ntile = 0,60\nvelocity = 0,-2\n",
        &[8],
    );
    for tick in 0..260 {
        let shift = if tick % 2 == 0 {
            Vec2::new(0.0, -16.0)
        } else {
            Vec2::ZERO
        };
        running.view.shift(&mut running.renderer, shift).unwrap();
        running.step();
        let expected = running.expected_corners_shifted(0, 8, shift);
        assert_same_corners(&running.shown_corners(), &expected);
    }
}

#[test]
fn an_animation_shows_each_frame_on_every_copy() {
    let mut running = Running::new(
        "[BGdef]\n[BG spinner]\ntype = anim\nactionno = 7\ntile = 3,0\ntilespacing = 40,0\n\
         [Begin Action 7]\n1,0, 0,0, 2\n1,1, 0,0, 2\n",
        &[8, 16],
    );
    let quad_width = |quad: &RenderQuad| quad.positions[1].x - quad.positions[0].x;
    let mut widths = Vec::new();
    for _ in 0..4 {
        running.step();
        let quads = running.quads();
        assert_eq!(quads.len(), 3, "three copies");
        let width = quad_width(&quads[0]);
        assert!(quads.iter().all(|quad| quad_width(quad) == width));
        widths.push(width);
    }
    assert_eq!(widths, vec![8.0, 8.0, 16.0, 16.0]);
}

#[test]
fn a_moving_element_stays_within_its_window() {
    let mut running = Running::new(
        "[BGdef]\n[BG windowed]\ntype = normal\nspriteno = 1,0\ntile = 1,0\nvelocity = 1,0\nstart = 0,20\nwindow = 10,10,99,99\n",
        &[8],
    );
    running.step();
    let clips: HashSet<String> = running
        .quads()
        .iter()
        .map(|quad| format!("{:?}", quad.state.clip))
        .collect();
    assert_eq!(clips.len(), 1, "one clip for every copy: {clips:?}");
    assert!(!clips.contains("None"), "the window clips: {clips:?}");
}

/// A stage whose camera moves: an element that would be still, and one that moves, each in a
/// window that follows the camera by half.
const WINDOWS_FOLLOWING: &str = "[BGdef]\n\
    [BG still]\ntype = normal\nspriteno = 1,0\ntile = 1,0\ndelta = 0,0\nwindow = 10,10,99,99\nwindowdelta = .5,0\n\
    [BG moving]\ntype = normal\nspriteno = 1,0\ntile = 1,0\nvelocity = 1,0\nstart = 0,120\n\
    window = 10,110,99,199\nwindowdelta = .5,0\n";

/// Where each quad's clip starts across, of what shows.
fn clip_lefts(running: &mut Running) -> Vec<i32> {
    let mut lefts: Vec<i32> = running
        .quads()
        .iter()
        .filter_map(|quad| quad.state.clip.map(|clip| clip.x))
        .collect();
    lefts.sort_unstable();
    lefts.dedup();
    lefts
}

#[test]
fn a_window_follows_the_camera_on_every_frame_still_or_moving() {
    let moving_camera = mugen_backgrounds::CameraMotion {
        moves: true,
        ..mugen_backgrounds::CameraMotion::STILL
    };
    let mut running = Running::with_camera(WINDOWS_FOLLOWING, sprite_file(&[8]), moving_camera);
    running.step();
    assert_eq!(clip_lefts(&mut running), [10]);
    running.camera = Vec2::new(-40.0, 0.0);
    running.step();
    assert_eq!(clip_lefts(&mut running), [30], "both windows went 20 right");
    running.camera = Vec2::new(-60.0, 0.0);
    running.step();
    assert_eq!(clip_lefts(&mut running), [40]);
}

#[test]
fn a_zoom_scales_an_element_about_the_middle() {
    let zooming = mugen_backgrounds::CameraMotion {
        moves: true,
        zooms: true,
    };
    let mut running = Running::with_camera(
        "[BGdef]\n[BG zoomed]\ntype = normal\nspriteno = 1,0\nstart = 40,100\nwindow = 0,0,319,239\n",
        sprite_file(&[8]),
        zooming,
    );
    running.step();
    let at_one = running.quads();
    assert_eq!(at_one.len(), 1);
    running.zoom = mugen_backgrounds::BackgroundZoom {
        scale: 2.0,
        centre: Vec2::new(0.0, 100.0),
    };
    running.step();
    let at_two = running.quads();
    assert_eq!(at_two.len(), 1);
    let width = |quad: &RenderQuad| quad.positions[1].x - quad.positions[0].x;
    assert_eq!(width(&at_two[0]), 2.0 * width(&at_one[0]));
    let middle = SCREEN.width as f32 / 2.0;
    assert_eq!(
        at_two[0].positions[0].x - middle,
        2.0 * (at_one[0].positions[0].x - middle)
    );
    // Its window over the whole screen grows past it about the middle, so it still clips to the
    // whole screen.
    assert_eq!(clip_of(&at_two[0]), Some((0, 0, SCREEN.width, SCREEN.height)));
}

/// A quad's clip as its left, top, width and height.
fn clip_of(quad: &RenderQuad) -> Option<(i32, i32, u32, u32)> {
    quad.state.clip.map(|clip| (clip.x, clip.y, clip.width, clip.height))
}

#[test]
fn a_zoomed_element_in_a_window_is_drawn() {
    let zooming = mugen_backgrounds::CameraMotion {
        moves: true,
        zooms: true,
    };
    // A window over the left half of the screen, and an element within it.
    let mut running = Running::with_camera(
        "[BGdef]\n[BG zoomed]\ntype = normal\nspriteno = 1,0\nstart = -80,100\nwindow = 0,0,159,239\n",
        sprite_file(&[8]),
        zooming,
    );
    running.zoom = mugen_backgrounds::BackgroundZoom {
        scale: 2.0,
        centre: Vec2::new(0.0, 100.0),
    };
    running.step();
    let quads = running.quads();
    assert_eq!(quads.len(), 1);
    // The window grows about the middle as the element does: its right edge, at the middle,
    // stays there, and it reaches past the screen's left edge, so it still covers the left half.
    assert_eq!(clip_of(&quads[0]), Some((0, 0, SCREEN.width / 2, SCREEN.height)));
}

#[test]
fn an_animation_frames_offset_grows_with_the_zoom_and_the_elements_scale() {
    let zooming = mugen_backgrounds::CameraMotion {
        moves: true,
        zooms: true,
    };
    // The frame moves the sprite 20 right and 4 down from where the element is.
    let mut running = Running::with_camera(
        "[BGdef]\n[BG offset]\ntype = anim\nactionno = 7\nstart = 0,100\n[Begin Action 7]\n1,0, 20,4, -1\n",
        sprite_file(&[8]),
        zooming,
    );
    running.zoom = mugen_backgrounds::BackgroundZoom {
        scale: 2.0,
        centre: Vec2::new(0.0, 100.0),
    };
    running.step();
    // At the zoom's centre the element stays where it is; its offset doubles.
    let middle = SCREEN.width as f32 / 2.0;
    assert_eq!(running.shown_corners(), vec![Vec2::new(middle + 40.0, 108.0)]);

    let mut scaled = Running::new(
        "[BGdef]\n[BG offset]\ntype = anim\nactionno = 7\nstart = 0,100\nscalestart = 2,3\n\
         [Begin Action 7]\n1,0, 20,4, -1\n",
        &[8],
    );
    scaled.step();
    assert_eq!(
        scaled.shown_corners(),
        vec![Vec2::new(middle + 40.0, 112.0)],
        "the element's own scale reaches the offset too"
    );
}

#[test]
fn a_window_moves_against_the_camera_by_its_windowdelta() {
    let text = TextFile::parse(
        "[BGdef]\n[BG windowed]\ntype = normal\nspriteno = 1,0\nwindow = 10,10,99,99\nwindowdelta = 0.5,1\n",
    );
    let definition = BackgroundDefinition::from_text(&text, "BG", "en", SCREEN);
    let animations = AnimationFile::from_text(&text);
    let sprites = sprite_file(&[8]);
    let space = CoordinateSpace::fit_width(SCREEN, SCREEN.width);
    let window_at = |camera: Vec2| {
        let source = BackgroundSource {
            definition: &definition,
            sprites: &sprites,
            animations: &animations,
            space,
            viewport: viewport(&space),
            camera,
            parallax_camera_height: 0.0,
            camera_motion: mugen_backgrounds::CameraMotion {
                moves: true,
                ..mugen_backgrounds::CameraMotion::STILL
            },
            zoom: mugen_backgrounds::BackgroundZoom::NONE,
        };
        element_window(&definition.elements[0], &source).unwrap()
    };
    let still = window_at(Vec2::ZERO);
    let moved = window_at(Vec2::new(40.0, 20.0));
    assert_eq!(moved, still.translated(Vec2::new(-20.0, -20.0)));
}

/// A stage at `xscale` and `yscale` whose one element, an 8 pixel sprite, starts at 10,20, tiled
/// twice each way with 4 pixels between copies.
fn tiled_stage(xscale: f32, yscale: f32) -> String {
    format!(
        "[StageInfo]\nxscale = {xscale}\nyscale = {yscale}\n[BGdef]\n\
         [BG tiled]\ntype = normal\nspriteno = 1,0\nstart = 10,20\ntile = 2,2\ntilespacing = 4,4\n"
    )
}

/// The top-left corner and the size of each quad drawn, in drawing order.
fn quad_rectangles(running: &mut Running) -> Vec<(Vec2, Vec2)> {
    let mut rectangles: Vec<(Vec2, Vec2)> = running
        .quads()
        .iter()
        .map(|quad| {
            let lowest = quad.positions.iter().copied().fold(Vec2::MAX, Vec2::min);
            let highest = quad.positions.iter().copied().fold(Vec2::MIN, Vec2::max);
            (lowest, highest - lowest)
        })
        .collect();
    rectangles.sort_by(|left, right| left.0.x.total_cmp(&right.0.x).then(left.0.y.total_cmp(&right.0.y)));
    rectangles
}

#[test]
fn a_stage_scales_its_elements_by_xscale_across_and_yscale_down() {
    let mut stretched = Running::of_stage(&tiled_stage(2.0, 0.5), sprite_file(&[8]));
    assert_eq!(
        stretched.space.offset,
        Vec2::ZERO,
        "a stage of the screen's shape isn't moved"
    );
    stretched.step();
    // Twice as wide and half as high: placed at twice 10 right of the middle and half 20 down,
    // 8 pixel copies 16 wide and 4 high, the next copy (8 + 4) times 2 across and times 0.5 down.
    let middle = SCREEN.width as f32 / 2.0;
    let size = Vec2::new(16.0, 4.0);
    assert_eq!(
        quad_rectangles(&mut stretched),
        [
            (Vec2::new(middle + 20.0, 10.0), size),
            (Vec2::new(middle + 20.0, 16.0), size),
            (Vec2::new(middle + 44.0, 10.0), size),
            (Vec2::new(middle + 44.0, 16.0), size),
        ]
    );
    // Scaled alike on both axes, a stage draws as it always has.
    let mut even = Running::of_stage(&tiled_stage(2.0, 2.0), sprite_file(&[8]));
    even.step();
    let size = Vec2::new(16.0, 16.0);
    assert_eq!(
        quad_rectangles(&mut even),
        [
            (Vec2::new(middle + 20.0, 40.0), size),
            (Vec2::new(middle + 20.0, 64.0), size),
            (Vec2::new(middle + 44.0, 40.0), size),
            (Vec2::new(middle + 44.0, 64.0), size),
        ]
    );
}

#[test]
fn a_stage_scales_a_window_by_xscale_across_and_yscale_down() {
    let window_of = |xscale: f32, yscale: f32| {
        let stage_text = format!(
            "[StageInfo]\nxscale = {xscale}\nyscale = {yscale}\n[BGdef]\n\
             [BG windowed]\ntype = normal\nspriteno = 1,0\nwindow = 10,10,99,99\n"
        );
        let running = Running::of_stage(&stage_text, sprite_file(&[8]));
        let source = BackgroundSource {
            definition: &running.definition,
            sprites: &running.sprites,
            animations: &running.animations,
            space: running.space,
            viewport: viewport(&running.space),
            camera: Vec2::ZERO,
            parallax_camera_height: 0.0,
            camera_motion: mugen_backgrounds::CameraMotion::STILL,
            zoom: mugen_backgrounds::BackgroundZoom::NONE,
        };
        element_window(&running.definition.elements[0], &source).unwrap()
    };
    let unscaled = window_of(1.0, 1.0);
    assert_eq!(
        window_of(2.0, 0.5),
        Rectangle::new(
            unscaled.left * 2.0,
            unscaled.top * 0.5,
            unscaled.right * 2.0,
            unscaled.bottom * 0.5
        )
    );
}

#[test]
fn an_element_with_an_empty_window_makes_nothing() {
    let mut running = Running::new(
        "[BGdef]\n[BG empty]\ntype = normal\nspriteno = 1,0\nvelocity = 1,0\nwindow = 10,10,10,10\n",
        &[8],
    );
    running.step();
    assert!(running.quads().is_empty());
}

#[test]
fn a_fade_reaches_every_item_as_it_draws() {
    let mut running = Running::new(
        "[BGdef]\n[BG still]\ntype = normal\nspriteno = 1,0\n[BG moving]\ntype = normal\nspriteno = 1,0\nvelocity = 1,0\n",
        &[8],
    );
    let half = ScreenFade {
        level: 128,
        color: SpriteColor::BLACK,
    };
    running.view_layers.set_fade(&mut running.renderer, half).unwrap();
    let quads = running.quads();
    assert_eq!(quads.len(), 2);
    assert!(quads.iter().all(|quad| quad.color_mod.r == 0.5));
    let unfaded = ScreenFade {
        level: mugen_screens::UNFADED_LEVEL,
        color: SpriteColor::BLACK,
    };
    running.view_layers.set_fade(&mut running.renderer, unfaded).unwrap();
    assert!(running.quads().iter().all(|quad| quad.color_mod.r == 1.0));
}

#[test]
fn a_fade_to_another_colour_leaves_every_item_as_it_is() {
    let mut running = Running::new("[BGdef]\n[BG still]\ntype = normal\nspriteno = 1,0\n", &[8]);
    let look = |running: &mut Running| {
        let quads = running.quads();
        assert_eq!(quads.len(), 1);
        (quads[0].color_mod, quads[0].color_transform.add_color())
    };
    let unfaded = look(&mut running);
    for color in [SpriteColor::WHITE, SpriteColor::new(0, 128, 255)] {
        let half = ScreenFade { level: 128, color };
        running.view_layers.set_fade(&mut running.renderer, half).unwrap();
        assert_eq!(look(&mut running), unfaded, "{color:?}");
    }
}

#[test]
fn a_fade_leaves_an_unfaded_layer_alone_and_reaches_a_new_layer() {
    let mut running = Running::new("[BGdef]\n", &[8]);
    let half = ScreenFade {
        level: 128,
        color: SpriteColor::BLACK,
    };
    running.view_layers.set_fade(&mut running.renderer, half).unwrap();
    let mut priorities = LayerPriorities::default();
    let renderer = &mut running.renderer;
    let image = renderer
        .create_image(ImageData::rgba8(1, 1, vec![u8::MAX; 4]).unwrap())
        .unwrap();
    let faded = running.view_layers.create_layer(renderer, &mut priorities).unwrap();
    let unfaded = running
        .view_layers
        .create_unfaded_layer(renderer, &mut priorities)
        .unwrap();
    let faded_item = renderer
        .create_sprite(SpriteSource::Image(image), SpriteInit::new(faded))
        .unwrap();
    let unfaded_item = renderer
        .create_sprite(SpriteSource::Image(image), SpriteInit::new(unfaded))
        .unwrap();
    let quads = running.quads();
    let level_of = |item: ItemId| quads.iter().find(|quad| quad.item == item).unwrap().color_mod.r;
    assert_eq!(level_of(faded_item), 0.5);
    assert_eq!(level_of(unfaded_item), 1.0);
}

#[test]
fn a_restored_state_shows_again_what_it_showed() {
    let mut running = Running::new(
        "[BGdef]\n[BG moving]\ntype = normal\nspriteno = 1,0\ntile = 1,0\nvelocity = -3,0\n",
        &[32],
    );
    for _ in 0..5 {
        running.step();
    }
    let saved = running.state.clone();
    let corners = running.shown_corners();
    for _ in 0..50 {
        running.step();
    }
    assert_ne!(running.shown_corners(), corners);
    // Roll back: one tick from the saved state, compared with one tick on
    // a state that never left it.
    running.state = saved.clone();
    running.step();
    let mut control = saved;
    control.step(&running.definition, &running.animations);
    assert_eq!(running.state, control);
    let expected = running.expected_corners(0, 32);
    assert_same_corners(&running.shown_corners(), &expected);
}

#[test]
fn elements_keep_their_order_around_a_moving_one() {
    let mut running = Running::new(
        "[BGdef]\n[BG below]\ntype = normal\nspriteno = 1,0\n\
         [BG moving]\ntype = normal\nspriteno = 1,1\nvelocity = 1,0\n\
         [BG above]\ntype = normal\nspriteno = 1,2\n",
        &[4, 8, 16],
    );
    running.step();
    let widths: Vec<f32> = running
        .quads()
        .iter()
        .map(|quad| quad.positions[1].x - quad.positions[0].x)
        .collect();
    assert_eq!(widths, vec![4.0, 8.0, 16.0], "in drawing order");
}

#[test]
fn an_animation_frame_offset_moves_its_copies() {
    let mut running = Running::new(
        "[BGdef]\n[BG spinner]\ntype = anim\nactionno = 7\nstart = 10,20\n\
         [Begin Action 7]\n1,0, 5,3, 2\n1,0, 0,0, 2\n",
        &[8],
    );
    running.step();
    assert_eq!(running.shown_corners(), vec![Vec2::new(175.0, 23.0)]);
    running.step();
    running.step();
    assert_eq!(running.shown_corners(), vec![Vec2::new(170.0, 20.0)]);
}

/// The top-left of what each frame of an 8-pixel sprite at `10,20` draws, its axis at its top
/// left, every frame shown for two ticks.
fn frame_extents(frames: &str, count: usize) -> Vec<Vec2> {
    let mut running = Running::new(
        &format!("[BGdef]\n[BG spinner]\ntype = anim\nactionno = 7\nstart = 10,20\n[Begin Action 7]\n{frames}"),
        &[8],
    );
    (0..count)
        .map(|frame| {
            // Shown from the first tick, each next frame two ticks later.
            if frame > 0 {
                running.step();
            }
            running.step();
            let quads = running.quads();
            assert_eq!(quads.len(), 1, "frame {frame}");
            quads[0].positions.iter().copied().fold(Vec2::MAX, Vec2::min)
        })
        .collect()
}

#[test]
fn a_flipped_frame_is_drawn_back_from_its_axis() {
    let extents = frame_extents("1,0, 0,0, 2\n1,0, 0,0, 2, H\n1,0, 0,0, 2, V\n1,0, 0,0, 2, HV\n", 4);
    let axis = Vec2::new(170.0, 20.0);
    assert_eq!(
        extents,
        vec![
            axis,
            axis + Vec2::new(-8.0, 0.0),
            axis + Vec2::new(0.0, -8.0),
            axis + Vec2::splat(-8.0),
        ],
        "mirrored about its axis, and moved no further"
    );
}

#[test]
fn a_negative_scale_mirrors_a_frame_as_a_flip_does_and_undoes_one() {
    let extents = frame_extents("1,0, 0,0, 2, , , -1,1\n1,0, 0,0, 2, H, , -1,1\n", 2);
    let axis = Vec2::new(170.0, 20.0);
    assert_eq!(
        extents,
        vec![axis + Vec2::new(-8.0, 0.0), axis],
        "mirrored by its scale alone, then flipped back"
    );
}

#[test]
fn a_frame_needing_fewer_copies_hides_the_spare_ones() {
    // Copies are 16 apart, each drawn to the left of its position. A frame
    // 64 wide takes more copies than one 2 wide, and those extra copies,
    // past the screen's right edge, would still reach into it if they kept
    // showing the wide frame.
    let mut running = Running::with_sprites(
        "[BGdef]\n[BG spinner]\ntype = anim\nactionno = 7\ntile = 1,0\ntilespacing = 16,0\n\
         [Begin Action 7]\n1,0, 0,0, 2\n1,1, 0,0, 2\n",
        sprite_file_with_axis(&[64, 2], |size| size),
    );
    let quad_width = |quad: &RenderQuad| quad.positions[1].x - quad.positions[0].x;
    let mut counts = Vec::new();
    for tick in 0..6 {
        running.step();
        let quads = running.quads();
        let width = if tick / 2 % 2 == 0 { 64.0 } else { 2.0 };
        assert!(
            quads.iter().all(|quad| quad_width(quad) == width),
            "tick {tick}: every copy shows the frame"
        );
        counts.push(quads.len());
    }
    assert!(counts[0] > counts[2], "fewer copies show for narrow frames: {counts:?}");
    assert_eq!(counts[0], counts[4], "and they come back: {counts:?}");
}

/// The vertices of the only mesh the engine would draw.
fn mesh_positions(running: &mut Running) -> Vec<Vec2> {
    let mut primitives = Vec::new();
    running.renderer.render_primitives_into(&mut primitives);
    primitives
        .iter()
        .find_map(|primitive| match primitive {
            RenderPrimitive::Mesh(mesh) => {
                Some(mesh.geometry.vertices().iter().map(|vertex| vertex.position).collect())
            }
            RenderPrimitive::Quad(_) => None,
        })
        .expect("a mesh")
}

#[test]
fn a_moving_parallax_floor_rewrites_its_rows_and_a_still_one_stays() {
    let moving = "[BGdef]\n[BG floor]\ntype = parallax\nspriteno = 1,0\nwidth = 400,1200\ntile = 0,0\n\
                  start = 0,100\nvelocity = -2,0\n";
    let mut running = Running::new(moving, &[8]);
    running.step();
    let before = mesh_positions(&mut running);
    running.step();
    let after = mesh_positions(&mut running);
    assert_eq!(before.len(), after.len(), "the same rows");
    assert_ne!(before, after, "that moved");

    let still = moving.replace("velocity = -2,0\n", "");
    let mut running = Running::new(&still, &[8]);
    running.step();
    let before = mesh_positions(&mut running);
    running.step();
    assert_eq!(mesh_positions(&mut running), before);
}

#[test]
fn a_parallax_floor_follows_the_zoomed_camera_height_even_where_its_look_stays() {
    // A floor that neither scrolls nor zooms, whose rows' height follows the camera's height
    // alone: a camera 25 up halves its percent, so its rows are twice as tall.
    let floor = "[BGdef]\n[BG floor]\ntype = parallax\nspriteno = 1,0\nwidth = 400,1200\ntile = 0,0\n\
                 start = 0,100\ndelta = 0,0\nzoomdelta = 0\nyscalestart = 100\nyscaledelta = 2\n";
    let camera_motion = mugen_backgrounds::CameraMotion {
        moves: true,
        zooms: true,
    };
    let mut running = Running::with_camera(floor, sprite_file(&[8]), camera_motion);
    running.step();
    let level = drawn_mesh(&mut running).expect("a mesh").0;
    let height = |vertices: &[MeshVertex]| extent(vertices).1.y - extent(vertices).0.y;
    assert_eq!(height(&level), 8.0);
    running.parallax_camera_height = -25.0;
    running.step();
    let raised = drawn_mesh(&mut running).expect("a mesh").0;
    assert_eq!(height(&raised), 16.0);
}

/// The only mesh the engine would draw: its vertices and how it blends. `None` without one.
fn drawn_mesh(running: &mut Running) -> Option<(Vec<MeshVertex>, BlendMode)> {
    let mut primitives = Vec::new();
    running.renderer.render_primitives_into(&mut primitives);
    primitives.iter().find_map(|primitive| match primitive {
        RenderPrimitive::Mesh(mesh) => Some((mesh.geometry.vertices().to_vec(), mesh.state.blend)),
        RenderPrimitive::Quad(_) => None,
    })
}

/// The quads of a parallax mesh that cover something: one per row shown.
fn shown_rows(vertices: &[MeshVertex]) -> Vec<&[MeshVertex]> {
    vertices
        .chunks(4)
        .filter(|quad| quad.iter().any(|vertex| vertex.position != quad[0].position))
        .collect()
}

/// An animated parallax floor 400 to 1200 pixels wide, whose axis is at `0,100`, playing
/// `frames` of sprites 1,0 (4 by 4) and 1,1 (8 by 8), two ticks each, run for `ticks` ticks.
fn animated_floor(keys: &str, frames: &str, ticks: usize) -> Vec<Option<(Vec<MeshVertex>, BlendMode)>> {
    animated_floor_at(keys, Vec2::new(0.0, 100.0), frames, ticks)
}

/// [`animated_floor`] with its axis at `start`.
fn animated_floor_at(keys: &str, start: Vec2, frames: &str, ticks: usize) -> Vec<Option<(Vec<MeshVertex>, BlendMode)>> {
    let floor = format!(
        "[BGdef]\n[BG floor]\ntype = parallax\n{keys}actionno = 10\nwidth = 400,1200\ntile = 0,0\n\
         start = {},{}\n[Begin Action 10]\n{frames}",
        start.x, start.y
    );
    let mut running = Running::new(&floor, &[4, 8]);
    (0..ticks)
        .map(|_| {
            running.step();
            drawn_mesh(&mut running)
        })
        .collect()
}

#[test]
fn an_animated_parallax_floor_draws_each_frame_and_nothing_for_a_blank_one() {
    let meshes = animated_floor("", "1,0, 0,0, 2\n1,1, 0,0, 2\n-1,-1, 0,0, 2\n", 7);
    let rows: Vec<_> = meshes
        .iter()
        .map(|mesh| mesh.as_ref().map(|(vertices, _)| shown_rows(vertices).len()))
        .collect();
    assert_eq!(
        rows,
        [Some(4), Some(4), Some(8), Some(8), None, None, Some(4)],
        "the first frame, the second, nothing, then the first again"
    );
    assert!(
        meshes.iter().flatten().all(|(vertices, _)| vertices.len() == 8 * 4),
        "the mesh has a quad for each row of the tallest frame, so no frame makes new geometry"
    );
}

#[test]
fn an_animated_parallax_whose_first_frame_is_blank_shows_its_next() {
    let meshes = animated_floor("", "-1,-1, 0,0, 2\n1,0, 0,0, 2\n", 3);
    assert!(meshes[0].is_none() && meshes[1].is_none());
    assert_eq!(
        meshes[2].as_ref().map(|(vertices, _)| shown_rows(vertices).len()),
        Some(4)
    );
}

/// The lowest and highest corner of what a mesh shows.
fn extent(vertices: &[MeshVertex]) -> (Vec2, Vec2) {
    let shown = shown_rows(vertices).concat();
    let positions = shown.iter().map(|vertex| vertex.position);
    (
        positions.clone().fold(Vec2::MAX, Vec2::min),
        positions.fold(Vec2::MIN, Vec2::max),
    )
}

#[test]
fn an_animated_parallax_mirrors_a_flipped_frame() {
    let meshes = animated_floor("", "1,0, 0,0, 2\n1,0, 0,0, 2, H\n1,0, 0,0, 2, V\n", 6);
    let plain = &meshes[0].as_ref().unwrap().0;
    let horizontal = &meshes[2].as_ref().unwrap().0;
    let vertical = &meshes[4].as_ref().unwrap().0;
    // A width row is placed around its middle, so the flip keeps it exactly there, moved by
    // nothing, and reverses the picture.
    for (plain, flipped) in plain.iter().zip(horizontal) {
        assert_eq!(flipped.position, plain.position);
        assert_eq!(flipped.uv, Vec2::new(1.0 - plain.uv.x, plain.uv.y));
    }
    // Four rows of 1 pixel below the axis at 100 go above it, neither moved by a shift.
    let vertical_extent = |vertices: &[MeshVertex]| {
        let (low, high) = extent(vertices);
        (low.y, high.y)
    };
    assert_eq!(vertical_extent(plain), (100.0, 104.0));
    assert_eq!(vertical_extent(vertical), (96.0, 100.0));
    let first_row = vertical.chunks(4).next().unwrap();
    assert_eq!(first_row[0].uv.y, 0.25, "the sprite's top row is upside down");
    assert_eq!(first_row[0].position.y, extent(vertical).1.y - 1.0, "and drawn lowest");
}

#[test]
fn an_animated_parallax_frame_moves_it_by_both_its_scaled_offsets() {
    // The floor's top row is 400 wide for a sprite 4 wide: each of the sprite's pixels spans 100
    // of the floor's across it.
    const TOP_ROW_STRETCH: f32 = 400.0 / 4.0;
    // Moved 1 across and 5 rows down: as the floor started 5 rows lower shows its unmoved frame,
    // then every row, top and bottom alike, slid 1 of the top row's stretched pixels across, so
    // the floor leans as it did.
    let slide = Vec2::new(TOP_ROW_STRETCH, 0.0);
    for (keys, row_height) in [("", 1.0), ("yscalestart = 50\n", 2.0)] {
        let moved = animated_floor(keys, "1,0, 0,0, 2\n1,0, 1,5, 2\n", 3);
        let moved = &moved[2].as_ref().unwrap().0;
        let lower = animated_floor_at(keys, Vec2::new(0.0, 100.0 + 5.0 * row_height), "1,0, 0,0, 2\n", 1);
        let lower = &lower[0].as_ref().unwrap().0;
        assert_eq!(shown_rows(moved).len(), 4, "{keys}");
        for (moved, lower) in moved.iter().zip(lower) {
            assert!(
                (moved.position - (lower.position + slide)).abs().max_element() < 1e-3,
                "{keys}: {moved:?} {lower:?}"
            );
            assert_eq!(moved.uv, lower.uv, "{keys}");
        }
    }
}

#[test]
fn an_animated_parallax_blends_as_each_frame_says_unless_the_element_does() {
    let blends = |keys: &str| -> Vec<BlendMode> {
        animated_floor(keys, "1,0, 0,0, 2\n1,0, 0,0, 2, ,A\n", 5)
            .into_iter()
            .map(|mesh| mesh.unwrap().1)
            .collect()
    };
    let by_frame = blends("");
    assert_ne!(by_frame[0], by_frame[2], "the additive frame adds");
    assert_eq!(by_frame[0], by_frame[4], "and the next frame doesn't");
    let by_element = blends("trans = add\n");
    assert!(by_element.iter().all(|blend| *blend == by_element[0]), "{by_element:?}");
    // A blank frame changing the blending passes it on to the next frame that shows.
    let across_blank = animated_floor("", "1,0, 0,0, 2\n-1,-1, 0,0, 2, ,A\n1,0, 0,0, 2, ,A\n", 5);
    assert!(across_blank[2].is_none());
    assert_eq!(across_blank[4].as_ref().unwrap().1, by_frame[2], "the last frame adds");
}

#[test]
fn an_animated_parallax_frame_offset_is_not_scaled_by_the_frames_own_scale() {
    // Frames twice as tall as their sprite, the second moved down by 5.
    let meshes = animated_floor("", "1,0, 0,0, 2, , , 1,2\n1,0, 0,5, 2, , , 1,2\n", 3);
    let plain = &meshes[0].as_ref().unwrap().0;
    let moved = &meshes[2].as_ref().unwrap().0;
    assert_eq!(
        extent(plain).1.y - extent(plain).0.y,
        8.0,
        "the frame's scale doubles the rows"
    );
    for (plain, moved) in plain.iter().zip(moved) {
        assert_eq!(moved.position, plain.position + Vec2::new(0.0, 5.0));
    }
}

#[test]
fn a_moving_sprite_parallax_makes_room_for_the_action_a_controller_gives_it() {
    // An Anim controller switches a sprite element to its action too, so the action's taller
    // frames make the mesh taller from the start.
    let floor = "[BGdef]\n[BG floor]\ntype = parallax\nspriteno = 1,0\nwidth = 400,1200\nid = 1\n\
                 velocity = -1,0\n[BGCtrlDef]\n[BGCtrl Taller]\ntype = Anim\nvalue = 10\ntime = 0\nctrlid = 1\n\
                 [Begin Action 10]\n1,1, 0,0, 2\n";
    let mut running = Running::new(floor, &[4, 8]);
    running.step();
    let (vertices, _) = drawn_mesh(&mut running).unwrap();
    assert_eq!(vertices.len(), 8 * 4, "a quad for each of the action's frame's 8 rows");
}

#[test]
fn the_frames_a_controller_gives_a_parallax_are_made_ahead_as_it_draws_them() {
    // Action 10 goes to a parallax, which needs all of a sprite, and to a sprite, which needs only
    // what draws.
    let text = TextFile::parse(
        "[BGdef]\n[BG floor]\ntype = parallax\nspriteno = 1,0\nwidth = 1,2\nid = 1\n\
         [BG sky]\ntype = normal\nspriteno = 1,0\nid = 2\n\
         [BGCtrlDef]\n[BGCtrl Floor]\ntype = Anim\nvalue = 10\ntime = 0\nctrlid = 1\n\
         [BGCtrl Sky]\ntype = Anim\nvalue = 11\ntime = 0\nctrlid = 2\n\
         [Begin Action 10]\n1,1, 0,0, 2\n[Begin Action 11]\n1,2, 0,0, 2\n",
    );
    let definition = BackgroundDefinition::from_text(&text, "BG", "en", SCREEN);
    let animations = AnimationFile::from_text(&text);
    let mut listed = Vec::new();
    background_pictures(&definition, &animations, |sprite, drawn| {
        listed.push((sprite, drawn.whole));
        Ok(())
    })
    .unwrap();
    let frame = |image| {
        listed
            .iter()
            .filter(|(sprite, _)| *sprite == SpriteId::new(1, image))
            .collect::<Vec<_>>()
    };
    assert_eq!(frame(1), [&(SpriteId::new(1, 1), true)]);
    assert_eq!(frame(2), [&(SpriteId::new(1, 2), false)]);
}

#[test]
fn a_flipped_parallax_tiled_across_the_screen_still_covers_its_edges() {
    let meshes = animated_floor("tile = 1,0\n", "1,0, 0,0, 2\n1,0, 0,0, 2, H\n", 3);
    for mesh in [&meshes[0], &meshes[2]] {
        let (low, high) = extent(&mesh.as_ref().unwrap().0);
        assert_eq!((low.x, high.x), (0.0, SCREEN.width as f32), "from edge to edge");
    }
}

#[test]
fn an_animated_parallax_leaves_colour_0_out_as_any_animation_does() {
    let text = TextFile::parse(
        "[BGdef]\n[BG animated]\ntype = parallax\nactionno = 10\nwidth = 1,2\n\
         [BG still]\ntype = parallax\nspriteno = 1,0\nwidth = 1,2\n",
    );
    let definition = BackgroundDefinition::from_text(&text, "BG", "en", SCREEN);
    assert_eq!(element_mask(&definition.elements[0]), ANIMATION_MASK);
    assert_eq!(element_mask(&definition.elements[1]), MaskPolicy::Opaque, "no mask key");
}

#[test]
fn sprite_ids_in_the_test_file_are_the_ones_asked_for() {
    let file = sprite_file(&[4, 8]);
    assert!(file.contains(SpriteId::new(1, 0)));
    assert!(file.contains(SpriteId::new(1, 1)));
    assert!(file.decode(SpriteId::new(1, 1)).is_ok());
}

/// The only mesh the engine would draw, whole.
pub(super) fn the_mesh(running: &mut Running) -> engine::RenderMesh {
    let mut primitives = Vec::new();
    running.renderer.render_primitives_into(&mut primitives);
    let meshes = primitives
        .into_iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Mesh(mesh) => Some(mesh),
            RenderPrimitive::Quad(_) => None,
        })
        .collect::<Vec<_>>();
    let [mesh] = <[_; 1]>::try_from(meshes).expect("one mesh");
    mesh
}

#[test]
fn a_true_color_parallax_repeats_across_only_when_tiled_and_never_down() {
    // A parallax picture tiled across is drawn repeating across, and any is always clamped
    // down: its top and bottom rows blend with nothing past them. A 2×2 PNG32 picture of two
    // rows that differ.
    let picture = WrittenTrueColorSprite {
        id: SpriteId::new(1, 0),
        width: 2,
        height: 2,
        axis: IVec2::ZERO,
        rgba: vec![255, 0, 0, 255, 0, 0, 255, 255, 0, 255, 0, 255, 0, 255, 0, 255],
    };
    let running = |keys: &str| {
        let mut running = Running::with_sprites(
            &format!("[BGdef]\n[BG floor]\ntype = parallax\nspriteno = 1,0\n{keys}"),
            sprite_file_with_true_color(&[], std::slice::from_ref(&picture)),
        );
        running.step();
        running
    };
    let floor = |keys: &str| the_mesh(&mut running(&format!("start = 0,100\n{keys}")));
    let across = MeshWrap::new(TextureWrap::Repeat, TextureWrap::ClampToEdge);
    let tiled = floor("width = 400,1200\ntile = 1,0\n");
    assert_eq!(tiled.wrap, across);
    // The copy the engine samples: bordered with the other column across, and nothing down.
    let RenderTexture::Image { snapshot, .. } = &tiled.texture else {
        panic!("true colour: {:?}", tiled.texture);
    };
    assert_eq!((snapshot.width, snapshot.height), (4, 2));
    let pixels = snapshot.pixels.read();
    let row = |y: usize| &pixels[y * 16..(y + 1) * 16];
    assert_eq!(row(0)[..4], row(0)[8..12], "left of the first column, the last");
    assert_eq!(row(0)[12..], row(0)[4..8], "right of the last column, the first");

    // Its tiling alone decides: whatever widths its rows stretch to, and wherever it is.
    for (keys, wrap) in [
        ("width = 400,1200\n", MeshWrap::CLAMP_TO_EDGE),
        ("width = 320,320\ntile = 1,0\n", across),
        ("width = 320,320\ntile = 1,0\nmask = 1\n", across),
        ("width = 320,321\ntile = 1,0\n", across),
        ("width = 400,400\n", MeshWrap::CLAMP_TO_EDGE),
        ("xscale = 1,2\n", MeshWrap::CLAMP_TO_EDGE),
        ("xscale = 1,2\ntile = 2,0\n", across),
    ] {
        assert_eq!(floor(keys).wrap, wrap, "{keys}");
    }
    // An untiled row spans its picture exactly, edge to edge.
    let once = floor("width = 400,1200\n");
    let across_rows: Vec<f32> = once.geometry.vertices().iter().map(|vertex| vertex.uv.x).collect();
    assert!(across_rows.iter().all(|u| *u == 0.0 || *u == 1.0), "{across_rows:?}");
    // A moving one keeps how it wraps as it moves.
    let mut moving = running("start = 0,100\nwidth = 320,320\ntile = 1,0\nvelocity = 1,0\n");
    let mut wraps = vec![the_mesh(&mut moving).wrap];
    for _ in 0..3 {
        moving.step();
        wraps.push(the_mesh(&mut moving).wrap);
    }
    assert!(wraps.iter().all(|wrap| *wrap == across), "{wraps:?}");
}

/// The id of an image texture, or of an index texture.
fn texture_id(texture: &RenderTexture) -> u64 {
    match texture {
        RenderTexture::Image { snapshot, .. } => snapshot.id,
        RenderTexture::Indexed { indices, .. } => indices.id,
        other => panic!("a sprite's texture: {other:?}"),
    }
}

#[test]
fn a_tiled_parallax_warms_up_the_copy_it_repeats_from() {
    // A tiled parallax repeats across. The copy repeating samples is made and uploaded with the
    // screen, so showing it makes nothing while the fight shows: under the host's upload budget a
    // new texture could wait, and the element would vanish for a frame. True-colour and paletted
    // pictures.
    let true_color = WrittenTrueColorSprite {
        id: SpriteId::new(1, 0),
        width: 2,
        height: 2,
        axis: IVec2::ZERO,
        rgba: vec![255, 0, 0, 255, 0, 0, 255, 255, 0, 255, 0, 255, 0, 255, 0, 255],
    };
    let paletted = WrittenSprite {
        id: SpriteId::new(1, 1),
        width: 2,
        height: 2,
        axis: IVec2::ZERO,
        indices: vec![1, 2, 3, 4],
    };
    for sprite in ["1,0", "1,1"] {
        let mut running = Running::with_sprites(
            &format!(
                "[BGdef]\n[BG floor]\ntype = parallax\nspriteno = {sprite}\nstart = 0,100\n\
                 width = 320,320\ntile = 1,0\nvelocity = 1,0\n"
            ),
            sprite_file_with_true_color(std::slice::from_ref(&paletted), std::slice::from_ref(&true_color)),
        );
        // The loading screen: the warm-up asks for every texture, which this render uploads.
        assert!(running.images.warm_up(&mut running.renderer), "{sprite}");
        let mut primitives = Vec::new();
        running.renderer.render_primitives_into(&mut primitives);
        let uploaded = primitives
            .iter()
            .filter_map(|primitive| match primitive {
                RenderPrimitive::Quad(quad) => Some(texture_id(&quad.texture)),
                RenderPrimitive::Mesh(_) => None,
            })
            .collect::<Vec<_>>();
        running.renderer.record_render(&engine::RenderStats::default());
        assert!(!running.images.warm_up(&mut running.renderer), "{sprite}: caught up");

        let mut wraps = Vec::new();
        for _ in 0..4 {
            running.step();
            let mesh = the_mesh(&mut running);
            let drawn = texture_id(&mesh.texture);
            assert!(
                uploaded.contains(&drawn),
                "{sprite}, {:?}: {drawn} among {uploaded:?}",
                mesh.wrap
            );
            wraps.push(mesh.wrap);
        }
        assert!(wraps.iter().all(|wrap| wrap.repeats()), "{sprite}: {wraps:?}");
    }
}

#[test]
fn a_true_color_background_sprite_is_premultiplied_and_sampled_linearly_and_a_paletted_one_isnt() {
    // Every true-colour sprite is drawn from its colours multiplied by alpha, rounded down,
    // sampled linearly; a paletted sprite stays nearest, through its palette.
    // A PNG32 sprite of partial alpha and a paletted one, at fractional places.
    let true_color = WrittenTrueColorSprite {
        id: SpriteId::new(1, 0),
        width: 2,
        height: 1,
        axis: IVec2::ZERO,
        rgba: vec![200, 100, 51, 128, 10, 20, 30, 0],
    };
    let paletted = WrittenSprite {
        id: SpriteId::new(1, 1),
        width: 2,
        height: 1,
        axis: IVec2::ZERO,
        indices: vec![1, 0],
    };
    let mut running = Running::with_sprites(
        "[BGdef]\n[BG true colour]\ntype = normal\nspriteno = 1,0\nstart = 10.25,20.5\nmask = 1\n\
         [BG paletted]\ntype = normal\nspriteno = 1,1\nstart = 30.25,20.5\nmask = 1\n",
        sprite_file_with_true_color(&[paletted], &[true_color]),
    );
    running.step();
    let quads = running.quads();
    assert_eq!(quads.len(), 2, "{quads:?}");
    let RenderTexture::Image {
        snapshot,
        filter,
        alpha,
    } = &quads[0].texture
    else {
        panic!("true colour: {:?}", quads[0].texture);
    };
    assert_eq!((*filter, *alpha), (TextureFilter::Linear, AlphaMode::Premultiplied));
    let rect = quads[0].source_rect;
    let start = ((rect.y * snapshot.width + rect.x) * 4) as usize;
    // 200 × 128 / 255 = 100.4, 100 × 128 / 255 = 50.2, 51 × 128 / 255 = 25.6: rounded down.
    // The transparent pixel is nothing, whatever colour it held.
    assert_eq!(snapshot.pixels.read()[start..start + 8], [100, 50, 25, 128, 0, 0, 0, 0]);
    assert!(
        matches!(quads[1].texture, RenderTexture::Indexed { .. }),
        "paletted, so nearest through its palette: {:?}",
        quads[1].texture
    );
}
