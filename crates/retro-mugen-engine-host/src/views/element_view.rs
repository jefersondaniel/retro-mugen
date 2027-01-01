//! [`ElementView`]: one element of a motif screen, as sprites or text on a layer.

use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_animations::{AnimationFile, AnimationFrame, AnimationState, Flip};
use mugen_elements::{ElementDefinition, ElementState, ElementType};
use mugen_fight::SpritePlacement;
use mugen_fonts::{RightAlignedShift, TextWrap};
use mugen_geometry::CoordinateSpace;
use mugen_sprites::{Blending, SpriteFile, SpriteId};

use crate::images::{blend_mode, item_clip, ScreenImages, SpriteTexture};
use crate::views::background::copy_plan::ANIMATION_MASK;
use crate::views::background_view::prepare_animation;
use crate::views::draw_layer::DrawLayer;
use crate::views::sprite_turn::turn_radians;
use crate::views::text::{
    screen_pixel_shift, text_units_per_output_pixel, LineWrap, MotifFonts, TextLine, WrittenText,
};
use crate::views::turned_letters::LetterTurn;
use crate::views::turned_sprite::{placed_turned_corners, Perspective, TURNED_TRIANGLES, TURNED_VERTEX_COUNT};

/// What elements are drawn from.
#[derive(Clone, Copy)]
pub(crate) struct ElementSource<'a> {
    pub(crate) sprites: &'a Arc<SpriteFile>,
    pub(crate) animations: &'a AnimationFile,
    pub(crate) fonts: &'a MotifFonts,
    pub(crate) space: CoordinateSpace,
    /// How an element turned in depth is seen; `None` for straight on, its far side as large
    /// as its near side. A fight's elements, its portraits and the motif's screens are all seen
    /// straight on. Follows Ikemen-GO, whose screen layouts are orthographic by default.
    pub(crate) perspective: Option<Perspective>,
    /// How far, in output pixels, a flipped element, picture or text, moves along each axis it is
    /// flipped on: [`fight_flip_pixel`] on the fight screen, [`MOTIF_FLIP_PIXEL`] on the motif's
    /// screens. Follows Ikemen-GO, which moves the fight screen's flipped pictures and texts by
    /// one of the fight screen's pixels, and nothing else.
    pub(crate) flip_pixel: f32,
    /// Whether an animated element's frames turn the other way when the element faces the other
    /// way: [`MOTIF_FRAME_ANGLE_FOLLOWS_FACING`] on the motif's screens,
    /// [`FIGHT_FRAME_ANGLE_FOLLOWS_FACING`] on the fight screen.
    pub(crate) frame_angle_follows_facing: bool,
    /// How far right a right-aligned text moves: [`FIGHT_SCREEN_SHIFT`](crate::views::text::FIGHT_SCREEN_SHIFT) on the fight screen,
    /// [`screen_pixel_shift`] on the motif's screens.
    pub(crate) right_aligned_shift: RightAlignedShift,
}

/// How far a flipped element of the motif's screens moves: not at all.
pub(crate) const MOTIF_FLIP_PIXEL: f32 = 0.0;

/// Whether a frame's angle turns the other way when its element faces left (`facing = -1`) on
/// the motif's screens: it does. Follows Ikemen-GO, which turns a motif element's frame by its
/// angle times the element's facing.
pub(crate) const MOTIF_FRAME_ANGLE_FOLLOWS_FACING: bool = true;

/// Whether a frame's angle turns the other way when its element faces the other way on the fight
/// screen: it never does. Follows Ikemen-GO, which draws the fight screen's animations facing
/// ahead, mirrored by their scale alone.
pub(crate) const FIGHT_FRAME_ANGLE_FOLLOWS_FACING: bool = false;

/// How far a flipped element of the fight screen, drawn in `space`, moves along each axis it is
/// flipped on, in output pixels: one of the fight screen's pixels. Follows Ikemen-GO.
pub(crate) fn fight_flip_pixel(space: &CoordinateSpace) -> f32 {
    space.scale
}

/// How far an element facing as `flip` says moves when flipped by `pixel` output pixels on each
/// axis it is flipped on.
fn flip_shift(flip: Flip, pixel: f32) -> Vec2 {
    let moved = |flipped: bool| if flipped { pixel } else { 0.0 };
    Vec2::new(moved(flip.horizontal), moved(flip.vertical))
}

