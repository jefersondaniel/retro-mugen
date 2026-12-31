//! [`FightMaking`]: the images a fight's stage and fight screen show, made a share a frame while
//! the screen before the fight shows, so that no frame makes them all.

use std::collections::VecDeque;
use std::sync::Arc;

use engine::Renderer;
use mugen_animations::{AnimationFile, Flip};
use mugen_elements::{ElementDefinition, ElementPicture};
use mugen_fight::{FightScreenLayout, SIDE_COUNT};
use mugen_fonts::Font;
use mugen_sprites::SpriteFile;
use retro_mugen_game::{FightResources, FightSprites, MemoryBudget, MotifResources};

use crate::images::{ScreenImages, SharedFonts};
use crate::views::background::copy_plan::ANIMATION_MASK;
use crate::views::fight_screen_view::drawn_layer;
use crate::views::picture_plan::{PicturePlan, PlanProgress, PreparationBudget};
use crate::views::text::{font_named, MotifFonts};
use crate::views::turned_letters::LetterTurn;

/// A font a text of the fight screen is written with: which way it faces and its colour bank.
struct WantedFont {
    font: Arc<Font>,
    flip: Flip,
    bank: i32,
}

/// A fight's images being made. Its view, made with them once they are, makes nothing large.
pub(crate) struct FightMaking {
    images: ScreenImages,
    plan: PicturePlan,
    progress: PlanProgress,
    fonts: VecDeque<WantedFont>,
    sprites: FightSprites,
}

impl FightMaking {
    /// Lists what `fight` shows, with nothing made yet. `sprites` are its characters', which its
    /// view makes.
    pub(crate) fn new(
        renderer: &mut Renderer,
        shared_fonts: &SharedFonts,
        resources: &MotifResources,
        fight: &FightResources,
        sprites: FightSprites,
        budget: MemoryBudget,
    ) -> anyhow::Result<Self> {
        let mut images = ScreenImages::new(renderer, shared_fonts)?.with_allowance(budget.showing_screen());
        let mut shown = Shown::default();
        shown
            .plan
            .list_background(&fight.stage.background, &fight.stage_sprites, &fight.stage.animations)?;
        let of_the_fight_screen = DrawnFrom {
            sprites: &fight.fight_sprites,
            animations: &fight.fight_screen.animations,
            fonts: &fight.fonts,
        };
        let layouts: [FightScreenLayout; SIDE_COUNT] = FightScreenLayout::of_each_side(&fight.teams);
        for element in fight.fight_screen.elements_of(&layouts) {
            shown.list(element, of_the_fight_screen)?;
        }
        // The screens played on the stage once the match is over.
        let motif = &resources.motif;
        let continue_screen = &motif.continue_screen;
        let writes_its_own = continue_screen.writes_its_own();
        for (element, writes_its_own) in continue_screen.elements().into_iter().zip(writes_its_own) {
            if !writes_its_own {
                shown.list(element, of_the_fight_screen)?;
            }
        }
        let of_the_motif = DrawnFrom {
            sprites: &resources.motif_sprites,
            animations: &motif.animations,
            fonts: &resources.fonts,
        };
        shown.list(&motif.win_screen.text, of_the_motif)?;
        let Shown { plan, fonts } = shown;
        let progress = PlanProgress::new(&mut images, &plan);
        Ok(Self {
            images,
            plan,
            progress,
            fonts,
            sprites,
        })
    }

    /// Makes the next of the images that `budget` allows, then the fonts, a few letters or a font
    /// a call, and has the GPU take what is made. True when nothing was left to make.
    pub(crate) fn advance(&mut self, renderer: &mut Renderer, budget: PreparationBudget) -> anyhow::Result<bool> {
        if !self.progress.is_finished(&self.plan) {
            self.progress.make(renderer, &mut self.images, &self.plan, budget)?;
        } else if let Some(WantedFont { font, flip, bank }) = self.fonts.front() {
            let fonts = self.images.fonts();
            if !fonts.read_ahead(font, *bank, budget.pixels()) {
                fonts.facing(renderer, font, *flip, *bank)?;
                self.fonts.pop_front();
            }
        } else {
            return Ok(true);
        }
        self.images.send(renderer);
        Ok(false)
    }

    /// The images made, and the characters' sprites, for the fight's view.
    pub(crate) fn into_parts(self) -> (ScreenImages, FightSprites) {
        (self.images, self.sprites)
    }

    /// What the engine holds for it.
    pub(crate) fn held_bytes(&self, renderer: &Renderer) -> u64 {
        self.images.held_bytes(renderer)
    }

    pub(crate) fn destroy(self, renderer: &mut Renderer) -> anyhow::Result<()> {
        self.images.destroy(renderer)
    }
}

/// What a fight's elements show, being listed.
#[derive(Default)]
struct Shown {
    plan: PicturePlan,
    fonts: VecDeque<WantedFont>,
}

/// The files an element is drawn from.
#[derive(Clone, Copy)]
struct DrawnFrom<'a> {
    sprites: &'a Arc<SpriteFile>,
    animations: &'a AnimationFile,
    fonts: &'a MotifFonts,
}

impl Shown {
    /// Lists the pictures `element` shows, or the font it is written with.
    fn list(&mut self, element: &ElementDefinition, from: DrawnFrom) -> anyhow::Result<()> {
        if !element.draws_something() || drawn_layer(element).is_none() {
            return Ok(());
        }
        match element.picture_in(from.animations) {
            ElementPicture::Still(sprite) => self.plan.list(from.sprites, sprite, ANIMATION_MASK),
            ElementPicture::Action(animation) => self.plan.list_animation(animation, from.sprites)?,
            ElementPicture::Text => self.fonts.extend(wanted_font(element, from.fonts)),
            ElementPicture::Nothing => {}
        }
        Ok(())
    }
}

/// The font `element` is written with. None for a turned text, whose letters are sprites, and for
/// one that isn't among `fonts`.
fn wanted_font(element: &ElementDefinition, fonts: &MotifFonts) -> Option<WantedFont> {
    let selection = element.font()?;
    if LetterTurn::of(element, None).is_some() {
        return None;
    }
    let font = font_named(fonts, selection)?;
    Some(WantedFont {
        font: Arc::clone(font),
        flip: element.flip,
        bank: selection.bank,
    })
}
