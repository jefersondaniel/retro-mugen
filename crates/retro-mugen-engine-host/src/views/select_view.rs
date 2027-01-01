//! [`SelectView`]: everything the select screen shows.

use engine::prelude::*;
use engine::Renderer;
use mugen_backgrounds::BackgroundLayer;
use mugen_elements::ElementDefinition;
use mugen_screens::{
    CharacterReference, CursorLook, LargePortraitPlace, LargePortraitPlaces, ScreenFade, SelectCell, SelectScreenState,
    StageChoice, StageFont, StageLook, MOST_TEAM_MEMBERS,
};
use mugen_sprites::Color as SpriteColor;
use retro_mugen_game::{MotifResources, VersusSession};

use crate::images::{PortraitImages, ScreenImages};
use crate::views::background_view::{prepare_background, viewport, BackgroundSource, BackgroundView};
use crate::views::draw_layer::DrawLayer;
use crate::views::element_layers::{ElementLayers, ElementSlot, SCREEN_LAYER_ROOM};
use crate::views::element_view::{ElementSource, ElementView, MOTIF_FLIP_PIXEL, MOTIF_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::face_view::{portrait_placement, FaceLook, FaceView};
use crate::views::layer_priorities::LayerPriorities;
use crate::views::portrait_item::PortraitItem;
use crate::views::screen_clear::ScreenClear;
use crate::views::team_menu_view::TeamMenuView;
use crate::views::text::{screen_pixel_shift, MotifFonts, TextLine};
use crate::views::view_layers::ViewLayers;

/// Nothing is drawn when text is emptied, so that needs no fonts.
const NO_FONTS: MotifFonts = [const { None }; mugen_screens::FONT_COUNT];

pub(super) fn element_source(resources: &MotifResources) -> ElementSource<'_> {
    ElementSource {
        sprites: &resources.motif_sprites,
        animations: &resources.motif.animations,
        fonts: &resources.fonts,
        space: resources.space,
        // The motif's screens see elements straight on. Follows Ikemen-GO.
        perspective: None,
        flip_pixel: MOTIF_FLIP_PIXEL,
        frame_angle_follows_facing: MOTIF_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: screen_pixel_shift(&resources.space),
    }
}

pub(super) fn background_source(resources: &MotifResources) -> BackgroundSource<'_> {
    BackgroundSource {
        definition: &resources.motif.select_background,
        sprites: &resources.select_sprites,
        animations: &resources.motif.animations,
        space: resources.space,
        viewport: viewport(&resources.space),
        camera: Vec2::ZERO,
        parallax_camera_height: 0.0,
        camera_motion: mugen_backgrounds::CameraMotion::STILL,
        zoom: mugen_backgrounds::BackgroundZoom::NONE,
    }
}

/// A cursor box, on a layer of its own that moves it: a side's cursor, or one of its done boxes.
struct CursorView {
    layer: LayerId,
    element: ElementView,
    /// What was last shown: `None` for hidden.
    applied: Option<Option<CursorLook>>,
}

impl CursorView {
    fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        layer: &mut DrawLayer,
        source: ElementSource,
        element: &ElementDefinition,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            layer: layer.id,
            element: ElementView::create_on_layer(renderer, images, layer, source, element, Vec2::ZERO)?,
            applied: None,
        })
    }

    fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        resources: &MotifResources,
        look: Option<CursorLook>,
    ) -> anyhow::Result<()> {
        if self.applied == Some(look) {
            return Ok(());
        }
        let before = self.applied.flatten().map(|applied| applied.position);
        self.applied = Some(look);
        let Some(look) = look else {
            return self.element.set_visible(renderer, false);
        };
        if before != Some(look.position) {
            let offset = Transform2D::translation(look.position * resources.space.scale);
            renderer.set_layer_transform(self.layer, offset)?;
        }
        self.element.set_visible(renderer, look.visible)?;
        self.element
            .show_frame(renderer, images, &resources.motif_sprites, look.frame)
    }
}

/// How many done boxes one side's sprites may show: in training and watch, the first player
/// picks for both sides with their own cursor, so every pick of both teams shows with it.
const DONE_BOXES_PER_LOOK: usize = 2 * MOST_TEAM_MEMBERS;

/// The boxes shown with one side's sprites: one on each pick made with them, and the cursor still
/// picking.
struct SideCursorsView {
    done: [CursorView; DONE_BOXES_PER_LOOK],
    active: CursorView,
}

