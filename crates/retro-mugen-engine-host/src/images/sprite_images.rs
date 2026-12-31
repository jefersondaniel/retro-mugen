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

use crate::images::gpu_budget::{create_kept_by_the_gpu, no_longer_kept};
use crate::images::palette_cache::{variant, PaletteCache};
use crate::images::screen_images::SCREEN_PAGE_SIZE;
use crate::images::sprite_texture::{HeldPart, ItemSource, SpriteTexture};
use crate::images::sprite_use::SpriteUse;
use crate::images::true_color::{drawn_true_color_image, read_again_from, true_color_image};
use crate::images::warm_up::WarmUp;
use crate::images::{indexed_image_view, DecodeBuffer};

/// The most texels on a side of a sprite that shares a page. Few larger ones fit on a page, and what
/// they leave empty can be more than they take: only two of 100 by 140 stand on a page of 256.
const SHARED_PAGE_SIDE: u32 = SCREEN_PAGE_SIZE / 4;

/// Whether an image of `size` texels takes a texture of its own, of its size alone.
fn takes_own_texture(size: Vec2) -> bool {
    size.max_element() > SHARED_PAGE_SIDE as f32
}

/// Bytes per pixel of a true-colour image.
const RGBA_BYTES: usize = 4;

/// What the engine holds for one sprite.
struct SpriteImages {
    image: EngineImage,
    size: Vec2,
    axis: Vec2,
    held: HeldPart,
    /// What only the GPU holds of it, by which it raised the GPU's budget.
    only_on_the_gpu: u64,
    /// When it was last asked for, counted in the sprites its screen asked for.
    last_asked: u64,
    /// Whether its image has a texture of its own, outside the atlas.
    own_texture: bool,
}

impl SpriteImages {
    /// What its pixels take.
    fn bytes(&self) -> u64 {
        match self.image {
            EngineImage::Indexed { .. } => pixels(self.held.size),
            EngineImage::TrueColor(_) => true_color_bytes(self.held.size),
        }
    }
}

fn pixels(size: Vec2) -> u64 {
    size.x as u64 * size.y as u64
}

fn true_color_bytes(size: Vec2) -> u64 {
    pixels(size) * RGBA_BYTES as u64
}

/// Which image of a file: a sprite's, of all of it or of what it draws.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct ImageKey {
    sprite: SpriteId,
    whole: bool,
}

/// An image a screen could let go of.
#[derive(Clone, Copy)]
pub(crate) struct HeldSprite {
    /// Which of the screen's files it is from.
    pub(crate) file: usize,
    pub(crate) image: ImageKey,
    pub(crate) last_asked: u64,
    /// What its pixels take.
    pub(crate) bytes: u64,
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
    sprites: HashMap<ImageKey, Option<SpriteImages>>,
    palettes: PaletteCache,
    /// What the images with a texture of their own take, which the atlas doesn't count.
    own_texture_bytes: u64,
}

impl SpriteFileImages {
    pub(crate) fn new(file: &Arc<SpriteFile>, atlas: Atlas) -> Self {
        Self {
            file: file.clone(),
            atlas,
            sprites: HashMap::new(),
            palettes: PaletteCache::default(),
            own_texture_bytes: 0,
        }
    }

    /// What its images outside the atlas take.
    pub(crate) fn own_texture_bytes(&self) -> u64 {
        self.own_texture_bytes
    }

