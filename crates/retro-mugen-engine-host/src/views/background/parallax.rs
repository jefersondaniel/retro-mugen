//! A parallax element: one mesh with a quad per sprite row, whose rows move
//! at different speeds.

use engine::prelude::*;
use engine::Renderer;
use mugen_backgrounds::{
    parallax_row_height, parallax_rows, BackgroundControllerKind, BackgroundElement, BackgroundKind, ElementLook,
    ParallaxRow, ParallaxWidths, TileCount,
};
use mugen_geometry::Size;
use mugen_sprites::Blending;

use crate::images::{blend_mode, BoundSpriteFile, ScreenImages, SpriteTexture};
use crate::views::background::copy_plan::{element_use, element_window, LayerWindow};
use crate::views::background_view::BackgroundSource;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::view_layers::ViewLayers;

/// The corners of a row's quad, and the two triangles that cover it.
const VERTICES_PER_ROW: usize = 4;
const QUAD_INDICES: [u32; 6] = [0, 1, 2, 0, 2, 3];
/// How a picture that repeats wraps: repeating across, and always clamped down, so its top and
/// bottom rows blend with nothing past them.
const REPEATING_ACROSS: MeshWrap = MeshWrap::new(TextureWrap::Repeat, TextureWrap::ClampToEdge);

/// The vertices of a parallax element, in output pixels, four for each row, and how its picture
/// wraps. Filled again in place when the element moves. Its triangles are two for each row,
/// whatever the rows show, so they are made only with the engine's copy of the mesh.
#[derive(Default)]
pub(crate) struct ParallaxMesh {
    vertices: Vec<MeshVertex>,
    /// Whether the picture repeats across: when the element is tiled across. It never repeats
    /// down.
    repeats_across: bool,
}

