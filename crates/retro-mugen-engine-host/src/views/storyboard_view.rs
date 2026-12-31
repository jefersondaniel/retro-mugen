//! [`StoryboardView`]: a storyboard, one scene at a time: the logo, or one played between
//! screens. It holds the images of the scene it shows and of the next, which it makes while the
//! scene before plays.

use engine::Renderer;
use mugen_geometry::{CoordinateSpace, Rectangle};
use mugen_screens::{SceneDefinition, ScreenFade, StoryboardState};
use mugen_sprites::Color;
use retro_mugen_game::{MemoryBudget, MotifResources, Storyboard};

use crate::images::ScreenImages;
use crate::images::SharedFonts;
use crate::views::background_view::viewport;
use crate::views::layer_priorities::LayerPriorities;
use crate::views::scene_images::{PreparationBudget, SceneImages, ScenePlan};
use crate::views::scene_view::{SceneContext, SceneView};
use crate::views::screen_clear::ScreenClear;

/// The current scene and which one it is.
struct ShownScene {
    index: usize,
    view: SceneView,
}

/// What a storyboard holds, by what bounds it.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct StoryboardHeldBytes {
    /// The scene showing and the texts' fonts, held whole while it shows.
    pub(crate) shown: u64,
    /// The next scene's images, made ahead only while both scenes' take less than the
    /// storyboard's share.
    pub(crate) ahead: u64,
}

pub(crate) struct StoryboardView {
    /// What each scene can show, listed when the view is made.
    plans: Vec<ScenePlan>,
    /// What is told of fonts in this run, for each scene's images.
    shared_fonts: SharedFonts,
    /// The images of the scene showing, or of the first before it starts. A scene's images go
    /// once the scene after it has started, so at most two scenes' images are held.
    current: Option<SceneImages>,
    /// The images of the scene after it, made a share at a time while it plays.
    next: Option<SceneImages>,
    /// Whether a scene has shown: the game waits for the first scene's images only.
    started: bool,
    /// The fonts and letters of the texts of every scene.
    texts: ScreenImages,
    /// Its [`storyboard_scenes`](MemoryBudget::storyboard_scenes) are what the scenes' images may
    /// take while the next is made ahead: making it stops there, and what is left is made as the
    /// scene shows. Its [`showing_screen`](MemoryBudget::showing_screen) is what one scene's may.
    budget: MemoryBudget,
    space: CoordinateSpace,
    /// The storyboard is fitted inside the motif's output, and its
    /// background shows across all of it.
    viewport: Rectangle,
    scene: Option<ShownScene>,
    /// `None` after hiding or changing scene.
    applied_fade: Option<ScreenFade>,
    /// What each frame starts from: its scene's clear colour, or black.
    screen_clear: ScreenClear,
}

impl StoryboardView {
    /// Makes the images of the first scene, all there is room for, which its warm-up uploads before
    /// the storyboard starts. The next scene's are made while that warm-up lasts and while the scene plays;
    /// a scene's items are made when it starts.
    pub(crate) fn create(
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        resources: &MotifResources,
        storyboard: &Storyboard,
        budget: MemoryBudget,
    ) -> anyhow::Result<Self> {
        Self::within(renderer, shared_fonts, resources.space, storyboard, budget)
    }

    /// As [`create`](Self::create), in a motif's `space`.
    pub(crate) fn within(
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        space: CoordinateSpace,
        storyboard: &Storyboard,
        budget: MemoryBudget,
    ) -> anyhow::Result<Self> {
        let definition = &storyboard.definition;
        let plans = definition
            .scenes
            .iter()
            .map(|scene| ScenePlan::of(storyboard, scene))
            .collect::<anyhow::Result<Vec<_>>>()?;
        let mut texts = ScreenImages::new(renderer, shared_fonts)?;
        // Texts are written as they show, as they always were, once the warm-up has finished.
        texts.end_warm_up();
        let mut view = Self {
            plans,
            shared_fonts: shared_fonts.clone(),
            current: None,
            next: None,
            started: false,
            texts,
            budget,
            space: space.fit_inside(definition.local_size),
            viewport: viewport(&space),
            scene: None,
            applied_fade: None,
            screen_clear: ScreenClear::new(),
        };
        let first = definition.start_scene;
        if let Some(mut images) = view.scene_images(renderer, first)? {
            images.make(renderer, &view.plans[first], PreparationBudget::WHOLE)?;
            view.current = Some(images);
            view.next = view.scene_images(renderer, first + 1)?;
        }
        Ok(view)
    }