/// Where an element's window clips it, in output pixels. `None` when it has none.
/// An empty window shows nothing, so such an element isn't made.
pub(crate) fn element_clip(
    element: &ElementDefinition,
    space: &CoordinateSpace,
) -> anyhow::Result<Option<Option<ItemClip>>> {
    let Some(window) = element.window else {
        return Ok(Some(None));
    };
    let Some(window) = window.in_output(space) else {
        return Ok(Some(None));
    };
    Ok(item_clip(window)?.map(Some))
}

/// The screen's left edge, in output pixels: where a text without a window has its room from.
pub(crate) fn screen_left(space: &CoordinateSpace) -> f32 {
    space.to_output(Vec2::ZERO).x
}

/// The screen's right edge, in output pixels: where any drawing stops, and where a text without
/// a window has its room to.
pub(crate) fn screen_right(space: &CoordinateSpace) -> f32 {
    space.to_output(Vec2::new(space.local.width as f32, 0.0)).x
}

/// How an element's text breaks into lines with `textwrap`: within its window's left and right
/// edges as written, or the screen's when it has none, its room counted in `space`'s text
/// units. Follows Ikemen-GO, which doesn't keep a window's edges to the screen there. `None` for
/// one that doesn't wrap.
pub(crate) fn element_wrap(element: &ElementDefinition, space: &CoordinateSpace) -> Option<LineWrap> {
    if element.text_wrap == TextWrap::None {
        return None;
    }
    let across = |x: f32| space.to_output(Vec2::new(x, 0.0)).x;
    let (left, right) = element
        .window
        .map_or((screen_left(space), screen_right(space)), |window| {
            let edges = window.rectangle();
            (across(edges.left), across(edges.right))
        });
    Some(LineWrap {
        wrap: element.text_wrap,
        left,
        right,
        units_per_output_pixel: text_units_per_output_pixel(space),
    })
}

/// The line a text element that a screen writes its own words into is written on, such as the
/// victory screen's quote or the versus screen's match number: at the element's offset, at its
/// scale, facing and wrapping as it says, and keeping to its window as any element does.
/// `None` for an element that doesn't write text, or one whose window is empty, which shows
/// nothing. Its words go on the layer its `layerno` puts it on.
///
/// Its font is made now, facing as the element says, though nothing is written until the screen
/// shows: the screen's words only come then, and packing a mirrored font is work for while the
/// screen prepares, not for its first frame.
pub(crate) fn element_text_line(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    fonts: &MotifFonts,
    element: &ElementDefinition,
    space: &CoordinateSpace,
) -> anyhow::Result<Option<TextLine>> {
    let ElementType::Text { font, .. } = &element.element_type else {
        return Ok(None);
    };
    let Some(clip) = element_clip(element, space)? else {
        return Ok(None);
    };
    let mut line = TextLine::new(
        *font,
        space.to_output(element.offset),
        Vec2::splat(space.scale) * element.scale,
        screen_pixel_shift(space),
    )
    .flipped(element.flip)
    .wrapped(element_wrap(element, space))
    // Seen straight on, as the motif's screens see what turns in depth.
    .turned(LetterTurn::of(element, None));
    if let Some(clip) = clip {
        // Kept for every line it writes later.
        line.set_clip(renderer, clip)?;
    }
    line.make_font(renderer, images, fonts)?;
    Ok(Some(line))
}

/// The picture of a sprite or an animation element: a sprite item, or a mesh when the element
/// turns in depth (`xangle`, `yangle`).
pub(crate) struct PictureItem {
    item: ItemId,
    /// Whether `item` is a mesh.
    in_depth: bool,
    /// Where the element's axis goes, in output pixels.
    axis: Vec2,
    /// How far the element's own facing moves it, in output pixels.
    flip_shift: Vec2,
    /// Output pixels per sprite pixel.
    scale: Vec2,
    /// The element's own facing.
    turn: Flip,
    angle: f32,
    axis_angles: Vec2,
    /// Whether its frames' angles turn the other way when it faces left: see
    /// [`ElementSource::frame_angle_follows_facing`].
    frame_angle_follows_facing: bool,
    perspective: Option<Perspective>,
    applied: Option<AnimationFrame>,
    /// Whether the frame shown has a picture: a blank frame, or one turned nearer the eye than
    /// anything is drawn, hides the item, and the element's own visibility stays as it was.
    has_picture: bool,
}

