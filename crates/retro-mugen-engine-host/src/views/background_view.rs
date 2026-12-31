//! [`BackgroundView`]: the engine items of one layer (back or front) of a
//! background.
//!
//! Still elements are set up once on a layer they share, which the engine
//! keeps cached. Each element that changes gets a layer of its own, so its
//! changes rebuild nothing else, and moving it costs one layer transform.

use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_animations::{Animation, AnimationFile};
use mugen_backgrounds::{
    BackgroundControllerKind, BackgroundDefinition, BackgroundElement, BackgroundElementState, BackgroundKind,
    BackgroundLayer, BackgroundState, BackgroundZoom, CameraMotion,
};
use mugen_geometry::{CoordinateSpace, Rectangle, Vec2};
use mugen_sprites::{SpriteFile, SpriteId};

use crate::images::{ScreenImages, SpriteUse};
use crate::views::background::copy_plan::{element_use, ANIMATION_MASK};
use crate::views::background::moving_sprite::MovingSprite;
use crate::views::background::parallax::MovingParallax;
use crate::views::background::still_layer::StillLayer;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::view_layers::ViewLayers;

/// A background and what it is drawn with.
pub(crate) struct BackgroundSource<'a> {
    pub(crate) definition: &'a BackgroundDefinition,
    pub(crate) sprites: &'a Arc<SpriteFile>,
    pub(crate) animations: &'a AnimationFile,
    pub(crate) space: CoordinateSpace,
    /// What the output shows, in output pixels. Tile copies outside it are
    /// not made.
    pub(crate) viewport: Rectangle,
    /// Where the camera is, in the elements' coordinates. Only a stage has one
    /// that isn't at zero.
    pub(crate) camera: Vec2,
    /// Where the camera is down the stage for a parallax's vertical scale: its height in the
    /// stage's coordinates times how far the view zooms
    /// ([`BackgroundElement::parallax_vertical_scale`]). Only a stage has one that isn't zero.
    pub(crate) parallax_camera_height: f32,
    /// What the camera can do while this shows: only a stage's moves, and zooms.
    pub(crate) camera_motion: CameraMotion,
    /// How far the camera zooms the elements now.
    pub(crate) zoom: BackgroundZoom,
}

impl BackgroundSource<'_> {
    /// What `element` shows with the camera where it is, zoomed.
    pub(crate) fn look(
        &self,
        element: &BackgroundElement,
        state: &BackgroundElementState,
    ) -> Option<mugen_backgrounds::ElementLook> {
        state
            .look(element, self.animations, self.camera)
            .map(|look| look.zoomed(element, &self.zoom))
    }
}

/// What the output shows of a coordinate space, in output pixels.
pub(crate) fn viewport(space: &CoordinateSpace) -> Rectangle {
    Rectangle::from_position_and_size(space.offset, space.size())
}

/// An element that can change, by what it shows.
enum MovingElement {
    Sprite(MovingSprite),
    Parallax(MovingParallax),
}

/// One layer of a background.
pub(crate) struct BackgroundView {
    /// The elements that can change. Still ones need no looking after.
    elements: Vec<IndexedElement>,
    /// The layers of still elements, which move only when the whole background does.
    still_layers: Vec<LayerId>,
    /// How far the whole background is moved, in output pixels, as last applied.
    shift: Vec2,
}

struct IndexedElement {
    /// Its place in the definition and the state.
    index: usize,
    view: MovingElement,
}

