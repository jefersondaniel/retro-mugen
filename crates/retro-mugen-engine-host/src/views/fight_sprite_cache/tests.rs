//! What the fight's sprite cache keeps, lets go of and reads again, within its allowance.

use std::sync::Arc;

use engine::prelude::*;
use engine::{Renderer, RendererBackendCaps, RendererConfig};
use mugen_characters::{CharacterPalettes, ChosenPalette};
use mugen_fight::PaletteRemaps;
use mugen_sprites::{Color as SpriteColor, Palette as SpritePalette, SpriteId};
use retro_mugen_game::{CharacterSpriteSource, CharacterSprites, FightSprites, FIGHT_SPRITE_BYTES};

use super::entries::EntryState;
use super::sources::PaletteKey;
use super::{FightSpriteCache, SpriteKey, SpriteOwner, ToPrepare};
use crate::views::tests::sprite_file_bytes_of_sizes;

/// The side of these tests' atlas pages, small so that their bytes are easy to count.
const PAGE_SIDE: u32 = 64;
/// What one indexed page takes: a page starts with as many rows as it has columns here.
pub(crate) const PAGE_BYTES: u64 = PAGE_SIDE as u64 * PAGE_SIDE as u64;
/// The side of a sprite too large for a page: it has a texture of its own, which takes exactly
/// its pixels, a byte each.
pub(crate) const LARGE_SIDE: u16 = 80;
pub(crate) const LARGE_BYTES: u64 = LARGE_SIDE as u64 * LARGE_SIDE as u64;
/// The side of a sprite that shares a page with others.
pub(crate) const SMALL_SIDE: u16 = 24;
/// Where a version 2 sprite file's first palette node starts after its sprite nodes, and where
/// its group and item numbers lie in it.
const SPRITE_FILE_HEADER: usize = 512;
const SPRITE_NODE: usize = 28;
const PALETTE_ITEM: usize = 2;

pub(crate) fn renderer() -> Renderer {
    engine::host::RuntimeBuilder::new()
        .unwrap()
        .take_renderer(RendererConfig {
            backend_caps: RendererBackendCaps {
                max_texture_size: UVec2::splat(PAGE_SIDE),
                ..RendererBackendCaps::default()
            },
            ..RendererConfig::default()
        })
        .unwrap()
}

pub(crate) fn sprite(image: i32) -> SpriteId {
    SpriteId::new(0, image)
}

/// Sprites `0,0` to `0,count-1` of side `side`, in a file of their own whose palette is 1,1.
pub(crate) fn source_of(count: i32, side: u16, palettes: CharacterPalettes) -> CharacterSpriteSource {
    let sized: Vec<_> = (0..count).map(|image| (sprite(image), side, side)).collect();
    source_of_sizes(&sized, palettes)
}

/// Sprites of the sizes given, in a file of their own whose palette is 1,1.
fn source_of_sizes(sized: &[(SpriteId, u16, u16)], palettes: CharacterPalettes) -> CharacterSpriteSource {
    let ids: Vec<SpriteId> = sized.iter().map(|&(id, _, _)| id).collect();
    let mut bytes = sprite_file_bytes_of_sizes(sized);
    let palette_node = SPRITE_FILE_HEADER + sized.len() * SPRITE_NODE;
    let first = ChosenPalette::id(0);
    bytes[palette_node..palette_node + PALETTE_ITEM].copy_from_slice(&(first.group as u16).to_le_bytes());
    bytes[palette_node + PALETTE_ITEM..palette_node + 2 * PALETTE_ITEM]
        .copy_from_slice(&(first.item as u16).to_le_bytes());
    CharacterSpriteSource::unread(bytes.into(), &ids, Arc::new(palettes))
}

pub(crate) fn character(character: usize, source: CharacterSpriteSource) -> CharacterSprites {
    CharacterSprites {
        characters: vec![character],
        chosen_palettes: vec![0],
        source,
        portraits: Vec::new(),
    }
}

pub(crate) fn cache_of(
    renderer: &mut Renderer,
    characters: Vec<CharacterSprites>,
    prepared: &[i32],
    allowance: u64,
) -> FightSpriteCache {
    let sprites = FightSprites {
        characters,
        seats: Vec::new(),
    };
    let prepared = ToPrepare {
        waited_for: prepared
            .iter()
            .map(|&image| (SpriteOwner::Character(0), sprite(image)))
            .collect(),
        later: Vec::new(),
    };
    FightSpriteCache::new(renderer, sprites, None, prepared, allowance).unwrap()
}

