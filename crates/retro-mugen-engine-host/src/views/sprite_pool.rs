//! [`SpritePool`]: items kept on a layer, for whatever a frame shows there.
//!
//! A sprite turned in depth (`xangle`, `yangle`) can't be a sprite item, whose transform is flat,
//! and neither can a shadow leaned by its stage's shear, nor one flattened after it is turned. A
//! shadow is leaned first, by its shear for each pixel it lies below its axis before it is
//! flattened, then turned with its sprite's angle, then mirrored and flattened on the floor: an
//! unturned shadow leans as Ikemen-GO leans one, by the stage's `xshear` over its `yscale` for each
//! pixel of its height on the floor. Our own rule for a turned one: Ikemen-GO leans it after its
//! turn, so on a stage with an `xshear` it leans differently here. How a shadow that leans and is
//! turned in depth is flattened, Ikemen-GO's code doesn't settle. These are shown by meshes of
//! their corners, seen in perspective, from a second list of items on the same layer, sorted with
//! the sprites by the same `z`.

use engine::prelude::*;
use engine::Renderer;
use mugen_fight::SpritePlacement;

use crate::images::{blend_mode, ItemSource, SpriteTexture};
use crate::views::item_colors::{ItemColors, SpriteColors};
use crate::views::sprite_turn::turn_radians;
use crate::views::turned_sprite::{placed_turned_corners, Perspective, TURNED_TRIANGLES, TURNED_VERTEX_COUNT};

/// One sprite a frame shows: what, where, in which colours, and how deep on its layer.
#[derive(Clone, Copy)]
pub(crate) struct ShownSprite {
    pub(crate) texture: SpriteTexture,
    pub(crate) placement: SpritePlacement,
    pub(crate) colors: SpriteColors,
    /// Its `z`: higher draws over lower, on its layer and those sharing its priority.
    pub(crate) depth: i32,
}

/// How many items a pool makes with the view, for what a fight usually shows, and how many
/// sprites its layer can show at once.
#[derive(Clone, Copy)]
pub(crate) struct PoolSizes {
    pub(crate) initial: usize,
    pub(crate) capacity: usize,
}

/// What an item was last told to show.
#[derive(Clone, Copy, PartialEq)]
struct Applied {
    source: ItemSource,
    placement: SpritePlacement,
    colors: SpriteColors,
    depth: i32,
}

struct PooledItem {
    item: ItemId,
    /// `None` while it shows nothing.
    applied: Option<Applied>,
}

/// Items on a layer that any sprite can show, kept hidden while unused. Each frame hands them
/// out in order from [`begin`](Self::begin), and [`finish`](Self::finish) hides those left over.
/// An item that shows what it showed on the last frame isn't touched, so the engine rebuilds
/// nothing for it.
///
/// The engine walks every item of a layer it rebuilds, hidden ones too, so a pool holds only as
/// many items as its fight has shown at once: a few at first, and more on the first frame that
/// shows more than any before it. Only such a frame makes items; the list that holds them is
/// made at its largest with the pool.
pub(crate) struct SpritePool {
    pub(crate) layer: LayerId,
    items: Vec<PooledItem>,
    /// Meshes for sprites turned in depth, and for shadows that can't be sprite items,
    /// handed out as `items` are. Most fights never show one, so there are none until one does.
    turned: Vec<PooledItem>,
    turned_used: usize,
    turned_used_before: usize,
    /// Where turned sprites are seen from.
    perspective: Perspective,
    /// The most items the pool makes. A frame that shows more shows only that many.
    capacity: usize,
    /// What a new item shows until it is handed out.
    placeholder: ItemSource,
    /// Handed out this frame so far, and on the last.
    used: usize,
    used_before: usize,
    grey: GrayscaleWeights,
}

impl SpritePool {
    /// A pool on `layer` with `sizes.initial` hidden items, which grows to `sizes.capacity`.
    /// Sprites turned in depth are seen in `perspective`.
    pub(crate) fn create(
        renderer: &mut Renderer,
        layer: LayerId,
        sizes: PoolSizes,
        placeholder: ItemSource,
        grey: GrayscaleWeights,
        perspective: Perspective,
    ) -> anyhow::Result<Self> {
        let mut pool = Self {
            layer,
            items: Vec::with_capacity(sizes.capacity),
            turned: Vec::with_capacity(sizes.capacity),
            turned_used: 0,
            turned_used_before: 0,
            perspective,
            capacity: sizes.capacity,
            placeholder,
            used: 0,
            used_before: 0,
            grey,
        };
        for _ in 0..sizes.initial.min(sizes.capacity) {
            pool.add_item(renderer)?;
        }
        Ok(pool)
    }

