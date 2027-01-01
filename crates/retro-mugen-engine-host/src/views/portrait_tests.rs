//! Portraits on the engine's real renderer without a GPU: each shows the character sprite its
//! motif names, told apart by their widths.

use engine::prelude::*;
use engine::{RenderPrimitive, Renderer};
use mugen_elements::ElementDefinition;
use mugen_geometry::{CoordinateSpace, IVec2, Size};
use mugen_screens::{
    CharacterReference, LargePortraitPlace, LargePortraitPlaces, SelectCharacter, SelectData, SelectFile, SelectStage,
    LARGE_PORTRAIT, SMALL_PORTRAIT,
};
use mugen_sprites::{Sprite, SpriteFile, SpriteId, SpritePart, SpritePixels};
use mugen_text::TextFile;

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
fn each_place_holds_its_own_part_and_lets_go_of_it_alone() {
    use LargePortraitPlace::{Face, Versus};
    let mut portraits = Portraits::new();
    // Both faces show the same part, and each side of the versus screen one beside the other's.
    let parts = [
        (Face(0), rows(0, 60)),
        (Face(1), rows(0, 60)),
        (Versus(0), rows(120, 150)),
        (Versus(1), rows(150, 180)),
    ]
    .map(|(place, part)| PortraitPart { place, part });
    let Portraits {
        portraits: images,
        renderer,
        ..
    } = &mut portraits;
    let arrive = |images: &mut PortraitImages, renderer: &mut Renderer, places: LargePortraitPlaces| {
        images
            .add_large(renderer, ONE, places, &parts, true_colour_sprite(STACKED))
            .unwrap()
    };
    arrive(
        images,
        renderer,
        LargePortraitPlaces::from_iter(LargePortraitPlace::ALL),
    );
    assert_eq!(images.large_bytes(), 120 * STACKED_ROW_BYTES);
    // The first player's pick.
    let first = LargePortraitPlaces::from_iter([Face(0), Versus(0)]);
    images.drop_large(renderer, ONE, first).unwrap();
    assert_eq!(images.large_bytes(), 90 * STACKED_ROW_BYTES);
    // The second player's face shows the first's image, which stays.
    let with_their_image = LargePortraitPlaces::from_iter([Face(0), Face(1), Versus(0)]);
    assert_eq!(images.large_places(ONE), with_their_image);
    let versus = LargePortraitPlaces::from_iter([Versus(0)]);
    images.drop_large(renderer, ONE, versus).unwrap();
    assert_eq!(images.large_bytes(), 30 * STACKED_ROW_BYTES);
    // Read again: what is held isn't made twice.
    let others = LargePortraitPlaces::from_iter([Face(0), Face(1), Versus(1)]);
    assert!(images.large(ONE, Versus(1)).waiting);
    arrive(images, renderer, others);
    assert_eq!(images.large_bytes(), 120 * STACKED_ROW_BYTES);
    images.drop_large(renderer, ONE, LargePortraitPlaces::NONE).unwrap();
    assert_eq!(images.large_bytes(), 0);
}

#[test]
fn a_place_that_shares_an_image_kept_still_has_it() {
    let mut portraits = Portraits::new();
    let both = LargePortraitPlaces::from_iter([FACE, VERSUS]);
    // A paletted one, which is held whole.
    let sprite = portraits.character_sprites.decode(LARGE_PORTRAIT).unwrap();
    let parts = [FACE, VERSUS].map(|place| PortraitPart {
        place,
        part: Some(SpritePart::whole(sprite.size)),
    });
    portraits
        .portraits
        .add_large(&mut portraits.renderer, ONE, both, &parts, sprite)
        .unwrap();
    let bytes = portraits.portraits.large_bytes();
    portraits.drop_large_except(LargePortraitPlaces::from_iter([VERSUS]));
    assert_eq!(portraits.portraits.large_places(ONE), both);
    assert_eq!(
        portraits.large_widths(FACE, Some(LARGE_PORTRAIT)),
        [f32::from(LARGE_WIDTH)]
    );
    assert_eq!(portraits.portraits.large_bytes(), bytes);
    portraits.drop_large_except(LargePortraitPlaces::NONE);
    assert!(portraits.portraits.large_places(ONE).is_empty());
    assert_eq!(portraits.portraits.large_bytes(), 0);
}

#[test]
fn a_portrait_read_for_one_player_serves_every_place_its_image_shows() {
    use LargePortraitPlace::{Face, Versus};
    let second = LargePortraitPlaces::from_iter([Face(1), Versus(1)]);
    let held_when = |first_face, first_versus| {
        let mut portraits = Portraits::new();
        let parts = [
            (Face(0), first_face),
            (Face(1), rows(0, 60)),
            (Versus(0), first_versus),
            (Versus(1), rows(0, 60)),
        ]
        .map(|(place, part)| PortraitPart { place, part });
        let sprite = true_colour_sprite(STACKED);
        portraits
            .portraits
            .add_large(&mut portraits.renderer, ONE, second, &parts, sprite)
            .unwrap();
        assert_eq!(portraits.portraits.large_bytes(), 60 * STACKED_ROW_BYTES);
        portraits.portraits.large_places(ONE)
    };
    // The same part, one within it, and nothing at all.
    let all = LargePortraitPlaces::from_iter(LargePortraitPlace::ALL);
    assert_eq!(held_when(rows(0, 60), rows(15, 45)), all);
    assert_eq!(held_when(None, rows(0, 60)), all);
    // Another part isn't made.
    let but_one = LargePortraitPlaces::from_iter([Face(1), Versus(0), Versus(1)]);
    assert_eq!(held_when(rows(60, 120), rows(0, 60)), but_one);
}

#[test]
fn portraits_that_arrive_apart_never_take_more_than_the_whole_together() {
    let mut portraits = Portraits::new();
    let parts = [(FACE, rows(0, 120)), (VERSUS, rows(60, 180))].map(|(place, part)| PortraitPart { place, part });
    let Portraits {
        portraits: images,
        renderer,
        ..
    } = &mut portraits;
    for place in [FACE, VERSUS] {
        let places = LargePortraitPlaces::from_iter([place]);
        images
            .add_large(renderer, ONE, places, &parts, true_colour_sprite(STACKED))
            .unwrap();
        assert!(images.large(ONE, place).texture.is_some());
        assert_eq!(images.large_bytes(), 180 * STACKED_ROW_BYTES);
    }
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
