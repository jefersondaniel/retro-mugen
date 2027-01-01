//! [`PortraitImages`]: the engine images of a session's portraits.
//!
//! Small portraits go into one atlas, freed as a whole when the session ends. Large
//! ones are few but big, and come and go as cursors move: each has images of its
//! own, freed on its own, because an atlas doesn't reuse its holes.
//!
//! An image of a large true-colour portrait holds only the part of the sprite that shows in a
//! place ([`PortraitPart`]), without the edges that draw nothing. Each place has an image of its
//! own, so that the versus screen's can stay while the select screen's go; one whose part is within
//! another's shares it. All those of a sprite never take more than the whole ([`image_parts`]).
//!
//! A paletted portrait is held whole. It takes a quarter of the memory, and it is sampled at the
//! nearest pixel: where a sample falls halfway between two, an image that starts elsewhere could
//! show the other one.

use std::collections::{HashMap, HashSet};

use engine::prelude::*;
use engine::Renderer;
use mugen_geometry::{IVec2, Size};
use mugen_screens::{CharacterReference, LargePortraitPlace, LargePortraitPlaces};
use mugen_sprites::{
    copy_true_color_part, drawn_part, keep_true_color_part, Sprite, SpriteId, SpritePart, SpritePixels,
};

use crate::images::engine_values::engine_palette;
use crate::images::indexed_image_view;
use crate::images::sprite_texture::{HeldPart, ItemSource, SpriteTexture};
use crate::images::true_color::{drawn_true_color_image, true_color_image};

/// Portraits show with the first colour of their palette transparent.
const PORTRAIT_MASK: MaskPolicy = MaskPolicy::Index0Transparent;
/// How many of the sprite's pixels an edge of a part is a multiple of, from the edge of all the
/// sprite draws.
///
/// A display smaller or larger than the output scales it once more, and each pixel then samples
/// the sprite at a fraction of its pixels, sometimes halfway between two. A part that starts a
/// multiple of this many pixels away is rounded there as the whole sprite is. Compared on a display
/// of three quarters of the output's size: with parts that started anywhere, or at multiples of
/// 12, some columns showed the pixel beside theirs, and at multiples of 15 none did.
const PART_STEP: i32 = 15;
const TRUE_COLOR_BYTES: u64 = 4;
const INDEXED_BYTES: u64 = 1;

/// The image behind a large portrait, to free it.
enum LargeImage {
    Indexed(IndexedImage),
    TrueColor(Image),
}

impl LargeImage {
    fn pixel_bytes(&self) -> u64 {
        match self {
            Self::Indexed(_) => INDEXED_BYTES,
            Self::TrueColor(_) => TRUE_COLOR_BYTES,
        }
    }
}

struct LargePortrait {
    texture: SpriteTexture,
    image: LargeImage,
}

/// The part of a character's sprite that shows in a place. `None` when nothing of it does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PortraitPart {
    pub place: LargePortraitPlace,
    pub part: Option<SpritePart>,
}

/// What a portrait shows now.
#[derive(Clone, Copy)]
pub struct PortraitLook {
    /// Its picture, once it has arrived.
    pub texture: Option<SpriteTexture>,
    /// Whether it is on its way, so what shows until it arrives does.
    pub waiting: bool,
}

impl PortraitLook {
    /// What a portrait that names no sprite shows.
    pub const NOTHING: Self = Self {
        texture: None,
        waiting: false,
    };
}

/// The portraits that have arrived so far.
#[derive(Default)]
pub struct PortraitImages {
    /// Made with the session's first small portrait.
    small_atlas: Option<Atlas>,
    /// By character and the sprite the motif's portrait shows.
    small: HashMap<(CharacterReference, SpriteId), SpriteTexture>,
    /// By character and place. `None` where the portrait has arrived and nothing of it shows.
    large: HashMap<(CharacterReference, LargePortraitPlace), Option<SpriteTexture>>,
    /// The images behind them, each for one place or more.
    large_images: Vec<LargePortrait>,
    /// The victory screen's, while it shows. `None` as in `large`.
    victory: Option<(CharacterReference, Option<LargePortrait>)>,
    small_unavailable: HashSet<(CharacterReference, SpriteId)>,
    large_unavailable: HashSet<(CharacterReference, LargePortraitPlace)>,
    /// Goes up as portraits come and go, so views look only when it changed.
    revision: u64,
}