/// The stage text, in the three fonts it shows in.
struct StageView {
    layer: DrawLayer,
    active: TextLine,
    active_second: TextLine,
    done: TextLine,
    applied: Option<Option<StageLook>>,
}

/// The text a stage choice shows.
fn stage_text(choice: StageChoice, session: &VersusSession) -> String {
    match choice {
        StageChoice::Random => "Stage: Random".to_string(),
        StageChoice::Stage(stage) => format!("Stage {}: {}", stage.0 + 1, session.data.stages[stage.0].name),
    }
}

impl StageView {
    fn update(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        resources: &MotifResources,
        session: &VersusSession,
        look: Option<StageLook>,
    ) -> anyhow::Result<()> {
        // Each line writes the same words, so one that waited for a face writes them once it is
        // here.
        for line in [&mut self.active, &mut self.active_second, &mut self.done] {
            line.write_waiting(renderer, images, &mut self.layer, &resources.fonts)?;
        }
        if self.applied == Some(look) {
            return Ok(());
        }
        let before = self.applied.flatten().map(|look| look.choice);
        self.applied = Some(look);
        let shown = look.map(|look| look.font);
        self.active.set_visible(renderer, shown == Some(StageFont::Active))?;
        self.active_second
            .set_visible(renderer, shown == Some(StageFont::ActiveSecond))?;
        self.done.set_visible(renderer, shown == Some(StageFont::Done))?;
        let Some(look) = look else { return Ok(()) };
        if before != Some(look.choice) {
            let text = stage_text(look.choice, session);
            let fonts = &resources.fonts;
            for line in [&mut self.active, &mut self.active_second, &mut self.done] {
                line.set_text(renderer, images, &mut self.layer, fonts, &text)?;
            }
        }
        Ok(())
    }
}

/// One cell's small portrait, and what shows until it arrives.
struct CellPortrait {
    character: mugen_screens::CharacterReference,
    anchor: Vec2,
    portrait: PortraitItem,
    loading: ElementView,
}

/// The grid, made when a session starts: which cells hold what isn't known before.
struct CellsView {
    /// Every cell's background, and every random cell's icon, made once for the session.
    backgrounds: Vec<ElementView>,
    random_icons: Vec<ElementView>,
    portraits: Vec<CellPortrait>,
    /// [`PortraitImages::revision`] when last looked at.
    applied_revision: Option<u64>,
    /// Whether a cell's text waits for a face. Made while the screen shows, the cells write it
    /// themselves once the face is here, as nothing else does.
    texts_wait: bool,
}

impl CellsView {
    fn elements(&mut self) -> impl Iterator<Item = &mut ElementView> {
        self.backgrounds
            .iter_mut()
            .chain(&mut self.random_icons)
            .chain(self.portraits.iter_mut().map(|cell| &mut cell.loading))
    }
}

/// The select screen. From the bottom up: the background's back layers, the mode's title, the
/// large portraits, the grid, then each side's team menu, its cursor and its done boxes over
/// it, the names, the stage text and the background's front layers. Follows Ikemen-GO. An element
/// whose `layerno` isn't 0 goes in its band instead ([`ElementLayers`]), in the same order: the
/// faces, the grid, then each side's team menu and boxes, whenever each is made or changes.
pub(crate) struct SelectView {
    images: ScreenImages,
    view_layers: ViewLayers,
    back: BackgroundView,
    faces: [FaceView; 2],
    cells_layer: DrawLayer,
    /// Where the grid goes in each band, set aside between the faces and the team menus, as the
    /// grid is made later, for each session.
    cells_slot: ElementSlot,
    cells: Option<CellsView>,
    cursors: [SideCursorsView; 2],
    names_layer: DrawLayer,
    /// By side, one under each box.
    names: [[TextLine; MOST_TEAM_MEMBERS]; 2],
    team_menus: [TeamMenuView; 2],
    /// The mode's name.
    title_layer: DrawLayer,
    title: TextLine,
    stage: StageView,
    front: BackgroundView,
    /// `None` after hiding, so showing again sets the clear colour.
    applied_fade: Option<ScreenFade>,
    /// What each frame starts from, entering from black.
    screen_clear: ScreenClear,
}

