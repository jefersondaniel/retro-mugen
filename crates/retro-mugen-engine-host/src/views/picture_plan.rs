//! [`PicturePlan`]: the sprites a screen can show, listed once ahead, and [`PlanProgress`], which
//! makes them into the screen's images a [`PreparationBudget`] at a time, so that no frame makes a
//! whole screen.

use std::collections::HashSet;
use std::sync::Arc;

use engine::Renderer;
use mugen_animations::{Animation, AnimationFile};
use mugen_backgrounds::BackgroundDefinition;
use mugen_sprites::{SpriteFile, SpriteId};

use crate::images::{BoundSpriteFile, ScreenImages, SpriteUse};
use crate::views::background_view::{animation_pictures, background_pictures};

/// How much of a screen's images one frame makes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PreparationBudget {
    /// How many of its sprites a frame looks at.
    pictures: usize,
    /// How many pixels the sprites it makes may have: copying them takes time too. A larger
    /// sprite still takes a frame.
    pixels: u64,
}

impl PreparationBudget {
    /// Everything at once: for a scene that must be ready before its storyboard starts, made
    /// while nothing animates.
    pub(crate) const WHOLE: Self = Self {
        pictures: usize::MAX,
        pixels: u64::MAX,
    };

    /// While the game waits for a screen, the last frame staying on screen: what a fight
    /// prepares in a frame while it waits (`fight_sprite_cache.rs`), which took a low-end CPU
    /// 8.6 ms a frame on average.
    pub(crate) const WHILE_WAITING: Self = Self {
        pictures: 48,
        pixels: 256 * 1024,
    };

    /// How many pixels a frame makes.
    pub(crate) fn pixels(&self) -> u64 {
        self.pixels
    }

    /// One picture a frame: for tests that look at a screen half made.
    #[cfg(test)]
    pub(crate) const ONE_PICTURE: Self = Self {
        pictures: 1,
        pixels: u64::MAX,
    };

    /// While a screen plays that draws little else, a storyboard or a menu: half of what a frame
    /// makes while waiting, about 4 ms of a low-end CPU's 16.7 ms frame by the same measurement
    /// (scaled, not measured).
    pub(crate) const WHILE_PLAYING: Self = Self {
        pictures: 24,
        pixels: 128 * 1024,
    };
}

/// One image a screen can show: which of the plan's files, which sprite, and how it is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct PlannedPicture {
    file: usize,
    sprite: SpriteId,
    drawn: SpriteUse,
}

/// Every image a screen can show, each once, from the files it draws from.
#[derive(Default)]
pub(crate) struct PicturePlan {
    files: Vec<Arc<SpriteFile>>,
    pictures: Vec<PlannedPicture>,
    listed: HashSet<PlannedPicture>,
}

impl PicturePlan {
    /// Lists `sprite` of `file`, drawn as `drawn` says, unless it is listed already.
    pub(crate) fn list(&mut self, file: &Arc<SpriteFile>, sprite: SpriteId, drawn: impl Into<SpriteUse>) {
        let file = match self.files.iter().position(|known| Arc::ptr_eq(known, file)) {
            Some(index) => index,
            None => {
                self.files.push(Arc::clone(file));
                self.files.len() - 1
            }
        };
        let picture = PlannedPicture {
            file,
            sprite,
            drawn: drawn.into(),
        };
        if self.listed.insert(picture) {
            self.pictures.push(picture);
        }
    }

    /// Lists every sprite a background can show, from `sprites`.
    pub(crate) fn list_background(
        &mut self,
        definition: &BackgroundDefinition,
        sprites: &Arc<SpriteFile>,
        animations: &AnimationFile,
    ) -> anyhow::Result<()> {
        background_pictures(definition, animations, |sprite, drawn| {
            self.list(sprites, sprite, drawn);
            Ok(())
        })
    }

