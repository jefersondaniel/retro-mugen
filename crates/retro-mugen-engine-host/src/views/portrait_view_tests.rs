//! The fight screen's portraits on the engine's real renderer, without a GPU: a root player's
//! portrait that is one of its character's actions plays it, from its character's
//! own pictures, and a teammate's that is an action shows nothing. A root player's face follows
//! its character's remaps, a teammate's portrait keeps the palette its player chose.

use std::collections::HashMap;
use std::sync::Arc;

use engine::prelude::*;
use engine::{RenderPrimitive, RenderTexture, Renderer};
use mugen_animations::AnimationFile;
use mugen_characters::{CharacterData, CharacterPalettes, CharacterSize, ChosenPalette};
use mugen_elements::{ElementDefinition, ElementType};
use mugen_fight::{
    FaceState, FightScreenDefinition, MatchScore, PaletteRemaps, TeamProgress, Teams, MOST_ROOT_PLAYERS,
};
use mugen_geometry::{CoordinateSpace, Size};
use mugen_sprites::SpriteId;
use mugen_text::TextFile;
use retro_mugen_game::{CharacterSpriteSource, CharacterSprites, FightSprites, FIGHT_SPRITE_BYTES};

use super::{FightPortraitsView, MemberPortrait, PortraitCharacters, PortraitOf, Remade};
use crate::views::draw_layer::DrawLayer;
use crate::views::fight_screen_view::FightScreenLayers;
use crate::views::fight_sprite_cache::tests as cache_tests;
use crate::views::fight_sprite_cache::FightSpriteCache;
use crate::views::tests::sprite_file_bytes_of_sizes;

/// The motif's `localcoord` width, which the output is.
const MOTIF_WIDTH: u32 = 320;
/// The first character's: twice the motif's, so its portraits show at half their size.
const WIDE_CHARACTER_WIDTH: u32 = 640;
/// How wide each picture is, so a quad tells which it is.
const FIRST_PICTURE_WIDTH: u16 = 20;
const SECOND_PICTURE_WIDTH: u16 = 8;
const TEAMMATE_PICTURE_WIDTH: u16 = 13;
/// Action 10: a blank frame, then two pictures, two ticks each; 0 stands.
const FIRST_ACTIONS: &str = "[Begin Action 0]\n9000,5, 0,0, -1\n\
                             [Begin Action 10]\n-1,0, 0,0, 2\n9000,5, 0,0, 2\n9000,6, 0,0, 2\n";
const SECOND_ACTIONS: &str = "[Begin Action 0]\n9000,0, 0,0, -1\n[Begin Action 10]\n9000,0, 0,0, 2\n";

struct Fight {
    renderer: Renderer,
    layers: FightScreenLayers,
    textures: FightSpriteCache,
    characters: Vec<Arc<CharacterData>>,
    definition: FightScreenDefinition,
    space: CoordinateSpace,
    score: MatchScore,
    faces: [FaceState; MOST_ROOT_PLAYERS],
    view: FightPortraitsView,
}

/// The sprites `ids` with these widths, two rows tall, in a file of their own.
fn sprites_of(sprites: &[(SpriteId, u16)]) -> CharacterSpriteSource {
    let sized: Vec<_> = sprites.iter().map(|&(id, width)| (id, width, 2)).collect();
    let ids: Vec<SpriteId> = sprites.iter().map(|&(id, _)| id).collect();
    let bytes = sprite_file_bytes_of_sizes(&sized);
    CharacterSpriteSource::unread(bytes.into(), &ids, Default::default())
}

fn character(local_width: u32, actions: &str) -> Arc<CharacterData> {
    let animations = AnimationFile::from_text(&TextFile::parse(actions));
    let local = Size::new(local_width, local_width * 3 / 4);
    Arc::new(CharacterData::standing(local, CharacterSize::default(), animations, MOTIF_WIDTH).unwrap())
}

