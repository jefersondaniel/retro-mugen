//! [`FightView`]: everything a fight shows.

use std::collections::HashSet;

use engine::prelude::*;
use engine::Renderer;
use mugen_animations::Animation;
use mugen_backgrounds::{BackgroundLayer, BackgroundZoom, CameraMotion};
use mugen_fight::SIDE_COUNT;
use mugen_geometry::{Rectangle, Size, Vec2};
use mugen_screens::ScreenFade;
use mugen_sprites::{Color as SpriteColor, SpriteId};
use mugen_stages::{Camera, StageCamera};
use retro_mugen_game::{first_frame, CombatScreenState, FightResources, FightSprites, MemoryBudget, MotifResources};

use crate::images::ScreenImages;
use crate::views::announcements_view::AnnouncementsView;
use crate::views::background_view::{prepare_background, viewport, BackgroundSource, BackgroundView};
use crate::views::debug_view::DebugView;
use crate::views::draw_layer::DrawLayer;
use crate::views::element_view::{fight_flip_pixel, ElementSource, FIGHT_FRAME_ANGLE_FOLLOWS_FACING};
use crate::views::environment_color_view::EnvironmentColorView;
use crate::views::fade_bars_view::FadeBarsView;
use crate::views::fade_colors::FadeColors;
use crate::views::fight_screen_view::{FightScreenLayers, FightScreenView, FIGHT_SCREEN_LAYER_COUNT};
use crate::views::fight_sprite_cache::FightHeldBytes;
use crate::views::fight_sprite_cache::{FightSpriteCache, SpriteOwner, ToPrepare};
use crate::views::fight_sprites_view::{create_floor, FightSpritesView, SpriteLayers};
use crate::views::item_colors::LayerEffect;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::overdraw_fill_view::OverdrawFillView;
use crate::views::pause_view::PauseView;
use crate::views::picture_plan::PreparationBudget;
use crate::views::screen_clear::clear_to_black;
use crate::views::stage_scene_view::StageSceneView;
use crate::views::text::FIGHT_SCREEN_SHIFT;
use crate::views::turned_sprite::{Perspective, EYE_DISTANCE};
use crate::views::view_layers::{LayerEffects, ViewLayers};

/// What a darkening super pause multiplies every channel of the stage and the fight screen by.
/// Follows Ikemen-GO's default brightness during a super pause: half.
const DARKENED_BRIGHTNESS: f32 = 0.5;
/// How much of the picture under it the overlay over a post-match screen on the stage keeps.
/// Follows Ikemen-GO's post-match overlay, whose `overlay.alpha` is `0, 128`: it adds none of its
/// own colour and keeps the picture under it at 128 out of 255.
const SCENE_OVERLAY_KEPT_SHARE: f32 = 128.0 / 255.0;
/// The colour of that overlay: black, opaque enough to keep exactly
/// [`SCENE_OVERLAY_KEPT_SHARE`] of what is under it.
const SCENE_OVERLAY_COLOR: Color = Color::rgba(0.0, 0.0, 0.0, 1.0 - SCENE_OVERLAY_KEPT_SHARE);
/// The width of the screen the eye's distance is measured against: Ikemen-GO's, 320 units, as
/// for a character of the 320 `localcoord` it measures `2048` units for.
const PERSPECTIVE_SCREEN_WIDTH: f32 = 320.0;
/// The layers each `layerno` of the fight screen has: its own, its combos', its announcements'
/// and the post-match screens' texts'.
const LAYERS_A_LAYERNO_HAS: usize = 4;

/// The colour darkened layers are multiplied by, white when nothing darkens them.
fn darkening(darkened: bool) -> Color {
    match darkened {
        true => Color::rgb(DARKENED_BRIGHTNESS, DARKENED_BRIGHTNESS, DARKENED_BRIGHTNESS),
        false => Color::WHITE,
    }
}

