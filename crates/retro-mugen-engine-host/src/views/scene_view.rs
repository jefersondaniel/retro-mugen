//! [`SceneView`]: one scene of a storyboard: its background and its layers, which show
//! an animation or write a text.

use engine::prelude::*;
use engine::Renderer;
use mugen_animations::AnimationFrame;
use mugen_backgrounds::{BackgroundLayer, BackgroundState};
use mugen_geometry::{CoordinateSpace, Rectangle};
use mugen_screens::{SceneDefinition, SceneLayer, ScreenFade, StoryboardState};
use retro_mugen_game::Storyboard;

use crate::images::{blend_mode, layer_clip, BoundSpriteFile, ScreenImages};
use crate::views::background::copy_plan::ANIMATION_MASK;
use crate::views::background_view::{BackgroundSource, BackgroundView};
use crate::views::draw_layer::DrawLayer;
use crate::views::fade_cover_view::FadeCoverView;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::sprite_turn::turn_radians;
use crate::views::text::{screen_pixel_shift, TextLine};
use crate::views::view_layers::ViewLayers;

/// A scene's background, drawn in two parts around its layers.
struct SceneBackground {
    back: BackgroundView,
    front: BackgroundView,
}

/// The depths of a scene layer's items on the scene's engine layer: layer `n` draws from
/// `n` times this, with room for one item per line of its text.
const DEPTHS_PER_SCENE_LAYER: i32 = 1 << 10;

/// How far a storyboard frame flipped on an axis moves past its written offset along it, in the
/// scene's pixels: one pixel right when flipped by its `H`, one down when flipped by its `V`.
/// Follows Ikemen-GO, which gives storyboard frames flipped by their `H` or `V` this extra pixel
/// of offset, and no other animations.
const FLIPPED_FRAME_SHIFT: f32 = 1.0;

/// Where a storyboard frame is placed from its layer's position, in the scene's pixels: its
/// written offset, and one more pixel along each axis it is flipped on.
fn placed_frame_offset(frame: AnimationFrame) -> Vec2 {
    let shift = |flipped: bool| if flipped { FLIPPED_FRAME_SHIFT } else { 0.0 };
    frame.offset + Vec2::new(shift(frame.flip.horizontal), shift(frame.flip.vertical))
}

/// A scene layer's sprite, made the first time it shows.
struct AnimationLayerView {
    item: Option<ItemId>,
    applied: Option<Option<AnimationFrame>>,
}

/// A scene layer's text, written as it shows.
struct TextLayerView {
    line: TextLine,
    /// Where its items go.
    depths: DrawLayer,
    /// What it shows: `None` while it doesn't.
    applied: Option<Option<String>>,
}

/// A layer of a scene: a picture, or a text, kept apart as a text's line is much the larger, or
/// both, the text over the picture.
enum SceneLayerView {
    Animation(AnimationLayerView),
    Text(Box<TextLayerView>),
    AnimationAndText(AnimationLayerView, Box<TextLayerView>),
}

impl SceneLayerView {
    fn animation(&mut self) -> Option<&mut AnimationLayerView> {
        match self {
            SceneLayerView::Animation(view) | SceneLayerView::AnimationAndText(view, _) => Some(view),
            SceneLayerView::Text(_) => None,
        }
    }

    fn text(&mut self) -> Option<&mut TextLayerView> {
        match self {
            SceneLayerView::Text(view) | SceneLayerView::AnimationAndText(_, view) => Some(view),
            SceneLayerView::Animation(_) => None,
        }
    }
}

/// How far above its layer's first depth a layer's text starts, so that a layer showing both an
/// animation and a text writes the text over the picture, as Ikemen-GO draws them.
const TEXT_ABOVE_ANIMATION: i32 = 1;

pub(crate) struct SceneView {
    view_layers: ViewLayers,
    /// What scene layers are drawn on. `None` when the scene's window is
    /// empty, so they can never show.
    layer: Option<LayerId>,
    background: Option<SceneBackground>,
    layers: Vec<SceneLayerView>,
    /// Over everything else of the scene. `None` when its fades all go through black.
    fade_cover: Option<FadeCoverView>,
    /// The storyboard's sprite file, which its layers' animations draw from, found once.
    storyboard_sprites: BoundSpriteFile,
}

/// What a scene is drawn with, besides its definition.
pub(crate) struct SceneContext<'a> {
    pub(crate) storyboard: &'a Storyboard,
    pub(crate) space: CoordinateSpace,
    pub(crate) viewport: Rectangle,
}

