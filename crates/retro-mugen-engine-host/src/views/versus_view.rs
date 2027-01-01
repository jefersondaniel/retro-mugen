//! [`VersusView`]: everything the versus screen shows.

use engine::Renderer;
use mugen_backgrounds::BackgroundLayer;
use mugen_elements::{ElementDefinition, ElementType};
use mugen_geometry::{CoordinateSpace, Vec2};
use mugen_screens::{
    CharacterReference, LargePortraitPlace, LargePortraitPlaces, ScreenFade, VersusScreenState, MOST_TEAM_MEMBERS,
};
use mugen_sprites::Color as SpriteColor;
use retro_mugen_game::{MotifResources, VersusSession};

use crate::images::{PortraitImages, ScreenImages};
use crate::views::background_view::{prepare_background, viewport, BackgroundSource, BackgroundView};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_layers::{ElementLayers, SCREEN_LAYER_ROOM};
use crate::views::element_view::{
    element_text_line, ElementSource, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
};
use crate::views::face_view::{FaceLook, FaceView};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::screen_clear::ScreenClear;
use crate::views::text::{screen_pixel_shift, MotifFonts, TextLine};
use crate::views::view_layers::ViewLayers;

pub(super) fn background_source(resources: &MotifResources) -> BackgroundSource<'_> {
    BackgroundSource {
        definition: &resources.motif.versus_background,
        sprites: &resources.versus_sprites,
        animations: &resources.motif.animations,
        space: resources.space,
        viewport: viewport(&resources.space),
        camera: Vec2::ZERO,
        parallax_camera_height: 0.0,
        camera_motion: mugen_backgrounds::CameraMotion::STILL,
        zoom: mugen_backgrounds::BackgroundZoom::NONE,
    }
}

/// The versus screen, in drawing order: the background's back elements, the
/// portraits, the names, and the background's front elements.
pub(crate) struct VersusView {
    images: ScreenImages,
    view_layers: ViewLayers,
    /// Where its elements whose `layerno` isn't 0 go.
    element_layers: ElementLayers,
    back: BackgroundView,
    faces: [FaceView; 2],
    names_layer: DrawLayer,
    /// By side, a line for each member of its team, in the order picked, at its name place:
    /// every member gets a name, whatever the team's mode. Follows Ikemen-GO.
    names: [[TextLine; MOST_TEAM_MEMBERS]; 2],
    /// Arcade mode's match number. `match` is a text only: given as a sprite or an animation, it
    /// shows nothing. Follows Ikemen-GO.
    match_text: MatchNumberText,
    front: BackgroundView,
    /// `None` after hiding, so showing again sets the clear colour.
    applied_fade: Option<ScreenFade>,
    /// What each frame starts from, entering from black.
    screen_clear: ScreenClear,
}