    /// Frees the images outside the atlas, with what still shows them.
    pub(crate) fn destroy_own_textures(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        let images = self.sprites.into_values().flatten();
        for images in images.filter(|images| images.own_texture) {
            // The items are gone but for a screen left midway: only then is every item looked at.
            match images.image {
                EngineImage::Indexed { image, .. } => {
                    if !renderer.unload_indexed_image_if_unused(image)? {
                        renderer.unload_indexed_image(image)?;
                    }
                }
                EngineImage::TrueColor(image) => {
                    if !renderer.unload_image_if_unused(image)? {
                        renderer.unload_image(image)?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn holds(&self, file: &Arc<SpriteFile>) -> bool {
        Arc::ptr_eq(&self.file, file)
    }

    /// A sprite ready to draw as `drawn` says. The sprite is decoded, into `buffer`, and its
    /// image made the first time; the variant for a mask the first time
    /// that mask is asked for. With `read_again`, a true-colour sprite's pixels are read from the
    /// file when the GPU needs them again, not held for it, unless the use that makes it repeats
    /// it. A sprite has one image for each `whole`, repeated or not. `asked` counts the sprites its screen asked for.
    pub(crate) fn texture(
        &mut self,
        renderer: &mut Renderer,
        id: SpriteId,
        drawn: SpriteUse,
        read_again: bool,
        buffer: &mut DecodeBuffer,
        asked: u64,
    ) -> anyhow::Result<Option<FoundTexture>> {
        let SpriteUse { mask, whole, repeats } = drawn;
        let mut made_now = false;
        let images = match self.sprites.entry(ImageKey { sprite: id, whole }) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                made_now = true;
                let made = make_images(
                    renderer,
                    self.atlas,
                    &self.file,
                    id,
                    whole,
                    read_again && !repeats,
                    &mut self.palettes,
                    buffer,
                )?;
                if let Some(made) = made.as_ref().filter(|made| made.own_texture) {
                    self.own_texture_bytes += made.bytes();
                }
                entry.insert(made)
            }
        };
        let Some(images) = images else { return Ok(None) };
        images.last_asked = asked;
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
                held: images.held,
            },
            made_now,
        }))
    }

    /// Adds every image it holds to `held`, as those of the screen's file `file`.
    pub(crate) fn list_held(&self, file: usize, held: &mut Vec<HeldSprite>) {
        held.extend(self.sprites.iter().filter_map(|(&image, images)| {
            images.as_ref().map(|images| HeldSprite {
                file,
                image,
                last_asked: images.last_asked,
                bytes: images.bytes(),
            })
        }));
    }

    /// Lets go of the image `key` names unless an item draws it, shown or hidden: it is made again
    /// when it is next asked for.
    pub(crate) fn let_go_if_unused(
        &mut self,
        renderer: &mut Renderer,
        key: ImageKey,
        warm_up: &mut WarmUp,
    ) -> anyhow::Result<()> {
        let Some(Some(images)) = self.sprites.get(&key) else {
            return Ok(());
        };
        let only_on_the_gpu = images.only_on_the_gpu;
        match images.image {
            EngineImage::Indexed {
                image, masked, opaque, ..
            } => {
                if !renderer.unload_indexed_image_if_unused(image)? {
                    return Ok(());
                }
                for variant in [masked, opaque].into_iter().flatten() {
                    warm_up.forget(ItemSource::PaletteVariant(variant));
                }
            }
            EngineImage::TrueColor(image) => {
                if !renderer.unload_image_if_unused(image)? {
                    return Ok(());
                }
                warm_up.forget(ItemSource::Image(image));
            }
        }
        if images.own_texture {
            self.own_texture_bytes -= images.bytes();
        }
        self.sprites.remove(&key);
        no_longer_kept(renderer, only_on_the_gpu);
        Ok(())
    }

    /// What only the GPU holds of its images.
    pub(crate) fn only_on_the_gpu(&self) -> u64 {
        self.sprites
            .values()
            .flatten()
            .map(|images| images.only_on_the_gpu)
            .sum()
    }
}

/// Decodes a sprite into `buffer` and makes its engine image, of all of it when `whole`, else of
/// what it draws where its pixels are true-colour, in `atlas` or with a texture of its own
/// ([`takes_own_texture`]). Then gives its indices back. `None` when the sprite is missing, can't
/// be decoded or is empty.
#[allow(clippy::too_many_arguments)]
fn make_images(
    renderer: &mut Renderer,
    atlas: Atlas,
    file: &Arc<SpriteFile>,
    id: SpriteId,
    whole: bool,
    read_again: bool,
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
    let mut only_on_the_gpu = 0;
    let own_texture;
    let (held, engine_image) = match image.pixels {
        SpritePixels::Indexed {
            indices,
            palette,
            largest_index,
        } => {
            own_texture = takes_own_texture(size);
            let view = indexed_image_view(image.size, &indices, largest_index)?;
            let made = match own_texture {
                true => renderer.create_indexed_image_from_view(view)?,
                false => renderer.create_indexed_image_in_from_view(atlas, view)?,
            };
            buffer.give_back(indices);
            let image = EngineImage::Indexed {
                image: made,
                palette: palettes.add(&palette)?,
                masked: None,
                opaque: None,
            };
            (HeldPart::whole(size), image)
        }
        SpritePixels::TrueColor { rgba, opaque } => {
            let (held, data) = if whole {
                let data = true_color_image(image.size.width, image.size.height, rgba, opaque)?;
                (HeldPart::whole(size), data)
            } else {
                drawn_true_color_image(image.size, rgba, opaque)?
            };
            own_texture = takes_own_texture(held.size);
            // The engine draws a larger one from tiles the program holds, so the GPU needn't keep
            // more for it.
            let one_texture = held.size.max_element() <= renderer.max_texture_size() as f32;
            let made = match own_texture {
                true if read_again && one_texture => {
                    only_on_the_gpu = true_color_bytes(held.size);
                    create_kept_by_the_gpu(renderer, read_again_from(data, file, id, whole), only_on_the_gpu)?
                }
                true => renderer.create_image(data)?,
                false => renderer.create_image_in(atlas, data)?,
            };
            (held, EngineImage::TrueColor(made))
        }
    };
    Ok(Some(SpriteImages {
        image: engine_image,
        size,
        axis,
        held,
        only_on_the_gpu,
        last_asked: 0,
        own_texture,
    }))
}
