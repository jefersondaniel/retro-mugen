//! [`PortraitImages`]: the engine images of a session's portraits.
//!
//! Small portraits go into one atlas, freed as a whole when the session ends. Large
//! ones are few but big, and come and go as cursors move: each has images of its
//! own, freed on its own, because an atlas doesn't reuse its holes.

use std::collections::{HashMap, HashSet};

use engine::prelude::*;
use engine::Renderer;
use mugen_screens::CharacterReference;
use mugen_sprites::{Sprite, SpriteId, SpritePixels};
use retro_mugen_game::PortraitKind;

use crate::images::engine_values::engine_palette;
use crate::images::indexed_image_view;
use crate::images::sprite_texture::{HeldPart, ItemSource, SpriteTexture};
use crate::images::true_color::drawn_true_color_image;

/// Portraits show with the first colour of their palette transparent.
const PORTRAIT_MASK: MaskPolicy = MaskPolicy::Index0Transparent;

/// The image behind a large portrait, to free it.
enum LargeImage {
    Indexed(IndexedImage),
    TrueColor(Image),
}

struct LargePortrait {
    texture: SpriteTexture,
    image: LargeImage,
}

/// What a portrait shows now.
#[derive(Clone, Copy)]
pub struct PortraitLook {
    /// Its picture, once it has arrived.
    pub texture: Option<SpriteTexture>,
    /// Whether it is on its way, so what shows until it arrives does.
    pub waiting: bool,
}

/// The portraits that have arrived so far.
#[derive(Default)]
pub struct PortraitImages {
    /// Made with the session's first small portrait.
    small_atlas: Option<Atlas>,
    /// By character and the sprite the motif's portrait shows.
    small: HashMap<(CharacterReference, SpriteId), SpriteTexture>,
    /// By character and the sprite the motif's portrait shows: faces and versus sides may show
    /// different ones.
    large: HashMap<(CharacterReference, SpriteId), LargePortrait>,
    /// The victory screen's, while it shows.
    victory: Option<(CharacterReference, LargePortrait)>,
    unavailable: HashSet<(CharacterReference, PortraitKind)>,
    /// Goes up as portraits come and go, so views look only when it changed.
    revision: u64,
}

impl PortraitImages {
    /// Makes the images of a portrait. A portrait with no pixels counts as
    /// unavailable.
    pub fn add(
        &mut self,
        renderer: &mut Renderer,
        character: CharacterReference,
        kind: PortraitKind,
        sprite: Sprite,
    ) -> anyhow::Result<()> {
        self.revision += 1;
        if sprite.size.width == 0 || sprite.size.height == 0 {
            self.unavailable.insert((character, kind));
            return Ok(());
        }
        match kind {
            PortraitKind::Small(shown) => {
                let atlas = match self.small_atlas {
                    Some(atlas) => atlas,
                    None => *self.small_atlas.insert(renderer.create_atlas()?),
                };
                let texture = make_small(renderer, atlas, sprite)?;
                self.small.insert((character, shown), texture);
            }
            PortraitKind::Large(shown) => {
                let portrait = make_large(renderer, sprite)?;
                if let Some(replaced) = self.large.insert((character, shown), portrait) {
                    free_large(renderer, replaced)?;
                }
            }
            PortraitKind::Victory => {
                let portrait = make_large(renderer, sprite)?;
                if let Some((_, replaced)) = self.victory.replace((character, portrait)) {
                    free_large(renderer, replaced)?;
                }
            }
        }
        Ok(())
    }

    /// Notes that a portrait won't arrive.
    pub fn mark_unavailable(&mut self, character: CharacterReference, kind: PortraitKind) {
        self.revision += 1;
        self.unavailable.insert((character, kind));
    }

    /// The grid's portrait of `character`, showing its sprite `sprite`.
    pub fn small(&self, character: CharacterReference, sprite: SpriteId) -> Option<SpriteTexture> {
        self.small.get(&(character, sprite)).copied()
    }

    /// A large portrait of `character`, showing its sprite `sprite`.
    pub fn large(&self, character: CharacterReference, sprite: SpriteId) -> Option<SpriteTexture> {
        self.large.get(&(character, sprite)).map(|portrait| portrait.texture)
    }

    /// The victory screen's portrait of `character`, once it has arrived.
    pub fn victory(&self, character: CharacterReference) -> Option<SpriteTexture> {
        self.victory
            .as_ref()
            .filter(|(shown, _)| *shown == character)
            .map(|(_, portrait)| portrait.texture)
    }