/// Where the fight's sprites turned in depth are seen from. Follows Ikemen-GO: from in front of
/// the middle of the screen, 2048 units of a screen 320 units wide away.
fn sprite_perspective(output: Rectangle) -> Perspective {
    Perspective {
        centre: output.position() + output.size() / 2.0,
        eye_distance: EYE_DISTANCE * output.width() / PERSPECTIVE_SCREEN_WIDTH,
    }
}

/// How many shadows are meshes from the fight's first frame: each root player's, on a stage
/// that leans the shadows it casts.
fn leaned_shadows(fight: &FightResources) -> usize {
    let shadow = &fight.stage.shadow;
    match shadow.horizontal_shear != 0.0 && shadow.intensity > 0 {
        true => fight.teams.roots().len(),
        false => 0,
    }
}

/// The black that dims everything under the fight screen's second layer, the stage and the
/// players alike, while a post-match screen plays on the stage. Follows Ikemen-GO.
struct SceneOverlay {
    item: ItemId,
    /// Whether it shows, as last applied.
    applied: Option<bool>,
}

impl SceneOverlay {
    fn create(
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        view_layers: &mut ViewLayers,
        priorities: &mut LayerPriorities,
        output: Rectangle,
    ) -> anyhow::Result<Self> {
        let mut layer = DrawLayer::create(renderer, view_layers, priorities)?;
        let white = images.white(renderer)?;
        let init = layer
            .next_sprite()
            .position(output.position())
            .scale(output.size())
            .color_mod(SCENE_OVERLAY_COLOR)
            .visible(false);
        Ok(Self {
            item: renderer.create_sprite(white.sprite(), init)?,
            applied: None,
        })
    }

    fn update(&mut self, renderer: &mut Renderer, shown: bool) -> anyhow::Result<()> {
        if self.applied == Some(shown) {
            return Ok(());
        }
        self.applied = Some(shown);
        renderer.update_sprite(self.item, SpriteMutation::new().visible(shown))?;
        Ok(())
    }
}

/// What the fight screen's elements are drawn from. Follows Ikemen-GO: they are seen straight on,
/// without perspective.
pub(crate) fn element_source<'a>(resources: &MotifResources, fight: &'a FightResources) -> ElementSource<'a> {
    ElementSource {
        sprites: &fight.fight_sprites,
        animations: &fight.fight_screen.animations,
        fonts: &fight.fonts,
        space: resources.space,
        perspective: None,
        flip_pixel: fight_flip_pixel(&resources.space),
        frame_angle_follows_facing: FIGHT_FRAME_ANGLE_FOLLOWS_FACING,
        right_aligned_shift: FIGHT_SCREEN_SHIFT,
    }
}

/// Where a fight's camera is for its stage's background: where its elements scroll to, and its
/// height down the stage as a parallax's vertical scale sees it.
struct BackgroundCamera {
    position: Vec2,
    parallax_height: f32,
}

fn background_source<'a>(
    resources: &MotifResources,
    fight: &'a FightResources,
    camera: BackgroundCamera,
    camera_motion: CameraMotion,
    zoom: BackgroundZoom,
) -> BackgroundSource<'a> {
    BackgroundSource {
        definition: &fight.stage.background,
        sprites: &fight.stage_sprites,
        animations: &fight.stage.animations,
        space: fight.stage_space,
        viewport: viewport(&resources.space),
        camera: camera.position,
        parallax_camera_height: camera.parallax_height,
        camera_motion,
        zoom,
    }
}

/// What a fight's camera can do to its stage's elements. Decided when the fight loads: see
/// [`camera_motion_of`].
fn camera_motion(fight: &FightResources) -> CameraMotion {
    let characters_zoom = fight.characters.iter().any(|character| character.states.zooms());
    camera_motion_of(&fight.stage.camera, characters_zoom)
}