impl PortraitImages {
    /// Makes the image of the grid's portrait of `character`, its sprite `shown`. One with no
    /// pixels counts as unavailable, as a large one does.
    pub fn add_small(
        &mut self,
        renderer: &mut Renderer,
        character: CharacterReference,
        shown: SpriteId,
        sprite: Sprite,
    ) -> anyhow::Result<()> {
        if has_no_pixels(&sprite) {
            self.mark_small_unavailable(character, shown);
            return Ok(());
        }
        self.revision += 1;
        let atlas = match self.small_atlas {
            Some(atlas) => atlas,
            None => *self.small_atlas.insert(renderer.create_atlas()?),
        };
        let texture = make_small(renderer, atlas, sprite)?;
        self.small.insert((character, shown), texture);
        Ok(())
    }

    /// Makes what the places `arrived` show of `character`'s `sprite`. `parts` has every place
    /// that shows the sprite. Which images there are is worked out from them all, whichever
    /// arrived, so those made at different times never take more than the whole together. Any other
    /// place an image made shows all of has its portrait too.
    pub fn add_large(
        &mut self,
        renderer: &mut Renderer,
        character: CharacterReference,
        arrived: LargePortraitPlaces,
        parts: &[PortraitPart],
        sprite: Sprite,
    ) -> anyhow::Result<()> {
        if has_no_pixels(&sprite) {
            self.mark_large_unavailable(character, arrived);
            return Ok(());
        }
        self.revision += 1;
        let all = all_drawn(&sprite);
        let shown = shown_parts(&sprite, all, parts);
        let images = image_parts(all, shown.iter().filter_map(|shown| shown.part));
        let image_of = |part: SpritePart| images.iter().copied().find(|&image| has(image, part));
        let mut held: Vec<SpriteTexture> = parts
            .iter()
            .filter_map(|part| *self.large.get(&(character, part.place))?)
            .collect();
        let mut missing: Vec<SpritePart> = Vec::new();
        for image in shown
            .iter()
            .filter(|shown| arrived.contains(shown.place))
            .filter_map(|shown| image_of(shown.part?))
        {
            if !missing.contains(&image) && !held.iter().any(|texture| texture.held == image.into()) {
                missing.push(image);
            }
        }
        for made in make_large(renderer, sprite, &missing)? {
            held.push(made.texture);
            self.large_images.push(made);
        }
        for PortraitPart { place, part } in shown {
            let image = part.and_then(image_of);
            let texture = image.and_then(|image| held.iter().find(|texture| texture.held == image.into()));
            let not_made = image.is_some() && texture.is_none();
            if !not_made {
                self.large.insert((character, place), texture.copied());
            }
        }
        Ok(())
    }

    /// Makes what the victory screen shows of `character`'s `sprite`, its `part`.
    pub fn add_victory(
        &mut self,
        renderer: &mut Renderer,
        character: CharacterReference,
        part: Option<SpritePart>,
        sprite: Sprite,
    ) -> anyhow::Result<()> {
        self.drop_victory(renderer)?;
        if has_no_pixels(&sprite) {
            return Ok(());
        }
        let shown: Vec<SpritePart> = shown_part(&sprite, all_drawn(&sprite), part).into_iter().collect();
        let portrait = make_large(renderer, sprite, &shown)?.pop();
        self.victory = Some((character, portrait));
        Ok(())
    }

    /// Notes that the grid's portrait of `character` won't arrive.
    pub fn mark_small_unavailable(&mut self, character: CharacterReference, shown: SpriteId) {
        self.revision += 1;
        self.small_unavailable.insert((character, shown));
    }

    /// Notes that the large portraits of `character` in `places` won't arrive.
    pub fn mark_large_unavailable(&mut self, character: CharacterReference, places: LargePortraitPlaces) {
        self.revision += 1;
        self.large_unavailable
            .extend(places.iter().map(|place| (character, place)));
    }