    /// Frees the victory screen's portrait, with any item still showing it.
    pub fn drop_victory(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.revision += 1;
        if let Some((character, portrait)) = self.victory.take() {
            self.unavailable.remove(&(character, PortraitKind::Victory));
            free_large(renderer, portrait)?;
        }
        Ok(())
    }

    /// What a portrait of `character` shows now, `kind` saying which. `None` is a portrait that
    /// names no sprite: it shows nothing and waits for nothing.
    pub fn look(&self, character: CharacterReference, kind: Option<PortraitKind>) -> PortraitLook {
        let texture = match kind {
            Some(PortraitKind::Small(sprite)) => self.small(character, sprite),
            Some(PortraitKind::Large(sprite)) => self.large(character, sprite),
            Some(PortraitKind::Victory) => self.victory(character),
            None => None,
        };
        let waiting = kind.is_some_and(|kind| texture.is_none() && !self.is_unavailable(character, kind));
        PortraitLook { texture, waiting }
    }

    pub fn is_unavailable(&self, character: CharacterReference, kind: PortraitKind) -> bool {
        self.unavailable.contains(&(character, kind))
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Frees the large portraits of `character`, with any item still showing them.
    pub fn drop_large(&mut self, renderer: &mut Renderer, character: CharacterReference) -> anyhow::Result<()> {
        self.revision += 1;
        for (_, portrait) in self.large.extract_if(|(whose, _), _| *whose == character) {
            free_large(renderer, portrait)?;
        }
        Ok(())
    }

    /// Frees every portrait, with any item still showing them.
    pub fn clear(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.revision += 1;
        self.small.clear();
        self.unavailable.clear();
        if let Some(atlas) = self.small_atlas.take() {
            renderer.destroy_atlas(atlas)?;
        }
        for (_, portrait) in self.large.drain() {
            free_large(renderer, portrait)?;
        }
        if let Some((_, portrait)) = self.victory.take() {
            free_large(renderer, portrait)?;
        }
        Ok(())
    }
}

fn free_large(renderer: &mut Renderer, portrait: LargePortrait) -> anyhow::Result<()> {
    match portrait.image {
        LargeImage::Indexed(image) => renderer.unload_indexed_image(image)?,
        LargeImage::TrueColor(image) => renderer.unload_image(image)?,
    }
    Ok(())
}

/// A sprite's size and axis and the part of it its image holds, as an item needs them.
fn texture_of(sprite: &Sprite, held: HeldPart, source: ItemSource) -> SpriteTexture {
    SpriteTexture {
        source,
        size: Vec2::new(sprite.size.width as f32, sprite.size.height as f32),
        axis: Vec2::new(sprite.axis.x as f32, sprite.axis.y as f32),
        held,
    }
}

fn make_small(renderer: &mut Renderer, atlas: Atlas, mut sprite: Sprite) -> anyhow::Result<SpriteTexture> {
    let mut held = HeldPart::whole(sprite.size.as_vec2());
    let source = match &mut sprite.pixels {
        SpritePixels::Indexed {
            indices,
            palette,
            largest_index,
        } => {
            let view = indexed_image_view(sprite.size, indices, *largest_index)?;
            let image = renderer.create_indexed_image_in_from_view(atlas, view)?;
            ItemSource::PaletteVariant(renderer.palette_variant(image, engine_palette(palette)?, PORTRAIT_MASK)?)
        }
        SpritePixels::TrueColor { rgba, opaque } => {
            let (part, data) = drawn_true_color_image(sprite.size, std::mem::take(rgba), *opaque)?;
            held = part;
            ItemSource::Image(renderer.create_image_in(atlas, data)?)
        }
    };
    Ok(texture_of(&sprite, held, source))
}

fn make_large(renderer: &mut Renderer, mut sprite: Sprite) -> anyhow::Result<LargePortrait> {
    let mut held = HeldPart::whole(sprite.size.as_vec2());
    let (source, image) = match &mut sprite.pixels {
        SpritePixels::Indexed {
            indices,
            palette,
            largest_index,
        } => {
            let image =
                renderer.create_indexed_image_from_view(indexed_image_view(sprite.size, indices, *largest_index)?)?;
            let variant = renderer.palette_variant(image, engine_palette(palette)?, PORTRAIT_MASK)?;
            (ItemSource::PaletteVariant(variant), LargeImage::Indexed(image))
        }
        SpritePixels::TrueColor { rgba, opaque } => {
            let (part, data) = drawn_true_color_image(sprite.size, std::mem::take(rgba), *opaque)?;
            held = part;
            let image = renderer.create_image(data)?;
            (ItemSource::Image(image), LargeImage::TrueColor(image))
        }
    };
    Ok(LargePortrait {
        texture: texture_of(&sprite, held, source),
        image,
    })
}
