//! [`BackgroundElement`]: one `[<Name>BG …]` section.

use mugen_geometry::{IVec2, Rectangle, Size, Vec2};
use mugen_sprites::Blending;
use mugen_text::{TextSection, ValueSource};

use crate::window::WindowCorners;
use crate::{BackgroundKind, BackgroundLayer, Sine, Tiling, Transparency};

/// `delta` when it is missing: the element moves with the camera.
pub(crate) const FOLLOWS_CAMERA: Vec2 = Vec2::ONE;
/// `zoomdelta` when it is missing: the element zooms with the camera.
const FOLLOWS_ZOOM: f32 = 1.0;
/// `scalestart` when it is missing: the element's own size.
const UNSCALED: Vec2 = Vec2::ONE;

/// One `[<Name>BG …]` section.
#[derive(Clone, PartialEq, Debug)]
pub struct BackgroundElement {
    pub name: String,
    pub kind: BackgroundKind,
    pub id: i32,
    pub layer: BackgroundLayer,
    pub start: Vec2,
    /// How much the element follows the camera. A linked element takes the
    /// `delta` of the element it is linked to.
    pub delta: Vec2,
    /// Motion per tick.
    pub velocity: Vec2,
    pub tiling: Tiling,
    pub tile_spacing: Vec2,
    /// `None` keeps each animation frame's own blending, and draws sprites
    /// opaque.
    pub blending: Option<Blending>,
    /// Whether colour 0 is transparent.
    pub masked: bool,
    /// Where the element may be drawn, from the screen's top-left, with
    /// exclusive right and bottom edges.
    pub window: Option<Rectangle>,
    /// How much the window follows the camera.
    pub window_delta: Vec2,
    /// Positioned from the previous element that is not linked.
    pub position_link: bool,
    pub sine_x: Sine,
    pub sine_y: Sine,
    pub scale_start: Vec2,
    pub scale_delta: Vec2,
    /// How much the element follows the camera's zoom: 1 all of it, 0 none
    /// ([`BackgroundZoom`](crate::BackgroundZoom)).
    pub zoom_delta: f32,
}

impl BackgroundElement {
    /// Reads one element. Absent for a section whose `type` is missing, blank or one no type
    /// starts with: it reads as no element, and a background keeps a [`blank`](Self::blank) one
    /// in its place. A parallax without any of its width keys is read all the same
    /// ([`BackgroundKind`]). `local_size` places a `maskwindow`.
    pub fn from_section(section: &TextSection, local_size: Size) -> Option<Self> {
        let kind = BackgroundKind::from_section(section)?;
        let blending = read_blending(section);
        Some(Self {
            name: section.name().to_string(),
            kind,
            id: section.get_or_default("id"),
            layer: section.get_or_default("layerno"),
            start: section.get_or("start", Vec2::ZERO),
            delta: section.get_or("delta", FOLLOWS_CAMERA),
            velocity: section.get_or("velocity", Vec2::ZERO),
            tiling: read_tiling(section, kind),
            tile_spacing: read_tile_spacing(section, kind),
            blending,
            masked: is_masked(section, kind, blending),
            window: read_window(section, local_size),
            window_delta: section.get_or("windowdelta", Vec2::ZERO),
            position_link: section.get_or("positionlink", false),
            sine_x: section.get_or_default("sin.x"),
            sine_y: section.get_or_default("sin.y"),
            scale_start: section.get_or("scalestart", UNSCALED),
            scale_delta: section.get_or("scaledelta", Vec2::ZERO),
            zoom_delta: section.get_or("zoomdelta", FOLLOWS_ZOOM),
        })
    }
}