impl Fight {
    /// A side of two members fighting in turns, the first of `WIDE_CHARACTER_WIDTH`, with the
    /// fight screen `keys` describe; the first member fights.
    fn new(keys: &str) -> Self {
        let mut renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        renderer
            .set_logical_viewport(ViewportConfig {
                size: UVec2::new(MOTIF_WIDTH, 240),
                projection: Projection::Letterbox,
            })
            .unwrap();
        let mut layer = |priority| DrawLayer::from_layer(renderer.create_layer(LayerConfig { priority }).unwrap());
        let layers = FightScreenLayers {
            under_players: layer(0),
            over_players: layer(1),
            over_stage: layer(2),
            combos: [layer(3), layer(4), layer(5)],
        };
        let definition = FightScreenDefinition::from_text("fight.def", &TextFile::parse(keys));
        let characters = vec![
            character(WIDE_CHARACTER_WIDTH, FIRST_ACTIONS),
            character(MOTIF_WIDTH, SECOND_ACTIONS),
        ];
        let sprites = |index: usize, source: CharacterSpriteSource| CharacterSprites {
            characters: vec![index],
            chosen_palettes: vec![0],
            source,
            portraits: definition.portrait_sprites(&characters[index].animations),
        };
        let sprites = FightSprites {
            characters: vec![
                sprites(
                    0,
                    sprites_of(&[
                        (SpriteId::new(9000, 5), FIRST_PICTURE_WIDTH),
                        (SpriteId::new(9000, 6), SECOND_PICTURE_WIDTH),
                    ]),
                ),
                sprites(1, sprites_of(&[(SpriteId::new(9000, 0), TEAMMATE_PICTURE_WIDTH)])),
            ],
            seats: Vec::new(),
        };
        let textures =
            FightSpriteCache::new(&mut renderer, sprites, None, Default::default(), FIGHT_SPRITE_BYTES).unwrap();
        let mut score = MatchScore::new(&Teams::versus(), [2; 2]);
        score.teams[0] = TeamProgress::new(2);
        let mut fight = Self {
            renderer,
            layers,
            textures,
            characters,
            definition,
            space: CoordinateSpace::fit_width(Size::new(MOTIF_WIDTH, 240), MOTIF_WIDTH),
            score,
            faces: Default::default(),
            view: FightPortraitsView::new(),
        };
        let face = &fight.definition.turns.faces[0];
        fight
            .view
            .plan_root(&mut fight.layers, &face.portrait, face.anchor(), 0, 0, vec![0, 1]);
        let row = &fight.definition.teammates[0];
        fight
            .view
            .plan_teammate(&mut fight.layers, &row.face, row.anchor(0), 0, 0, vec![0, 1]);
        fight.make(None);
        fight
    }

    /// Makes the portraits, or again those of `again`'s character.
    fn make(&mut self, again: Option<usize>) {
        let characters = PortraitCharacters {
            characters: &self.characters,
            local_width: MOTIF_WIDTH,
        };
        match again {
            None => self.view.make_once(
                &mut self.renderer,
                &mut self.layers,
                &self.textures,
                characters,
                self.space,
            ),
            Some(character) => self.view.make_again(
                &mut self.renderer,
                &mut self.layers,
                &self.textures,
                characters,
                self.space,
                character,
            ),
        }
        .unwrap();
    }

    /// One tick of the fighting member's portrait, then how wide what is drawn is, in output
    /// pixels, left to right.
    fn tick(&mut self) -> Vec<f32> {
        let portrait = &self.definition.turns.faces[0].portrait;
        portrait.step(&self.characters[0].animations, &mut self.faces[0].portrait, true);
        self.view
            .update(
                &mut self.renderer,
                &self.definition,
                &self.score,
                &self.faces,
                &self.textures,
                &self.characters,
            )
            .unwrap();
        let mut primitives = Vec::new();
        self.renderer.render_primitives_into(&mut primitives);
        let mut quads: Vec<_> = primitives
            .into_iter()
            .filter_map(|primitive| match primitive {
                RenderPrimitive::Quad(quad) => Some(quad),
                RenderPrimitive::Mesh(_) => None,
            })
            .collect();
        quads.sort_by(|left, right| left.positions[0].x.total_cmp(&right.positions[0].x));
        quads
            .iter()
            .map(|quad| quad.positions[1].x - quad.positions[0].x)
            .collect()
    }
}

/// How wide a picture of the first character shows: at the motif's scale over its own.
fn first_shown(width: u16) -> f32 {
    f32::from(width) * MOTIF_WIDTH as f32 / WIDE_CHARACTER_WIDTH as f32
}

/// How many ticks each frame of action 10 holds.
const FRAME_TICKS: usize = 2;