impl PictureItem {
    /// Made hidden on top of `layer`, from `texture`, any picture the element shows.
    fn create(
        renderer: &mut Renderer,
        layer: &mut DrawLayer,
        texture: &SpriteTexture,
        element: &ElementDefinition,
        source: &ElementSource,
        at: Vec2,
        clip: Option<ItemClip>,
    ) -> anyhow::Result<Self> {
        let space = &source.space;
        let placement = PicturePlacement {
            axis: space.to_output(at),
            scale: Vec2::splat(space.scale) * element.scale,
            perspective: source.perspective,
            flip_pixel: source.flip_pixel,
            frame_angle_follows_facing: source.frame_angle_follows_facing,
            clip,
        };
        let depth = layer.next_depth();
        Self::create_at(renderer, layer.id, depth, texture, element, placement)
    }

    /// Made hidden on `layer` at `depth`, from `texture`, any picture the element shows, placed
    /// as `placement` says.
    pub(crate) fn create_at(
        renderer: &mut Renderer,
        layer: LayerId,
        depth: i32,
        texture: &SpriteTexture,
        element: &ElementDefinition,
        placement: PicturePlacement,
    ) -> anyhow::Result<Self> {
        // Only an element that turns in depth needs a mesh.
        let in_depth = element.axis_angles != Vec2::ZERO;
        let item = if in_depth {
            let corner = MeshVertex::new(Vec2::ZERO, Vec2::ZERO, Color::WHITE);
            let geometry =
                MeshGeometry::indexed_triangles(vec![corner; TURNED_VERTEX_COUNT], TURNED_TRIANGLES.to_vec())?;
            let mut init = MeshInit::new(layer, texture.source.mesh(), geometry)
                .z(depth)
                .visible(false);
            if let Some(clip) = placement.clip {
                init = init.clip(clip);
            }
            let item = renderer.create_mesh(init)?;
            // The engine keeps the room for a mesh's changing corners from its first change:
            // make it now, so showing a picture after a blank first frame allocates nothing.
            renderer.update_mesh_vertices(item, |_| {})?;
            item
        } else {
            let mut init = SpriteInit::new(layer).z(depth).visible(false);
            if let Some(clip) = placement.clip {
                init = init.clip(clip);
            }
            renderer.create_sprite(texture.source.sprite(), init)?
        };
        Ok(Self {
            item,
            in_depth,
            axis: placement.axis,
            flip_shift: flip_shift(element.flip, placement.flip_pixel),
            scale: placement.scale,
            turn: element.flip,
            angle: element.angle,
            axis_angles: element.axis_angles,
            frame_angle_follows_facing: placement.frame_angle_follows_facing,
            perspective: placement.perspective,
            applied: None,
            has_picture: false,
        })
    }

    /// Whether the frame it shows has a picture.
    pub(crate) fn has_picture(&self) -> bool {
        self.has_picture
    }

    /// Whether it shows `frame` already.
    pub(crate) fn is_showing(&self, frame: &AnimationFrame) -> bool {
        self.applied.as_ref() == Some(frame)
    }

