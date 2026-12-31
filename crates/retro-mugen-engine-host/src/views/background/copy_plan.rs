//! [`CopyPlan`]: how the copies of a sprite element are drawn, whether they
//! are set up once or follow a moving element.

use engine::prelude::*;
use engine::Renderer;
use mugen_backgrounds::{sprite_bounds, BackgroundElement, BackgroundKind, ElementLook, TileArea};
use mugen_geometry::{Rectangle, Size};

use crate::images::{blend_mode, layer_clip, SpriteTexture, SpriteUse};
use crate::views::background::parallax::may_repeat_across;
use crate::views::background_view::BackgroundSource;
use crate::views::sprite_turn::turn_radians;

/// Animation frames always leave colour 0 out.
pub(crate) const ANIMATION_MASK: MaskPolicy = MaskPolicy::Index0Transparent;

/// Whether an element's sprite leaves colour 0 out: always for an element that plays an
/// action, an animated parallax too, else as its `mask` key says.
pub(crate) fn element_mask(element: &BackgroundElement) -> MaskPolicy {
    if element.kind.action().is_some() {
        ANIMATION_MASK
    } else if element.masked {
        MaskPolicy::Index0Transparent
    } else {
        MaskPolicy::Opaque
    }
}

/// How an element's sprite is drawn: a parallax's by a mesh that places the sprite's rows and
/// can repeat them, which needs all of the sprite.
pub(crate) fn element_use(element: &BackgroundElement) -> SpriteUse {
    let mask = element_mask(element);
    match element.kind {
        BackgroundKind::Parallax { .. } => SpriteUse::whole(mask, may_repeat_across(element)),
        _ => mask.into(),
    }
}

/// Where an element may show, in output pixels: its window, or `None` without one.
///
/// The window moves against the camera as far as `windowdelta` says, is zoomed as the element is,
/// and is placed on the output. A window is written from the screen's left, and the elements from
/// its middle, so across it is measured from the middle while it is zoomed: it grows about the
/// zoom's centre as the elements do. Its top-left corner is then rounded down to whole output
/// pixels, and its size is measured from that corner to the far edge, rounded down too, so a
/// window never gains or loses a pixel for where it is: each edge ends up rounded down. A stage's
/// window is scaled across and down as its elements are, by `xscale` and `yscale`. Follows
/// Ikemen-GO.
pub(crate) fn element_window(element: &BackgroundElement, source: &BackgroundSource) -> Option<Rectangle> {
    let window = element.window?;
    let moved = window.translated(-element.window_delta * source.camera);
    let left_to_middle = Vec2::new(source.space.local.width as f32 / 2.0, 0.0);
    let zoomed = source
        .zoom
        .window(element, moved.translated(-left_to_middle))
        .translated(left_to_middle);
    let top_left = source.space.to_output(zoomed.position());
    let bottom_right = source.space.to_output(Vec2::new(zoomed.right, zoomed.bottom));
    Some(Rectangle::new(
        top_left.x.floor(),
        top_left.y.floor(),
        bottom_right.x.floor(),
        bottom_right.y.floor(),
    ))
}

/// The clip of a moving element's layer, which follows its window when the window moves.
#[derive(Default)]
pub(crate) struct LayerWindow {
    /// The window last applied, in output pixels: `None` before the first, `Some(None)` for an
    /// element with no window.
    applied: Option<Option<Rectangle>>,
    /// Whether the window applied has room for anything to show.
    shows: bool,
}

/// What following a window found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WindowFollowed {
    /// Whether the window has room for anything to show.
    pub(crate) shows: bool,
    /// Whether it moved since it was last followed, so what shows within it may change.
    pub(crate) moved: bool,
}