/// What the only portrait drawn is each tick, by its width: `None` while nothing is.
fn single_pictures(fight: &mut Fight, ticks: usize) -> Vec<Option<f32>> {
    (0..ticks)
        .map(|_| {
            let widths = fight.tick();
            assert!(widths.len() <= 1, "one portrait at most: {widths:?}");
            widths.first().copied()
        })
        .collect()
}

#[test]
fn a_root_portrait_plays_its_characters_action_from_a_blank_first_frame() {
    let mut fight = Fight::new("[Turns Face]\np1.face.anim = 10\n");
    // Action 10 again and again: a blank frame, then its two pictures, at the character's scale.
    let cycle = [
        None,
        Some(first_shown(FIRST_PICTURE_WIDTH)),
        Some(first_shown(SECOND_PICTURE_WIDTH)),
    ];
    let ticks = cycle.len() * FRAME_TICKS * 2;
    let shown = single_pictures(&mut fight, ticks);
    // Whatever tick the action starts on, each frame holds its ticks in turn.
    let plays_the_action = (0..cycle.len() * FRAME_TICKS).any(|phase| {
        shown
            .iter()
            .enumerate()
            .all(|(tick, picture)| *picture == cycle[(tick + phase) / FRAME_TICKS % cycle.len()])
    });
    assert!(plays_the_action, "{shown:?}");
}

#[test]
fn a_root_portrait_whose_action_its_character_lacks_shows_the_sprite_written_beside_it() {
    // The first character has no action 77: the sprite beside it shows, at the character's
    // scale, as any element's does.
    let mut fight = Fight::new("[Turns Face]\np1.face.anim = 77\np1.face.spr = 9000,5\n");
    assert_eq!(
        single_pictures(&mut fight, FRAME_TICKS * 3),
        vec![Some(first_shown(FIRST_PICTURE_WIDTH)); FRAME_TICKS * 3]
    );
    // Without a sprite beside it, nothing shows.
    let mut nothing = Fight::new("[Turns Face]\np1.face.anim = 77\n");
    assert_eq!(single_pictures(&mut nothing, FRAME_TICKS), vec![None; FRAME_TICKS]);
}

#[test]
fn a_teammates_portrait_that_is_an_action_shows_nothing() {
    let mut fight = Fight::new(
        "[Turns Face]\np1.pos = 0,0\np1.face.spr = 9000,5\n\
         p1.teammate.pos = 100,0\np1.teammate.face.anim = 10\n",
    );
    for _ in 0..FRAME_TICKS * 3 {
        assert_eq!(fight.tick(), vec![first_shown(FIRST_PICTURE_WIDTH)]);
    }
}

#[test]
fn root_and_teammate_sprites_show_their_members_at_their_characters_scale() {
    let mut fight = Fight::new(
        "[Turns Face]\np1.pos = 0,0\np1.face.spr = 9000,5\n\
         p1.teammate.pos = 100,0\np1.teammate.face.spr = 9000,0\n",
    );
    // The first member fights, at half its pictures' size; the second waits in the row, at the
    // motif's own size.
    assert_eq!(
        fight.tick(),
        vec![first_shown(FIRST_PICTURE_WIDTH), f32::from(TEAMMATE_PICTURE_WIDTH)]
    );
}

/// The grey of each palette of a character whose face can be remapped, so the two differ.
const FIRST_PALETTE_LEVEL: u8 = 10;
const SECOND_PALETTE_LEVEL: u8 = 20;
/// The motif's `localcoord` height.
const MOTIF_HEIGHT: u32 = 240;
/// An action a root player's face could play.
const FACE_ACTION: i32 = 10;
/// How far right of the root player's face the teammate's portrait is, so the two don't meet.
const TEAMMATE_X: f32 = 100.0;
/// A root player and a teammate, both of the fight's character 0.
const ROOT: PortraitOf = PortraitOf::Root { side: 0, slot: 0 };
const TEAMMATE: PortraitOf = PortraitOf::Teammate { side: 0, place: 0 };