    /// Destroys its item.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        renderer.destroy_item(self.item)?;
        Ok(())
    }

    pub(crate) fn set_visible(&self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        if self.in_depth {
            renderer.update_mesh(self.item, MeshMutation::new().visible(visible))?;
        } else {
            renderer.update_sprite(self.item, SpriteMutation::new().visible(visible))?;
        }
        Ok(())
    }

    fn set_clip(&self, renderer: &mut Renderer, clip: ItemClip) -> anyhow::Result<()> {
        if self.in_depth {
            renderer.update_mesh(self.item, MeshMutation::new().clip(clip))?;
        } else {
            renderer.update_sprite(self.item, SpriteMutation::new().clip(clip))?;
        }
        Ok(())
    }

    /// Moves its axis to `axis`, in output pixels, placing again the frame it shows.
    fn move_to(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        sprites: &Arc<SpriteFile>,
        axis: Vec2,
        visible: bool,
    ) -> anyhow::Result<()> {
        if self.axis == axis {
            return Ok(());
        }
        self.axis = axis;
        match self.applied.take() {
            Some(frame) => self.show(renderer, images, sprites, frame, visible),
            None => Ok(()),
        }
    }

    /// Shows `frame`, placed, mirrored and turned with the element as
    /// [`element_frame_placement`] says.
    fn show(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        sprites: &Arc<SpriteFile>,
        frame: AnimationFrame,
        visible: bool,
    ) -> anyhow::Result<()> {
        if self.is_showing(&frame) {
            return Ok(());
        }
        let texture = images.sprite(renderer, sprites, frame.sprite, ANIMATION_MASK)?;
        self.show_texture(renderer, frame, texture, visible)
    }

    /// Shows `frame` as [`show`](Self::show) does, its picture `texture`: hidden while it has
    /// none.
    pub(crate) fn show_texture(
        &mut self,
        renderer: &mut Renderer,
        frame: AnimationFrame,
        texture: Option<SpriteTexture>,
        visible: bool,
    ) -> anyhow::Result<()> {
        self.applied = Some(frame);
        let Some(texture) = texture else {
            self.has_picture = false;
            return self.set_visible(renderer, false);
        };
        // A flipped element moves as a whole, its axis with it.
        let axis = self.axis + self.flip_shift;
        let placement = element_frame_placement(
            &frame,
            axis,
            self.scale,
            self.turn,
            ElementTurn {
                angle: self.angle,
                axis_angles: self.axis_angles,
                frame_angle_follows_facing: self.frame_angle_follows_facing,
            },
        );
        if self.in_depth {
            let Some(corners) = placed_turned_corners(&placement, &texture, self.perspective) else {
                self.has_picture = false;
                return self.set_visible(renderer, false);
            };
            self.has_picture = true;
            renderer.update_mesh(
                self.item,
                MeshMutation::new()
                    .source(texture.source.mesh())
                    .blend(blend_mode(placement.blending))
                    .visible(visible),
            )?;
            renderer.update_mesh_vertices(self.item, |vertices| vertices.copy_from_slice(&corners))?;
            return Ok(());
        }
        self.has_picture = true;
        let flip = placement.flip;
        renderer.update_sprite(
            self.item,
            SpriteMutation::new()
                .source(texture.source.sprite())
                // Where it is placed, paletted or true-colour alike. Follows Ikemen-GO.
                .position(placement.position)
                .scale(placement.scale)
                .rotation(turn_radians(placement.angle))
                .origin(texture.origin())
                .flip_h(flip.horizontal)
                .flip_v(flip.vertical)
                .blend(blend_mode(placement.blending))
                .visible(visible),
        )?;
        Ok(())
    }
}

/// How an animated element turns its frames: its own `angle` and `axis_angles` (`xangle`,
/// `yangle`), and whether a frame's angle turns the other way when the element faces left.
#[derive(Clone, Copy)]
struct ElementTurn {
    angle: f32,
    axis_angles: Vec2,
    frame_angle_follows_facing: bool,
}

/// Where an animated element's `frame` is drawn: the element's axis at `axis`, `scale` output
/// pixels per sprite pixel, the element facing as `facing` says and turned as `turn` says.
///
/// Follows Ikemen-GO: the frame's offset is scaled by the element's scale alone, not the frame's
/// own, and mirrored by the element's facing alone, not the frame's own flip, which mirrors only
/// the picture about its axis. The picture is mirrored first, then turned: by the element's own
/// angles as they are written, whichever way it faces, and by the frame's angle, turned the other
/// way when the element faces left (`facing = -1`, not `vfacing`) where `turn` says frames follow
/// the facing, as on the motif's screens, and never on the fight screen.
fn element_frame_placement(
    frame: &AnimationFrame,
    axis: Vec2,
    scale: Vec2,
    facing: Flip,
    turn: ElementTurn,
) -> SpritePlacement {
    let frame_sign = if turn.frame_angle_follows_facing && facing.horizontal {
        -1.0
    } else {
        1.0
    };
    SpritePlacement {
        angle: turn.angle + frame.angle * frame_sign,
        depth_angles: turn.axis_angles,
        ..SpritePlacement::of_frame(frame, axis, scale, facing)
    }
}