impl LayerWindow {
    /// Clips `layer` to `element`'s window as it is now, if it moved since.
    pub(crate) fn follow(
        &mut self,
        renderer: &mut Renderer,
        layer: LayerId,
        element: &BackgroundElement,
        source: &BackgroundSource,
    ) -> anyhow::Result<WindowFollowed> {
        let window = element_window(element, source);
        if self.applied == Some(window) {
            return Ok(WindowFollowed {
                shows: self.shows,
                moved: false,
            });
        }
        self.applied = Some(window);
        self.shows = match window {
            None => true,
            Some(window) => match layer_clip(window)? {
                Some(clip) => {
                    renderer.set_layer_clip(layer, clip)?;
                    true
                }
                None => false,
            },
        };
        Ok(WindowFollowed {
            shows: self.shows,
            moved: true,
        })
    }
}

/// Where an element's copies can show: the viewport, within its window.
fn visible_area(viewport: Rectangle, window: Option<Rectangle>) -> Rectangle {
    match window {
        Some(window) => Rectangle::new(
            viewport.left.max(window.left),
            viewport.top.max(window.top),
            viewport.right.min(window.right),
            viewport.bottom.min(window.bottom),
        ),
        None => viewport,
    }
}

/// A scale with the sign of a flip, as the engine applies it.
fn flipped(scale: Vec2, horizontal: bool, vertical: bool) -> Vec2 {
    Vec2::new(
        if horizontal { -scale.x } else { scale.x },
        if vertical { -scale.y } else { scale.y },
    )
}

/// How an element's look turns into copies of its sprite.
pub(crate) struct CopyPlan {
    /// The sprite's size, when copies are spaced by it. An animation's
    /// copies are spaced by `tilespacing` alone, since frames differ.
    pub(crate) spacing_size: Option<Size>,
    /// The size each copy is drawn at.
    pub(crate) draw_scale: Vec2,
    /// The animation frame's offset, in output pixels.
    pub(crate) offset: Vec2,
    pub(crate) area: TileArea,
}

impl CopyPlan {
    pub(crate) fn new(
        element: &BackgroundElement,
        look: &ElementLook,
        texture: &SpriteTexture,
        source: &BackgroundSource,
    ) -> Self {
        // A stage's `xscale` and `yscale` scale it on each axis by its own: its copies' sizes,
        // where they go, how far apart they are and their frame's offset. Follows Ikemen-GO.
        let scale = source.space.scale_per_axis();
        let picture = &look.picture;
        let size = Size::new(texture.size.x as u32, texture.size.y as u32);
        let draw_scale = scale * picture.scale;
        // An animation frame's offset is scaled by the element's own scale and the zoom, which
        // `element_scale` holds, and not by the frame's own scale. Each copy goes where it is
        // placed, flipped or not, paletted or true-colour alike. Follows Ikemen-GO.
        let offset = look.placement.frame_offset * look.placement.element_scale * scale;
        let bounds = sprite_bounds(
            size,
            texture.axis,
            flipped(draw_scale, picture.flip.horizontal, picture.flip.vertical),
            picture.angle,
        );
        let animated = matches!(element.kind, BackgroundKind::Animated { .. });
        Self {
            spacing_size: (!animated).then_some(size),
            draw_scale,
            offset,
            area: TileArea {
                position: source.space.centered_to_output(look.placement.position),
                copy_bounds: bounds.translated(offset),
                visible: visible_area(source.viewport, element_window(element, source)),
            },
        }
    }

    /// A copy at `position` (its axis, without the frame's offset), as a
    /// new item's starting values.
    pub(crate) fn sprite_init(
        &self,
        layer: LayerId,
        look: &ElementLook,
        texture: &SpriteTexture,
        position: Vec2,
    ) -> SpriteInit {
        SpriteInit::new(layer)
            .position(position)
            .scale(self.draw_scale)
            .rotation(turn_radians(look.picture.angle))
            .origin(texture.origin())
            .flip_h(look.picture.flip.horizontal)
            .flip_v(look.picture.flip.vertical)
            .blend(blend_mode(look.picture.blending))
    }
}