pub(crate) fn key(cache: &mut FightSpriteCache, character: usize, image: i32) -> SpriteKey {
    cache
        .key(SpriteOwner::Character(character), sprite(image), None)
        .unwrap()
        .unwrap()
}

/// The key of `image` of the fight's character at `character`, drawn with `remaps`.
fn remapped_key(cache: &mut FightSpriteCache, character: usize, image: i32, remaps: &PaletteRemaps) -> SpriteKey {
    cache
        .key(SpriteOwner::Character(character), sprite(image), Some(remaps))
        .unwrap()
        .unwrap()
}

/// What the `RemapPal` of state 5900 leaves for a player that chose the palette at `chosen`,
/// from 0: its first palette, 1,1, drawn in the one chosen.
fn chosen_by_remap(chosen: usize) -> PaletteRemaps {
    let mut remaps = PaletteRemaps::default();
    remaps.remap(Some(ChosenPalette::id(0)), Some(ChosenPalette::id(chosen)));
    remaps
}

/// One frame drawing `images` of the fight's character at `character`, as the fight's sprites
/// view does: each is protected, then made. Whether each had a texture.
pub(crate) fn draw(
    cache: &mut FightSpriteCache,
    renderer: &mut Renderer,
    character: usize,
    images: &[i32],
) -> Vec<bool> {
    draw_remapped(cache, renderer, character, images, &PaletteRemaps::default())
}

/// [`draw`], with the character's `remaps`.
fn draw_remapped(
    cache: &mut FightSpriteCache,
    renderer: &mut Renderer,
    character: usize,
    images: &[i32],
    remaps: &PaletteRemaps,
) -> Vec<bool> {
    cache.begin_frame();
    let keys: Vec<SpriteKey> = images
        .iter()
        .map(|&image| remapped_key(cache, character, image, remaps))
        .collect();
    let found: Vec<_> = keys.iter().map(|&key| cache.protect(key)).collect();
    let shown = keys
        .iter()
        .zip(found)
        .map(|(&key, found)| cache.texture(renderer, key, found).unwrap().is_some())
        .collect();
    cache.end_frame(renderer).unwrap();
    shown
}

pub(crate) fn resident(cache: &mut FightSpriteCache, character: usize, image: i32) -> bool {
    let key = key(cache, character, image);
    cache
        .entries
        .find(&key.entry)
        .is_some_and(|index| matches!(cache.entries.get(index).state, EntryState::Resident(_)))
}

fn residents(cache: &mut FightSpriteCache, images: std::ops::Range<i32>) -> usize {
    images.filter(|&image| resident(cache, 0, image)).count()
}

/// What both of the cache's atlases take, as the renderer says.
pub(crate) fn bytes(cache: &FightSpriteCache, renderer: &Renderer) -> u64 {
    let atlas_bytes = |atlas| renderer.atlas_memory(atlas).unwrap().total_bytes();
    atlas_bytes(cache.atlas) + atlas_bytes(cache.portraits)
}

pub(crate) fn plain_palette(level: u8) -> ChosenPalette {
    ChosenPalette::from_act(SpritePalette::new(
        [SpriteColor::new(level, level, level); SpritePalette::COLOR_COUNT],
    ))
}

#[test]
fn sprites_within_the_allowance_stay_and_are_read_once() {
    let mut renderer = renderer();
    let source = source_of(3, LARGE_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], 4 * LARGE_BYTES);

    assert_eq!(draw(&mut cache, &mut renderer, 0, &[0, 1, 2]), [true; 3]);
    draw(&mut cache, &mut renderer, 0, &[2, 1, 0]);

    assert_eq!(residents(&mut cache, 0..3), 3);
    assert_eq!(bytes(&cache, &renderer), 3 * LARGE_BYTES);
    assert_eq!(
        (cache.stats.decoded, cache.stats.decoded_again, cache.stats.let_go),
        (3, 0, 0)
    );
}