impl SceneContext<'_> {
    fn background_source<'a>(&'a self, scene: &'a SceneDefinition) -> Option<BackgroundSource<'a>> {
        scene.background.as_ref().map(|definition| BackgroundSource {
            definition,
            sprites: self.storyboard.background_sprites_of(scene),
            animations: &self.storyboard.definition.animations,
            space: self.space,
            viewport: self.viewport,
            camera: Vec2::ZERO,
            parallax_camera_height: 0.0,
            camera_motion: mugen_backgrounds::CameraMotion::STILL,
            zoom: mugen_backgrounds::BackgroundZoom::NONE,
        })
    }
}

impl SceneView {
    /// Makes a scene's layers and items, drawing from `images`, the scene's, made already.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        priorities: &mut LayerPriorities,
        context: &SceneContext,
        scene: &SceneDefinition,
    ) -> anyhow::Result<Self> {
        let mut view_layers = ViewLayers::new();
        view_layers.set_visible(renderer, true)?;
        let source = context.background_source(scene);
        let back = match &source {
            Some(source) => Some(BackgroundView::create(
                renderer,
                images,
                &mut view_layers,
                priorities,
                source,
                BackgroundLayer::Back,
            )?),
            None => None,
        };
        let clip = match scene.window {
            Some(window) => layer_clip(Rectangle::from_position_and_size(
                context.space.to_output(window.position()),
                window.size() * context.space.scale,
            ))?
            .map(Some),
            None => Some(None),
        };
        let layer = match clip {
            Some(clip) => {
                let layer = view_layers.create_layer(renderer, priorities)?;
                if let Some(clip) = clip {
                    renderer.set_layer_clip(layer, clip)?;
                }
                Some(layer)
            }
            None => None,
        };
        let layers = scene
            .layers
            .iter()
            .enumerate()
            .map(|(index, definition)| {
                let animation = || AnimationLayerView {
                    item: None,
                    applied: None,
                };
                match (definition.text(), layer) {
                    (Some(text), Some(layer)) => {
                        let text = Box::new(TextLayerView {
                            line: TextLine::new(
                                text.font,
                                context.space.to_output(scene.layer_all_position + definition.offset),
                                Vec2::splat(context.space.scale),
                                screen_pixel_shift(&context.space),
                            ),
                            depths: DrawLayer::at_depth(
                                layer,
                                index as i32 * DEPTHS_PER_SCENE_LAYER + TEXT_ABOVE_ANIMATION,
                            ),
                            applied: None,
                        });
                        match definition.animation() {
                            Some(_) => SceneLayerView::AnimationAndText(animation(), text),
                            None => SceneLayerView::Text(text),
                        }
                    }
                    _ => SceneLayerView::Animation(animation()),
                }
            })
            .collect();
        let front = match &source {
            Some(source) => Some(BackgroundView::create(
                renderer,
                images,
                &mut view_layers,
                priorities,
                source,
                BackgroundLayer::Front,
            )?),
            None => None,
        };
        let background = match (back, front) {
            (Some(back), Some(front)) => Some(SceneBackground { back, front }),
            _ => None,
        };
        // The last layer made, so over all of the scene's.
        let fade_cover = match FadeCoverView::is_needed_by(scene) {
            true => Some(FadeCoverView::create(
                renderer,
                images,
                &mut view_layers,
                priorities,
                context.viewport,
            )?),
            false => None,
        };
        Ok(Self {
            view_layers,
            layer,
            background,
            layers,
            fade_cover,
            storyboard_sprites: images.bind(&context.storyboard.sprites),
        })
    }

    pub(crate) fn set_fade(&mut self, renderer: &mut Renderer, fade: ScreenFade) -> anyhow::Result<()> {
        if let Some(cover) = &mut self.fade_cover {
            cover.set_fade(renderer, fade)?;
        }
        self.view_layers.set_fade(renderer, fade)
    }

    pub(crate) fn set_visible(&mut self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        self.view_layers.set_visible(renderer, visible)
    }

    /// Changes what differs from the last frame shown: its pictures from `images`, the scene's,
    /// and its texts from `texts`, the storyboard's.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        texts: &mut ScreenImages,
        context: &SceneContext,
        scene: &SceneDefinition,
        state: &StoryboardState,
    ) -> anyhow::Result<()> {
        let source = context.background_source(scene);
        let background_state: Option<&BackgroundState> = state.background.as_ref();
        if let (Some(view), Some(source), Some(background_state)) = (&mut self.background, &source, background_state) {
            view.back.update(renderer, images, source, background_state)?;
        }
        if let Some(layer) = self.layer {
            for (index, (definition, layer_state)) in scene.layers.iter().zip(&state.layers).enumerate() {
                if let Some(text) = definition.text() {
                    self.update_text(renderer, texts, context, index, layer_state.text_look(text))?;
                    if definition.animation().is_none() {
                        continue;
                    }
                }
                let frame = definition
                    .animation()
                    .and_then(|action| context.storyboard.definition.animations.get(action))
                    .and_then(|animation| layer_state.look(animation));
                self.update_layer(renderer, images, context, scene, definition, layer, index, frame)?;
            }
        }
        if let (Some(view), Some(source), Some(background_state)) = (&mut self.background, &source, background_state) {
            view.front.update(renderer, images, source, background_state)?;
        }
        Ok(())
    }

    /// Writes what a text layer shows, `None` while it shows nothing.
    fn update_text(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        context: &SceneContext,
        index: usize,
        shown: Option<&str>,
    ) -> anyhow::Result<()> {
        let Some(view) = self.layers[index].text() else {
            return Ok(());
        };
        if view.applied.as_ref().map(Option::as_deref) == Some(shown) {
            return view
                .line
                .write_waiting(renderer, images, &mut view.depths, &context.storyboard.fonts);
        }
        view.applied = Some(shown.map(str::to_string));
        view.line.set_visible(renderer, shown.is_some())?;
        if let Some(text) = shown {
            view.line
                .set_text(renderer, images, &mut view.depths, &context.storyboard.fonts, text)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn update_layer(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        context: &SceneContext,
        scene: &SceneDefinition,
        definition: &SceneLayer,
        layer: LayerId,
        index: usize,
        frame: Option<AnimationFrame>,
    ) -> anyhow::Result<()> {
        let Some(view) = self.layers[index].animation() else {
            return Ok(());
        };
        if view.applied == Some(frame) {
            return Ok(());
        }
        view.applied = Some(frame);
        let texture = match frame {
            Some(frame) => images.bound_sprite(renderer, self.storyboard_sprites, frame.sprite, ANIMATION_MASK)?,
            None => None,
        };
        let (Some(frame), Some(texture)) = (frame, texture) else {
            if let Some(item) = view.item {
                renderer.update_sprite(item, SpriteMutation::new().visible(false))?;
            }
            return Ok(());
        };
        let space = context.space;
        // Where the frame is placed, paletted or true-colour alike. Follows Ikemen-GO.
        let position = space.to_output(scene.layer_all_position + definition.offset + placed_frame_offset(frame));
        let scale = Vec2::splat(space.scale) * frame.scale;
        let rotation = turn_radians(frame.angle);
        let blend = blend_mode(frame.blending);
        match view.item {
            Some(item) => renderer.update_sprite(
                item,
                SpriteMutation::new()
                    .source(texture.source.sprite())
                    .position(position)
                    .scale(scale)
                    .rotation(rotation)
                    .origin(texture.origin())
                    .flip_h(frame.flip.horizontal)
                    .flip_v(frame.flip.vertical)
                    .blend(blend)
                    .visible(true),
            )?,
            None => {
                let init = SpriteInit::new(layer)
                    .z(index as i32 * DEPTHS_PER_SCENE_LAYER)
                    .position(position)
                    .scale(scale)
                    .rotation(rotation)
                    .origin(texture.origin())
                    .flip_h(frame.flip.horizontal)
                    .flip_v(frame.flip.vertical)
                    .blend(blend);
                view.item = Some(renderer.create_sprite(texture.source.sprite(), init)?);
            }
        }
        Ok(())
    }

    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)
    }
}

