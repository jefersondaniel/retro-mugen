//! [`ElementLook`]: what an element shows, for presentation to compare
//! from one frame to the next.

use mugen_animations::{AnimationFile, Flip};
use mugen_geometry::Vec2;
use mugen_sprites::{Blending, SpriteId};

use crate::state::NO_ACTION;
use crate::{BackgroundElement, BackgroundElementState, BackgroundKind, BackgroundLayer};

/// What an element shows this tick. It leaves out counters that change
/// without changing the picture, so two equal looks draw the same, except for what follows the
/// camera alone: a window moved by `windowdelta` and a parallax's `yscaledelta`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ElementLook {
    /// Whether the element is enabled and visible.
    pub shown: bool,
    pub placement: ElementPlacement,
    pub picture: ElementPicture,
}

/// Where an element is drawn, in content coordinates (`x` from the
/// horizontal centre). A change only moves the element.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ElementPlacement {
    pub position: Vec2,
    /// The animation frame's offset; zero for a sprite.
    pub frame_offset: Vec2,
    /// The element's own scale, without its frame's: what a parallax's frame offset is scaled
    /// by.
    pub element_scale: Vec2,
}

/// What every copy of an element shows. A change redraws its copies.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ElementPicture {
    pub sprite: SpriteId,
    pub flip: Flip,
    /// In degrees.
    pub angle: f32,
    /// The element's scale times the animation frame's.
    pub scale: Vec2,
    pub blending: Blending,
}

impl BackgroundElementState {
    /// What the element shows with the camera at `camera`, in content
    /// coordinates. The state doesn't hold where the camera is, so a state and a
    /// camera can be saved and restored apart. `None` when it can never show
    /// anything: a dummy, an element on a hidden layer, or an action that doesn't
    /// exist.
    ///
    /// The camera moves the element by its `delta`, and adds `scaledelta` to its scale for each
    /// unit it moves it, a linked element going by the `delta` it takes from its link. A
    /// sprite element that an `Anim` gave an action shows that action instead. Follows
    /// Ikemen-GO.
    pub fn look(&self, element: &BackgroundElement, animations: &AnimationFile, camera: Vec2) -> Option<ElementLook> {
        if element.layer == BackgroundLayer::Hidden {
            return None;
        }
        let shown = self.enabled && self.visible;
        let scroll = element.delta * camera;
        let position = self.position - scroll;
        let scale = self.scale + element.scale_delta * scroll;
        let sprite_look = |sprite: SpriteId| ElementLook {
            shown,
            placement: ElementPlacement {
                position,
                frame_offset: Vec2::ZERO,
                element_scale: scale,
            },
            picture: ElementPicture {
                sprite,
                flip: Flip::default(),
                angle: 0.0,
                scale,
                blending: element.blending.unwrap_or(Blending::None),
            },
        };
        if let Some(sprite) = element.kind.still_sprite().filter(|_| self.action == NO_ACTION) {
            return Some(sprite_look(sprite));
        }
        match element.kind {
            // An animated parallax draws its frames row by row.
            BackgroundKind::Normal { .. } | BackgroundKind::Animated { .. } | BackgroundKind::Parallax { .. } => {
                let frame = self.animation.frame(animations.get(self.action)?);
                Some(ElementLook {
                    shown,
                    placement: ElementPlacement {
                        position,
                        frame_offset: frame.offset,
                        element_scale: scale,
                    },
                    picture: ElementPicture {
                        sprite: frame.sprite,
                        flip: frame.flip,
                        angle: frame.angle,
                        scale: scale * frame.scale,
                        blending: element.blending.unwrap_or(frame.blending),
                    },
                })
            }
            BackgroundKind::Dummy => None,
        }
    }
}
