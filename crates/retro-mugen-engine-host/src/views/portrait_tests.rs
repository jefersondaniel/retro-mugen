//! Portraits on the engine's real renderer without a GPU: each shows the character sprite its
//! motif names, told apart by their widths.

use engine::prelude::*;
use engine::{RenderPrimitive, Renderer};
use mugen_elements::ElementDefinition;
use mugen_geometry::{CoordinateSpace, Size};
use mugen_screens::{
    CharacterReference, SelectCharacter, SelectData, SelectFile, SelectStage, LARGE_PORTRAIT, SMALL_PORTRAIT,
};
use mugen_sprites::{SpriteFile, SpriteId};
use mugen_text::TextFile;
use retro_mugen_game::PortraitKind;

use crate::images::{PortraitImages, ScreenImages};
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

    /// Hands over sprite `sprite` of the character as the portrait `kind`, as the loader does.
    fn arrive(&mut self, kind: PortraitKind, sprite: SpriteId) {
        let sprite = self.character_sprites.decode(sprite).unwrap();
        self.portraits.add(&mut self.renderer, ONE, kind, sprite).unwrap();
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

    /// The widths a face draws, showing `sprite` of the character.
    fn face_widths(&mut self, sprite: Option<SpriteId>) -> Vec<f32> {
        self.face_widths_on(sprite, ElementDefinition::default())
    }

    /// [`face_widths`](Self::face_widths) of a face drawn as `element` says.
    fn face_widths_on(&mut self, sprite: Option<SpriteId>, element: ElementDefinition) -> Vec<f32> {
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
        let shown = self.portraits.look(ONE, sprite.map(PortraitKind::Small));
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
    portraits.arrive(PortraitKind::Large(SMALL_PORTRAIT), SMALL_PORTRAIT);
    portraits.arrive(PortraitKind::Large(THIRD_PORTRAIT), THIRD_PORTRAIT);
    assert_eq!(portraits.face_widths(Some(SMALL_PORTRAIT)), [f32::from(SMALL_WIDTH)]);
    assert_eq!(portraits.face_widths(Some(THIRD_PORTRAIT)), [f32::from(THIRD_WIDTH)]);
    // 9000,1 wasn't asked for, so it isn't there to show.
    assert!(portraits.face_widths(Some(LARGE_PORTRAIT)).is_empty());
    // A sprite not read for portraits shows nothing.
    assert!(portraits.face_widths(None).is_empty());
    // On any layer: a motif screen draws every one of them. Follows Ikemen-GO.
    for layer in [-1, 1, 2] {
        let element = ElementDefinition {
            layer,
            ..ElementDefinition::default()
        };
        assert_eq!(
            portraits.face_widths_on(Some(SMALL_PORTRAIT), element),
            [f32::from(SMALL_WIDTH)],
            "layer {layer}"
        );
    }
}

#[test]
fn a_grid_cell_shows_the_sprite_its_motif_names_and_waits_only_for_that() {
    let mut portraits = Portraits::new();
    portraits.arrive(PortraitKind::Small(LARGE_PORTRAIT), LARGE_PORTRAIT);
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
    portraits.arrive(PortraitKind::Small(SMALL_PORTRAIT), SMALL_PORTRAIT);
    assert!(portraits.face_widths(Some(SMALL_PORTRAIT)).is_empty());
    assert!(
        portraits
            .portraits
            .look(ONE, Some(PortraitKind::Large(SMALL_PORTRAIT)))
            .waiting
    );
    portraits.portraits.drop_large(&mut portraits.renderer, ONE).unwrap();
    assert_eq!(portraits.cell_widths(Some(SMALL_PORTRAIT)).0, [f32::from(SMALL_WIDTH)]);
}

#[test]
fn dropping_a_characters_large_portraits_drops_every_one_and_keeps_its_small_one() {
    let mut portraits = Portraits::new();
    portraits.arrive(PortraitKind::Small(SMALL_PORTRAIT), SMALL_PORTRAIT);
    let shown = [SMALL_PORTRAIT, LARGE_PORTRAIT, THIRD_PORTRAIT];
    for sprite in shown {
        portraits.arrive(PortraitKind::Large(sprite), sprite);
    }
    portraits.portraits.drop_large(&mut portraits.renderer, ONE).unwrap();
    for sprite in shown {
        assert!(
            portraits.portraits.large(ONE, sprite).is_none(),
            "{sprite:?} is let go of"
        );
        assert!(portraits.face_widths(Some(sprite)).is_empty());
    }
    assert_eq!(portraits.cell_widths(Some(SMALL_PORTRAIT)).0, [f32::from(SMALL_WIDTH)]);
}