/// What the camera `camera` of a fight's stage can do to its elements, `characters_zoom` when a
/// character's states have a `Zoom`.
///
/// Our own rule: the stage's elements zoom when the stage's own zoom keys say its camera zooms,
/// `mugen.cfg`'s `[Misc] ForceStageZoomout` counted, as the fight's stage is read with it, or
/// when a character's states have a `Zoom`; the documentation names no `Zoom` controller, so the
/// stage's keys alone decide otherwise. Where a close-up looks moves the camera, which a fight's
/// camera does anyway.
fn camera_motion_of(camera: &StageCamera, characters_zoom: bool) -> CameraMotion {
    CameraMotion {
        moves: true,
        zooms: camera.zooms() || characters_zoom,
    }
}

/// Fills the output with the colour a stage clears to, on a layer of its own that the
/// caller makes first. Clearing the renderer to it would also paint the bars beside the
/// output, as `debugbg`'s magenta would. Most stages clear to black, and draw no fill. Gives the
/// layer, when it draws one.
fn create_stage_fill(
    renderer: &mut Renderer,
    images: &mut ScreenImages,
    view_layers: &mut ViewLayers,
    priorities: &mut LayerPriorities,
    resources: &MotifResources,
    fight: &FightResources,
) -> anyhow::Result<Option<LayerId>> {
    let Some(color) = fight
        .stage
        .background
        .clear_color
        .filter(|color| *color != SpriteColor::BLACK)
    else {
        return Ok(None);
    };
    let mut layer = DrawLayer::create(renderer, view_layers, priorities)?;
    let white = images.white(renderer)?;
    let output = viewport(&resources.space);
    let init = layer
        .next_sprite()
        .position(output.position())
        .scale(output.size())
        .color_mod(FadeColors::UNFADED.clear_color(color));
    renderer.create_sprite(white.sprite(), init)?;
    Ok(Some(layer.id))
}

/// One of the fight screen's layers, then those of the combos, of the announcements and of the
/// post-match screens' texts of its `layerno`, each over the one before. Follows Ikemen-GO: each
/// `layerno` draws the bars and the rest, then the combos, then the round's announcements.
fn fight_screen_layer(
    renderer: &mut Renderer,
    view_layers: &mut ViewLayers,
    priorities: &mut LayerPriorities,
) -> anyhow::Result<[DrawLayer; LAYERS_A_LAYERNO_HAS]> {
    Ok([
        DrawLayer::create(renderer, view_layers, priorities)?,
        DrawLayer::create(renderer, view_layers, priorities)?,
        DrawLayer::create(renderer, view_layers, priorities)?,
        DrawLayer::create(renderer, view_layers, priorities)?,
    ])
}

/// Which of the stage's layers show.
#[derive(Clone, Copy, PartialEq)]
struct ShownBackground {
    back: bool,
    front: bool,
    /// The stage's clear colour.
    fill: bool,
}

/// A fight.
///
/// Follows Ikemen-GO's order, back to front: the stage's clear colour and its back layer; what
/// lies on the floor, reflections then shadows; the fight screen's first layer, with its combos
/// and announcements; the sprites sorted by priority; the stage's front layer; the fight screen's
/// second layer, with its own; what goes on top; then the fight screen's last layer, with its own.
/// Each `layerno` has its combos, announcements and post-match texts over its fight screen layer.
/// `EnvColor` fills the screen under the sorted sprites or over them and the stage's front, under
/// the fight screen's second layer. The fade bars, the pause and the debug text go over
/// everything.
///
/// It keeps no history. Each frame it shows what the state says, so a state restored
/// by a rollback shows like any other. What moves with the camera is on layers of its own,
/// moved each frame. What doesn't is placed once. A shake moves the layers of the stage and of
/// what is on it, so it touches no item.
pub(crate) struct FightView {
    images: ScreenImages,
    view_layers: ViewLayers,
    back: BackgroundView,
    fight_screen: FightScreenView,
    layers: FightScreenLayers,
    sprites: FightSpritesView,
    front: BackgroundView,
    announcements: AnnouncementsView,
    environment: EnvironmentColorView,
    fade_bars: FadeBarsView,
    overdraw_fill: OverdrawFillView,
    scene: StageSceneView,
    pause: PauseView,
    debug: DebugView,
    /// `None` after hiding, so showing again sets the clear colour.
    applied_fade: Option<ScreenFade>,
    /// Whether `NoBarDisplay` hides the fight screen, as last applied. `None` after hiding.
    applied_bar_display: Option<bool>,
    /// Whether the stage's back and front layers show, as last applied.
    applied_background: Option<ShownBackground>,
    /// How far a shake moves the stage, in output pixels, as last applied.
    applied_shake: Vec2,
    /// What the camera can do to the stage's elements, decided once.
    camera_motion: CameraMotion,
    /// The layer of the stage's clear colour, when it draws one.
    stage_fill: Option<LayerId>,
    scene_overlay: SceneOverlay,
}