/// Where a [`PictureItem`] is drawn.
pub(crate) struct PicturePlacement {
    /// Where the element's axis goes, in output pixels.
    pub(crate) axis: Vec2,
    /// Output pixels per sprite pixel.
    pub(crate) scale: Vec2,
    /// How it is seen when it turns in depth: see [`ElementSource::perspective`].
    pub(crate) perspective: Option<Perspective>,
    /// How far, in output pixels, it moves along each axis the element is flipped on: see
    /// [`ElementSource::flip_pixel`].
    pub(crate) flip_pixel: f32,
    /// See [`ElementSource::frame_angle_follows_facing`].
    pub(crate) frame_angle_follows_facing: bool,
    pub(crate) clip: Option<ItemClip>,
}

/// How a still picture of `element`, such as a portrait, is placed: its axis at `position` and
/// `scale` output pixels per sprite pixel, mirrored as the element says, then turned by its angles
/// as they are written, whichever way it faces. Follows Ikemen-GO, which turns a mirrored picture
/// by the element's angles unchanged.
pub(crate) fn element_still_placement(element: &ElementDefinition, position: Vec2, scale: Vec2) -> SpritePlacement {
    SpritePlacement {
        position,
        scale,
        flip: element.flip,
        angle: element.angle,
        blending: Blending::default(),
        depth_angles: element.axis_angles,
        shear: 0.0,
        scale_after_turn: Vec2::ONE,
    }
}

/// The picture of `element` showing `sprite`, its `spr` or the one in place of an action its file
/// lacks, made hidden at `at`, in motif pixels. `None` when the sprite file lacks the sprite.
#[allow(clippy::too_many_arguments)]
fn still_picture(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    layer: &mut DrawLayer,
    source: &ElementSource,
    element: &ElementDefinition,
    sprite: SpriteId,
    at: Vec2,
    clip: Option<ItemClip>,
) -> anyhow::Result<Option<PictureItem>> {
    let Some(texture) = images.sprite(renderer, source.sprites, sprite, ANIMATION_MASK)? else {
        return Ok(None);
    };
    let mut picture = PictureItem::create(renderer, layer, &texture, element, source, at, clip)?;
    picture.show(renderer, images, source.sprites, AnimationFrame::still(sprite), false)?;
    Ok(Some(picture))
}

/// Where an animation element's file keeps the action it plays, found once when it is made: an
/// element whose frame is looked at every frame doesn't search its file again.
#[derive(Clone, Copy)]
struct FoundAction {
    number: i32,
    index: usize,
}

/// An element's items: a sprite or a mesh for a sprite or an animation, a text item per line for
/// text.
pub(crate) struct ElementView {
    picture: Option<PictureItem>,
    /// Whether the picture plays an action, whose frames [`show_frame`](Self::show_frame) shows.
    animated: bool,
    /// The action it plays, when it is an animation that has a picture.
    action: Option<FoundAction>,
    text: WrittenText,
    /// Its text while it waits for a face its font needs, written by
    /// [`write_waiting_text`](Self::write_waiting_text) once the face is here.
    waiting_text: Option<Box<WaitingText>>,
    visible: bool,
    /// Whether its `displaytime` is over, which hides it whatever `visible` says, until its owner
    /// starts it again: see [`hide_when_time_is_over`](Self::hide_when_time_is_over).
    time_over: bool,
}

/// An element's text that isn't written yet, with the clip it gets once it is.
struct WaitingText {
    line: TextLine,
    clip: Option<ItemClip>,
}

impl ElementView {
    /// An element that draws nothing.
    pub(crate) fn empty() -> Self {
        Self {
            picture: None,
            animated: false,
            action: None,
            text: WrittenText::default(),
            waiting_text: None,
            visible: false,
            time_over: false,
        }
    }

