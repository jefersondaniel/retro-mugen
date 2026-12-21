//! [`SpriteFileImages`]: the engine images made from one sprite file, in a
//! screen's atlas.
//!
//! The entry holds its file's `Arc`. Files are told apart by address, and
//! holding the `Arc` keeps that address from going to another file while
//! the entry exists.

use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::sync::Arc;

use engine::prelude::*;
use engine::Renderer;
use mugen_sprites::{SpriteFile, SpriteId, SpritePixels};

use crate::images::palette_cache::{variant, PaletteCache};
use crate::images::sprite_texture::{ItemSource, SpriteTexture};
use crate::images::true_color::true_color_image;
use crate::images::{indexed_image_view, DecodeBuffer};

/// What the engine holds for one sprite.
struct SpriteImages {
    image: EngineImage,
    size: Vec2,
    axis: Vec2,
}

enum EngineImage {
    /// An indexed image with its palette, and the variants drawn so far.
    Indexed {
        image: IndexedImage,
        palette: usize,
        masked: Option<PaletteVariant>,
        opaque: Option<PaletteVariant>,
    },
    TrueColor(Image),
}

/// A sprite's texture, and whether it was made just now: a texture asked for again isn't.
pub(crate) struct FoundTexture {
    pub(crate) texture: SpriteTexture,
    pub(crate) made_now: bool,
}

/// The engine images of one sprite file.
pub(crate) struct SpriteFileImages {
    file: Arc<SpriteFile>,
    atlas: Atlas,
    /// `None` for a sprite that is missing or can't be decoded, so it is
    /// not tried again.
    sprites: HashMap<SpriteId, Option<SpriteImages>>,
    palettes: PaletteCache,
}

impl SpriteFileImages {
    pub(crate) fn new(file: &Arc<SpriteFile>, atlas: Atlas) -> Self {
        Self {
            file: file.clone(),
            atlas,
            sprites: HashMap::new(),
            palettes: PaletteCache::default(),
        }
    }

    pub(crate) fn holds(&self, file: &Arc<SpriteFile>) -> bool {
        Arc::ptr_eq(&self.file, file)
    }

    /// A sprite ready to draw with `mask`. The sprite is decoded, into `buffer`, and its
    /// image made the first time; the variant for a mask the first time
    /// that mask is asked for.
    pub(crate) fn texture(
        &mut self,
        renderer: &mut Renderer,
        id: SpriteId,
        mask: MaskPolicy,
        buffer: &mut DecodeBuffer,
    ) -> anyhow::Result<Option<FoundTexture>> {
        let mut made_now = false;
        let images = match self.sprites.entry(id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                made_now = true;
                entry.insert(make_images(
                    renderer,
                    self.atlas,
                    &self.file,
                    id,
                    &mut self.palettes,
                    buffer,
                )?)
            }
        };
        let Some(images) = images else { return Ok(None) };
        let source = match &mut images.image {
            EngineImage::Indexed {
                image,
                palette,
                masked,
                opaque,
            } => {
                let slot = match mask {
                    MaskPolicy::Index0Transparent => masked,
                    MaskPolicy::Opaque => opaque,
                };
                let palettes = &self.palettes;
                let palette = *palette;
                made_now |= slot.is_none();
                ItemSource::PaletteVariant(variant(renderer, slot, *image, || palettes.engine(palette), mask)?)
            }
            EngineImage::TrueColor(image) => ItemSource::Image(*image),
        };
        Ok(Some(FoundTexture {
            texture: SpriteTexture {
                source,
                size: images.size,
                axis: images.axis,
            },
            made_now,
        }))
    }
}

/// Decodes a sprite into `buffer` and makes its engine image in `atlas`, then gives its indices
/// back. `None` when the sprite is missing, can't be decoded or is empty.
fn make_images(
    renderer: &mut Renderer,
    atlas: Atlas,
    file: &SpriteFile,
    id: SpriteId,
    palettes: &mut PaletteCache,
    buffer: &mut DecodeBuffer,
) -> anyhow::Result<Option<SpriteImages>> {
    if !file.contains(id) {
        return Ok(None);
    }
    let image = match file.decode_reusing(id, buffer.lend()) {
        Ok(image) if image.size.width > 0 && image.size.height > 0 => image,
        Ok(empty) => {
            buffer.give_back_unmade(empty);
            return Ok(None);
        }
        Err(_) => return Ok(None),
    };
    let size = Vec2::new(image.size.width as f32, image.size.height as f32);
    let axis = Vec2::new(image.axis.x as f32, image.axis.y as f32);
    let engine_image = match image.pixels {
        SpritePixels::Indexed {
            indices,
            palette,
            largest_index,
        } => {
            let made = renderer
                .create_indexed_image_in_from_view(atlas, indexed_image_view(image.size, &indices, largest_index)?)?;
            buffer.give_back(indices);
            EngineImage::Indexed {
                image: made,
                palette: palettes.add(&palette)?,
                masked: None,
                opaque: None,
            }
        }
        SpritePixels::TrueColor { rgba } => EngineImage::TrueColor(
            renderer.create_image_in(atlas, true_color_image(image.size.width, image.size.height, rgba)?)?,
        ),
    };
    Ok(Some(SpriteImages {
        image: engine_image,
        size,
        axis,
    }))
}