impl SelectView {
    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)?;
        self.images.destroy(renderer)
    }

    /// Makes the items of the screen, hidden, and what is left of its images: those
    /// [`MenuScreen::plan`](crate::views::menu_screen::MenuScreen::plan) lists are made in `images`
    /// already. Only what depends on the session is left for later: the grid, and the portraits.
    pub(crate) fn create(
        renderer: &mut Renderer,
        mut images: ScreenImages,
        priorities: &mut LayerPriorities,
        resources: &MotifResources,
    ) -> anyhow::Result<Self> {
        let mut view_layers = ViewLayers::new();
        let definition = &resources.motif.select;
        let space = resources.space;
        let scale = Vec2::splat(space.scale);
        let source = element_source(resources);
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
        let title_layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let shift = screen_pixel_shift(&space);
        let title = TextLine::new(
            definition.title_font,
            space.to_output(definition.title_offset),
            scale,
            shift,
        );
        let mut face = |player: usize, images: &mut ScreenImages, view_layers: &mut ViewLayers| {
            FaceView::create(
                renderer,
                images,
                view_layers,
                priorities,
                &mut element_layers,
                source,
                &definition.players[player].face,
                &definition.players[player].face_loading,
            )
        };
        let faces = [
            face(0, &mut images, &mut view_layers)?,
            face(1, &mut images, &mut view_layers)?,
        ];
        let cells_layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let cells_slot = element_layers.set_aside();
        // Each side's team menu, then its cursor, then its done boxes over it.
        let mut team_menus = Vec::with_capacity(2);
        let mut cursors = Vec::with_capacity(2);
        for side in 0..2 {
            let player = &definition.players[side];
            let menu_layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
            team_menus.push(TeamMenuView::create(
                renderer,
                &mut images,
                menu_layer,
                &mut element_layers,
                resources,
                source,
                &player.team_menu,
            )?);
            // Each on a layer of its own, which moves it, beside its band when its `layerno` isn't 0.
            let mut cursor = |element: &ElementDefinition, images: &mut ScreenImages| -> anyhow::Result<CursorView> {
                let mut layer = element_layers.own_layer_for(renderer, &mut view_layers, priorities, element)?;
                CursorView::create(renderer, images, &mut layer, source, element)
            };
            let active = cursor(&player.cursor_active, &mut images)?;
            let mut done = Vec::with_capacity(DONE_BOXES_PER_LOOK);
            for _ in 0..DONE_BOXES_PER_LOOK {
                done.push(cursor(&player.cursor_done, &mut images)?);
            }
            let done = done
                .try_into()
                .map_err(|_| anyhow::anyhow!("a done box for every pick"))?;
            cursors.push(SideCursorsView { done, active });
        }
        let names_layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let names = std::array::from_fn(|side| {
            let player = &definition.players[side];
            std::array::from_fn(|index| {
                TextLine::new(
                    player.name_font,
                    space.to_output(player.name_position(index)),
                    scale,
                    shift,
                )
            })
        });
        let stage_layer = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let stage_line = |font| TextLine::new(font, space.to_output(definition.stage_position), scale, shift);
        let stage = StageView {
            layer: stage_layer,
            active: stage_line(definition.stage_active_font),
            active_second: stage_line(definition.stage_active_second_font),
            done: stage_line(definition.stage_done_font),
            applied: None,
        };
        let team_menus = team_menus
            .try_into()
            .map_err(|_| anyhow::anyhow!("a team menu for each side"))?;
        let cursors = cursors
            .try_into()
            .map_err(|_| anyhow::anyhow!("cursors for each side"))?;
        Ok(Self {
            images,
            view_layers,
            back,
            faces,
            cells_layer,
            cells_slot,
            cells: None,
            cursors,
            names_layer,
            names,
            team_menus,
            title_layer,
            title,
            stage,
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

    /// Makes the grid of a session.
    fn make_cells(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        session: &VersusSession,
    ) -> anyhow::Result<CellsView> {
        let definition = &resources.motif.select;
        let source = element_source(resources);
        // The grid made before, if any, is gone: this one takes its place.
        self.cells_slot.restart();
        let mut view = CellsView {
            backgrounds: Vec::new(),
            random_icons: Vec::new(),
            portraits: Vec::new(),
            applied_revision: None,
            texts_wait: false,
        };
        for (position, cell) in session.data.cells() {
            let anchor = definition.cell_position(position);
            if cell != SelectCell::Empty || definition.show_empty_boxes {
                let mut background = ElementView::create_on_layer(
                    renderer,
                    &mut self.images,
                    self.cells_slot
                        .layer_for(&definition.cell_background, &mut self.cells_layer),
                    source,
                    &definition.cell_background,
                    anchor,
                )?;
                background.set_visible(renderer, true)?;
                view.backgrounds.push(background);
            }
            match cell {
                SelectCell::Empty => {}
                SelectCell::RandomSelect => {
                    let mut icon = ElementView::create_on_layer(
                        renderer,
                        &mut self.images,
                        self.cells_slot
                            .layer_for(&definition.cell_random, &mut self.cells_layer),
                        source,
                        &definition.cell_random,
                        anchor + definition.portrait.offset,
                    )?;
                    icon.set_visible(renderer, true)?;
                    view.random_icons.push(icon);
                }
                SelectCell::Character(character) => {
                    // Each cell's portrait over its background, whenever it comes, and what
                    // shows until it does in its place. Follows Ikemen-GO, which draws a cell's
                    // parts one after the other.
                    let portrait =
                        PortraitItem::on(self.cells_slot.layer_for(&definition.portrait, &mut self.cells_layer));
                    let loading = ElementView::create_on_layer(
                        renderer,
                        &mut self.images,
                        self.cells_slot
                            .layer_for(&definition.portrait_loading, &mut self.cells_layer),
                        source,
                        &definition.portrait_loading,
                        anchor,
                    )?;
                    view.portraits.push(CellPortrait {
                        character,
                        anchor,
                        portrait,
                        loading,
                    });
                }
            }
        }
        let texts_wait = view.elements().any(|element| element.text_waits());
        view.texts_wait = texts_wait;
        Ok(view)
    }

    fn update_cells(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        session: &VersusSession,
        state: &SelectScreenState,
        portraits: &PortraitImages,
    ) -> anyhow::Result<()> {
        let motif = &resources.motif;
        let definition = &motif.select;
        let space = resources.space;
        let Some(cells) = &mut self.cells else { return Ok(()) };
        if cells.texts_wait {
            let mut waiting = false;
            let backgrounds = cells
                .backgrounds
                .iter_mut()
                .map(|view| (view, &definition.cell_background));
            let icons = cells
                .random_icons
                .iter_mut()
                .map(|view| (view, &definition.cell_random));
            let loading = cells
                .portraits
                .iter_mut()
                .map(|cell| (&mut cell.loading, &definition.portrait_loading));
            // Each on the layer it was made on.
            for (element, made_from) in backgrounds.chain(icons).chain(loading) {
                let layer = self.cells_slot.layer_for(made_from, &mut self.cells_layer);
                element.write_waiting_text(renderer, &mut self.images, layer, &resources.fonts)?;
                waiting |= element.text_waits();
            }
            cells.texts_wait = waiting;
        }
        let sprite = motif.portrait_sprites.grid;
        if cells.applied_revision != Some(portraits.revision()) {
            cells.applied_revision = Some(portraits.revision());
            for cell in &mut cells.portraits {
                let shown = portraits.small(cell.character, sprite);
                let anchor = cell.anchor;
                cell.portrait.show(
                    renderer,
                    &definition.portrait,
                    Some(cell.character),
                    shown.texture,
                    |character| {
                        portrait_placement(
                            space,
                            &definition.portrait,
                            anchor,
                            &session.data,
                            character,
                            motif.local_size.width,
                        )
                    },
                )?;
                cell.loading.set_visible(renderer, shown.waiting)?;
            }
        }
        // An animation shows the same frame on every cell.
        let cell_frames = state.cell_frames(definition, &motif.animations);
        for background in &mut cells.backgrounds {
            background.show_frame(
                renderer,
                &mut self.images,
                &resources.motif_sprites,
                cell_frames.background,
            )?;
        }
        for icon in &mut cells.random_icons {
            icon.show_frame(renderer, &mut self.images, &resources.motif_sprites, cell_frames.random)?;
        }
        let frame = state.portrait_loading_frame(definition, &motif.animations);
        if frame.is_some() {
            for cell in &mut cells.portraits {
                if portraits.small(cell.character, sprite).waiting {
                    cell.loading
                        .show_frame(renderer, &mut self.images, &resources.motif_sprites, frame)?;
                }
            }
        }
        Ok(())
    }

    /// Shows the screen, changing what differs from the last frame shown.
    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        session: &VersusSession,
        state: &SelectScreenState,
        portraits: &PortraitImages,
    ) -> anyhow::Result<()> {
        self.view_layers.set_visible(renderer, true)?;
        if self.cells.is_none() {
            self.cells = Some(self.make_cells(renderer, resources, session)?);
        }
        let motif = &resources.motif;
        let definition = &motif.select;
        let fade = state.fade();
        if self.applied_fade != Some(fade) {
            self.applied_fade = Some(fade);
            self.view_layers.set_fade(renderer, fade)?;
        }
        // A background without `bgclearcolor` clears every frame to its default, black, so no
        // frame draws over the one before. Follows Ikemen-GO.
        let clear = motif.select_background.clear_color.unwrap_or(SpriteColor::BLACK);
        self.screen_clear.show(renderer, Some(clear), fade);
        let background = background_source(resources);
        self.back
            .update(renderer, &mut self.images, &background, &state.background)?;
        for (player, face) in self.faces.iter_mut().enumerate() {
            face.update(
                renderer,
                &mut self.images,
                &definition.players[player].face,
                portraits,
                FaceLook {
                    character: state.shown_character(player, &session.data),
                    place: LargePortraitPlace::Face(player),
                    sprite: motif.portrait_sprites.faces[player],
                    loading_frame: state.face_loading_frame(player, definition, &motif.animations),
                    data: &session.data,
                    sprites: &resources.motif_sprites,
                    motif_width: motif.local_size.width,
                    space: resources.space,
                },
            )?;
        }
        self.update_cells(renderer, resources, session, state, portraits)?;
        let animations = &motif.animations;
        // Each box shows with the sprites of the person who picks it: in training and watch both
        // sides' with the first player's, team co-op's partner with the other side's.
        let mut done_looks = [[None; DONE_BOXES_PER_LOOK]; 2];
        let mut active_looks = [None; 2];
        for player in 0..self.cursors.len() {
            let picked = (0..MOST_TEAM_MEMBERS).filter_map(|index| {
                state
                    .done_box_look(player, index, definition, animations)
                    .map(|look| (index, look))
            });
            for (index, look) in picked {
                done_looks[look.layout_side][player * MOST_TEAM_MEMBERS + index] = Some(look);
            }
            let look = state.cursor_look(player, definition, animations);
            let slot = &mut active_looks[look.layout_side];
            if look.visible || slot.is_none() {
                *slot = Some(look);
            }
        }
        for (cursors, (done_looks, active_look)) in
            self.cursors.iter_mut().zip(done_looks.into_iter().zip(active_looks))
        {
            for (done, look) in cursors.done.iter_mut().zip(done_looks) {
                done.update(renderer, &mut self.images, resources, look)?;
            }
            cursors
                .active
                .update(renderer, &mut self.images, resources, active_look)?;
        }
        for (player, names) in self.names.iter_mut().enumerate() {
            for (index, name) in names.iter_mut().enumerate() {
                name.set_text(
                    renderer,
                    &mut self.images,
                    &mut self.names_layer,
                    &resources.fonts,
                    state.shown_name(player, index, &session.data).unwrap_or_default(),
                )?;
            }
        }
        for (player, menu) in self.team_menus.iter_mut().enumerate() {
            let look = state.team_menu_look(player, definition, animations);
            menu.update(renderer, &mut self.images, resources, look)?;
        }
        self.title.set_text(
            renderer,
            &mut self.images,
            &mut self.title_layer,
            &resources.fonts,
            state.mode.title(),
        )?;
        self.stage
            .update(renderer, &mut self.images, resources, session, state.stage_look())?;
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
        for (player, face) in self.faces.iter_mut().enumerate() {
            if !kept.contains(LargePortraitPlace::Face(player)) {
                face.forget(renderer, character)?;
            }
        }
        Ok(())
    }

    /// Lets go of everything made for a session, before its portraits are freed.
    pub(crate) fn session_ended(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        for face in &mut self.faces {
            face.remove_portrait(renderer)?;
        }
        if let Some(cells) = self.cells.take() {
            for element in cells.backgrounds.into_iter().chain(cells.random_icons) {
                element.remove(renderer)?;
            }
            for mut cell in cells.portraits {
                cell.portrait.remove(renderer)?;
                cell.loading.remove(renderer)?;
            }
        }
        for name in self.names.iter_mut().flatten() {
            name.set_text(renderer, &mut self.images, &mut self.names_layer, &NO_FONTS, "")?;
        }
        Ok(())
    }
}