/// The fight's character 0 with one portrait, the sprite returned, in a file of a first and a
/// second palette, its player having chosen the first.
fn remappable_portrait(renderer: &mut Renderer) -> (FightSpriteCache, SpriteId) {
    let mut palettes = CharacterPalettes::default();
    palettes.add(0, cache_tests::plain_palette(FIRST_PALETTE_LEVEL));
    palettes.add(1, cache_tests::plain_palette(SECOND_PALETTE_LEVEL));
    let source = cache_tests::source_of(1, cache_tests::SMALL_SIDE, palettes);
    let portrait = cache_tests::sprite(0);
    let mut sprites = cache_tests::character(0, source);
    sprites.portraits = vec![portrait];
    let cache = cache_tests::cache_of(renderer, vec![sprites], &[], 4 * cache_tests::PAGE_BYTES);
    (cache, portrait)
}

/// `RemapPal` of the first palette to the second.
fn first_to_second() -> PaletteRemaps {
    let mut remaps = PaletteRemaps::default();
    remaps.remap(Some(ChosenPalette::id(0)), Some(ChosenPalette::id(1)));
    remaps
}

fn screen_layers(renderer: &mut Renderer) -> FightScreenLayers {
    let mut layer = |priority| DrawLayer::from_layer(renderer.create_layer(LayerConfig { priority }).unwrap());
    FightScreenLayers {
        under_players: layer(0),
        over_players: layer(1),
        over_stage: layer(2),
        combos: [layer(3), layer(4), layer(5)],
    }
}

/// The palette row each item drawn now is drawn through, by item.
fn palette_rows(renderer: &mut Renderer) -> HashMap<ItemId, u32> {
    let mut primitives = Vec::new();
    renderer.render_primitives_into(&mut primitives);
    primitives
        .into_iter()
        .filter_map(|primitive| match primitive {
            RenderPrimitive::Quad(quad) => match quad.texture {
                RenderTexture::Indexed { palette_row, .. } => Some((quad.item, palette_row)),
                _ => None,
            },
            RenderPrimitive::Mesh(_) => None,
        })
        .collect()
}

#[test]
fn a_root_face_shows_its_remapped_palette_and_a_teammates_portrait_the_chosen_one() {
    let mut renderer = cache_tests::renderer();
    let (mut textures, portrait) = remappable_portrait(&mut renderer);
    let shown = |textures: &FightSpriteCache, of: PortraitOf| of.still_texture(textures, 0, portrait).unwrap().source;
    let chosen = shown(&textures, TEAMMATE);
    assert!(
        shown(&textures, ROOT) == chosen,
        "both in the chosen palette before any remap"
    );

    textures
        .follow_face_remaps(&mut renderer, 0, &first_to_second())
        .unwrap();
    assert!(shown(&textures, ROOT) == textures.face_texture(0, portrait).unwrap().source);
    assert!(shown(&textures, ROOT) != chosen, "the face follows the remaps");
    assert!(shown(&textures, TEAMMATE) == chosen, "the teammate's portrait doesn't");
}

#[test]
fn a_changed_face_palette_makes_again_only_root_faces_that_are_sprites_of_its_character() {
    let sprite = ElementType::Static(cache_tests::sprite(0));
    let action = ElementType::Animation(FACE_ACTION);
    let faces = Remade::FacesOf(0);
    assert!(faces.includes(ROOT, &sprite, 0));
    assert!(!faces.includes(ROOT, &sprite, 1), "another character's face");
    assert!(!faces.includes(TEAMMATE, &sprite, 0), "a teammate's portrait");
    assert!(!faces.includes(ROOT, &action, 0), "a face that plays an action");
    assert!(Remade::Character(0).includes(TEAMMATE, &sprite, 0));
    assert!(Remade::All.includes(TEAMMATE, &action, 1));
}

#[test]
fn the_palette_faces_were_made_in_is_kept_so_that_only_a_change_makes_them_again() {
    let mut renderer = cache_tests::renderer();
    let (mut textures, _) = remappable_portrait(&mut renderer);
    let mut layers = screen_layers(&mut renderer);
    let fight = PortraitCharacters {
        characters: &[],
        local_width: MOTIF_WIDTH,
    };
    let space = CoordinateSpace::fit_width(Size::new(MOTIF_WIDTH, MOTIF_HEIGHT), MOTIF_WIDTH);
    let mut view = FightPortraitsView::new();
    view.make_once(&mut renderer, &mut layers, &textures, fight, space)
        .unwrap();
    assert_eq!(view.applied_face_revisions[0], textures.face_revision(0));
    textures
        .follow_face_remaps(&mut renderer, 0, &first_to_second())
        .unwrap();
    assert_ne!(view.applied_face_revisions[0], textures.face_revision(0));
    view.follow_face_palettes(&mut renderer, &mut layers, &textures, fight, space)
        .unwrap();
    assert_eq!(view.applied_face_revisions[0], textures.face_revision(0));
}