    /// New images for scene `index`, none made; `None` past the last scene.
    fn scene_images(&self, renderer: &mut Renderer, index: usize) -> anyhow::Result<Option<SceneImages>> {
        match self.plans.get(index) {
            Some(plan) => {
                let allowance = self.budget.showing_screen();
                let images = SceneImages::new(renderer, &self.shared_fonts, index, plan, allowance)?;
                Ok(Some(images))
            }
            None => Ok(None),
        }
    }

    /// Uploads the first scene's images before the storyboard starts, and makes what a frame
    /// can of the next meanwhile. True while the game is to wait; never once a scene has shown.
    pub(crate) fn warm_up(&mut self, renderer: &mut Renderer) -> anyhow::Result<bool> {
        let Some(current) = &mut self.current else {
            return Ok(false);
        };
        if self.started || !current.prepare(renderer, &self.plans[current.index()], PreparationBudget::WHOLE)? {
            return Ok(false);
        }
        if self.has_room(renderer) {
            if let Some(next) = &mut self.next {
                next.make(renderer, &self.plans[next.index()], PreparationBudget::WHILE_WAITING)?;
            }
        }
        Ok(true)
    }

    pub(crate) fn hide(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.applied_fade = None;
        self.screen_clear.leave();
        if let Some(scene) = &mut self.scene {
            scene.view.set_visible(renderer, false)?;
        }
        Ok(())
    }

    /// Shows the current scene, changing what differs from the last frame
    /// shown.
    pub(crate) fn show(
        &mut self,
        renderer: &mut Renderer,
        priorities: &mut LayerPriorities,
        storyboard: &Storyboard,
        state: &StoryboardState,
    ) -> anyhow::Result<()> {
        let definition = &storyboard.definition;
        let context = SceneContext {
            storyboard,
            space: self.space,
            viewport: self.viewport,
        };
        let started = state.started_scene();
        if self.scene.as_ref().map(|scene| scene.index) != started {
            if let Some(scene) = self.scene.take() {
                scene.view.destroy(renderer)?;
            }
            self.applied_fade = None;
            if let Some(index) = started {
                self.start_scene_images(renderer, index)?;
                if let (Some(scene), Some(images)) = (definition.scenes.get(index), &mut self.current) {
                    let view = SceneView::create(renderer, images.images(), priorities, &context, scene)?;
                    self.scene = Some(ShownScene { index, view });
                    self.started = true;
                }
            }
        }
        self.prepare_while_playing(renderer)?;
        let scene_definition = state.current_scene(definition);
        let fade = state.fade();
        if self.applied_fade != Some(fade) {
            self.applied_fade = Some(fade);
            if let Some(scene) = &mut self.scene {
                scene.view.set_fade(renderer, fade)?;
            }
        }
        self.screen_clear.show(renderer, scene_clear(scene_definition), fade);
        if let (Some(scene), Some(scene_definition), Some(images)) =
            (&mut self.scene, scene_definition, &mut self.current)
        {
            scene.view.set_visible(renderer, true)?;
            scene.view.update(
                renderer,
                images.images(),
                &mut self.texts,
                &context,
                scene_definition,
                state,
            )?;
            images.images().fit(renderer)?;
        }
        Ok(())
    }

    /// Makes what a frame can of the images still to make: the scene showing's, when it started
    /// before they were all made, then the next's, while there is room for it.
    fn prepare_while_playing(&mut self, renderer: &mut Renderer) -> anyhow::Result<()> {
        if !self.started {
            return Ok(());
        }
        if let Some(current) = &mut self.current {
            if !current.is_ready() {
                current.prepare(renderer, &self.plans[current.index()], PreparationBudget::WHILE_PLAYING)?;
                return Ok(());
            }
        }
        let room = self.next.as_ref().is_some_and(SceneImages::is_made) || self.has_room(renderer);
        if let (Some(next), true) = (&mut self.next, room) {
            next.prepare(renderer, &self.plans[next.index()], PreparationBudget::WHILE_PLAYING)?;
        }
        Ok(())
    }