    /// Makes the element at `anchor`, in motif pixels, on `layer`, hidden. A motif screen chooses
    /// the layer by the element's `layerno` (`ElementLayers::layer_for`), the fight screen by its
    /// own. An element that draws nothing makes no sprites.
    pub(crate) fn create_on_layer(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        source: ElementSource,
        element: &ElementDefinition,
        anchor: Vec2,
    ) -> anyhow::Result<Self> {
        let space = source.space;
        let mut view = Self::empty();
        let Some(clip) = element_clip(element, &space)? else {
            return Ok(view);
        };
        let at = anchor + element.offset;
        match &element.element_type {
            ElementType::None => {}
            ElementType::Static(sprite) => {
                view.picture = still_picture(renderer, images, layer, &source, element, *sprite, at, clip)?;
            }
            ElementType::Animation(action) => {
                let Some(index) = source.animations.index_of(*action) else {
                    // The sprite written beside an action the file lacks shows in its place.
                    // Follows Ikemen-GO.
                    if let Some(sprite) = element.fallback_sprite {
                        view.picture = still_picture(renderer, images, layer, &source, element, sprite, at, clip)?;
                    }
                    return Ok(view);
                };
                let animation = source.animations.at(index);
                prepare_animation(renderer, images, source.sprites, animation)?;
                // Made with any picture of the action, so a blank first frame doesn't keep a
                // later one from showing. An action without any picture never shows.
                let mut any_texture = None;
                for sprite in animation.sprites() {
                    any_texture = images.sprite(renderer, source.sprites, sprite, ANIMATION_MASK)?;
                    if any_texture.is_some() {
                        break;
                    }
                }
                let Some(texture) = any_texture else {
                    return Ok(view);
                };
                view.picture = Some(PictureItem::create(
                    renderer, layer, &texture, element, &source, at, clip,
                )?);
                view.animated = true;
                view.action = Some(FoundAction { number: *action, index });
                // Placed as its first frame says, till its screen shows another.
                let first = AnimationState::new().frame(animation);
                view.show_frame(renderer, images, source.sprites, Some(first))?;
            }
            ElementType::Text { font, text } => {
                let mut line = TextLine::new(
                    *font,
                    space.to_output(at),
                    Vec2::splat(space.scale) * element.scale,
                    source.right_aligned_shift,
                )
                .flipped(element.flip)
                .shifted_when_flipped(source.flip_pixel)
                .wrapped(element_wrap(element, &space))
                .turned(LetterTurn::of(element, source.perspective))
                .written_once();
                line.set_visible(renderer, false)?;
                line.set_text(renderer, images, layer, source.fonts, text)?;
                if line.waiting() {
                    view.waiting_text = Some(Box::new(WaitingText { line, clip }));
                    return Ok(view);
                }
                view.text = line.into_written();
                if let Some(clip) = clip {
                    view.text.set_clip(renderer, clip)?;
                }
            }
        }
        Ok(view)
    }

    pub(crate) fn set_visible(&mut self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        if self.visible == visible {
            return Ok(());
        }
        self.visible = visible;
        self.apply_visibility(renderer)
    }

    /// Hides it while the time of the picture `state` holds is over, whether it is visible or
    /// not, and shows it again, if visible, once its owner starts it again: an element whose
    /// positive `displaytime` has run out isn't drawn. Follows Ikemen-GO.
    pub(crate) fn hide_when_time_is_over(
        &mut self,
        renderer: &mut Renderer,
        state: &ElementState,
    ) -> anyhow::Result<()> {
        let time_over = state.time_is_over();
        if self.time_over == time_over {
            return Ok(());
        }
        self.time_over = time_over;
        self.apply_visibility(renderer)
    }

    /// Whether its items show: when it is visible and its time isn't over.
    fn shows(&self) -> bool {
        self.visible && !self.time_over
    }

    /// Shows or hides its items as [`shows`](Self::shows) says: a picture only when its frame has
    /// one.
    fn apply_visibility(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        let shows = self.shows();
        if let Some(picture) = &self.picture {
            picture.set_visible(renderer, shows && picture.has_picture)?;
        }
        self.text.set_visible(renderer, shows)
    }

    /// Clips its sprites to `clip`.
    pub(crate) fn set_clip(&mut self, renderer: &mut Renderer, clip: ItemClip) -> anyhow::Result<()> {
        if let Some(picture) = &self.picture {
            picture.set_clip(renderer, clip)?;
        }
        if let Some(waiting) = &mut self.waiting_text {
            waiting.clip = Some(clip);
        }
        self.text.set_clip(renderer, clip)
    }