impl FightView {
    /// Makes the items of the fight, hidden, with `images`, where [`FightMaking`] has made what
    /// the stage and the fight screen show: what is missing is made now.
    ///
    /// [`FightMaking`]: crate::views::fight_making::FightMaking
    pub(crate) fn create(
        renderer: &mut Renderer,
        mut images: ScreenImages,
        priorities: &mut LayerPriorities,
        resources: &MotifResources,
        fight: &FightResources,
        sprites: FightSprites,
        budget: MemoryBudget,
    ) -> anyhow::Result<Self> {
        let mut view_layers = ViewLayers::new();
        let data = fight.data();
        let output = viewport(&resources.space);
        let camera_motion = camera_motion(fight);
        // The stage's still elements are placed once, where the camera starts.
        let start = Camera::new(&fight.stage.camera, data.stage_scale(), data.game_width);
        let start_camera = BackgroundCamera {
            position: fight.stage.background_camera(start.position(), data.game_width),
            parallax_height: fight
                .stage
                .parallax_camera_height(start.position(), start.view().scale, data.game_width),
        };
        let background = background_source(resources, fight, start_camera, camera_motion, BackgroundZoom::NONE);
        prepare_background(
            renderer,
            &mut images,
            background.definition,
            background.sprites,
            background.animations,
        )?;
        let source = element_source(resources, fight);
        let perspective = sprite_perspective(output);
        let stage_fill = create_stage_fill(renderer, &mut images, &mut view_layers, priorities, resources, fight)?;
        let back_start = view_layers.faded_count();
        let back = BackgroundView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            &background,
            BackgroundLayer::Back,
        )?;
        let mut stage_layers = view_layers.faded_since(back_start).to_vec();
        let overdraw_fill = OverdrawFillView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            output,
            fight.game_height,
        )?;
        let floor = create_floor(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            perspective,
            leaned_shadows(fight),
            &resources.config,
        )?;
        let [under_players, combos_under, announcements_under, scene_under] =
            fight_screen_layer(renderer, &mut view_layers, priorities)?;
        let mut environment_under = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let sorted = SpriteLayers::create_sorted(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            perspective,
            &resources.config,
        )?;
        let front_start = view_layers.faded_count();
        let front = BackgroundView::create(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            &background,
            BackgroundLayer::Front,
        )?;
        stage_layers.extend_from_slice(view_layers.faded_since(front_start));
        let mut environment_over = DrawLayer::create(renderer, &mut view_layers, priorities)?;
        let scene_overlay = SceneOverlay::create(renderer, &mut images, &mut view_layers, priorities, output)?;
        let [over_players, combos_over_players, announcements_over_players, scene_over_players] =
            fight_screen_layer(renderer, &mut view_layers, priorities)?;
        let on_top = SpriteLayers::create_on_top(
            renderer,
            &mut images,
            &mut view_layers,
            priorities,
            perspective,
            &resources.config,
        )?;
        let [over_stage, combos_over_stage, announcements_over_stage, scene_over_stage] =
            fight_screen_layer(renderer, &mut view_layers, priorities)?;
        let environment = EnvironmentColorView::create(
            renderer,
            &mut images,
            &mut environment_under,
            &mut environment_over,
            output,
        )?;
        let announcement_layers: [DrawLayer; FIGHT_SCREEN_LAYER_COUNT] = [
            announcements_under,
            announcements_over_players,
            announcements_over_stage,
        ];
        let mut layers = FightScreenLayers {
            under_players,
            over_players,
            over_stage,
            combos: [combos_under, combos_over_players, combos_over_stage],
        };
        // Follows Ikemen-GO: a darkening super pause darkens the stage and every part of the
        // fight screen, the announcements too; the players are darkened one by one.
        let mut darkened = stage_layers.clone();
        darkened.extend(
            [&layers.under_players, &layers.over_players, &layers.over_stage]
                .into_iter()
                .chain(&layers.combos)
                .chain(&announcement_layers)
                .map(|layer| layer.id),
        );
        view_layers.darken_with_the_rest(&darkened);
        view_layers.show_stage_effects(&stage_layers);
        let fight_screen = FightScreenView::create(renderer, &mut images, &mut layers, source, fight)?;
        let announcements = AnnouncementsView::create(
            renderer,
            &mut images,
            announcement_layers,
            source,
            &fight.fight_screen.round,
            std::array::from_fn(|side| fight.win_names(side)),
        )?;
        let fade_bars = FadeBarsView::create(renderer, &mut images, &mut view_layers, priorities, output)?;
        let scene = StageSceneView::new([scene_under, scene_over_players, scene_over_stage]);
        let pause = PauseView::create(renderer, &mut images, &mut view_layers, priorities, resources, source)?;
        let debug = DebugView::new(priorities.next());
        let shown: Vec<usize> = sprites
            .characters
            .iter()
            .flat_map(|character| character.characters.iter().copied())
            .collect();
        let prepared = to_prepare(fight, &shown, true);
        let cache = FightSpriteCache::new(
            renderer,
            sprites,
            fight.effects_sprites.clone(),
            prepared,
            budget.fight_sprites(),
        )?;
        Ok(Self {
            images,
            view_layers,
            back,
            fight_screen,
            layers,
            sprites: FightSpritesView::new(cache, floor, sorted, on_top, resources.config.layered_sprite_maximum),
            front,
            announcements,
            environment,
            fade_bars,
            overdraw_fill,
            scene,
            pause,
            debug,
            applied_fade: None,
            applied_bar_display: None,
            applied_background: None,
            applied_shake: Vec2::ZERO,
            camera_motion,
            stage_fill,
            scene_overlay,
        })
    }

    /// Prepares the next of the fight's first frames, then uploads. True until that is done.
    pub(crate) fn warm_up(&mut self, renderer: &mut Renderer) -> anyhow::Result<bool> {
        if self.sprites.characters.prepare(renderer)? {
            return Ok(true);
        }
        Ok(self.images.warm_up(renderer))
    }

    /// Makes the next of what the screen played on the stage after the match shows, `budget` of it.
    /// True while some was left to make: `state` can't show yet.
    pub(crate) fn make_scene(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        fight: &FightResources,
        state: &CombatScreenState,
        budget: PreparationBudget,
    ) -> anyhow::Result<bool> {
        match &state.scene {
            Some(scene) => self
                .scene
                .advance(renderer, &mut self.images, resources, fight, scene, budget),
            None => Ok(false),
        }
    }

    /// Whether `state` plays a screen on the stage that isn't made yet.
    pub(crate) fn scene_waits(&self, state: &CombatScreenState) -> bool {
        state.scene.is_some() && !self.scene.is_made()
    }

    /// What the fight holds: its sprite cache's, and its stage's and screen's images and fonts.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> FightHeldBytes {
        let cache = self.sprites.characters.held_bytes(renderer);
        FightHeldBytes {
            shown: cache.shown + self.images.held_bytes(renderer),
            ..cache
        }
    }

    /// Lets go of the stage's and the fight screen's images it doesn't draw while they take more
    /// than they may, once it has shown.
    pub(crate) fn fit_images(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.images.fit(renderer)
    }

    pub(crate) fn hide(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.applied_fade = None;
        self.applied_bar_display = None;
        self.applied_background = None;
        self.view_layers.set_visible(renderer, false)
    }

    /// Shows the fight, changing what differs from the last frame shown.
    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        resources: &MotifResources,
        fight: &FightResources,
        state: &CombatScreenState,
    ) -> anyhow::Result<()> {
        self.view_layers.set_visible(renderer, true)?;
        let fade = state.screen_fade();
        let fighting = &state.fight;
        if self.applied_fade != Some(fade) {
            self.applied_fade = Some(fade);
            self.view_layers.set_fade(renderer, fade)?;
            // A stage's own clear colour is a fill of its own (`create_stage_fill`).
            clear_to_black(renderer);
        }
        let data = fight.data();
        let view = fighting.camera_view(&data);
        let zoom = match self.camera_motion.zooms {
            true => fight.stage.background_zoom(&view, data.game_width),
            false => BackgroundZoom::NONE,
        };
        let camera = BackgroundCamera {
            position: fighting.background_camera(&data),
            parallax_height: fighting.parallax_camera_height(&data),
        };
        let background = background_source(resources, fight, camera, self.camera_motion, zoom);
        // The shake first: an element tiled a set number of times chooses its copies from what
        // shows once the stage is moved.
        let shake = Vec2::new(0.0, -fighting.shake.offset as f32);
        self.shake(renderer, shake)?;
        self.back
            .update(renderer, &mut self.images, &background, &fighting.background)?;
        let source = element_source(resources, fight);
        // A root player's face shows in the palette its remaps draw it in: what that needs is
        // made here, before the fight screen shows it.
        for player in fighting.players.roots().iter().filter(|player| player.in_use) {
            self.sprites
                .characters
                .follow_face_remaps(renderer, player.character, &player.palette_remaps)?;
        }
        self.fight_screen.make_portraits_once(
            renderer,
            &mut self.layers,
            &self.sprites.characters,
            fight,
            resources.space,
        )?;
        let arrived = self.fight_screen.follow_arrivals(
            renderer,
            &mut self.images,
            &mut self.layers,
            source,
            &self.sprites.characters,
            fight,
        )?;
        for side in 0..SIDE_COUNT {
            let leader = fight.teams.leader_of(side);
            let renamed = fight.teams.characters_of(leader).any(|character| arrived[character]);
            if renamed {
                self.announcements.rename_wins(
                    renderer,
                    &mut self.images,
                    source,
                    &fight.fight_screen.round,
                    side,
                    &fight.win_names(side),
                )?;
            }
        }
        // `NoBarDisplay` hides the bars and the rest, not the announcements.
        let in_scene = state.scene.is_some();
        let bar_display = fighting.shows_fight_screen() && state.shows_bars() && !in_scene;
        self.fight_screen.update(
            renderer,
            &mut self.images,
            &mut self.layers,
            source,
            &fight.fight_screen,
            fighting,
            &self.sprites.characters,
            &fight.characters,
            bar_display,
        )?;
        self.sprites.update(renderer, fight, &data, fighting)?;
        self.front
            .update(renderer, &mut self.images, &background, &fighting.background)?;
        self.announcements.update(
            renderer,
            &mut self.images,
            source,
            &fight.fight_screen.round,
            &fighting.announcements,
            std::array::from_fn(|side| fighting.score.teams[side].fighting_member()),
        )?;
        // Follows Ikemen-GO: `EnvColor` hides the stage whole, and with the background turned off
        // the screen is cleared to black, whatever colour the stage clears to.
        let environment_on = fighting.colors.environment.is_on();
        let background_shown = ShownBackground {
            back: fighting.shows_background() && !environment_on,
            front: fighting.shows_foreground() && !environment_on,
            fill: fighting.shows_background(),
        };
        if self.applied_background != Some(background_shown) {
            self.applied_background = Some(background_shown);
            self.back.set_shown(renderer, background_shown.back)?;
            self.front.set_shown(renderer, background_shown.front)?;
            if let Some(fill) = self.stage_fill {
                renderer.set_layer_visible(fill, background_shown.fill)?;
            }
        }
        self.fade_bars.update(renderer, fighting.round.bars_closed())?;
        let game_size = Size::new(data.game_width, data.game_height);
        self.overdraw_fill
            .update(renderer, fight.stage.overdraw_fill(game_size, fighting.shake.offset))?;
        self.view_layers
            .set_darkening(renderer, darkening(fighting.pauses.darkened_by().is_some()))?;
        self.scene_overlay.update(renderer, in_scene)?;
        self.view_layers.set_effects(
            renderer,
            LayerEffects {
                all: LayerEffect::new(fighting.colors.all_colors()),
                stage: LayerEffect::new(fighting.colors.stage_colors()),
            },
        )?;
        self.environment.update(renderer, fighting.colors.environment)?;
        if self.applied_bar_display != Some(bar_display) {
            self.applied_bar_display = Some(bar_display);
            for layer in [
                &self.layers.under_players,
                &self.layers.over_players,
                &self.layers.over_stage,
            ] {
                renderer.set_layer_visible(layer.id, bar_display)?;
            }
            for layer in &self.layers.combos {
                renderer.set_layer_visible(layer.id, !in_scene)?;
            }
        }
        self.pause.update(renderer, &mut self.images, source, state)?;
        self.debug.update(
            renderer,
            &mut self.images,
            &mut self.view_layers,
            resources.space,
            fight,
            state,
        )?;
        self.scene
            .update(renderer, &mut self.images, resources, fight, state.scene.as_ref())
    }

    /// Moves the stage and what is on it by `shift`, in output pixels; the fight screen and
    /// what is on the screen stay.
    fn shake(&mut self, renderer: &mut Renderer, shift: Vec2) -> anyhow::Result<()> {
        if self.applied_shake == shift {
            return Ok(());
        }
        self.applied_shake = shift;
        self.back.shift(renderer, shift)?;
        self.front.shift(renderer, shift)?;
        let sprites = &self.sprites;
        for layer in [
            sprites.floor.layer,
            sprites.sorted.stage.layer,
            sprites.on_top.stage.layer,
        ] {
            renderer.set_layer_transform(layer, Transform2D::translation(shift))?;
        }
        Ok(())
    }

    /// Frees its images and items.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.view_layers.destroy(renderer)?;
        self.sprites.characters.destroy(renderer)?;
        self.images.destroy(renderer)
    }

    /// Survival's next member of the computer's team has arrived and shows from now on, with its
    /// portraits and names; its first frames are prepared while the fight goes on.
    pub(crate) fn characters_arrived(
        &mut self,
        renderer: &mut Renderer,
        fight: &FightResources,
        sprites: Vec<retro_mugen_game::CharacterSprites>,
    ) -> anyhow::Result<()> {
        let shown: Vec<usize> = sprites
            .iter()
            .flat_map(|character| character.characters.iter().copied())
            .collect();
        let prepared = to_prepare(fight, &shown, false);
        self.sprites.characters.arrive(renderer, sprites, prepared)
    }
}

