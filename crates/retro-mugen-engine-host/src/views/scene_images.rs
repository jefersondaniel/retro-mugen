//! [`SceneImages`]: the images of one storyboard scene, in an atlas of their own, made a share
//! at a time while the scene before plays, and freed whole once the scene after has started.

use engine::Renderer;
use mugen_screens::SceneDefinition;
use retro_mugen_game::Storyboard;

use crate::images::{ScreenImages, SharedFonts};
pub(crate) use crate::views::picture_plan::PreparationBudget;
use crate::views::picture_plan::{PicturePlan, PlanProgress};

/// Every image one scene can show, listed once when the storyboard's view is made: its
/// background's sprites and every frame of its animations, and every frame of its layers'
/// animations, each once.
pub(crate) struct ScenePlan {
    pictures: PicturePlan,
}

impl ScenePlan {
    pub(crate) fn of(storyboard: &Storyboard, scene: &SceneDefinition) -> anyhow::Result<Self> {
        let definition = &storyboard.definition;
        let mut pictures = PicturePlan::default();
        if let Some(background) = &scene.background {
            pictures.list_background(
                background,
                storyboard.background_sprites_of(scene),
                &definition.animations,
            )?;
        }
        for layer in &scene.layers {
            if let Some(animation) = layer.animation().and_then(|action| definition.animations.get(action)) {
                pictures.list_animation(animation, &storyboard.sprites)?;
            }
        }
        Ok(Self { pictures })
    }
}

/// The images of one scene, made as a [`PreparationBudget`] allows, then uploaded.
pub(crate) struct SceneImages {
    /// Which scene of the storyboard.
    index: usize,
    images: ScreenImages,
    progress: PlanProgress,
    /// How many images its plan has.
    pictures: usize,
    /// Whether, once every picture was made, the renderer has caught up with them.
    uploaded: bool,
}

impl SceneImages {
    /// The images of scene `index`, none made yet, which may take `allowance` bytes beyond what
    /// the scene draws.
    pub(crate) fn new(
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        index: usize,
        plan: &ScenePlan,
        allowance: u64,
    ) -> anyhow::Result<Self> {
        let mut images = ScreenImages::new(renderer, shared_fonts)?.with_allowance(allowance);
        let progress = PlanProgress::new(&mut images, &plan.pictures);
        Ok(Self {
            index,
            images,
            progress,
            pictures: plan.pictures.len(),
            uploaded: false,
        })
    }

    pub(crate) fn index(&self) -> usize {
        self.index
    }

    /// Whether every image of the scene is made and the renderer has caught up with them: the
    /// scene can start without making or uploading anything first.
    pub(crate) fn is_ready(&self) -> bool {
        self.uploaded
    }

    /// Whether every image of the scene is made, or as many as there was room for, uploaded or not.
    pub(crate) fn is_made(&self) -> bool {
        self.left_to_make() == 0 || self.progress.is_out_of_room()
    }

    /// How many images the scene can show, and how many of them are still to make.
    pub(crate) fn picture_count(&self) -> usize {
        self.pictures
    }

    pub(crate) fn left_to_make(&self) -> usize {
        self.pictures - self.progress.made()
    }

    /// What the scene's items draw from.
    pub(crate) fn images(&mut self) -> &mut ScreenImages {
        &mut self.images
    }

    /// Makes the next of the scene's images that `budget` allows. Whether nothing is left to make
    /// ahead.
    pub(crate) fn make(
        &mut self,
        renderer: &mut Renderer,
        plan: &ScenePlan,
        budget: PreparationBudget,
    ) -> anyhow::Result<bool> {
        self.progress.make(renderer, &mut self.images, &plan.pictures, budget)
    }

    /// Makes what `budget` allows, then, once everything is made, asks this frame's render to
    /// upload it. True until the renderer has caught up with all of it.
    pub(crate) fn prepare(
        &mut self,
        renderer: &mut Renderer,
        plan: &ScenePlan,
        budget: PreparationBudget,
    ) -> anyhow::Result<bool> {
        if self.uploaded {
            return Ok(false);
        }
        if !self.make(renderer, plan, budget)? {
            return Ok(true);
        }
        if self.images.warm_up(renderer) {
            return Ok(true);
        }
        // A scene with nothing to upload never started a warm-up: what it makes from now on
        // shows as it arrives, as once one has finished.
        self.images.end_warm_up();
        self.uploaded = true;
        Ok(false)
    }

    /// What the scene's atlas takes.
    pub(crate) fn atlas_bytes(&self, renderer: &Renderer) -> u64 {
        self.images.atlas_bytes(renderer)
    }

    /// Frees the scene's images, with the items showing them.
    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.images.destroy(renderer)
    }
}