    /// Shows an animation's frame, when the element is an animation. A frame without a
    /// picture hides it till one with a picture comes.
    pub(crate) fn show_frame(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        sprites: &Arc<SpriteFile>,
        frame: Option<AnimationFrame>,
    ) -> anyhow::Result<()> {
        let shows = self.shows();
        let (true, Some(picture), Some(frame)) = (self.animated, &mut self.picture, frame) else {
            return Ok(());
        };
        picture.show(renderer, images, sprites, frame, shows)
    }

    /// Shows the frame its action is at in `state`, as [`show_frame`](Self::show_frame) shows
    /// the one [`ElementDefinition::animation_frame`] gives, when the element is an animation:
    /// the action is where it was found in `animations`, the file it was made from, without
    /// looking for it again. Looked for by its number in another file.
    pub(crate) fn show_action_frame(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        sprites: &Arc<SpriteFile>,
        animations: &AnimationFile,
        state: &AnimationState,
    ) -> anyhow::Result<()> {
        let shows = self.shows();
        let (true, Some(picture), Some(found)) = (self.animated, &mut self.picture, self.action) else {
            return Ok(());
        };
        let animation = if found.index < animations.len() && animations.at(found.index).number == found.number {
            animations.at(found.index)
        } else {
            match animations.get(found.number) {
                Some(animation) => animation,
                None => return Ok(()),
            }
        };
        picture.show(renderer, images, sprites, state.frame(animation), shows)
    }

    /// Whether [`show_action_frame`](Self::show_action_frame) shows what `element` plays: the
    /// element it was made from, or any for an element that plays nothing.
    pub(crate) fn plays_action_of(&self, element: &ElementDefinition) -> bool {
        match (self.action, &element.element_type) {
            (Some(found), ElementType::Animation(action)) => found.number == *action,
            (Some(_), _) => false,
            (None, _) => true,
        }
    }

    /// Moves its sprite or animation so its axis is at `axis`, in output pixels: for an element
    /// whose place changes, as a combo counter's parts do while it slides and its hits grow.
    pub(crate) fn move_picture(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        sprites: &Arc<SpriteFile>,
        axis: Vec2,
    ) -> anyhow::Result<()> {
        let shows = self.shows();
        match &mut self.picture {
            Some(picture) => picture.move_to(renderer, images, sprites, axis, shows),
            None => Ok(()),
        }
    }

    /// Whether its text waits for a face its font needs, and so isn't written yet.
    pub(crate) fn text_waits(&self) -> bool {
        self.waiting_text.is_some()
    }

    /// Writes its text once the face its font waits for is here, and does nothing when it
    /// doesn't wait. An element made while its screen shows calls it each frame, as nothing writes
    /// its text again. One made while its screen prepares doesn't need to: a screen whose texts
    /// waited is made again.
    pub(crate) fn write_waiting_text(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
    ) -> anyhow::Result<()> {
        let Some(waiting) = &mut self.waiting_text else {
            return Ok(());
        };
        waiting.line.write_waiting(renderer, images, layer, fonts)?;
        if waiting.line.waiting() {
            return Ok(());
        }
        let Some(written) = self.waiting_text.take() else {
            return Ok(());
        };
        let WaitingText { line, clip } = *written;
        self.text = line.into_written();
        if let Some(clip) = clip {
            self.text.set_clip(renderer, clip)?;
        }
        self.text.set_visible(renderer, self.shows())
    }

    /// Destroys its items.
    pub(crate) fn remove(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        if let Some(picture) = self.picture {
            renderer.destroy_item(picture.item)?;
        }
        self.text.destroy(renderer)
    }
}

#[cfg(test)]
mod flip_shift_tests {
    use super::*;

    #[test]
    fn a_flipped_element_moves_by_its_pixel_on_each_axis_it_is_flipped_on() {
        let flip = |horizontal: bool, vertical: bool| Flip { horizontal, vertical };
        assert_eq!(flip_shift(flip(false, false), 2.0), Vec2::ZERO);
        assert_eq!(flip_shift(flip(true, false), 2.0), Vec2::new(2.0, 0.0));
        assert_eq!(flip_shift(flip(false, true), 2.0), Vec2::new(0.0, 2.0));
        assert_eq!(
            flip_shift(flip(true, true), 0.0),
            Vec2::ZERO,
            "nothing on the motif's screens"
        );
    }
}
