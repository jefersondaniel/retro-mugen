//! [`TurnedLetters`]: a bitmap text that turns, drawn a letter at a time, each its glyph's sprite.
//!
//! The text is laid out as it is written unturned: each glyph with its axis at the pen, scaled
//! as the element says, the pen moving left to right; a text facing the other way has each glyph
//! mirrored where its line would put it (`text.rs`, `font_pages.rs`). Then the whole of it turns
//! as one piece, by the element's `angle` and, in depth, its `xangle` and `yangle`, as they are
//! written whichever way the text faces, about the text's origin: each letter turns by the same
//! angle, and its axis goes round the origin with it. Follows Ikemen-GO, which turns every glyph
//! of a text, mirrored or not, about the text's origin. A text that doesn't turn
//! is written as one engine text item a line; only one that turns comes here, a sprite a letter,
//! or a mesh a letter when it turns in depth: the engine's text items can't turn.

use engine::prelude::*;
use engine::Renderer;
use mugen_animations::Flip;
use mugen_elements::ElementDefinition;
use mugen_fight::SpritePlacement;
use mugen_sprites::Blending;

use crate::images::{blend_mode, SpriteTexture};
use crate::views::draw_layer::DrawLayer;
use crate::views::sprite_turn::turn_radians;
use crate::views::turned_sprite::{turned_corners, Perspective, TURNED_TRIANGLES, TURNED_VERTEX_COUNT};

/// How each letter of a text turns: as the element it writes says.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct LetterTurn {
    /// `angle`, in degrees.
    pub(crate) angle: f32,
    /// `xangle` and `yangle`, in degrees.
    pub(crate) axis_angles: Vec2,
    /// How a letter turned in depth is seen: see [`ElementSource`](crate::views::element_view::ElementSource).
    pub(crate) perspective: Option<Perspective>,
}

impl LetterTurn {
    /// How `element`'s letters turn, seen in `perspective`. `None` when they don't.
    pub(crate) fn of(element: &ElementDefinition, perspective: Option<Perspective>) -> Option<Self> {
        (element.angle != 0.0 || element.axis_angles != Vec2::ZERO).then_some(Self {
            angle: element.angle,
            axis_angles: element.axis_angles,
            perspective,
        })
    }

    /// Whether its letters turn in depth, so they are drawn as meshes.
    fn in_depth(&self) -> bool {
        self.axis_angles != Vec2::ZERO
    }
}

/// How every letter of a text is drawn: what doesn't change from letter to letter.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct LetterStyle {
    pub(crate) turn: LetterTurn,
    pub(crate) flip: Flip,
    /// Output pixels to a font pixel.
    pub(crate) scale: Vec2,
    /// The font's tint, which multiplies its colours.
    pub(crate) tint: Color,
    /// What the whole text turns about, in output pixels.
    pub(crate) origin: Vec2,
}

impl LetterStyle {
    /// Where a letter whose axis goes to `pen` unturned is placed, mirrored and turned as the
    /// text is: its sprite mirrored about its axis there, then turned by the text's angles as
    /// they are written, its axis turned that far about the text's origin. Follows Ikemen-GO,
    /// which turns a mirrored text by its angles unchanged.
    fn placement(&self, pen: Vec2) -> SpritePlacement {
        let turned = SpritePlacement {
            position: pen,
            scale: self.scale,
            flip: self.flip,
            angle: self.turn.angle,
            blending: Blending::default(),
            depth_angles: self.turn.axis_angles,
            shear: 0.0,
            scale_after_turn: Vec2::ONE,
        };
        // Turned the way the letter's sprite turns, so the letters keep their places on the line.
        let around_origin = Transform2D::rotation(turn_radians(turned.angle)).transform_point(pen - self.origin);
        SpritePlacement {
            position: self.origin + around_origin,
            ..turned
        }
    }
}

/// The corners of a letter drawn by `placement`, turned in depth about `pivot`, the text's
/// origin, so every letter of the text turns in depth as one piece; seen in `perspective`, or
/// straight on without one. `None` when nothing of it is drawn.
fn letter_corners(
    placement: &SpritePlacement,
    texture: &SpriteTexture,
    pivot: Vec2,
    perspective: Option<Perspective>,
) -> Option<[MeshVertex; TURNED_VERTEX_COUNT]> {
    let sign = |flipped: bool| if flipped { -1.0 } else { 1.0 };
    let mirroring = Vec2::new(sign(placement.flip.horizontal), sign(placement.flip.vertical));
    // The transform a sprite item would draw the letter with.
    let flat = Transform2D::translation(placement.position)
        * Transform2D::rotation(turn_radians(placement.angle))
        * Transform2D::scale(placement.scale * mirroring)
        * Transform2D::translation(-texture.origin());
    turned_corners(
        flat,
        texture.drawn_size(),
        pivot,
        placement.depth_angles,
        placement.scale_after_turn,
        perspective,
    )
}

/// A letter laid out: its glyph's sprite, and where its axis goes, in output pixels.
#[derive(Clone, Copy)]
pub(crate) struct PlacedLetter {
    pub(crate) texture: SpriteTexture,
    pub(crate) pen: Vec2,
}

/// A text whose letters turn, laid out: its letters, and how they are drawn.
pub(crate) struct LaidOutLetters {
    pub(crate) letters: Vec<PlacedLetter>,
    pub(crate) style: LetterStyle,
}

/// One letter's item, and what it shows.
struct LetterItem {
    item: ItemId,
    /// Whether `item` is a mesh.
    in_depth: bool,
    letter: PlacedLetter,
    /// Whether it draws anything: a letter turned nearer the eye than anything is drawn doesn't.
    has_picture: bool,
}