impl BackgroundElement {
    /// What a section that reads as no element ([`from_section`](Self::from_section)) leaves in
    /// its background's list: an element that shows nothing, with every key at its default and
    /// none of the section's read, its `id` included, so it is id 0. It counts as any other
    /// element: in the places of the list, and as what the next `positionlink` element is placed
    /// from. Follows Ikemen-GO, which keeps such a section as a blank element without reading
    /// any of its keys.
    pub fn blank(name: &str) -> Self {
        Self {
            name: name.to_string(),
            kind: BackgroundKind::Dummy,
            id: 0,
            layer: BackgroundLayer::default(),
            start: Vec2::ZERO,
            delta: FOLLOWS_CAMERA,
            velocity: Vec2::ZERO,
            tiling: Tiling::default(),
            tile_spacing: Vec2::ZERO,
            blending: None,
            masked: false,
            window: None,
            window_delta: Vec2::ZERO,
            position_link: false,
            sine_x: Sine::default(),
            sine_y: Sine::default(),
            scale_start: UNSCALED,
            scale_delta: Vec2::ZERO,
            zoom_delta: FOLLOWS_ZOOM,
        }
    }

    /// The vertical scale of a parallax's rows, in percent, the way `yscalestart` is written,
    /// with the camera `camera_height` down the stage. It keeps the sign of `yscalestart`.
    /// `None` for other kinds of element.
    ///
    /// `camera_height` is the camera's height as Ikemen-GO changes this scale by it: in the
    /// stage's coordinates, multiplied by how far the view zooms, a character's `Zoom` close-up
    /// included. Where the element scrolls to doesn't follow that zoom.
    pub fn parallax_vertical_scale(&self, camera_height: f32) -> Option<f32> {
        let BackgroundKind::Parallax {
            vertical_scale_start,
            vertical_scale_delta,
            ..
        } = self.kind
        else {
            return None;
        };
        let percent = vertical_scale_start + vertical_scale_delta * camera_height;
        Some(if vertical_scale_start * percent < 0.0 {
            -percent
        } else {
            percent
        })
    }
}

/// Whether the element at `index` is placed from the element it is linked to: the last one
/// before it that isn't linked. The first element has nothing to link to, so it places itself,
/// whatever its `positionlink` says. Follows Ikemen-GO.
pub(crate) fn is_linked(index: usize, element: &BackgroundElement) -> bool {
    index > 0 && element.position_link
}

/// `trans`, with the weights of `alpha` for an addition: `add`, `add1` and `addalpha` each start
/// from their own weights, and `alpha` writes over them a part at a time. Read alike by every
/// element and every file's version ([`Transparency`]).
fn read_blending(section: &TextSection) -> Option<Blending> {
    let transparency: Transparency = section.get_or_default("trans");
    transparency.blending(section.get_or("alpha", transparency.default_alpha()))
}

/// `tilespacing`, in whole numbers, a missing part 0. A parallax doesn't read it: its copies are
/// its sprite's width apart. Follows Ikemen-GO, as the documentation says for parallax.
fn read_tile_spacing(section: &TextSection, kind: BackgroundKind) -> Vec2 {
    match kind {
        BackgroundKind::Parallax { .. } => Vec2::ZERO,
        _ => section.get_or("tilespacing", IVec2::ZERO).as_vec2(),
    }
}

/// A parallax element is only tiled horizontally.
fn read_tiling(section: &TextSection, kind: BackgroundKind) -> Tiling {
    let tiling = section.get_or_default::<Tiling>("tile");
    match kind {
        BackgroundKind::Parallax { .. } => tiling.horizontal_only(),
        _ => tiling,
    }
}

/// Elements that play an action are always masked, an animated parallax among them: its `mask`
/// isn't read, as the documentation says of animated elements and as Ikemen-GO reads `mask` only
/// for an element without an action. Otherwise `mask` decides, and without it an element that
/// blends is masked.
fn is_masked(section: &TextSection, kind: BackgroundKind, blending: Option<Blending>) -> bool {
    if kind.action().is_some() {
        return true;
    }
    let blends = !matches!(blending, None | Some(Blending::None));
    section.get_or("mask", blends)
}

/// `maskwindow` wins over `window`.
fn read_window(section: &TextSection, local_size: Size) -> Option<Rectangle> {
    if let Some(corners) = section.get::<WindowCorners>("maskwindow") {
        return Some(corners.measured_from_top_centre(local_size));
    }
    section
        .get::<WindowCorners>("window")
        .map(WindowCorners::measured_from_top_left)
}