impl BackgroundView {
    /// Makes the items of the elements on `which`, in drawing order, from
    /// a state just started: still elements look the same at every tick.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        source: &BackgroundSource,
        which: BackgroundLayer,
    ) -> anyhow::Result<Self> {
        let state = BackgroundState::new(source.definition);
        let motions = source.definition.motions(source.animations, source.camera_motion);
        let mut still_layer: Option<StillLayer> = None;
        let mut view = Self {
            elements: Vec::new(),
            still_layers: Vec::new(),
            shift: Vec2::ZERO,
        };
        for (index, element) in source.definition.elements.iter().enumerate() {
            if element.layer != which {
                continue;
            }
            let Some(look) = source.look(element, &state.elements()[index]) else {
                continue;
            };
            if motions[index].is_still() {
                if !look.shown {
                    continue;
                }
                let layer = match &mut still_layer {
                    Some(layer) => layer,
                    None => {
                        let layer = view_layers.create_layer(renderer, priorities)?;
                        view.still_layers.push(layer);
                        still_layer.insert(StillLayer::new(layer))
                    }
                };
                layer.add(renderer, images, source, element, &look)?;
                continue;
            }
            // A moving element goes between what is drawn before and after
            // it, so the next still element needs a layer above it.
            still_layer = None;
            let moving = match element.kind {
                BackgroundKind::Parallax { .. } => MovingParallax::create(
                    renderer,
                    images,
                    view_layers,
                    priorities,
                    source,
                    index,
                    element,
                    &look,
                    motions[index].clips_move,
                )?
                .map(MovingElement::Parallax),
                _ => MovingSprite::create(
                    renderer,
                    images,
                    view_layers,
                    priorities,
                    source,
                    element,
                    motions[index].clips_move,
                )?
                .map(MovingElement::Sprite),
            };
            if let Some(moving) = moving {
                view.elements.push(IndexedElement { index, view: moving });
            }
        }
        view.update(renderer, images, source, &state)?;
        Ok(view)
    }

    /// Moves the whole background by `shift`, in output pixels: a fight's shake. Each element
    /// keeps moving as it does, from there.
    pub(crate) fn shift(&mut self, renderer: &mut Renderer, shift: Vec2) -> anyhow::Result<()> {
        if self.shift == shift {
            return Ok(());
        }
        self.shift = shift;
        for layer in &self.still_layers {
            renderer.set_layer_transform(*layer, Transform2D::translation(shift))?;
        }
        for IndexedElement { view, .. } in &mut self.elements {
            match view {
                MovingElement::Sprite(sprite) => sprite.shift(renderer, shift)?,
                MovingElement::Parallax(parallax) => parallax.shift(renderer, shift)?,
            }
        }
        Ok(())
    }

    /// Shows or hides every element: state code's `NoBG` and `NoFG` hide a layer of the stage
    /// while they are asserted. Each element's own visibility, from its look, stays on its
    /// items, so this only switches its layers.
    pub(crate) fn set_shown(&self, renderer: &mut Renderer, shown: bool) -> anyhow::Result<()> {
        for layer in &self.still_layers {
            renderer.set_layer_visible(*layer, shown)?;
        }
        for IndexedElement { view, .. } in &self.elements {
            let layer = match view {
                MovingElement::Sprite(sprite) => sprite.layer(),
                MovingElement::Parallax(parallax) => parallax.layer(),
            };
            renderer.set_layer_visible(layer, shown)?;
        }
        Ok(())
    }

    /// Changes the items of the elements whose look changed.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        source: &BackgroundSource,
        state: &BackgroundState,
    ) -> anyhow::Result<()> {
        for IndexedElement { index, view } in &mut self.elements {
            let element = &source.definition.elements[*index];
            let Some(look) = source.look(element, &state.elements()[*index]) else {
                continue;
            };
            match view {
                MovingElement::Sprite(sprite) => sprite.update(renderer, images, source, element, look)?,
                MovingElement::Parallax(parallax) => parallax.update(renderer, images, source, element, look)?,
            }
        }
        Ok(())
    }
}

/// Makes every image a background can show (its sprites and every frame of
/// its animations), so none is decoded while it shows.
pub(crate) fn prepare_background(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    definition: &BackgroundDefinition,
    sprites: &Arc<SpriteFile>,
    animations: &AnimationFile,
) -> anyhow::Result<()> {
    background_pictures(definition, animations, |sprite, drawn| {
        images.prepare(renderer, sprites, sprite, drawn)
    })
}

/// Calls `each` with every sprite a background can show, its sprites and every frame of its
/// animations, and how it is drawn. A sprite can come more than once.
pub(crate) fn background_pictures(
    definition: &BackgroundDefinition,
    animations: &AnimationFile,
    mut each: impl FnMut(SpriteId, SpriteUse) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    for element in &definition.elements {
        element_pictures(element, animations, &mut each)?;
    }
    // An `Anim` controller can switch an element to another action.
    for controller in &definition.controllers {
        let BackgroundControllerKind::Animation(action) = controller.kind else {
            continue;
        };
        let Some(animation) = animations.get(action) else {
            continue;
        };
        for target in controller
            .targets
            .iter()
            .filter_map(|&target| definition.elements.get(target))
        {
            match target.kind {
                BackgroundKind::Parallax { .. } => {
                    for sprite in animation.sprites() {
                        each(sprite, element_use(target))?;
                    }
                }
                _ => animation_pictures(animation, &mut each)?,
            }
        }
    }
    Ok(())
}

fn element_pictures(
    element: &BackgroundElement,
    animations: &AnimationFile,
    each: &mut impl FnMut(SpriteId, SpriteUse) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    if let Some(sprite) = element.kind.still_sprite() {
        return each(sprite, element_use(element));
    }
    // An animated parallax's frames leave colour 0 out as any animation's do.
    match element.kind.action().and_then(|action| animations.get(action)) {
        Some(animation) => animation
            .sprites()
            .try_for_each(|sprite| each(sprite, element_use(element))),
        None => Ok(()),
    }
}

/// Makes the image of every frame of an animation, all there is room for.
pub(crate) fn prepare_animation(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    sprites: &Arc<SpriteFile>,
    animation: &Animation,
) -> anyhow::Result<()> {
    animation_pictures(animation, &mut |sprite, drawn| {
        images.prepare(renderer, sprites, sprite, drawn)
    })
}

/// Calls `each` with the sprite of every frame of an animation, drawn as an item of its own.
pub(crate) fn animation_pictures(
    animation: &Animation,
    each: &mut impl FnMut(SpriteId, SpriteUse) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    for sprite in animation.sprites() {
        each(sprite, ANIMATION_MASK.into())?;
    }
    Ok(())
}
