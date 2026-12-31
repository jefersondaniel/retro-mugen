//! [`MovingSprite`]: a sprite or animation element that changes, on a layer
//! of its own.
//!
//! Its copies sit still on the layer, in a [`TileGrid`], and the layer
//! moves with the element. Moving costs one layer transform: the engine
//! rebuilds nothing. Only a change in what the copies show touches them.

use engine::prelude::*;
use engine::Renderer;
use mugen_backgrounds::{tile_grid, BackgroundElement, ElementLook, TileGrid};
use mugen_sprites::SpriteId;

use crate::images::{blend_mode, BoundSpriteFile, ScreenImages, SpriteTexture};
use crate::views::background::copy_plan::{element_use, element_window, CopyPlan, LayerWindow};
use crate::views::background_view::BackgroundSource;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::sprite_turn::turn_radians;
use crate::views::view_layers::ViewLayers;

pub(crate) struct MovingSprite {
    layer: LayerId,
    /// The sprite file it draws from, found once: an animation changing its picture looks
    /// for nothing.
    sprites: BoundSpriteFile,
    /// Every copy made so far. Those past `shown` are hidden, ready for
    /// when more are needed.
    copies: Vec<ItemId>,
    shown: usize,
    /// The picture last asked for while the element was shown. While no copy shows it only its
    /// size and axis are good: its image may have been let go of.
    texture: Option<SpriteTexture>,
    /// The sprite `texture` was asked for, which its file may lack.
    texture_sprite: Option<SpriteId>,
    applied: Option<ElementLook>,
    applied_grid: Option<TileGrid>,
    /// Where the element puts its copies, in output pixels, and how far the whole background is
    /// moved: the layer goes to both.
    placed_at: Vec2,
    shift: Vec2,
    /// The shift its grid was chosen for: copies that show once the background is moved.
    grid_shift: Vec2,
    /// Its layer's clip, which follows its window.
    window: LayerWindow,
}

impl MovingSprite {
    /// `None` when its window is empty and stays where it is (`clips_move` false), so it can
    /// never show.
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        source: &BackgroundSource,
        element: &BackgroundElement,
        clips_move: bool,
    ) -> anyhow::Result<Option<Self>> {
        let empty =
            element_window(element, source).is_some_and(|window| window.width() <= 0.0 || window.height() <= 0.0);
        if empty && !clips_move {
            return Ok(None);
        }
        let layer = view_layers.create_layer(renderer, priorities)?;
        let mut window = LayerWindow::default();
        window.follow(renderer, layer, element, source)?;
        Ok(Some(Self {
            layer,
            sprites: images.bind(source.sprites),
            copies: Vec::new(),
            shown: 0,
            texture: None,
            texture_sprite: None,
            applied: None,
            applied_grid: None,
            placed_at: Vec2::ZERO,
            shift: Vec2::ZERO,
            grid_shift: Vec2::ZERO,
            window,
        }))
    }

    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        source: &BackgroundSource,
        element: &BackgroundElement,
        look: ElementLook,
    ) -> anyhow::Result<()> {
        let window = self.window.follow(renderer, self.layer, element, source)?;
        if !window.shows {
            // Shown again from scratch once its window has room.
            self.applied = None;
            return self.show_copies(renderer, 0);
        }
        if self.applied == Some(look) && !window.moved && self.grid_shift == self.shift {
            return Ok(());
        }
        let before = self.applied.replace(look);
        let sprite = look.picture.sprite;
        if look.shown && self.texture_sprite != Some(sprite) {
            self.texture = images.bound_sprite(renderer, self.sprites, sprite, element_use(element))?;
            self.texture_sprite = Some(sprite);
        }
        let Some(mut texture) = self.texture.filter(|_| look.shown) else {
            return self.show_copies(renderer, 0);
        };
        let plan = CopyPlan::new(element, &look, &texture, source);
        // The layer moves by the shift, so what shows of it is the visible area moved back.
        let mut area = plan.area;
        area.visible = area.visible.translated(-self.shift);
        self.grid_shift = self.shift;
        let grid = tile_grid(element, plan.spacing_size, plan.draw_scale, area);
        let layout_changed = self.applied_grid.map(layout) != Some(layout(grid));
        let picture_changed = before.map(|applied| applied.picture) != Some(look.picture);
        let was_hidden = !before.is_some_and(|applied| applied.shown);
        if layout_changed || picture_changed || was_hidden {
            if self.shown == 0 && grid.count() > 0 {
                // No copy has shown it since it was asked for: its image may have been let go of,
                // though its size and axis, which placed the copies, stay.
                let Some(made) = images.bound_sprite(renderer, self.sprites, sprite, element_use(element))? else {
                    return self.show_copies(renderer, 0);
                };
                texture = made;
                self.texture = Some(made);
            }
            self.apply_picture(renderer, &look, &texture, &plan, grid)?;
        }
        self.applied_grid = Some(grid);
        self.placed_at = grid.first + plan.offset;
        self.move_layer(renderer)
    }

    /// Moves the whole element by `shift`, in output pixels, with what moves it already. Its next
    /// update chooses its copies again for what shows once moved.
    pub(crate) fn shift(&mut self, renderer: &mut Renderer, shift: Vec2) -> anyhow::Result<()> {
        self.shift = shift;
        self.move_layer(renderer)
    }

    /// The layer it has to itself.
    pub(crate) fn layer(&self) -> LayerId {
        self.layer
    }

    fn move_layer(&self, renderer: &mut Renderer) -> anyhow::Result<()> {
        renderer.set_layer_transform(self.layer, Transform2D::translation(self.placed_at + self.shift))?;
        Ok(())
    }

    /// Makes the copies show the look, in the grid's places.
    fn apply_picture(
        &mut self,
        renderer: &mut Renderer,
        look: &ElementLook,
        texture: &SpriteTexture,
        plan: &CopyPlan,
        grid: TileGrid,
    ) -> anyhow::Result<()> {
        let count = grid.count() as usize;
        for index in 0..count {
            let position = grid.offset(index as u32);
            match self.copies.get(index) {
                Some(copy) => {
                    let mutation = SpriteMutation::new()
                        .source(texture.source.sprite())
                        .position(position)
                        .scale(plan.draw_scale)
                        .rotation(turn_radians(look.picture.angle))
                        .origin(texture.origin())
                        .flip_h(look.picture.flip.horizontal)
                        .flip_v(look.picture.flip.vertical)
                        .blend(blend_mode(look.picture.blending))
                        .visible(true);
                    renderer.update_sprite(*copy, mutation)?;
                }
                None => {
                    let init = plan.sprite_init(self.layer, look, texture, position).z(index as i32);
                    self.copies.push(renderer.create_sprite(texture.source.sprite(), init)?);
                }
            }
        }
        self.show_copies(renderer, count)
    }

    /// Hides the copies from `count` on, which are no longer needed.
    fn show_copies(&mut self, renderer: &mut Renderer, count: usize) -> anyhow::Result<()> {
        for copy in self.copies.iter().skip(count).take(self.shown.saturating_sub(count)) {
            renderer.update_sprite(*copy, SpriteMutation::new().visible(false))?;
        }
        self.shown = count;
        Ok(())
    }
}

/// What decides where copies sit on the layer: not `first`, which the layer
/// follows.
fn layout(grid: TileGrid) -> TileGrid {
    TileGrid {
        first: Vec2::ZERO,
        ..grid
    }
}