impl ParallaxMesh {
    pub(crate) fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }

    /// Describes the element's rows for `look`, then rows that cover nothing up to `rows` in
    /// all, so a frame of fewer rows keeps the number of vertices.
    ///
    /// A flipped frame mirrors the rows: horizontally each around where it is placed, vertically
    /// all around the element's axis (see [`parallax_rows`]).
    ///
    /// An animated parallax frame moves the rows by its offset, neither offset scaled by the
    /// frame's own scale. Its vertical offset moves them down, scaled as the rows' height is, as
    /// the element placed that much lower would be. Its horizontal one slides every row across
    /// alike, scaled as the top row is stretched across ([`top_row_stretch`]), so the rows lean
    /// as they would unmoved. Follows Ikemen-GO, which leans a parallax from where it is placed
    /// and then moves the whole picture by its frame's offset.
    ///
    /// The picture repeats across when the element is tiled across, and clamps otherwise, each row
    /// then spanning its picture exactly; whatever widths its rows stretch to only lean them. It
    /// always clamps down. Rows are drawn where they are placed, flipped or not, paletted or
    /// true-colour alike. Follows Ikemen-GO.
    ///
    /// `vertical_scale` is the rows' vertical scale in percent ([`rows_vertical_scale`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fill(
        &mut self,
        element: &BackgroundElement,
        widths: ParallaxWidths,
        texture: &SpriteTexture,
        look: &ElementLook,
        source: &BackgroundSource,
        vertical_scale: f32,
        rows: usize,
    ) {
        self.vertices.clear();
        self.repeats_across = may_repeat_across(element);
        let space = source.space;
        let screen = space.size();
        let size = Size::new(texture.size.x as u32, texture.size.y as u32);
        let position = space.centered_to_output(look.placement.position);
        // A stage's `xscale` and `yscale` scale its rows on each axis by its own. Follows
        // Ikemen-GO.
        let space_scale = space.scale_per_axis();
        let scale = space_scale * look.picture.scale;
        // Rows are placed from the screen's centre: pass the position relative to it. A frame's
        // offset moves them down by as many rows of the element's own height, and slides them all
        // across by as many of its top row's stretched pixels, after they are leaned.
        let element_scale = look.placement.element_scale;
        let frame_offset = look.placement.frame_offset;
        let unscaled_row_height = parallax_row_height(vertical_scale, space_scale.y * element_scale.y);
        let frame_drop = frame_offset.y * unscaled_row_height;
        let frame_slide = frame_offset.x * top_row_stretch(widths, size.width) * element_scale.x * space_scale.x;
        let relative = Vec2::new(position.x - space.offset.x - screen.x / 2.0, position.y + frame_drop);
        let flip = look.picture.flip;
        let rows_drawn = parallax_rows(
            widths,
            vertical_scale,
            size,
            texture.axis,
            relative,
            scale,
            screen,
            flip.vertical,
        );
        for row in rows_drawn {
            if row.width <= 0.0 {
                continue;
            }
            let ParallaxRow {
                source_row,
                left,
                anchor,
                top,
                width,
                height,
            } = row;
            let left = if flip.horizontal {
                2.0 * anchor - left - width
            } else {
                left
            } + space.offset.x
                + frame_slide;
            // A row tiled without end fills the screen's width.
            let (from, to) = match element.tiling.x {
                TileCount::Infinite => (space.offset.x, space.offset.x + screen.x),
                TileCount::Repeated(copies) => (left, left + width * copies as f32),
                TileCount::Once => (left, left + width),
            };
            let mut v_top = source_row as f32 / size.height as f32;
            let mut v_bottom = (source_row + 1) as f32 / size.height as f32;
            if flip.vertical {
                std::mem::swap(&mut v_top, &mut v_bottom);
            }
            // How many of its pictures the row reaches across, from the picture's left edge: one
            // exactly, edge to edge, when it isn't tiled.
            let (u_from, u_to) = match element.tiling.x {
                TileCount::Once => (0.0, 1.0),
                TileCount::Infinite | TileCount::Repeated(_) => ((from - left) / width, (to - left) / width),
            };
            let (u_from, u_to) = match flip.horizontal {
                true => (1.0 - u_from, 1.0 - u_to),
                false => (u_from, u_to),
            };
            let vertex =
                |x: f32, y: f32, u: f32, v: f32| MeshVertex::new(Vec2::new(x, y), Vec2::new(u, v), Color::WHITE);
            self.add_row([
                vertex(from, top, u_from, v_top),
                vertex(to, top, u_to, v_top),
                vertex(to, top + height, u_to, v_bottom),
                vertex(from, top + height, u_from, v_bottom),
            ]);
        }
        // Rows that cover nothing, where the others are, so they don't widen the mesh's bounds.
        let corner = self.vertices.first().map_or(Vec2::ZERO, |vertex| vertex.position);
        while self.vertices.len() < rows * VERTICES_PER_ROW {
            self.add_row([MeshVertex::new(corner, Vec2::ZERO, Color::WHITE); VERTICES_PER_ROW]);
        }
    }

    fn add_row(&mut self, corners: [MeshVertex; VERTICES_PER_ROW]) {
        self.vertices.extend(corners);
    }

    /// The engine's copy of the mesh, with the two triangles of each row.
    fn geometry(&self) -> anyhow::Result<MeshGeometry> {
        let rows = self.vertices.len() / VERTICES_PER_ROW;
        let indices = (0..rows)
            .flat_map(|row| {
                let first = (row * VERTICES_PER_ROW) as u32;
                QUAD_INDICES.map(|index| first + index)
            })
            .collect();
        MeshGeometry::indexed_triangles(self.vertices.clone(), indices)
    }

    /// How the picture wraps past its edges: repeating across when the element is tiled across.
    pub(crate) fn wrap(&self) -> MeshWrap {
        match self.repeats_across {
            true => REPEATING_ACROSS,
            false => MeshWrap::CLAMP_TO_EDGE,
        }
    }

    /// A new mesh item's starting values.
    pub(crate) fn init(
        &self,
        layer: LayerId,
        texture: &SpriteTexture,
        look: &ElementLook,
        clip: Option<ItemClip>,
        z: i32,
    ) -> anyhow::Result<MeshInit> {
        let geometry = self.geometry()?;
        Ok(MeshInit {
            wrap: self.wrap(),
            z,
            blend: blend_mode(look.picture.blending),
            clip,
            ..MeshInit::new(layer, texture.source.mesh(), geometry)
        })
    }
}

/// The vertical scale of a parallax element's rows, in percent, with the camera where `source`
/// has it: its height zoomed as the view is, not where the element scrolls to
/// ([`BackgroundElement::parallax_vertical_scale`]).
pub(crate) fn rows_vertical_scale(element: &BackgroundElement, source: &BackgroundSource) -> f32 {
    element
        .parallax_vertical_scale(source.parallax_camera_height)
        .expect("only a parallax element has a mesh")
}

/// How many of a parallax element's own pixels its top row spans for each pixel of its picture,
/// `sprite_width` wide: its top width over the picture's width for `width`, or its top
/// `xscale`. Follows Ikemen-GO, which moves a parallax animation's frame across by its offset at
/// this scale.
fn top_row_stretch(widths: ParallaxWidths, sprite_width: u32) -> f32 {
    match widths {
        ParallaxWidths::Centered { top, .. } => top / sprite_width.max(1) as f32,
        ParallaxWidths::Skewed { top, .. } => top,
    }
}