    /// Lists every frame of `animation`, from `sprites`.
    pub(crate) fn list_animation(&mut self, animation: &Animation, sprites: &Arc<SpriteFile>) -> anyhow::Result<()> {
        animation_pictures(animation, &mut |sprite, drawn| {
            self.list(sprites, sprite, drawn);
            Ok(())
        })
    }

    /// How many images it lists.
    pub(crate) fn len(&self) -> usize {
        self.pictures.len()
    }
}

/// How far a [`PicturePlan`] has been made into one screen's images.
pub(crate) struct PlanProgress {
    /// The plan's files, bound in the screen's images in the plan's order.
    files: Vec<BoundSpriteFile>,
    made: usize,
    /// Whether it stopped because the screen's images had no room for more: what is left is made
    /// as it shows.
    out_of_room: bool,
}

impl PlanProgress {
    /// Nothing of `plan` made yet into `images`.
    pub(crate) fn new(images: &mut ScreenImages, plan: &PicturePlan) -> Self {
        Self {
            files: plan.files.iter().map(|file| images.bind(file)).collect(),
            made: 0,
            out_of_room: false,
        }
    }

    /// Makes the next of the plan's images into `images` that `budget` allows. Whether nothing is
    /// left to make ahead: all are made, or `images` has no room for more.
    pub(crate) fn make(
        &mut self,
        renderer: &mut Renderer,
        images: &mut ScreenImages,
        plan: &PicturePlan,
        budget: PreparationBudget,
    ) -> anyhow::Result<bool> {
        let mut looked = 0;
        let mut pixels = 0;
        while !self.is_finished(plan) && looked < budget.pictures && pixels < budget.pixels {
            if !images.has_room(renderer) {
                self.out_of_room = true;
                break;
            }
            let picture = plan.pictures[self.made];
            self.made += 1;
            looked += 1;
            if let Some(texture) =
                images.bound_sprite(renderer, self.files[picture.file], picture.sprite, picture.drawn)?
            {
                pixels += (texture.size.x * texture.size.y) as u64;
            }
        }
        Ok(self.is_finished(plan))
    }

    /// Whether every image of `plan` is made, or as many as there was room for.
    pub(crate) fn is_finished(&self, plan: &PicturePlan) -> bool {
        self.out_of_room || self.made == plan.pictures.len()
    }

    /// Whether it stopped for lack of room.
    pub(crate) fn is_out_of_room(&self) -> bool {
        self.out_of_room
    }

    /// How many images of its plan are made.
    pub(crate) fn made(&self) -> usize {
        self.made
    }
}

#[cfg(test)]
mod tests {
    use engine::prelude::MaskPolicy;

    use super::*;
    use crate::images::SharedFonts;
    use crate::views::tests::sprite_file_bytes_of_sizes;

    #[test]
    fn a_plan_lists_each_picture_once_and_is_made_a_share_at_a_time() {
        let mut renderer = engine::host::RuntimeBuilder::new()
            .unwrap()
            .take_renderer(engine::RendererConfig::default())
            .unwrap();
        let sizes: Vec<_> = (0..10).map(|image| (SpriteId::new(0, image), 8, 8)).collect();
        let file = Arc::new(SpriteFile::parse(sprite_file_bytes_of_sizes(&sizes).into()).unwrap());
        let mut plan = PicturePlan::default();
        for &(sprite, ..) in sizes.iter().chain(&sizes) {
            plan.list(&file, sprite, MaskPolicy::Index0Transparent);
        }
        assert_eq!(plan.len(), sizes.len(), "each listed once");
        let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default()).unwrap();
        let mut progress = PlanProgress::new(&mut images, &plan);
        let four = PreparationBudget {
            pictures: 4,
            pixels: u64::MAX,
        };
        assert!(!progress.make(&mut renderer, &mut images, &plan, four).unwrap());
        assert_eq!(progress.made(), 4);
        assert!(!progress.make(&mut renderer, &mut images, &plan, four).unwrap());
        assert!(progress.make(&mut renderer, &mut images, &plan, four).unwrap());
        assert!(progress.is_finished(&plan));
        images.destroy(&mut renderer).unwrap();
    }
}