#[test]
fn a_sprite_whose_slot_went_to_another_since_it_was_found_is_found_by_its_key() {
    let mut renderer = renderer();
    let source = source_of(2, SMALL_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], u64::MAX);
    draw(&mut cache, &mut renderer, 0, &[0]);
    let (first, second) = (key(&mut cache, 0, 0), key(&mut cache, 0, 1));

    cache.begin_frame();
    let found = cache.protect(first);
    let slot = cache.entries.find(&first.entry).unwrap();
    cache.entries.remove(slot);
    assert_eq!(cache.entries.find_or_add(second.entry), (slot, true));
    assert!(cache.texture(&mut renderer, first, found).unwrap().is_some());

    let taken = cache.entries.get(slot);
    assert_eq!(taken.key, second.entry);
    assert!(
        matches!(taken.state, EntryState::Unread),
        "the other sprite's entry is left alone"
    );
    assert!(resident(&mut cache, 0, 0));
}

#[test]
fn a_sprite_that_does_not_fit_takes_the_place_of_one_no_frame_draws() {
    let mut renderer = renderer();
    let source = source_of(4, LARGE_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], 3 * LARGE_BYTES);
    draw(&mut cache, &mut renderer, 0, &[0, 1, 2]);
    draw(&mut cache, &mut renderer, 0, &[]);

    assert_eq!(draw(&mut cache, &mut renderer, 0, &[3]), [true]);

    assert!(resident(&mut cache, 0, 3));
    assert_eq!(residents(&mut cache, 0..4), 3);
    assert_eq!(bytes(&cache, &renderer), 3 * LARGE_BYTES);
    assert_eq!((cache.stats.let_go, cache.stats.frames_over), (1, 0));
}

#[test]
fn what_the_last_frame_drew_is_kept_and_the_frame_goes_over_instead() {
    let mut renderer = renderer();
    let source = source_of(2, LARGE_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], LARGE_BYTES);
    draw(&mut cache, &mut renderer, 0, &[0]);

    // The pools may still show the last frame's sprites until this one's are shown.
    assert_eq!(draw(&mut cache, &mut renderer, 0, &[1]), [true]);

    assert_eq!(cache.stats.frames_over, 1);
    assert_eq!(bytes(&cache, &renderer), LARGE_BYTES);
    assert!(resident(&mut cache, 0, 1));
}

#[test]
fn a_full_page_of_prepared_sprites_goes_whole_for_one_that_shows() {
    let mut renderer = renderer();
    let count = 8;
    let source = source_of(count + 1, SMALL_SIDE, CharacterPalettes::default());
    let prepared: Vec<i32> = (0..count).collect();
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &prepared, PAGE_BYTES);
    while cache.prepare(&mut renderer).unwrap() {}
    let prepared_count = residents(&mut cache, 0..count);
    assert!(prepared_count > 1);
    assert_eq!(bytes(&cache, &renderer), PAGE_BYTES);

    assert_eq!(draw(&mut cache, &mut renderer, 0, &[count]), [true]);

    assert!(resident(&mut cache, 0, count));
    assert_eq!(residents(&mut cache, 0..count), 0);
    assert_eq!(cache.stats.let_go, prepared_count as u64);
    assert_eq!((bytes(&cache, &renderer), cache.stats.frames_over), (PAGE_BYTES, 0));
}

#[test]
fn a_sprite_let_go_of_is_read_again_when_it_shows() {
    let mut renderer = renderer();
    let source = source_of(2, LARGE_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], LARGE_BYTES);

    for _ in 0..3 {
        assert_eq!(draw(&mut cache, &mut renderer, 0, &[0]), [true]);
        draw(&mut cache, &mut renderer, 0, &[]);
        assert_eq!(draw(&mut cache, &mut renderer, 0, &[1]), [true]);
        draw(&mut cache, &mut renderer, 0, &[]);
    }

    assert_eq!(bytes(&cache, &renderer), LARGE_BYTES);
    assert_eq!((cache.stats.decoded, cache.stats.decoded_again), (6, 4));
    assert_eq!(cache.stats.frames_over, 0);
}

#[test]
fn what_a_frame_draws_goes_over_the_allowance_and_the_memory_comes_back_after() {
    let mut renderer = renderer();
    let source = source_of(3, LARGE_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], 2 * LARGE_BYTES);

    assert_eq!(draw(&mut cache, &mut renderer, 0, &[0, 1, 2]), [true; 3]);
    assert_eq!(bytes(&cache, &renderer), 3 * LARGE_BYTES);
    assert_eq!((cache.stats.frames_over, cache.stats.most_over), (1, LARGE_BYTES));

    draw(&mut cache, &mut renderer, 0, &[0]);

    assert!(bytes(&cache, &renderer) <= 2 * LARGE_BYTES);
    assert!(resident(&mut cache, 0, 0));
    assert_eq!(cache.stats.frames_over, 2);
    draw(&mut cache, &mut renderer, 0, &[0]);
    assert_eq!(cache.stats.frames_over, 2);
}