/// Whether an element's picture repeats across: when its `tile` repeats it across, and only
/// then. Such an element warms up the copy of each picture that repeating samples, with the
/// screen's images, so showing it makes and uploads nothing. Follows Ikemen-GO, which repeats a
/// parallax element across by its `tile` alone, whatever widths its rows stretch to.
pub(crate) fn may_repeat_across(element: &BackgroundElement) -> bool {
    element.tiling.x != TileCount::Once
}

/// Warms up what a parallax element's picture `texture` samples repeating, if it repeats. Its
/// rows' widths don't change whether it does.
pub(crate) fn warm_up_repeating(
    images: &mut ScreenImages,
    element: &BackgroundElement,
    _widths: ParallaxWidths,
    texture: &SpriteTexture,
) {
    if may_repeat_across(element) {
        images.warm_up_mesh(texture.source, REPEATING_ACROSS);
    }
}

/// A parallax element that moves, on a layer of its own. Its mesh has a quad for every row of
/// the tallest picture it can show, made when it loads, so moving it or showing another frame
/// rewrites its vertices in place, which allocates nothing.
pub(crate) struct MovingParallax {
    layer: LayerId,
    /// The sprite file it draws from, found once: an animation changing its picture looks
    /// for nothing.
    sprites: BoundSpriteFile,
    texture: Option<SpriteTexture>,
    item: Option<ItemId>,
    mesh: ParallaxMesh,
    /// The rows of the tallest picture it can show.
    rows: usize,
    applied: Option<ElementLook>,
    /// The rows' vertical scale the mesh was filled for, which the camera's height changes
    /// whether the element's look changes or not.
    applied_vertical_scale: f32,
    /// How the mesh blends now, which a blank frame doesn't change.
    blending: Blending,
    /// Its layer's clip, which follows its window.
    window: LayerWindow,
}

impl MovingParallax {
    /// `None` when its window is empty, or no picture it can show exists, so it can never show.
    /// `index` is the element's place in the background.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        source: &BackgroundSource,
        index: usize,
        element: &BackgroundElement,
        look: &ElementLook,
        clips_move: bool,
    ) -> anyhow::Result<Option<Self>> {
        let BackgroundKind::Parallax { widths, .. } = element.kind else {
            return Ok(None);
        };
        let empty =
            element_window(element, source).is_some_and(|window| window.width() <= 0.0 || window.height() <= 0.0);
        if empty && !clips_move {
            return Ok(None);
        }
        let Some((rows, any_texture)) = tallest_picture(renderer, images, source, index, element, widths)? else {
            return Ok(None);
        };
        let layer = view_layers.create_layer(renderer, priorities)?;
        let mut window = LayerWindow::default();
        window.follow(renderer, layer, element, source)?;
        let texture = images.sprite(renderer, source.sprites, look.picture.sprite, element_use(element))?;
        // Made now, hidden, even when the first frame is blank, so no frame makes it.
        let mut mesh = ParallaxMesh::default();
        let vertical_scale = rows_vertical_scale(element, source);
        mesh.fill(
            element,
            widths,
            texture.as_ref().unwrap_or(&any_texture),
            look,
            source,
            vertical_scale,
            rows,
        );
        let mut init = mesh.init(layer, texture.as_ref().unwrap_or(&any_texture), look, None, 0)?;
        init.visible = false;
        let item = renderer.create_mesh(init)?;
        // The first rewrite of a mesh's vertices makes the engine's room for them: make it now.
        renderer.update_mesh_vertices(item, |current| current.copy_from_slice(&mesh.vertices))?;
        Ok(Some(Self {
            layer,
            sprites: images.bind(source.sprites),
            texture,
            item: Some(item),
            mesh,
            rows,
            applied: None,
            applied_vertical_scale: vertical_scale,
            blending: look.picture.blending,
            window,
        }))
    }

    /// The layer it has to itself.
    pub(crate) fn layer(&self) -> LayerId {
        self.layer
    }

    /// Moves the whole element by `shift`, in output pixels: its layer, not its rows.
    pub(crate) fn shift(&self, renderer: &mut Renderer, shift: Vec2) -> anyhow::Result<()> {
        renderer.set_layer_transform(self.layer, Transform2D::translation(shift))?;
        Ok(())
    }

    /// Shows `look`. An animated parallax changes its picture with each frame, from the images
    /// made when the background loaded; a frame without one hides it.
    pub(crate) fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        source: &BackgroundSource,
        element: &BackgroundElement,
        look: ElementLook,
    ) -> anyhow::Result<()> {
        if !self.window.follow(renderer, self.layer, element, source)?.shows {
            if let Some(item) = self.item.filter(|_| self.applied.is_some()) {
                renderer.update_mesh(item, MeshMutation::new().visible(false))?;
            }
            // Shown again from scratch once its window has room.
            self.applied = None;
            return Ok(());
        }
        let vertical_scale = rows_vertical_scale(element, source);
        if self.applied == Some(look) && self.applied_vertical_scale == vertical_scale {
            return Ok(());
        }
        self.applied_vertical_scale = vertical_scale;
        let first = self.applied.is_none();
        let picture_changed = first
            || self
                .applied
                .is_some_and(|applied| applied.picture.sprite != look.picture.sprite);
        self.applied = Some(look);
        if picture_changed {
            self.texture = images.bound_sprite(renderer, self.sprites, look.picture.sprite, element_use(element))?;
        }
        let Some(item) = self.item else {
            return Ok(());
        };
        let Some(texture) = &self.texture else {
            renderer.update_mesh(item, MeshMutation::new().visible(false))?;
            return Ok(());
        };
        let blend_changed = self.blending != look.picture.blending;
        self.blending = look.picture.blending;
        let BackgroundKind::Parallax { widths, .. } = element.kind else {
            return Ok(());
        };
        let before = self.mesh.vertices.len();
        // How it wraps follows its tiling alone, set when it was made.
        self.mesh
            .fill(element, widths, texture, &look, source, vertical_scale, self.rows);
        let mut mutation = MeshMutation::new().visible(look.shown);
        if picture_changed {
            mutation = mutation.source(texture.source.mesh());
        }
        if blend_changed {
            mutation = mutation.blend(blend_mode(look.picture.blending));
        }
        if self.mesh.vertices.len() == before {
            let vertices = &self.mesh.vertices;
            renderer.update_mesh_vertices(item, |current| current.copy_from_slice(vertices))?;
        } else {
            // Only a picture that wasn't made when it loaded is taller than the mesh.
            mutation = mutation.geometry(self.mesh.geometry()?);
        }
        renderer.update_mesh(item, mutation)?;
        Ok(())
    }
}