    /// How many items the pool has made.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    /// The most sprites it shows at once.
    pub(crate) fn capacity(&self) -> usize {
        self.capacity
    }

    fn add_item(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        let init = SpriteInit::new(self.layer).visible(false);
        self.items.push(PooledItem {
            item: renderer.create_sprite(self.placeholder.sprite(), init)?,
            applied: None,
        });
        Ok(())
    }

    /// Makes `count` meshes now, up to the pool's capacity, for what shows as a mesh from a
    /// fight's first frame: the players' shadows on a stage that leans them.
    pub(crate) fn prepare_turned(&mut self, renderer: &mut Renderer, count: usize) -> anyhow::Result<()> {
        while self.turned.len() < count.min(self.capacity) {
            self.add_turned(renderer)?;
        }
        Ok(())
    }

    /// How many meshes the pool has made.
    #[cfg(test)]
    pub(crate) fn turned_len(&self) -> usize {
        self.turned.len()
    }

    /// A hidden mesh for a turned sprite, with its corners anywhere until it is handed out. Its
    /// corners are edited once now, so that the engine makes what it edits them in with the
    /// mesh, not on the frame that first places them.
    fn add_turned(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        let corner = MeshVertex::new(Vec2::ZERO, Vec2::ZERO, Color::WHITE);
        let geometry = MeshGeometry::indexed_triangles(vec![corner; TURNED_VERTEX_COUNT], TURNED_TRIANGLES.to_vec())?;
        let init = MeshInit::new(self.layer, self.placeholder.mesh(), geometry).visible(false);
        let item = renderer.create_mesh(init)?;
        renderer.update_mesh_vertices(item, |_| {})?;
        self.turned.push(PooledItem { item, applied: None });
        Ok(())
    }

    /// Starts a frame, with every item free.
    pub(crate) fn begin(&mut self) {
        self.used = 0;
        self.turned_used = 0;
    }

    /// Shows `shown` on the next free item, made now if the fight has never shown this many.
    /// Past the pool's capacity it shows nothing.
    pub(crate) fn show(&mut self, renderer: &mut Renderer, shown: ShownSprite) -> anyhow::Result<()> {
        let Some(placement) = shown.placement.as_flat_sprite() else {
            return self.show_turned(renderer, shown);
        };
        let shown = ShownSprite { placement, ..shown };
        if self.used == self.items.len() && self.items.len() < self.capacity {
            self.add_item(renderer)?;
        }
        let Some(pooled) = self.items.get_mut(self.used) else {
            return Ok(());
        };
        self.used += 1;
        let applied = Applied {
            source: shown.texture.source,
            placement: shown.placement,
            colors: shown.colors,
            depth: shown.depth,
        };
        if pooled.applied == Some(applied) {
            return Ok(());
        }
        pooled.applied = Some(applied);
        let placement = shown.placement;
        let flip = placement.flip;
        let colors = ItemColors::of(shown.colors, self.grey);
        renderer.update_sprite(
            pooled.item,
            SpriteMutation::new()
                .source(shown.texture.source.sprite())
                // A character's sprites, and what it and the fight make, aren't moved by a flip.
                .position(placement.position)
                .scale(placement.scale)
                .rotation(turn_radians(placement.angle))
                .origin(shown.texture.origin())
                .flip_h(flip.horizontal)
                .flip_v(flip.vertical)
                .blend(blend_mode(placement.blending))
                .color_mod(colors.color_mod)
                .color_transform(colors.transform)
                .z(shown.depth)
                .visible(true),
        )?;
        Ok(())
    }

    /// Shows a sprite only corners can place on the next free mesh, made now if the fight has never
    /// shown this many. What comes too near the eye or goes too far is cut off, and
    /// one wholly cut shows nothing.
    fn show_turned(&mut self, renderer: &mut Renderer, shown: ShownSprite) -> anyhow::Result<()> {
        let placement = shown.placement;
        let Some(corners) = placed_turned_corners(&placement, &shown.texture, Some(self.perspective)) else {
            return Ok(());
        };
        if self.turned_used == self.turned.len() && self.turned.len() < self.capacity {
            self.add_turned(renderer)?;
        }
        let Some(pooled) = self.turned.get_mut(self.turned_used) else {
            return Ok(());
        };
        self.turned_used += 1;
        let applied = Applied {
            source: shown.texture.source,
            placement,
            colors: shown.colors,
            depth: shown.depth,
        };
        if pooled.applied == Some(applied) {
            return Ok(());
        }
        pooled.applied = Some(applied);
        let colors = ItemColors::of(shown.colors, self.grey);
        renderer.update_mesh(
            pooled.item,
            MeshMutation::new()
                .source(shown.texture.source.mesh())
                .blend(blend_mode(placement.blending))
                .color_mod(colors.color_mod)
                .color_transform(colors.transform)
                .z(shown.depth)
                .visible(true),
        )?;
        renderer.update_mesh_vertices(pooled.item, |vertices| vertices.copy_from_slice(&corners))
    }