#[test]
fn a_page_that_holds_nothing_drawn_goes_when_the_cache_is_over() {
    let mut renderer = renderer();
    let count = 12;
    let source = source_of(count, SMALL_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], PAGE_BYTES);
    let all: Vec<i32> = (0..count).collect();
    assert_eq!(draw(&mut cache, &mut renderer, 0, &all), vec![true; all.len()]);
    assert!(bytes(&cache, &renderer) > PAGE_BYTES);

    for _ in 0..count {
        draw(&mut cache, &mut renderer, 0, &[0]);
    }

    assert_eq!(bytes(&cache, &renderer), PAGE_BYTES);
    assert!(resident(&mut cache, 0, 0));
}

#[test]
fn preparing_makes_what_fits_and_never_lets_go_of_another() {
    let mut renderer = renderer();
    let source = source_of(4, LARGE_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[2, 3], 2 * LARGE_BYTES);
    draw(&mut cache, &mut renderer, 0, &[0]);

    assert!(!cache.prepare(&mut renderer).unwrap());

    assert!(resident(&mut cache, 0, 0));
    assert!(resident(&mut cache, 0, 2));
    assert!(!resident(&mut cache, 0, 3));
    assert_eq!(cache.stats.let_go, 0);
    assert!(cache.preparation.is_empty());
}

#[test]
fn the_fight_waits_for_its_first_frames_while_they_fit() {
    let mut renderer = renderer();
    let count = super::PREPARED_PER_FRAME as i32 + 1;
    let source = source_of(count, SMALL_SIDE, CharacterPalettes::default());
    let all: Vec<i32> = (0..count).collect();
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &all, u64::MAX);

    assert!(cache.prepare(&mut renderer).unwrap());
    assert_eq!(residents(&mut cache, 0..count), super::PREPARED_PER_FRAME);
    assert!(!cache.prepare(&mut renderer).unwrap());
    assert_eq!(residents(&mut cache, 0..count), all.len());
}

#[test]
fn memory_lent_for_a_sprite_the_file_lacks_stays_with_the_lender() {
    let mut source = source_of(1, SMALL_SIDE, CharacterPalettes::default());
    let mut buffer = Vec::with_capacity(usize::from(SMALL_SIDE) * usize::from(SMALL_SIDE));
    let lent = buffer.as_ptr();
    assert!(source.decode_reusing(sprite(7), &mut buffer).is_none());
    assert_eq!(buffer.as_ptr(), lent);
}

#[test]
fn the_decode_buffer_stays_with_the_cache_past_a_sprite_of_no_pixels() {
    let mut renderer = renderer();
    let source = source_of_sizes(
        // The first sprite, of no data, links to itself: it shows nothing.
        &[(sprite(1), 0, 0), (sprite(0), SMALL_SIDE, SMALL_SIDE)],
        CharacterPalettes::default(),
    );
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], LARGE_BYTES);
    assert_eq!(draw(&mut cache, &mut renderer, 0, &[0]), [true]);
    let kept = cache.decode_buffer.held().as_ptr();
    assert!(
        cache.decode_buffer.held().capacity() > 0,
        "the drawn sprite's indices came back"
    );

    assert_eq!(draw(&mut cache, &mut renderer, 0, &[1]), [false]);
    assert_eq!(cache.decode_buffer.held().as_ptr(), kept);
}

#[test]
fn a_sprite_its_file_lacks_shows_nothing_and_is_not_read_again() {
    let mut renderer = renderer();
    let source = source_of(1, LARGE_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], LARGE_BYTES);

    assert_eq!(draw(&mut cache, &mut renderer, 0, &[7]), [false]);
    let lacking = key(&mut cache, 0, 7);
    let missing = cache
        .entries
        .find(&lacking.entry)
        .map(|index| &cache.entries.get(index).state);
    assert!(matches!(missing, Some(EntryState::Missing)));
    assert_eq!(draw(&mut cache, &mut renderer, 0, &[7]), [false]);
    assert_eq!(cache.stats.decoded, 0);
}