/// What to prepare of a fight's sprites: first what it waits for, the first frame of each action
/// of the characters `shown` and, with `effects`, of each of the fight's own effects it can show;
/// then, while it goes on, their other frames. Each takes turns with the others, so that each has
/// as much ready as the others when not all fit. Survival counts every effect, as members its
/// fight hasn't read yet may show any.
fn to_prepare(fight: &FightResources, shown: &[usize], effects: bool) -> ToPrepare {
    let mut actions: Vec<(SpriteOwner, Vec<&Animation>)> = shown
        .iter()
        .map(|&character| {
            let animations = &fight.characters[character].animations;
            (SpriteOwner::Character(character), animations.iter().collect())
        })
        .collect();
    if let (true, Some(_)) = (effects, &fight.effects_sprites) {
        let data = fight.data();
        let survival = fight.seated.iter().any(Option::is_some);
        let can_show = |number| survival || data.can_show_effect(number);
        let effects = fight
            .fight_screen
            .effects
            .iter()
            .filter(|action| can_show(action.number));
        actions.push((SpriteOwner::Effects, effects.collect()));
    }
    let mut waited_for = Vec::with_capacity(actions.len());
    let mut later = Vec::with_capacity(actions.len());
    for (owner, actions) in &actions {
        let first: Vec<SpriteId> = actions.iter().filter_map(|action| first_frame(action)).collect();
        let mut seen: HashSet<SpriteId> = first.iter().copied().collect();
        let others: Vec<SpriteId> = actions
            .iter()
            .flat_map(|action| action.sprites())
            .filter(|&sprite| seen.insert(sprite))
            .collect();
        waited_for.push((*owner, first));
        later.push((*owner, others));
    }
    ToPrepare {
        waited_for: in_turns(&waited_for),
        later: in_turns(&later),
    }
}