impl LetterItem {
    /// Made hidden on top of `layer`.
    fn create(
        renderer: &mut Renderer,
        layer: &mut DrawLayer,
        letter: PlacedLetter,
        in_depth: bool,
        clip: Option<ItemClip>,
    ) -> anyhow::Result<Self> {
        let item = if in_depth {
            let corner = MeshVertex::new(Vec2::ZERO, Vec2::ZERO, Color::WHITE);
            let geometry =
                MeshGeometry::indexed_triangles(vec![corner; TURNED_VERTEX_COUNT], TURNED_TRIANGLES.to_vec())?;
            let mut init = MeshInit::new(layer.id, letter.texture.source.mesh(), geometry)
                .z(layer.next_depth())
                .visible(false);
            if let Some(clip) = clip {
                init = init.clip(clip);
            }
            let item = renderer.create_mesh(init)?;
            // The engine keeps the room for a mesh's changing corners from its first change.
            renderer.update_mesh_vertices(item, |_| {})?;
            item
        } else {
            let mut init = layer.next_sprite().visible(false);
            if let Some(clip) = clip {
                init = init.clip(clip);
            }
            renderer.create_sprite(letter.texture.source.sprite(), init)?
        };
        Ok(Self {
            item,
            in_depth,
            letter,
            has_picture: false,
        })
    }

    /// Shows `letter` placed as `style` says.
    fn show(
        &mut self,
        renderer: &mut Renderer,
        letter: PlacedLetter,
        style: &LetterStyle,
        visible: bool,
    ) -> anyhow::Result<()> {
        self.letter = letter;
        let texture = &letter.texture;
        let placement = style.placement(letter.pen);
        if self.in_depth {
            let Some(mut corners) = letter_corners(&placement, texture, style.origin, style.turn.perspective) else {
                self.has_picture = false;
                return self.set_visible(renderer, false);
            };
            self.has_picture = true;
            for corner in &mut corners {
                corner.color = style.tint;
            }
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
                .position(placement.position)
                .scale(placement.scale)
                .rotation(turn_radians(placement.angle))
                .origin(texture.origin())
                .flip_h(flip.horizontal)
                .flip_v(flip.vertical)
                .color_mod(style.tint)
                .blend(blend_mode(placement.blending))
                .visible(visible),
        )?;
        Ok(())
    }

    fn set_visible(&self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        let visible = visible && self.has_picture;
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
}

/// The items of a text whose letters turn, one a letter it writes. A text that writes fewer
/// letters than it did keeps the items it no longer needs, hidden, for when it writes more again.
#[derive(Default)]
pub(crate) struct TurnedLetters {
    letters: Vec<LetterItem>,
    /// How many of `letters` it writes now; the rest are hidden.
    written: usize,
    /// What every letter is clipped to, the letters a rewrite makes included.
    clip: Option<ItemClip>,
    /// How its letters were last drawn.
    style: Option<LetterStyle>,
}

impl TurnedLetters {
    /// No letters yet, each it makes clipped to `clip`.
    pub(crate) fn clipped(clip: Option<ItemClip>) -> Self {
        Self {
            clip,
            ..Self::default()
        }
    }

    /// Writes `laid_out`'s letters with the items it has, hiding those it doesn't need and making
    /// more on top of `layer` when it has too few.
    pub(crate) fn rewrite(
        &mut self,
        renderer: &mut Renderer,
        layer: &mut DrawLayer,
        laid_out: &LaidOutLetters,
        visible: bool,
    ) -> anyhow::Result<()> {
        let LaidOutLetters { letters, style } = laid_out;
        let style = *style;
        for unneeded in self.letters.iter().take(self.written).skip(letters.len()) {
            unneeded.set_visible(renderer, false)?;
        }
        self.written = letters.len();
        self.style = Some(style);
        for (index, &letter) in letters.iter().enumerate() {
            if index == self.letters.len() {
                let item = LetterItem::create(renderer, layer, letter, style.turn.in_depth(), self.clip)?;
                self.letters.push(item);
            }
            self.letters[index].show(renderer, letter, &style, visible)?;
        }
        Ok(())
    }

    pub(crate) fn set_visible(&self, renderer: &mut Renderer, visible: bool) -> anyhow::Result<()> {
        for letter in &self.letters[..self.written] {
            letter.set_visible(renderer, visible)?;
        }
        Ok(())
    }

    pub(crate) fn set_clip(&mut self, renderer: &mut Renderer, clip: ItemClip) -> anyhow::Result<()> {
        self.clip = Some(clip);
        for letter in &self.letters {
            letter.set_clip(renderer, clip)?;
        }
        Ok(())
    }

    /// Moves every letter it writes, and the origin they turn about, by `shift`, in output
    /// pixels: placed again where it goes, as a letter turned in depth is seen differently there.
    pub(crate) fn move_by(&mut self, renderer: &mut Renderer, shift: Vec2, visible: bool) -> anyhow::Result<()> {
        let Some(style) = self.style.as_mut() else {
            return Ok(());
        };
        style.origin += shift;
        let style = *style;
        for item in &mut self.letters[..self.written] {
            let mut letter = item.letter;
            letter.pen += shift;
            item.show(renderer, letter, &style, visible)?;
        }
        Ok(())
    }

    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        for letter in self.letters {
            renderer.destroy_item(letter.item)?;
        }
        Ok(())
    }

    /// Its letters' items, those it writes and those it keeps hidden.
    #[cfg(test)]
    pub(crate) fn items(&self) -> Vec<ItemId> {
        self.letters.iter().map(|letter| letter.item).collect()
    }
}