#[test]
fn one_image_shows_in_every_palette_it_is_drawn_in() {
    let mut renderer = renderer();
    let mut palettes = CharacterPalettes::default();
    palettes.add(0, plain_palette(10));
    palettes.add(1, plain_palette(20));
    let source = source_of(1, LARGE_SIDE, palettes);
    // Two characters of one SFF v2 file, whose players chose different palettes, which reach
    // its sprites through the remaps their state 5900 makes.
    let mut first = character(0, source.clone());
    first.chosen_palettes = vec![0];
    let mut second = character(1, source);
    second.chosen_palettes = vec![1];
    let mut cache = cache_of(&mut renderer, vec![first, second], &[], LARGE_BYTES);
    let remaps = [chosen_by_remap(0), chosen_by_remap(1)];

    draw_remapped(&mut cache, &mut renderer, 0, &[0], &remaps[0]);
    draw_remapped(&mut cache, &mut renderer, 1, &[0], &remaps[1]);

    let (first, second) = (
        remapped_key(&mut cache, 0, 0, &remaps[0]),
        remapped_key(&mut cache, 1, 0, &remaps[1]),
    );
    assert_eq!(
        second.palette,
        key(&mut cache, 1, 0).palette,
        "made ahead in the palette the round starts it in"
    );
    assert_eq!(first.entry, second.entry);
    assert!(matches!(
        (first.palette, second.palette),
        (PaletteKey::Table(one), PaletteKey::Table(other)) if one != other
    ));
    let index = cache.entries.find(&first.entry).unwrap();
    let EntryState::Resident(made) = &cache.entries.get(index).state else {
        panic!("the sprite is resident");
    };
    assert_eq!(made.variants.len(), 2);
    assert_eq!(cache.stats.decoded, 1);
    assert_eq!(bytes(&cache, &renderer), LARGE_BYTES);
}

#[test]
fn a_member_that_left_survival_gives_its_memory_back() {
    let mut renderer = renderer();
    let leaving = source_of(3, LARGE_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, leaving)], &[], 4 * LARGE_BYTES);
    draw(&mut cache, &mut renderer, 0, &[0, 1, 2]);
    let before = key(&mut cache, 0, 0);

    let arriving = source_of(2, LARGE_SIDE, CharacterPalettes::default());
    cache
        .arrive(&mut renderer, vec![character(0, arriving)], ToPrepare::default())
        .unwrap();
    draw(&mut cache, &mut renderer, 0, &[0]);

    assert_eq!(cache.revision(0), 1);
    assert_ne!(key(&mut cache, 0, 0).entry, before.entry);
    assert_eq!(bytes(&cache, &renderer), LARGE_BYTES);
    assert_eq!(cache.sources.iter().flatten().count(), 1);
    assert!(cache.entries.find(&before.entry).is_none());
}

#[test]
fn portraits_stay_while_sprites_come_and_go_around_them() {
    let mut renderer = renderer();
    let portrait = sprite(9);
    let sized: Vec<_> = (0..3)
        .map(|image| (sprite(image), LARGE_SIDE, LARGE_SIDE))
        .chain([(portrait, LARGE_SIDE, LARGE_SIDE)])
        .collect();
    let ids: Vec<SpriteId> = sized.iter().map(|&(id, _, _)| id).collect();
    let source = CharacterSpriteSource::unread(sprite_file_bytes_of_sizes(&sized).into(), &ids, Default::default());
    let mut sprites = character(0, source);
    sprites.portraits = vec![portrait];
    let mut cache = cache_of(&mut renderer, vec![sprites], &[], 2 * LARGE_BYTES);

    for image in [0, 1, 2, 0, 1] {
        draw(&mut cache, &mut renderer, 0, &[image]);
        draw(&mut cache, &mut renderer, 0, &[]);
    }

    assert!(cache.portrait_texture(0, portrait).is_some());
    assert_eq!(bytes(&cache, &renderer), 2 * LARGE_BYTES);
    assert_eq!(cache.stats.frames_over, 0);
}