#[test]
fn a_root_face_is_made_again_in_its_remapped_palette_where_a_teammates_portrait_stays() {
    let mut renderer = cache_tests::renderer();
    renderer
        .set_logical_viewport(ViewportConfig {
            size: UVec2::new(MOTIF_WIDTH, MOTIF_HEIGHT),
            projection: Projection::Letterbox,
        })
        .unwrap();
    let (mut textures, portrait) = remappable_portrait(&mut renderer);
    let mut layers = screen_layers(&mut renderer);
    let characters = [character(MOTIF_WIDTH, SECOND_ACTIONS)];
    let fight = PortraitCharacters {
        characters: &characters,
        local_width: MOTIF_WIDTH,
    };
    let space = CoordinateSpace::fit_width(Size::new(MOTIF_WIDTH, MOTIF_HEIGHT), MOTIF_WIDTH);
    let element = ElementDefinition {
        element_type: ElementType::Static(portrait),
        ..ElementDefinition::default()
    };
    let mut view = FightPortraitsView::new();
    view.plan(&mut layers, &element, Vec2::ZERO, ROOT, vec![0]);
    view.plan(&mut layers, &element, Vec2::new(TEAMMATE_X, 0.0), TEAMMATE, vec![0]);
    view.make_once(&mut renderer, &mut layers, &textures, fight, space)
        .unwrap();
    // The items of the root player's face and of the teammate's portrait, shown.
    let shown = |view: &FightPortraitsView, renderer: &mut Renderer| -> [ItemId; 2] {
        std::array::from_fn(|place| match &view.places[place].items[0] {
            Some(MemberPortrait::Still(placed)) => {
                placed.set_visible(renderer, true).unwrap();
                placed.item
            }
            _ => panic!("a still portrait"),
        })
    };
    let [root, teammate] = shown(&view, &mut renderer);
    let rows = palette_rows(&mut renderer);
    assert_eq!(rows[&root], rows[&teammate], "both in the chosen palette");

    // Nothing changed, nothing is made again.
    view.follow_face_palettes(&mut renderer, &mut layers, &textures, fight, space)
        .unwrap();
    assert_eq!(shown(&view, &mut renderer), [root, teammate]);

    textures
        .follow_face_remaps(&mut renderer, 0, &first_to_second())
        .unwrap();
    view.follow_face_palettes(&mut renderer, &mut layers, &textures, fight, space)
        .unwrap();
    let [remade, kept] = shown(&view, &mut renderer);
    assert_ne!(remade, root, "the face is made again");
    assert_eq!(kept, teammate, "the teammate's portrait isn't");
    // The face shows the variant its remaps draw it in, made beside it for comparison.
    let face = textures.face_texture(0, portrait).unwrap();
    let compared = renderer
        .create_sprite(face.source.sprite(), SpriteInit::new(layers.over_stage.id))
        .unwrap();
    let rows = palette_rows(&mut renderer);
    assert_eq!(rows[&remade], rows[&compared], "the remapped variant");
    assert_ne!(rows[&remade], rows[&kept]);

    // Once made, the same remaps make nothing again.
    view.follow_face_palettes(&mut renderer, &mut layers, &textures, fight, space)
        .unwrap();
    assert_eq!(shown(&view, &mut renderer), [remade, kept]);
}

/// Without `RemapSprite`, no character has a sprite remapped: a root player's face and a
/// teammate's portrait both show the `spr` written.
#[test]
fn a_portrait_shows_the_sprite_its_element_writes() {
    let written = SpriteId::new(9000, 1);
    let root = PortraitOf::Root { side: 0, slot: 0 };
    let teammate = PortraitOf::Teammate { side: 1, place: 0 };
    for of in [root, teammate] {
        for character in [0, 1] {
            assert_eq!(of.shown_sprite(character, written), written);
        }
    }
}