/// The sprites of each owner's list, one of each in turn.
fn in_turns(lists: &[(SpriteOwner, Vec<SpriteId>)]) -> Vec<(SpriteOwner, SpriteId)> {
    let longest = lists.iter().map(|(_, list)| list.len()).max().unwrap_or(0);
    (0..longest)
        .flat_map(|at| {
            lists
                .iter()
                .filter_map(move |(owner, list)| list.get(at).map(|&sprite| (*owner, sprite)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::images::MAXIMUM_CHANNEL_VALUE;

    /// The 8-bit level a channel `under` the post-match overlay is stored at once the overlay is
    /// drawn over it with the engine's default blending, `S·a + D·(1 - a)`, rounded to the nearest
    /// level.
    fn stored_under_overlay(under: u8) -> u8 {
        let under = f32::from(under) / MAXIMUM_CHANNEL_VALUE;
        let alpha = SCENE_OVERLAY_COLOR.a;
        let blended = SCENE_OVERLAY_COLOR.r * alpha + under * (1.0 - alpha);
        (blended * MAXIMUM_CHANNEL_VALUE).round() as u8
    }

    /// The camera of a stage with `[Camera]` `keys`, read for a fight whose `mugen.cfg` forces
    /// `forced` as its zoomout.
    fn stage_camera(keys: &str, forced: Option<f32>) -> StageCamera {
        let text = mugen_text::TextFile::parse(&format!("[Camera]\n{keys}"));
        let mut camera = StageCamera::from_section(text.section("Camera").unwrap(), 240, 0);
        camera.force_zoom_out(forced);
        camera
    }

    #[test]
    fn a_forced_zoomout_prepares_the_stage_to_zoom() {
        assert!(!camera_motion_of(&stage_camera("", None), false).zooms);
        assert!(
            camera_motion_of(&stage_camera("", Some(0.75)), false).zooms,
            "ForceStageZoomout makes it zoom"
        );
        assert!(camera_motion_of(&stage_camera("zoomout = .8\n", None), false).zooms);
        let zooming = camera_motion_of(&stage_camera("", None), true);
        assert!(zooming.zooms && zooming.moves, "a character's Zoom");
    }

    #[test]
    fn the_post_match_overlay_keeps_white_under_it_at_128() {
        assert_eq!(stored_under_overlay(u8::MAX), 128);
        assert_eq!(stored_under_overlay(0), 0, "black stays black");
    }
}
