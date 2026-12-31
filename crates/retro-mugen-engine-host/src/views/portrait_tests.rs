//! Portraits on the engine's real renderer without a GPU: each shows the character sprite its
//! motif names, told apart by their widths.

use engine::prelude::*;
use engine::{RenderPrimitive, Renderer};
use mugen_elements::ElementDefinition;
use mugen_file_system::FileCache;
use mugen_geometry::{CoordinateSpace, IVec2, Size};
use mugen_screens::{
    CachedPortrait, CharacterReference, LargePortraitPlace, LargePortraitPlaces, PortraitSprites, SelectCache,
    SelectCacheWriter, SelectCharacter, SelectData, SelectFile, SelectStage, LARGE_PORTRAIT, SMALL_PORTRAIT,
};
use mugen_sprites::{Palette, Sprite, SpriteFile, SpriteId, SpritePart, SpritePixels};
use mugen_text::TextFile;
use retro_mugen_game::{HeldLargePortraits, NeededPortraits, PortraitChange, PortraitKind, PortraitLoader};

use crate::images::{PortraitImages, PortraitPart, ScreenImages};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_layers::ElementLayers;
use crate::views::element_view::{ElementSource, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::face_view::{FaceLook, FaceView};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::portrait_item::{PortraitItem, PortraitPlacement};
use crate::views::tests::sprite_file_of;
use crate::views::text::{screen_pixel_shift, MotifFonts};
use crate::views::view_layers::ViewLayers;

/// The motif's and the character's: their portraits show at their own size.
const SCREEN: Size = Size::new(320, 240);
const ONE: CharacterReference = CharacterReference(0);
const THIRD_PORTRAIT: SpriteId = SpriteId::new(9000, 2);
/// The square sizes the character's sprites are told apart by.
const SMALL_WIDTH: u16 = 4;
const LARGE_WIDTH: u16 = 8;
const THIRD_WIDTH: u16 = 12;
const FACE: LargePortraitPlace = LargePortraitPlace::Face(0);
const VERSUS: LargePortraitPlace = LargePortraitPlace::Versus(0);

struct Portraits {
    renderer: Renderer,
    images: ScreenImages,
    view_layers: ViewLayers,
    portraits: PortraitImages,
    /// The character's sprites, `9000,0`, `9000,1` and `9000,2`.
    character_sprites: std::sync::Arc<SpriteFile>,
    /// The motif's: none, as nothing here draws them.
    motif_sprites: std::sync::Arc<SpriteFile>,
    data: SelectData,
    space: CoordinateSpace,
}

impl Portraits {
    fn new() -> Self {
        let mut renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        renderer
            .set_logical_viewport(ViewportConfig {
                size: uvec2(SCREEN.width, SCREEN.height),
                projection: Projection::Letterbox,
            })
            .unwrap();
        let images = ScreenImages::new(&mut renderer, &crate::images::SharedFonts::default()).unwrap();
        let mut view_layers = ViewLayers::new();
        view_layers.set_visible(&mut renderer, true).unwrap();
        let file = SelectFile::from_text(
            &TextFile::parse("[Characters]\none, stages/a.def\n"),
            mugen_text::NO_LANGUAGE,
        );
        let character = SelectCharacter::from_text(
            "chars/one/one.def",
            &TextFile::parse("[Info]\nname = One\n[Files]\nsprite = one.sff\n"),
            mugen_text::NO_LANGUAGE,
        );
        let stage = SelectStage::from_text(
            "stages/a.def",
            &TextFile::parse("[Info]\nname = A\n"),
            mugen_text::NO_LANGUAGE,
        );
        Self {
            renderer,
            images,
            view_layers,
            portraits: PortraitImages::default(),
            character_sprites: sprite_file_of(
                &[
                    (SMALL_PORTRAIT, SMALL_WIDTH),
                    (LARGE_PORTRAIT, LARGE_WIDTH),
                    (THIRD_PORTRAIT, THIRD_WIDTH),
                ],
                |_| 0,
            ),
            motif_sprites: sprite_file_of(&[], |_| 0),
            data: SelectData::new(1, 1, &file, vec![character], Vec::new(), Vec::new(), stage),
            space: CoordinateSpace::fit_width(SCREEN, SCREEN.width),
        }
    }

    /// Hands over sprite `shown` of the character as the grid's portrait, as the loader does.
    fn arrive_small(&mut self, shown: SpriteId) {
        let sprite = self.character_sprites.decode(shown).unwrap();
        self.portraits
            .add_small(&mut self.renderer, ONE, shown, sprite)
            .unwrap();
    }

    /// Hands over sprite `shown` of the character as the large portrait in `place`, which shows
    /// all of it.
    fn arrive_large(&mut self, place: LargePortraitPlace, shown: SpriteId) {
        let sprite = self.character_sprites.decode(shown).unwrap();
        let part = Some(SpritePart::whole(sprite.size));
        let places = LargePortraitPlaces::from_iter([place]);
        self.portraits
            .add_large(&mut self.renderer, ONE, places, &[PortraitPart { place, part }], sprite)
            .unwrap();
    }

    fn drop_large_except(&mut self, kept: LargePortraitPlaces) {
        self.portraits.drop_large(&mut self.renderer, ONE, kept).unwrap();
    }

    /// The widths of the quads the engine would draw.
    fn shown_widths(&mut self) -> Vec<f32> {
        let mut primitives = Vec::new();
        self.renderer.render_primitives_into(&mut primitives);
        primitives
            .into_iter()
            .filter_map(|primitive| match primitive {
                RenderPrimitive::Quad(quad) => Some(quad.positions[1].x - quad.positions[0].x),
                RenderPrimitive::Mesh(_) => None,
            })
            .collect()
    }

    /// The widths the portrait in `place` draws, showing `sprite` of the character.
    fn large_widths(&mut self, place: LargePortraitPlace, sprite: Option<SpriteId>) -> Vec<f32> {
        self.large_widths_on(place, sprite, ElementDefinition::default())
    }

    /// [`large_widths`](Self::large_widths) of one drawn as `element` says.
    fn large_widths_on(
        &mut self,
        place: LargePortraitPlace,
        sprite: Option<SpriteId>,
        element: ElementDefinition,
    ) -> Vec<f32> {
        let fonts = MotifFonts::default();
        let animations = mugen_animations::AnimationFile::default();
        let source = ElementSource {
            sprites: &self.motif_sprites,
            animations: &animations,
            fonts: &fonts,
            space: self.space,
            perspective: None,
            flip_pixel: MOTIF_FLIP_PIXEL,
            frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: screen_pixel_shift(&self.space),
        };
        let mut priorities = LayerPriorities::default();
        let under = ElementLayers::create_under(&mut self.renderer, &mut self.view_layers, &mut priorities).unwrap();
        let mut element_layers =
            ElementLayers::create(&mut self.renderer, &mut self.view_layers, &mut priorities, under).unwrap();
        let mut face = FaceView::create(
            &mut self.renderer,
            &mut self.images,
            &mut self.view_layers,
            &mut priorities,
            &mut element_layers,
            source,
            &element,
            &element,
        )
        .unwrap();
        let look = FaceLook {
            character: Some(ONE),
            place,
            sprite,
            loading_frame: None,
            data: &self.data,
            sprites: &self.motif_sprites,
            motif_width: SCREEN.width,
            space: self.space,
        };
        face.update(&mut self.renderer, &mut self.images, &element, &self.portraits, look)
            .unwrap();
        let widths = self.shown_widths();
        face.remove_portrait(&mut self.renderer).unwrap();
        widths
    }

    /// The widths a grid cell draws, its portraits showing `sprite`, and whether it waits.
    fn cell_widths(&mut self, sprite: Option<SpriteId>) -> (Vec<f32>, bool) {
        let shown = self.portraits.small(ONE, sprite);
        let element = ElementDefinition::default();
        let layer = self.renderer.create_layer(LayerConfig { priority: 0 }).unwrap();
        let mut item = PortraitItem::on(&mut DrawLayer::from_layer(layer));
        let space = self.space;
        item.show(&mut self.renderer, &element, Some(ONE), shown.texture, |_| {
            PortraitPlacement {
                position: Vec2::ZERO,
                scale: Vec2::ONE,
                space,
            }
        })
        .unwrap();
        let widths = self.shown_widths();
        item.remove(&mut self.renderer).unwrap();
        (widths, shown.waiting)
    }
}

#[test]
fn a_face_shows_the_sprite_its_motif_names() {
    let mut portraits = Portraits::new();
    portraits.arrive_large(FACE, SMALL_PORTRAIT);
    portraits.arrive_large(VERSUS, THIRD_PORTRAIT);
    assert_eq!(
        portraits.large_widths(FACE, Some(SMALL_PORTRAIT)),
        [f32::from(SMALL_WIDTH)]
    );
    assert_eq!(
        portraits.large_widths(VERSUS, Some(THIRD_PORTRAIT)),
        [f32::from(THIRD_WIDTH)]
    );
    // The second player's didn't come, so it isn't there to show.
    let second = LargePortraitPlace::Face(1);
    assert!(portraits.large_widths(second, Some(SMALL_PORTRAIT)).is_empty());
    // A face that names no sprite shows nothing.
    assert!(portraits.large_widths(FACE, None).is_empty());
    // On any layer: a motif screen draws every one of them. Follows Ikemen-GO.
    for layer in [-1, 1, 2] {
        let element = ElementDefinition {
            layer,
            ..ElementDefinition::default()
        };
        assert_eq!(
            portraits.large_widths_on(FACE, Some(SMALL_PORTRAIT), element),
            [f32::from(SMALL_WIDTH)],
            "layer {layer}"
        );
    }
}

#[test]
fn a_grid_cell_shows_the_sprite_its_motif_names_and_waits_only_for_that() {
    let mut portraits = Portraits::new();
    portraits.arrive_small(LARGE_PORTRAIT);
    assert_eq!(
        portraits.cell_widths(Some(LARGE_PORTRAIT)),
        (vec![f32::from(LARGE_WIDTH)], false)
    );
    assert_eq!(portraits.cell_widths(Some(SMALL_PORTRAIT)), (vec![], true));
    assert_eq!(portraits.cell_widths(None), (vec![], false));
}

#[test]
fn a_large_portrait_is_kept_apart_from_the_small_one_of_the_same_sprite() {
    let mut portraits = Portraits::new();
    portraits.arrive_small(SMALL_PORTRAIT);
    assert!(portraits.large_widths(FACE, Some(SMALL_PORTRAIT)).is_empty());
    assert!(portraits.portraits.large(ONE, FACE).waiting);
    portraits.drop_large_except(LargePortraitPlaces::NONE);
    assert_eq!(portraits.cell_widths(Some(SMALL_PORTRAIT)).0, [f32::from(SMALL_WIDTH)]);
}

#[test]
fn dropping_a_characters_large_portraits_leaves_those_kept_and_its_small_one() {
    let mut portraits = Portraits::new();
    portraits.arrive_small(SMALL_PORTRAIT);
    portraits.arrive_large(FACE, LARGE_PORTRAIT);
    portraits.arrive_large(VERSUS, THIRD_PORTRAIT);
    portraits.drop_large_except(LargePortraitPlaces::from_iter([VERSUS]));
    assert!(portraits.portraits.large(ONE, FACE).texture.is_none());
    assert!(portraits.large_widths(FACE, Some(LARGE_PORTRAIT)).is_empty());
    assert_eq!(
        portraits.large_widths(VERSUS, Some(THIRD_PORTRAIT)),
        [f32::from(THIRD_WIDTH)]
    );
    portraits.drop_large_except(LargePortraitPlaces::NONE);
    assert!(portraits.portraits.large(ONE, VERSUS).texture.is_none());
    assert_eq!(portraits.portraits.large_bytes(), 0);
    assert_eq!(portraits.cell_widths(Some(SMALL_PORTRAIT)).0, [f32::from(SMALL_WIDTH)]);
}

/// A true-colour sprite of `size`, opaque.
fn true_colour_sprite(size: Size) -> Sprite {
    Sprite {
        size,
        axis: IVec2::ZERO,
        pixels: SpritePixels::TrueColor {
            rgba: vec![u8::MAX; (size.width * size.height * 4) as usize],
            opaque: true,
        },
    }
}

/// The rows `top` to `bottom` of a sprite of [`STACKED`].
fn rows(top: u32, bottom: u32) -> Option<SpritePart> {
    Some(SpritePart {
        corner: IVec2::new(0, top as i32),
        size: Size::new(STACKED.width, bottom - top),
    })
}

/// Three portraits of 60 rows, one under the other.
const STACKED: Size = Size::new(30, 180);
const STACKED_ROW_BYTES: u64 = 30 * 4;

#[test]
fn each_place_holds_its_part_and_a_place_whose_part_is_held_shows_it_without_asking() {
    use LargePortraitPlace::{Face, Versus};
    let mut portraits = Portraits::new();
    let parts = |second_versus| {
        [
            (Face(0), rows(0, 60)),
            (Face(1), rows(0, 60)),
            (Versus(0), rows(120, 180)),
            (Versus(1), second_versus),
        ]
        .map(|(place, part)| PortraitPart { place, part })
    };
    let first = LargePortraitPlaces::from_iter([Face(0), Versus(0)]);
    // The second player's side of the versus screen shows another part.
    let parts = parts(rows(60, 120));
    let Portraits {
        portraits: images,
        renderer,
        ..
    } = &mut portraits;
    images
        .add_large(renderer, ONE, first, &parts, true_colour_sprite(STACKED))
        .unwrap();
    assert_eq!(images.large_bytes(), 120 * STACKED_ROW_BYTES);
    assert!(images.large(ONE, Face(1)).texture.is_some(), "the first player's");
    assert!(images.large(ONE, Versus(1)).waiting);
    // The second player's come: only the one that wasn't held is made.
    let second = LargePortraitPlaces::from_iter([Face(1), Versus(1)]);
    images
        .add_large(renderer, ONE, second, &parts, true_colour_sprite(STACKED))
        .unwrap();
    assert_eq!(images.large_bytes(), 180 * STACKED_ROW_BYTES);
    // An image goes once no place kept shows it.
    let kept = LargePortraitPlaces::from_iter([Face(1), Versus(0)]);
    images.drop_large(renderer, ONE, kept).unwrap();
    assert_eq!(images.large_bytes(), 120 * STACKED_ROW_BYTES);
    assert!(images.large(ONE, Face(0)).texture.is_none());
    images.drop_large(renderer, ONE, LargePortraitPlaces::NONE).unwrap();
    assert_eq!(images.large_bytes(), 0);
}

#[test]
fn a_place_that_shows_nothing_waits_for_nothing_once_its_portrait_came() {
    let mut portraits = Portraits::new();
    let places = LargePortraitPlaces::from_iter([VERSUS]);
    let part = PortraitPart {
        place: VERSUS,
        part: None,
    };
    let Portraits {
        portraits: images,
        renderer,
        ..
    } = &mut portraits;
    assert!(images.large(ONE, VERSUS).waiting);
    images
        .add_large(renderer, ONE, places, &[part], true_colour_sprite(STACKED))
        .unwrap();
    let shown = images.large(ONE, VERSUS);
    assert!(shown.texture.is_none() && !shown.waiting);
    assert_eq!(images.large_bytes(), 0);
}

/// Enough frames for a portrait to be read and decoded.
const FRAMES: usize = 4;

/// How often the character's sprite is read while the first player's cursor visits it, then the
/// second's, then the first's again; and once more by both after every portrait was let go of.
/// `second_versus` is the part of it the second player's side of the versus screen shows: the
/// others' are the first player's.
fn reads_of_a_character_both_visit(sprite: Sprite, second_versus: Option<SpritePart>) -> [usize; 2] {
    use LargePortraitPlace::{Face, Versus};
    let mut portraits = Portraits::new();
    let named = PortraitSprites {
        grid: None,
        ..PortraitSprites::default()
    };
    let mut writer = SelectCacheWriter::new(b"", mugen_text::NO_LANGUAGE, &named.read_before_a_fight());
    let cached = CachedPortrait {
        id: LARGE_PORTRAIT,
        sprite: &sprite,
    };
    writer.add(&portraits.data.characters[ONE.0], &[cached]).unwrap();
    let cache = std::sync::Arc::new(SelectCache::from_bytes(&writer.into_bytes().unwrap()).unwrap());
    let mut loader = PortraitLoader::new(&portraits.data, &named, Some(&cache));
    let mut files = FileCache::new();
    let parts = [
        (Face(0), rows(0, 60)),
        (Face(1), rows(0, 60)),
        (Versus(0), rows(120, 180)),
        (Versus(1), second_versus),
    ]
    .map(|(place, part)| PortraitPart { place, part });
    let Portraits {
        portraits: images,
        renderer,
        ..
    } = &mut portraits;
    let mut reads = 0;
    let mut show = |needed: NeededPortraits| {
        for _ in 0..FRAMES {
            let mut changes = Vec::new();
            loader.poll(&mut files, &needed, &mut changes);
            for change in changes {
                match change {
                    PortraitChange::Loaded {
                        character,
                        kind: PortraitKind::Large(arrived),
                        sprite,
                    } => {
                        reads += 1;
                        let places = images.add_large(renderer, character, arrived, &parts, sprite).unwrap();
                        loader.note_held(HeldLargePortraits { character, places });
                    }
                    PortraitChange::Dropped { character, kept } => {
                        images.drop_large(renderer, character, kept).unwrap()
                    }
                    other => panic!("only large portraits come and go: {other:?}"),
                }
            }
        }
        for place in LargePortraitPlace::ALL {
            let waiting = needed.places_of(ONE).contains(place) && images.large(ONE, place).waiting;
            assert!(!waiting, "{place:?} shows");
        }
        reads
    };
    let under_cursor_of = |player: usize| {
        NeededPortraits::default()
            .with(Face(player), Some(ONE))
            .with(Versus(player), Some(ONE))
    };
    show(under_cursor_of(0));
    show(under_cursor_of(1));
    let visited = show(under_cursor_of(0));
    show(NeededPortraits::default().with_no_others(true));
    show(under_cursor_of(1));
    let visited_again = show(under_cursor_of(0));
    [visited, visited_again - visited]
}

#[test]
fn a_character_the_other_player_visited_is_read_again_only_for_a_part_not_held() {
    let paletted = || Sprite {
        size: STACKED,
        axis: IVec2::ZERO,
        pixels: SpritePixels::Indexed {
            indices: vec![1; (STACKED.width * STACKED.height) as usize],
            palette: std::sync::Arc::new(Palette::new([mugen_sprites::Color::BLACK; Palette::COLOR_COUNT])),
            largest_index: Some(1),
        },
    };
    let (same, another) = (rows(120, 180), rows(60, 120));
    assert_eq!(
        reads_of_a_character_both_visit(paletted(), another),
        [1, 1],
        "held whole"
    );
    let true_colour = || true_colour_sprite(STACKED);
    assert_eq!(
        reads_of_a_character_both_visit(true_colour(), same),
        [1, 1],
        "both show the same parts, as mirrored ones do"
    );
    assert_eq!(
        reads_of_a_character_both_visit(true_colour(), None),
        [1, 2],
        "nothing shows of the second player's, so the first's isn't held when the second came first"
    );
    assert_eq!(
        reads_of_a_character_both_visit(true_colour(), another),
        [2, 2],
        "each shows a part of its own"
    );
}