    /// Ends a frame: hides what showed on the last and not on this one, showing the placeholder,
    /// so that a hidden item keeps no sprite's image from being let go of.
    pub(crate) fn finish(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        let placeholder = self.placeholder;
        for pooled in &mut self.items[self.used..self.used_before.max(self.used)] {
            pooled.applied = None;
            renderer.update_sprite(
                pooled.item,
                SpriteMutation::new().source(placeholder.sprite()).visible(false),
            )?;
        }
        self.used_before = self.used;
        for pooled in &mut self.turned[self.turned_used..self.turned_used_before.max(self.turned_used)] {
            pooled.applied = None;
            renderer.update_mesh(
                pooled.item,
                MeshMutation::new().source(placeholder.mesh()).visible(false),
            )?;
        }
        self.turned_used_before = self.turned_used;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use engine::RenderPrimitive;
    use mugen_animations::Flip;
    use mugen_fight::PaletteColors;
    use mugen_geometry::Vec2;
    use mugen_sprites::Blending;

    use super::*;
    use crate::images::{HeldPart, ScreenImages};
    use crate::views::item_colors::grey_weights;

    const SIZES: PoolSizes = PoolSizes {
        initial: 2,
        capacity: 3,
    };
    const PERSPECTIVE: Perspective = Perspective {
        centre: Vec2::new(160.0, 120.0),
        eye_distance: crate::views::turned_sprite::EYE_DISTANCE,
    };

    struct Showing {
        renderer: Renderer,
        pool: SpritePool,
        texture: SpriteTexture,
    }

    impl Showing {
        fn new() -> Self {
            Self::with_sizes(SIZES)
        }

        fn with_sizes(sizes: PoolSizes) -> Self {
            let mut renderer = engine::host::RuntimeBuilder::new()
                .unwrap()
                .take_renderer(engine::RendererConfig::default())
                .unwrap();
            let mut images = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
            let white = images.white(&mut renderer).unwrap();
            let layer = renderer.create_layer(LayerConfig { priority: 0 }).unwrap();
            let pool =
                SpritePool::create(&mut renderer, layer, sizes, white, grey_weights().unwrap(), PERSPECTIVE).unwrap();
            let texture = SpriteTexture {
                source: white,
                size: Vec2::ONE,
                axis: Vec2::ZERO,
                held: HeldPart::whole(Vec2::ONE),
            };
            Self {
                renderer,
                pool,
                texture,
            }
        }

        /// Shows a sprite placed by each of `placements` in a frame, and returns how many are
        /// drawn.
        fn frame_of(&mut self, placements: &[SpritePlacement]) -> usize {
            self.pool.begin();
            for (index, placement) in placements.iter().enumerate() {
                let shown = ShownSprite {
                    texture: self.texture,
                    placement: *placement,
                    colors: PaletteColors::IDENTITY.into(),
                    depth: index as i32,
                };
                self.pool.show(&mut self.renderer, shown).unwrap();
            }
            self.pool.finish(&mut self.renderer).unwrap();
            let mut primitives: Vec<RenderPrimitive> = Vec::new();
            self.renderer.render_primitives_into(&mut primitives);
            primitives.len()
        }

        /// Shows `count` sprites in a frame, and returns how many are drawn.
        fn frame(&mut self, count: usize) -> usize {
            self.pool.begin();
            for index in 0..count {
                let shown = ShownSprite {
                    texture: self.texture,
                    placement: SpritePlacement {
                        position: Vec2::new(index as f32, 0.0),
                        scale: Vec2::ONE,
                        flip: Flip::default(),
                        angle: 0.0,
                        blending: Blending::None,
                        depth_angles: Vec2::ZERO,
                        shear: 0.0,
                        scale_after_turn: Vec2::ONE,
                    },
                    colors: PaletteColors::IDENTITY.into(),
                    depth: index as i32,
                };
                self.pool.show(&mut self.renderer, shown).unwrap();
            }
            self.pool.finish(&mut self.renderer).unwrap();
            let mut primitives: Vec<RenderPrimitive> = Vec::new();
            self.renderer.render_primitives_into(&mut primitives);
            primitives.len()
        }
    }

    #[test]
    fn a_pool_grows_to_the_most_a_frame_shows_and_keeps_its_items() {
        let mut showing = Showing::new();
        assert_eq!(showing.pool.len(), SIZES.initial);
        assert_eq!(showing.frame(1), 1);
        assert_eq!(showing.pool.len(), SIZES.initial, "a frame that needs fewer makes none");
        assert_eq!(showing.frame(3), 3);
        assert_eq!(showing.pool.len(), 3, "a frame that needs more makes them");
        assert_eq!(showing.frame(1), 1);
        assert_eq!(showing.pool.len(), 3, "and they stay, hidden");
    }

    #[test]
    fn past_its_capacity_a_pool_shows_what_it_can() {
        let mut showing = Showing::new();
        assert_eq!(showing.frame(SIZES.capacity + 2), SIZES.capacity);
        assert_eq!(showing.pool.len(), SIZES.capacity);
    }

    /// A sprite flipped, scaled and rotated about an axis off its middle.
    fn awkward_placement(depth_angles: Vec2) -> SpritePlacement {
        SpritePlacement {
            position: Vec2::new(150.0, 90.0),
            scale: Vec2::new(2.0, 1.5),
            flip: Flip {
                horizontal: true,
                vertical: false,
            },
            angle: 30.0,
            blending: Blending::None,
            depth_angles,
            shear: 0.0,
            scale_after_turn: Vec2::ONE,
        }
    }

    /// What one frame showing `placement` draws.
    fn drawn(placement: SpritePlacement) -> Vec<RenderPrimitive> {
        // The placeholder is one pixel: its axis is far off it, so every corner moves.
        drawn_as(placement, Vec2::ONE, Vec2::new(2.0, 5.0))
    }

    /// What one frame showing `placement` of a texture of `size` with its axis at `axis` draws.
    fn drawn_as(placement: SpritePlacement, size: Vec2, axis: Vec2) -> Vec<RenderPrimitive> {
        let mut showing = Showing::new();
        showing.texture.size = size;
        showing.texture.held = HeldPart::whole(size);
        showing.texture.axis = axis;
        showing.pool.begin();
        let shown = ShownSprite {
            texture: showing.texture,
            placement,
            colors: PaletteColors::IDENTITY.into(),
            depth: 0,
        };
        showing.pool.show(&mut showing.renderer, shown).unwrap();
        showing.pool.finish(&mut showing.renderer).unwrap();
        let mut primitives = Vec::new();
        showing.renderer.render_primitives_into(&mut primitives);
        primitives
    }

    /// A subtractive body's reflection is drawn subtracting, its colours scaled by the stage's
    /// reflection intensity. Follows Ikemen-GO.
    #[test]
    fn a_subtractive_reflection_subtracts_its_colours_scaled_by_its_intensity() {
        let body = SpritePlacement {
            position: Vec2::new(150.0, 90.0),
            scale: Vec2::ONE,
            flip: Flip::default(),
            angle: 0.0,
            blending: Blending::Subtract,
            depth_angles: Vec2::ZERO,
            shear: 0.0,
            scale_after_turn: Vec2::new(1.0, -1.0),
        };
        for (weight, share) in [(128, 0.5), (256, 1.0)] {
            let look = mugen_fight::PlayerLook {
                sprite: mugen_sprites::SpriteId::new(0, 0),
                body,
                shadow: None,
                reflection: Some(body),
                reflection_color_weight: weight,
            };
            let mut showing = Showing::new();
            showing.pool.begin();
            let shown = ShownSprite {
                texture: showing.texture,
                placement: look.reflection.unwrap(),
                colors: look.reflection_colors(PaletteColors::IDENTITY).into(),
                depth: 0,
            };
            showing.pool.show(&mut showing.renderer, shown).unwrap();
            showing.pool.finish(&mut showing.renderer).unwrap();
            let mut primitives = Vec::new();
            showing.renderer.render_primitives_into(&mut primitives);
            let [RenderPrimitive::Quad(quad)] = primitives.as_slice() else {
                panic!("one sprite item: {primitives:?}");
            };
            assert_eq!(quad.state.blend, BlendMode::Subtract, "{weight}");
            assert_eq!(quad.color_mod, Color::rgb(share, share, share), "{weight}");
        }
    }

    #[test]
    fn a_sprite_turned_by_almost_nothing_lands_where_its_item_would() {
        let [RenderPrimitive::Quad(quad)] = &drawn(awkward_placement(Vec2::ZERO))[..] else {
            panic!("a flat sprite is a sprite item");
        };
        let [RenderPrimitive::Mesh(mesh)] = &drawn(awkward_placement(Vec2::new(0.0, 0.001)))[..] else {
            panic!("a turned sprite is a mesh");
        };
        let corners: Vec<Vec2> = mesh.vertices().map(|vertex| vertex.position).collect();
        // A quad's corners go top left, top right, bottom left, bottom right; a mesh's go around.
        let [top_left, top_right, bottom_left, bottom_right] = quad.positions;
        for (corner, expected) in corners.iter().zip([top_left, top_right, bottom_right, bottom_left]) {
            assert!((*corner - expected).length() < 0.01, "{corner:?} at {expected:?}");
        }
    }

    #[test]
    fn a_turned_sprite_shows_in_perspective_and_hides_when_it_isnt_shown() {
        let mut showing = Showing::new();
        let turned = ShownSprite {
            texture: showing.texture,
            placement: awkward_placement(Vec2::new(0.0, 60.0)),
            colors: PaletteColors::IDENTITY.into(),
            depth: 0,
        };
        showing.pool.begin();
        showing.pool.show(&mut showing.renderer, turned).unwrap();
        showing.pool.finish(&mut showing.renderer).unwrap();
        let mut primitives = Vec::new();
        showing.renderer.render_primitives_into(&mut primitives);
        let [RenderPrimitive::Mesh(mesh)] = &primitives[..] else {
            panic!("one mesh");
        };
        assert!(mesh.vertices().any(|vertex| vertex.w != 1.0), "weighted for its depth");
        assert_eq!(showing.frame(0), 0, "hidden on a frame that doesn't show it");
    }

    /// How much of its height a stage's shadow keeps on the floor, as a stage's `yscale` says.
    const SHADOW_FLATTENING: f32 = 0.5;

    /// A stage's shadow of a sprite, leaned by `shear`, turned by `angle`, and mirrored and
    /// flattened on the floor.
    fn shadow_placement(angle: f32, shear: f32) -> SpritePlacement {
        SpritePlacement {
            position: Vec2::new(150.0, 200.0),
            scale: Vec2::new(2.0, 2.0),
            flip: Flip::default(),
            angle,
            blending: Blending::None,
            depth_angles: Vec2::ZERO,
            shear,
            scale_after_turn: Vec2::new(1.0, -SHADOW_FLATTENING),
        }
    }

    /// The size and axis of the sprite the shadows are of: its axis at the middle of its foot.
    const SHADOWED_SIZE: Vec2 = Vec2::new(4.0, 6.0);
    const SHADOWED_AXIS: Vec2 = Vec2::new(2.0, 6.0);

    /// A mesh's corners by the corner of the texture each shows: top left, top right, bottom
    /// right and bottom left.
    fn corners_by_texture(primitives: &[RenderPrimitive]) -> [Vec2; 4] {
        let [RenderPrimitive::Mesh(mesh)] = primitives else {
            panic!("a leaned or flattened turned shadow is a mesh");
        };
        let vertices: Vec<_> = mesh.vertices().collect();
        let most = |weigh: fn(Vec2) -> f32| {
            vertices
                .iter()
                .max_by(|one, other| weigh(one.uv).total_cmp(&weigh(other.uv)))
                .map(|vertex| vertex.position)
                .unwrap()
        };
        [
            most(|uv| -uv.x - uv.y),
            most(|uv| uv.x - uv.y),
            most(|uv| uv.x + uv.y),
            most(|uv| uv.y - uv.x),
        ]
    }

    /// Where each corner of the texture lands from the top left one, when the shadow is leaned
    /// first, each point moving right by the shear for each pixel it is below the axis once
    /// scaled, then turned by `placement`'s angle, then scaled after the turn.
    fn expected_shape(placement: &SpritePlacement) -> [Vec2; 3] {
        let turn = Transform2D::rotation(turn_radians(placement.angle));
        let [top_left, top_right, bottom_right, bottom_left] = [
            Vec2::ZERO,
            Vec2::new(SHADOWED_SIZE.x, 0.0),
            SHADOWED_SIZE,
            Vec2::new(0.0, SHADOWED_SIZE.y),
        ]
        .map(|corner| {
            let scaled = (corner - SHADOWED_AXIS) * placement.scale;
            let leaned = Vec2::new(scaled.x + placement.shear * scaled.y, scaled.y);
            turn.transform_point(leaned) * placement.scale_after_turn
        });
        [top_right - top_left, bottom_right - top_left, bottom_left - top_left]
    }

    /// Corners this close are the same: turning goes through sines and cosines.
    const CLOSE_CORNERS: f32 = 1e-3;

    #[test]
    fn a_shadow_is_leaned_and_turned_before_it_is_flattened() {
        for (angle, shear) in [(30.0, 0.5), (-45.0, -0.25), (90.0, 0.5), (0.0, 0.5)] {
            let placement = shadow_placement(angle, shear);
            let [top_left, top_right, bottom_right, bottom_left] =
                corners_by_texture(&drawn_as(placement, SHADOWED_SIZE, SHADOWED_AXIS));
            let shape = [top_right - top_left, bottom_right - top_left, bottom_left - top_left];
            let expected = expected_shape(&placement);
            for (side, expected_side) in shape.iter().zip(expected) {
                assert!(
                    side.distance(expected_side) < CLOSE_CORNERS,
                    "{angle} {shear}: {shape:?} for {expected:?}"
                );
            }
        }
    }

    #[test]
    fn an_unturned_shadow_leans_by_its_shear_over_its_flattening() {
        let shear = 0.5;
        let [top_left, _, _, bottom_left] =
            corners_by_texture(&drawn_as(shadow_placement(0.0, shear), SHADOWED_SIZE, SHADOWED_AXIS));
        // Its left side, from the texture's top to its foot, as it lies on the floor.
        let side = bottom_left - top_left;
        let lean = side.x.abs() / side.y.abs();
        assert!(
            (lean - shear / SHADOW_FLATTENING).abs() < CLOSE_CORNERS,
            "{lean} a pixel of its height on the floor"
        );
    }

    #[test]
    fn meshes_made_ahead_show_leaned_shadows_without_making_more() {
        for players in 2..=4 {
            let mut showing = Showing::with_sizes(PoolSizes {
                initial: 0,
                capacity: 8,
            });
            showing.texture.size = SHADOWED_SIZE;
            showing.texture.held = HeldPart::whole(SHADOWED_SIZE);
            showing.texture.axis = SHADOWED_AXIS;
            showing.pool.prepare_turned(&mut showing.renderer, players).unwrap();
            assert_eq!(showing.pool.turned_len(), players);
            let shadows: Vec<SpritePlacement> = (0..players)
                .map(|player| SpritePlacement {
                    position: Vec2::new(60.0 * player as f32, 200.0),
                    ..shadow_placement(0.0, 0.5)
                })
                .collect();
            for (shown, count) in [(&shadows[..], players), (&[][..], 0), (&shadows[..], players)] {
                assert_eq!(showing.frame_of(shown), count, "{players} players");
                assert_eq!(showing.pool.turned_len(), players, "{players} players: none made");
            }
        }
    }

    #[test]
    fn a_pool_makes_no_more_meshes_ahead_than_it_can_show() {
        let mut showing = Showing::new();
        showing
            .pool
            .prepare_turned(&mut showing.renderer, SIZES.capacity + 1)
            .unwrap();
        assert_eq!(showing.pool.turned_len(), SIZES.capacity);
    }

    #[test]
    fn a_shadow_neither_leaned_nor_turned_is_a_sprite_item() {
        let is_sprite_item = |placement: SpritePlacement| match &drawn_as(placement, SHADOWED_SIZE, SHADOWED_AXIS)[..] {
            [RenderPrimitive::Quad(_)] => true,
            [RenderPrimitive::Mesh(_)] => false,
            drawn => panic!("one item: {} drawn", drawn.len()),
        };
        assert!(is_sprite_item(shadow_placement(0.0, 0.0)), "flattened only");
        assert!(!is_sprite_item(shadow_placement(0.0, 0.5)), "leaned");
        assert!(!is_sprite_item(shadow_placement(30.0, 0.0)), "flattened once turned");
        // Mirrored on the floor without being flattened, a turned reflection is still a sprite.
        let reflection = SpritePlacement {
            scale_after_turn: Vec2::new(1.0, -1.0),
            ..shadow_placement(30.0, 0.0)
        };
        assert!(is_sprite_item(reflection), "mirrored alike once turned");
    }
}