#[test]
fn a_portrait_shows_in_the_palette_its_player_chose() {
    let mut renderer = renderer();
    let mut palettes = CharacterPalettes::default();
    palettes.add(0, plain_palette(10));
    palettes.add(1, plain_palette(20));
    let portrait = sprite(9);
    let source = source_of_sizes(&[(portrait, SMALL_SIDE, SMALL_SIDE)], palettes);
    // Two characters of one file, whose players chose different palettes.
    let mut first = character(0, source.clone());
    first.portraits = vec![portrait];
    let mut second = character(1, source);
    second.chosen_palettes = vec![1];
    second.portraits = vec![portrait];
    let mut cache = cache_of(&mut renderer, vec![first, second], &[], 4 * PAGE_BYTES);

    let shown = |cache: &FightSpriteCache, character: usize| cache.portrait_texture(character, portrait).unwrap();
    assert!(
        shown(&cache, 0).source != shown(&cache, 1).source,
        "one image, each in its palette"
    );
    assert_eq!(cache.stats.decoded, 1);
    // The palette each shows in is the one the character's own sprites on it show in, once
    // its state 5900 has remapped 1,1 to the palette chosen.
    for character in [0, 1] {
        let as_sprite = remapped_key(&mut cache, character, 9, &chosen_by_remap(character)).palette;
        assert!(matches!(as_sprite, PaletteKey::Table(_)), "{as_sprite:?}");
        assert_eq!(cache.portrait_palettes[character][0].chosen, as_sprite);
    }
}

#[test]
fn a_face_follows_its_characters_remaps_where_a_teammates_portrait_keeps_the_chosen_palette() {
    let mut renderer = renderer();
    let mut palettes = CharacterPalettes::default();
    palettes.add(0, plain_palette(10));
    palettes.add(1, plain_palette(20));
    let portrait = sprite(9);
    let source = source_of_sizes(&[(portrait, SMALL_SIDE, SMALL_SIDE)], palettes);
    let mut sprites = character(0, source);
    sprites.portraits = vec![portrait];
    let mut cache = cache_of(&mut renderer, vec![sprites], &[], 4 * PAGE_BYTES);
    let chosen = cache.portrait_texture(0, portrait).unwrap().source;
    let face = |cache: &FightSpriteCache| cache.face_texture(0, portrait).unwrap().source;
    assert!(face(&cache) == chosen, "the chosen palette before any remap");

    // `RemapPal` of its first palette to its second.
    let mut remaps = PaletteRemaps::default();
    remaps.remap(Some(ChosenPalette::id(0)), Some(ChosenPalette::id(1)));
    let revision = cache.face_revision(0);
    cache.follow_face_remaps(&mut renderer, 0, &remaps).unwrap();
    assert!(face(&cache) != chosen, "the face in the remapped palette");
    assert_ne!(cache.face_revision(0), revision, "what shows it is told");
    assert!(
        cache.portrait_texture(0, portrait).unwrap().source == chosen,
        "a teammate's portrait keeps the chosen palette"
    );
    // The palette it shows in is the one the character's own sprites show in under the remaps.
    let as_sprite = cache
        .key(SpriteOwner::Character(0), portrait, Some(&remaps))
        .unwrap()
        .unwrap()
        .palette;
    assert_eq!(cache.portrait_palettes[0][0].remapped, as_sprite);

    // The same remaps again change nothing.
    let revision = cache.face_revision(0);
    let remapped = face(&cache);
    cache.follow_face_remaps(&mut renderer, 0, &remaps).unwrap();
    assert_eq!(cache.face_revision(0), revision);
    // Back to no remap, the face shows the variant made when it took its seat, read once.
    cache
        .follow_face_remaps(&mut renderer, 0, &PaletteRemaps::default())
        .unwrap();
    assert!(face(&cache) == chosen);
    cache.follow_face_remaps(&mut renderer, 0, &remaps).unwrap();
    assert!(
        face(&cache) == remapped,
        "a palette that appeared before keeps its variant"
    );
    assert_eq!(cache.stats.decoded, 1);
}

#[test]
fn a_member_that_left_loses_a_page_to_the_next_before_its_frame_ends() {
    let mut renderer = renderer();
    let leaving = source_of(4, SMALL_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, leaving)], &[], PAGE_BYTES);
    draw(&mut cache, &mut renderer, 0, &[0, 1, 2, 3]);
    draw(&mut cache, &mut renderer, 0, &[]);
    draw(&mut cache, &mut renderer, 0, &[]);

    // The newcomer's sprite takes the page of the one that left in the frame it arrives in, which
    // forgets entries waiting to be let go of at its end.
    let arriving = source_of(1, LARGE_SIDE, CharacterPalettes::default());
    cache
        .arrive(&mut renderer, vec![character(0, arriving)], ToPrepare::default())
        .unwrap();
    assert_eq!(draw(&mut cache, &mut renderer, 0, &[0]), [true]);
    draw(&mut cache, &mut renderer, 0, &[0]);

    assert!(cache.retiring.is_empty());
    assert_eq!(cache.sources.iter().flatten().count(), 1);
}