impl VersusView {
    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)?;
        self.images.destroy(renderer)
    }

    /// Makes the items of the screen, hidden, and what is left of its images: those
    /// [`MenuScreen::plan`](crate::views::menu_screen::MenuScreen::plan) lists are made in `images`
    /// already.
    pub(crate) fn create(
        renderer: &mut Renderer,
        mut images: ScreenImages,
        priorities: &mut LayerPriorities,
        resources: &MotifResources,
    ) -> anyhow::Result<Self> {
        let mut view_layers = ViewLayers::new();
        let definition = &resources.motif.versus;
        let space = resources.space;
        let source = ElementSource {
            sprites: &resources.motif_sprites,
            animations: &resources.motif.animations,
            fonts: &resources.fonts,
            space,
            // The motif's screens see elements straight on. Follows Ikemen-GO.
            perspective: None,
            flip_pixel: MOTIF_FLIP_PIXEL,
            frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
            right_aligned_shift: screen_pixel_shift(&space),
        };
        let background = background_source(resources);
        prepare_background(
            renderer,
            &mut images,
            background.definition,
            background.sprites,
            background.animations,
        )?;
        let under = ElementLayers::create_under(renderer, &mut view_layers, priorities)?;
        let back = BackgroundView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            &background,
            BackgroundLayer::Back,
        )?;
        // The screen's own layers draw between its backgrounds, made from priorities set aside
        // for them once the front background and the bands over it are made.
        let mut screen_priorities = priorities.set_aside(SCREEN_LAYER_ROOM);
        let front = BackgroundView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            &background,
            BackgroundLayer::Front,
        )?;
        let mut element_layers = ElementLayers::create(renderer, &mut view_layers, priorities, under)?;
        let priorities = &mut screen_priorities;
        let mut face = |player: usize, images: &mut ScreenImages, view_layers: &mut ViewLayers| {
            FaceView::create(
                renderer,
                images,
                view_layers,
                priorities,
                &mut element_layers,
                source,
                &definition.players[player].portrait,
                &definition.players[player].portrait_loading,
            )
        };
        let faces = [
            face(0, &mut images, &mut view_layers)?,
            face(1, &mut images, &mut view_layers)?,
        ];
        let names_layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let names = std::array::from_fn(|side| {
            let player = &definition.players[side];
            std::array::from_fn(|index| {
                TextLine::new(
                    player.name_font,
                    space.to_output(player.name_position(index)),
                    Vec2::splat(space.scale),
                    screen_pixel_shift(&space),
                )
            })
        });
        let match_text = MatchNumberText::create(
            renderer,
            &mut images,
            &resources.fonts,
            &definition.match_number,
            &space,
        )?;
        Ok(Self {
            images,
            view_layers,
            element_layers,
            back,
            faces,
            names_layer,
            names,
            match_text,
            front,
            applied_fade: None,
            screen_clear: ScreenClear::new(),
        })
    }

    pub(crate) fn warm_up(&mut self, renderer: &mut Renderer) -> bool {
        self.images.warm_up(renderer)
    }

    /// What the engine holds for the screen's images and fonts.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> u64 {
        self.images.held_bytes(renderer)
    }

    /// Lets go of images it doesn't draw while they take more than they may, once it has shown.
    pub(crate) fn fit_images(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.images.fit(renderer)
    }

    pub(crate) fn hide(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.applied_fade = None;
        self.screen_clear.leave();
        self.view_layers.set_visible(renderer, false)
    }

    /// Shows the screen, changing what differs from the last frame shown.
    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        session: &VersusSession,
        state: &VersusScreenState,
        portraits: &PortraitImages,
    ) -> anyhow::Result<()> {
        self.view_layers.set_visible(renderer, true)?;
        let motif = &resources.motif;
        let definition = &motif.versus;
        let fade = state.fade();
        if self.applied_fade != Some(fade) {
            self.applied_fade = Some(fade);
            self.view_layers.set_fade(renderer, fade)?;
        }
        // A background without `bgclearcolor` clears every frame to its default, black, so no
        // frame draws over the one before. Follows Ikemen-GO.
        let clear = motif.versus_background.clear_color.unwrap_or(SpriteColor::BLACK);
        self.screen_clear.show(renderer, Some(clear), fade);
        let background = background_source(resources);
        self.back
            .update(renderer, &mut self.images, &background, &state.background)?;
        for (player, face) in self.faces.iter_mut().enumerate() {
            let character = state.parameters.leader(player).character.reference;
            face.update(
                renderer,
                &mut self.images,
                &definition.players[player].portrait,
                portraits,
                FaceLook {
                    character: Some(character),
                    place: LargePortraitPlace::Versus(player),
                    sprite: motif.portrait_sprites.versus[player],
                    loading_frame: state.portrait_loading_frame(player, definition, &motif.animations),
                    data: &session.data,
                    sprites: &resources.motif_sprites,
                    motif_width: motif.local_size.width,
                    space: resources.space,
                },
            )?;
        }
        for (side, names) in self.names.iter_mut().enumerate() {
            let members = state.parameters.teams[side].members();
            for (index, name) in names.iter_mut().enumerate() {
                let text = members.get(index).map_or("", |member| {
                    session.data.characters[member.character.reference.0].name.as_str()
                });
                name.set_text(
                    renderer,
                    &mut self.images,
                    &mut self.names_layer,
                    &resources.fonts,
                    text,
                )?;
            }
        }
        // Only arcade mode has a match number.
        let number = state.parameters.match_number;
        self.match_text.show(
            renderer,
            &mut self.images,
            self.element_layers
                .layer_for(&definition.match_number, &mut self.names_layer),
            &resources.fonts,
            &definition.match_number,
            number,
        )?;
        self.front
            .update(renderer, &mut self.images, &background, &state.background)
    }

    /// Lets go of large portraits about to be freed: those of `character` but in the places
    /// `kept`.
    pub(crate) fn forget_faces(
        &mut self,
        renderer: &mut Renderer,
        character: CharacterReference,
        kept: LargePortraitPlaces,
    ) -> anyhow::Result<()> {
        for (side, face) in self.faces.iter_mut().enumerate() {
            if !kept.contains(LargePortraitPlace::Versus(side)) {
                face.forget(renderer, character)?;
            }
        }
        Ok(())
    }

    /// Lets go of what shows a session's portraits, before they are freed.
    pub(crate) fn session_ended(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        for face in &mut self.faces {
            face.remove_portrait(renderer)?;
        }
        Ok(())
    }
}

/// Arcade mode's match number, written with `match`'s font: its line, made with its font while the
/// screen prepares, and the number it last wrote.
struct MatchNumberText {
    line: Option<TextLine>,
    shown: Option<i32>,
}

impl MatchNumberText {
    fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        fonts: &MotifFonts,
        element: &ElementDefinition,
        space: &CoordinateSpace,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            line: element_text_line(renderer, images, fonts, element, space)?,
            shown: None,
        })
    }

    /// Writes `element`'s text with `number`, or hides it when there is none, as only arcade
    /// mode has a match number.
    fn show(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        fonts: &MotifFonts,
        element: &ElementDefinition,
        number: Option<i32>,
    ) -> anyhow::Result<()> {
        let Some(line) = &mut self.line else {
            return Ok(());
        };
        line.set_visible(renderer, number.is_some())?;
        if self.shown == number {
            return line.write_waiting(renderer, images, layer, fonts);
        }
        self.shown = number;
        if let (Some(number), ElementType::Text { text, .. }) = (number, &element.element_type) {
            line.set_text(renderer, images, layer, fonts, &mugen_screens::match_text(text, number))?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "versus_view_tests.rs"]
mod versus_view_tests;