    /// Makes scene `index`'s images the current ones: the next's, or new ones for a scene other
    /// than the next, as a restored state may start. The scene before's go, and the scene
    /// after's start to be made. What isn't made yet is made as the scene shows it, and the
    /// rest a share a frame.
    fn start_scene_images(&mut self, renderer: &mut Renderer, index: usize) -> anyhow::Result<()> {
        if self.current.as_ref().map(SceneImages::index) == Some(index) {
            return Ok(());
        }
        if let Some(before) = self.current.take() {
            before.destroy(renderer)?;
        }
        self.current = match self.next.take() {
            Some(next) if next.index() == index => Some(next),
            other => {
                if let Some(other) = other {
                    other.destroy(renderer)?;
                }
                self.scene_images(renderer, index)?
            }
        };
        if let Some(current) = self.current.as_ref().filter(|current| !current.is_made()) {
            engine::log::info!(
                "storyboard scene {index} starts with {} of its {} images still to make: they are made as they show",
                current.left_to_make(),
                current.picture_count()
            );
        }
        self.next = self.scene_images(renderer, index + 1)?;
        Ok(())
    }

    /// What the images of the scenes held now take, in their atlases.
    pub(crate) fn scene_atlas_bytes(&self, renderer: &Renderer) -> u64 {
        [&self.current, &self.next]
            .into_iter()
            .flatten()
            .map(|images| images.atlas_bytes(renderer))
            .sum()
    }

    /// Whether the scenes' images leave room to make more of the next ahead.
    fn has_room(&self, renderer: &Renderer) -> bool {
        self.scene_atlas_bytes(renderer) < self.budget.storyboard_scenes()
    }

    /// What the engine holds for the storyboard: its scenes' images and its texts' fonts.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> StoryboardHeldBytes {
        StoryboardHeldBytes {
            shown: self.current.as_ref().map_or(0, |current| current.atlas_bytes(renderer))
                + self.texts.held_bytes(renderer),
            ahead: self.next.as_ref().map_or(0, |next| next.atlas_bytes(renderer)),
        }
    }

    /// The scene whose items show.
    #[cfg(test)]
    pub(crate) fn shown_scene(&self) -> Option<usize> {
        self.scene.as_ref().map(|scene| scene.index)
    }

    /// Whether every image of the scene showing is made.
    #[cfg(test)]
    pub(crate) fn current_is_made(&self) -> bool {
        self.current.as_ref().is_some_and(SceneImages::is_made)
    }

    /// Which scenes' images are held now: the current's, then the next's.
    #[cfg(test)]
    pub(crate) fn held_scenes(&self) -> (Option<usize>, Option<usize>) {
        (
            self.current.as_ref().map(SceneImages::index),
            self.next.as_ref().map(SceneImages::index),
        )
    }

    /// Frees the images and items of the whole storyboard.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        if let Some(scene) = self.scene {
            scene.view.destroy(renderer)?;
        }
        for images in [self.current, self.next].into_iter().flatten() {
            images.destroy(renderer)?;
        }
        self.texts.destroy(renderer)
    }
}

/// What a storyboard with no scene showing clears to: black, the colour every screen starts
/// from. Our own rule: nothing is drawn then, and the frame before must not show through.
const NO_SCENE_CLEAR: Color = Color::new(0, 0, 0);

/// The colour a frame of the storyboard is cleared to, `None` for black, as every frame is
/// cleared. A scene clears to its own `clearcolor` alone: its background's `bgclearcolor` doesn't
/// clear a storyboard. Follows Ikemen-GO; the documentation says a `clearcolor` of -1 leaves the
/// screen uncleared.
pub(crate) fn scene_clear(scene: Option<&SceneDefinition>) -> Option<Color> {
    match scene {
        Some(scene) => scene.clear_color,
        None => Some(NO_SCENE_CLEAR),
    }
}