#[cfg(test)]
mod flipped_frame_tests {
    use mugen_animations::Flip;
    use mugen_sprites::{Blending, SpriteId};

    use super::*;

    /// A frame of sprite 1,1 written 3 right and 4 down of its layer, flipped as `flip` says.
    fn frame(flip: Flip) -> AnimationFrame {
        AnimationFrame {
            sprite: SpriteId::new(1, 1),
            offset: Vec2::new(3.0, 4.0),
            flip,
            blending: Blending::None,
            scale: Vec2::ONE,
            angle: 0.0,
        }
    }

    #[test]
    fn a_flipped_storyboard_frame_lands_a_pixel_past_its_offset_on_each_flipped_axis() {
        let unflipped = placed_frame_offset(frame(Flip::default()));
        assert_eq!(unflipped, Vec2::new(3.0, 4.0), "an unflipped frame lands on its offset");
        let horizontal = placed_frame_offset(frame(Flip {
            horizontal: true,
            vertical: false,
        }));
        assert_eq!(horizontal, unflipped + Vec2::new(1.0, 0.0), "H: one pixel right");
        let vertical = placed_frame_offset(frame(Flip {
            horizontal: false,
            vertical: true,
        }));
        assert_eq!(vertical, unflipped + Vec2::new(0.0, 1.0), "V: one pixel down");
        let both = placed_frame_offset(frame(Flip {
            horizontal: true,
            vertical: true,
        }));
        assert_eq!(both, unflipped + Vec2::ONE, "both: one pixel each way");
    }
}