#[test]
fn a_portrait_its_file_lacks_goes_with_the_member_that_left() {
    let mut renderer = renderer();
    let mut leaving = character(0, source_of(1, SMALL_SIDE, CharacterPalettes::default()));
    leaving.portraits = vec![sprite(9)];
    let mut cache = cache_of(&mut renderer, vec![leaving], &[], PAGE_BYTES);

    let arriving = character(0, source_of(1, SMALL_SIDE, CharacterPalettes::default()));
    cache
        .arrive(&mut renderer, vec![arriving], ToPrepare::default())
        .unwrap();
    draw(&mut cache, &mut renderer, 0, &[0]);

    assert!(cache.retiring.is_empty());
    assert_eq!(cache.sources.iter().flatten().count(), 1);
}

#[test]
fn a_sprite_read_this_frame_shows_in_its_own_palette_without_reading_it_again() {
    let mut renderer = renderer();
    let mut palettes = CharacterPalettes::default();
    palettes.add(0, plain_palette(10));
    let source = source_of(1, LARGE_SIDE, palettes);
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], LARGE_BYTES);
    let chosen = key(&mut cache, 0, 0);
    let own = SpriteKey {
        palette: PaletteKey::Own,
        ..chosen
    };
    assert!(matches!(chosen.palette, PaletteKey::Table(_)));

    cache.begin_frame();
    let found = cache.protect(chosen);
    assert!(cache.texture(&mut renderer, chosen, found).unwrap().is_some());
    assert!(cache.texture(&mut renderer, own, None).unwrap().is_some());
    cache.end_frame(&mut renderer).unwrap();

    assert_eq!((cache.stats.decoded, cache.stats.decoded_again), (1, 0));
}

#[test]
fn a_request_left_out_by_the_layered_limit_doesnt_keep_its_memory() {
    let mut renderer = renderer();
    let source = source_of(2, LARGE_SIDE, CharacterPalettes::default());
    let mut cache = cache_of(&mut renderer, vec![character(0, source)], &[], LARGE_BYTES);
    draw(&mut cache, &mut renderer, 0, &[0, 1]);
    assert_eq!(bytes(&cache, &renderer), 2 * LARGE_BYTES);

    // Both are asked for again, but only the first is drawn.
    let (first, second) = (key(&mut cache, 0, 0), key(&mut cache, 0, 1));
    cache.begin_frame();
    let found = cache.protect(first);
    cache.protect(second);
    assert!(cache.texture(&mut renderer, first, found).unwrap().is_some());
    cache.end_frame(&mut renderer).unwrap();

    assert_eq!(bytes(&cache, &renderer), LARGE_BYTES);
    assert!(!resident(&mut cache, 0, 1));
}

#[test]
fn a_sprite_prepared_this_frame_shows_in_its_own_palette_without_reading_it_again() {
    let mut renderer = renderer();
    let mut palettes = CharacterPalettes::default();
    palettes.add(0, plain_palette(10));
    let source = source_of(1, LARGE_SIDE, palettes);
    let sprites = FightSprites {
        characters: vec![character(0, source)],
        seats: Vec::new(),
    };
    let prepared = ToPrepare {
        waited_for: Vec::new(),
        later: vec![(SpriteOwner::Character(0), sprite(0))],
    };
    let mut cache = FightSpriteCache::new(&mut renderer, sprites, None, prepared, FIGHT_SPRITE_BYTES).unwrap();
    let chosen = key(&mut cache, 0, 0);
    let own = SpriteKey {
        palette: PaletteKey::Own,
        ..chosen
    };

    cache.begin_frame();
    assert!(!cache.prepare(&mut renderer).unwrap());
    let found = cache.protect(own);
    assert!(cache.texture(&mut renderer, own, found).unwrap().is_some());
    cache.end_frame(&mut renderer).unwrap();

    assert_eq!((cache.stats.decoded, cache.stats.decoded_again), (1, 0));
    assert!(cache.palettes_read.is_empty());
}