    /// The victory screen's portrait of `character`, once it has arrived.
    pub fn victory(&self, character: CharacterReference) -> Option<SpriteTexture> {
        let (shown, portrait) = self.victory.as_ref()?;
        let portrait = portrait.as_ref().filter(|_| *shown == character)?;
        Some(portrait.texture)
    }

    /// Frees the victory screen's portrait, with any item still showing it.
    pub fn drop_victory(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.revision += 1;
        match self.victory.take() {
            Some((_, Some(portrait))) => free_large(renderer, portrait),
            _ => Ok(()),
        }
    }

    /// What the grid's portrait of `character` shows now, its sprite `sprite`. `None` is a
    /// portrait that names no sprite: it shows nothing and waits for nothing.
    pub fn small(&self, character: CharacterReference, sprite: Option<SpriteId>) -> PortraitLook {
        let Some(sprite) = sprite else {
            return PortraitLook::NOTHING;
        };
        let texture = self.small.get(&(character, sprite)).copied();
        PortraitLook {
            texture,
            waiting: texture.is_none() && !self.small_unavailable.contains(&(character, sprite)),
        }
    }

    /// What the large portrait of `character` in `place` shows now, for a motif that names a
    /// sprite for it.
    pub fn large(&self, character: CharacterReference, place: LargePortraitPlace) -> PortraitLook {
        let arrived = self.large.get(&(character, place));
        PortraitLook {
            texture: arrived.copied().flatten(),
            waiting: arrived.is_none() && !self.large_unavailable.contains(&(character, place)),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// How many bytes the pixels of the large portraits and the victory screen's take. The small
    /// ones' atlas isn't in it.
    pub fn large_bytes(&self) -> u64 {
        let victory = self.victory.iter().filter_map(|(_, portrait)| portrait.as_ref());
        self.large_images
            .iter()
            .chain(victory)
            .map(|portrait| {
                let size = portrait.texture.drawn_size().as_uvec2();
                u64::from(size.x) * u64::from(size.y) * portrait.image.pixel_bytes()
            })
            .sum()
    }

    /// The places `character`'s large portrait is held for, and those it is known not to show in:
    /// reading it again would bring them nothing.
    pub fn large_places(&self, character: CharacterReference) -> LargePortraitPlaces {
        LargePortraitPlace::ALL
            .into_iter()
            .filter(|&place| !self.large(character, place).waiting)
            .collect()
    }

    /// Frees the images of `character`'s large portraits that no place of `kept` shows, with any
    /// item still showing them. Another place that shares an image kept still has it, and while
    /// any is kept, one that shows nothing of the sprite needn't look at it again.
    pub fn drop_large(
        &mut self,
        renderer: &mut Renderer,
        character: CharacterReference,
        kept: LargePortraitPlaces,
    ) -> anyhow::Result<()> {
        self.revision += 1;
        let shared: Vec<ItemSource> = kept
            .iter()
            .filter_map(|place| Some((*self.large.get(&(character, place))?)?.source))
            .collect();
        self.large.retain(|&(whose, place), texture| {
            let held = match texture {
                Some(texture) => shared.contains(&texture.source),
                None => !kept.is_empty(),
            };
            whose != character || kept.contains(place) || held
        });
        let shown = &self.large;
        for portrait in self.large_images.extract_if(.., |portrait| {
            let source = portrait.texture.source;
            !shown.values().flatten().any(|texture| texture.source == source)
        }) {
            free_large(renderer, portrait)?;
        }
        Ok(())
    }

    /// Frees every portrait, with any item still showing them.
    pub fn clear(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.revision += 1;
        self.small.clear();
        self.small_unavailable.clear();
        self.large_unavailable.clear();
        self.large.clear();
        if let Some(atlas) = self.small_atlas.take() {
            renderer.destroy_atlas(atlas)?;
        }
        for portrait in self.large_images.drain(..) {
            free_large(renderer, portrait)?;
        }
        self.drop_victory(renderer)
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
fn texture_of(size: Size, axis: IVec2, held: HeldPart, source: ItemSource) -> SpriteTexture {
    SpriteTexture {
        source,
        size: size.as_vec2(),
        axis: axis.as_vec2(),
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
    Ok(texture_of(sprite.size, sprite.axis, held, source))
}

/// The images of the parts `parts` of `sprite`; of a paletted one, one of the whole for them all.
fn make_large(renderer: &mut Renderer, sprite: Sprite, parts: &[SpritePart]) -> anyhow::Result<Vec<LargePortrait>> {
    let Some((last, before)) = parts.split_last() else {
        return Ok(Vec::new());
    };
    let mut made = Vec::with_capacity(parts.len());
    let mut add = |renderer: &mut Renderer, part: SpritePart, pixels: Vec<u8>, opaque: bool| {
        let data = true_color_image(part.size.width, part.size.height, pixels, opaque)?;
        let image = renderer.create_image(data)?;
        made.push(LargePortrait {
            texture: texture_of(sprite.size, sprite.axis, part.into(), ItemSource::Image(image)),
            image: LargeImage::TrueColor(image),
        });
        anyhow::Ok(())
    };
    match sprite.pixels {
        SpritePixels::Indexed {
            indices,
            palette,
            largest_index,
        } => {
            let view = indexed_image_view(sprite.size, &indices, largest_index)?;
            let image = renderer.create_indexed_image_from_view(view)?;
            let variant = renderer.palette_variant(image, engine_palette(&palette)?, PORTRAIT_MASK)?;
            let whole = HeldPart::whole(sprite.size.as_vec2());
            made.push(LargePortrait {
                texture: texture_of(sprite.size, sprite.axis, whole, ItemSource::PaletteVariant(variant)),
                image: LargeImage::Indexed(image),
            });
        }
        SpritePixels::TrueColor { rgba, opaque } => {
            for &part in before {
                add(renderer, part, copy_true_color_part(sprite.size, &rgba, part), opaque)?;
            }
            // The last in the memory the whole was in.
            add(renderer, *last, keep_true_color_part(sprite.size, rgba, *last), opaque)?;
        }
    }
    Ok(made)
}

fn has_no_pixels(sprite: &Sprite) -> bool {
    sprite.size.width == 0 || sprite.size.height == 0
}

/// `parts` of `sprite`, each as an image has it, `all` being [`all_drawn`] of it.
fn shown_parts(sprite: &Sprite, all: Option<SpritePart>, parts: &[PortraitPart]) -> Vec<PortraitPart> {
    parts
        .iter()
        .map(|&PortraitPart { place, part }| PortraitPart {
            place,
            part: shown_part(sprite, all, part),
        })
        .collect()
}

/// All an image can hold of `sprite`: what a true-colour one draws, and the whole of a paletted
/// one.
fn all_drawn(sprite: &Sprite) -> Option<SpritePart> {
    let whole = SpritePart::whole(sprite.size);
    match &sprite.pixels {
        SpritePixels::TrueColor { rgba, opaque } => drawn_part(sprite.size, rgba, *opaque, whole),
        SpritePixels::Indexed { .. } => Some(whole),
    }
}

/// What an image holds for `part` of `sprite`, `all` being [`all_drawn`] of it: of a true-colour
/// one, what that part draws, with its edges [`PART_STEP`]s from those of `all`; the whole of a
/// paletted one.
fn shown_part(sprite: &Sprite, all: Option<SpritePart>, part: Option<SpritePart>) -> Option<SpritePart> {
    let (all, part) = (all?, part?);
    let SpritePixels::TrueColor { rgba, opaque } = &sprite.pixels else {
        return Some(all);
    };
    let drawn = Edges::of(drawn_part(sprite.size, rgba, *opaque, part)?);
    let all = Edges::of(all);
    let before = |edge: i32, from: i32| from + (edge - from).max(0) / PART_STEP * PART_STEP;
    let after =
        |edge: i32, from: i32, end: i32| (from + (edge - from + PART_STEP - 1) / PART_STEP * PART_STEP).min(end);
    Some(
        Edges {
            left: before(drawn.left, all.left),
            top: before(drawn.top, all.top),
            right: after(drawn.right, all.left, all.right),
            bottom: after(drawn.bottom, all.top, all.bottom),
        }
        .part(),
    )
}

/// The images that hold `parts` of a sprite that draws `all`: one for each, but for those within
/// another, so that an image kept for one place holds nothing only another shows. Where those take
/// more than `all`, one around them all.
fn image_parts(all: Option<SpritePart>, parts: impl Iterator<Item = SpritePart>) -> Vec<SpritePart> {
    let mut images: Vec<SpritePart> = Vec::new();
    for part in parts {
        if !images.iter().any(|&image| has(image, part)) {
            images.retain(|&image| !has(part, image));
            images.push(part);
        }
    }
    let pixels = |part: SpritePart| u64::from(part.size.width) * u64::from(part.size.height);
    let together: u64 = images.iter().copied().map(pixels).sum();
    if together <= all.map_or(0, pixels) {
        return images;
    }
    let around = images.into_iter().map(Edges::of).reduce(Edges::around);
    around.map(Edges::part).into_iter().collect()
}

/// Whether `part` is within `image`.
fn has(image: SpritePart, part: SpritePart) -> bool {
    let (image, part) = (Edges::of(image), Edges::of(part));
    image.left <= part.left && image.top <= part.top && part.right <= image.right && part.bottom <= image.bottom
}

/// The edges of a part of a sprite, in its pixels.
#[derive(Clone, Copy)]
struct Edges {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Edges {
    fn of(part: SpritePart) -> Self {
        Self {
            left: part.corner.x,
            top: part.corner.y,
            right: part.corner.x + part.size.width as i32,
            bottom: part.corner.y + part.size.height as i32,
        }
    }

    fn part(self) -> SpritePart {
        SpritePart {
            corner: IVec2::new(self.left, self.top),
            size: Size::new((self.right - self.left) as u32, (self.bottom - self.top) as u32),
        }
    }

    /// The edges of the rectangle around both.
    fn around(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(left: i32, top: i32, width: u32, height: u32) -> SpritePart {
        SpritePart {
            corner: IVec2::new(left, top),
            size: Size::new(width, height),
        }
    }

    #[test]
    fn each_part_has_an_image_of_its_own_but_one_within_another() {
        let all = part(0, 0, 100, 300);
        let images = |parts: &[SpritePart]| image_parts(Some(all), parts.iter().copied());
        let (top, bottom) = (part(0, 0, 100, 50), part(0, 200, 100, 50));
        assert_eq!(images(&[top, bottom, top]), [top, bottom]);
        assert_eq!(images(&[part(10, 10, 5, 5), top]), [top], "one within the other");
        let below = part(0, 50, 100, 50);
        assert_eq!(images(&[top, below]), [top, below], "side by side, each can go alone");
        assert_eq!(images(&[]), []);
    }

    #[test]
    fn images_never_take_more_than_all_the_sprite_draws() {
        let all = part(0, 0, 100, 300);
        let images = |parts: &[SpritePart]| image_parts(Some(all), parts.iter().copied());
        let (first, second) = (part(0, 0, 100, 140), part(0, 100, 100, 160));
        assert_eq!(images(&[first, second]), [first, second], "as much as all of it");
        let more = part(0, 100, 100, 170);
        assert_eq!(images(&[first, more]), [part(0, 0, 100, 270)]);
    }

    #[test]
    fn a_part_starts_a_whole_number_of_steps_from_all_that_the_sprite_draws() {
        const WIDTH: u32 = 100;
        const HEIGHT: u32 = 60;
        // It draws all but its first 5 columns.
        let rgba = (0..WIDTH * HEIGHT)
            .flat_map(|at| [0, 0, 0, if at % WIDTH < 5 { 0 } else { u8::MAX }])
            .collect();
        let sprite = Sprite {
            size: Size::new(WIDTH, HEIGHT),
            axis: IVec2::ZERO,
            pixels: SpritePixels::TrueColor { rgba, opaque: false },
        };
        let shown = |part: Option<SpritePart>| shown_part(&sprite, all_drawn(&sprite), part);
        // All it draws starts at its fifth column, with the pixel kept beside it.
        assert_eq!(shown(Some(part(40, 20, 10, 10))), Some(part(4 + 30, 15, 30, 15)));
        assert_eq!(
            shown(Some(part(0, 0, WIDTH, HEIGHT))),
            Some(part(4, 0, WIDTH - 4, HEIGHT)),
            "no further than what it draws"
        );
        assert_eq!(shown(Some(part(0, 0, 4, HEIGHT))), None, "nothing drawn");
        assert_eq!(shown(None), None);
    }
}