/// How many rows the tallest picture of element `index` has, and one of its pictures: its
/// sprite, the frames of its action and those of any action an `Anim` controller gives it, all
/// made already, and each warmed up repeating if it may repeat. `None` when none exists.
fn tallest_picture(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    source: &BackgroundSource,
    index: usize,
    element: &BackgroundElement,
    widths: ParallaxWidths,
) -> anyhow::Result<Option<(usize, SpriteTexture)>> {
    let controller_actions = source
        .definition
        .controllers
        .iter()
        .filter_map(|controller| match controller.kind {
            // An Anim controller switches every element it targets to its action, one that shows a
            // still sprite too. Follows Ikemen-GO.
            BackgroundControllerKind::Animation(action) if controller.targets.contains(&index) => Some(action),
            _ => None,
        });
    let animations = element
        .kind
        .action()
        .into_iter()
        .chain(controller_actions)
        .filter_map(|action| source.animations.get(action));
    let sprites = element
        .kind
        .still_sprite()
        .into_iter()
        .chain(animations.flat_map(|animation| animation.sprites()));
    let mut tallest: Option<(usize, SpriteTexture)> = None;
    for sprite in sprites {
        if tallest.is_some() && !images.has_room(renderer) {
            break;
        }
        let Some(texture) = images.sprite(renderer, source.sprites, sprite, element_use(element))? else {
            continue;
        };
        warm_up_repeating(images, element, widths, &texture);
        let rows = texture.size.y as usize;
        if tallest.as_ref().is_none_or(|(most, _)| rows > *most) {
            tallest = Some((rows, texture));
        }
    }
    Ok(tallest)
}

#[cfg(test)]
mod top_row_stretch_tests {
    use super::*;

    /// A sprite's width in its own pixels.
    const SPRITE_WIDTH: u32 = 4;

    #[test]
    fn a_frame_slides_by_the_top_rows_stretch_whichever_key_widens_the_rows() {
        let centered = ParallaxWidths::Centered {
            top: 400.0,
            bottom: 1200.0,
        };
        assert_eq!(
            top_row_stretch(centered, SPRITE_WIDTH),
            100.0,
            "width: top width over the sprite's"
        );
        let skewed = ParallaxWidths::Skewed { top: 1.5, bottom: 3.0 };
        assert_eq!(top_row_stretch(skewed, SPRITE_WIDTH), 1.5, "xscale: its top scale");
    }
}
